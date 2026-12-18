//! Multi-toolchain Dylint ABI and `dylint.toml` configuration loader.
//!
//! Replaces `dylint_linting`'s nightly-date-gated `rustversion` macros so `octet`
//! compiles cleanly against both stable Rust (`RUSTC_BOOTSTRAP=1` + `rustc-dev`)
//! and nightly toolchains while remaining wire-compatible with `dylint-driver`
//! (`DYLINT_VERSION = "0.1.0"`).

use std::ffi::CString;
use std::fs;
use std::os::raw::c_char;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use rustc_span::RealFileName;
use rustc_span::Symbol;

pub const DYLINT_VERSION: &str = "0.1.0";

const DYLINT_TOML_ENV: &str = "DYLINT_TOML";

static CONFIG_TABLE: OnceLock<toml::Table> = OnceLock::new();

/// Returns the Dylint ABI version string expected by `dylint-driver`.
///
/// # Panics
///
/// Panics only if `DYLINT_VERSION` contains an interior NUL byte.
#[unsafe(no_mangle)]
pub extern "C" fn dylint_version() -> *mut c_char {
    CString::new(DYLINT_VERSION)
        .unwrap_or_else(|error| panic!("invalid DYLINT_VERSION `{DYLINT_VERSION}`: {error}"))
        .into_raw()
}

pub fn init_config(sess: &rustc_session::Session) {
    try_init_config(sess).unwrap_or_else(|err| {
        #[allow(clippy::default_trait_access)]
        let handler = rustc_session::EarlyDiagCtxt::new(Default::default());
        handler.early_fatal(format!("could not read configuration file: {err}"));
    });
}

pub fn config_toml(name: &str) -> Result<Option<toml::Value>, String> {
    let Some(table) = CONFIG_TABLE.get() else {
        return Err("Config is not initialized; `init_config` should have been called from `register_lints`".to_owned());
    };
    Ok(table.get(name).cloned())
}

fn try_init_config(sess: &rustc_session::Session) -> Result<(), String> {
    let result = try_init_config_guarded(sess);
    if result.is_ok() && CONFIG_TABLE.get().is_none() {
        let _ = CONFIG_TABLE.set(toml::Table::new());
    }
    result
}

fn try_init_config_guarded(sess: &rustc_session::Session) -> Result<(), String> {
    if CONFIG_TABLE.get().is_some() {
        return Ok(());
    }

    if let Ok(value) = std::env::var(DYLINT_TOML_ENV) {
        init_from_string(&value)?;
        sess.env_depinfo.lock().insert((Symbol::intern(DYLINT_TOML_ENV), Some(Symbol::intern(&value))));
        return Ok(());
    }

    let Some(local_crate_source_file) = sess
        .local_crate_source_file()
        .and_then(RealFileName::into_local_path)
        .filter(|path| *path != PathBuf::new())
    else {
        return Ok(());
    };

    let mut parent = local_crate_source_file.parent().ok_or_else(|| "Could not get parent directory".to_owned())?;
    if parent.as_os_str().is_empty() {
        parent = Path::new(".");
    }

    let Some(workspace_root) = discover_workspace_root(parent)? else {
        return Ok(());
    };

    let dylint_toml = workspace_root.join("dylint.toml");
    let exists = dylint_toml
        .try_exists()
        .map_err(|error| format!("io error: `try_exists` failed for `{}`: {error}", dylint_toml.display()))?;
    if !exists {
        return Ok(());
    }

    let contents = fs::read_to_string(&dylint_toml)
        .map_err(|error| format!("io error: `read_to_string` failed for `{}`: {error}", dylint_toml.display()))?;
    init_from_string(&contents)?;

    sess.source_map()
        .load_file(&dylint_toml)
        .map_err(|error| format!("Could not load {}: {error}", dylint_toml.display()))?;

    Ok(())
}

fn init_from_string(contents: &str) -> Result<(), String> {
    let parsed: toml::Value = toml::from_str(contents).map_err(|error| format!("toml error: {error}"))?;
    let table = parsed.as_table().cloned().ok_or_else(|| "Value is not a table".to_owned())?;
    let _ = CONFIG_TABLE.set(table);
    Ok(())
}

fn discover_workspace_root(dir: &Path) -> Result<Option<PathBuf>, String> {
    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo_bin)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(dir)
        .output()
        .map_err(|error| format!("cargo metadata error: {error}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("could not find `Cargo.toml`") {
            return Ok(None);
        }
        return Err(format!("cargo metadata error: `cargo metadata` exited with an error: {stderr}"));
    }

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cargo metadata error: invalid JSON output: {error}"))?;
    let Some(root) = parsed.get("workspace_root").and_then(serde_json::Value::as_str) else {
        return Err("cargo metadata error: missing `workspace_root`".to_owned());
    };
    Ok(Some(PathBuf::from(root)))
}
