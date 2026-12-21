use rustc_errors::Applicability;
use rustc_hir as hir;
use rustc_hir::def::Res;
use rustc_hir::intravisit::Visitor;
use rustc_hir::intravisit::walk_expr;
use rustc_lint::LateContext;
use rustc_lint::LateLintPass;
use rustc_lint::LintContext;
use rustc_middle::hir::nested_filter::OnlyBodies;
use rustc_middle::ty;
use rustc_session::declare_lint_pass;
use rustc_session::declare_tool_lint;
use rustc_span::Symbol;

use crate::diagnostics::LintSuggestion;
use crate::diagnostics::emit_tiger_style_lint_with_suggestion;
use crate::test_context;

declare_tool_lint! {
    /// Detects function parameters that borrow owned standard containers.
    /// Tiger Style prefers the most general borrowed argument type when a
    /// signature does not need ownership, capacity, or exact owned type identity.
    pub tigerstyle::BORROWED_ARGUMENT_TYPES,
    Warn,
    "borrowed owned-container argument type"
}

declare_lint_pass!(BorrowedArgumentTypes => [BORROWED_ARGUMENT_TYPES]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum BorrowedKind {
    StringToStr,
    VecToSlice,
    PathBufToPath,
}

struct BorrowedArgumentCandidate {
    span: rustc_span::Span,
    found: String,
    replacement: String,
    kind: BorrowedKind,
}

fn path_ends_with(path: &[Symbol], suffix: &[&str]) -> bool {
    path.len() >= suffix.len()
        && path[path.len() - suffix.len()..]
            .iter()
            .copied()
            .eq(suffix.iter().map(|segment| Symbol::intern(segment)))
}

fn borrowed_replacement(cx: &LateContext<'_>, ty: &hir::Ty<'_>) -> Option<BorrowedArgumentCandidate> {
    let hir::TyKind::Ref(_, borrowed) = &ty.kind else {
        return None;
    };
    // `&mut Vec<T>`/`&mut String`/`&mut PathBuf` need the owned container's
    // growth API (`push`, `push_str`, ...), which the borrowed forms lack.
    if borrowed.mutbl.is_mut() {
        return None;
    }
    let hir::TyKind::Path(hir::QPath::Resolved(_, path)) = &borrowed.ty.kind else {
        return None;
    };
    let hir::def::Res::Def(_, def_id) = path.res else {
        return None;
    };

    let def_path = cx.get_def_path(def_id);
    if path_ends_with(&def_path, &["string", "String"]) {
        return Some(BorrowedArgumentCandidate {
            span: borrowed.ty.span,
            found: "&String".to_owned(),
            replacement: "str".to_owned(),
            kind: BorrowedKind::StringToStr,
        });
    }
    if path_ends_with(&def_path, &["vec", "Vec"]) {
        let snippet = cx.sess().source_map().span_to_snippet(borrowed.ty.span).ok()?;
        let inner_start = snippet.find("Vec<")? + "Vec<".len();
        let inner = snippet[inner_start..].strip_suffix('>')?;
        return Some(BorrowedArgumentCandidate {
            span: borrowed.ty.span,
            found: format!("&{snippet}"),
            replacement: format!("[{inner}]"),
            kind: BorrowedKind::VecToSlice,
        });
    }
    if path_ends_with(&def_path, &["path", "PathBuf"]) {
        return Some(BorrowedArgumentCandidate {
            span: borrowed.ty.span,
            found: "&PathBuf".to_owned(),
            replacement: "Path".to_owned(),
            kind: BorrowedKind::PathBufToPath,
        });
    }

    None
}

/// Checks whether every use of `param_local` in the function body is a method
/// call valid on the borrowed slice/str target type (`&str` / `&[T]`).
struct BorrowedParamUseChecker<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    typeck: &'tcx ty::TypeckResults<'tcx>,
    param_local: hir::HirId,
    kind: BorrowedKind,
    safe: bool,
}

impl<'tcx> BorrowedParamUseChecker<'_, 'tcx> {
    fn method_valid_on_borrowed_target(&self, call_expr: &hir::Expr<'tcx>, method_name: &str) -> bool {
        if let Some(def_id) = self.typeck.type_dependent_def_id(call_expr.hir_id)
            && let Some(impl_did) = self.cx.tcx.inherent_impl_of_assoc(def_id)
        {
            let self_ty = self.cx.tcx.type_of(impl_did).instantiate_identity();
            match (self.kind, self_ty.kind()) {
                (BorrowedKind::StringToStr, ty::Str) | (BorrowedKind::VecToSlice, ty::Slice(_)) => return true,
                _ => {}
            }
        }
        match self.kind {
            BorrowedKind::StringToStr => matches!(method_name, "len" | "is_empty" | "as_bytes" | "as_ptr"),
            BorrowedKind::VecToSlice => matches!(method_name, "len" | "is_empty" | "as_ptr"),
            BorrowedKind::PathBufToPath => false,
        }
    }
}

impl<'tcx> Visitor<'tcx> for BorrowedParamUseChecker<'_, 'tcx> {
    type NestedFilter = OnlyBodies;

    fn maybe_tcx(&mut self) -> ty::TyCtxt<'tcx> {
        self.cx.tcx
    }

    fn visit_expr(&mut self, expr: &'tcx hir::Expr<'tcx>) {
        if !self.safe {
            return;
        }
        if let hir::ExprKind::Path(hir::QPath::Resolved(None, path)) = &expr.kind
            && path.res == Res::Local(self.param_local)
        {
            if expr.span.from_expansion() {
                self.safe = false;
                return;
            }
            let parent = self.cx.tcx.parent_hir_node(expr.hir_id);
            let is_safe_call = matches!(
                parent,
                hir::Node::Expr(parent_expr)
                    if matches!(
                        &parent_expr.kind,
                        hir::ExprKind::MethodCall(segment, receiver, _, _)
                            if receiver.hir_id == expr.hir_id
                                && self.method_valid_on_borrowed_target(parent_expr, segment.ident.name.as_str())
                    )
            );
            if !is_safe_call {
                self.safe = false;
                return;
            }
        }
        walk_expr(self, expr);
    }
}

fn suggestion_applicability<'tcx>(
    cx: &LateContext<'tcx>,
    owner_def_id: hir::def_id::LocalDefId,
    body_id: hir::BodyId,
    param_index: usize,
    kind: BorrowedKind,
) -> Applicability {
    if kind == BorrowedKind::PathBufToPath || cx.tcx.visibility(owner_def_id).is_public() {
        return Applicability::MaybeIncorrect;
    }
    let body = cx.tcx.hir_body(body_id);
    let Some(param) = body.params.get(param_index) else {
        return Applicability::MaybeIncorrect;
    };
    let hir::PatKind::Binding(hir::BindingMode::NONE, param_local, _, None) = param.pat.kind else {
        return Applicability::MaybeIncorrect;
    };
    let typeck = cx.tcx.typeck(owner_def_id);
    let mut checker = BorrowedParamUseChecker {
        cx,
        typeck,
        param_local,
        kind,
        safe: true,
    };
    checker.visit_expr(body.value);
    if checker.safe {
        Applicability::MachineApplicable
    } else {
        Applicability::MaybeIncorrect
    }
}

/// Foreign-callable signatures keep their exact parameter types. `extern fn` without an ABI
/// string is the C ABI, and an `extern "C" fn` parameter type does not change the item's ABI.
fn signature_is_extern(sig: &hir::FnSig<'_>) -> bool {
    sig.header.abi != rustc_abi::ExternAbi::Rust
}

fn lint_decl<'tcx>(
    cx: &LateContext<'tcx>,
    owner_def_id: hir::def_id::LocalDefId,
    hir_id: hir::HirId,
    report_span: rustc_span::Span,
    sig: &hir::FnSig<'tcx>,
    body_id: hir::BodyId,
) {
    if signature_is_extern(sig) || test_context::late_hir_id_is_in_test_context(cx, hir_id, report_span) {
        return;
    }

    for (param_index, input) in sig.decl.inputs.iter().enumerate() {
        let Some(candidate) = borrowed_replacement(cx, input) else {
            continue;
        };
        let suggested_type = format!("&{}", candidate.replacement);
        let message = format!(
            "parameter uses `{}`; accept `{suggested_type}` unless ownership, capacity, or exact owned type identity is required",
            candidate.found
        );
        let applicability = suggestion_applicability(cx, owner_def_id, body_id, param_index, candidate.kind);
        emit_tiger_style_lint_with_suggestion(
            cx,
            BORROWED_ARGUMENT_TYPES,
            report_span,
            message,
            "borrowed_argument_types",
            LintSuggestion::Single {
                span: candidate.span,
                message: format!("replace `{}` with `{suggested_type}`", candidate.found),
                replacement: candidate.replacement,
                applicability,
            },
        );
        return;
    }
}

impl<'tcx> LateLintPass<'tcx> for BorrowedArgumentTypes {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        let hir::ItemKind::Fn { sig, body, .. } = &item.kind else {
            return;
        };
        lint_decl(cx, item.owner_id.def_id, item.hir_id(), item.span, sig, *body);
    }

    fn check_impl_item(&mut self, cx: &LateContext<'tcx>, impl_item: &'tcx hir::ImplItem<'tcx>) {
        let hir::ImplItemKind::Fn(sig, body) = &impl_item.kind else {
            return;
        };
        let parent_hir_id = cx.tcx.local_def_id_to_hir_id(cx.tcx.local_parent(impl_item.owner_id.def_id));
        let hir::Node::Item(parent_item) = cx.tcx.hir_node(parent_hir_id) else {
            return;
        };
        let hir::ItemKind::Impl(impl_block) = &parent_item.kind else {
            return;
        };
        if impl_block.of_trait.is_some() {
            return;
        }

        lint_decl(cx, impl_item.owner_id.def_id, impl_item.hir_id(), impl_item.span, sig, *body);
    }
}
