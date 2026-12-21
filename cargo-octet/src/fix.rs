use std::collections::BTreeMap;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use crate::cap_fs::ArtifactRoot;
use crate::cap_fs::RootEntryKind;
use crate::cap_fs::RootRelativePath;
use crate::cli::FixArgs;
use crate::cli::OutputFormat;

pub(crate) const EXPECTED_PLAN_SCHEMA: &str = "octet.seams.rustfix-plan.v1";
pub(crate) const FIX_OUTPUT_SCHEMA: &str = "octet.fix.v1";
const MAX_PLAN_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
struct RustfixReplacementInput {
    path: String,
    #[serde(default)]
    repo: String,
    #[serde(default)]
    rule_id: String,
    byte_start: usize,
    byte_end: usize,
    replacement: String,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
struct RustfixPlanInput {
    schema: String,
    replacements: Vec<RustfixReplacementInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct FixFileOutcome {
    path: String,
    edits_applied: usize,
    bytes_before: usize,
    bytes_after: usize,
    syntax_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct FixReport {
    schema: &'static str,
    dry_run: bool,
    files_modified: usize,
    edits_applied: usize,
    files: Vec<FixFileOutcome>,
}

struct PreparedFileEdit {
    relative: RootRelativePath,
    display_path: String,
    original_len: usize,
    patched: String,
    edits_applied: usize,
    syntax_verified: bool,
}

pub fn run(args: &FixArgs) -> Result<i32, String> {
    let plan = read_and_parse_plan(&args.plan)?;
    let root = ArtifactRoot::open_existing(&args.root)
        .map_err(|error| format!("open fix root `{}`: {error}", args.root.display()))?;

    let prepared = prepare_plan_edits(&root, &args.root, &plan)?;

    if !args.dry_run {
        for edit in &prepared {
            root.write_atomic(&edit.relative, edit.patched.as_bytes())
                .map_err(|error| format!("write `{}` atomically: {error}", edit.display_path))?;
        }
    }

    let report = build_report(args.dry_run, &prepared);
    let rendered = render_report(&report, args.output_format)?;
    print!("{rendered}");
    Ok(0)
}

fn read_and_parse_plan(plan_path: &Path) -> Result<RustfixPlanInput, String> {
    let file_name = plan_path
        .file_name()
        .ok_or_else(|| format!("rustfix plan path `{}` has no file name", plan_path.display()))?;
    let parent = match plan_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let parent_root = ArtifactRoot::open_existing(parent)
        .map_err(|error| format!("open rustfix plan directory `{}`: {error}", parent.display()))?;
    let relative = RootRelativePath::current().join_child(file_name)?;
    match parent_root.entry_kind_optional(&relative)? {
        Some(RootEntryKind::File) => {}
        Some(RootEntryKind::Symlink) => {
            return Err(format!("refusing to read symlinked rustfix plan `{}`", plan_path.display()));
        }
        Some(kind) => {
            return Err(format!("rustfix plan `{}` is not a regular file ({kind:?})", plan_path.display()));
        }
        None => {
            return Err(format!("rustfix plan `{}` does not exist", plan_path.display()));
        }
    }

    let bytes = parent_root
        .read_bounded(&relative, MAX_PLAN_BYTES)
        .map_err(|error| format!("read rustfix plan `{}`: {error}", plan_path.display()))?;
    let plan: RustfixPlanInput = serde_json::from_slice(&bytes)
        .map_err(|error| format!("parse rustfix plan `{}`: {error}", plan_path.display()))?;

    if plan.schema != EXPECTED_PLAN_SCHEMA {
        return Err(format!(
            "unsupported rustfix plan schema `{}`; expected `{EXPECTED_PLAN_SCHEMA}`",
            plan.schema
        ));
    }

    Ok(plan)
}

fn prepare_plan_edits(
    root: &ArtifactRoot,
    root_display: &Path,
    plan: &RustfixPlanInput,
) -> Result<Vec<PreparedFileEdit>, String> {
    let mut grouped: BTreeMap<String, (RootRelativePath, Vec<&RustfixReplacementInput>)> = BTreeMap::new();

    for replacement in &plan.replacements {
        let relative = validate_target_path(root, root_display, &replacement.path)?;
        let display_path = relative.display();
        grouped
            .entry(display_path)
            .or_insert_with(|| (relative, Vec::new()))
            .1
            .push(replacement);
    }

    let mut prepared = Vec::with_capacity(grouped.len());
    for (display_path, (relative, edits)) in grouped {
        let original = root
            .read_to_string(&relative)
            .map_err(|error| format!("read `{display_path}`: {error}"))?;
        let patched = apply_file_replacements(&display_path, &original, &edits)?;
        let syntax_verified = verify_file_syntax(&display_path, relative.as_path(), &patched)?;
        prepared.push(PreparedFileEdit {
            relative,
            display_path,
            original_len: original.len(),
            patched,
            edits_applied: edits.len(),
            syntax_verified,
        });
    }

    Ok(prepared)
}

fn validate_target_path(
    root: &ArtifactRoot,
    root_display: &Path,
    raw_path: &str,
) -> Result<RootRelativePath, String> {
    let relative = RootRelativePath::new(raw_path).map_err(|error| {
        format!(
            "invalid target path `{raw_path}` under root `{}`: {error}",
            root_display.display()
        )
    })?;

    let mut prefix = PathBuf::new();
    let components: Vec<_> = relative.as_path().components().collect();
    if components.is_empty() {
        return Err(format!("invalid empty target path `{raw_path}`"));
    }

    for (index, component) in components.iter().enumerate() {
        let Component::Normal(segment) = component else {
            return Err(format!(
                "target path `{raw_path}` contains disallowed path component under root `{}`",
                root_display.display()
            ));
        };
        prefix.push(segment);
        let prefix_rel = RootRelativePath::new(&prefix)?;
        let is_last = index + 1 == components.len();
        match root.entry_kind_optional(&prefix_rel)? {
            Some(RootEntryKind::Symlink) => {
                return Err(format!(
                    "refusing to follow symlink `{}` while resolving `{raw_path}` under root `{}`",
                    prefix_rel.display(),
                    root_display.display()
                ));
            }
            Some(RootEntryKind::File) if is_last => {}
            Some(RootEntryKind::Dir) if !is_last => {}
            Some(kind) => {
                return Err(format!(
                    "target path `{}` under root `{}` has unexpected entry kind `{kind:?}`",
                    prefix_rel.display(),
                    root_display.display()
                ));
            }
            None => {
                return Err(format!(
                    "target path `{raw_path}` does not exist under root `{}`",
                    root_display.display()
                ));
            }
        }
    }

    Ok(relative)
}

fn apply_file_replacements(
    display_path: &str,
    original: &str,
    edits: &[&RustfixReplacementInput],
) -> Result<String, String> {
    let mut ordered: Vec<&RustfixReplacementInput> = edits.to_vec();
    for edit in &ordered {
        if edit.byte_start > edit.byte_end {
            return Err(format!(
                "inverted byte span {}..{} in `{display_path}`",
                edit.byte_start, edit.byte_end
            ));
        }
        if edit.byte_end > original.len() {
            return Err(format!(
                "byte span {}..{} out of bounds for `{display_path}` (len {})",
                edit.byte_start,
                edit.byte_end,
                original.len()
            ));
        }
        if !original.is_char_boundary(edit.byte_start) || !original.is_char_boundary(edit.byte_end) {
            return Err(format!(
                "byte span {}..{} is not on UTF-8 character boundaries in `{display_path}`",
                edit.byte_start, edit.byte_end
            ));
        }
    }

    ordered.sort_by_key(|edit| (edit.byte_start, edit.byte_end));
    for pair in ordered.windows(2) {
        let prev = pair[0];
        let curr = pair[1];
        if curr.byte_start < prev.byte_end
            || (curr.byte_start == prev.byte_start && curr.byte_end == prev.byte_end)
        {
            return Err(format!(
                "overlapping byte spans {}..{} and {}..{} in `{display_path}`",
                prev.byte_start, prev.byte_end, curr.byte_start, curr.byte_end
            ));
        }
    }

    let mut patched = original.to_owned();
    for edit in ordered.into_iter().rev() {
        patched.replace_range(edit.byte_start..edit.byte_end, &edit.replacement);
    }

    Ok(patched)
}

fn verify_file_syntax(display_path: &str, relative: &Path, content: &str) -> Result<bool, String> {
    match relative.extension().and_then(|ext| ext.to_str()) {
        Some("rs") => {
            syn::parse_file(content).map_err(|error| {
                format!("Rust syntax validation failed for `{display_path}` after applying fixes: {error}")
            })?;
            Ok(true)
        }
        Some("ncl") => {
            vein_core::nickel_drift::validate_nickel_syntax(content).map_err(|error| {
                format!("Nickel syntax validation failed for `{display_path}` after applying fixes: {error}")
            })?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn build_report(dry_run: bool, prepared: &[PreparedFileEdit]) -> FixReport {
    let files: Vec<FixFileOutcome> = prepared
        .iter()
        .map(|edit| FixFileOutcome {
            path: edit.display_path.clone(),
            edits_applied: edit.edits_applied,
            bytes_before: edit.original_len,
            bytes_after: edit.patched.len(),
            syntax_verified: edit.syntax_verified,
        })
        .collect();
    let edits_applied = files.iter().map(|file| file.edits_applied).sum();
    FixReport {
        schema: FIX_OUTPUT_SCHEMA,
        dry_run,
        files_modified: files.len(),
        edits_applied,
        files,
    }
}

fn render_report(report: &FixReport, format: OutputFormat) -> Result<String, String> {
    match format {
        OutputFormat::Json => {
            let mut rendered = serde_json::to_string_pretty(report)
                .map_err(|error| format!("serialize fix report: {error}"))?;
            rendered.push('\n');
            Ok(rendered)
        }
        OutputFormat::Human => {
            let mut out = String::new();
            if report.dry_run {
                out.push_str(&format!(
                    "dry-run: validated {} edit(s) across {} file(s) (no files written)\n",
                    report.edits_applied, report.files_modified
                ));
            } else {
                out.push_str(&format!(
                    "applied {} edit(s) across {} file(s)\n",
                    report.edits_applied, report.files_modified
                ));
            }
            for file in &report.files {
                out.push_str(&format!("  {} ({} edit(s))\n", file.path, file.edits_applied));
            }
            Ok(out)
        }
        OutputFormat::Sarif => Err("`cargo octet fix` supports `--output-format human|json` only".to_owned()),
    }
}
