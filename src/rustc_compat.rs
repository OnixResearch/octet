//! Compatibility helpers isolating `rustc_private` API differences across
//! supported Rust toolchains (stable `1.100+` via `RUSTC_BOOTSTRAP=1` +
//! `rustc-dev`, beta, and nightly `1.102+`).

use rustc_hir as hir;
use rustc_hir::def_id::DefId;
use rustc_middle::mir;
use rustc_middle::ty;

/// Copyable handle to a generic-argument list across rustc versions where
/// `ty::GenericArgs<'tcx>` is either unsized (`GenericArgsRef<'tcx>`) or a
/// sized by-value handle.
#[cfg(octet_generic_args_by_value)]
pub(crate) type GenericArgsRef<'tcx> = ty::GenericArgs<'tcx>;

/// Copyable handle to a generic-argument list on rustc versions where
/// `ty::GenericArgs<'tcx>` is unsized.
#[cfg(not(octet_generic_args_by_value))]
pub(crate) type GenericArgsRef<'tcx> = ty::GenericArgsRef<'tcx>;

/// Returns `ty.kind()` by value across rustc versions where `Ty::kind` returns
/// either `TyKind<'tcx>` or `&TyKind<'tcx>`.
#[inline]
#[cfg(octet_ty_kind_by_value)]
pub(crate) fn ty_kind(ty: ty::Ty<'_>) -> ty::TyKind<'_> {
    ty.kind()
}

/// Returns `ty.kind()` by value on rustc versions where `Ty::kind` returns
/// `&TyKind<'tcx>`.
#[inline]
#[cfg(not(octet_ty_kind_by_value))]
pub(crate) fn ty_kind(ty: ty::Ty<'_>) -> ty::TyKind<'_> {
    *ty.kind()
}

/// Returns the basic block terminator reference across rustc versions where
/// `BasicBlockData::terminator` is either a value or `Option<Terminator>`.
#[inline]
#[cfg(octet_has_mir_terminator_value)]
pub(crate) fn block_terminator<'a, 'tcx>(block: &'a mir::BasicBlockData<'tcx>) -> &'a mir::Terminator<'tcx> {
    &block.terminator
}

/// Returns the basic block terminator reference on rustc versions where
/// `BasicBlockData::terminator` is `Option<Terminator>`.
#[inline]
#[cfg(not(octet_has_mir_terminator_value))]
pub(crate) fn block_terminator<'a, 'tcx>(block: &'a mir::BasicBlockData<'tcx>) -> &'a mir::Terminator<'tcx> {
    block.terminator()
}

/// Extracts `(referent_ty, mutability)` from `hir::TyKind::Ref`.
#[inline]
#[cfg(octet_has_hir_ty_ref_3)]
pub(crate) fn hir_ty_ref<'hir>(ty: &'hir hir::Ty<'hir>) -> Option<(&'hir hir::Ty<'hir>, hir::Mutability)> {
    if let hir::TyKind::Ref(_, inner, mutbl) = &ty.kind {
        Some((inner, *mutbl))
    } else {
        None
    }
}

/// Extracts `(referent_ty, mutability)` from `hir::TyKind::Ref`.
#[inline]
#[cfg(not(octet_has_hir_ty_ref_3))]
pub(crate) fn hir_ty_ref<'hir>(ty: &'hir hir::Ty<'hir>) -> Option<(&'hir hir::Ty<'hir>, hir::Mutability)> {
    if let hir::TyKind::Ref(_, mut_ty) = &ty.kind {
        Some((mut_ty.ty, mut_ty.mutbl))
    } else {
        None
    }
}

/// Builds a post-analysis `TypingEnv` for MIR/type queries.
#[inline]
#[cfg(octet_has_post_analysis_no_rigid_aliases)]
pub(crate) fn typing_env_post_analysis(tcx: ty::TyCtxt<'_>, def_id: DefId) -> ty::TypingEnv<'_> {
    ty::TypingEnv::post_analysis_no_rigid_aliases(tcx, def_id)
}

/// Builds a post-analysis `TypingEnv` for MIR/type queries.
#[inline]
#[cfg(not(octet_has_post_analysis_no_rigid_aliases))]
pub(crate) fn typing_env_post_analysis(tcx: ty::TyCtxt<'_>, def_id: DefId) -> ty::TypingEnv<'_> {
    ty::TypingEnv::post_analysis(tcx, def_id)
}

/// Looks up lint IDs by name across `LintStore::find_lints(&str)` and
/// `LintStore::find_lints(LintName)`.
#[cfg(octet_has_lint_check_attr)]
pub(crate) fn find_lints<'a>(lint_store: &'a rustc_lint::LintStore, name: &str) -> Option<&'a [rustc_lint::LintId]> {
    lint_store.find_lints(rustc_lint_defs::LintName::from_str(name))
}

/// Looks up lint IDs by name on rustc versions taking `&str`.
#[cfg(not(octet_has_lint_check_attr))]
pub(crate) fn find_lints<'a>(lint_store: &'a rustc_lint::LintStore, name: &str) -> Option<&'a [rustc_lint::LintId]> {
    lint_store.find_lints(name)
}
