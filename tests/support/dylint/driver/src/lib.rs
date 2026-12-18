#![feature(rustc_private)]
#![cfg_attr(dylint_lib = "general", allow(crate_wide_allow))]
#![allow(clippy::collapsible_if)]
#![deny(clippy::expect_used)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::panic)]
#![deny(unused_extern_crates)]

extern crate rustc_data_structures;
extern crate rustc_driver;
extern crate rustc_interface;
extern crate rustc_lint;
extern crate rustc_session;
extern crate rustc_span;

use anyhow::{Result, bail, ensure};
use dylint_internal::{env, parse_path_with_toolchain, rustup::is_rustc};
use std::{
    collections::BTreeSet,
    ffi::{CString, OsStr},
    path::{Path, PathBuf},
};

mod untracked_state;
use untracked_state::{UNTRACKED_STATE_VARS, hash_from_env};

pub const DYLINT_VERSION: &str = "0.1.0";

type DylintVersionFunc = unsafe fn() -> *mut std::os::raw::c_char;

type RegisterLintsFunc =
    unsafe fn(sess: &rustc_session::Session, store: &mut rustc_lint::LintStore);

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct Lint {
    name: &'static str,
    level: rustc_lint::Level,
    desc: &'static str,
}

impl From<&rustc_lint::Lint> for Lint {
    fn from(lint: &rustc_lint::Lint) -> Self {
        Self {
            name: lint.name,
            level: lint.default_level,
            desc: lint.desc,
        }
    }
}

struct Callbacks {
    loaded_libs: Vec<LoadedLibrary>,
}

trait EnvDepInfo {
    fn env_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<
        rustc_data_structures::fx::FxIndexSet<(rustc_span::Symbol, Option<rustc_span::Symbol>)>,
    >;
}

impl EnvDepInfo for rustc_session::Session {
    #[cfg(not(dylint_has_direct_depinfo))]
    fn env_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<
        rustc_data_structures::fx::FxIndexSet<(rustc_span::Symbol, Option<rustc_span::Symbol>)>,
    > {
        &self.psess.env_depinfo
    }

    #[cfg(dylint_has_direct_depinfo)]
    fn env_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<
        rustc_data_structures::fx::FxIndexSet<(rustc_span::Symbol, Option<rustc_span::Symbol>)>,
    > {
        &self.env_depinfo
    }
}

trait FileDepInfo {
    fn file_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<rustc_data_structures::fx::FxIndexSet<rustc_span::Symbol>>;
}

impl FileDepInfo for rustc_session::Session {
    #[cfg(not(dylint_has_direct_depinfo))]
    fn file_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<rustc_data_structures::fx::FxIndexSet<rustc_span::Symbol>>
    {
        &self.psess.file_depinfo
    }

    #[cfg(dylint_has_direct_depinfo)]
    fn file_depinfo(
        &self,
    ) -> &rustc_data_structures::sync::Lock<rustc_data_structures::fx::FxIndexSet<rustc_span::Symbol>>
    {
        &self.file_depinfo
    }
}

impl rustc_driver::Callbacks for Callbacks {
    fn config(&mut self, config: &mut rustc_interface::Config) {
        let previous = config.register_lints.take();
        let loaded_libs = self.loaded_libs.split_off(0);
        config.register_lints = Some(Box::new(move |sess, lint_store| {
            if let Some(previous) = &previous {
                previous(sess, lint_store);
            }

            let dylint_no_deps = env::var(env::DYLINT_NO_DEPS).ok();
            let dylint_no_deps_enabled = dylint_no_deps.as_ref().is_some_and(|value| value != "0");
            let cargo_primary_package_is_set = env::var(env::CARGO_PRIMARY_PACKAGE).is_ok();

            // This loop and `untracked_state::hash_from_env` are fed from the same list. See
            // `UNTRACKED_STATE_VARS` for why a variable missing from either one is a bug.
            for var in UNTRACKED_STATE_VARS {
                let value = env::var(var).ok();
                sess.env_depinfo().lock().insert((
                    rustc_span::Symbol::intern(var),
                    value.as_deref().map(rustc_span::Symbol::intern),
                ));
            }

            if dylint_no_deps_enabled && !cargo_primary_package_is_set {
                return;
            }

            let mut before = BTreeSet::<Lint>::new();
            if list_enabled() {
                lint_store.get_lints().iter().for_each(|&lint| {
                    before.insert(lint.into());
                });
            }
            for loaded_lib in &loaded_libs {
                if let Some(path) = loaded_lib.path.to_str() {
                    sess.file_depinfo()
                        .lock()
                        .insert(rustc_span::Symbol::intern(path));
                }
                loaded_lib.register_lints(sess, lint_store);
            }
            if list_enabled() {
                let mut after = BTreeSet::<Lint>::new();
                lint_store.get_lints().iter().for_each(|&lint| {
                    after.insert(lint.into());
                });
                list_lints(&before, &after);
                std::process::exit(0);
            }
        }));

        register_extra_symbols(config);

        // smoelius: Choose to be compatible with Clippy:
        // https://github.com/rust-lang/rust-clippy/commit/7bae5bd828e98af9d245b77118c075a7f1a036b9
        zero_mir_opt_level(config);
    }
}

#[must_use]
fn list_enabled() -> bool {
    env::var(env::DYLINT_LIST).is_ok_and(|value| value != "0")
}

/// A library that has been loaded but whose lints have not necessarily been registered.
struct LoadedLibrary {
    path: PathBuf,
    lib: libloading::Library,
}

impl LoadedLibrary {
    fn register_lints(
        &self,
        sess: &rustc_session::Session,
        lint_store: &mut rustc_lint::LintStore,
    ) {
        (|| unsafe {
            if let Ok(func) = self.lib.get::<DylintVersionFunc>(b"dylint_version") {
                let dylint_version = CString::from_raw(func()).into_string()?;
                ensure!(
                    dylint_version == DYLINT_VERSION,
                    "`{}` has dylint version `{dylint_version}`, but `{DYLINT_VERSION}` was expected",
                    self.path.to_string_lossy()
                );
            } else {
                bail!(
                    "could not find `dylint_version` in `{}`",
                    self.path.to_string_lossy()
                );
            }
            if let Ok(func) = self.lib.get::<RegisterLintsFunc>(b"register_lints") {
                func(sess, lint_store);
            } else {
                bail!(
                    "could not find `register_lints` in `{}`",
                    self.path.to_string_lossy()
                );
            }
            Ok(())
        })()
        .unwrap_or_else(|err| {
            session_err(sess, &err);
        });
    }
}

fn session_err(sess: &rustc_session::Session, err: &impl ToString) -> rustc_span::ErrorGuaranteed {
    sess.dcx().err(err.to_string())
}

fn list_lints(before: &BTreeSet<Lint>, after: &BTreeSet<Lint>) {
    let difference: Vec<Lint> = after.difference(before).cloned().collect();

    let name_width = difference
        .iter()
        .map(|lint| lint.name.len())
        .max()
        .unwrap_or_default();

    let level_width = difference
        .iter()
        .map(|lint| lint.level.as_str().len())
        .max()
        .unwrap_or_default();

    for Lint { name, level, desc } in difference {
        println!(
            "    {:<name_width$}    {:<level_width$}    {desc}",
            name.to_lowercase(),
            level.as_str()
        );
    }
}

include!(concat!(env!("OUT_DIR"), "/extra_symbols.rs"));

fn register_extra_symbols(config: &mut rustc_interface::Config) {
    config.extra_symbols = EXTRA_SYMBOLS.into();
}

const fn zero_mir_opt_level(config: &mut rustc_interface::Config) {
    config.opts.unstable_opts.mir_opt_level = Some(0);
}

pub fn dylint_driver<T: AsRef<OsStr>>(args: &[T]) -> Result<()> {
    if args.len() <= 1 || args.iter().any(|arg| arg.as_ref() == "-V") {
        println!("{} {}", env!("RUSTUP_TOOLCHAIN"), env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    run(&args[1..])
}

pub fn run<T: AsRef<OsStr>>(args: &[T]) -> Result<()> {
    let sysroot = sysroot().ok();
    let rustflags = rustflags();
    let paths = paths();
    let untracked_state = hash_from_env(&paths)?;

    let rustc_args = rustc_args(
        args,
        sysroot.as_deref(),
        &rustflags,
        &paths,
        untracked_state.as_deref(),
    )?;

    let mut callbacks = Callbacks::new(paths);

    // smoelius: I am not sure that this should be here. `RUST_LOG=debug cargo test` fails because
    // of the log messages.
    log::debug!("{rustc_args:?}");

    run_compiler(&rustc_args, &mut callbacks)
}

fn sysroot() -> Result<PathBuf> {
    let rustup_home = env::var(env::RUSTUP_HOME)?;
    let rustup_toolchain = env::var(env::RUSTUP_TOOLCHAIN)?;
    Ok(PathBuf::from(rustup_home)
        .join("toolchains")
        .join(rustup_toolchain))
}

fn rustflags() -> Vec<String> {
    env::var(env::DYLINT_RUSTFLAGS).map_or_else(
        |_| Vec::new(),
        |rustflags| rustflags.split_whitespace().map(String::from).collect(),
    )
}

fn paths() -> Vec<PathBuf> {
    (|| -> Result<_> {
        let dylint_libs = env::var(env::DYLINT_LIBS)?;
        serde_json::from_str(&dylint_libs).map_err(Into::into)
    })()
    .unwrap_or_default()
}

fn rustc_args<T: AsRef<OsStr>, U: AsRef<str>, V: AsRef<Path>>(
    args: &[T],
    sysroot: Option<&Path>,
    rustflags: &[U],
    paths: &[V],
    untracked_state: Option<&str>,
) -> Result<Vec<String>> {
    let mut args = args.iter().peekable();
    let mut rustc_args = Vec::new();

    let first_arg = args.peek();
    // smoelius: `Option::is_none_or` is too recent for some toolchains we test with.
    #[allow(clippy::unnecessary_map_or)]
    if first_arg.map_or(true, |arg| !is_rustc(arg)) {
        rustc_args.push("rustc".to_owned());
    }
    if let Some(arg) = first_arg {
        if is_rustc(arg) {
            rustc_args.push(arg.as_ref().to_string_lossy().to_string());
            let _ = args.next();
        }
    }
    if let Some(sysroot) = sysroot {
        rustc_args.extend([
            "--sysroot".to_owned(),
            sysroot.to_string_lossy().to_string(),
        ]);
    }
    for path in paths {
        if let Some((name, _)) = parse_path_with_toolchain(path.as_ref()) {
            rustc_args.push(format!(r#"--cfg=dylint_lib="{name}""#));
        } else {
            bail!("could not parse `{}`", path.as_ref().to_string_lossy());
        }
    }
    if let Some(untracked_state) = untracked_state {
        // `-C metadata` accumulates, so this preserves the metadata Cargo already passes.
        // See `untracked_state` for why changing the incremental session is necessary.
        rustc_args.push(format!(
            "-Cmetadata=dylint-untracked-state-{untracked_state}"
        ));
    }
    rustc_args.extend(args.map(|s| s.as_ref().to_string_lossy().to_string()));
    rustc_args.extend(
        rustflags
            .iter()
            .map(|rustflag| rustflag.as_ref().to_owned()),
    );

    Ok(rustc_args)
}

// smoelius: Use of thread local storage was added to Clippy by:
// https://github.com/rust-lang/rust-clippy/commit/3c06e0b1ce003912f8fe0536d3a7fe22558e38cf
// This results in a segfault after the Clippy library has been unloaded; see the following issue
// for an explanation as to why: https://github.com/nagisa/rust_libloading/issues/5
// The workaround I've chosen is:
// https://github.com/nagisa/rust_libloading/issues/5#issuecomment-244195096
impl Callbacks {
    // smoelius: Load the libraries when `Callbacks` is created and not later (e.g., in `config`)
    // to ensure that the libraries live long enough.
    fn new(paths: Vec<PathBuf>) -> Self {
        let mut loaded_libs = Vec::new();
        for path in paths {
            unsafe {
                // smoelius: `libloading` does not define `RTLD_NODELETE`.
                #[cfg(unix)]
                let result = libloading::os::unix::Library::open(
                    Some(&path),
                    libloading::os::unix::RTLD_LAZY
                        | libloading::os::unix::RTLD_LOCAL
                        | libc::RTLD_NODELETE,
                )
                .map(Into::into);

                #[cfg(not(unix))]
                let result = libloading::Library::new(&path);

                let lib = result.unwrap_or_else(|err| {
                    // smoelius: rust-lang/rust#111633 changed the type of `early_error`'s `msg`
                    // argument from `&str` to `impl Into<DiagnosticMessage>`.
                    // smoelius: And rust-lang/rust#111748 made it that `msg` is borrowed for
                    // `'static`. Since the program is about to exit, it's probably fine to leak the
                    // string.
                    let msg = format!("could not load library `{}`: {err}", path.to_string_lossy());
                    early_error(msg);
                });

                loaded_libs.push(LoadedLibrary { path, lib });
            }
        }
        Self { loaded_libs }
    }
}

extern crate rustc_errors;

fn early_error(msg: impl Into<rustc_errors::DiagMessage>) -> ! {
    #[allow(clippy::default_trait_access)]
    let handler = rustc_session::EarlyDiagCtxt::new(Default::default());
    handler.early_fatal(msg)
}

#[cfg(not(dylint_has_compiler_entrypoint))]
#[allow(clippy::unnecessary_wraps)]
fn run_compiler(
    at_args: &[String],
    callbacks: &mut (dyn rustc_driver::Callbacks + Send),
) -> Result<()> {
    rustc_driver::run_compiler(at_args, callbacks);
    Ok(())
}

#[cfg(dylint_has_compiler_entrypoint)]
#[allow(clippy::unnecessary_wraps)]
fn run_compiler(
    at_args: &[String],
    callbacks: &mut (dyn rustc_driver::Callbacks + Send),
) -> Result<()> {
    rustc_driver::compiler_entrypoint(at_args, callbacks);
    Ok(())
}

#[expect(clippy::unwrap_used)]
#[cfg(test)]
mod tests;
