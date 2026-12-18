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

/// Whole words that document a compatibility alias; `incompatible` does not count.
const COMPATIBILITY_WORDS: &[&str] = &["compat", "compatibility"];
const PRELUDE_SEGMENT: &str = "prelude";
const UNDERSCORE_IMPORT: &str = "_";

declare_tool_lint! {
    /// Detects `use ... as ...` imports that hide the original searchable name.
    /// Trait imports renamed to `_` for method resolution and documented public
    /// compatibility aliases are intentionally allowed.
    pub tigerstyle::RENAMED_IMPORTS,
    Warn,
    "renamed import hides the original searchable name"
}

pub struct RenamedImports {
    exceptions: IndexableLintExceptions,
    workspace_root: std::path::PathBuf,
}

impl RenamedImports {
    pub fn new(exceptions: IndexableLintExceptions) -> Self {
        Self {
            exceptions,
            workspace_root: crate::source::workspace_root(),
        }
    }
}

impl_lint_pass!(RenamedImports => [RENAMED_IMPORTS]);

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

fn source_name(segments: &[String], ident: Ident) -> String {
    segments.last().cloned().unwrap_or_else(|| ident.name.as_str().to_owned())
}

fn is_prelude(segments: &[String]) -> bool {
    segments.iter().any(|segment| segment == PRELUDE_SEGMENT)
}

fn is_trait_res(res: Option<Res>) -> bool {
    matches!(res, Some(Res::Def(DefKind::Trait | DefKind::TraitAlias, _)))
}

fn imports_only_trait(path: &hir::UsePath<'_>) -> bool {
    is_trait_res(path.res.type_ns) && path.res.value_ns.is_none() && path.res.macro_ns.is_none()
}

impl RenamedImports {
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
                if is_prelude(&segments) {
                    return;
                }

                let source = source_name(&segments, ident);
                let alias = ident.name.as_str();
                if alias == source {
                    return;
                }

                if alias == UNDERSCORE_IMPORT && imports_only_trait(tree.prefix) {
                    return;
                }

                if is_canonical_rustc_private_alias(&segments, alias, self.exceptions) {
                    return;
                }

                if cx.tcx.visibility(item.owner_id.def_id).is_public()
                    && crate::naming::indexable_exceptions::item_documentation_mentions(cx, item, COMPATIBILITY_WORDS)
                {
                    return;
                }

                let span = if is_nested {
                    tree.prefix.span.to(ident.span)
                } else {
                    item.span
                };
                emit_tiger_style_lint(
                    cx,
                    RENAMED_IMPORTS,
                    span,
                    format!("renamed import `{source} as {alias}` hides the original searchable name"),
                    "renamed_imports",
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

impl<'tcx> LateLintPass<'tcx> for RenamedImports {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        let hir::ItemKind::Use(tree) = item.kind else {
            return;
        };

        if item.span.from_expansion()
            || is_generated_source_span(cx.sess().source_map(), item.span, &self.workspace_root, self.exceptions)
        {
            return;
        }

        self.check_use_tree(cx, item, &tree, &[], false);
    }
}
