use std::borrow::Cow;

use rustc_hir as hir;
use rustc_lint::LateLintPass;
use rustc_lint::LintContext;

const LINT_NAME: &str = "newtype_invariant_bypass";
const FROM_TRAIT_NAME: &str = "From";
const FROM_TRAIT_ARG_COUNT: usize = 2;
const VALIDATED_CONSTRUCTOR_TRAITS: &[&str] = &["TryFrom", "FromStr", "Deserialize"];
const VALIDATED_CONSTRUCTOR_METHODS: &[&str] = &["new", "try_new", "parse", "try_from", "from_str", "deserialize"];
// Detects source shapes that let callers bypass a registered refined newtype's
// constructor and validation boundary.
rustc_session::declare_tool_lint! {
    pub tigerstyle::NEWTYPE_INVARIANT_BYPASS,
    Allow,
    "registered refined newtype exposes an invariant bypass"
}

pub struct NewtypeInvariantBypass {
    catalog: octet_lint_metadata::nominal_domain::NominalDomainCatalog,
    kamacite: super::kamacite_receipts::KamaciteDomainRegistry,
}

rustc_session::impl_lint_pass!(NewtypeInvariantBypass => [NEWTYPE_INVARIANT_BYPASS]);

impl NewtypeInvariantBypass {
    #[must_use]
    pub fn new(
        catalog: octet_lint_metadata::nominal_domain::NominalDomainCatalog,
        kamacite: super::kamacite_receipts::KamaciteDomainRegistry,
    ) -> Self {
        assert!(!catalog.domains.is_empty());
        Self { catalog, kamacite }
    }
}

fn source_path(cx: &rustc_lint::LateContext<'_>, span: rustc_span::Span) -> String {
    cx.sess()
        .source_map()
        .lookup_char_pos(span.lo())
        .file
        .name
        .prefer_local_unconditionally()
        .to_string_lossy()
        .into_owned()
}

fn refined_core_policy<'a>(
    catalog: &'a octet_lint_metadata::nominal_domain::NominalDomainCatalog,
    symbol: &str,
    source: &str,
) -> Option<&'a octet_lint_metadata::nominal_domain::NominalDomainPolicy> {
    catalog.domains.iter().find(|policy| {
        if policy.wrapper_kind != octet_lint_metadata::nominal_domain::WrapperKind::RefinedNewtype
            || policy.constructor_policy != octet_lint_metadata::nominal_domain::ConstructorPolicy::PrivateFallible
            || !policy.symbols.iter().any(|candidate| candidate == symbol)
        {
            return false;
        }
        let descriptor = octet_lint_metadata::nominal_domain::DomainDescriptor {
            symbol,
            raw_representation: policy.raw_representation,
            source_path: source,
            kind: octet_lint_metadata::nominal_domain::DescriptorKind::Field,
        };
        matches!(
            octet_lint_metadata::nominal_domain::classify_descriptor(catalog, descriptor),
            octet_lint_metadata::nominal_domain::DomainDisposition::ExactCore { .. }
        )
    })
}

/// Raw representation owned by the ADT at `def_path`.
fn owned_storage_representation(def_path: &str) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    match def_path {
        "alloc::string::String" | "std::string::String" => {
            Some(octet_lint_metadata::nominal_domain::RawRepresentation::String)
        }
        "std::path::PathBuf" => Some(octet_lint_metadata::nominal_domain::RawRepresentation::Path),
        _ => None,
    }
}

/// Raw representation whose unsized borrowed view is the ADT at `def_path`.
fn borrowed_view_representation(def_path: &str) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    match def_path {
        "std::path::Path" => Some(octet_lint_metadata::nominal_domain::RawRepresentation::Path),
        _ => None,
    }
}

fn direct_raw_representation(
    cx: &rustc_lint::LateContext<'_>,
    resolved: rustc_middle::ty::Ty<'_>,
) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    match resolved.kind() {
        rustc_middle::ty::Uint(rustc_middle::ty::UintTy::U64) => {
            Some(octet_lint_metadata::nominal_domain::RawRepresentation::U64)
        }
        rustc_middle::ty::Uint(rustc_middle::ty::UintTy::Usize) => {
            Some(octet_lint_metadata::nominal_domain::RawRepresentation::Usize)
        }
        rustc_middle::ty::Adt(definition, _) => owned_storage_representation(&cx.tcx.def_path_str(definition.did())),
        _ => None,
    }
}

/// Raw representation that `resolved` stores or borrows: the owned storage
/// itself, a reference to it (`&String`), or its borrowed view (`str`, `&str`,
/// `Path`, `&Path`).
pub(super) fn raw_representation_or_view(
    cx: &rustc_lint::LateContext<'_>,
    resolved: rustc_middle::ty::Ty<'_>,
) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    let resolved = resolved.peel_refs();
    match resolved.kind() {
        rustc_middle::ty::Str => Some(octet_lint_metadata::nominal_domain::RawRepresentation::String),
        rustc_middle::ty::Adt(definition, _) => {
            let def_path = cx.tcx.def_path_str(definition.did());
            owned_storage_representation(&def_path).or_else(|| borrowed_view_representation(&def_path))
        }
        _ => direct_raw_representation(cx, resolved),
    }
}

fn self_type_symbol(self_ty: &hir::Ty<'_>) -> Option<String> {
    let hir::TyKind::Path(hir::QPath::Resolved(_, path)) = self_ty.kind else {
        return None;
    };
    path.segments.last().map(|segment| segment.ident.name.to_string())
}

fn impl_trait_is_from(impl_block: &hir::Impl<'_>) -> bool {
    impl_block
        .of_trait
        .and_then(|trait_ref| trait_ref.trait_ref.path.segments.last())
        .is_some_and(|segment| segment.ident.name.as_str() == FROM_TRAIT_NAME)
}

fn from_input_representation(
    cx: &rustc_lint::LateContext<'_>,
    item: &hir::Item<'_>,
    impl_block: &hir::Impl<'_>,
) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    if !impl_trait_is_from(impl_block) {
        return None;
    }
    let trait_ref = cx.tcx.impl_trait_ref(item.owner_id.def_id).instantiate_identity();
    if trait_ref.args.len() < FROM_TRAIT_ARG_COUNT {
        return None;
    }
    raw_representation_or_view(cx, trait_ref.args.type_at(1))
}

fn deref_target_representation(
    cx: &rustc_lint::LateContext<'_>,
    impl_block: &hir::Impl<'_>,
) -> Option<octet_lint_metadata::nominal_domain::RawRepresentation> {
    let deref_trait = cx.tcx.lang_items().deref_trait()?;
    if impl_block.of_trait?.trait_ref.trait_def_id() != Some(deref_trait) {
        return None;
    }
    for item_id in impl_block.items {
        let impl_item = cx.tcx.hir_expect_impl_item(item_id.owner_id.def_id);
        if impl_item.ident.name != rustc_span::sym::Target {
            continue;
        }
        let resolved = cx.tcx.type_of(impl_item.owner_id.def_id).instantiate_identity();
        return raw_representation_or_view(cx, resolved);
    }
    None
}

fn violation_message(symbol: &str, violation: octet_lint_metadata::nominal_domain::WrapperViolation) -> String {
    match violation {
        octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField => {
            format!("refined newtype `{symbol}` exposes its raw inner field; keep the field private")
        }
        octet_lint_metadata::nominal_domain::WrapperViolation::UncheckedPrimitiveConversion => format!(
            "refined newtype `{symbol}` implements unchecked conversion from raw storage; use `TryFrom` or a fallible constructor"
        ),
        octet_lint_metadata::nominal_domain::WrapperViolation::BoundaryErasingDeref => {
            format!("refined newtype `{symbol}` dereferences to raw storage; use an explicit borrowed accessor")
        }
        octet_lint_metadata::nominal_domain::WrapperViolation::MissingFallibleConstructor => {
            format!("refined newtype `{symbol}` needs a fallible constructor")
        }
    }
}

fn isolated_violations(
    policy: &octet_lint_metadata::nominal_domain::NominalDomainPolicy,
    violation: octet_lint_metadata::nominal_domain::WrapperViolation,
) -> Vec<octet_lint_metadata::nominal_domain::WrapperViolation> {
    let facts = match violation {
        octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField => {
            octet_lint_metadata::nominal_domain::WrapperFacts {
                inner_field_public: true,
                unchecked_from_raw: false,
                has_fallible_constructor: true,
                boundary_erasing_deref: false,
            }
        }
        octet_lint_metadata::nominal_domain::WrapperViolation::UncheckedPrimitiveConversion => {
            octet_lint_metadata::nominal_domain::WrapperFacts {
                inner_field_public: false,
                unchecked_from_raw: true,
                has_fallible_constructor: true,
                boundary_erasing_deref: false,
            }
        }
        octet_lint_metadata::nominal_domain::WrapperViolation::BoundaryErasingDeref => {
            octet_lint_metadata::nominal_domain::WrapperFacts {
                inner_field_public: false,
                unchecked_from_raw: false,
                has_fallible_constructor: true,
                boundary_erasing_deref: true,
            }
        }
        octet_lint_metadata::nominal_domain::WrapperViolation::MissingFallibleConstructor => {
            octet_lint_metadata::nominal_domain::WrapperFacts {
                inner_field_public: false,
                unchecked_from_raw: false,
                has_fallible_constructor: false,
                boundary_erasing_deref: false,
            }
        }
    };
    octet_lint_metadata::nominal_domain::wrapper_contract_violations(policy, facts)
}

fn emit_violation(
    cx: &rustc_lint::LateContext<'_>,
    span: rustc_span::Span,
    symbol: &str,
    policy: &octet_lint_metadata::nominal_domain::NominalDomainPolicy,
    violation: octet_lint_metadata::nominal_domain::WrapperViolation,
) {
    for confirmed in isolated_violations(policy, violation) {
        crate::diagnostics::emit_tiger_style_lint(
            cx,
            NEWTYPE_INVARIANT_BYPASS,
            span,
            violation_message(symbol, confirmed),
            LINT_NAME,
        );
    }
}

fn kamacite_refined_policy(
    contract: &super::kamacite_receipts::KamaciteDomainContract,
) -> octet_lint_metadata::nominal_domain::NominalDomainPolicy {
    octet_lint_metadata::nominal_domain::NominalDomainPolicy {
        domain_id: format!("kamacite.{}", contract.field_name),
        symbols: vec![contract.type_name.clone()],
        raw_representation: contract.raw_representation,
        core_scopes: Vec::new(),
        compatibility_scopes: Vec::new(),
        compatibility_required: false,
        wrapper_kind: octet_lint_metadata::nominal_domain::WrapperKind::RefinedNewtype,
        constructor_policy: octet_lint_metadata::nominal_domain::ConstructorPolicy::PrivateFallible,
    }
}

fn resolved_refined_policy<'a>(
    catalog: &'a octet_lint_metadata::nominal_domain::NominalDomainCatalog,
    kamacite: &super::kamacite_receipts::KamaciteDomainRegistry,
    symbol: &str,
    source: &str,
) -> Option<Cow<'a, octet_lint_metadata::nominal_domain::NominalDomainPolicy>> {
    if let Some(policy) = refined_core_policy(catalog, symbol, source) {
        return Some(Cow::Borrowed(policy));
    }
    kamacite.contract_for_type(symbol).map(|contract| Cow::Owned(kamacite_refined_policy(contract)))
}

fn direct_construction_message(contract: &super::kamacite_receipts::KamaciteDomainContract) -> String {
    match contract.pattern.as_deref() {
        Some(pattern) => format!(
            "direct construction of Kamacite validated newtype `{}` bypasses its `::new()`/`TryFrom` invariant check (pattern `{pattern}`)",
            contract.type_name,
        ),
        None => format!(
            "direct construction of Kamacite validated newtype `{}` bypasses its `::new()`/`TryFrom` invariant check",
            contract.type_name,
        ),
    }
}

fn is_direct_struct_construction(cx: &rustc_lint::LateContext<'_>, expr: &hir::Expr<'_>) -> bool {
    match expr.kind {
        hir::ExprKind::Struct(..) => true,
        hir::ExprKind::Call(callee, _) => {
            let hir::ExprKind::Path(qpath) = &callee.kind else {
                return false;
            };
            matches!(
                cx.qpath_res(qpath, callee.hir_id),
                hir::def::Res::Def(hir::def::DefKind::Ctor(hir::def::CtorOf::Struct, _), _)
            )
        }
        _ => false,
    }
}

fn is_validated_constructor_trait(trait_name: &str) -> bool {
    VALIDATED_CONSTRUCTOR_TRAITS.contains(&trait_name)
}

fn is_validated_constructor_method(method_name: &str) -> bool {
    VALIDATED_CONSTRUCTOR_METHODS.contains(&method_name)
}

fn is_inside_validated_constructor<'tcx>(
    cx: &rustc_lint::LateContext<'tcx>,
    hir_id: hir::HirId,
    target_adt_def_id: hir::def_id::DefId,
) -> bool {
    let body_owner = cx.tcx.hir_enclosing_body_owner(hir_id);
    let body_owner_def_id = body_owner.to_def_id();
    let parent_def_id = cx.tcx.parent(body_owner_def_id);
    let hir::def::DefKind::Impl { of_trait } = cx.tcx.def_kind(parent_def_id) else {
        return false;
    };
    let self_ty = cx.tcx.type_of(parent_def_id).instantiate_identity();
    let rustc_middle::ty::Adt(self_adt, _) = self_ty.kind() else {
        return false;
    };
    if self_adt.did() != target_adt_def_id {
        return false;
    }
    if of_trait {
        let trait_def_id = cx.tcx.impl_trait_ref(parent_def_id).instantiate_identity().def_id;
        return is_validated_constructor_trait(cx.tcx.item_name(trait_def_id).as_str());
    }
    if is_validated_constructor_method(cx.tcx.item_name(body_owner_def_id).as_str()) {
        return true;
    }
    if matches!(cx.tcx.def_kind(body_owner_def_id), hir::def::DefKind::AssocFn) {
        let output = cx.tcx.fn_sig(body_owner_def_id).instantiate_identity().skip_binder().output();
        if let rustc_middle::ty::Adt(ret_adt, _) = output.kind() {
            let ret_path = cx.tcx.def_path_str(ret_adt.did());
            if matches!(
                super::raw_domain_value::container_kind(&ret_path),
                super::raw_domain_value::ContainerKind::Result | super::raw_domain_value::ContainerKind::Optional
            ) {
                return true;
            }
        }
    }
    false
}

impl<'tcx> LateLintPass<'tcx> for NewtypeInvariantBypass {
    fn check_item(&mut self, cx: &rustc_lint::LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        if item.span.from_expansion() {
            return;
        }
        let source = source_path(cx, item.span);
        match &item.kind {
            hir::ItemKind::Struct(ident, _, fields) => {
                let symbol = ident.name.as_str();
                let Some(policy) = resolved_refined_policy(&self.catalog, &self.kamacite, symbol, &source) else {
                    return;
                };
                for field in fields.fields() {
                    let resolved = cx.tcx.type_of(field.def_id).instantiate_identity();
                    if cx.tcx.visibility(field.def_id).is_public()
                        && direct_raw_representation(cx, resolved) == Some(policy.raw_representation)
                    {
                        emit_violation(
                            cx,
                            field.span,
                            symbol,
                            policy.as_ref(),
                            octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField,
                        );
                    }
                }
            }
            hir::ItemKind::Impl(impl_block) => {
                let Some(symbol) = self_type_symbol(impl_block.self_ty) else {
                    return;
                };
                let Some(policy) = resolved_refined_policy(&self.catalog, &self.kamacite, &symbol, &source) else {
                    return;
                };
                if from_input_representation(cx, item, impl_block) == Some(policy.raw_representation) {
                    emit_violation(
                        cx,
                        item.span,
                        &symbol,
                        policy.as_ref(),
                        octet_lint_metadata::nominal_domain::WrapperViolation::UncheckedPrimitiveConversion,
                    );
                }
                if deref_target_representation(cx, impl_block) == Some(policy.raw_representation) {
                    emit_violation(
                        cx,
                        item.span,
                        &symbol,
                        policy.as_ref(),
                        octet_lint_metadata::nominal_domain::WrapperViolation::BoundaryErasingDeref,
                    );
                }
            }
            _ => {}
        }
    }

    fn check_expr(&mut self, cx: &rustc_lint::LateContext<'tcx>, expr: &'tcx hir::Expr<'tcx>) {
        if self.kamacite.is_empty() || expr.span.from_expansion() {
            return;
        }
        if !is_direct_struct_construction(cx, expr) {
            return;
        }
        let resolved_ty = cx.typeck_results().expr_ty(expr);
        let rustc_middle::ty::Adt(adt_def, _) = resolved_ty.kind() else {
            return;
        };
        let type_name = cx.tcx.item_name(adt_def.did());
        let Some(contract) = self.kamacite.contract_for_type(type_name.as_str()) else {
            return;
        };
        if is_inside_validated_constructor(cx, expr.hir_id, adt_def.did()) {
            return;
        }
        crate::diagnostics::emit_tiger_style_lint(
            cx,
            NEWTYPE_INVARIANT_BYPASS,
            expr.span,
            direct_construction_message(contract),
            LINT_NAME,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_facts_report_only_the_selected_bypass() {
        let catalog = octet_lint_metadata::nominal_domain::load_nominal_domain_catalog().expect("embedded catalog");
        let policy = catalog
            .domains
            .iter()
            .find(|domain| domain.domain_id == "mantle.dynamic-plan.unit-id")
            .expect("refined fixture policy");
        for violation in [
            octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField,
            octet_lint_metadata::nominal_domain::WrapperViolation::UncheckedPrimitiveConversion,
            octet_lint_metadata::nominal_domain::WrapperViolation::BoundaryErasingDeref,
            octet_lint_metadata::nominal_domain::WrapperViolation::MissingFallibleConstructor,
        ] {
            assert_eq!(isolated_violations(policy, violation), vec![violation]);
        }
    }

    #[test]
    fn refined_policy_selection_respects_scope_and_constructor_contract() {
        let catalog = octet_lint_metadata::nominal_domain::load_nominal_domain_catalog().expect("embedded catalog");

        assert!(refined_core_policy(&catalog, "UnitId", "crates/crunch-build/src/dynamic_plan.rs").is_some());
        assert!(refined_core_policy(&catalog, "UnitId", "crates/other/src/lib.rs").is_none());
        assert!(refined_core_policy(&catalog, "UnknownId", "crates/crunch-build/src/dynamic_plan.rs").is_none());
    }

    #[test]
    fn path_view_maps_to_path_storage_only_as_a_borrowed_view() {
        // No registered UI domain is `PathBuf`-backed, so pin the `Path` view mapping here.
        let path = Some(octet_lint_metadata::nominal_domain::RawRepresentation::Path);
        assert_eq!(owned_storage_representation("std::path::PathBuf"), path);
        assert_eq!(owned_storage_representation("std::path::Path"), None);
        assert_eq!(borrowed_view_representation("std::path::Path"), path);
        assert_eq!(borrowed_view_representation("std::path::PathBuf"), None);
        assert_eq!(borrowed_view_representation("std::string::String"), None);
    }

    #[test]
    fn kamacite_registered_newtypes_merge_into_refined_policy_and_format_bypass_message() {
        let catalog = octet_lint_metadata::nominal_domain::load_nominal_domain_catalog().expect("embedded catalog");
        let mut kamacite = super::super::kamacite_receipts::KamaciteDomainRegistry::default();
        kamacite
            .extend_from_json(
                r#"{
                    "passed": true,
                    "receipt": {
                        "schema_version": "kamacite.domain-types-codegen.v1",
                        "contracts": [
                            { "type_name": "Blake3Hex", "pattern": "^[0-9a-f]{64}$" }
                        ]
                    }
                }"#,
            )
            .expect("load kamacite receipt");

        let policy = resolved_refined_policy(&catalog, &kamacite, "Blake3Hex", "crates/any/src/lib.rs")
            .expect("kamacite type should resolve to a refined policy");
        assert_eq!(policy.wrapper_kind, octet_lint_metadata::nominal_domain::WrapperKind::RefinedNewtype);
        assert_eq!(policy.constructor_policy, octet_lint_metadata::nominal_domain::ConstructorPolicy::PrivateFallible);
        assert_eq!(
            isolated_violations(
                policy.as_ref(),
                octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField
            ),
            vec![octet_lint_metadata::nominal_domain::WrapperViolation::PublicInnerField]
        );

        let contract = kamacite.contract_for_type("Blake3Hex").expect("Blake3Hex contract");
        let msg = direct_construction_message(contract);
        assert!(msg.contains("Blake3Hex"), "message missing type name: {msg}");
        assert!(msg.contains("^[0-9a-f]{64}$"), "message missing pattern: {msg}");
        assert!(is_validated_constructor_trait("TryFrom"));
        assert!(!is_validated_constructor_trait("From"));
        assert!(is_validated_constructor_method("new"));
        assert!(!is_validated_constructor_method("from_raw_unchecked"));
    }
}
