//! Tier-0 `<10ms` pure-`syn` single-file guard (`cargo octet guard`).
//!
//! Runs zero `rustc`, zero `nightly`, and zero `dylint-driver` for instant local and
//! `PreToolUse` enforcement on `.rs` and `.ncl` files.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

use serde::Deserialize;
use serde::Serialize;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::visit::{self};
use vein_core::nickel_drift::find_nickel_contract_drifts;
use vein_core::nickel_drift::plan_nickel_regex_repair;
use vein_core::nickel_drift::validate_nickel_syntax;
use vein_core::semantic_drift::DriftRelation;

pub const GUARD_SCHEMA_VERSION: &str = "octet.guard.v1";
pub const GUARD_BATCH_SCHEMA_VERSION: &str = "octet.guard.batch.v1";

pub const RULE_NO_UNWRAP: &str = "octet.guard.no_unwrap";
pub const RULE_NO_EXPECT: &str = "octet.guard.no_expect";
pub const RULE_NO_PANIC: &str = "octet.guard.no_panic";
pub const RULE_NO_TODO: &str = "octet.guard.no_todo";
pub const RULE_UNJUSTIFIED_ALLOW: &str = "octet.guard.unjustified_allow";
pub const RULE_COMPOUND_ASSERTION: &str = "octet.guard.compound_assertion";
pub const RULE_FUNCTION_LENGTH: &str = "octet.guard.function_length";
pub const RULE_TOO_MANY_PARAMETERS: &str = "octet.guard.too_many_parameters";
pub const RULE_RAW_BOOL_PARAMETER: &str = "octet.guard.raw_bool_parameter";
pub const RULE_NESTED_CONDITIONALS: &str = "octet.guard.nested_conditionals";
pub const RULE_IMPURE_CORE_IO: &str = "octet.guard.impure_core_io";
pub const RULE_AMBIENT_CLOCK: &str = "octet.guard.ambient_clock";
pub const RULE_RAW_DOMAIN_STRING_FIELD: &str = "octet.seams.raw_domain_string_field";
pub const RULE_RAW_QUANTITY_PRIMITIVE: &str = "octet.guard.raw_quantity_primitive";
pub const RULE_NICKEL_DRIFT: &str = "octet.guard.nickel_drift";
pub const RULE_NICKEL_SYNTAX: &str = "octet.guard.nickel_syntax";
pub const RULE_NICKEL_BARE_QUANTITY: &str = "octet.guard.nickel_bare_quantity";
pub const RULE_NSSA_MISSING_PRECONDITION: &str = "octet.guard.nssa_missing_precondition";
pub const RULE_NSSA_UNBOUNDED_LOOP: &str = "octet.guard.nssa_unbounded_loop";
pub const RULE_NSSA_FORBIDDEN_CONSTRUCT: &str = "octet.guard.nssa_forbidden_construct";

const MAX_FUNCTION_LINES: usize = 70;
const MAX_FUNCTION_PARAMS: usize = 7;
const MAX_CONDITIONAL_DEPTH: usize = 4;
const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SIBLING_NICKEL_FILES: usize = 32;
const MAX_SIBLING_NICKEL_BYTES: usize = 256 * 1024;
const MAX_KAMACITE_RECEIPT_BYTES: usize = 16 * 1024 * 1024;
const KAMACITE_DOMAIN_TYPES_SCHEMA: &str = "kamacite.domain-types-codegen.v1";
pub const KAMACITE_QUANTITIES_SCHEMA: &str = "kamacite.quantities-codegen.v1";
pub const MNEME_COMPILED_GUARDS_SCHEMA: &str = "mneme-compiled-guards.v1";
const TARGET_NICKEL_REPO: &str = "<guard-target>";
const BUILTIN_NICKEL_REPO: &str = "octet-builtin";
const BUILTIN_NICKEL_PATH: &str = "builtin/canonical-contracts.ncl";
const SIBLING_NICKEL_REPO: &str = "sibling";

const BUILTIN_NICKEL_BASELINES: &str = r#"
let Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-f]{64}$" s) in
let Sha256Hex = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-f]{64}$" s) in
let GitRevision = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-f]{7,40}$" s) in
let CommitSha = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-f]{40}$" s) in
let RepoSlug = std.contract.from_predicate (fun s => std.string.is_match "^[a-z0-9][a-z0-9._-]{0,127}$" s) in
let ChangeSlug = std.contract.from_predicate (fun s => std.string.is_match "^[a-z0-9][a-z0-9-]{0,63}$" s) in
let StableId = std.contract.from_predicate (fun s => std.string.is_match "^[a-z0-9][a-z0-9._:-]{0,127}$" s) in
{}
"#;

pub const HELP_TEXT: &str = "Tier-0 pure-syn guard (<10ms, zero rustc/dylint)

Usage:
  cargo octet guard [PATHS...] [--changed-only] [--diff-base REV] [--stdin] [--pure-core] [--kamacite-receipt PATH]... [--quantity-receipt PATH]... [--daemon-socket PATH] [--fix] [--fail-on-findings] [--fail-on-errors] [--output-format human|json]

Options:
  --changed-only              Scan git-changed and untracked .rs/.ncl/.nssa files (defaults --diff-base to HEAD)
  --diff-base REV             Base git revision for --changed-only (default: HEAD)
  --stdin                     Read source from stdin using single <FILE> as logical path (rejects --fix/--changed-only)
  --pure-core                 Enable FCIS pure-core I/O and ambient-clock checks (auto for *-core/ and dylint.toml core_source_scopes)
  --kamacite-receipt PATH     Register Kamacite domain newtypes from a receipt JSON (repeatable)
  --quantity-receipt PATH     Register Kamacite quantity newtypes from a quantities receipt JSON (repeatable)
  --daemon-socket PATH        Forward request to a resident `cargo octet daemon` Unix socket (falls back locally if unreachable)
  --fix                       Atomically apply deterministic suggested fixes after syntax validation
  --fail-on-findings          Exit 1 when one or more findings (errors or warnings) are reported
  --fail-on-errors            Exit 1 when one or more error-severity findings are reported
  --output-format human|json  Output format (default: human)
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardOutputFormat {
    Human,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardArgs {
    pub files: Vec<PathBuf>,
    pub changed_only: bool,
    pub diff_base: Option<String>,
    pub stdin: bool,
    pub pure_core: bool,
    pub kamacite_receipts: Vec<PathBuf>,
    pub quantity_receipts: Vec<PathBuf>,
    pub daemon_socket: Option<PathBuf>,
    pub fix: bool,
    pub fail_on_findings: bool,
    pub fail_on_errors: bool,
    pub output_format: GuardOutputFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardBatchReport {
    pub schema: String,
    pub files_scanned: usize,
    pub elapsed_ms: u64,
    pub finding_count: usize,
    pub error_count: usize,
    pub applied_fixes: usize,
    pub files: Vec<GuardReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardSuggestedFix {
    pub byte_start: usize,
    pub byte_end: usize,
    pub replacement: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_import: Option<String>,
    pub auto_apply: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardFinding {
    pub rule_id: String,
    pub severity: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub witness: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fix: Option<GuardSuggestedFix>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardReport {
    pub schema: String,
    pub file: String,
    pub elapsed_ms: u64,
    pub finding_count: usize,
    pub applied_fixes: usize,
    pub findings: Vec<GuardFinding>,
}

pub fn parse_cli(args: &[String]) -> Result<GuardArgs, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut changed_only = false;
    let mut diff_base: Option<String> = None;
    let mut stdin = false;
    let mut pure_core = false;
    let mut kamacite_receipts: Vec<PathBuf> = Vec::new();
    let mut quantity_receipts: Vec<PathBuf> = Vec::new();
    let mut daemon_socket: Option<PathBuf> = None;
    let mut fix = false;
    let mut fail_on_findings = false;
    let mut fail_on_errors = false;
    let mut output_format: Option<GuardOutputFormat> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(f, v)| (f, Some(v)));
        let mut take_value = || -> Result<&str, String> {
            if let Some(value) = inline_value {
                return Ok(value);
            }
            index += 1;
            args.get(index).map(String::as_str).ok_or_else(|| format!("missing value after `{flag}`"))
        };

        match flag {
            "--changed-only" if inline_value.is_none() && !changed_only => changed_only = true,
            "--diff-base" if diff_base.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--diff-base` expects a non-empty git revision".to_owned());
                }
                diff_base = Some(value.to_owned());
            }
            "--diff-base" => {
                return Err("`--diff-base` may be provided only once".to_owned());
            }
            "--stdin" if inline_value.is_none() && !stdin => stdin = true,
            "--pure-core" if inline_value.is_none() && !pure_core => pure_core = true,
            "--fix" if inline_value.is_none() && !fix => fix = true,
            "--fail-on-findings" if inline_value.is_none() && !fail_on_findings => {
                fail_on_findings = true;
            }
            "--fail-on-errors" if inline_value.is_none() && !fail_on_errors => {
                fail_on_errors = true;
            }
            "--kamacite-receipt" => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--kamacite-receipt` expects a non-empty file path".to_owned());
                }
                kamacite_receipts.push(PathBuf::from(value));
            }
            "--quantity-receipt" => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--quantity-receipt` expects a non-empty file path".to_owned());
                }
                quantity_receipts.push(PathBuf::from(value));
            }
            "--daemon-socket" if daemon_socket.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--daemon-socket` expects a non-empty socket path".to_owned());
                }
                daemon_socket = Some(PathBuf::from(value));
            }
            "--daemon-socket" => {
                return Err("`--daemon-socket` may be provided only once".to_owned());
            }
            "--output-format" if output_format.is_none() => {
                let value = take_value()?;
                output_format = Some(match value {
                    "human" => GuardOutputFormat::Human,
                    "json" => GuardOutputFormat::Json,
                    other => {
                        return Err(format!(
                            "unsupported `--output-format` value `{other}`; expected `human` or `json`"
                        ));
                    }
                });
            }
            "--changed-only" | "--stdin" | "--pure-core" | "--fix" | "--fail-on-findings" | "--fail-on-errors"
                if inline_value.is_none() =>
            {
                return Err(format!("`{flag}` may be provided only once"));
            }
            "--output-format" => {
                return Err("`--output-format` may be provided only once".to_owned());
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unsupported guard argument `{arg}`"));
            }
            positional => {
                files.push(PathBuf::from(positional));
            }
        }
        index += 1;
    }

    if diff_base.is_some() && !changed_only {
        return Err("`--diff-base` requires `--changed-only`".to_owned());
    }
    if stdin && fix {
        return Err("`--stdin` and `--fix` cannot be used together: stdin cannot be rewritten in place".to_owned());
    }
    if stdin && changed_only {
        return Err("`--stdin` and `--changed-only` cannot be used together".to_owned());
    }
    if stdin && files.len() != 1 {
        return Err("`--stdin` requires exactly one `<FILE>` logical path argument".to_owned());
    }
    if changed_only && files.len() > 1 {
        return Err("`--changed-only` accepts at most one repository root path".to_owned());
    }
    if !changed_only && files.is_empty() {
        return Err("missing required `<PATH>` argument (or `--changed-only`) for `cargo octet guard`".to_owned());
    }

    Ok(GuardArgs {
        files,
        changed_only,
        diff_base,
        stdin,
        pure_core,
        kamacite_receipts,
        quantity_receipts,
        daemon_socket,
        fix,
        fail_on_findings,
        fail_on_errors,
        output_format: output_format.unwrap_or(GuardOutputFormat::Human),
    })
}

const GUARD_SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".direnv",
    ".lake",
    ".mneme-loop",
    "target",
    "vendor",
    "node_modules",
];

fn is_supported_guard_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "rs" | "ncl" | "nssa"))
}

fn collect_directory_targets(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries =
            std::fs::read_dir(&dir).map_err(|error| format!("read guard directory `{}`: {error}", dir.display()))?;
        let mut children: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| format!("read entry in `{}`: {error}", dir.display()))?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(|error| format!("stat `{}`: {error}", path.display()))?;
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                let skip = entry.file_name().to_str().is_some_and(|name| GUARD_SKIPPED_DIRS.contains(&name));
                if !skip {
                    children.push(path);
                }
            } else if file_type.is_file() && is_supported_guard_extension(&path) {
                out.push(path);
            }
        }
        children.sort();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    Ok(())
}

fn collect_changed_git_targets(repo_root: &Path, diff_base: &str) -> Result<Vec<PathBuf>, String> {
    let verify = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(diff_base)
        .output()
        .map_err(|error| format!("invoke git rev-parse in `{}`: {error}", repo_root.display()))?;
    if !verify.status.success() {
        return Err(format!(
            "`--changed-only` failed: `{}` is not a git repository or revision `{diff_base}` does not exist",
            repo_root.display()
        ));
    }

    let diff_out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["diff", "--name-only", "--diff-filter=ACMR", diff_base])
        .output()
        .map_err(|error| format!("invoke git diff in `{}`: {error}", repo_root.display()))?;
    if !diff_out.status.success() {
        let stderr = String::from_utf8_lossy(&diff_out.stderr);
        return Err(format!("git diff `{diff_base}` failed: {}", stderr.trim()));
    }

    let untracked_out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["ls-files", "--others", "--exclude-standard"])
        .output()
        .map_err(|error| format!("invoke git ls-files in `{}`: {error}", repo_root.display()))?;
    if !untracked_out.status.success() {
        let stderr = String::from_utf8_lossy(&untracked_out.stderr);
        return Err(format!("git ls-files failed: {}", stderr.trim()));
    }

    let mut unique: BTreeSet<PathBuf> = BTreeSet::new();
    for raw in [diff_out.stdout, untracked_out.stdout] {
        let text = String::from_utf8_lossy(&raw);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let rel = PathBuf::from(trimmed);
            if !is_supported_guard_extension(&rel) {
                continue;
            }
            let full = if repo_root == Path::new(".") {
                rel
            } else {
                repo_root.join(rel)
            };
            if full.is_file() {
                unique.insert(full);
            }
        }
    }
    Ok(unique.into_iter().collect())
}

fn guard_one_file(
    file: &Path,
    args: &GuardArgs,
    domain_registry: &[RegisteredDomainType],
    quantity_receipts: &[QuantityReceipt],
    scope_cache: &mut DylintScopeCache,
) -> Result<GuardReport, String> {
    let started = Instant::now();
    let source = if args.stdin {
        read_bounded_stdin()?
    } else {
        read_bounded_file(file, MAX_SOURCE_BYTES, "guard target")?
    };

    let extension = file.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase);

    let pure_core = args.pure_core || path_is_pure_core(file) || scope_cache.path_is_in_core_scope(file);

    let mut findings = if let Some(ref socket_path) = args.daemon_socket
        && args.kamacite_receipts.is_empty()
        && args.quantity_receipts.is_empty()
        && let Some(remote_report) = crate::daemon::try_guard_via_daemon_socket(
            socket_path,
            file,
            &source,
            if args.pure_core { Some(true) } else { None },
        ) {
        remote_report.findings
    } else if vein_core::is_generated_source(&source) {
        Vec::new()
    } else {
        match extension.as_deref() {
            Some("rs") => {
                analyze_rust_source_with_context(file, &source, pure_core, domain_registry, quantity_receipts, &[])?
            }
            Some("ncl") => {
                let siblings = load_sibling_nickel_sources(file);
                analyze_nickel_source_with_context(file, &source, &siblings, quantity_receipts, &[])
            }
            Some("nssa") => analyze_nssa_source(file, &source, &[]),
            _ => Vec::new(),
        }
    };

    sort_findings(&mut findings);

    let applied_fixes = if args.fix && !findings.is_empty() {
        apply_fixes_atomically(file, extension.as_deref(), &source, &findings)?
    } else {
        0
    };

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(GuardReport {
        schema: GUARD_SCHEMA_VERSION.to_owned(),
        file: file.display().to_string(),
        elapsed_ms,
        finding_count: findings.len(),
        applied_fixes,
        findings,
    })
}

pub(crate) fn run(args: &GuardArgs) -> Result<i32, String> {
    if args.stdin && args.fix {
        return Err("`--stdin` and `--fix` cannot be used together: stdin cannot be rewritten in place".to_owned());
    }

    let kamacite_types = load_kamacite_receipts(&args.kamacite_receipts)?;
    let domain_registry = build_domain_type_registry(&kamacite_types);
    let quantity_receipts = load_quantity_receipts(&args.quantity_receipts)?;
    let mut scope_cache = DylintScopeCache::new(std::env::current_dir().ok());

    let is_single_file_mode = !args.changed_only && args.files.len() == 1 && (args.stdin || !args.files[0].is_dir());

    if is_single_file_mode {
        let report = guard_one_file(&args.files[0], args, &domain_registry, &quantity_receipts, &mut scope_cache)?;
        let error_count = report.findings.iter().filter(|f| f.severity == "error").count();

        match args.output_format {
            GuardOutputFormat::Json => {
                let rendered = serde_json::to_string_pretty(&report)
                    .map_err(|error| format!("serialize guard JSON report: {error}"))?;
                println!("{rendered}");
            }
            GuardOutputFormat::Human => {
                print!("{}", render_human_report(&report));
            }
        }

        if (args.fail_on_findings && report.finding_count > 0) || (args.fail_on_errors && error_count > 0) {
            return Ok(1);
        }
        return Ok(0);
    }

    let batch_started = Instant::now();
    let targets = if args.changed_only {
        let root = args.files.first().map_or_else(|| Path::new("."), PathBuf::as_path);
        let diff_base = args.diff_base.as_deref().unwrap_or("HEAD");
        collect_changed_git_targets(root, diff_base)?
    } else {
        let mut collected: Vec<PathBuf> = Vec::new();
        for target in &args.files {
            if target.is_dir() {
                collect_directory_targets(target, &mut collected)?;
            } else {
                collected.push(target.clone());
            }
        }
        collected.sort();
        collected.dedup();
        collected
    };

    let files_scanned = targets.len();
    let mut finding_count = 0usize;
    let mut error_count = 0usize;
    let mut applied_fixes = 0usize;
    let mut reports_with_findings: Vec<GuardReport> = Vec::new();

    for target in &targets {
        let report = guard_one_file(target, args, &domain_registry, &quantity_receipts, &mut scope_cache)?;
        finding_count += report.finding_count;
        error_count += report.findings.iter().filter(|f| f.severity == "error").count();
        applied_fixes += report.applied_fixes;
        if report.finding_count > 0 || report.applied_fixes > 0 {
            reports_with_findings.push(report);
        }
    }

    let elapsed_ms = u64::try_from(batch_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let batch = GuardBatchReport {
        schema: GUARD_BATCH_SCHEMA_VERSION.to_owned(),
        files_scanned,
        elapsed_ms,
        finding_count,
        error_count,
        applied_fixes,
        files: reports_with_findings,
    };

    match args.output_format {
        GuardOutputFormat::Json => {
            let rendered = serde_json::to_string_pretty(&batch)
                .map_err(|error| format!("serialize guard batch JSON report: {error}"))?;
            println!("{rendered}");
        }
        GuardOutputFormat::Human => {
            print!("{}", render_human_batch_report(&batch));
        }
    }

    if (args.fail_on_findings && batch.finding_count > 0) || (args.fail_on_errors && batch.error_count > 0) {
        Ok(1)
    } else {
        Ok(0)
    }
}

fn read_bounded_stdin() -> Result<String, String> {
    let mut buf = Vec::new();
    let mut handle = std::io::stdin().take((MAX_SOURCE_BYTES as u64) + 1);
    handle.read_to_end(&mut buf).map_err(|error| format!("read guard source from stdin: {error}"))?;
    if buf.len() > MAX_SOURCE_BYTES {
        return Err(format!("stdin input exceeds maximum allowed size of {MAX_SOURCE_BYTES} bytes"));
    }
    String::from_utf8(buf).map_err(|error| format!("stdin input is not valid UTF-8: {error}"))
}

fn read_bounded_file(path: &Path, max_bytes: usize, label: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|error| format!("read {label} `{}`: {error}", path.display()))?;
    if meta.len() > max_bytes as u64 {
        return Err(format!("{label} `{}` exceeds maximum allowed size of {max_bytes} bytes", path.display()));
    }
    std::fs::read_to_string(path).map_err(|error| format!("read {label} `{}`: {error}", path.display()))
}

pub(crate) fn path_is_pure_core(path: &Path) -> bool {
    let normalized = path.to_string_lossy().replace('\\', "/");
    if normalized.contains("-core/") {
        return true;
    }
    path.components()
        .any(|component| component.as_os_str().to_str().is_some_and(|segment| segment.ends_with("-core")))
}

/// Extracts `core_source_scopes` from `dylint.toml` bytes using Octet section precedence
/// (`[octet]`, then `[slotcar]`, then `[tigerstyle]`).
pub(crate) fn parse_core_source_scopes_bytes(bytes: &[u8], label: &str) -> Result<Vec<String>, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| format!("UTF-8 decode `{label}`: {error}"))?;
    let doc: toml::Table = text.parse().map_err(|error| format!("parse `{label}`: {error}"))?;
    let mut core_source_scopes = Vec::new();
    for section in ["octet", "slotcar", "tigerstyle"] {
        if let Some(table) = doc.get(section).and_then(toml::Value::as_table)
            && let Some(items) = table.get("core_source_scopes").and_then(toml::Value::as_array)
        {
            for item in items {
                if let Some(scope) = item.as_str() {
                    core_source_scopes.push(scope.to_owned());
                }
            }
            if !core_source_scopes.is_empty() {
                break;
            }
        }
    }
    Ok(core_source_scopes)
}

fn clean_core_source_scope(scope: &str) -> String {
    let mut cleaned = scope.trim().replace('\\', "/");
    while let Some(rest) = cleaned.strip_prefix("./") {
        cleaned = rest.to_owned();
    }
    let trimmed = cleaned.trim_matches('/');
    if trimmed.is_empty() || trimmed == "." || trimmed.split('/').any(|seg| seg == "..") {
        return String::new();
    }
    trimmed.to_owned()
}

fn normalize_scope_path(path: &Path) -> String {
    let mut cleaned = path.to_string_lossy().replace('\\', "/");
    while let Some(rest) = cleaned.strip_prefix("./") {
        cleaned = rest.to_owned();
    }
    cleaned.trim_matches('/').to_owned()
}

pub(crate) fn path_matches_core_source_scopes(relative_path: &Path, scopes: &[String]) -> bool {
    let normalized = normalize_scope_path(relative_path);
    if normalized.is_empty() {
        return false;
    }
    scopes.iter().any(|scope| {
        let clean = clean_core_source_scope(scope);
        !clean.is_empty()
            && (normalized == clean || normalized.strip_prefix(clean.as_str()).is_some_and(|rest| rest.starts_with('/')))
    })
}

fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                None | Some(Component::ParentDir | Component::CurDir) => {
                    out.push(component.as_os_str());
                }
            },
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

#[derive(Debug, Default)]
struct DylintScopeCache {
    cwd: Option<PathBuf>,
    dir_to_root: BTreeMap<PathBuf, Option<PathBuf>>,
    root_to_scopes: BTreeMap<PathBuf, Vec<String>>,
}

impl DylintScopeCache {
    fn new(cwd: Option<PathBuf>) -> Self {
        Self {
            cwd: cwd.map(|dir| normalize_lexical_path(&dir)),
            dir_to_root: BTreeMap::new(),
            root_to_scopes: BTreeMap::new(),
        }
    }

    fn resolve_target_path(&self, target: &Path) -> PathBuf {
        if target.is_absolute() {
            normalize_lexical_path(target)
        } else if let Some(ref cwd) = self.cwd {
            normalize_lexical_path(&cwd.join(target))
        } else {
            normalize_lexical_path(target)
        }
    }

    fn discover_dylint_root(&mut self, start_dir: &Path) -> Option<PathBuf> {
        if let Some(cached) = self.dir_to_root.get(start_dir) {
            return cached.clone();
        }

        let mut visited: Vec<PathBuf> = Vec::new();
        let mut found: Option<PathBuf> = None;

        for ancestor in start_dir.ancestors() {
            if ancestor.as_os_str().is_empty() {
                break;
            }
            if let Some(cached) = self.dir_to_root.get(ancestor) {
                found.clone_from(cached);
                break;
            }
            visited.push(ancestor.to_path_buf());
            if ancestor.join("dylint.toml").is_file() {
                found = Some(ancestor.to_path_buf());
                break;
            }
        }

        for dir in visited {
            self.dir_to_root.insert(dir, found.clone());
        }
        found
    }

    fn scopes_for_root(&mut self, root: &Path) -> &[String] {
        if !self.root_to_scopes.contains_key(root) {
            let dylint_path = root.join("dylint.toml");
            let parsed = std::fs::metadata(&dylint_path)
                .ok()
                .filter(|meta| meta.is_file() && meta.len() <= MAX_SOURCE_BYTES as u64)
                .and_then(|_| std::fs::read(&dylint_path).ok())
                .and_then(|bytes| parse_core_source_scopes_bytes(&bytes, &dylint_path.display().to_string()).ok())
                .unwrap_or_default();
            self.root_to_scopes.insert(root.to_path_buf(), parsed);
        }
        self.root_to_scopes.get(root).map_or(&[], Vec::as_slice)
    }

    fn path_is_in_core_scope(&mut self, target: &Path) -> bool {
        let abs_target = self.resolve_target_path(target);
        let start_dir = if abs_target.is_dir() {
            abs_target.as_path()
        } else {
            let Some(parent) = abs_target.parent() else {
                return false;
            };
            parent
        };
        let Some(root) = self.discover_dylint_root(start_dir) else {
            return false;
        };
        let Ok(rel_path) = abs_target.strip_prefix(&root) else {
            return false;
        };
        let scopes = self.scopes_for_root(&root);
        path_matches_core_source_scopes(rel_path, scopes)
    }
}

pub(crate) fn path_is_test_module(path: &Path) -> bool {
    let is_test_dir = path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|segment| matches!(segment, "tests" | "ui_tests" | "benches"))
    });
    if is_test_dir {
        return true;
    }
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
        name == "tests.rs" || name == "test.rs" || name.ends_with("_tests.rs") || name.ends_with("_test.rs")
    })
}

fn render_human_batch_report(batch: &GuardBatchReport) -> String {
    let mut out = String::new();
    for report in &batch.files {
        for finding in &report.findings {
            out.push_str(&format!(
                "{}:{}:{}: [{}] {} — {}\n",
                report.file, finding.line, finding.column, finding.severity, finding.rule_id, finding.message
            ));
        }
    }
    if batch.finding_count == 0 {
        out.push_str(&format!(
            "octet guard: 0 findings across {} file(s) ({}ms)\n",
            batch.files_scanned, batch.elapsed_ms
        ));
    } else {
        out.push_str(&format!(
            "octet guard: {} finding(s) ({} error(s)), {} fix(es) applied across {} file(s) ({}ms)\n",
            batch.finding_count, batch.error_count, batch.applied_fixes, batch.files_scanned, batch.elapsed_ms
        ));
    }
    out
}

fn render_human_report(report: &GuardReport) -> String {
    let mut out = String::new();
    if report.findings.is_empty() {
        out.push_str(&format!("octet guard: 0 findings in {} ({}ms)\n", report.file, report.elapsed_ms));
        return out;
    }
    for finding in &report.findings {
        out.push_str(&format!(
            "{}:{}:{}: [{}] {} — {}\n",
            report.file, finding.line, finding.column, finding.severity, finding.rule_id, finding.message
        ));
    }
    out.push_str(&format!(
        "octet guard: {} finding(s), {} fix(es) applied in {} ({}ms)\n",
        report.finding_count, report.applied_fixes, report.file, report.elapsed_ms
    ));
    out
}

pub(crate) fn sort_findings(findings: &mut [GuardFinding]) {
    findings.sort_by(|a, b| {
        (a.line, a.column, a.rule_id.as_str(), a.symbol.as_deref().unwrap_or(""), a.message.as_str()).cmp(&(
            b.line,
            b.column,
            b.rule_id.as_str(),
            b.symbol.as_deref().unwrap_or(""),
            b.message.as_str(),
        ))
    });
}

// ============================================================================
// Pure-`syn` Rust Analyzer
// ============================================================================

pub(crate) struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    pub(crate) fn new(source: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    fn line_text<'a>(&self, source: &'a str, line_1based: usize) -> Option<&'a str> {
        let start = *self.line_starts.get(line_1based.checked_sub(1)?)?;
        let end = self.line_starts.get(line_1based).copied().unwrap_or(source.len());
        source.get(start..end)
    }

    fn byte_offset(&self, source: &str, line_1based: usize, col_chars_0based: usize) -> Option<usize> {
        let line_start = *self.line_starts.get(line_1based.checked_sub(1)?)?;
        let line_end = self.line_starts.get(line_1based).copied().unwrap_or(source.len());
        let slice = source.get(line_start..line_end)?;
        if col_chars_0based == 0 {
            return Some(line_start);
        }
        let mut char_count = 0usize;
        for (rel_byte, _) in slice.char_indices() {
            if char_count == col_chars_0based {
                return Some(line_start + rel_byte);
            }
            char_count += 1;
        }
        if char_count == col_chars_0based {
            Some(line_end)
        } else {
            None
        }
    }

    pub(crate) fn line_col_for_byte(&self, source: &str, byte_offset: usize) -> (usize, usize) {
        if byte_offset > source.len() || !source.is_char_boundary(byte_offset) {
            return (1, 1);
        }
        let idx = self.line_starts.partition_point(|&start| start <= byte_offset);
        let line_1based = idx.max(1);
        let line_start = self.line_starts.get(line_1based - 1).copied().unwrap_or(0);
        let col = source.get(line_start..byte_offset).map_or(1, |prefix| prefix.chars().count() + 1);
        (line_1based, col)
    }

    /// Convert a byte offset to 0-based LSP `(line, utf16_character)` position.
    pub(crate) fn lsp_position_for_byte(&self, source: &str, byte_offset: usize) -> (u32, u32) {
        let clamped = byte_offset.min(source.len());
        let mut boundary = clamped;
        while boundary > 0 && !source.is_char_boundary(boundary) {
            boundary -= 1;
        }
        let idx = self.line_starts.partition_point(|&start| start <= boundary);
        let line_0based = idx.saturating_sub(1);
        let line_start = self.line_starts.get(line_0based).copied().unwrap_or(0);
        let utf16_col: usize = source.get(line_start..boundary).map_or(0, |prefix| prefix.encode_utf16().count());
        (u32::try_from(line_0based).unwrap_or(u32::MAX), u32::try_from(utf16_col).unwrap_or(u32::MAX))
    }
}

pub fn analyze_rust_source(
    logical_path: &Path,
    source: &str,
    pure_core: bool,
    domain_registry: &[RegisteredDomainType],
) -> Result<Vec<GuardFinding>, String> {
    analyze_rust_source_with_context(logical_path, source, pure_core, domain_registry, &[], &[])
}

pub fn analyze_rust_source_with_context(
    logical_path: &Path,
    source: &str,
    pure_core: bool,
    domain_registry: &[RegisteredDomainType],
    quantity_receipts: &[QuantityReceipt],
    mneme_rules: &[MnemeGuardRule],
) -> Result<Vec<GuardFinding>, String> {
    if path_is_test_module(logical_path) {
        return Ok(Vec::new());
    }
    let file =
        syn::parse_file(source).map_err(|error| format!("parse Rust source `{}`: {error}", logical_path.display()))?;
    if file.attrs.iter().any(is_cfg_test_attr) {
        return Ok(Vec::new());
    }
    let line_index = LineIndex::new(source);
    let mut visitor = RustGuardVisitor {
        source,
        line_index: &line_index,
        pure_core,
        cond_depth: 0,
        findings: Vec::new(),
    };
    visitor.visit_file(&file);

    let mut findings = visitor.findings;
    collect_raw_domain_string_findings(logical_path, source, &file, &line_index, domain_registry, &mut findings);
    collect_raw_quantity_primitive_findings(logical_path, source, &file, &line_index, quantity_receipts, &mut findings);
    collect_mneme_guard_findings(logical_path, source, &line_index, mneme_rules, &mut findings);
    sort_findings(&mut findings);
    Ok(findings)
}

struct RustGuardVisitor<'a> {
    source: &'a str,
    line_index: &'a LineIndex,
    pure_core: bool,
    cond_depth: usize,
    findings: Vec<GuardFinding>,
}

impl<'a> RustGuardVisitor<'a> {
    fn push_finding(
        &mut self,
        rule_id: &str,
        severity: &str,
        spanned: impl Spanned,
        symbol: Option<String>,
        message: String,
        suggested_fix: Option<GuardSuggestedFix>,
    ) {
        let start = spanned.span().start();
        self.findings.push(GuardFinding {
            rule_id: rule_id.to_owned(),
            severity: severity.to_owned(),
            line: start.line.max(1),
            column: start.column + 1,
            message,
            symbol,
            witness: None,
            suggested_fix,
        });
    }

    fn check_fn_signature(&mut self, vis: &syn::Visibility, sig: &syn::Signature, block: Option<&syn::Block>) {
        let fn_name = sig.ident.to_string();

        // 1. Function length (> 70 lines)
        if let Some(body) = block {
            let start_line = sig.span().start().line.max(1);
            let end_line = body.brace_token.span.close().end().line.max(start_line);
            let line_count = end_line.saturating_sub(start_line) + 1;
            if line_count > MAX_FUNCTION_LINES {
                self.push_finding(
                    RULE_FUNCTION_LENGTH,
                    "warning",
                    sig.ident.span(),
                    Some(fn_name.clone()),
                    format!(
                        "function `{fn_name}` is {line_count} lines long (limit: {MAX_FUNCTION_LINES}); decompose into smaller helpers"
                    ),
                    None,
                );
            }
        }

        // 2. Too many parameters (> 7 typed params)
        let param_count = sig.inputs.iter().filter(|arg| matches!(arg, syn::FnArg::Typed(_))).count();
        if param_count > MAX_FUNCTION_PARAMS {
            self.push_finding(
                RULE_TOO_MANY_PARAMETERS,
                "warning",
                sig.ident.span(),
                Some(fn_name.clone()),
                format!(
                    "function `{fn_name}` has {param_count} parameters (limit: {MAX_FUNCTION_PARAMS}); group related parameters into a context struct"
                ),
                None,
            );
        }

        // 3. Raw `bool` parameter on `pub fn`
        if matches!(vis, syn::Visibility::Public(_)) {
            for arg in &sig.inputs {
                let syn::FnArg::Typed(pat_type) = arg else {
                    continue;
                };
                if is_raw_bool_type(&pat_type.ty) {
                    let param_name = pat_ident_name(&pat_type.pat).unwrap_or_else(|| "_".to_owned());
                    self.push_finding(
                        RULE_RAW_BOOL_PARAMETER,
                        "warning",
                        pat_type.span(),
                        Some(format!("{fn_name}::{param_name}")),
                        format!(
                            "public function `{fn_name}` takes raw `bool` parameter `{param_name}`; prefer a two-variant domain enum"
                        ),
                        None,
                    );
                }
            }
        }
    }

    fn check_use_tree(&mut self, tree: &syn::UseTree, prefix: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(use_path) => {
                prefix.push(use_path.ident.to_string());
                if is_impure_std_prefix(prefix) {
                    self.push_finding(
                        RULE_IMPURE_CORE_IO,
                        "error",
                        use_path.ident.span(),
                        Some(prefix.join("::")),
                        format!("pure-core module imports impure I/O module `{}`", prefix.join("::")),
                        None,
                    );
                } else {
                    self.check_use_tree(&use_path.tree, prefix);
                }
                prefix.pop();
            }
            syn::UseTree::Name(use_name) => {
                prefix.push(use_name.ident.to_string());
                if is_impure_std_prefix(prefix) {
                    self.push_finding(
                        RULE_IMPURE_CORE_IO,
                        "error",
                        use_name.ident.span(),
                        Some(prefix.join("::")),
                        format!("pure-core module imports impure I/O module `{}`", prefix.join("::")),
                        None,
                    );
                }
                prefix.pop();
            }
            syn::UseTree::Rename(use_rename) => {
                prefix.push(use_rename.ident.to_string());
                if is_impure_std_prefix(prefix) {
                    self.push_finding(
                        RULE_IMPURE_CORE_IO,
                        "error",
                        use_rename.ident.span(),
                        Some(prefix.join("::")),
                        format!("pure-core module imports impure I/O module `{}`", prefix.join("::")),
                        None,
                    );
                }
                prefix.pop();
            }
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.check_use_tree(item, prefix);
                }
            }
            syn::UseTree::Glob(_) => {}
        }
    }

    fn check_macro(&mut self, mac: &syn::Macro, in_stmt_position: bool) {
        let Some(macro_name) = std_or_bare_macro_name(&mac.path) else {
            return;
        };
        match macro_name {
            "panic" | "unimplemented" | "unreachable" => {
                self.push_finding(
                    RULE_NO_PANIC,
                    "error",
                    mac.path.span(),
                    Some(format!("{macro_name}!")),
                    format!(
                        "avoid `{macro_name}!` in production code; return a `Result` or make invalid states unrepresentable"
                    ),
                    None,
                );
            }
            "todo" => {
                self.push_finding(
                    RULE_NO_TODO,
                    "error",
                    mac.path.span(),
                    Some("todo!".to_owned()),
                    "avoid `todo!` in production code; implement or return an explicit error".to_owned(),
                    None,
                );
            }
            "assert" | "debug_assert" => {
                self.check_compound_assertion(mac, macro_name, in_stmt_position);
            }
            _ => {}
        }
    }

    fn check_compound_assertion(&mut self, mac: &syn::Macro, macro_name: &str, in_stmt_position: bool) {
        let Ok(args) = Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated.parse2(mac.tokens.clone()) else {
            return;
        };
        let Some(first_expr) = args.first() else {
            return;
        };
        let mut conjuncts: Vec<&syn::Expr> = Vec::new();
        collect_and_conjuncts(first_expr, &mut conjuncts);
        if conjuncts.len() < 2 {
            return;
        }

        let suggested_fix = if in_stmt_position {
            plan_compound_assertion_fix(self.source, self.line_index, mac, macro_name, &conjuncts, &args)
        } else {
            None
        };

        self.push_finding(
            RULE_COMPOUND_ASSERTION,
            "warning",
            mac.span(),
            Some(format!("{macro_name}!")),
            format!(
                "split compound `{macro_name}!(a && b)` into separate `{macro_name}!` statements for precise failure diagnostics"
            ),
            suggested_fix,
        );
    }

    fn check_allow_attribute(&mut self, attr: &syn::Attribute) {
        if !attr.path().is_ident("allow") {
            return;
        }
        let syn::Meta::List(meta_list) = &attr.meta else {
            return;
        };
        let mut guarded_lints: Vec<String> = Vec::new();
        let _ = meta_list.parse_nested_meta(|nested| {
            let lint_path = path_to_string(&nested.path);
            if lint_path.starts_with("clippy::") || lint_path.starts_with("octet::") {
                guarded_lints.push(lint_path);
            }
            Ok(())
        });
        if guarded_lints.is_empty() {
            return;
        }
        let line = attr.span().start().line.max(1);
        if has_allow_justification(self.source, self.line_index, line) {
            return;
        }
        for lint in guarded_lints {
            self.push_finding(
                RULE_UNJUSTIFIED_ALLOW,
                "error",
                attr.span(),
                Some(lint.clone()),
                format!("`#[allow({lint})]` requires an adjacent `// octet-allow:` or `// justification:` comment"),
                None,
            );
        }
    }
}

impl<'ast> Visit<'ast> for RustGuardVisitor<'_> {
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        self.check_allow_attribute(attr);
        visit::visit_attribute(self, attr);
    }

    fn visit_item(&mut self, item: &'ast syn::Item) {
        if item_attrs(item).iter().any(is_cfg_test_attr) {
            return;
        }
        if let syn::Item::Use(item_use) = item
            && self.pure_core
        {
            let mut prefix = Vec::new();
            self.check_use_tree(&item_use.tree, &mut prefix);
        }
        visit::visit_item(self, item);
    }

    fn visit_item_fn(&mut self, item_fn: &'ast syn::ItemFn) {
        self.check_fn_signature(&item_fn.vis, &item_fn.sig, Some(&item_fn.block));
        let prev_depth = self.cond_depth;
        self.cond_depth = 0;
        visit::visit_item_fn(self, item_fn);
        self.cond_depth = prev_depth;
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        if impl_item_attrs(item).iter().any(is_cfg_test_attr) {
            return;
        }
        visit::visit_impl_item(self, item);
    }

    fn visit_impl_item_fn(&mut self, method: &'ast syn::ImplItemFn) {
        self.check_fn_signature(&method.vis, &method.sig, Some(&method.block));
        let prev_depth = self.cond_depth;
        self.cond_depth = 0;
        visit::visit_impl_item_fn(self, method);
        self.cond_depth = prev_depth;
    }

    fn visit_trait_item(&mut self, item: &'ast syn::TraitItem) {
        if trait_item_attrs(item).iter().any(is_cfg_test_attr) {
            return;
        }
        visit::visit_trait_item(self, item);
    }

    fn visit_trait_item_fn(&mut self, method: &'ast syn::TraitItemFn) {
        let private = syn::Visibility::Inherited;
        self.check_fn_signature(&private, &method.sig, method.default.as_ref());
        let prev_depth = self.cond_depth;
        self.cond_depth = 0;
        visit::visit_trait_item_fn(self, method);
        self.cond_depth = prev_depth;
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        match stmt {
            syn::Stmt::Macro(stmt_macro) => {
                if stmt_macro.attrs.iter().any(is_cfg_test_attr) {
                    return;
                }
                for attr in &stmt_macro.attrs {
                    self.visit_attribute(attr);
                }
                self.check_macro(&stmt_macro.mac, true);
            }
            syn::Stmt::Expr(syn::Expr::Macro(expr_macro), _) => {
                if expr_macro.attrs.iter().any(is_cfg_test_attr) {
                    return;
                }
                for attr in &expr_macro.attrs {
                    self.visit_attribute(attr);
                }
                self.check_macro(&expr_macro.mac, true);
            }
            syn::Stmt::Local(local) if local.attrs.iter().any(is_cfg_test_attr) => {}
            _ => visit::visit_stmt(self, stmt),
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.check_macro(mac, false);
        visit::visit_macro(self, mac);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        if method == "unwrap" && call.args.is_empty() {
            self.push_finding(
                RULE_NO_UNWRAP,
                "error",
                call.method.span(),
                Some("unwrap".to_owned()),
                "avoid `.unwrap()` in production code; propagate errors with `?` or handle `None` explicitly"
                    .to_owned(),
                None,
            );
        } else if method == "expect" && call.args.len() == 1 {
            self.push_finding(
                RULE_NO_EXPECT,
                "error",
                call.method.span(),
                Some("expect".to_owned()),
                "avoid `.expect(...)` in production code; propagate errors with `?` or return a structured error"
                    .to_owned(),
                None,
            );
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_if(&mut self, expr_if: &'ast syn::ExprIf) {
        for attr in &expr_if.attrs {
            self.visit_attribute(attr);
        }
        let outer_depth = self.cond_depth;
        self.cond_depth = outer_depth + 1;
        if self.cond_depth >= MAX_CONDITIONAL_DEPTH {
            self.push_finding(
                RULE_NESTED_CONDITIONALS,
                "warning",
                expr_if.if_token.span,
                None,
                format!(
                    "conditional nesting depth {} reaches limit ({MAX_CONDITIONAL_DEPTH}); flatten with early returns or helper functions",
                    self.cond_depth
                ),
                None,
            );
        }
        self.visit_expr(&expr_if.cond);
        self.visit_block(&expr_if.then_branch);
        if let Some((_, else_expr)) = &expr_if.else_branch {
            if matches!(else_expr.as_ref(), syn::Expr::If(_)) {
                // `else if` is a flat chain, not deeper nesting.
                self.cond_depth = outer_depth;
                self.visit_expr(else_expr);
            } else {
                self.visit_expr(else_expr);
            }
        }
        self.cond_depth = outer_depth;
    }

    fn visit_expr_match(&mut self, expr_match: &'ast syn::ExprMatch) {
        for attr in &expr_match.attrs {
            self.visit_attribute(attr);
        }
        let outer_depth = self.cond_depth;
        self.cond_depth = outer_depth + 1;
        if self.cond_depth >= MAX_CONDITIONAL_DEPTH {
            self.push_finding(
                RULE_NESTED_CONDITIONALS,
                "warning",
                expr_match.match_token.span,
                None,
                format!(
                    "conditional nesting depth {} reaches limit ({MAX_CONDITIONAL_DEPTH}); flatten with early returns or helper functions",
                    self.cond_depth
                ),
                None,
            );
        }
        self.visit_expr(&expr_match.expr);
        for arm in &expr_match.arms {
            self.visit_arm(arm);
        }
        self.cond_depth = outer_depth;
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if self.pure_core {
            let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
            if is_impure_std_prefix(&segments) {
                self.push_finding(
                    RULE_IMPURE_CORE_IO,
                    "error",
                    path.span(),
                    Some(segments.join("::")),
                    format!("pure-core module references impure I/O path `{}`", segments.join("::")),
                    None,
                );
            } else if is_ambient_clock_path(&segments) {
                self.push_finding(
                    RULE_AMBIENT_CLOCK,
                    "error",
                    path.span(),
                    Some(segments.join("::")),
                    format!(
                        "pure-core module reads ambient clock via `{}`; inject time as an explicit parameter",
                        segments.join("::")
                    ),
                    None,
                );
            }
        }
        visit::visit_path(self, path);
    }
}

fn is_cfg_test_attr(attr: &syn::Attribute) -> bool {
    if attr.path().is_ident("test") {
        return true;
    }
    if attr.path().segments.last().is_some_and(|seg| seg.ident == "test") && attr.path().segments.len() >= 2 {
        return true;
    }
    if attr.path().is_ident("cfg")
        && let syn::Meta::List(list) = &attr.meta
    {
        return list.tokens.to_string().replace(' ', "") == "test";
    }
    false
}

fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(x) => &x.attrs,
        syn::Item::Enum(x) => &x.attrs,
        syn::Item::ExternCrate(x) => &x.attrs,
        syn::Item::Fn(x) => &x.attrs,
        syn::Item::ForeignMod(x) => &x.attrs,
        syn::Item::Impl(x) => &x.attrs,
        syn::Item::Macro(x) => &x.attrs,
        syn::Item::Mod(x) => &x.attrs,
        syn::Item::Static(x) => &x.attrs,
        syn::Item::Struct(x) => &x.attrs,
        syn::Item::Trait(x) => &x.attrs,
        syn::Item::TraitAlias(x) => &x.attrs,
        syn::Item::Type(x) => &x.attrs,
        syn::Item::Union(x) => &x.attrs,
        syn::Item::Use(x) => &x.attrs,
        _ => &[],
    }
}

fn impl_item_attrs(item: &syn::ImplItem) -> &[syn::Attribute] {
    match item {
        syn::ImplItem::Const(x) => &x.attrs,
        syn::ImplItem::Fn(x) => &x.attrs,
        syn::ImplItem::Type(x) => &x.attrs,
        syn::ImplItem::Macro(x) => &x.attrs,
        _ => &[],
    }
}

fn trait_item_attrs(item: &syn::TraitItem) -> &[syn::Attribute] {
    match item {
        syn::TraitItem::Const(x) => &x.attrs,
        syn::TraitItem::Fn(x) => &x.attrs,
        syn::TraitItem::Type(x) => &x.attrs,
        syn::TraitItem::Macro(x) => &x.attrs,
        _ => &[],
    }
}

fn is_raw_bool_type(ty: &syn::Type) -> bool {
    matches!(ty, syn::Type::Path(type_path) if type_path.qself.is_none() && type_path.path.is_ident("bool"))
}

fn pat_ident_name(pat: &syn::Pat) -> Option<String> {
    match pat {
        syn::Pat::Ident(ident) => Some(ident.ident.to_string().trim_start_matches("r#").to_owned()),
        _ => None,
    }
}

fn path_to_string(path: &syn::Path) -> String {
    path.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::")
}

fn std_or_bare_macro_name(path: &syn::Path) -> Option<&'static str> {
    let segs: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    let candidate = match segs.as_slice() {
        [name] => name.as_str(),
        [root, name] if root == "std" || root == "core" => name.as_str(),
        _ => return None,
    };
    match candidate {
        "panic" => Some("panic"),
        "unimplemented" => Some("unimplemented"),
        "unreachable" => Some("unreachable"),
        "todo" => Some("todo"),
        "assert" => Some("assert"),
        "debug_assert" => Some("debug_assert"),
        _ => None,
    }
}

fn is_impure_std_prefix(segments: &[String]) -> bool {
    segments.len() >= 2 && segments[0] == "std" && matches!(segments[1].as_str(), "fs" | "net" | "env" | "process")
}

fn is_ambient_clock_path(segments: &[String]) -> bool {
    if segments.len() < 2 {
        return false;
    }
    let last_two = &segments[segments.len() - 2..];
    matches!((last_two[0].as_str(), last_two[1].as_str()), ("SystemTime" | "Instant", "now"))
}

fn has_allow_justification(source: &str, line_index: &LineIndex, line_1based: usize) -> bool {
    let check_line = |line_num: usize| -> bool {
        line_index.line_text(source, line_num).is_some_and(|text| {
            let lower = text.to_ascii_lowercase();
            lower.contains("// octet-allow:") || lower.contains("// justification:")
        })
    };
    check_line(line_1based) || (line_1based > 1 && check_line(line_1based - 1))
}

fn collect_and_conjuncts<'a>(expr: &'a syn::Expr, out: &mut Vec<&'a syn::Expr>) {
    match expr {
        syn::Expr::Paren(paren) => collect_and_conjuncts(&paren.expr, out),
        syn::Expr::Group(group) => collect_and_conjuncts(&group.expr, out),
        syn::Expr::Binary(bin) if matches!(bin.op, syn::BinOp::And(_)) => {
            collect_and_conjuncts(&bin.left, out);
            collect_and_conjuncts(&bin.right, out);
        }
        other => out.push(other),
    }
}

fn plan_compound_assertion_fix(
    source: &str,
    line_index: &LineIndex,
    mac: &syn::Macro,
    macro_name: &str,
    conjuncts: &[&syn::Expr],
    all_args: &Punctuated<syn::Expr, syn::Token![,]>,
) -> Option<GuardSuggestedFix> {
    let mac_span = mac.span();
    let mac_start = line_index.byte_offset(source, mac_span.start().line, mac_span.start().column)?;
    let mac_end = line_index.byte_offset(source, mac_span.end().line, mac_span.end().column)?;
    if mac_start >= mac_end || mac_end > source.len() {
        return None;
    }

    let line_text = line_index.line_text(source, mac_span.start().line.max(1))?;
    let indent: String = line_text.chars().take_while(|ch| *ch == ' ' || *ch == '\t').collect();

    let trailing_args: Option<&str> = if all_args.len() > 1 {
        let first_end_span = all_args.first()?.span().end();
        let last_end_span = all_args.last()?.span().end();
        let tail_start = line_index.byte_offset(source, first_end_span.line, first_end_span.column)?;
        let tail_end = line_index.byte_offset(source, last_end_span.line, last_end_span.column)?;
        source.get(tail_start..tail_end)
    } else {
        None
    };

    let mut parts: Vec<String> = Vec::with_capacity(conjuncts.len());
    for conjunct in conjuncts {
        let sp = conjunct.span();
        let c_start = line_index.byte_offset(source, sp.start().line, sp.start().column)?;
        let c_end = line_index.byte_offset(source, sp.end().line, sp.end().column)?;
        let text = source.get(c_start..c_end)?.trim();
        if text.is_empty() {
            return None;
        }
        match trailing_args {
            Some(tail) => parts.push(format!("{macro_name}!({text}{tail})")),
            None => parts.push(format!("{macro_name}!({text})")),
        }
    }

    let replacement = parts.join(&format!(";\n{indent}"));
    Some(GuardSuggestedFix {
        byte_start: mac_start,
        byte_end: mac_end,
        replacement,
        description: format!("split compound `{macro_name}!` into {} separate assertions", parts.len()),
        canonical_import: None,
        auto_apply: true,
    })
}

// ============================================================================
// Domain Boundary Detection (Mirrors `vein_seams.rs`, Honoring `--kamacite-receipt`)
// ============================================================================

struct BuiltinDomainType {
    newtype_name: &'static str,
    canonical_crate: &'static str,
    canonical_repo: &'static str,
    field_names: &'static [&'static str],
}

const BUILTIN_DOMAIN_TYPES: &[BuiltinDomainType] = &[
    BuiltinDomainType {
        newtype_name: "Blake3Hex",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["blake3", "blake3_hex"],
    },
    BuiltinDomainType {
        newtype_name: "B3Digest",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["b3_digest"],
    },
    BuiltinDomainType {
        newtype_name: "GitRevision",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["git_rev", "git_revision", "commit_sha"],
    },
    BuiltinDomainType {
        newtype_name: "StableId",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["stable_id"],
    },
    BuiltinDomainType {
        newtype_name: "ChangeSlug",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["change_slug"],
    },
    BuiltinDomainType {
        newtype_name: "RepoSlug",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        field_names: &["repo_slug"],
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredDomainType {
    pub newtype_name: String,
    pub canonical_crate: String,
    pub canonical_repo: String,
    pub qualified_type: String,
    pub field_names: BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
struct KamaciteContractEntry {
    type_name: String,
    #[serde(default)]
    binding_name: String,
}

#[derive(Debug, Deserialize)]
struct KamaciteDomainTypesReceipt {
    schema_version: String,
    #[serde(default)]
    crate_name: Option<String>,
    #[serde(default)]
    contracts: Vec<KamaciteContractEntry>,
}

#[derive(Debug, Deserialize)]
struct KamaciteReceiptEnvelope {
    passed: Option<bool>,
    receipt: Option<KamaciteDomainTypesReceipt>,
}

fn camel_to_snake_case(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 4);
    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_uppercase() {
            let prev = idx.checked_sub(1).and_then(|i| chars.get(i)).copied();
            let next = chars.get(idx + 1).copied();
            let need_sep = match prev {
                Some(p) if p.is_ascii_lowercase() || p.is_ascii_digit() => true,
                Some(p) if p.is_ascii_uppercase() => next.is_some_and(|n| n.is_ascii_lowercase()),
                _ => false,
            };
            if need_sep && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' {
            if !out.ends_with('_') {
                out.push('_');
            }
        } else {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

pub fn parse_kamacite_receipt_bytes(bytes: &[u8], label: &str) -> Result<Vec<RegisteredDomainType>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| format!("invalid Kamacite receipt `{label}`: {error}"))?;
    let receipt: KamaciteDomainTypesReceipt = if value.get("receipt").is_some() {
        let envelope: KamaciteReceiptEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("invalid Kamacite receipt envelope `{label}`: {error}"))?;
        if envelope.passed == Some(false) {
            return Err(format!("Kamacite receipt `{label}` reports `passed: false`"));
        }
        envelope.receipt.ok_or_else(|| format!("Kamacite receipt `{label}` has null `receipt` payload"))?
    } else {
        serde_json::from_value(value).map_err(|error| format!("invalid Kamacite receipt `{label}`: {error}"))?
    };
    if receipt.schema_version != KAMACITE_DOMAIN_TYPES_SCHEMA {
        return Err(format!(
            "unsupported Kamacite receipt `{label}` schema_version `{}`; expected `{KAMACITE_DOMAIN_TYPES_SCHEMA}`",
            receipt.schema_version
        ));
    }
    let crate_raw = receipt
        .crate_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("domain_types");
    let canonical_crate = crate_raw.replace('-', "_");
    let canonical_repo = crate_raw.to_owned();
    let mut registered = Vec::with_capacity(receipt.contracts.len());
    for contract in receipt.contracts {
        let type_name = contract.type_name.trim().to_owned();
        if type_name.is_empty() {
            return Err(format!("Kamacite receipt `{label}` contains a contract with empty `type_name`"));
        }
        let mut field_names = BTreeSet::new();
        let from_type = camel_to_snake_case(&type_name);
        if !from_type.is_empty() {
            field_names.insert(from_type);
        }
        let binding_trimmed = contract.binding_name.trim();
        if !binding_trimmed.is_empty() {
            let stripped = binding_trimmed
                .strip_suffix("Contract")
                .or_else(|| binding_trimmed.strip_suffix("_contract"))
                .unwrap_or(binding_trimmed);
            let from_binding = camel_to_snake_case(stripped);
            if !from_binding.is_empty() {
                field_names.insert(from_binding);
            }
        }
        let qualified_type = format!("{canonical_crate}::{type_name}");
        registered.push(RegisteredDomainType {
            newtype_name: type_name,
            canonical_crate: canonical_crate.clone(),
            canonical_repo: canonical_repo.clone(),
            qualified_type,
            field_names,
        });
    }
    Ok(registered)
}

fn load_kamacite_receipts(paths: &[PathBuf]) -> Result<Vec<RegisteredDomainType>, String> {
    let mut all = Vec::new();
    for path in paths {
        let text = read_bounded_file(path, MAX_KAMACITE_RECEIPT_BYTES, "Kamacite receipt")?;
        all.extend(parse_kamacite_receipt_bytes(text.as_bytes(), &path.display().to_string())?);
    }
    Ok(all)
}

pub fn build_domain_type_registry(kamacite_types: &[RegisteredDomainType]) -> Vec<RegisteredDomainType> {
    let mut registry: Vec<RegisteredDomainType> = BUILTIN_DOMAIN_TYPES
        .iter()
        .map(|spec| RegisteredDomainType {
            newtype_name: spec.newtype_name.to_owned(),
            canonical_crate: spec.canonical_crate.to_owned(),
            canonical_repo: spec.canonical_repo.to_owned(),
            qualified_type: format!("{}::{}", spec.canonical_crate, spec.newtype_name),
            field_names: spec.field_names.iter().map(|s| (*s).to_owned()).collect(),
        })
        .collect();
    for incoming in kamacite_types {
        if let Some(existing) = registry.iter_mut().find(|entry| entry.newtype_name == incoming.newtype_name) {
            existing.canonical_crate = incoming.canonical_crate.clone();
            existing.canonical_repo = incoming.canonical_repo.clone();
            existing.qualified_type = incoming.qualified_type.clone();
            existing.field_names.extend(incoming.field_names.iter().cloned());
        } else {
            registry.push(incoming.clone());
        }
    }
    registry
}

struct RawDomainBoundarySite<'a> {
    kind_label: &'static str,
    symbol: String,
    ident_name: String,
    ty: &'a syn::Type,
}

fn collect_public_boundary_sites<'a>(items: &'a [syn::Item], out: &mut Vec<RawDomainBoundarySite<'a>>) {
    for item in items {
        match item {
            syn::Item::Struct(item_struct) => {
                if item_struct.attrs.iter().any(is_cfg_test_attr)
                    || !matches!(item_struct.vis, syn::Visibility::Public(_))
                {
                    continue;
                }
                if let syn::Fields::Named(fields) = &item_struct.fields {
                    let struct_name = item_struct.ident.to_string();
                    for field in &fields.named {
                        if field.attrs.iter().any(is_cfg_test_attr) {
                            continue;
                        }
                        let Some(field_ident) = &field.ident else {
                            continue;
                        };
                        let ident_name = field_ident.to_string().trim_start_matches("r#").to_owned();
                        out.push(RawDomainBoundarySite {
                            kind_label: "public struct field",
                            symbol: format!("{struct_name}::{ident_name}"),
                            ident_name,
                            ty: &field.ty,
                        });
                    }
                }
            }
            syn::Item::Fn(item_fn) => {
                if item_fn.attrs.iter().any(is_cfg_test_attr) || !matches!(item_fn.vis, syn::Visibility::Public(_)) {
                    continue;
                }
                let fn_name = item_fn.sig.ident.to_string();
                collect_fn_param_sites(&item_fn.sig, &fn_name, out);
            }
            syn::Item::Impl(item_impl) => {
                if item_impl.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                let self_ty = &item_impl.self_ty;
                let self_ty_name = quote::quote!(#self_ty).to_string();
                let type_prefix = self_ty_name.split_whitespace().next().unwrap_or("impl").to_owned();
                for impl_item in &item_impl.items {
                    if let syn::ImplItem::Fn(method) = impl_item {
                        if method.attrs.iter().any(is_cfg_test_attr)
                            || !matches!(method.vis, syn::Visibility::Public(_))
                        {
                            continue;
                        }
                        let fn_name = format!("{type_prefix}::{}", method.sig.ident);
                        collect_fn_param_sites(&method.sig, &fn_name, out);
                    }
                }
            }
            syn::Item::Mod(item_mod) => {
                if item_mod.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if let Some((_, mod_items)) = &item_mod.content {
                    collect_public_boundary_sites(mod_items, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_fn_param_sites<'a>(sig: &'a syn::Signature, fn_symbol: &str, out: &mut Vec<RawDomainBoundarySite<'a>>) {
    for arg in &sig.inputs {
        let syn::FnArg::Typed(pat_type) = arg else {
            continue;
        };
        let Some(ident_name) = pat_ident_name(&pat_type.pat) else {
            continue;
        };
        out.push(RawDomainBoundarySite {
            kind_label: "public function parameter",
            symbol: format!("{fn_symbol}::{ident_name}"),
            ident_name,
            ty: &pat_type.ty,
        });
    }
}

fn is_string_path(path: &syn::Path) -> bool {
    let Some(last) = path.segments.last() else {
        return false;
    };
    if last.ident != "String" || !matches!(last.arguments, syn::PathArguments::None) {
        return false;
    }
    match path.segments.len() {
        1 => true,
        3 => {
            let first = &path.segments[0].ident;
            let second = &path.segments[1].ident;
            (first == "std" || first == "alloc") && second == "string"
        }
        _ => false,
    }
}

fn classify_leaf_raw_string_type(ty: &syn::Type, newtype_name: &str) -> Option<String> {
    match ty {
        syn::Type::Path(type_path) if type_path.qself.is_none() && is_string_path(&type_path.path) => {
            Some(newtype_name.to_owned())
        }
        syn::Type::Reference(type_ref) if type_ref.mutability.is_none() => {
            let syn::Type::Path(elem_path) = type_ref.elem.as_ref() else {
                return None;
            };
            if elem_path.qself.is_some() || !elem_path.path.is_ident("str") {
                return None;
            }
            match &type_ref.lifetime {
                Some(lt) => Some(format!("&{lt} {newtype_name}")),
                None => Some(format!("&{newtype_name}")),
            }
        }
        _ => None,
    }
}

fn classify_raw_string_type(ty: &syn::Type, newtype_name: &str) -> Option<String> {
    if let Some(leaf) = classify_leaf_raw_string_type(ty, newtype_name) {
        return Some(leaf);
    }
    let syn::Type::Path(type_path) = ty else {
        return None;
    };
    if type_path.qself.is_some() {
        return None;
    }
    let last = type_path.path.segments.last()?;
    let syn::PathArguments::AngleBracketed(angle) = &last.arguments else {
        return None;
    };
    if last.ident == "Option" || last.ident == "Vec" {
        if angle.args.len() != 1 {
            return None;
        }
        let syn::GenericArgument::Type(inner_ty) = angle.args.first()? else {
            return None;
        };
        let inner_replacement = classify_leaf_raw_string_type(inner_ty, newtype_name)?;
        return Some(format!("{}<{inner_replacement}>", last.ident));
    }
    if last.ident == "Cow" {
        let has_str = angle.args.iter().any(|arg| {
            matches!(
                arg,
                syn::GenericArgument::Type(syn::Type::Path(p)) if p.qself.is_none() && p.path.is_ident("str")
            )
        });
        if has_str {
            return Some(newtype_name.to_owned());
        }
    }
    None
}

fn path_belongs_to_canonical_crate(path: &Path, reg: &RegisteredDomainType) -> bool {
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|seg| seg == reg.canonical_repo || seg == reg.canonical_crate)
    })
}

fn collect_raw_domain_string_findings(
    logical_path: &Path,
    source: &str,
    file: &syn::File,
    line_index: &LineIndex,
    registry: &[RegisteredDomainType],
    out: &mut Vec<GuardFinding>,
) {
    if registry.is_empty() {
        return;
    }
    let mut sites = Vec::new();
    collect_public_boundary_sites(&file.items, &mut sites);
    for site in sites {
        let lower_name = site.ident_name.to_ascii_lowercase();
        let Some(reg) = registry.iter().find(|entry| {
            !path_belongs_to_canonical_crate(logical_path, entry) && entry.field_names.contains(&lower_name)
        }) else {
            continue;
        };
        let Some(replacement_type) = classify_raw_string_type(site.ty, &reg.newtype_name) else {
            continue;
        };
        let ty_span = site.ty.span();
        let start = ty_span.start();
        let end = ty_span.end();
        let Some(byte_start) = line_index.byte_offset(source, start.line, start.column) else {
            continue;
        };
        let Some(byte_end) = line_index.byte_offset(source, end.line, end.column) else {
            continue;
        };
        if byte_start >= byte_end
            || byte_end > source.len()
            || !source.is_char_boundary(byte_start)
            || !source.is_char_boundary(byte_end)
        {
            continue;
        }
        let raw_type_text = &source[byte_start..byte_end];
        let canonical_import = format!("use {};", reg.qualified_type);
        out.push(GuardFinding {
            rule_id: RULE_RAW_DOMAIN_STRING_FIELD.to_owned(),
            severity: "warning".to_owned(),
            line: start.line.max(1),
            column: start.column + 1,
            symbol: Some(site.symbol.clone()),
            witness: None,
            message: format!(
                "{} `{}` uses raw string type `{raw_type_text}` for registered domain boundary `{}`; \
                 parse at the boundary using `{replacement_type}` (`{canonical_import}`)",
                site.kind_label, site.symbol, reg.newtype_name
            ),
            suggested_fix: Some(GuardSuggestedFix {
                byte_start,
                byte_end,
                replacement: replacement_type.clone(),
                description: format!("replace `{raw_type_text}` with `{replacement_type}`"),
                canonical_import: Some(canonical_import),
                auto_apply: false,
            }),
        });
    }
}

// ============================================================================
// Quantity Receipt Enforcement (`kamacite.quantities-codegen.v1`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantitySpec {
    pub type_name: String,
    #[serde(default)]
    pub meaning: String,
    #[serde(default)]
    pub dimension: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub non_negative: bool,
    #[serde(default)]
    pub field_stems: Vec<String>,
    #[serde(default)]
    pub banned_raw_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantityReceipt {
    #[serde(alias = "schema_version")]
    pub schema: String,
    #[serde(default)]
    pub crate_name: Option<String>,
    #[serde(default)]
    pub quantities: Vec<QuantitySpec>,
}

#[derive(Debug, Deserialize)]
struct QuantityReceiptEnvelope {
    passed: Option<bool>,
    receipt: Option<QuantityReceipt>,
}

pub fn parse_quantity_receipt_bytes(bytes: &[u8], label: &str) -> Result<QuantityReceipt, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| format!("invalid quantity receipt `{label}`: {error}"))?;
    let receipt: QuantityReceipt = if value.get("receipt").is_some() {
        let envelope: QuantityReceiptEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("invalid quantity receipt envelope `{label}`: {error}"))?;
        if envelope.passed == Some(false) {
            return Err(format!("quantity receipt `{label}` reports `passed: false`"));
        }
        envelope.receipt.ok_or_else(|| format!("quantity receipt `{label}` has null `receipt` payload"))?
    } else {
        serde_json::from_value(value).map_err(|error| format!("invalid quantity receipt `{label}`: {error}"))?
    };

    if receipt.schema != KAMACITE_QUANTITIES_SCHEMA {
        return Err(format!(
            "unsupported quantity receipt `{label}` schema `{}`; expected `{KAMACITE_QUANTITIES_SCHEMA}`",
            receipt.schema
        ));
    }
    for spec in &receipt.quantities {
        if spec.type_name.trim().is_empty() {
            return Err(format!("quantity receipt `{label}` contains an entry with empty `type_name`"));
        }
    }
    Ok(receipt)
}

fn load_quantity_receipts(paths: &[PathBuf]) -> Result<Vec<QuantityReceipt>, String> {
    let mut all = Vec::with_capacity(paths.len());
    for path in paths {
        let text = read_bounded_file(path, MAX_KAMACITE_RECEIPT_BYTES, "quantity receipt")?;
        all.push(parse_quantity_receipt_bytes(text.as_bytes(), &path.display().to_string())?);
    }
    Ok(all)
}

fn ident_matches_quantity_stems(lower_ident: &str, stems: &[String]) -> bool {
    stems.iter().any(|stem| {
        let lower_stem = stem.trim().to_ascii_lowercase();
        if lower_stem.is_empty() {
            return false;
        }
        if lower_ident == lower_stem {
            return true;
        }
        lower_ident.strip_suffix(lower_stem.as_str()).is_some_and(|prefix| prefix.ends_with('_'))
    })
}

fn leaf_type_matches_banned_raw(ty: &syn::Type, banned_raw_types: &[String], type_name: &str) -> Option<String> {
    match ty {
        syn::Type::Path(type_path) if type_path.qself.is_none() => {
            let last = type_path.path.segments.last()?;
            if !matches!(last.arguments, syn::PathArguments::None) {
                return None;
            }
            let last_name = last.ident.to_string();
            let full_name = path_to_string(&type_path.path);
            let matched = banned_raw_types
                .iter()
                .map(|raw| raw.trim())
                .any(|raw| !raw.is_empty() && (raw == last_name || raw == full_name));
            if matched { Some(type_name.to_owned()) } else { None }
        }
        syn::Type::Reference(type_ref) if type_ref.mutability.is_none() => {
            let inner = leaf_type_matches_banned_raw(&type_ref.elem, banned_raw_types, type_name)?;
            match &type_ref.lifetime {
                Some(lt) => Some(format!("&{lt} {inner}")),
                None => Some(format!("&{inner}")),
            }
        }
        _ => None,
    }
}

fn classify_banned_quantity_type(ty: &syn::Type, banned_raw_types: &[String], type_name: &str) -> Option<String> {
    if let Some(leaf) = leaf_type_matches_banned_raw(ty, banned_raw_types, type_name) {
        return Some(leaf);
    }
    let syn::Type::Path(type_path) = ty else {
        return None;
    };
    if type_path.qself.is_some() {
        return None;
    }
    let last = type_path.path.segments.last()?;
    let syn::PathArguments::AngleBracketed(angle) = &last.arguments else {
        return None;
    };
    if (last.ident == "Option" || last.ident == "Vec") && angle.args.len() == 1 {
        let syn::GenericArgument::Type(inner_ty) = angle.args.first()? else {
            return None;
        };
        let inner_replacement = leaf_type_matches_banned_raw(inner_ty, banned_raw_types, type_name)?;
        return Some(format!("{}<{inner_replacement}>", last.ident));
    }
    None
}

fn path_belongs_to_quantity_crate(path: &Path, crate_name: Option<&str>) -> bool {
    let Some(raw) = crate_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let normalized = raw.replace('-', "_");
    path.components()
        .any(|component| component.as_os_str().to_str().is_some_and(|seg| seg == raw || seg == normalized))
}

fn collect_raw_quantity_primitive_findings(
    logical_path: &Path,
    source: &str,
    file: &syn::File,
    line_index: &LineIndex,
    receipts: &[QuantityReceipt],
    out: &mut Vec<GuardFinding>,
) {
    if receipts.is_empty() {
        return;
    }
    let mut sites = Vec::new();
    collect_public_boundary_sites(&file.items, &mut sites);
    for site in sites {
        let lower_name = site.ident_name.to_ascii_lowercase();
        let matched = receipts.iter().find_map(|receipt| {
            if path_belongs_to_quantity_crate(logical_path, receipt.crate_name.as_deref()) {
                return None;
            }
            receipt.quantities.iter().find_map(|spec| {
                if !ident_matches_quantity_stems(&lower_name, &spec.field_stems) {
                    return None;
                }
                let replacement =
                    classify_banned_quantity_type(site.ty, &spec.banned_raw_types, spec.type_name.trim())?;
                Some((receipt.crate_name.as_deref(), spec, replacement))
            })
        });
        let Some((crate_name, spec, replacement_type)) = matched else {
            continue;
        };

        let ty_span = site.ty.span();
        let start = ty_span.start();
        let end = ty_span.end();
        let Some(byte_start) = line_index.byte_offset(source, start.line, start.column) else {
            continue;
        };
        let Some(byte_end) = line_index.byte_offset(source, end.line, end.column) else {
            continue;
        };
        if byte_start >= byte_end
            || byte_end > source.len()
            || !source.is_char_boundary(byte_start)
            || !source.is_char_boundary(byte_end)
        {
            continue;
        }
        let raw_type_text = &source[byte_start..byte_end];
        let canonical_import = crate_name
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| format!("use {}::{};", name.replace('-', "_"), spec.type_name.trim()));
        let dimension = if spec.dimension.trim().is_empty() {
            "unspecified"
        } else {
            spec.dimension.trim()
        };
        let unit = if spec.unit.trim().is_empty() {
            "unspecified"
        } else {
            spec.unit.trim()
        };
        let meaning_suffix = if spec.meaning.trim().is_empty() {
            String::new()
        } else {
            format!(", meaning: {}", spec.meaning.trim())
        };

        out.push(GuardFinding {
            rule_id: RULE_RAW_QUANTITY_PRIMITIVE.to_owned(),
            severity: "warning".to_owned(),
            line: start.line.max(1),
            column: start.column + 1,
            symbol: Some(site.symbol.clone()),
            witness: None,
            message: format!(
                "{} `{}` uses banned raw primitive `{raw_type_text}` for quantity `{}` \
                 (dimension: `{dimension}`, unit: `{unit}`{meaning_suffix}); use `{replacement_type}` instead",
                site.kind_label,
                site.symbol,
                spec.type_name.trim()
            ),
            suggested_fix: Some(GuardSuggestedFix {
                byte_start,
                byte_end,
                replacement: replacement_type.clone(),
                description: format!("replace `{raw_type_text}` with `{replacement_type}`"),
                canonical_import,
                auto_apply: false,
            }),
        });
    }
}

// ============================================================================
// Mneme Compiled Guard Rules (`mneme-compiled-guards.v1`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MnemeGuardRule {
    pub rule_id: String,
    #[serde(default)]
    pub kind: String,
    pub match_pattern: String,
    #[serde(default)]
    pub scope_glob: String,
    #[serde(default)]
    pub replacement_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MnemeCompiledGuards {
    #[serde(alias = "schema_version")]
    pub schema: String,
    #[serde(default)]
    pub rules: Vec<MnemeGuardRule>,
}

pub fn parse_mneme_guards_bytes(bytes: &[u8], label: &str) -> Result<MnemeCompiledGuards, String> {
    let parsed: MnemeCompiledGuards =
        serde_json::from_slice(bytes).map_err(|error| format!("invalid mneme compiled guards `{label}`: {error}"))?;
    if parsed.schema != MNEME_COMPILED_GUARDS_SCHEMA {
        return Err(format!(
            "unsupported mneme compiled guards `{label}` schema `{}`; expected `{MNEME_COMPILED_GUARDS_SCHEMA}`",
            parsed.schema
        ));
    }
    Ok(parsed)
}

pub(crate) fn glob_matches_path(glob: &str, path: &Path) -> bool {
    let pattern = glob.trim();
    if pattern.is_empty() || pattern == "*" || pattern == "**" || pattern == "**/*" {
        return true;
    }
    let normalized = path.to_string_lossy().replace('\\', "/");
    let stripped_prefix = pattern.strip_prefix("**/");
    let matches_candidate = |candidate: &str| -> bool {
        glob_match_str(pattern, candidate) || stripped_prefix.is_some_and(|rest| glob_match_str(rest, candidate))
    };
    if matches_candidate(&normalized) {
        return true;
    }
    // Also check relative path suffixes so `crates/*-core/**` or `*.rs` matches absolute paths.
    for (idx, ch) in normalized.char_indices() {
        if ch == '/' && matches_candidate(&normalized[idx + 1..]) {
            return true;
        }
    }
    false
}

fn glob_match_str(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=p.len() {
        let is_double_star = p[i - 1] == '*' && i >= 2 && p[i - 2] == '*';
        for j in 1..=t.len() {
            dp[i][j] = match p[i - 1] {
                '*' => {
                    if is_double_star {
                        dp[i - 1][j] || dp[i][j - 1]
                    } else if t[j - 1] == '/' {
                        dp[i - 1][j]
                    } else {
                        dp[i - 1][j] || dp[i][j - 1]
                    }
                }
                '?' => t[j - 1] != '/' && dp[i - 1][j - 1],
                ch => ch == t[j - 1] && dp[i - 1][j - 1],
            };
        }
    }
    dp[p.len()][t.len()]
}

pub(crate) fn collect_mneme_guard_findings(
    logical_path: &Path,
    source: &str,
    line_index: &LineIndex,
    rules: &[MnemeGuardRule],
    out: &mut Vec<GuardFinding>,
) {
    if rules.is_empty() {
        return;
    }
    for rule in rules {
        let pattern = rule.match_pattern.as_str();
        if pattern.is_empty() || !glob_matches_path(&rule.scope_glob, logical_path) {
            continue;
        }
        let kind_lower = rule.kind.to_ascii_lowercase();
        let severity = if kind_lower.contains("error")
            || kind_lower.contains("deny")
            || kind_lower.contains("ban")
            || kind_lower.contains("forbid")
        {
            "error"
        } else {
            "warning"
        };

        let mut search_from = 0usize;
        while let Some(rel) = source[search_from..].find(pattern) {
            let byte_start = search_from + rel;
            let byte_end = byte_start + pattern.len();
            let (line, column) = line_index.line_col_for_byte(source, byte_start);
            let is_ncl =
                logical_path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ncl"));
            let line_is_comment = if is_ncl {
                !pattern.trim_start().starts_with('#')
                    && line_index.line_text(source, line).is_some_and(|text| text.trim_start().starts_with('#'))
            } else {
                !pattern.trim_start().starts_with("//")
                    && line_index.line_text(source, line).is_some_and(|text| text.trim_start().starts_with("//"))
            };
            if !line_is_comment {
                let hint = rule.replacement_hint.trim();
                let hint_suffix = if hint.is_empty() {
                    String::new()
                } else {
                    format!("; hint: {hint}")
                };
                let suggested_fix = if hint.is_empty() {
                    None
                } else {
                    Some(GuardSuggestedFix {
                        byte_start,
                        byte_end,
                        replacement: hint.to_owned(),
                        description: format!("replace `{pattern}` with `{hint}`"),
                        canonical_import: None,
                        auto_apply: false,
                    })
                };
                out.push(GuardFinding {
                    rule_id: rule.rule_id.clone(),
                    severity: severity.to_owned(),
                    line,
                    column,
                    symbol: Some(pattern.to_owned()),
                    witness: None,
                    message: format!(
                        "mneme guard `{}` ({}) matched forbidden pattern `{pattern}`{hint_suffix}",
                        rule.rule_id,
                        if rule.kind.trim().is_empty() {
                            "pattern"
                        } else {
                            rule.kind.trim()
                        }
                    ),
                    suggested_fix,
                });
            }
            search_from = byte_end;
        }
    }
}

// ============================================================================
// Nickel Drift Analyzer
// ============================================================================

pub(crate) fn load_sibling_nickel_sources(target_file: &Path) -> Vec<(String, String, String)> {
    let Some(parent) = target_file.parent() else {
        return Vec::new();
    };
    let parent_dir = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Ok(read_dir) = std::fs::read_dir(parent_dir) else {
        return Vec::new();
    };
    let target_name = target_file.file_name().map(std::ffi::OsStr::to_os_string);
    let mut sibling_paths: Vec<PathBuf> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if target_name.as_ref().is_some_and(|name| path.file_name() == Some(name.as_os_str())) {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("ncl") {
            continue;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && meta.file_type().is_file()
            && meta.len() <= MAX_SIBLING_NICKEL_BYTES as u64
        {
            sibling_paths.push(path);
        }
    }
    sibling_paths.sort();
    sibling_paths.truncate(MAX_SIBLING_NICKEL_FILES);

    let mut siblings = Vec::with_capacity(sibling_paths.len());
    for path in sibling_paths {
        if let Ok(content) = std::fs::read_to_string(&path)
            && !vein_core::is_generated_source(&content)
        {
            siblings.push((SIBLING_NICKEL_REPO.to_owned(), path.display().to_string(), content));
        }
    }
    siblings
}

pub fn analyze_nickel_source(
    logical_path: &Path,
    source: &str,
    siblings: &[(String, String, String)],
) -> Vec<GuardFinding> {
    analyze_nickel_source_with_context(logical_path, source, siblings, &[], &[])
}

pub fn analyze_nickel_source_with_context(
    logical_path: &Path,
    source: &str,
    siblings: &[(String, String, String)],
    quantity_receipts: &[QuantityReceipt],
    mneme_rules: &[MnemeGuardRule],
) -> Vec<GuardFinding> {
    let line_index = LineIndex::new(source);
    let mut findings: Vec<GuardFinding> = Vec::new();

    if let Err(syntax_err) = validate_nickel_syntax(source) {
        findings.push(GuardFinding {
            rule_id: RULE_NICKEL_SYNTAX.to_owned(),
            severity: "error".to_owned(),
            line: 1,
            column: 1,
            symbol: None,
            witness: None,
            message: format!("Nickel syntax error in `{}`: {syntax_err}", logical_path.display()),
            suggested_fix: None,
        });
    }

    let target_path = logical_path.display().to_string();
    let mut corpus: Vec<(String, String, String)> = Vec::with_capacity(siblings.len() + 2);
    corpus.push((BUILTIN_NICKEL_REPO.to_owned(), BUILTIN_NICKEL_PATH.to_owned(), BUILTIN_NICKEL_BASELINES.to_owned()));
    corpus.extend(siblings.iter().cloned());
    corpus.push((TARGET_NICKEL_REPO.to_owned(), target_path.clone(), source.to_owned()));

    let report = find_nickel_contract_drifts(&corpus);

    // Deduplicate by (drift_symbol, drift_line), preferring sibling canonical contracts over builtins.
    let mut by_site: BTreeMap<(usize, String), GuardFinding> = BTreeMap::new();
    for finding in report.findings {
        if finding.drift_repo != TARGET_NICKEL_REPO || finding.drift_path != target_path {
            continue;
        }
        let relation = match finding.relation {
            DriftRelation::StrictlyWeaker => "strictly weaker",
            DriftRelation::StrictlyStronger => "strictly stronger",
            DriftRelation::Incomparable => "incomparable",
            DriftRelation::ProvenEquivalent => continue,
        };
        let repair =
            plan_nickel_regex_repair(source, &finding.drift_symbol, finding.drift_line, &finding.canonical_regex);
        let (column, suggested_fix) = match repair {
            Some(planned) => {
                let (_, col) = line_index.line_col_for_byte(source, planned.start_byte);
                (
                    col,
                    Some(GuardSuggestedFix {
                        byte_start: planned.start_byte,
                        byte_end: planned.end_byte,
                        replacement: planned.replacement,
                        description: planned.description,
                        canonical_import: None,
                        auto_apply: true,
                    }),
                )
            }
            None => (1, None),
        };
        let guard_finding = GuardFinding {
            rule_id: RULE_NICKEL_DRIFT.to_owned(),
            severity: "warning".to_owned(),
            line: finding.drift_line.max(1),
            column,
            symbol: Some(finding.drift_symbol.clone()),
            witness: Some(finding.witness.clone()),
            message: format!(
                "Nickel contract `{}` (`{}`) is {relation} relative to canonical `{}` (`{}`); witness `{}`",
                finding.drift_symbol,
                finding.drift_regex,
                finding.canonical_symbol,
                finding.canonical_regex,
                finding.witness
            ),
            suggested_fix,
        };
        let key = (finding.drift_line, finding.drift_symbol);
        let is_sibling_source = finding.canonical_repo == SIBLING_NICKEL_REPO;
        if is_sibling_source || !by_site.contains_key(&key) {
            by_site.insert(key, guard_finding);
        }
    }

    findings.extend(by_site.into_values());
    collect_nickel_bare_quantity_findings(source, &line_index, quantity_receipts, &mut findings);
    collect_mneme_guard_findings(logical_path, source, &line_index, mneme_rules, &mut findings);
    sort_findings(&mut findings);
    findings
}

fn collect_nickel_bare_quantity_findings(
    source: &str,
    line_index: &LineIndex,
    receipts: &[QuantityReceipt],
    out: &mut Vec<GuardFinding>,
) {
    if receipts.is_empty() {
        return;
    }

    let quantity_record_spans = find_nickel_quantity_record_spans(source);

    for (zero_idx, &line_start) in line_index.line_starts.iter().enumerate() {
        let line_end = line_index.line_starts.get(zero_idx + 1).copied().unwrap_or(source.len());
        let raw_line = &source[line_start..line_end];
        let code = strip_nickel_line_comment(raw_line);
        let Some((lhs_raw, rhs_raw, rhs_rel_offset)) = split_nickel_assignment(code) else {
            continue;
        };

        let Some(field_name) = extract_nickel_lhs_field(lhs_raw) else {
            continue;
        };

        let Some((num_text, num_rel_start, num_rel_end)) = parse_bare_nickel_number(rhs_raw) else {
            continue;
        };

        let byte_start = line_start + rhs_rel_offset + num_rel_start;
        let byte_end = line_start + rhs_rel_offset + num_rel_end;
        if byte_start >= byte_end || byte_end > source.len() {
            continue;
        }

        // Skip assignments inside a `{ specification = ..., value = ... }` quantity record.
        if quantity_record_spans
            .iter()
            .any(|&(span_start, span_end)| byte_start >= span_start && byte_end <= span_end)
        {
            continue;
        }

        let lower_field = field_name.to_ascii_lowercase();
        let matched = receipts.iter().find_map(|receipt| {
            receipt.quantities.iter().find(|spec| ident_matches_quantity_stems(&lower_field, &spec.field_stems))
        });
        let Some(spec) = matched else {
            continue;
        };

        let (line, column) = line_index.line_col_for_byte(source, byte_start);
        let dimension = if spec.dimension.trim().is_empty() {
            "unspecified"
        } else {
            spec.dimension.trim()
        };
        let unit = if spec.unit.trim().is_empty() {
            "unspecified"
        } else {
            spec.unit.trim()
        };
        let type_name = spec.type_name.trim();
        let replacement = format!("{{ specification = \"{type_name}\", value = {num_text} }}");

        out.push(GuardFinding {
            rule_id: RULE_NICKEL_BARE_QUANTITY.to_owned(),
            severity: "warning".to_owned(),
            line,
            column,
            symbol: Some(field_name.to_owned()),
            witness: None,
            message: format!(
                "Nickel field `{field_name}` assigns bare numeric literal `{num_text}` for quantity `{type_name}` \
                 (dimension: `{dimension}`, unit: `{unit}`); use a typed `quantity-contracts` record \
                 `{{ specification = ..., value = {num_text} }}` matching `{type_name}`"
            ),
            suggested_fix: Some(GuardSuggestedFix {
                byte_start,
                byte_end,
                replacement,
                description: format!("wrap bare number `{num_text}` in a typed `{type_name}` quantity record"),
                canonical_import: None,
                auto_apply: false,
            }),
        });
    }
}

/// Identifies `{ ... }` record spans in Nickel source whose direct (non-nested) body
/// contains both `specification` and `value` fields (typed `quantity-contracts` records).
fn find_nickel_quantity_record_spans(source: &str) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut in_string = false;
    let mut in_comment = false;
    let mut escape = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if in_comment {
            if b == b'\n' {
                in_comment = false;
            }
            continue;
        }
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'#' => in_comment = true,
            b'"' => in_string = true,
            b'{' => stack.push((idx, String::new())),
            b'}' => {
                if let Some((open_idx, direct_text)) = stack.pop()
                    && nickel_direct_body_is_quantity_record(&direct_text)
                {
                    spans.push((open_idx, idx + 1));
                }
            }
            _ => {
                if let Some((_, top_text)) = stack.last_mut()
                    && b.is_ascii()
                {
                    top_text.push(char::from(b));
                }
            }
        }
    }
    spans
}

fn nickel_direct_body_is_quantity_record(direct_text: &str) -> bool {
    let mut has_spec = false;
    let mut has_value = false;
    for segment in direct_text.split([',', '\n', ';']) {
        if let Some((lhs, _)) = segment.split_once('=') {
            let key = lhs.split('|').next().unwrap_or(lhs).trim();
            if key == "specification" {
                has_spec = true;
            } else if key == "value" {
                has_value = true;
            }
        }
    }
    has_spec && has_value
}

fn strip_nickel_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut escape = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == b'#' {
            return &line[..idx];
        }
    }
    line
}

fn split_nickel_assignment(code: &str) -> Option<(&str, &str, usize)> {
    let bytes = code.as_bytes();
    let mut in_string = false;
    let mut escape = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        if b == b'"' {
            in_string = true;
            continue;
        }
        if b == b'=' {
            let prev = idx.checked_sub(1).and_then(|i| bytes.get(i)).copied();
            let next = bytes.get(idx + 1).copied();
            let is_operator = matches!(prev, Some(b'=' | b'!' | b'<' | b'>')) || matches!(next, Some(b'=' | b'>'));
            if !is_operator {
                return Some((&code[..idx], &code[idx + 1..], idx + 1));
            }
        }
    }
    None
}

fn extract_nickel_lhs_field(lhs_raw: &str) -> Option<&str> {
    let mut lhs = lhs_raw.trim();
    if let Some(rest) = lhs.strip_prefix("let ") {
        lhs = rest.trim_start();
    }
    // Strip optional contract annotation (`field | Number`)
    if let Some((before_pipe, _)) = lhs.split_once('|') {
        lhs = before_pipe.trim_end();
    }
    // Strip optional leading `{` or `,`
    lhs = lhs.trim_start_matches(['{', ',', ' ', '\t']).trim();
    if lhs.is_empty() {
        return None;
    }
    // For dotted paths (`config.timeout_ms`), take the leaf identifier.
    let candidate = lhs.rsplit('.').next().unwrap_or(lhs).trim();
    if candidate.is_empty() {
        return None;
    }
    let valid = candidate.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if valid { Some(candidate) } else { None }
}

fn parse_bare_nickel_number(rhs_raw: &str) -> Option<(&str, usize, usize)> {
    let leading_ws = rhs_raw.len() - rhs_raw.trim_start().len();
    let trimmed = &rhs_raw[leading_ws..];
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = 0usize;
    if bytes[pos] == b'-' {
        pos += 1;
    }
    let digits_start = pos;
    while pos < bytes.len() && (bytes[pos].is_ascii_digit() || bytes[pos] == b'_') {
        pos += 1;
    }
    if pos == digits_start {
        return None;
    }
    if pos < bytes.len() && bytes[pos] == b'.' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit) {
        pos += 1;
        while pos < bytes.len() && (bytes[pos].is_ascii_digit() || bytes[pos] == b'_') {
            pos += 1;
        }
    }
    let num_slice = &trimmed[..pos];
    let trailing = trimmed[pos..].trim();
    let clean_trailing = trailing.is_empty()
        || trailing.starts_with(',')
        || trailing.starts_with(';')
        || trailing.starts_with('}')
        || trailing == "in"
        || trailing.starts_with("in ");
    if !clean_trailing {
        return None;
    }
    Some((num_slice, leading_ws, leading_ws + pos))
}

// ============================================================================
// Noble `.nssa` Tier-0 Structural Guard
// ============================================================================

pub fn analyze_nssa_source(logical_path: &Path, source: &str, mneme_rules: &[MnemeGuardRule]) -> Vec<GuardFinding> {
    let line_index = LineIndex::new(source);
    let mut findings: Vec<GuardFinding> = Vec::new();
    let mut saw_precondition = false;

    for (zero_idx, &line_start) in line_index.line_starts.iter().enumerate() {
        let line_num = zero_idx + 1;
        let line_end = line_index.line_starts.get(zero_idx + 1).copied().unwrap_or(source.len());
        let raw_line = &source[line_start..line_end];
        let code = raw_line.split_once("//").map_or(raw_line, |(prefix, _)| prefix);
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed == "@pre" || trimmed.starts_with("@pre ") || trimmed.starts_with("@pre\t") {
            saw_precondition = true;
            continue;
        }

        if trimmed.starts_with("fn ") || trimmed.starts_with("fn\t") {
            let fn_rel = code.find("fn").unwrap_or(0);
            let fn_byte_start = line_start + fn_rel;
            let fn_name = trimmed[2..]
                .trim_start()
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '.')
                .next()
                .unwrap_or("<anonymous>")
                .to_owned();
            if nssa_fn_has_buffer_param(source, fn_byte_start) && !saw_precondition {
                let (_, col) = line_index.line_col_for_byte(source, fn_byte_start);
                findings.push(GuardFinding {
                    rule_id: RULE_NSSA_MISSING_PRECONDITION.to_owned(),
                    severity: "error".to_owned(),
                    line: line_num,
                    column: col,
                    symbol: Some(fn_name.clone()),
                    witness: None,
                    message: format!(
                        "Noble `.nssa` buffer kernel `{fn_name}` has `buf.*` parameter(s) without an `@pre` bounds precondition above `fn`"
                    ),
                    suggested_fix: Some(GuardSuggestedFix {
                        byte_start: fn_byte_start,
                        byte_end: (fn_byte_start + 2).min(source.len()),
                        replacement: "@pre readable_const 0 8\nfn".to_owned(),
                        description: format!("add `@pre` bounds precondition above `{fn_name}`"),
                        canonical_import: None,
                        auto_apply: false,
                    }),
                });
            }
            saw_precondition = false;
        } else if !trimmed.starts_with('@') {
            // Any non-annotation code line resets pending `@pre` unless it's inside a body.
            if trimmed.starts_with('}') {
                saw_precondition = false;
            }
        }

        // Scan code tokens on this line for unbounded loops and forbidden constructs.
        scan_nssa_line_tokens(code, line_start, line_num, &mut findings);
    }

    collect_mneme_guard_findings(logical_path, source, &line_index, mneme_rules, &mut findings);
    sort_findings(&mut findings);
    findings
}

fn nssa_fn_has_buffer_param(source: &str, fn_byte_start: usize) -> bool {
    let tail = &source[fn_byte_start..];
    let Some(open_paren) = tail.find('(') else {
        return false;
    };
    let after_open = &tail[open_paren + 1..];
    let Some(close_paren) = after_open.find(')') else {
        return false;
    };
    let params = &after_open[..close_paren];
    // Match `buf.` at token boundary (e.g. `buf.u8 %out`, `buf.u64 %dst`).
    for (idx, _) in params.match_indices("buf.") {
        let prev_is_ident = idx
            .checked_sub(1)
            .and_then(|i| params.as_bytes().get(i))
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_');
        if !prev_is_ident {
            return true;
        }
    }
    false
}

fn scan_nssa_line_tokens(code: &str, line_start: usize, line_num: usize, out: &mut Vec<GuardFinding>) {
    // 1. Check raw pointer syntax `*const` / `*mut`
    for raw_ptr_tok in ["*const", "*mut"] {
        let mut search = 0usize;
        while let Some(rel) = code[search..].find(raw_ptr_tok) {
            let abs = search + rel;
            let col = code[..abs].chars().count() + 1;
            out.push(GuardFinding {
                rule_id: RULE_NSSA_FORBIDDEN_CONSTRUCT.to_owned(),
                severity: "error".to_owned(),
                line: line_num,
                column: col,
                symbol: Some(raw_ptr_tok.to_owned()),
                witness: None,
                message: format!(
                    "forbidden raw pointer construct `{raw_ptr_tok}` in Noble `.nssa` kernel; use typed `buf.*` regions with `@pre` bounds"
                ),
                suggested_fix: None,
            });
            search = abs + raw_ptr_tok.len();
        }
    }

    // 2. Scan identifier/dotted tokens (e.g. `while`, `loop`, `unsafe`, `call_indirect`, `ptr.load`)
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.') {
                i += 1;
            }
            // Ignore `%ident` SSA registers if preceded by `%`
            let preceded_by_percent = start > 0 && bytes[start - 1] == b'%';
            if preceded_by_percent {
                continue;
            }
            let tok = &code[start..i];
            let col = code[..start].chars().count() + 1;
            let byte_start = line_start + start;
            let byte_end = line_start + i;
            if tok == "while" || tok == "loop" {
                out.push(GuardFinding {
                    rule_id: RULE_NSSA_UNBOUNDED_LOOP.to_owned(),
                    severity: "error".to_owned(),
                    line: line_num,
                    column: col,
                    symbol: Some(tok.to_owned()),
                    witness: None,
                    message: format!(
                        "unbounded `{tok}` construct is forbidden in Noble `.nssa` kernels; use bounded `for %i in 0..%n`"
                    ),
                    suggested_fix: Some(GuardSuggestedFix {
                        byte_start,
                        byte_end,
                        replacement: "for %i in 0..%len".to_owned(),
                        description: format!("replace unbounded `{tok}` with bounded `for %i in 0..%len`"),
                        canonical_import: None,
                        auto_apply: false,
                    }),
                });
            } else if matches!(tok, "unsafe" | "call_indirect" | "raw_ptr" | "inttoptr" | "ptrtoint" | "ptr_cast")
                || tok.starts_with("ptr.")
            {
                out.push(GuardFinding {
                    rule_id: RULE_NSSA_FORBIDDEN_CONSTRUCT.to_owned(),
                    severity: "error".to_owned(),
                    line: line_num,
                    column: col,
                    symbol: Some(tok.to_owned()),
                    witness: None,
                    message: format!(
                        "forbidden construct `{tok}` in Noble `.nssa` kernel; Noble SSA kernels forbid raw pointers, `unsafe`, and indirect calls"
                    ),
                    suggested_fix: None,
                });
            }
        } else {
            i += 1;
        }
    }
}

// ============================================================================
// Atomic Fix Application with Pre-Write Syntax Validation
// ============================================================================

pub fn apply_fixes_in_memory(
    extension: Option<&str>,
    source: &str,
    findings: &[GuardFinding],
) -> Result<(String, usize), String> {
    let mut edits: Vec<(usize, usize, &str)> = findings
        .iter()
        .filter_map(|finding| finding.suggested_fix.as_ref())
        .filter(|fix| fix.auto_apply)
        .filter(|fix| {
            fix.byte_start < fix.byte_end
                && fix.byte_end <= source.len()
                && source.is_char_boundary(fix.byte_start)
                && source.is_char_boundary(fix.byte_end)
        })
        .map(|fix| (fix.byte_start, fix.byte_end, fix.replacement.as_str()))
        .collect();

    if edits.is_empty() {
        return Ok((source.to_owned(), 0));
    }

    edits.sort_by_key(|&(start, end, _)| (start, end));
    let mut non_overlapping: Vec<(usize, usize, &str)> = Vec::with_capacity(edits.len());
    let mut last_end = 0usize;
    for edit in edits {
        if edit.0 >= last_end {
            last_end = edit.1;
            non_overlapping.push(edit);
        }
    }

    let mut patched = source.to_owned();
    for &(start, end, replacement) in non_overlapping.iter().rev() {
        patched.replace_range(start..end, replacement);
    }

    match extension {
        Some("rs") => {
            syn::parse_file(&patched)
                .map_err(|error| format!("guard --fix produced invalid Rust syntax (aborting write): {error}"))?;
        }
        Some("ncl") => {
            validate_nickel_syntax(&patched)
                .map_err(|error| format!("guard --fix produced invalid Nickel syntax (aborting write): {error}"))?;
        }
        _ => {}
    }

    Ok((patched, non_overlapping.len()))
}

fn apply_fixes_atomically(
    target: &Path,
    extension: Option<&str>,
    source: &str,
    findings: &[GuardFinding],
) -> Result<usize, String> {
    let (patched, applied_count) = apply_fixes_in_memory(extension, source, findings)?;
    if applied_count == 0 || patched == source {
        return Ok(0);
    }

    let parent = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let file_name = target.file_name().and_then(|name| name.to_str()).unwrap_or("guard-target");
    let tmp_name = format!(".{file_name}.octet-guard-{}.tmp", std::process::id());
    let tmp_path = parent.join(tmp_name);

    std::fs::write(&tmp_path, patched.as_bytes())
        .map_err(|error| format!("write temporary fixed file `{}`: {error}", tmp_path.display()))?;
    if let Err(error) = std::fs::rename(&tmp_path, target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("atomically replace `{}` with fixed file: {error}", target.display()));
    }
    Ok(applied_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cli_accepts_all_flags_and_rejects_stdin_with_fix() {
        let argv = [
            "src/lib.rs",
            "--pure-core",
            "--kamacite-receipt",
            "receipt.json",
            "--kamacite-receipt=other.json",
            "--fix",
            "--fail-on-findings",
            "--output-format=json",
        ]
        .map(String::from);
        let parsed = parse_cli(&argv).expect("valid guard args");
        assert_eq!(parsed.files, vec![PathBuf::from("src/lib.rs")]);
        assert!(!parsed.stdin);
        assert!(parsed.pure_core);
        assert!(parsed.fix);
        assert!(parsed.fail_on_findings);
        assert_eq!(parsed.output_format, GuardOutputFormat::Json);
        assert_eq!(parsed.kamacite_receipts, vec![PathBuf::from("receipt.json"), PathBuf::from("other.json")]);

        let conflicting = ["src/lib.rs", "--stdin", "--fix"].map(String::from);
        let err = parse_cli(&conflicting).expect_err("stdin + fix must fail closed");
        assert!(err.contains("--stdin"), "{err}");
        assert!(err.contains("--fix"), "{err}");
    }

    #[test]
    fn safety_and_structure_rules_fire_and_skip_cfg_test() {
        let src = r#"
#[allow(clippy::needless_return)]
pub fn noisy(flag: bool, a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32) {
    let _ = Some(1).unwrap();
    let _ = Some(2).expect("boom");
    if flag {
        if a > 0 {
            if b > 0 {
                if c > 0 {
                    assert!(d > 0 && e > 0);
                }
            }
        }
    }
    if f > 0 {
        panic!("nope");
    } else if g > 0 {
        todo!();
    }
}

// octet-allow: intentional test of justification comment
#[allow(clippy::too_many_arguments)]
fn justified_only() {}

#[cfg(test)]
mod tests {
    #[test]
    fn allowed_in_tests() {
        let _ = Some(1).unwrap();
        let _ = Some(2).expect("ok in test");
        panic!("ok in test");
        todo!();
    }
}
"#;
        let registry = build_domain_type_registry(&[]);
        let findings = analyze_rust_source(Path::new("src/app.rs"), src, false, &registry).expect("analyze");
        let rules: BTreeSet<&str> = findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(rules.contains(RULE_NO_UNWRAP), "{rules:?}");
        assert!(rules.contains(RULE_NO_EXPECT), "{rules:?}");
        assert!(rules.contains(RULE_NO_PANIC), "{rules:?}");
        assert!(rules.contains(RULE_NO_TODO), "{rules:?}");
        assert!(rules.contains(RULE_UNJUSTIFIED_ALLOW), "{rules:?}");
        assert!(rules.contains(RULE_COMPOUND_ASSERTION), "{rules:?}");
        assert!(rules.contains(RULE_TOO_MANY_PARAMETERS), "{rules:?}");
        assert!(rules.contains(RULE_RAW_BOOL_PARAMETER), "{rules:?}");
        assert!(rules.contains(RULE_NESTED_CONDITIONALS), "{rules:?}");

        // Only 1 unjustified_allow (the justified one must NOT fire)
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_UNJUSTIFIED_ALLOW).count(), 1);
        // No findings from #[cfg(test)] mod tests
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_NO_UNWRAP).count(), 1);
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_NO_EXPECT).count(), 1);
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_NO_PANIC).count(), 1);
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_NO_TODO).count(), 1);
    }

    #[test]
    fn pure_core_flags_io_and_ambient_clock() {
        let src = r#"
use std::fs::read_to_string;
use std::time::SystemTime;

pub fn bad() {
    let _ = read_to_string("a");
    let _ = std::env::var("HOME");
    let _ = SystemTime::now();
    let _ = std::time::Instant::now();
}
"#;
        let registry = build_domain_type_registry(&[]);
        let findings =
            analyze_rust_source(Path::new("crates/foo-core/src/lib.rs"), src, true, &registry).expect("analyze");
        assert!(findings.iter().any(|f| f.rule_id == RULE_IMPURE_CORE_IO));
        assert_eq!(findings.iter().filter(|f| f.rule_id == RULE_AMBIENT_CLOCK).count(), 2);
        assert!(path_is_pure_core(Path::new("crates/foo-core/src/lib.rs")));
        assert!(!path_is_pure_core(Path::new("crates/foo-cli/src/lib.rs")));
    }

    #[test]
    fn compound_assertion_fix_produces_valid_rust() {
        let src = "fn check(a: bool, b: bool) {\n    assert!(a && b);\n}\n";
        let registry = build_domain_type_registry(&[]);
        let findings = analyze_rust_source(Path::new("src/lib.rs"), src, false, &registry).expect("analyze");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].rule_id, RULE_COMPOUND_ASSERTION);
        let (patched, applied) = apply_fixes_in_memory(Some("rs"), src, &findings).expect("apply fix");
        assert_eq!(applied, 1);
        assert_eq!(patched, "fn check(a: bool, b: bool) {\n    assert!(a);\n    assert!(b);\n}\n");
    }

    #[test]
    fn nickel_drift_detects_uppercase_hex_and_fixes_cleanly() {
        let src = "let Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-fA-F]{64}$\" s) in\n{}\n";
        let findings = analyze_nickel_source(Path::new("contracts/policy.ncl"), src, &[]);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule_id, RULE_NICKEL_DRIFT);
        assert!(findings[0].witness.is_some());
        let (patched, applied) = apply_fixes_in_memory(Some("ncl"), src, &findings).expect("apply nickel fix");
        assert_eq!(applied, 1);
        assert!(patched.contains("\"^[0-9a-f]{64}$\""), "{patched}");
    }

    #[test]
    fn parse_and_match_dylint_core_source_scopes_handles_boundaries_and_ancestors() {
        let scopes = parse_core_source_scopes_bytes(
            b"[octet]\ncore_source_scopes = [\"crates/mneme-notes/src/\", \"./src/core.rs\", \".\", \"../escape\"]\n",
            "dylint.toml",
        )
        .expect("parse scopes");
        assert_eq!(scopes, vec!["crates/mneme-notes/src/", "./src/core.rs", ".", "../escape"]);

        assert!(path_matches_core_source_scopes(Path::new("crates/mneme-notes/src/foo.rs"), &scopes));
        assert!(path_matches_core_source_scopes(Path::new("crates/mneme-notes/src/nested/bar.rs"), &scopes));
        assert!(path_matches_core_source_scopes(Path::new("src/core.rs"), &scopes));
        assert!(!path_matches_core_source_scopes(Path::new("crates/mneme-notes/src_extra/foo.rs"), &scopes));
        assert!(!path_matches_core_source_scopes(Path::new("crates/mneme-cli/src/foo.rs"), &scopes));
        assert!(!path_matches_core_source_scopes(Path::new("crates/other/src/core.rs"), &scopes));

        let legacy_scopes = parse_core_source_scopes_bytes(
            b"[slotcar]\ncore_source_scopes = [\"crates/notes/src\"]\n",
            "dylint.toml",
        )
        .expect("parse legacy scopes");
        assert_eq!(legacy_scopes, vec!["crates/notes/src"]);

        let repo = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            repo.path().join("dylint.toml"),
            "[octet]\ncore_source_scopes = [\"crates/mneme-notes/src/\"]\n",
        )
        .expect("write dylint.toml");
        let notes_dir = repo.path().join("crates/mneme-notes/src");
        let cli_dir = repo.path().join("crates/mneme-cli/src");
        std::fs::create_dir_all(&notes_dir).expect("mkdir notes");
        std::fs::create_dir_all(&cli_dir).expect("mkdir cli");

        let mut cache = DylintScopeCache::new(Some(repo.path().to_path_buf()));
        assert!(cache.path_is_in_core_scope(Path::new("crates/mneme-notes/src/foo.rs")));
        assert!(cache.path_is_in_core_scope(&notes_dir.join("new_dir/not_yet_created.rs")));
        assert!(!cache.path_is_in_core_scope(Path::new("crates/mneme-cli/src/foo.rs")));

        let mut sub_cache = DylintScopeCache::new(Some(cli_dir));
        assert!(sub_cache.path_is_in_core_scope(Path::new("../../mneme-notes/src/foo.rs")));
        assert!(!sub_cache.path_is_in_core_scope(Path::new("foo.rs")));
    }
}
