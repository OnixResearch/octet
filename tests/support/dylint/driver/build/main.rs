use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

struct Probe {
    cfg: &'static str,
    code: &'static str,
}

const PROBES: &[Probe] = &[
    Probe {
        cfg: "dylint_has_direct_depinfo",
        code: r#"
#![feature(rustc_private)]
extern crate rustc_session;
pub fn probe(sess: &rustc_session::Session) {
    let _ = &sess.env_depinfo;
    let _ = &sess.file_depinfo;
}
"#,
    },
    Probe {
        cfg: "dylint_has_compiler_entrypoint",
        code: r#"
#![feature(rustc_private)]
extern crate rustc_driver;
pub fn probe(args: &[String], callbacks: &mut (dyn rustc_driver::Callbacks + Send)) {
    rustc_driver::compiler_entrypoint(args, callbacks);
}
"#,
    },
];

fn main() {
    println!("cargo::rerun-if-changed=build/main.rs");
    println!("cargo::rerun-if-env-changed=RUSTC");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let path = PathBuf::from(&out_dir).join("extra_symbols.rs");
    fs::write(path, "const EXTRA_SYMBOLS: &[&str] = &[];").expect("write extra_symbols.rs");

    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let probe_dir = Path::new(&out_dir).join("dylint_driver_probes");
    fs::create_dir_all(&probe_dir).expect("create probe dir");

    for probe in PROBES {
        println!("cargo::rustc-check-cfg=cfg({})", probe.cfg);
        let src_path = probe_dir.join(format!("{}.rs", probe.cfg));
        let out_path = probe_dir.join(format!("lib{}.rmeta", probe.cfg));
        fs::write(&src_path, probe.code).expect("write probe source");

        let status = Command::new(&rustc)
            .env("RUSTC_BOOTSTRAP", "1")
            .arg("--edition=2021")
            .arg("--crate-type=lib")
            .arg("--emit=metadata")
            .arg("--cap-lints=allow")
            .arg("--crate-name")
            .arg(probe.cfg)
            .arg("-o")
            .arg(&out_path)
            .arg(&src_path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap_or_else(|error| panic!("run rustc probe {}: {error}", probe.cfg));

        if status.success() {
            println!("cargo::rustc-cfg={}", probe.cfg);
        }
    }
}
