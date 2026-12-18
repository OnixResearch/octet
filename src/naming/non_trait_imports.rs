use rustc_hir as hir;
use rustc_hir::def::DefKind;
use rustc_hir::def::Res;
use rustc_lint::LateContext;
use rustc_lint::LateLintPass;
use rustc_lint::LintContext;
use rustc_lint::declare_tool_lint;
use rustc_lint::impl_lint_pass;
use rustc_span::Ident;

use crate::config::IndexableLintExceptions;
use crate::diagnostics::emit_tiger_style_lint;
use crate::naming::indexable_exceptions::is_canonical_rustc_private_alias;
use crate::naming::indexable_exceptions::is_generated_source_span;

const PRELUDE_SEGMENT: &str = "prelude";

declare_tool_lint! {
    /// Detects non-trait `use` imports that hide the searchable owner path.
    /// Prefer qualified owner paths at the use site unless the import is a
    /// trait brought into scope for method resolution or a public re-export.
    pub tigerstyle::NON_TRAIT_IMPORTS,
    Warn,
    "non-trait item imported into local scope"
}

pub struct NonTraitImports {
    exceptions: IndexableLintExceptions,
    workspace_root: std::path::PathBuf,
}

impl NonTraitImports {
    pub fn new(exceptions: IndexableLintExceptions) -> Self {
        Self {
            exceptions,
            workspace_root: crate::source::workspace_root(),
        }
    }
}

impl_lint_pass!(NonTraitImports => [NON_TRAIT_IMPORTS]);

fn path_segments(path: &hir::UsePath<'_>) -> Vec<String> {
    path.segments
        .iter()
        .map(|segment| segment.ident.name.as_str().to_owned())
        .filter(|segment| !segment.is_empty())
        .collect()
}

fn combine_segments(prefix: &[String], path: &hir::UsePath<'_>) -> Vec<String> {
    let mut combined = prefix.to_vec();
    for segment in path_segments(path) {
        if segment == "self" && !combined.is_empty() {
            continue;
        }
        combined.push(segment);
    }
    combined
}

fn is_prelude(segments: &[String]) -> bool {
    segments.iter().any(|segment| segment == PRELUDE_SEGMENT)
}

fn is_trait_res(res: Option<Res>) -> bool {
    matches!(res, Some(Res::Def(DefKind::Trait | DefKind::TraitAlias, _)))
}

fn is_derive_macro_res(res: Option<Res>) -> bool {
    matches!(
        res,
        Some(Res::Def(DefKind::Macro(kinds), _)) if kinds == rustc_hir::def::MacroKinds::DERIVE
    )
}

/// A trait import may also bring in the same-named derive macro (`std::hash::Hash`,
/// `serde::Serialize`); it still imports the trait for method resolution.
fn imports_trait(path: &hir::UsePath<'_>) -> bool {
    is_trait_res(path.res.type_ns)
        && path.res.value_ns.is_none()
        && (path.res.macro_ns.is_none() || is_derive_macro_res(path.res.macro_ns))
}

fn imported_name(segments: &[String], ident: Ident) -> String {
    let source = segments.last().cloned().unwrap_or_else(|| ident.name.as_str().to_owned());
    if ident.name.as_str() == source {
        source
    } else {
        format!("{source} as {}", ident.name)
    }
}

impl NonTraitImports {
    fn check_use_tree(
        &self,
        cx: &LateContext<'_>,
        item: &hir::Item<'_>,
        tree: &hir::UseTree<'_>,
        prefix: &[String],
        is_nested: bool,
    ) {
        let segments = combine_segments(prefix, tree.prefix);
        match tree.kind {
            hir::UseKind::Single(ident) => {
                let span = if is_nested {
                    tree.prefix.span.to(ident.span)
                } else {
                    item.span
                };
                if is_prelude(&segments)
                    || imports_trait(tree.prefix)
                    || is_canonical_rustc_private_alias(&segments, ident.name.as_str(), self.exceptions)
                {
                    return;
                }

                let name = imported_name(&segments, ident);
                emit_tiger_style_lint(
                    cx,
                    NON_TRAIT_IMPORTS,
                    span,
                    format!(
                        "non-trait import `{name}` hides the owner path; prefer the qualified path at the use site"
                    ),
                    "non_trait_imports",
                );
            }
            hir::UseKind::Glob => {}
            hir::UseKind::Nested { items } => {
                for (child, _, _) in items {
                    self.check_use_tree(cx, item, child, &segments, true);
                }
            }
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for NonTraitImports {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        let hir::ItemKind::Use(tree) = item.kind else {
            return;
        };

        if item.span.from_expansion()
            || is_generated_source_span(cx.sess().source_map(), item.span, &self.workspace_root, self.exceptions)
            || cx.tcx.visibility(item.owner_id.def_id).is_public()
        {
            return;
        }

        self.check_use_tree(cx, item, &tree, &[], false);
    }
}
