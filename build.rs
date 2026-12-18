//! Build-time `rustc_private` API capability probe.
//!
//! Octet links against `rustc_private`, whose internal APIs evolve across Rust
//! releases (stable `1.100+` via `RUSTC_BOOTSTRAP=1` + `rustc-dev`, beta, and
//! nightly). Rather than hardcoding nightly date tables (which fail on stable
//! and beta toolchains), this build script probes the active `$RUSTC` for each
//! internal API shape and emits `cfg(octet_...)` flags consumed by
//! `src/rustc_compat.rs`.

use std::env;
use std::fs;
use std::path::Path;

struct Probe {
    cfg: &'static str,
    code: &'static str,
}

const PROBES: &[Probe] = &[
    Probe {
        cfg: "octet_ty_kind_by_value",
        code: r"
#![feature(rustc_private)]
extern crate rustc_middle;
pub fn probe<'tcx>(ty: rustc_middle::ty::Ty<'tcx>) -> rustc_middle::ty::TyKind<'tcx> {
    ty.kind()
}
",
    },
    Probe {
        cfg: "octet_generic_args_by_value",
        code: r"
#![feature(rustc_private)]
extern crate rustc_middle;
pub fn probe<'tcx>(args: rustc_middle::ty::GenericArgs<'tcx>) -> usize {
    args.len()
}
",
    },
    Probe {
        cfg: "octet_has_lint_check_attr",
        code: r"
#![feature(rustc_private)]
extern crate rustc_attr_ir;
extern crate rustc_lint_defs;
pub fn probe(attr: &rustc_attr_ir::Attribute) -> Option<rustc_lint_defs::LintName> {
    match attr {
        rustc_attr_ir::Attribute::Parsed(rustc_attr_ir::AttributeKind::LintCheck(checks)) => {
            checks.first().map(|c| c.lint_name_normalized)
        }
        _ => None,
    }
}
",
    },
    Probe {
        cfg: "octet_has_attr_ir_tool",
        code: r"
#![feature(rustc_private)]
extern crate rustc_attr_ir;
pub fn probe(attr: &rustc_attr_ir::Attribute) -> bool {
    matches!(attr, rustc_attr_ir::Attribute::Tool { .. } | rustc_attr_ir::Attribute::DeriveHelper(_))
}
",
    },
    Probe {
        cfg: "octet_has_ast_generated_attr",
        code: r"
#![feature(rustc_private)]
extern crate rustc_ast;
pub fn probe(attr: &rustc_ast::Attribute) -> bool {
    matches!(&attr.kind, rustc_ast::AttrKind::Generated(rustc_ast::GeneratedAttr::RustcTestMarker(_)))
}
",
    },
    Probe {
        cfg: "octet_has_hir_ty_ref_3",
        code: r"
#![feature(rustc_private)]
extern crate rustc_hir;
pub fn probe<'hir>(ty: &'hir rustc_hir::Ty<'hir>) -> bool {
    matches!(ty.kind, rustc_hir::TyKind::Ref(_, _, _))
}
",
    },
    Probe {
        cfg: "octet_has_mir_terminator_value",
        code: r"
#![feature(rustc_private)]
extern crate rustc_middle;
pub fn probe<'a, 'tcx>(block: &'a rustc_middle::mir::BasicBlockData<'tcx>) -> &'a rustc_middle::mir::Terminator<'tcx> {
    &block.terminator
}
",
    },
    Probe {
        cfg: "octet_has_post_analysis_no_rigid_aliases",
        code: r"
#![feature(rustc_private)]
extern crate rustc_hir;
extern crate rustc_middle;
pub fn probe<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    def_id: rustc_hir::def_id::DefId,
) -> rustc_middle::ty::TypingEnv<'tcx> {
    rustc_middle::ty::TypingEnv::post_analysis_no_rigid_aliases(tcx, def_id)
}
",
    },
    Probe {
        cfg: "octet_has_mir_projection_wrap",
        code: r"
#![feature(rustc_private)]
extern crate rustc_middle;
pub fn probe<V, T>(elem: &rustc_middle::mir::ProjectionElem<V, T>) -> bool {
    matches!(elem, rustc_middle::mir::ProjectionElem::Wrap(_))
}
",
    },
];

fn main() -> Result<(), String> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=RUSTC");

    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out_dir = env::var_os("OUT_DIR").ok_or_else(|| "missing OUT_DIR environment variable".to_owned())?;
    let probe_dir = Path::new(&out_dir).join("rustc_compat_probes");
    fs::create_dir_all(&probe_dir).map_err(|error| format!("create probe dir: {error}"))?;

    for probe in PROBES {
        println!("cargo::rustc-check-cfg=cfg({})", probe.cfg);
        let src_path = probe_dir.join(format!("{}.rs", probe.cfg));
        let out_path = probe_dir.join(format!("lib{}.rmeta", probe.cfg));
        fs::write(&src_path, probe.code).map_err(|error| format!("write probe source {}: {error}", probe.cfg))?;

        let status = std::process::Command::new(&rustc)
            .env("RUSTC_BOOTSTRAP", "1")
            .arg("--edition=2024")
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
            .map_err(|error| format!("run rustc probe {}: {error}", probe.cfg))?;

        if status.success() {
            println!("cargo::rustc-cfg={}", probe.cfg);
        }
    }

    Ok(())
}
