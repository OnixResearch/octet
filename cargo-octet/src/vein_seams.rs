//! `cargo octet seams`: duplicated-code seam detection through vein-core.
//!
//! This shell owns the filesystem: it walks every target directory through a capability root
//! in sorted order, under fixed file-count, file-size, and depth bounds, and hands the resulting
//! `(repo, path, source)` corpus to vein-core's pure, zero-I/O analysis. Human and JSON output
//! come from `vein_core::octet_api::check_sources_for_seams`; SARIF output is vein-core's own
//! SARIF 2.1.0 rendering of the same analysis.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use syn::spanned::Spanned;
use vein_core::Analyzer;
use vein_core::CrossRepoPolicy;
use vein_core::TestPolicy;
use vein_core::algo_equiv::canonicalize_algo_expr;
use vein_core::algo_equiv::lower_item_fn;
use vein_core::extract::MirFunctionSummary;
use vein_core::extract::find_mir_equivalences;
use vein_core::extract::parse_mir_json;
use vein_core::fleet_index::FleetLeafIndex;
use vein_core::fleet_index::extract_source_for_fleet_query;
use vein_core::index::AnalysisConfig;
use vein_core::index::AnalysisReport;
use vein_core::nickel_drift::find_nickel_contract_drifts;
use vein_core::nickel_drift::plan_nickel_regex_repair;
use vein_core::nickel_rust_equiv::find_rust_nickel_candidates;
use vein_core::octet_api::OctetSeamCheckConfig;
use vein_core::octet_api::OctetSeamDiagnostic;
use vein_core::octet_api::RULE_ALGO_EQUIV;
use vein_core::octet_api::RULE_RUST_NICKEL_DRIFT;
use vein_core::octet_api::RULE_SEMANTIC_DRIFT;
use vein_core::octet_api::SeamSeverity;
use vein_core::semantic_drift::DriftRelation;
use vein_core::semantic_drift::SemanticDriftConfig;

use crate::cap_fs::ArtifactRoot;
use crate::cap_fs::RootEntryKind;
use crate::cap_fs::RootRelativePath;
use crate::cap_fs::SourceRoot;
use crate::cli::OutputFormat;
use crate::cli::SeamsArgs;

const SCHEMA_VERSION: &str = "octet-seams/v1";
const SEAMS_FOUND_EXIT: i32 = 1;
const MAX_TARGETS: usize = 64;
const RUST_SOURCE_SUFFIX: &str = ".rs";
const NICKEL_SOURCE_SUFFIX: &str = ".ncl";
/// Directory names never descended into; hidden entries are skipped separately.
const SKIPPED_DIRS: [&str; 4] = ["target", "vendor", "node_modules", "result"];
/// Prefix of Nix output links such as `result-bin`.
const SKIPPED_DIR_PREFIX: &str = "result-";
/// Directory names skipped unless `--include-tests` is given.
const TEST_DIRS: [&str; 4] = ["tests", "benches", "examples", "fixtures"];
const SKIP_OVERSIZE: &str = "exceeds the per-file byte limit";
const SKIP_NOT_UTF8: &str = "contents are not UTF-8";
const SKIP_NAME_NOT_UTF8: &str = "entry name is not UTF-8";
const SKIP_GENERATED: &str = "generated source file";

const DEFAULT_LIMITS: WalkLimits = WalkLimits {
    max_files: 20_000,
    max_file_bytes: 2 * 1024 * 1024,
    max_depth: 64,
};
/// Maximum allowed serialized `FleetLeafIndex` JSON file size (16 MiB).
const MAX_FLEET_INDEX_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum allowed serialized MIR / Charon LLBC JSON file size (64 MiB).
const MAX_MIR_JSON_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum allowed serialized Kamacite domain-types codegen receipt JSON file size (16 MiB).
const MAX_KAMACITE_RECEIPT_BYTES: u64 = 16 * 1024 * 1024;
/// Expected `schema_version` for Kamacite domain-types codegen receipts.
const KAMACITE_DOMAIN_TYPES_SCHEMA: &str = "kamacite.domain-types-codegen.v1";
/// Schema identifier for deterministic machine-applicable fix plans (`--emit-rustfix`).
const RUSTFIX_PLAN_SCHEMA: &str = "octet.seams.rustfix-plan.v1";
/// Schema identifier for bounded content-addressed per-file single-file seam cache entries.
const SEAM_CACHE_SCHEMA: &str = "octet.seams.file-cache.v1";
/// Versioned subdirectory inside `--cache-dir` holding sharded cache entries.
const SEAM_CACHE_VERSION_DIR: &str = "v1";
/// Maximum allowed serialized size (1 MiB) for one per-file cache entry.
const MAX_CACHE_ENTRY_BYTES: u64 = 1024 * 1024;
/// Diagnostic code for ad-hoc `&str -> bool` raw domain validators re-implementing or weakening
/// a canonical domain validator.
const RULE_RAW_DOMAIN_VALIDATOR: &str = "octet.seams.raw_domain_validator";
/// Diagnostic code for public struct fields and public function parameters typed as raw strings
/// when their identifier matches a registered domain boundary name.
const RULE_RAW_DOMAIN_STRING_FIELD: &str = "octet.seams.raw_domain_string_field";
/// Diagnostic code for cross-crate MIR-level algorithmic equivalences from `--mir-json`.
const RULE_MIR_EQUIV: &str = "vein/mir-equiv";
/// Diagnostic code for Nickel-vs-Nickel anchored regex contract drift from `--nickel-drift`.
const RULE_NICKEL_DRIFT: &str = "vein/nickel-drift";

/// Bounds on one `seams` walk; exceeding `max_files` or `max_depth` fails closed.
#[derive(Clone, Copy, Debug)]
struct WalkLimits {
    /// Source files read across all targets.
    max_files: usize,
    /// Larger files are skipped and listed.
    max_file_bytes: u64,
    /// Directory levels below each target.
    max_depth: usize,
}

#[derive(Debug, serde::Serialize)]
struct SeamTarget {
    repo: String,
    path: String,
}

#[derive(Debug, serde::Serialize)]
struct SkippedSource {
    repo: String,
    path: String,
    reason: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceKind {
    Rust,
    Nickel,
}

#[derive(Debug, Default)]
struct Corpus {
    /// `(repo, path, source)` triples for Rust files, sorted by repo then path.
    sources: Vec<(String, String, String)>,
    /// `(repo, path, source)` triples for Nickel files when `--rust-nickel-drift` or
    /// `--nickel-drift` is enabled.
    nickel_sources: Vec<(String, String, String)>,
    skipped: Vec<SkippedSource>,
    /// Pre-computed per-file `octet.seams.raw_domain_validator` diagnostics.
    raw_domain_validator_diagnostics: Vec<SeamDiagnostic>,
    /// Pre-computed per-file `octet.seams.raw_domain_string_field` diagnostics.
    raw_domain_string_diagnostics: Vec<SeamDiagnostic>,
}

impl Corpus {
    fn total_files(&self) -> usize {
        self.sources.len() + self.nickel_sources.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SuggestedFix {
    canonical_import: String,
    newtype_recommendation: String,
    replacement_snippet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    replacement_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    byte_start: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    byte_end: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_column: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct RustfixReplacement {
    path: String,
    repo: String,
    rule_id: String,
    byte_start: usize,
    byte_end: usize,
    replacement: String,
    message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct RustfixPlan {
    schema: &'static str,
    replacements: Vec<RustfixReplacement>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct NickelDriftDetails {
    drift_symbol: String,
    drift_path: String,
    drift_line: usize,
    relation: String,
    witness: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reverse_witness: Option<String>,
    canonical_regex: String,
    drift_regex: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct SeamDiagnostic {
    #[serde(flatten)]
    diagnostic: OctetSeamDiagnostic,
    #[serde(skip_serializing_if = "Option::is_none")]
    suggested_fix: Option<SuggestedFix>,
    #[serde(flatten, default, skip_serializing_if = "Option::is_none")]
    nickel_drift: Option<NickelDriftDetails>,
}

impl SeamDiagnostic {
    fn plain(diagnostic: OctetSeamDiagnostic) -> Self {
        Self {
            diagnostic,
            suggested_fix: None,
            nickel_drift: None,
        }
    }
}

#[derive(serde::Serialize)]
struct SeamsJsonReport<'a> {
    schema_version: &'static str,
    cross_repo: CrossRepoPolicy,
    test_policy: TestPolicy,
    min_fn_tokens: usize,
    targets: &'a [SeamTarget],
    files_scanned: usize,
    skipped: &'a [SkippedSource],
    rule_counts: BTreeMap<&'a str, usize>,
    diagnostics: &'a [SeamDiagnostic],
}

#[derive(Debug)]
struct SeamsOutcome {
    rendered: String,
    seams_found: bool,
}

pub(crate) fn run(args: &SeamsArgs) -> Result<i32, String> {
    let outcome = execute(args, DEFAULT_LIMITS)?;
    print!("{}", outcome.rendered);
    Ok(exit_code(args, &outcome))
}

fn exit_code(args: &SeamsArgs, outcome: &SeamsOutcome) -> i32 {
    if args.fail_on_seams && outcome.seams_found {
        SEAMS_FOUND_EXIT
    } else {
        0
    }
}

fn execute(args: &SeamsArgs, limits: WalkLimits) -> Result<SeamsOutcome, String> {
    if args.changed_only && args.diff_base.is_none() {
        return Err("`--changed-only` requires `--diff-base <REV>`".to_owned());
    }
    let targets = resolve_targets(&args.paths)?;
    let fleet_index = match &args.fleet_index {
        Some(path) if args.output_format == OutputFormat::Sarif => {
            return Err(
                "`--fleet-index` cannot be combined with `--output-format sarif`; use `human` or `json`".to_owned()
            );
        }
        Some(path) => Some(load_fleet_index(path)?),
        None => None,
    };
    let mir_summaries = match &args.mir_json {
        Some(path) => Some(load_mir_json(path)?),
        None => None,
    };
    let kamacite_types = load_kamacite_receipts(&args.kamacite_receipts)?;
    let file_cache = if !args.no_cache
        && let Some(cache_dir) = &args.cache_dir
    {
        Some(SeamFileCache::open(cache_dir)?)
    } else {
        None
    };
    let validator_registry = if args.ban_raw_domain_validators || fleet_index.is_some() {
        build_domain_validator_registry(fleet_index.as_ref(), args.ban_raw_domain_validators)
    } else {
        Vec::new()
    };
    let domain_type_registry = if args.ban_raw_domain_strings || !kamacite_types.is_empty() {
        build_domain_type_registry(&kamacite_types, args.ban_raw_domain_strings)
    } else {
        Vec::new()
    };
    let rule_flags_fingerprint = compute_rule_flags_fingerprint(
        args.include_tests,
        args.ban_raw_domain_validators,
        args.ban_raw_domain_strings,
        &validator_registry,
        &domain_type_registry,
    );
    let single_file = SingleFileScanContext {
        cache: file_cache.as_ref(),
        rule_flags_fingerprint,
        validator_registry,
        domain_type_registry,
        include_tests: args.include_tests,
    };
    let diff_ranges = if args.changed_only {
        let diff_base = args
            .diff_base
            .as_deref()
            .ok_or_else(|| "`--changed-only` requires `--diff-base <REV>`".to_owned())?;
        Some(resolve_diff_ranges_by_repo(&targets, &args.paths, diff_base)?)
    } else {
        None
    };

    let mut corpus = Corpus::default();
    for (target, path) in targets.iter().zip(&args.paths) {
        let walker = Walker {
            root: SourceRoot::open_existing(path)?,
            repo: &target.repo,
            include_tests: args.include_tests,
            include_nickel: args.rust_nickel_drift || args.nickel_drift,
            limits,
        };
        if let Some(ranges) = &diff_ranges {
            walker.collect_changed_only(&mut corpus, ranges.get(&target.repo), &single_file)?;
        } else {
            walker.collect(&mut corpus, &single_file)?;
        }
    }
    corpus.sources.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    corpus.nickel_sources.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    corpus.skipped.sort_by(|left, right| (&left.repo, &left.path).cmp(&(&right.repo, &right.path)));
    sort_raw_domain_validator_diagnostics(&mut corpus.raw_domain_validator_diagnostics);
    sort_raw_domain_string_diagnostics(&mut corpus.raw_domain_string_diagnostics);

    let diff_ranges = match (diff_ranges, &args.diff_base) {
        (Some(ranges), _) => Some(ranges),
        (None, Some(diff_base)) => Some(resolve_diff_ranges_by_repo(&targets, &args.paths, diff_base)?),
        (None, None) => None,
    };
    let config = seam_config(args);
    match args.output_format {
        OutputFormat::Human => {
            let mut diagnostics =
                collect_diagnostics(&corpus, fleet_index.as_ref(), mir_summaries.as_deref(), &config, args);
            if let Some(ranges) = &diff_ranges {
                filter_diagnostics_by_diff(&mut diagnostics, ranges);
            }
            if let Some(rustfix_path) = &args.emit_rustfix {
                let plan = build_rustfix_plan(&diagnostics);
                write_rustfix_plan(rustfix_path, &plan)?;
            }
            Ok(SeamsOutcome {
                rendered: render_human(&targets, &corpus, &config, &diagnostics),
                seams_found: !diagnostics.is_empty(),
            })
        }
        OutputFormat::Json => {
            let mut diagnostics =
                collect_diagnostics(&corpus, fleet_index.as_ref(), mir_summaries.as_deref(), &config, args);
            if let Some(ranges) = &diff_ranges {
                filter_diagnostics_by_diff(&mut diagnostics, ranges);
            }
            if let Some(rustfix_path) = &args.emit_rustfix {
                let plan = build_rustfix_plan(&diagnostics);
                write_rustfix_plan(rustfix_path, &plan)?;
            }
            Ok(SeamsOutcome {
                rendered: render_json(&targets, &corpus, &config, &diagnostics)?,
                seams_found: !diagnostics.is_empty(),
            })
        }
        OutputFormat::Sarif => {
            let mut analyzer = Analyzer::new(config.analysis.clone());
            for (repo, path, source) in &corpus.sources {
                analyzer.ingest_source(repo, path, source);
            }
            let mut report = analyzer.finish();
            let mut extra_diagnostics =
                collect_sarif_extra_diagnostics(&corpus, mir_summaries.as_deref(), &config, args);
            if let Some(ranges) = &diff_ranges {
                filter_report_by_diff(&mut report, ranges);
                filter_diagnostics_by_diff(&mut extra_diagnostics, ranges);
            }
            if let Some(rustfix_path) = &args.emit_rustfix {
                let plan = build_rustfix_plan(&extra_diagnostics);
                write_rustfix_plan(rustfix_path, &plan)?;
            }
            let mut rendered = render_sarif_with_extras(&report, &extra_diagnostics)?;
            rendered.push('\n');
            Ok(SeamsOutcome {
                rendered,
                seams_found: !report.matches.is_empty()
                    || !report.structural_type_clusters.is_empty()
                    || !extra_diagnostics.is_empty(),
            })
        }
    }
}

fn collect_diagnostics(
    corpus: &Corpus,
    fleet_index: Option<&FleetLeafIndex>,
    mir_summaries: Option<&[MirFunctionSummary]>,
    config: &OctetSeamCheckConfig,
    args: &SeamsArgs,
) -> Vec<SeamDiagnostic> {
    let mut diagnostics: Vec<SeamDiagnostic> = vein_core::octet_api::check_sources_for_seams(&corpus.sources, config)
        .into_iter()
        .map(SeamDiagnostic::plain)
        .collect();
    if let Some(index) = fleet_index {
        diagnostics.extend(
            vein_core::octet_api::check_sources_against_fleet_index(&corpus.sources, index, config)
                .into_iter()
                .map(SeamDiagnostic::plain),
        );
    }
    if args.semantic_drift {
        let drift_config = SemanticDriftConfig::default();
        diagnostics.extend(
            vein_core::octet_api::check_sources_for_semantic_drift(
                &corpus.sources,
                drift_config.min_nodes,
                drift_config.min_similarity,
                SeamSeverity::Warning,
            )
            .into_iter()
            .map(SeamDiagnostic::plain),
        );
    }
    if args.rust_nickel_drift {
        diagnostics.extend(
            collect_rust_nickel_drift_diagnostics(&corpus.sources, &corpus.nickel_sources)
                .into_iter()
                .map(SeamDiagnostic::plain),
        );
    }
    if args.nickel_drift {
        diagnostics.extend(collect_nickel_drift_diagnostics(&corpus.nickel_sources, args.cross_repo));
    }
    diagnostics.extend(corpus.raw_domain_validator_diagnostics.iter().cloned());
    diagnostics.extend(corpus.raw_domain_string_diagnostics.iter().cloned());
    if let Some(summaries) = mir_summaries {
        diagnostics.extend(collect_mir_equiv_diagnostics(summaries, args.cross_repo));
    }
    diagnostics
}

fn collect_sarif_extra_diagnostics(
    corpus: &Corpus,
    mir_summaries: Option<&[MirFunctionSummary]>,
    config: &OctetSeamCheckConfig,
    args: &SeamsArgs,
) -> Vec<SeamDiagnostic> {
    let mut extra = Vec::new();
    if config.include_algo_equiv {
        extra.extend(
            vein_core::octet_api::check_sources_for_seams(&corpus.sources, config)
                .into_iter()
                .filter(|diagnostic| diagnostic.rule_id == RULE_ALGO_EQUIV)
                .map(SeamDiagnostic::plain),
        );
    }
    if args.semantic_drift {
        let drift_config = SemanticDriftConfig::default();
        extra.extend(
            vein_core::octet_api::check_sources_for_semantic_drift(
                &corpus.sources,
                drift_config.min_nodes,
                drift_config.min_similarity,
                SeamSeverity::Warning,
            )
            .into_iter()
            .map(SeamDiagnostic::plain),
        );
    }
    if args.rust_nickel_drift {
        extra.extend(
            collect_rust_nickel_drift_diagnostics(&corpus.sources, &corpus.nickel_sources)
                .into_iter()
                .map(SeamDiagnostic::plain),
        );
    }
    if args.nickel_drift {
        extra.extend(collect_nickel_drift_diagnostics(&corpus.nickel_sources, args.cross_repo));
    }
    extra.extend(corpus.raw_domain_validator_diagnostics.iter().cloned());
    extra.extend(corpus.raw_domain_string_diagnostics.iter().cloned());
    if let Some(summaries) = mir_summaries {
        extra.extend(collect_mir_equiv_diagnostics(summaries, args.cross_repo));
    }
    extra
}

fn collect_rust_nickel_drift_diagnostics(
    rust_sources: &[(String, String, String)],
    nickel_sources: &[(String, String, String)],
) -> Vec<OctetSeamDiagnostic> {
    if rust_sources.is_empty() || nickel_sources.is_empty() {
        return Vec::new();
    }
    let min_nodes = SemanticDriftConfig::default().min_nodes;
    let candidates = find_rust_nickel_candidates(rust_sources, nickel_sources, min_nodes);
    let mut diagnostics = Vec::new();
    for candidate in candidates {
        if candidate.rust_ir == candidate.nickel_ir {
            continue;
        }
        let stems_note = if candidate.shared_stems.is_empty() {
            String::new()
        } else {
            format!(" (shared stems: {})", candidate.shared_stems.join(", "))
        };
        diagnostics.push(OctetSeamDiagnostic {
            rule_id: RULE_RUST_NICKEL_DRIFT.to_owned(),
            severity: SeamSeverity::Warning,
            repo: candidate.nickel_site.repo,
            path: candidate.nickel_site.path,
            start_line: candidate.nickel_site.line,
            end_line: candidate.nickel_site.line,
            symbol: candidate.nickel_site.symbol.clone(),
            counterpart_repo: candidate.rust_site.repo.clone(),
            counterpart_path: candidate.rust_site.path.clone(),
            counterpart_symbol: candidate.rust_site.symbol.clone(),
            counterpart_start_line: candidate.rust_site.line,
            jaccard: 1.0,
            message: format!(
                "Nickel contract `{}` may semantically diverge from paired Rust validator `{}` \
                 at {}:{}:{}{stems_note}; align the contract and validator \
                 (run `vein --find-rust-nickel-drift` for a Lean 4 equivalence/counterexample proof)",
                candidate.nickel_site.symbol,
                candidate.rust_site.symbol,
                candidate.rust_site.repo,
                candidate.rust_site.path,
                candidate.rust_site.line,
            ),
        });
    }
    diagnostics
}

fn drift_relation_label(relation: DriftRelation) -> &'static str {
    match relation {
        DriftRelation::StrictlyWeaker => "strictly-weaker",
        DriftRelation::StrictlyStronger => "strictly-stronger",
        DriftRelation::Incomparable => "incomparable",
        DriftRelation::ProvenEquivalent => "proven-equivalent",
    }
}

fn line_col_for_byte_offset(source: &str, offset: usize) -> Option<(usize, usize)> {
    let prefix = source.get(..offset)?;
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
    let col = prefix[line_start..].chars().count() + 1;
    Some((line, col))
}

fn collect_nickel_drift_diagnostics(
    nickel_sources: &[(String, String, String)],
    cross_repo: Option<CrossRepoPolicy>,
) -> Vec<SeamDiagnostic> {
    if nickel_sources.is_empty() {
        return Vec::new();
    }
    let report = find_nickel_contract_drifts(nickel_sources);
    let source_by_key: BTreeMap<(&str, &str), &str> = nickel_sources
        .iter()
        .map(|(repo, path, source)| ((repo.as_str(), path.as_str()), source.as_str()))
        .collect();
    let mut diagnostics = Vec::new();
    for finding in report.findings {
        if cross_repo == Some(CrossRepoPolicy::CrossRepoOnly) && finding.canonical_repo == finding.drift_repo {
            continue;
        }
        let relation = drift_relation_label(finding.relation);
        let canonical_import = format!(
            "{}/{}:{}",
            finding.canonical_repo, finding.canonical_path, finding.canonical_symbol
        );
        let newtype_recommendation =
            format!("Tighten `{}` regex to `{}`", finding.drift_symbol, finding.canonical_regex);
        let repair = source_by_key
            .get(&(finding.drift_repo.as_str(), finding.drift_path.as_str()))
            .and_then(|source| {
                plan_nickel_regex_repair(source, &finding.drift_symbol, finding.drift_line, &finding.canonical_regex)
                    .map(|planned| (*source, planned))
            });
        let suggested_fix = match repair {
            Some((source, planned)) => {
                let (start_column, end_column) = match (
                    line_col_for_byte_offset(source, planned.start_byte),
                    line_col_for_byte_offset(source, planned.end_byte),
                ) {
                    (Some((s_line, s_col)), Some((e_line, e_col)))
                        if s_line == finding.drift_line && e_line == finding.drift_line =>
                    {
                        (Some(s_col), Some(e_col))
                    }
                    _ => (None, None),
                };
                SuggestedFix {
                    canonical_import,
                    newtype_recommendation,
                    replacement_snippet: planned.replacement,
                    replacement_type: None,
                    byte_start: Some(planned.start_byte),
                    byte_end: Some(planned.end_byte),
                    start_column,
                    end_column,
                }
            }
            None => SuggestedFix {
                canonical_import,
                newtype_recommendation,
                replacement_snippet: format!("\"{}\"", finding.canonical_regex),
                replacement_type: None,
                byte_start: None,
                byte_end: None,
                start_column: None,
                end_column: None,
            },
        };
        let message = format!(
            "Nickel contract `{}` (`{}`) is {relation} relative to canonical `{}` at {}/{}:{} (`{}`); counterexample witness `{}`",
            finding.drift_symbol,
            finding.drift_regex,
            finding.canonical_symbol,
            finding.canonical_repo,
            finding.canonical_path,
            finding.canonical_line,
            finding.canonical_regex,
            finding.witness,
        );
        diagnostics.push(SeamDiagnostic {
            diagnostic: OctetSeamDiagnostic {
                rule_id: RULE_NICKEL_DRIFT.to_owned(),
                severity: SeamSeverity::Warning,
                repo: finding.drift_repo,
                path: finding.drift_path.clone(),
                start_line: finding.drift_line,
                end_line: finding.drift_line,
                symbol: finding.drift_symbol.clone(),
                counterpart_repo: finding.canonical_repo,
                counterpart_path: finding.canonical_path,
                counterpart_symbol: finding.canonical_symbol,
                counterpart_start_line: finding.canonical_line,
                jaccard: 1.0,
                message,
            },
            suggested_fix: Some(suggested_fix),
            nickel_drift: Some(NickelDriftDetails {
                drift_symbol: finding.drift_symbol,
                drift_path: finding.drift_path,
                drift_line: finding.drift_line,
                relation: relation.to_owned(),
                witness: finding.witness,
                reverse_witness: finding.reverse_witness,
                canonical_regex: finding.canonical_regex,
                drift_regex: finding.drift_regex,
            }),
        });
    }
    diagnostics
}

fn load_fleet_index(path: &Path) -> Result<FleetLeafIndex, String> {
    let canonical =
        std::fs::canonicalize(path).map_err(|error| format!("resolve fleet index `{}`: {error}", path.display()))?;
    let parent = canonical
        .parent()
        .ok_or_else(|| format!("fleet index `{}` has no parent directory", canonical.display()))?;
    let file_name = canonical
        .file_name()
        .ok_or_else(|| format!("fleet index `{}` has no file name", canonical.display()))?;
    let root = SourceRoot::open_existing(parent)?;
    let relative = RootRelativePath::current().join_child(file_name)?;
    let bytes = root.read_bounded(&relative, MAX_FLEET_INDEX_BYTES)?;
    FleetLeafIndex::from_json_bytes(&bytes)
        .map_err(|error| format!("invalid fleet index `{}`: {error}", path.display()))
}

fn load_mir_json(path: &Path) -> Result<Vec<MirFunctionSummary>, String> {
    let canonical =
        std::fs::canonicalize(path).map_err(|error| format!("resolve MIR JSON `{}`: {error}", path.display()))?;
    let parent = canonical
        .parent()
        .ok_or_else(|| format!("MIR JSON `{}` has no parent directory", canonical.display()))?;
    let file_name = canonical
        .file_name()
        .ok_or_else(|| format!("MIR JSON `{}` has no file name", canonical.display()))?;
    let root = SourceRoot::open_existing(parent)?;
    let relative = RootRelativePath::current().join_child(file_name)?;
    let bytes = root.read_bounded(&relative, MAX_MIR_JSON_BYTES)?;
    let text =
        String::from_utf8(bytes).map_err(|error| format!("MIR JSON `{}` is not UTF-8: {error}", path.display()))?;
    parse_mir_json(&text).map_err(|error| format!("invalid MIR JSON `{}`: {error}", path.display()))
}

fn collect_mir_equiv_diagnostics(
    summaries: &[MirFunctionSummary],
    cross_repo_override: Option<CrossRepoPolicy>,
) -> Vec<SeamDiagnostic> {
    let matches = find_mir_equivalences(summaries);
    let mut diagnostics = Vec::with_capacity(matches.len() * 2);
    for m in matches {
        if cross_repo_override == Some(CrossRepoPolicy::CrossRepoOnly) && m.left_repo == m.right_repo {
            continue;
        }
        let hash_prefix = &m.mir_blake3[..m.mir_blake3.len().min(12)];
        let left_symbol = format!("{}::{}", m.left_crate, m.left_symbol);
        let right_symbol = format!("{}::{}", m.right_crate, m.right_symbol);
        let mut_note = if m.has_mut_ref { " (&mut backward-fn)" } else { "" };
        diagnostics.push(SeamDiagnostic::plain(OctetSeamDiagnostic {
            rule_id: RULE_MIR_EQUIV.to_owned(),
            severity: SeamSeverity::Warning,
            repo: m.left_repo.clone(),
            path: m.left_path.clone(),
            start_line: m.left_line,
            end_line: m.left_line,
            symbol: left_symbol.clone(),
            counterpart_repo: m.right_repo.clone(),
            counterpart_path: m.right_path.clone(),
            counterpart_symbol: right_symbol.clone(),
            counterpart_start_line: m.right_line,
            jaccard: 1.0,
            message: format!(
                "MIR-level algorithmic equivalence{mut_note} with `{right_symbol}` at {}/{}:{} \
                 (signature `{}`, {} normalized MIR ops, mir_blake3 `{hash_prefix}`); \
                 consolidate behind a single shared implementation",
                m.right_repo, m.right_path, m.right_line, m.signature_key, m.normalized_op_count,
            ),
        }));
        diagnostics.push(SeamDiagnostic::plain(OctetSeamDiagnostic {
            rule_id: RULE_MIR_EQUIV.to_owned(),
            severity: SeamSeverity::Warning,
            repo: m.right_repo.clone(),
            path: m.right_path.clone(),
            start_line: m.right_line,
            end_line: m.right_line,
            symbol: right_symbol,
            counterpart_repo: m.left_repo.clone(),
            counterpart_path: m.left_path.clone(),
            counterpart_symbol: left_symbol.clone(),
            counterpart_start_line: m.left_line,
            jaccard: 1.0,
            message: format!(
                "MIR-level algorithmic equivalence{mut_note} with `{left_symbol}` at {}/{}:{} \
                 (signature `{}`, {} normalized MIR ops, mir_blake3 `{hash_prefix}`); \
                 consolidate behind a single shared implementation",
                m.left_repo, m.left_path, m.left_line, m.signature_key, m.normalized_op_count,
            ),
        }));
    }
    diagnostics.sort_by(|a, b| {
        (
            a.diagnostic.repo.as_str(),
            a.diagnostic.path.as_str(),
            a.diagnostic.start_line,
            a.diagnostic.symbol.as_str(),
            a.diagnostic.counterpart_repo.as_str(),
            a.diagnostic.counterpart_path.as_str(),
            a.diagnostic.counterpart_symbol.as_str(),
        )
            .cmp(&(
                b.diagnostic.repo.as_str(),
                b.diagnostic.path.as_str(),
                b.diagnostic.start_line,
                b.diagnostic.symbol.as_str(),
                b.diagnostic.counterpart_repo.as_str(),
                b.diagnostic.counterpart_path.as_str(),
                b.diagnostic.counterpart_symbol.as_str(),
            ))
    });
    diagnostics
}

struct BuiltinDomainValidator {
    canonical_symbol: &'static str,
    canonical_crate: &'static str,
    canonical_repo: &'static str,
    canonical_path: &'static str,
    newtype_name: &'static str,
    aliases: &'static [&'static str],
    canonical_source: &'static str,
}

const BUILTIN_DOMAIN_VALIDATORS: &[BuiltinDomainValidator] = &[
    BuiltinDomainValidator {
        canonical_symbol: "is_blake3_hex",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        newtype_name: "Blake3Hex",
        aliases: &["is_blake3_hex", "valid_blake3_hex", "is_valid_blake3_hex", "check_blake3_hex"],
        canonical_source: "pub fn is_blake3_hex(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }",
    },
    BuiltinDomainValidator {
        canonical_symbol: "is_b3_digest",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        newtype_name: "B3Digest",
        aliases: &["is_b3_digest", "valid_b3_digest", "is_valid_b3_digest", "is_prefixed_blake3"],
        canonical_source: "pub fn is_b3_digest(s: &str) -> bool { s.strip_prefix(\"b3:\").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())) }",
    },
    BuiltinDomainValidator {
        canonical_symbol: "is_git_revision",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        newtype_name: "GitRevision",
        aliases: &["is_git_revision", "valid_git_revision", "is_valid_git_revision", "is_git_sha", "is_git_oid"],
        canonical_source: "pub fn is_git_revision(s: &str) -> bool { s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }",
    },
    BuiltinDomainValidator {
        canonical_symbol: "is_stable_id",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        newtype_name: "StableId",
        aliases: &["is_stable_id", "valid_stable_id", "is_valid_stable_id"],
        canonical_source: "pub fn is_stable_id(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_') }",
    },
];

#[derive(Debug, Clone)]
struct RegisteredDomainValidator {
    canonical_symbol: String,
    canonical_crate: String,
    canonical_repo: String,
    canonical_path: String,
    canonical_line: usize,
    qualified_path: String,
    newtype_name: String,
    aliases: Vec<String>,
    algo_hashes: BTreeSet<String>,
    literal_blind_hashes: BTreeSet<String>,
}

fn registered_from_builtin(spec: &BuiltinDomainValidator) -> RegisteredDomainValidator {
    let mut algo_hashes = BTreeSet::new();
    let mut literal_blind_hashes = BTreeSet::new();
    if let Ok(file) = syn::parse_file(spec.canonical_source)
        && let Some(syn::Item::Fn(item_fn)) = file.items.first()
        && let Some(expr) = lower_item_fn(item_fn)
        && let Some((_, hash)) = canonicalize_algo_expr(&expr)
    {
        algo_hashes.insert(hash);
    }
    let query_config = AnalysisConfig {
        min_fn_tokens: 1,
        ..AnalysisConfig::default()
    };
    if let Some(extracted) = extract_source_for_fleet_query(spec.canonical_source, &query_config) {
        for unit in extracted.units {
            literal_blind_hashes.insert(unit.literal_blake3);
        }
    }
    RegisteredDomainValidator {
        canonical_symbol: spec.canonical_symbol.to_owned(),
        canonical_crate: spec.canonical_crate.to_owned(),
        canonical_repo: spec.canonical_repo.to_owned(),
        canonical_path: spec.canonical_path.to_owned(),
        canonical_line: 1,
        qualified_path: format!("{}::{}", spec.canonical_crate, spec.canonical_symbol),
        newtype_name: spec.newtype_name.to_owned(),
        aliases: spec.aliases.iter().map(|s| (*s).to_owned()).collect(),
        algo_hashes,
        literal_blind_hashes,
    }
}

fn pascal_case_from_validator_name(fn_name: &str) -> String {
    let stripped = fn_name
        .strip_prefix("is_valid_")
        .or_else(|| fn_name.strip_prefix("is_"))
        .or_else(|| fn_name.strip_prefix("valid_"))
        .unwrap_or(fn_name);
    let mut out = String::new();
    for segment in stripped.split('_').filter(|s| !s.is_empty()) {
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() { "DomainValue".to_owned() } else { out }
}

fn build_domain_validator_registry(
    fleet_index: Option<&FleetLeafIndex>,
    explicit_ban: bool,
) -> Vec<RegisteredDomainValidator> {
    let mut registry: Vec<RegisteredDomainValidator> = if explicit_ban {
        BUILTIN_DOMAIN_VALIDATORS.iter().map(registered_from_builtin).collect()
    } else {
        Vec::new()
    };
    if let Some(index) = fleet_index {
        for entry in &index.entries {
            let lower_name = entry.fn_name.to_ascii_lowercase();
            let builtin_match = BUILTIN_DOMAIN_VALIDATORS
                .iter()
                .find(|spec| spec.canonical_symbol == lower_name || spec.aliases.contains(&lower_name.as_str()));
            if let Some(spec) = builtin_match {
                if let Some(existing) = registry.iter_mut().find(|r| r.canonical_symbol == spec.canonical_symbol) {
                    existing.canonical_crate = entry.crate_name.clone();
                    existing.canonical_repo = entry.repo.clone();
                    existing.canonical_path = entry.source_path.clone();
                    existing.canonical_line = entry.start_line.max(1);
                    existing.qualified_path = entry.qualified_path.clone();
                    existing.literal_blind_hashes.insert(entry.literal_blind_hash.clone());
                } else {
                    let mut reg = registered_from_builtin(spec);
                    reg.canonical_crate = entry.crate_name.clone();
                    reg.canonical_repo = entry.repo.clone();
                    reg.canonical_path = entry.source_path.clone();
                    reg.canonical_line = entry.start_line.max(1);
                    reg.qualified_path = entry.qualified_path.clone();
                    reg.literal_blind_hashes.insert(entry.literal_blind_hash.clone());
                    registry.push(reg);
                }
            } else if explicit_ban
                && entry.param_count == 1
                && lower_name.starts_with("is_")
                && entry.signature.contains("&str")
                && entry.signature.contains("bool")
            {
                let mut literal_blind_hashes = BTreeSet::new();
                literal_blind_hashes.insert(entry.literal_blind_hash.clone());
                registry.push(RegisteredDomainValidator {
                    canonical_symbol: entry.fn_name.clone(),
                    canonical_crate: entry.crate_name.clone(),
                    canonical_repo: entry.repo.clone(),
                    canonical_path: entry.source_path.clone(),
                    canonical_line: entry.start_line.max(1),
                    qualified_path: entry.qualified_path.clone(),
                    newtype_name: pascal_case_from_validator_name(&entry.fn_name),
                    aliases: vec![lower_name],
                    algo_hashes: BTreeSet::new(),
                    literal_blind_hashes,
                });
            }
        }
    }
    registry
}

fn is_cfg_test_attr(attr: &syn::Attribute) -> bool {
    if attr.path().is_ident("test") {
        return true;
    }
    if attr.path().is_ident("cfg")
        && let syn::Meta::List(list) = &attr.meta
    {
        return list.tokens.to_string().replace(' ', "") == "test";
    }
    false
}

fn collect_str_to_bool_fns<'a>(items: &'a [syn::Item], include_tests: bool, out: &mut Vec<&'a syn::ItemFn>) {
    for item in items {
        match item {
            syn::Item::Fn(item_fn) => {
                if !include_tests && item_fn.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if single_str_param_name(&item_fn.sig).is_some() && returns_bool(&item_fn.sig) {
                    out.push(item_fn);
                }
            }
            syn::Item::Mod(item_mod) => {
                if !include_tests && item_mod.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if let Some((_, mod_items)) = &item_mod.content {
                    collect_str_to_bool_fns(mod_items, include_tests, out);
                }
            }
            _ => {}
        }
    }
}

fn single_str_param_name(sig: &syn::Signature) -> Option<String> {
    if sig.inputs.len() != 1 {
        return None;
    }
    let syn::FnArg::Typed(pat_type) = sig.inputs.first()? else {
        return None;
    };
    let syn::Type::Reference(type_ref) = pat_type.ty.as_ref() else {
        return None;
    };
    if type_ref.mutability.is_some() {
        return None;
    }
    let syn::Type::Path(elem_path) = type_ref.elem.as_ref() else {
        return None;
    };
    if !elem_path.path.is_ident("str") {
        return None;
    }
    let param_name = match pat_type.pat.as_ref() {
        syn::Pat::Ident(ident) => ident.ident.to_string(),
        _ => "value".to_owned(),
    };
    Some(param_name)
}

fn returns_bool(sig: &syn::Signature) -> bool {
    let syn::ReturnType::Type(_, ret_ty) = &sig.output else {
        return false;
    };
    matches!(ret_ty.as_ref(), syn::Type::Path(type_path) if type_path.path.is_ident("bool"))
}

fn is_direct_delegation_to_canonical(item_fn: &syn::ItemFn, reg: &RegisteredDomainValidator) -> bool {
    if item_fn.block.stmts.len() != 1 {
        return false;
    }
    let expr = match &item_fn.block.stmts[0] {
        syn::Stmt::Expr(expr, _) => expr,
        _ => return false,
    };
    let rendered = quote::quote!(#expr).to_string().replace(' ', "");
    rendered.contains(&format!("{}::{}", reg.canonical_crate, reg.canonical_symbol))
        || rendered.contains(&format!("{}::try_from(", reg.newtype_name))
}

fn collect_raw_domain_validator_diagnostics_for_file(
    repo: &str,
    path: &str,
    source: &str,
    file: &syn::File,
    registry: &[RegisteredDomainValidator],
    include_tests: bool,
) -> Vec<SeamDiagnostic> {
    if registry.is_empty() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    collect_str_to_bool_fns(&file.items, include_tests, &mut candidates);
    if candidates.is_empty() {
        return Vec::new();
    }
    let query_config = AnalysisConfig {
        min_fn_tokens: 1,
        ..AnalysisConfig::default()
    };
    let mut literal_hashes: BTreeMap<(String, usize), String> = BTreeMap::new();
    if let Some(extracted) = extract_source_for_fleet_query(source, &query_config) {
        for unit in extracted.units {
            let short = unit.symbol_name.rsplit("::").next().unwrap_or(&unit.symbol_name).to_owned();
            literal_hashes.insert((short, unit.start_line), unit.literal_blake3);
        }
    }
    let mut diagnostics = Vec::new();
    for item_fn in candidates {
        let symbol = item_fn.sig.ident.to_string();
        let lower_symbol = symbol.to_ascii_lowercase();
        let start_line = item_fn.sig.fn_token.span.start().line.max(1);
        let ident_line = item_fn.sig.ident.span().start().line.max(1);
        let end_line = item_fn.block.brace_token.span.close().end().line.max(start_line);
        let param_name = single_str_param_name(&item_fn.sig).unwrap_or_else(|| "value".to_owned());
        let algo_hash = lower_item_fn(item_fn)
            .and_then(|expr| canonicalize_algo_expr(&expr))
            .map(|(_, hash)| hash);
        let lit_hash = literal_hashes
            .get(&(symbol.clone(), start_line))
            .or_else(|| literal_hashes.get(&(symbol.clone(), ident_line)))
            .cloned();

        let matched = registry.iter().find_map(|reg| {
            if repo == reg.canonical_repo || repo == reg.canonical_crate {
                return None;
            }
            if is_direct_delegation_to_canonical(item_fn, reg) {
                return None;
            }
            if let Some(hash) = &algo_hash
                && reg.algo_hashes.contains(hash)
            {
                return Some((reg, "re-implements canonical domain validator (matching canonical algo_hash)"));
            }
            if let Some(hash) = &lit_hash
                && reg.literal_blind_hashes.contains(hash)
            {
                return Some((reg, "re-implements canonical domain validator (matching literal_blind_hash)"));
            }
            if reg.aliases.iter().any(|alias| alias == &lower_symbol) {
                return Some((
                    reg,
                    "re-implements or weakens canonical domain validator (matching canonical domain symbol)",
                ));
            }
            None
        });

        if let Some((reg, reason)) = matched {
            let canonical_import = format!("use {};", reg.qualified_path);
            let newtype_recommendation = format!("{}::try_from({param_name})", reg.newtype_name);
            let replacement_snippet = if lower_symbol == reg.canonical_symbol.to_ascii_lowercase() {
                format!("{canonical_import}\n// Or adopt the Kamacite newtype: {newtype_recommendation}.is_ok()")
            } else {
                format!("{canonical_import}\n// Replace body with: {}({param_name})", reg.canonical_symbol)
            };
            diagnostics.push(SeamDiagnostic {
                diagnostic: OctetSeamDiagnostic {
                    rule_id: RULE_RAW_DOMAIN_VALIDATOR.to_owned(),
                    severity: SeamSeverity::Warning,
                    repo: repo.to_owned(),
                    path: path.to_owned(),
                    start_line,
                    end_line,
                    symbol: symbol.clone(),
                    counterpart_repo: reg.canonical_repo.clone(),
                    counterpart_path: reg.canonical_path.clone(),
                    counterpart_symbol: reg.qualified_path.clone(),
                    counterpart_start_line: reg.canonical_line,
                    jaccard: 1.0,
                    message: format!(
                        "ad-hoc `&str -> bool` validator `{symbol}` {reason} `{}`; \
                         import `{canonical_import}` or adopt `{newtype_recommendation}`",
                        reg.qualified_path,
                    ),
                },
                suggested_fix: Some(SuggestedFix {
                    canonical_import,
                    newtype_recommendation,
                    replacement_snippet,
                    replacement_type: None,
                    byte_start: None,
                    byte_end: None,
                    start_column: None,
                    end_column: None,
                }),
                nickel_drift: None,
            });
        }
    }
    diagnostics
}

fn sort_raw_domain_validator_diagnostics(diagnostics: &mut [SeamDiagnostic]) {
    diagnostics.sort_by(|a, b| {
        (
            a.diagnostic.repo.as_str(),
            a.diagnostic.path.as_str(),
            a.diagnostic.start_line,
            a.diagnostic.symbol.as_str(),
        )
            .cmp(&(
                b.diagnostic.repo.as_str(),
                b.diagnostic.path.as_str(),
                b.diagnostic.start_line,
                b.diagnostic.symbol.as_str(),
            ))
    });
}

struct BuiltinDomainType {
    newtype_name: &'static str,
    canonical_crate: &'static str,
    canonical_repo: &'static str,
    canonical_path: &'static str,
    field_names: &'static [&'static str],
}

const BUILTIN_DOMAIN_TYPES: &[BuiltinDomainType] = &[
    BuiltinDomainType {
        newtype_name: "Blake3Hex",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["blake3", "blake3_hex"],
    },
    BuiltinDomainType {
        newtype_name: "B3Digest",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["b3_digest"],
    },
    BuiltinDomainType {
        newtype_name: "GitRevision",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["git_rev", "git_revision", "commit_sha"],
    },
    BuiltinDomainType {
        newtype_name: "StableId",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["stable_id"],
    },
    BuiltinDomainType {
        newtype_name: "ChangeSlug",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["change_slug"],
    },
    BuiltinDomainType {
        newtype_name: "RepoSlug",
        canonical_crate: "content_identity_core",
        canonical_repo: "content-identity-core",
        canonical_path: "src/lib.rs",
        field_names: &["repo_slug"],
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct RegisteredDomainType {
    newtype_name: String,
    canonical_crate: String,
    canonical_repo: String,
    canonical_path: String,
    qualified_type: String,
    field_names: BTreeSet<String>,
}

#[derive(Debug, serde::Deserialize)]
struct KamaciteContractEntry {
    type_name: String,
    #[serde(default)]
    binding_name: String,
    #[serde(default)]
    source_path: String,
}

#[derive(Debug, serde::Deserialize)]
struct KamaciteDomainTypesReceipt {
    schema_version: String,
    #[serde(default)]
    crate_name: Option<String>,
    #[serde(default)]
    contracts: Vec<KamaciteContractEntry>,
}

#[derive(Debug, serde::Deserialize)]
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

fn parse_kamacite_receipt_bytes(bytes: &[u8], label: &str) -> Result<Vec<RegisteredDomainType>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| format!("invalid Kamacite receipt `{label}`: {error}"))?;
    let receipt: KamaciteDomainTypesReceipt = if value.get("receipt").is_some() {
        let envelope: KamaciteReceiptEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("invalid Kamacite receipt envelope `{label}`: {error}"))?;
        if envelope.passed == Some(false) {
            return Err(format!("Kamacite receipt `{label}` reports `passed: false`"));
        }
        envelope
            .receipt
            .ok_or_else(|| format!("Kamacite receipt `{label}` has null `receipt` payload"))?
    } else {
        serde_json::from_value(value)
            .map_err(|error| format!("invalid Kamacite receipt `{label}`: {error}"))?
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
        let canonical_path = if contract.source_path.trim().is_empty() {
            "domain_types.rs".to_owned()
        } else {
            contract.source_path.trim().to_owned()
        };
        let qualified_type = format!("{canonical_crate}::{type_name}");
        registered.push(RegisteredDomainType {
            newtype_name: type_name,
            canonical_crate: canonical_crate.clone(),
            canonical_repo: canonical_repo.clone(),
            canonical_path,
            qualified_type,
            field_names,
        });
    }
    Ok(registered)
}

fn load_kamacite_receipts(paths: &[PathBuf]) -> Result<Vec<RegisteredDomainType>, String> {
    let mut all = Vec::new();
    for path in paths {
        let canonical = std::fs::canonicalize(path)
            .map_err(|error| format!("resolve Kamacite receipt `{}`: {error}", path.display()))?;
        let parent = canonical
            .parent()
            .ok_or_else(|| format!("Kamacite receipt `{}` has no parent directory", canonical.display()))?;
        let file_name = canonical
            .file_name()
            .ok_or_else(|| format!("Kamacite receipt `{}` has no file name", canonical.display()))?;
        let root = SourceRoot::open_existing(parent)?;
        let relative = RootRelativePath::current().join_child(file_name)?;
        let bytes = root.read_bounded(&relative, MAX_KAMACITE_RECEIPT_BYTES)?;
        all.extend(parse_kamacite_receipt_bytes(&bytes, &path.display().to_string())?);
    }
    Ok(all)
}

fn build_domain_type_registry(
    kamacite_types: &[RegisteredDomainType],
    include_builtins: bool,
) -> Vec<RegisteredDomainType> {
    let mut registry: Vec<RegisteredDomainType> = if include_builtins {
        BUILTIN_DOMAIN_TYPES
            .iter()
            .map(|spec| RegisteredDomainType {
                newtype_name: spec.newtype_name.to_owned(),
                canonical_crate: spec.canonical_crate.to_owned(),
                canonical_repo: spec.canonical_repo.to_owned(),
                canonical_path: spec.canonical_path.to_owned(),
                qualified_type: format!("{}::{}", spec.canonical_crate, spec.newtype_name),
                field_names: spec.field_names.iter().map(|s| (*s).to_owned()).collect(),
            })
            .collect()
    } else {
        Vec::new()
    };
    for incoming in kamacite_types {
        if let Some(existing) = registry.iter_mut().find(|entry| entry.newtype_name == incoming.newtype_name) {
            existing.canonical_crate = incoming.canonical_crate.clone();
            existing.canonical_repo = incoming.canonical_repo.clone();
            existing.canonical_path = incoming.canonical_path.clone();
            existing.qualified_type = incoming.qualified_type.clone();
            existing.field_names.extend(incoming.field_names.iter().cloned());
        } else {
            registry.push(incoming.clone());
        }
    }
    registry
}

struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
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

fn is_str_path(path: &syn::Path) -> bool {
    path.is_ident("str")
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
            if elem_path.qself.is_some() || !is_str_path(&elem_path.path) {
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
        let has_str_type_arg = angle.args.iter().any(|arg| {
            matches!(
                arg,
                syn::GenericArgument::Type(syn::Type::Path(p)) if p.qself.is_none() && is_str_path(&p.path)
            )
        });
        if has_str_type_arg {
            return Some(newtype_name.to_owned());
        }
    }
    None
}

struct RawDomainBoundarySite<'a> {
    kind_label: &'static str,
    symbol: String,
    ident_name: String,
    ty: &'a syn::Type,
}

fn collect_public_boundary_sites<'a>(
    items: &'a [syn::Item],
    include_tests: bool,
    out: &mut Vec<RawDomainBoundarySite<'a>>,
) {
    for item in items {
        match item {
            syn::Item::Struct(item_struct) => {
                if !include_tests && item_struct.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if !matches!(item_struct.vis, syn::Visibility::Public(_)) {
                    continue;
                }
                if let syn::Fields::Named(fields) = &item_struct.fields {
                    let struct_name = item_struct.ident.to_string();
                    for field in &fields.named {
                        if !include_tests && field.attrs.iter().any(is_cfg_test_attr) {
                            continue;
                        }
                        let Some(field_ident) = &field.ident else {
                            continue;
                        };
                        let raw_name = field_ident.to_string();
                        let ident_name = raw_name.trim_start_matches("r#").to_owned();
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
                if !include_tests && item_fn.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if !matches!(item_fn.vis, syn::Visibility::Public(_)) {
                    continue;
                }
                let fn_name = item_fn.sig.ident.to_string();
                collect_fn_param_sites(&item_fn.sig, &fn_name, out);
            }
            syn::Item::Impl(item_impl) => {
                if !include_tests && item_impl.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                let self_ty = &item_impl.self_ty;
                let self_ty_name = quote::quote!(#self_ty).to_string();
                let type_prefix = self_ty_name
                    .split_whitespace()
                    .next()
                    .unwrap_or("impl")
                    .to_owned();
                for impl_item in &item_impl.items {
                    if let syn::ImplItem::Fn(method) = impl_item {
                        if !include_tests && method.attrs.iter().any(is_cfg_test_attr) {
                            continue;
                        }
                        if !matches!(method.vis, syn::Visibility::Public(_)) {
                            continue;
                        }
                        let fn_name = format!("{type_prefix}::{}", method.sig.ident);
                        collect_fn_param_sites(&method.sig, &fn_name, out);
                    }
                }
            }
            syn::Item::Mod(item_mod) => {
                if !include_tests && item_mod.attrs.iter().any(is_cfg_test_attr) {
                    continue;
                }
                if let Some((_, mod_items)) = &item_mod.content {
                    collect_public_boundary_sites(mod_items, include_tests, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_fn_param_sites<'a>(
    sig: &'a syn::Signature,
    fn_symbol: &str,
    out: &mut Vec<RawDomainBoundarySite<'a>>,
) {
    for arg in &sig.inputs {
        let syn::FnArg::Typed(pat_type) = arg else {
            continue;
        };
        let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() else {
            continue;
        };
        let raw_name = pat_ident.ident.to_string();
        let ident_name = raw_name.trim_start_matches("r#").to_owned();
        out.push(RawDomainBoundarySite {
            kind_label: "public function parameter",
            symbol: format!("{fn_symbol}::{ident_name}"),
            ident_name,
            ty: &pat_type.ty,
        });
    }
}

fn collect_raw_domain_string_diagnostics_for_file(
    repo: &str,
    path: &str,
    source: &str,
    file: &syn::File,
    registry: &[RegisteredDomainType],
    include_tests: bool,
) -> Vec<SeamDiagnostic> {
    if registry.is_empty() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    collect_public_boundary_sites(&file.items, include_tests, &mut sites);
    if sites.is_empty() {
        return Vec::new();
    }
    let line_index = LineIndex::new(source);
    let mut diagnostics = Vec::new();
    for site in sites {
        let lower_name = site.ident_name.to_ascii_lowercase();
        let Some(reg) = registry.iter().find(|entry| {
            repo != entry.canonical_repo
                && repo != entry.canonical_crate
                && entry.field_names.contains(&lower_name)
        }) else {
            continue;
        };
        let Some(replacement_type) = classify_raw_string_type(site.ty, &reg.newtype_name) else {
            continue;
        };
        let ty_span = site.ty.span();
        let start = ty_span.start();
        let end = ty_span.end();
        let start_line = start.line.max(1);
        let end_line = end.line.max(start_line);
        let start_column = start.column + 1;
        let end_column = end.column + 1;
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
        let newtype_recommendation = reg.newtype_name.clone();
        let replacement_snippet = format!("{canonical_import}\n// Replace `{raw_type_text}` with `{replacement_type}`");
        diagnostics.push(SeamDiagnostic {
            diagnostic: OctetSeamDiagnostic {
                rule_id: RULE_RAW_DOMAIN_STRING_FIELD.to_owned(),
                severity: SeamSeverity::Warning,
                repo: repo.to_owned(),
                path: path.to_owned(),
                start_line,
                end_line,
                symbol: site.symbol.clone(),
                counterpart_repo: reg.canonical_repo.clone(),
                counterpart_path: reg.canonical_path.clone(),
                counterpart_symbol: reg.qualified_type.clone(),
                counterpart_start_line: 1,
                jaccard: 1.0,
                message: format!(
                    "{} `{}` uses raw string type `{raw_type_text}` for registered domain boundary `{}`; \
                     parse at the boundary using `{replacement_type}` (`{canonical_import}`)",
                    site.kind_label, site.symbol, reg.newtype_name,
                ),
            },
            suggested_fix: Some(SuggestedFix {
                canonical_import,
                newtype_recommendation,
                replacement_snippet,
                replacement_type: Some(replacement_type),
                byte_start: Some(byte_start),
                byte_end: Some(byte_end),
                start_column: Some(start_column),
                end_column: Some(end_column),
            }),
            nickel_drift: None,
        });
    }
    diagnostics
}

fn sort_raw_domain_string_diagnostics(diagnostics: &mut [SeamDiagnostic]) {
    diagnostics.sort_by(|a, b| {
        (
            a.diagnostic.repo.as_str(),
            a.diagnostic.path.as_str(),
            a.suggested_fix.as_ref().and_then(|f| f.byte_start).unwrap_or(0),
            a.diagnostic.start_line,
            a.diagnostic.symbol.as_str(),
        )
            .cmp(&(
                b.diagnostic.repo.as_str(),
                b.diagnostic.path.as_str(),
                b.suggested_fix.as_ref().and_then(|f| f.byte_start).unwrap_or(0),
                b.diagnostic.start_line,
                b.diagnostic.symbol.as_str(),
            ))
    });
}

fn analyze_single_rust_file(
    repo: &str,
    path: &str,
    source: &str,
    single_file: &SingleFileScanContext<'_>,
) -> (Vec<SeamDiagnostic>, Vec<SeamDiagnostic>) {
    if single_file.validator_registry.is_empty() && single_file.domain_type_registry.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let Ok(file) = syn::parse_file(source) else {
        return (Vec::new(), Vec::new());
    };
    let validators = collect_raw_domain_validator_diagnostics_for_file(
        repo,
        path,
        source,
        &file,
        &single_file.validator_registry,
        single_file.include_tests,
    );
    let strings = collect_raw_domain_string_diagnostics_for_file(
        repo,
        path,
        source,
        &file,
        &single_file.domain_type_registry,
        single_file.include_tests,
    );
    (validators, strings)
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct CachedFileAnalysis {
    schema: String,
    file_blake3: String,
    rule_flags_fingerprint: String,
    is_generated: bool,
    #[serde(default)]
    raw_domain_validators: Vec<SeamDiagnostic>,
    #[serde(default)]
    raw_domain_strings: Vec<SeamDiagnostic>,
}

struct SingleFileScanContext<'a> {
    cache: Option<&'a SeamFileCache>,
    rule_flags_fingerprint: String,
    validator_registry: Vec<RegisteredDomainValidator>,
    domain_type_registry: Vec<RegisteredDomainType>,
    include_tests: bool,
}

struct SeamFileCache {
    root: ArtifactRoot,
}

impl SeamFileCache {
    fn open(dir: &Path) -> Result<Self, String> {
        if let Ok(metadata) = std::fs::symlink_metadata(dir)
            && metadata.file_type().is_symlink()
        {
            return Err(format!("seams cache directory `{}` is a symlink and is not allowed", dir.display()));
        }
        let root = ArtifactRoot::open_or_create(dir)?;
        let version_dir = RootRelativePath::new(SEAM_CACHE_VERSION_DIR)?;
        if root.entry_kind_optional(&version_dir)? == Some(RootEntryKind::Symlink) {
            return Err(format!(
                "seams cache version directory `{}` is a symlink and is not allowed",
                version_dir.display()
            ));
        }
        Ok(Self { root })
    }

    fn entry_paths(
        file_blake3: &str,
        rule_flags_fingerprint: &str,
        repo: &str,
    ) -> Result<(RootRelativePath, RootRelativePath), String> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(file_blake3.as_bytes());
        hasher.update(&[0x1f]);
        hasher.update(rule_flags_fingerprint.as_bytes());
        hasher.update(&[0x1f]);
        hasher.update(repo.as_bytes());
        let key_hex = hasher.finalize().to_hex();
        let prefix = &key_hex.as_str()[..2];
        let bucket = RootRelativePath::new(format!("{SEAM_CACHE_VERSION_DIR}/{prefix}"))?;
        let entry = RootRelativePath::new(format!("{SEAM_CACHE_VERSION_DIR}/{prefix}/{}.json", key_hex.as_str()))?;
        Ok((bucket, entry))
    }

    fn get(
        &self,
        file_blake3: &str,
        rule_flags_fingerprint: &str,
        repo: &str,
    ) -> Result<Option<CachedFileAnalysis>, String> {
        let (bucket, entry_path) = Self::entry_paths(file_blake3, rule_flags_fingerprint, repo)?;
        if self.root.entry_kind_optional(&bucket)? == Some(RootEntryKind::Symlink) {
            return Err(format!("seams cache bucket `{}` is a symlink and is not allowed", bucket.display()));
        }
        match self.root.entry_kind_optional(&entry_path)? {
            None => Ok(None),
            Some(RootEntryKind::Symlink) => {
                Err(format!("seams cache entry `{}` is a symlink and is not allowed", entry_path.display()))
            }
            Some(RootEntryKind::File) => {
                let Ok(bytes) = self.root.read_bounded(&entry_path, MAX_CACHE_ENTRY_BYTES) else {
                    return Ok(None);
                };
                let Ok(entry) = serde_json::from_slice::<CachedFileAnalysis>(&bytes) else {
                    return Ok(None);
                };
                if entry.schema != SEAM_CACHE_SCHEMA
                    || entry.file_blake3 != file_blake3
                    || entry.rule_flags_fingerprint != rule_flags_fingerprint
                {
                    return Ok(None);
                }
                Ok(Some(entry))
            }
            Some(RootEntryKind::Dir | RootEntryKind::Other) => Ok(None),
        }
    }

    fn put(&self, repo: &str, entry: &CachedFileAnalysis) -> Result<(), String> {
        let (bucket, entry_path) = Self::entry_paths(&entry.file_blake3, &entry.rule_flags_fingerprint, repo)?;
        if self.root.entry_kind_optional(&bucket)? == Some(RootEntryKind::Symlink) {
            return Err(format!("seams cache bucket `{}` is a symlink and is not allowed", bucket.display()));
        }
        if self.root.entry_kind_optional(&entry_path)? == Some(RootEntryKind::Symlink) {
            return Err(format!("seams cache entry `{}` is a symlink and is not allowed", entry_path.display()));
        }
        let bytes = serde_json::to_vec(entry).map_err(|error| format!("serialize seams cache entry: {error}"))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_CACHE_ENTRY_BYTES {
            return Ok(());
        }
        self.root.write_atomic(&entry_path, &bytes)
    }
}

fn compute_rule_flags_fingerprint(
    include_tests: bool,
    ban_raw_domain_validators: bool,
    ban_raw_domain_strings: bool,
    validator_registry: &[RegisteredDomainValidator],
    domain_type_registry: &[RegisteredDomainType],
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SEAM_CACHE_SCHEMA.as_bytes());
    hasher.update(&[
        u8::from(include_tests),
        u8::from(ban_raw_domain_validators),
        u8::from(ban_raw_domain_strings),
    ]);
    hasher.update(&(validator_registry.len() as u64).to_le_bytes());
    for reg in validator_registry {
        for field in [
            reg.canonical_symbol.as_str(),
            reg.canonical_crate.as_str(),
            reg.canonical_repo.as_str(),
            reg.canonical_path.as_str(),
            reg.qualified_path.as_str(),
            reg.newtype_name.as_str(),
        ] {
            hasher.update(field.as_bytes());
            hasher.update(&[0x1f]);
        }
        hasher.update(&(reg.canonical_line as u64).to_le_bytes());
        hasher.update(&(reg.aliases.len() as u64).to_le_bytes());
        for alias in &reg.aliases {
            hasher.update(alias.as_bytes());
            hasher.update(&[0x1f]);
        }
        hasher.update(&(reg.algo_hashes.len() as u64).to_le_bytes());
        for hash in &reg.algo_hashes {
            hasher.update(hash.as_bytes());
            hasher.update(&[0x1f]);
        }
        hasher.update(&(reg.literal_blind_hashes.len() as u64).to_le_bytes());
        for hash in &reg.literal_blind_hashes {
            hasher.update(hash.as_bytes());
            hasher.update(&[0x1f]);
        }
    }
    hasher.update(&(domain_type_registry.len() as u64).to_le_bytes());
    for reg in domain_type_registry {
        for field in [
            reg.newtype_name.as_str(),
            reg.canonical_crate.as_str(),
            reg.canonical_repo.as_str(),
            reg.canonical_path.as_str(),
            reg.qualified_type.as_str(),
        ] {
            hasher.update(field.as_bytes());
            hasher.update(&[0x1f]);
        }
        hasher.update(&(reg.field_names.len() as u64).to_le_bytes());
        for name in &reg.field_names {
            hasher.update(name.as_bytes());
            hasher.update(&[0x1f]);
        }
    }
    hasher.finalize().to_hex().to_string()
}

fn build_rustfix_plan(diagnostics: &[SeamDiagnostic]) -> RustfixPlan {
    let mut candidates: Vec<RustfixReplacement> = diagnostics
        .iter()
        .filter_map(|entry| {
            let fix = entry.suggested_fix.as_ref()?;
            let byte_start = fix.byte_start?;
            let byte_end = fix.byte_end?;
            let replacement = fix.replacement_type.as_ref()?.clone();
            if byte_start >= byte_end {
                return None;
            }
            Some(RustfixReplacement {
                path: entry.diagnostic.path.clone(),
                repo: entry.diagnostic.repo.clone(),
                rule_id: entry.diagnostic.rule_id.clone(),
                byte_start,
                byte_end,
                replacement,
                message: entry.diagnostic.message.clone(),
            })
        })
        .collect();
    candidates.sort_by(|a, b| {
        (
            a.repo.as_str(),
            a.path.as_str(),
            a.byte_start,
            a.byte_end,
            a.rule_id.as_str(),
            a.replacement.as_str(),
        )
            .cmp(&(
                b.repo.as_str(),
                b.path.as_str(),
                b.byte_start,
                b.byte_end,
                b.rule_id.as_str(),
                b.replacement.as_str(),
            ))
    });
    candidates.dedup();
    let mut non_overlapping = Vec::with_capacity(candidates.len());
    let mut last_end_by_file: BTreeMap<(String, String), usize> = BTreeMap::new();
    for item in candidates {
        let key = (item.repo.clone(), item.path.clone());
        if let Some(&prev_end) = last_end_by_file.get(&key)
            && item.byte_start < prev_end
        {
            continue;
        }
        last_end_by_file.insert(key, item.byte_end);
        non_overlapping.push(item);
    }
    RustfixPlan {
        schema: RUSTFIX_PLAN_SCHEMA,
        replacements: non_overlapping,
    }
}

fn write_rustfix_plan(path: &Path, plan: &RustfixPlan) -> Result<(), String> {
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("rustfix output path `{}` has no file name", path.display()))?;
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let root = ArtifactRoot::open_or_create(parent)?;
    let relative = RootRelativePath::current().join_child(file_name)?;
    let mut rendered = serde_json::to_string_pretty(plan)
        .map_err(|error| format!("serialize rustfix plan `{}`: {error}", path.display()))?;
    rendered.push('\n');
    root.write_atomic(&relative, rendered.as_bytes())
        .map_err(|error| format!("write rustfix plan `{}`: {error}", path.display()))
}

/// One path selects same-repo pairs and several select cross-repo pairs, unless overridden.
fn seam_config(args: &SeamsArgs) -> OctetSeamCheckConfig {
    let mut config = OctetSeamCheckConfig::default();
    config.analysis.cross_repo = args.cross_repo.unwrap_or(if args.paths.len() > 1 {
        CrossRepoPolicy::CrossRepoOnly
    } else {
        CrossRepoPolicy::IncludeSameRepo
    });
    config.analysis.test_policy = if args.include_tests {
        TestPolicy::IncludeTests
    } else {
        TestPolicy::ExcludeTests
    };
    if let Some(min_tokens) = args.min_tokens {
        config.analysis.min_fn_tokens = min_tokens;
    }
    config.include_algo_equiv = args.algo_equiv;
    config
}

/// Labels every target with its canonical directory name; labels must be distinct.
fn resolve_targets(paths: &[PathBuf]) -> Result<Vec<SeamTarget>, String> {
    if paths.len() > MAX_TARGETS {
        return Err(format!("seams accepts at most {MAX_TARGETS} target paths, got {}", paths.len()));
    }
    let mut labels = BTreeSet::new();
    let mut targets = Vec::with_capacity(paths.len());
    for path in paths {
        let repo = repo_label(path)?;
        if !labels.insert(repo.clone()) {
            return Err(format!(
                "seams target `{}` repeats repository label `{repo}`; pass directories with distinct names",
                path.display()
            ));
        }
        targets.push(SeamTarget {
            repo,
            path: path.display().to_string(),
        });
    }
    Ok(targets)
}

fn repo_label(path: &Path) -> Result<String, String> {
    let canonical =
        std::fs::canonicalize(path).map_err(|error| format!("resolve seams target `{}`: {error}", path.display()))?;
    canonical
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("seams target `{}` has no UTF-8 directory name", path.display()))
}

fn is_skipped_dir(name: &str, include_tests: bool) -> bool {
    SKIPPED_DIRS.contains(&name)
        || name.starts_with(SKIPPED_DIR_PREFIX)
        || (!include_tests && TEST_DIRS.contains(&name))
}

/// Bounded, symlink-free walk of one target directory.
struct Walker<'a> {
    root: SourceRoot,
    repo: &'a str,
    include_tests: bool,
    include_nickel: bool,
    limits: WalkLimits,
}

impl Walker<'_> {
    fn collect(&self, corpus: &mut Corpus, single_file: &SingleFileScanContext<'_>) -> Result<(), String> {
        let mut pending = vec![(RootRelativePath::current(), 0_usize)];
        while let Some((dir, depth)) = pending.pop() {
            for entry in self.root.read_entries(&dir)? {
                let child = dir.join_child(&entry.name)?;
                let Some(name) = entry.name.to_str() else {
                    self.skip(corpus, &child, SKIP_NAME_NOT_UTF8);
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                match entry.kind {
                    RootEntryKind::Dir if is_skipped_dir(name, self.include_tests) => {}
                    RootEntryKind::Dir if depth >= self.limits.max_depth => {
                        return Err(format!(
                            "seams walk of `{}` exceeds {} directory levels at `{}`",
                            self.repo,
                            self.limits.max_depth,
                            child.display()
                        ));
                    }
                    RootEntryKind::Dir => pending.push((child, depth + 1)),
                    RootEntryKind::File if name.ends_with(RUST_SOURCE_SUFFIX) => {
                        self.read_source(corpus, &child, entry.len, SourceKind::Rust, single_file)?;
                    }
                    RootEntryKind::File if self.include_nickel && name.ends_with(NICKEL_SOURCE_SUFFIX) => {
                        self.read_source(corpus, &child, entry.len, SourceKind::Nickel, single_file)?;
                    }
                    RootEntryKind::File | RootEntryKind::Symlink | RootEntryKind::Other => {}
                }
            }
        }
        Ok(())
    }

    fn collect_changed_only(
        &self,
        corpus: &mut Corpus,
        changed_files: Option<&DiffRangesByFile>,
        single_file: &SingleFileScanContext<'_>,
    ) -> Result<(), String> {
        let Some(changed_files) = changed_files else {
            return Ok(());
        };
        for rel_path in changed_files.keys() {
            let Ok(relative) = RootRelativePath::new(rel_path) else {
                continue;
            };
            let Some(kind) = self.classify_changed_path(&relative)? else {
                continue;
            };
            let Some(len) = self.root.regular_file_len_optional(&relative)? else {
                continue;
            };
            self.read_source(corpus, &relative, len, kind, single_file)?;
        }
        Ok(())
    }

    fn classify_changed_path(&self, relative: &RootRelativePath) -> Result<Option<SourceKind>, String> {
        let components: Vec<&str> = relative
            .as_path()
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect();
        if components.is_empty() || components.len() != relative.as_path().components().count() {
            return Ok(None);
        }
        let parent_dirs = &components[..components.len() - 1];
        if parent_dirs.len() > self.limits.max_depth {
            return Err(format!(
                "seams walk of `{}` exceeds {} directory levels at `{}`",
                self.repo,
                self.limits.max_depth,
                relative.display()
            ));
        }
        for dir_name in parent_dirs {
            if dir_name.starts_with('.') || is_skipped_dir(dir_name, self.include_tests) {
                return Ok(None);
            }
        }
        let file_name = components[components.len() - 1];
        if file_name.starts_with('.') {
            return Ok(None);
        }
        if file_name.ends_with(RUST_SOURCE_SUFFIX) {
            Ok(Some(SourceKind::Rust))
        } else if self.include_nickel && file_name.ends_with(NICKEL_SOURCE_SUFFIX) {
            Ok(Some(SourceKind::Nickel))
        } else {
            Ok(None)
        }
    }

    fn read_source(
        &self,
        corpus: &mut Corpus,
        relative: &RootRelativePath,
        len: u64,
        kind: SourceKind,
        single_file: &SingleFileScanContext<'_>,
    ) -> Result<(), String> {
        if len > self.limits.max_file_bytes {
            self.skip(corpus, relative, SKIP_OVERSIZE);
            return Ok(());
        }
        if corpus.total_files() >= self.limits.max_files {
            return Err(format!(
                "seams walk exceeds {} source files at `{}/{}`; narrow the target paths",
                self.limits.max_files,
                self.repo,
                relative.display()
            ));
        }
        let bytes = self.root.read_bounded(relative, self.limits.max_file_bytes)?;
        match String::from_utf8(bytes) {
            Ok(source) => {
                if kind == SourceKind::Rust {
                    let rel_path = relative.display();
                    let file_blake3 = single_file
                        .cache
                        .map(|_| blake3::hash(source.as_bytes()).to_hex().to_string());
                    if let (Some(cache), Some(hash)) = (single_file.cache, file_blake3.as_deref())
                        && let Some(mut cached) = cache.get(hash, &single_file.rule_flags_fingerprint, self.repo)?
                    {
                        if cached.is_generated {
                            self.skip(corpus, relative, SKIP_GENERATED);
                            return Ok(());
                        }
                        for entry in &mut cached.raw_domain_validators {
                            entry.diagnostic.repo = self.repo.to_owned();
                            entry.diagnostic.path.clone_from(&rel_path);
                        }
                        for entry in &mut cached.raw_domain_strings {
                            entry.diagnostic.repo = self.repo.to_owned();
                            entry.diagnostic.path.clone_from(&rel_path);
                        }
                        corpus.raw_domain_validator_diagnostics.extend(cached.raw_domain_validators);
                        corpus.raw_domain_string_diagnostics.extend(cached.raw_domain_strings);
                        corpus.sources.push((self.repo.to_owned(), rel_path, source));
                        return Ok(());
                    }
                    if vein_core::is_generated_source(&source) {
                        if let (Some(cache), Some(hash)) = (single_file.cache, file_blake3) {
                            cache.put(self.repo, &CachedFileAnalysis {
                                schema: SEAM_CACHE_SCHEMA.to_owned(),
                                file_blake3: hash,
                                rule_flags_fingerprint: single_file.rule_flags_fingerprint.clone(),
                                is_generated: true,
                                raw_domain_validators: Vec::new(),
                                raw_domain_strings: Vec::new(),
                            })?;
                        }
                        self.skip(corpus, relative, SKIP_GENERATED);
                        return Ok(());
                    }
                    let (validators, strings) = analyze_single_rust_file(self.repo, &rel_path, &source, single_file);
                    if let (Some(cache), Some(hash)) = (single_file.cache, file_blake3) {
                        cache.put(self.repo, &CachedFileAnalysis {
                            schema: SEAM_CACHE_SCHEMA.to_owned(),
                            file_blake3: hash,
                            rule_flags_fingerprint: single_file.rule_flags_fingerprint.clone(),
                            is_generated: false,
                            raw_domain_validators: validators.clone(),
                            raw_domain_strings: strings.clone(),
                        })?;
                    }
                    corpus.raw_domain_validator_diagnostics.extend(validators);
                    corpus.raw_domain_string_diagnostics.extend(strings);
                    corpus.sources.push((self.repo.to_owned(), rel_path, source));
                } else {
                    corpus.nickel_sources.push((self.repo.to_owned(), relative.display(), source));
                }
            }
            Err(_) => self.skip(corpus, relative, SKIP_NOT_UTF8),
        }
        Ok(())
    }

    fn skip(&self, corpus: &mut Corpus, relative: &RootRelativePath, reason: &'static str) {
        corpus.skipped.push(SkippedSource {
            repo: self.repo.to_owned(),
            path: relative.display(),
            reason,
        });
    }
}

fn rule_counts(diagnostics: &[SeamDiagnostic]) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for entry in diagnostics {
        *counts.entry(entry.diagnostic.rule_id.as_str()).or_insert(0) += 1;
    }
    counts
}

fn severity_label(severity: SeamSeverity) -> &'static str {
    match severity {
        SeamSeverity::Error => "error",
        SeamSeverity::Warning => "warning",
        SeamSeverity::Note => "note",
    }
}

fn cross_repo_label(policy: CrossRepoPolicy) -> &'static str {
    match policy {
        CrossRepoPolicy::CrossRepoOnly => "cross-repo-only",
        CrossRepoPolicy::IncludeSameRepo => "include-same-repo",
    }
}

fn render_human(
    targets: &[SeamTarget],
    corpus: &Corpus,
    config: &OctetSeamCheckConfig,
    diagnostics: &[SeamDiagnostic],
) -> String {
    let mut out = String::new();
    for entry in diagnostics {
        let diagnostic = &entry.diagnostic;
        out.push_str(&format!(
            "{}[{}] {}/{}:{}-{}: {}\n",
            severity_label(diagnostic.severity),
            diagnostic.rule_id,
            diagnostic.repo,
            diagnostic.path,
            diagnostic.start_line,
            diagnostic.end_line,
            diagnostic.message
        ));
        if let Some(fix) = &entry.suggested_fix {
            out.push_str(&format!(
                "  suggested fix: {} | {}\n",
                fix.canonical_import, fix.newtype_recommendation
            ));
        }
    }
    for skipped in &corpus.skipped {
        out.push_str(&format!("skipped {}/{}: {}\n", skipped.repo, skipped.path, skipped.reason));
    }
    let counts = rule_counts(diagnostics)
        .iter()
        .map(|(rule, count)| format!("{rule}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "octet seams: {} diagnostics in {} files across {} repositories ({}); pairs={} tests={} min_tokens={}\n",
        diagnostics.len(),
        corpus.total_files(),
        targets.len(),
        if counts.is_empty() { "no seams" } else { counts.as_str() },
        cross_repo_label(config.analysis.cross_repo),
        if config.analysis.test_policy == TestPolicy::ExcludeTests {
            "excluded"
        } else {
            "included"
        },
        config.analysis.min_fn_tokens
    ));
    out
}

fn render_json(
    targets: &[SeamTarget],
    corpus: &Corpus,
    config: &OctetSeamCheckConfig,
    diagnostics: &[SeamDiagnostic],
) -> Result<String, String> {
    let report = SeamsJsonReport {
        schema_version: SCHEMA_VERSION,
        cross_repo: config.analysis.cross_repo,
        test_policy: config.analysis.test_policy,
        min_fn_tokens: config.analysis.min_fn_tokens,
        targets,
        files_scanned: corpus.total_files(),
        skipped: &corpus.skipped,
        rule_counts: rule_counts(diagnostics),
        diagnostics,
    };
    let mut rendered =
        serde_json::to_string_pretty(&report).map_err(|error| format!("serialize seams report: {error}"))?;
    rendered.push('\n');
    Ok(rendered)
}

fn render_sarif_with_extras(report: &AnalysisReport, extra_diagnostics: &[SeamDiagnostic]) -> Result<String, String> {
    if extra_diagnostics.is_empty() {
        return vein_core::sarif::render_sarif(report);
    }
    let mut log = vein_core::sarif::build_sarif_value(report);
    let mut rule_indices = BTreeMap::new();
    let rules = log
        .pointer_mut("/runs/0/tool/driver/rules")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| "vein SARIF log missing runs[0].tool.driver.rules array".to_owned())?;
    for entry in extra_diagnostics {
        let rule_id = entry.diagnostic.rule_id.as_str();
        if !rule_indices.contains_key(rule_id) {
            let index = rules.len();
            rules.push(extra_sarif_rule_descriptor(rule_id));
            rule_indices.insert(rule_id, index);
        }
    }
    let results = log
        .pointer_mut("/runs/0/results")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| "vein SARIF log missing runs[0].results array".to_owned())?;
    let mut seen_symmetric_pairs = BTreeSet::new();
    for entry in extra_diagnostics {
        let diagnostic = &entry.diagnostic;
        if diagnostic.rule_id == RULE_ALGO_EQUIV || diagnostic.rule_id == RULE_MIR_EQUIV {
            let left = (
                diagnostic.repo.as_str(),
                diagnostic.path.as_str(),
                diagnostic.symbol.as_str(),
                diagnostic.start_line,
            );
            let right = (
                diagnostic.counterpart_repo.as_str(),
                diagnostic.counterpart_path.as_str(),
                diagnostic.counterpart_symbol.as_str(),
                diagnostic.counterpart_start_line,
            );
            let pair = if left <= right {
                (diagnostic.rule_id.as_str(), left, right)
            } else {
                (diagnostic.rule_id.as_str(), right, left)
            };
            if !seen_symmetric_pairs.insert(pair) {
                continue;
            }
        }
        let rule_index = rule_indices
            .get(diagnostic.rule_id.as_str())
            .copied()
            .ok_or_else(|| format!("missing SARIF rule index for `{}`", diagnostic.rule_id))?;
        results.push(extra_diagnostic_sarif_result(entry, rule_index));
    }
    serde_json::to_string_pretty(&log).map_err(|error| format!("serialize seams SARIF log: {error}"))
}

fn extra_sarif_rule_descriptor(rule_id: &str) -> serde_json::Value {
    let (name, short, full) = match rule_id {
        RULE_ALGO_EQUIV => (
            "algo-equiv",
            "Algorithmically equivalent pure function",
            "Two pure Rust functions normalize to the same canonical IR under bounded e-graph equality saturation; consolidate behind a single shared implementation.",
        ),
        RULE_SEMANTIC_DRIFT => (
            "semantic-drift",
            "Same-domain semantic drift",
            "Function semantically diverges from the canonical pure Rust implementation family in the same domain; align or delegate to the canonical definition.",
        ),
        RULE_RUST_NICKEL_DRIFT => (
            "rust-nickel-drift",
            "Rust <-> Nickel contract drift",
            "Nickel contract predicate may semantically diverge from its paired pure Rust validator; align both definitions or run `vein --find-rust-nickel-drift` for a Lean 4 proof.",
        ),
        RULE_RAW_DOMAIN_VALIDATOR => (
            "raw-domain-validator",
            "Ad-hoc raw domain validator re-implementation",
            "Ad-hoc `&str -> bool` function re-implements or weakens a registered canonical domain validator; import the canonical validator or adopt its Kamacite newtype.",
        ),
        RULE_RAW_DOMAIN_STRING_FIELD => (
            "raw-domain-string-field",
            "Raw string at domain type boundary",
            "Public struct field or public function parameter uses a raw string type for a registered domain boundary name; parse at the boundary using the registered Kamacite domain newtype.",
        ),
        RULE_MIR_EQUIV => (
            "mir-equiv",
            "MIR-level algorithmic equivalence",
            "Two pure Rust functions lower to identical normalized MIR / Charon LLBC summaries; consolidate behind a single shared implementation.",
        ),
        RULE_NICKEL_DRIFT => (
            "nickel-drift",
            "Nickel contract semantic drift",
            "Domain-aligned Nickel contract regex predicate is strictly weaker than or incomparable with its canonical counterpart; tighten the regex to eliminate the counterexample witness.",
        ),
        _ => (rule_id, "Vein seam diagnostic", "Seam diagnostic emitted by vein-core."),
    };
    serde_json::json!({
        "id": rule_id,
        "name": name,
        "shortDescription": { "text": short },
        "fullDescription": { "text": full },
        "defaultConfiguration": { "level": "warning" },
    })
}

fn extra_diagnostic_sarif_result(entry: &SeamDiagnostic, rule_index: usize) -> serde_json::Value {
    let diagnostic = &entry.diagnostic;
    let start_line = diagnostic.start_line.max(1);
    let end_line = diagnostic.end_line.max(start_line);
    let counterpart_line = diagnostic.counterpart_start_line.max(1);
    let start_str = start_line.to_string();
    let counterpart_line_str = counterpart_line.to_string();
    let fingerprint = sarif_fingerprint(&[
        &diagnostic.rule_id,
        &diagnostic.repo,
        &diagnostic.path,
        &diagnostic.symbol,
        &start_str,
        &diagnostic.counterpart_repo,
        &diagnostic.counterpart_path,
        &diagnostic.counterpart_symbol,
        &counterpart_line_str,
    ]);
    let mut properties = serde_json::Map::new();
    properties.insert("symbol".to_owned(), serde_json::Value::String(diagnostic.symbol.clone()));
    properties.insert(
        "counterpartSymbol".to_owned(),
        serde_json::Value::String(diagnostic.counterpart_symbol.clone()),
    );
    properties.insert(
        "similarity".to_owned(),
        serde_json::Value::String(format!("{:.3}", diagnostic.jaccard)),
    );
    if let Some(fix) = &entry.suggested_fix {
        let mut fix_obj = serde_json::Map::new();
        fix_obj.insert(
            "canonical_import".to_owned(),
            serde_json::Value::String(fix.canonical_import.clone()),
        );
        fix_obj.insert(
            "newtype_recommendation".to_owned(),
            serde_json::Value::String(fix.newtype_recommendation.clone()),
        );
        fix_obj.insert(
            "replacement_snippet".to_owned(),
            serde_json::Value::String(fix.replacement_snippet.clone()),
        );
        if let Some(replacement_type) = &fix.replacement_type {
            fix_obj.insert(
                "replacement_type".to_owned(),
                serde_json::Value::String(replacement_type.clone()),
            );
        }
        if let Some(byte_start) = fix.byte_start {
            fix_obj.insert("byte_start".to_owned(), serde_json::json!(byte_start));
        }
        if let Some(byte_end) = fix.byte_end {
            fix_obj.insert("byte_end".to_owned(), serde_json::json!(byte_end));
        }
        properties.insert("suggested_fix".to_owned(), serde_json::Value::Object(fix_obj));
    }
    if let Some(nd) = &entry.nickel_drift {
        properties.insert("drift_symbol".to_owned(), serde_json::Value::String(nd.drift_symbol.clone()));
        properties.insert("drift_path".to_owned(), serde_json::Value::String(nd.drift_path.clone()));
        properties.insert("drift_line".to_owned(), serde_json::json!(nd.drift_line));
        properties.insert("relation".to_owned(), serde_json::Value::String(nd.relation.clone()));
        properties.insert("witness".to_owned(), serde_json::Value::String(nd.witness.clone()));
        if let Some(rev) = &nd.reverse_witness {
            properties.insert("reverse_witness".to_owned(), serde_json::Value::String(rev.clone()));
        }
        properties.insert(
            "canonical_regex".to_owned(),
            serde_json::Value::String(nd.canonical_regex.clone()),
        );
        properties.insert("drift_regex".to_owned(), serde_json::Value::String(nd.drift_regex.clone()));
    }
    let primary_region = sarif_region(start_line, end_line, entry.suggested_fix.as_ref());
    let mut result = serde_json::json!({
        "ruleId": diagnostic.rule_id,
        "ruleIndex": rule_index,
        "level": severity_label(diagnostic.severity),
        "message": { "text": diagnostic.message },
        "locations": [{
            "physicalLocation": {
                "artifactLocation": { "uri": sarif_artifact_uri(&diagnostic.repo, &diagnostic.path) },
                "region": primary_region.clone(),
            },
        }],
        "relatedLocations": [{
            "id": 1,
            "physicalLocation": sarif_physical_location(
                &diagnostic.counterpart_repo,
                &diagnostic.counterpart_path,
                counterpart_line,
                counterpart_line,
            ),
            "message": {
                "text": format!(
                    "Counterpart `{}` ({}/{}:{})",
                    diagnostic.counterpart_symbol,
                    diagnostic.counterpart_repo,
                    diagnostic.counterpart_path,
                    counterpart_line,
                )
            },
        }],
        "partialFingerprints": { "primaryLocationLineHash": fingerprint },
        "properties": serde_json::Value::Object(properties),
    });
    if let Some(fix) = &entry.suggested_fix
        && let Some(obj) = result.as_object_mut()
    {
        let inserted_text = fix.replacement_type.as_deref().unwrap_or(&fix.replacement_snippet);
        let description_text = if diagnostic.rule_id == RULE_NICKEL_DRIFT {
            fix.newtype_recommendation.clone()
        } else {
            format!("Import `{}` or adopt `{}`", fix.canonical_import, fix.newtype_recommendation)
        };
        obj.insert(
            "fixes".to_owned(),
            serde_json::json!([{
                "description": {
                    "text": description_text,
                },
                "artifactChanges": [{
                    "artifactLocation": { "uri": sarif_artifact_uri(&diagnostic.repo, &diagnostic.path) },
                    "replacements": [{
                        "deletedRegion": primary_region,
                        "insertedContent": { "text": inserted_text },
                    }],
                }],
            }]),
        );
    }
    result
}

fn sarif_region(start_line: usize, end_line: usize, fix: Option<&SuggestedFix>) -> serde_json::Value {
    let start = start_line.max(1);
    let end = end_line.max(start);
    let mut region = serde_json::Map::new();
    region.insert("startLine".to_owned(), serde_json::json!(start));
    region.insert("endLine".to_owned(), serde_json::json!(end));
    if let Some(fix) = fix {
        if let Some(start_col) = fix.start_column {
            region.insert("startColumn".to_owned(), serde_json::json!(start_col));
        }
        if let Some(end_col) = fix.end_column {
            region.insert("endColumn".to_owned(), serde_json::json!(end_col));
        }
        if let (Some(byte_start), Some(byte_end)) = (fix.byte_start, fix.byte_end)
            && byte_end > byte_start
        {
            region.insert("byteOffset".to_owned(), serde_json::json!(byte_start));
            region.insert("byteLength".to_owned(), serde_json::json!(byte_end - byte_start));
        }
    }
    serde_json::Value::Object(region)
}

fn sarif_physical_location(repo: &str, path: &str, start_line: usize, end_line: usize) -> serde_json::Value {
    let start = start_line.max(1);
    let end = end_line.max(start);
    serde_json::json!({
        "artifactLocation": { "uri": sarif_artifact_uri(repo, path) },
        "region": { "startLine": start, "endLine": end },
    })
}

fn sarif_artifact_uri(repo: &str, path: &str) -> String {
    let raw = if repo.is_empty() {
        path.to_owned()
    } else {
        format!("{repo}/{path}")
    };
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn sarif_fingerprint(parts: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update(&[0x1f]);
    }
    let hex = hasher.finalize().to_hex();
    format!("{}:1", &hex.as_str()[..16])
}

type DiffRangesByFile = BTreeMap<String, Vec<(usize, usize)>>;
type DiffRangesByRepo = BTreeMap<String, DiffRangesByFile>;

const GIT_DIFF_TIMEOUT_MS: u64 = 15_000;
const GIT_DIFF_STDIN_BYTE_LIMIT: usize = 1024;
const GIT_DIFF_MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const GIT_DIFF_POLL_INTERVAL_MS: u64 = 10;
const GIT_DIFF_TEARDOWN_TIMEOUT_MS: u64 = 2_000;
const DIFF_SINGLE_LINE_WINDOW: usize = 25;

fn resolve_diff_ranges_by_repo(
    targets: &[SeamTarget],
    paths: &[PathBuf],
    diff_base: &str,
) -> Result<DiffRangesByRepo, String> {
    let diff_base = diff_base.trim();
    if diff_base.is_empty() || diff_base.starts_with('-') {
        return Err(format!("invalid `--diff-base` revision `{diff_base}`"));
    }
    let git = git_program()?;
    let mut by_repo = DiffRangesByRepo::new();
    for (target, path) in targets.iter().zip(paths) {
        let canonical =
            std::fs::canonicalize(path).map_err(|error| format!("resolve seams target `{}`: {error}", path.display()))?;
        let prefix = run_git_command(&git, &canonical, &["rev-parse", "--show-prefix"])?;
        let prefix = prefix.trim().trim_start_matches("./");
        let range_spec = format!("{diff_base}...HEAD");
        let branch_diff = run_git_command(&git, &canonical, &["diff", "--unified=0", "--no-color", &range_spec])?;
        let worktree_diff = run_git_command(&git, &canonical, &["diff", "--unified=0", "--no-color", "HEAD"])?;
        let mut merged = parse_unified_zero_diff(&branch_diff, prefix);
        merge_diff_ranges(&mut merged, parse_unified_zero_diff(&worktree_diff, prefix));
        by_repo.insert(target.repo.clone(), merged);
    }
    Ok(by_repo)
}

fn git_program() -> Result<PathBuf, String> {
    let path = std::env::var_os("PATH").ok_or_else(|| "`--diff-base` requires `git` on PATH".to_owned())?;
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join("git");
        if candidate.is_absolute() && candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err("`--diff-base` could not locate `git` on PATH".to_owned())
}

fn run_git_command(git: &Path, repo_dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = bounded_exec::run(bounded_exec::RunRequest {
        command: bounded_exec::CommandSpec {
            program: git.to_path_buf(),
            args: args.iter().map(std::ffi::OsString::from).collect(),
            current_dir: repo_dir.to_path_buf(),
            environment_mode: bounded_exec::EnvironmentMode::Inherit,
            environment: Vec::new(),
            input: bounded_exec::Input::Null,
        },
        limits: bounded_exec::ExecutionLimits {
            timeout_ms: GIT_DIFF_TIMEOUT_MS,
            stdin_max_bytes: GIT_DIFF_STDIN_BYTE_LIMIT,
            stdout_max_bytes: GIT_DIFF_MAX_OUTPUT_BYTES,
            stderr_max_bytes: GIT_DIFF_MAX_OUTPUT_BYTES,
            poll_interval_ms: GIT_DIFF_POLL_INTERVAL_MS,
            teardown_timeout_ms: GIT_DIFF_TEARDOWN_TIMEOUT_MS,
        },
        termination_scope: bounded_exec::TerminationScope::ProcessGroup,
        outcome_policy: bounded_exec::OutcomePolicy::new(vec![0], true, true)
            .map_err(|error| format!("construct git diff outcome policy: {error:?}"))?,
    })
    .map_err(|error| format!("run git in `{}`: {error}", repo_dir.display()))?;
    if output.disposition != bounded_exec::Disposition::Succeeded {
        let stderr = String::from_utf8_lossy(&output.stderr.bytes);
        return Err(format!(
            "`git {}` in `{}` failed ({:?}): {}",
            args.join(" "),
            repo_dir.display(),
            output.disposition,
            stderr.trim(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout.bytes).into_owned())
}

fn parse_unified_zero_diff(diff_text: &str, repo_prefix: &str) -> DiffRangesByFile {
    let mut ranges_by_file: DiffRangesByFile = BTreeMap::new();
    let mut current_file: Option<String> = None;
    let mut old_rem: usize = 0;
    let mut new_rem: usize = 0;

    for raw_line in diff_text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.starts_with("diff --git ") {
            current_file = None;
            old_rem = 0;
            new_rem = 0;
            continue;
        }
        if let Some((old_count, new_count, range)) = parse_hunk_header(line) {
            if let Some(path) = &current_file {
                ranges_by_file.entry(path.clone()).or_default().push(range);
            }
            old_rem = old_count;
            new_rem = new_count;
            continue;
        }
        if old_rem > 0 || new_rem > 0 {
            if line.starts_with('+') && new_rem > 0 {
                new_rem -= 1;
                continue;
            }
            if line.starts_with('-') && old_rem > 0 {
                old_rem -= 1;
                continue;
            }
            if line.starts_with(' ') && old_rem > 0 && new_rem > 0 {
                old_rem -= 1;
                new_rem -= 1;
                continue;
            }
            if line.starts_with('\\') {
                continue;
            }
            old_rem = 0;
            new_rem = 0;
        }
        if let Some(parsed) = parse_plus_header(line, repo_prefix) {
            current_file = parsed;
        }
    }
    for ranges in ranges_by_file.values_mut() {
        coalesce_ranges(ranges);
    }
    ranges_by_file
}

fn parse_plus_header(line: &str, repo_prefix: &str) -> Option<Option<String>> {
    let rest = line.strip_prefix("+++ ")?;
    let trimmed = rest.split('\t').next().unwrap_or(rest).trim();
    if trimmed == "/dev/null" {
        return Some(None);
    }
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(trimmed);
    let normalized = unquoted.strip_prefix("b/").unwrap_or(unquoted).trim_start_matches("./");
    if normalized.is_empty() {
        return Some(None);
    }
    if repo_prefix.is_empty() {
        Some(Some(normalized.to_owned()))
    } else {
        Some(normalized.strip_prefix(repo_prefix).map(str::to_owned))
    }
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, (usize, usize))> {
    let rest = line.strip_prefix("@@ ")?;
    let header_end = rest.find(" @@")?;
    let mut parts = rest[..header_end].split_whitespace();
    let old_part = parts.next()?.strip_prefix('-')?;
    let new_part = parts.next()?.strip_prefix('+')?;
    let (_, old_count) = parse_hunk_span(old_part)?;
    let (new_start, new_count) = parse_hunk_span(new_part)?;
    let range = if new_count == 0 {
        let anchor = new_start.max(1);
        (anchor, anchor)
    } else {
        let start = new_start.max(1);
        let end = start.saturating_add(new_count.saturating_sub(1));
        (start, end)
    };
    Some((old_count, new_count, range))
}

fn parse_hunk_span(spec: &str) -> Option<(usize, usize)> {
    match spec.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((spec.parse().ok()?, 1)),
    }
}

fn coalesce_ranges(ranges: &mut Vec<(usize, usize)>) {
    if ranges.len() <= 1 {
        return;
    }
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for &(start, end) in ranges.iter() {
        if let Some(last) = merged.last_mut()
            && start <= last.1.saturating_add(1)
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }
    *ranges = merged;
}

fn merge_diff_ranges(target: &mut DiffRangesByFile, other: DiffRangesByFile) {
    for (path, ranges) in other {
        let entry = target.entry(path).or_default();
        entry.extend(ranges);
        coalesce_ranges(entry);
    }
}

fn range_in_repo_diff(
    diff_ranges: &DiffRangesByRepo,
    repo: &str,
    path: &str,
    start_line: usize,
    end_line: usize,
) -> bool {
    let Some(by_file) = diff_ranges.get(repo) else {
        return false;
    };
    let normalized = path.trim_start_matches("./");
    let Some(ranges) = by_file.get(normalized) else {
        return false;
    };
    let start = start_line.max(1);
    let end = if end_line <= start {
        start.saturating_add(DIFF_SINGLE_LINE_WINDOW)
    } else {
        end_line
    };
    ranges.iter().any(|&(h_start, h_end)| start <= h_end && h_start <= end)
}

fn filter_diagnostics_by_diff(diagnostics: &mut Vec<SeamDiagnostic>, diff_ranges: &DiffRangesByRepo) {
    diagnostics.retain(|entry| {
        let diagnostic = &entry.diagnostic;
        if range_in_repo_diff(
            diff_ranges,
            &diagnostic.repo,
            &diagnostic.path,
            diagnostic.start_line,
            diagnostic.end_line,
        ) {
            return true;
        }
        diagnostic.rule_id == RULE_RUST_NICKEL_DRIFT
            && range_in_repo_diff(
                diff_ranges,
                &diagnostic.counterpart_repo,
                &diagnostic.counterpart_path,
                diagnostic.counterpart_start_line,
                diagnostic.counterpart_start_line,
            )
    });
}

fn filter_report_by_diff(report: &mut AnalysisReport, diff_ranges: &DiffRangesByRepo) {
    report.matches.retain(|seam| {
        range_in_repo_diff(diff_ranges, &seam.left.repo, &seam.left.path, seam.left.start_line, seam.left.end_line)
            || range_in_repo_diff(
                diff_ranges,
                &seam.right.repo,
                &seam.right.path,
                seam.right.start_line,
                seam.right.end_line,
            )
    });
    report.structural_type_clusters.retain(|cluster| {
        cluster
            .members
            .iter()
            .any(|member| range_in_repo_diff(diff_ranges, &member.repo, &member.path, member.line, member.line))
    });
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::Path;

    use super::*;

    /// Same structure as [`DIGEST_B`] up to identifier names: an exact normalized-AST clone.
    const DIGEST_A: &str = "pub fn checksum_bytes(data: &[u8]) -> u64 {
    let mut total: u64 = 0;
    for (index, byte) in data.iter().enumerate() {
        let weight = (index as u64 % 7) + 1;
        total = total.wrapping_mul(31).wrapping_add(u64::from(*byte) * weight);
    }
    if total == 0 {
        total = 1;
    }
    total
}
";
    const DIGEST_B: &str = "pub fn digest_buffer(input: &[u8]) -> u64 {
    let mut acc: u64 = 0;
    for (position, value) in input.iter().enumerate() {
        let factor = (position as u64 % 7) + 1;
        acc = acc.wrapping_mul(31).wrapping_add(u64::from(*value) * factor);
    }
    if acc == 0 {
        acc = 1;
    }
    acc
}
";
    /// Same structure as [`SCALE_B`] except literal values: a literal-parameterized clone.
    const SCALE_A: &str = "pub fn scale_readings(samples: &mut Vec<i64>, limit: usize) -> i64 {
    let mut sum = 0_i64;
    while samples.len() > limit {
        let last = samples.pop().unwrap_or(0);
        sum += last * 3 - 5;
    }
    for sample in samples.iter_mut() {
        *sample = (*sample * 4) / 9;
    }
    sum
}
";
    const SCALE_B: &str = "pub fn scale_readings_v2(samples: &mut Vec<i64>, limit: usize) -> i64 {
    let mut sum = 0_i64;
    while samples.len() > limit {
        let last = samples.pop().unwrap_or(0);
        sum += last * 8 - 2;
    }
    for sample in samples.iter_mut() {
        *sample = (*sample * 6) / 11;
    }
    sum
}
";
    const SHAPE_A: &str = "pub struct GeoPoint {
    pub latitude: f64,
    pub longitude: f64,
    pub label: String,
}
";
    /// Same fields as [`SHAPE_A`] in another order under another name: a type-shape clone.
    const SHAPE_B: &str = "pub struct MapPin {
    pub label: String,
    pub longitude: f64,
    pub latitude: f64,
}
";
    const UNIQUE: &str = "pub fn add(left: u32, right: u32) -> u32 {
    left.saturating_add(right)
}
";

    fn write(root: &Path, relative: &str, contents: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("fixture parent")).expect("create fixture dirs");
        fs::write(path, contents).expect("write fixture");
    }

    /// One repository holding every clone family in production code.
    fn clone_repo(parent: &Path, name: &str) -> std::path::PathBuf {
        let root = parent.join(name);
        write(&root, "src/digest_a.rs", DIGEST_A);
        write(&root, "src/nested/digest_b.rs", DIGEST_B);
        write(&root, "src/scale_a.rs", SCALE_A);
        write(&root, "src/scale_b.rs", SCALE_B);
        write(&root, "src/shapes.rs", &format!("{SHAPE_A}\n{SHAPE_B}"));
        write(&root, "src/lib.rs", UNIQUE);
        root
    }

    fn parse_args(argv: &[&str]) -> SeamsArgs {
        let argv = ["cargo", "octet", "seams"].iter().chain(argv).map(OsString::from);
        match crate::cli::parse(argv).expect("parse seams args") {
            crate::cli::CommandArgs::Seams(args) => args,
            other => panic!("expected seams args, got {other:?}"),
        }
    }

    fn execute_argv(argv: &[&str]) -> SeamsOutcome {
        execute(&parse_args(argv), DEFAULT_LIMITS).expect("execute seams")
    }

    fn diagnostics_of(report: &serde_json::Value) -> &Vec<serde_json::Value> {
        report["diagnostics"].as_array().expect("diagnostics array")
    }

    fn rules_at(report: &serde_json::Value, path: &str) -> BTreeSet<String> {
        diagnostics_of(report)
            .iter()
            .filter(|diagnostic| diagnostic["path"] == path)
            .map(|diagnostic| diagnostic["rule_id"].as_str().expect("rule id").to_owned())
            .collect()
    }

    fn json_report(argv: &[&str]) -> serde_json::Value {
        let outcome = execute_argv(argv);
        serde_json::from_str(&outcome.rendered).expect("seams JSON")
    }

    #[test]
    fn vein_seams_human_output_reports_every_clone_family() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = clone_repo(temp.path(), "alpha");
        let outcome = execute_argv(&[repo.to_str().expect("utf8 path")]);
        let text = &outcome.rendered;

        assert!(outcome.seams_found);
        assert!(text.contains("warning[vein/exact-clone] alpha/src/digest_a.rs:1-11: "), "{text}");
        assert!(text.contains("warning[vein/exact-clone] alpha/src/nested/digest_b.rs:1-11: "), "{text}");
        assert!(text.contains("warning[vein/literal-clone] alpha/src/scale_a.rs:1-11: "), "{text}");
        assert!(text.contains("note[vein/type-shape-clone] alpha/src/shapes.rs:1-1: "), "{text}");
        assert!(text.contains("struct `MapPin` has the same structural shape as `GeoPoint`"), "{text}");
        assert!(
            text.ends_with(
                "octet seams: 6 diagnostics in 6 files across 1 repositories (vein/exact-clone=2, \
                 vein/literal-clone=2, vein/type-shape-clone=2); pairs=include-same-repo tests=excluded \
                 min_tokens=45\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn vein_seams_json_output_is_deterministic_and_complete() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = clone_repo(temp.path(), "alpha");
        let path = repo.to_str().expect("utf8 path");
        let report = json_report(&["--output-format", "json", path]);

        assert_eq!(report["schema_version"], SCHEMA_VERSION);
        assert_eq!(report["cross_repo"], "include-same-repo");
        assert_eq!(report["test_policy"], "exclude-tests");
        assert_eq!(report["files_scanned"], 6);
        assert_eq!(report["targets"], serde_json::json!([{ "repo": "alpha", "path": path }]));
        assert_eq!(
            report["rule_counts"],
            serde_json::json!({ "vein/exact-clone": 2, "vein/literal-clone": 2, "vein/type-shape-clone": 2 })
        );
        assert_eq!(rules_at(&report, "src/nested/digest_b.rs"), BTreeSet::from(["vein/exact-clone".to_owned()]));
        assert_eq!(rules_at(&report, "src/scale_b.rs"), BTreeSet::from(["vein/literal-clone".to_owned()]));
        assert_eq!(rules_at(&report, "src/shapes.rs"), BTreeSet::from(["vein/type-shape-clone".to_owned()]));
        assert!(rules_at(&report, "src/lib.rs").is_empty());
        assert_eq!(report, json_report(&["--output-format=json", path]), "repeated runs must be identical");
    }

    #[test]
    fn vein_seams_sarif_output_is_a_sarif_2_1_0_log() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = clone_repo(temp.path(), "alpha");
        let outcome = execute_argv(&["--output-format", "sarif", repo.to_str().expect("utf8 path")]);
        let log: serde_json::Value = serde_json::from_str(&outcome.rendered).expect("SARIF JSON");

        assert!(outcome.seams_found);
        assert_eq!(log["version"], "2.1.0");
        assert_eq!(log["runs"][0]["tool"]["driver"]["name"], "vein");
        let results = log["runs"][0]["results"].as_array().expect("SARIF results");
        let rules: BTreeSet<&str> = results.iter().map(|result| result["ruleId"].as_str().expect("ruleId")).collect();
        assert_eq!(rules, BTreeSet::from(["VEIN001", "VEIN002", "VEIN005"]));
        let uris: BTreeSet<&str> = results
            .iter()
            .map(|result| {
                result["locations"][0]["physicalLocation"]["artifactLocation"]["uri"]
                    .as_str()
                    .expect("artifact uri")
            })
            .collect();
        assert!(uris.iter().all(|uri| uri.starts_with("alpha/src/")), "{uris:?}");
    }

    #[test]
    fn vein_seams_fail_on_seams_sets_exit_code_only_when_seams_exist() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dirty = clone_repo(temp.path(), "dirty");
        let clean = temp.path().join("clean");
        write(&clean, "src/lib.rs", UNIQUE);
        write(&clean, "src/digest.rs", DIGEST_A);
        let dirty = dirty.to_str().expect("utf8 path");
        let clean = clean.to_str().expect("utf8 path");

        for format in ["human", "json", "sarif"] {
            assert_eq!(run(&parse_args(&["--fail-on-seams", "--output-format", format, dirty])), Ok(1), "{format}");
            assert_eq!(run(&parse_args(&["--output-format", format, dirty])), Ok(0), "{format}");
            assert_eq!(run(&parse_args(&["--fail-on-seams", "--output-format", format, clean])), Ok(0), "{format}");
        }
    }

    #[test]
    fn vein_seams_pair_policy_defaults_follow_target_count() {
        let temp = tempfile::tempdir().expect("tempdir");
        let left = temp.path().join("left");
        let right = temp.path().join("right");
        write(&left, "src/a.rs", DIGEST_A);
        write(&left, "src/b.rs", DIGEST_B);
        write(&right, "src/lib.rs", UNIQUE);
        let left = left.to_str().expect("utf8 path");
        let right = right.to_str().expect("utf8 path");

        assert!(execute_argv(&[left]).seams_found, "one target compares within it");
        let report = json_report(&["--output-format", "json", left, right]);
        assert_eq!(report["cross_repo"], "cross-repo-only");
        assert!(diagnostics_of(&report).is_empty(), "two targets compare only across them");
        assert!(execute_argv(&["--include-same-repo", left, right]).seams_found);
        assert!(!execute_argv(&["--cross-repo-only", left]).seams_found);

        let report = json_report(&["--output-format", "json", "--cross-repo-only", left, right]);
        assert_eq!(report["targets"][1]["repo"], "right");
        write(Path::new(right), "src/copy.rs", DIGEST_B);
        let report = json_report(&["--output-format", "json", left, right]);
        let repos: BTreeSet<&str> = diagnostics_of(&report)
            .iter()
            .map(|diagnostic| diagnostic["repo"].as_str().expect("repo"))
            .collect();
        assert_eq!(repos, BTreeSet::from(["left", "right"]));
        assert!(
            diagnostics_of(&report)
                .iter()
                .all(|diagnostic| diagnostic["repo"] != diagnostic["counterpart_repo"]),
            "cross-repo pairs only"
        );
    }

    #[test]
    fn vein_seams_walk_skips_ignored_paths_and_honors_include_tests() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("walk");
        write(&root, "src/lib.rs", DIGEST_A);
        for ignored in [
            ".git/hooks/a.rs",
            ".hidden.rs",
            "target/debug/a.rs",
            "vendor/dep/a.rs",
            "result/a.rs",
        ] {
            write(&root, ignored, DIGEST_B);
        }
        write(&root, "result-bin/a.rs", DIGEST_B);
        write(&root, "node_modules/a.rs", DIGEST_B);
        write(&root, "src/notes.txt", DIGEST_B);
        write(&root, "tests/clone.rs", DIGEST_B);
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("tests/clone.rs"), root.join("src/linked.rs")).expect("symlink");
        let path = root.to_str().expect("utf8 path");

        let report = json_report(&["--output-format", "json", path]);
        assert_eq!(report["files_scanned"], 1);
        assert!(diagnostics_of(&report).is_empty());

        let report = json_report(&["--output-format", "json", "--include-tests", path]);
        assert_eq!(report["files_scanned"], 2);
        assert_eq!(report["test_policy"], "include-tests");
        assert_eq!(rules_at(&report, "tests/clone.rs"), BTreeSet::from(["vein/exact-clone".to_owned()]));
    }

    #[test]
    fn vein_seams_walk_bounds_skip_or_fail_closed() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("bounded");
        write(&root, "src/a.rs", DIGEST_A);
        write(&root, "src/b.rs", DIGEST_B);
        write(&root, "src/c/d/deep.rs", UNIQUE);
        fs::write(root.join("src/binary.rs"), [0xff_u8, 0xfe, 0x00]).expect("write non-UTF-8 fixture");
        let args = parse_args(&["--output-format", "json", root.to_str().expect("utf8 path")]);

        let limits = WalkLimits {
            max_file_bytes: 100,
            ..DEFAULT_LIMITS
        };
        let report: serde_json::Value =
            serde_json::from_str(&execute(&args, limits).expect("bounded run").rendered).expect("JSON");
        assert_eq!(report["files_scanned"], 1);
        assert_eq!(
            report["skipped"],
            serde_json::json!([
                { "repo": "bounded", "path": "src/a.rs", "reason": SKIP_OVERSIZE },
                { "repo": "bounded", "path": "src/b.rs", "reason": SKIP_OVERSIZE },
                { "repo": "bounded", "path": "src/binary.rs", "reason": SKIP_NOT_UTF8 },
            ])
        );

        let error = execute(&args, WalkLimits {
            max_files: 2,
            ..DEFAULT_LIMITS
        })
        .expect_err("file bound");
        assert!(error.contains("exceeds 2 source files"), "{error}");
        let error = execute(&args, WalkLimits {
            max_depth: 2,
            ..DEFAULT_LIMITS
        })
        .expect_err("depth bound");
        assert!(error.contains("exceeds 2 directory levels at `src/c/d`"), "{error}");
        assert!(
            execute(&args, WalkLimits {
                max_depth: 3,
                ..DEFAULT_LIMITS
            })
            .is_ok()
        );
    }

    #[test]
    fn vein_seams_rejects_ambiguous_or_missing_targets() {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = temp.path().join("one/repo");
        let second = temp.path().join("two/repo");
        write(&first, "src/lib.rs", UNIQUE);
        write(&second, "src/lib.rs", UNIQUE);
        let args = parse_args(&[first.to_str().expect("utf8"), second.to_str().expect("utf8")]);
        let error = execute(&args, DEFAULT_LIMITS).expect_err("duplicate labels");
        assert!(error.contains("repeats repository label `repo`"), "{error}");

        let missing = temp.path().join("missing");
        let error = execute(&parse_args(&[missing.to_str().expect("utf8")]), DEFAULT_LIMITS).expect_err("missing");
        assert!(error.starts_with("resolve seams target"), "{error}");
    }

    #[test]
    fn vein_seams_min_tokens_raises_the_unit_threshold() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = clone_repo(temp.path(), "alpha");
        let report = json_report(&[
            "--output-format",
            "json",
            "--min-tokens",
            "400",
            repo.to_str().expect("utf8"),
        ]);
        assert_eq!(report["min_fn_tokens"], 400);
        assert_eq!(report["rule_counts"], serde_json::json!({ "vein/type-shape-clone": 2 }));
    }

    #[test]
    fn vein_seams_fleet_index_blocks_owned_leaf_duplicates_with_delegation_advice() {
        use vein_core::fleet_index::LeafCrateInput;
        use vein_core::index::AnalysisConfig;

        let temp = tempfile::tempdir().expect("tempdir");
        let leaf_src = r#"pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
"#;
        let fleet_index = FleetLeafIndex::build(
            &[LeafCrateInput {
                crate_name: "content_identity_core".to_owned(),
                package_name: "content-identity-core".to_owned(),
                repo: "content-identity-core".to_owned(),
                files: vec![("src/lib.rs".to_owned(), leaf_src.to_owned())],
            }],
            &AnalysisConfig::default(),
        );
        let index_path = temp.path().join("fleet-index.json");
        fs::write(&index_path, fleet_index.to_json_bytes().expect("encode fleet index")).expect("write fleet index");

        let consumer = temp.path().join("consumer-service");
        write(
            &consumer,
            "src/lib.rs",
            r#"fn local_blake3_check(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
"#,
        );

        let args = parse_args(&[
            "--output-format",
            "json",
            "--fleet-index",
            index_path.to_str().expect("utf8"),
            "--fail-on-seams",
            consumer.to_str().expect("utf8"),
        ]);
        let outcome = execute(&args, DEFAULT_LIMITS).expect("fleet-index seams run");
        assert!(outcome.seams_found);
        assert_eq!(exit_code(&args, &outcome), SEAMS_FOUND_EXIT);

        let report: serde_json::Value = serde_json::from_str(&outcome.rendered).expect("valid json");
        assert_eq!(report["rule_counts"]["vein/fleet-leaf-duplicate"], 1, "{report:#}");
        let diag = &report["diagnostics"][0];
        assert_eq!(diag["rule_id"], "vein/fleet-leaf-duplicate", "{diag:#}");
        assert_eq!(diag["counterpart_symbol"], "content_identity_core::is_blake3_hex", "{diag:#}");
        assert!(
            diag["message"]
                .as_str()
                .is_some_and(|msg| msg.contains("delegate to `content_identity_core::is_blake3_hex")),
            "{diag:#}"
        );

        // SARIF + --fleet-index fails closed clearly.
        let sarif_args = parse_args(&[
            "--output-format",
            "sarif",
            "--fleet-index",
            index_path.to_str().expect("utf8"),
            consumer.to_str().expect("utf8"),
        ]);
        let error = execute(&sarif_args, DEFAULT_LIMITS).expect_err("sarif with fleet-index rejected");
        assert!(error.contains("cannot be combined with `--output-format sarif`"), "{error}");
    }

    #[test]
    fn vein_seams_algo_equiv_detects_for_loop_vs_iterator_and_is_opt_in() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo_a = temp.path().join("alpha");
        let repo_b = temp.path().join("beta");
        write(
            &repo_a,
            "src/lib.rs",
            r#"pub fn is_hex_iter(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        write(
            &repo_b,
            "src/lib.rs",
            r#"pub fn is_hex_loop(input: &str) -> bool {
    if input.len() != 64 {
        return false;
    }
    for byte in input.bytes() {
        if !(byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) {
            return false;
        }
    }
    true
}
"#,
        );
        let a = repo_a.to_str().expect("utf8");
        let b = repo_b.to_str().expect("utf8");

        // Default mode stays backwards-compatible and emits no algo-equiv diagnostics.
        for format in ["human", "json", "sarif"] {
            let default_args = parse_args(&["--output-format", format, "--fail-on-seams", a, b]);
            let default_outcome = execute(&default_args, DEFAULT_LIMITS).expect("default seams");
            assert!(!default_outcome.seams_found, "default {format} should stay silent:\n{}", default_outcome.rendered);
            assert_eq!(exit_code(&default_args, &default_outcome), 0, "{format}");
        }

        // Opt-in `--algo-equiv` detects the non-syntactic pair in human, JSON, and SARIF, and
        // gates `--fail-on-seams`.
        let human_args = parse_args(&["--algo-equiv", "--fail-on-seams", a, b]);
        let human_outcome = execute(&human_args, DEFAULT_LIMITS).expect("algo-equiv human");
        assert!(human_outcome.seams_found);
        assert_eq!(exit_code(&human_args, &human_outcome), SEAMS_FOUND_EXIT);
        assert!(human_outcome.rendered.contains("warning[vein/algo-equiv]"), "{}", human_outcome.rendered);

        let json = json_report(&["--output-format", "json", "--algo-equiv", a, b]);
        assert_eq!(json["rule_counts"]["vein/algo-equiv"], 2, "{json:#}");
        assert_eq!(rules_at(&json, "src/lib.rs"), BTreeSet::from(["vein/algo-equiv".to_owned()]));

        let sarif_args = parse_args(&["--output-format", "sarif", "--algo-equiv", "--fail-on-seams", a, b]);
        let sarif_outcome = execute(&sarif_args, DEFAULT_LIMITS).expect("algo-equiv sarif");
        assert!(sarif_outcome.seams_found);
        assert_eq!(exit_code(&sarif_args, &sarif_outcome), SEAMS_FOUND_EXIT);
        let sarif: serde_json::Value = serde_json::from_str(&sarif_outcome.rendered).expect("valid sarif");
        let results = sarif["runs"][0]["results"].as_array().expect("sarif results");
        assert_eq!(results.len(), 1, "{sarif:#}");
        assert_eq!(results[0]["ruleId"], "vein/algo-equiv", "{sarif:#}");
    }

    #[test]
    fn vein_seams_semantic_drift_flags_uppercase_hex_and_suppresses_length_and_cross_domain() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo_a = temp.path().join("canon-a");
        let repo_b = temp.path().join("canon-b");
        let repo_c = temp.path().join("drifting");
        write(
            &repo_a,
            "src/a.rs",
            r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        write(
            &repo_b,
            "src/b.rs",
            r#"pub fn valid_digest(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
"#,
        );
        write(
            &repo_c,
            "src/drift.rs",
            r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())
}
"#,
        );
        let a = repo_a.to_str().expect("utf8");
        let b = repo_b.to_str().expect("utf8");
        let c = repo_c.to_str().expect("utf8");

        // Default mode emits no semantic-drift diagnostics.
        let default_json = json_report(&["--output-format", "json", a, b, c]);
        assert!(default_json["rule_counts"].get("vein/semantic-drift").is_none(), "{default_json:#}");

        // Opt-in `--semantic-drift` flags the uppercase-hex drift in human, JSON, and SARIF, and
        // gates `--fail-on-seams`.
        let human_args = parse_args(&["--semantic-drift", "--fail-on-seams", a, b, c]);
        let human_outcome = execute(&human_args, DEFAULT_LIMITS).expect("semantic-drift human");
        assert!(human_outcome.seams_found);
        assert_eq!(exit_code(&human_args, &human_outcome), SEAMS_FOUND_EXIT);
        assert!(
            human_outcome.rendered.contains("warning[vein/semantic-drift] drifting/src/drift.rs:"),
            "{}",
            human_outcome.rendered
        );

        let json_args = parse_args(&[
            "--output-format",
            "json",
            "--semantic-drift",
            "--fail-on-seams",
            a,
            b,
            c,
        ]);
        let json_outcome = execute(&json_args, DEFAULT_LIMITS).expect("semantic-drift json");
        assert!(json_outcome.seams_found);
        assert_eq!(exit_code(&json_args, &json_outcome), SEAMS_FOUND_EXIT);
        let report: serde_json::Value = serde_json::from_str(&json_outcome.rendered).expect("valid json");
        assert_eq!(report["rule_counts"]["vein/semantic-drift"], 1, "{report:#}");
        let drift_diags: Vec<&serde_json::Value> = diagnostics_of(&report)
            .iter()
            .filter(|diagnostic| diagnostic["rule_id"] == "vein/semantic-drift")
            .collect();
        assert_eq!(drift_diags.len(), 1, "{report:#}");
        assert_eq!(drift_diags[0]["repo"], "drifting");
        assert_eq!(drift_diags[0]["path"], "src/drift.rs");
        assert_eq!(drift_diags[0]["symbol"], "is_blake3_hex");
        assert_eq!(drift_diags[0]["severity"], "warning");

        let sarif_args = parse_args(&[
            "--output-format",
            "sarif",
            "--semantic-drift",
            "--fail-on-seams",
            a,
            b,
            c,
        ]);
        let sarif_outcome = execute(&sarif_args, DEFAULT_LIMITS).expect("semantic-drift sarif");
        assert!(sarif_outcome.seams_found);
        assert_eq!(exit_code(&sarif_args, &sarif_outcome), SEAMS_FOUND_EXIT);
        let sarif: serde_json::Value = serde_json::from_str(&sarif_outcome.rendered).expect("valid sarif");
        let results = sarif["runs"][0]["results"].as_array().expect("sarif results");
        let drift_results: Vec<&serde_json::Value> =
            results.iter().filter(|result| result["ruleId"] == "vein/semantic-drift").collect();
        assert_eq!(drift_results.len(), 1, "{sarif:#}");
        assert_eq!(
            drift_results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "drifting/src/drift.rs"
        );

        // 40-vs-64 length-only diff must stay silent under `--semantic-drift`.
        let len_64 = temp.path().join("blake3-repo");
        let len_40 = temp.path().join("sha1-repo");
        write(
            &len_64,
            "src/blake3.rs",
            r#"pub fn is_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        write(
            &len_40,
            "src/sha1.rs",
            r#"pub fn is_hex(v: &str) -> bool {
    v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        let len_args = parse_args(&[
            "--output-format",
            "json",
            "--min-tokens",
            "400",
            "--semantic-drift",
            "--fail-on-seams",
            len_64.to_str().expect("utf8"),
            len_40.to_str().expect("utf8"),
        ]);
        let len_outcome = execute(&len_args, DEFAULT_LIMITS).expect("length-only semantic drift");
        let len_report: serde_json::Value = serde_json::from_str(&len_outcome.rendered).expect("valid json");
        assert!(len_report["rule_counts"].get("vein/semantic-drift").is_none(), "{len_report:#}");
        assert!(!len_outcome.seams_found, "{len_report:#}");
        assert_eq!(exit_code(&len_args, &len_outcome), 0);

        // Cross-domain pair (`identifier` vs `is_valid_derivation_name`) must also stay silent.
        let ident_repo = temp.path().join("ident-repo");
        let drv_repo = temp.path().join("drv-repo");
        write(
            &ident_repo,
            "src/ident.rs",
            r#"pub fn identifier(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
"#,
        );
        write(
            &drv_repo,
            "src/drv.rs",
            r#"pub fn is_valid_derivation_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
"#,
        );
        let cross_args = parse_args(&[
            "--output-format",
            "json",
            "--min-tokens",
            "400",
            "--semantic-drift",
            "--fail-on-seams",
            ident_repo.to_str().expect("utf8"),
            drv_repo.to_str().expect("utf8"),
        ]);
        let cross_outcome = execute(&cross_args, DEFAULT_LIMITS).expect("cross-domain semantic drift");
        let cross_report: serde_json::Value = serde_json::from_str(&cross_outcome.rendered).expect("valid json");
        assert!(cross_report["rule_counts"].get("vein/semantic-drift").is_none(), "{cross_report:#}");
        assert!(!cross_outcome.seams_found, "{cross_report:#}");
        assert_eq!(exit_code(&cross_args, &cross_outcome), 0);
    }

    #[test]
    fn vein_seams_rust_nickel_drift_flags_weaker_hex_contract_and_suppresses_literal_enum() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("mantle-demo");
        write(
            &repo,
            "src/hash.rs",
            r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        write(
            &repo,
            "schemas/hash.ncl",
            r#"{
  Blake3Algorithm = std.contract.from_predicate (fun value => std.is_string value && value == "BLAKE3"),
  Blake3HexContract = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-fA-F]{64}$" s),
}
"#,
        );
        let path = repo.to_str().expect("utf8");

        // Default mode does not scan `.ncl` files and emits no rust-nickel-drift diagnostics.
        for format in ["human", "json", "sarif"] {
            let default_args = parse_args(&["--output-format", format, "--fail-on-seams", path]);
            let default_outcome = execute(&default_args, DEFAULT_LIMITS).expect("default seams");
            assert!(!default_outcome.seams_found, "default {format} should stay silent:\n{}", default_outcome.rendered);
            assert_eq!(exit_code(&default_args, &default_outcome), 0, "{format}");
        }
        let default_json = json_report(&["--output-format", "json", path]);
        assert_eq!(default_json["files_scanned"], 1, "{default_json:#}");

        // Opt-in `--rust-nickel-drift` flags `Blake3HexContract` while suppressing `Blake3Algorithm`.
        let human_args = parse_args(&["--rust-nickel-drift", "--fail-on-seams", path]);
        let human_outcome = execute(&human_args, DEFAULT_LIMITS).expect("rust-nickel-drift human");
        assert!(human_outcome.seams_found);
        assert_eq!(exit_code(&human_args, &human_outcome), SEAMS_FOUND_EXIT);
        assert!(
            human_outcome.rendered.contains("warning[vein/rust-nickel-drift] mantle-demo/schemas/hash.ncl:"),
            "{}",
            human_outcome.rendered
        );
        assert!(!human_outcome.rendered.contains("Blake3Algorithm"), "{}", human_outcome.rendered);

        let json_args = parse_args(&[
            "--output-format",
            "json",
            "--rust-nickel-drift",
            "--fail-on-seams",
            path,
        ]);
        let json_outcome = execute(&json_args, DEFAULT_LIMITS).expect("rust-nickel-drift json");
        assert!(json_outcome.seams_found);
        assert_eq!(exit_code(&json_args, &json_outcome), SEAMS_FOUND_EXIT);
        let report: serde_json::Value = serde_json::from_str(&json_outcome.rendered).expect("valid json");
        assert_eq!(report["files_scanned"], 2, "{report:#}");
        assert_eq!(report["rule_counts"]["vein/rust-nickel-drift"], 1, "{report:#}");
        let drift_diags: Vec<&serde_json::Value> = diagnostics_of(&report)
            .iter()
            .filter(|diagnostic| diagnostic["rule_id"] == "vein/rust-nickel-drift")
            .collect();
        assert_eq!(drift_diags.len(), 1, "{report:#}");
        assert_eq!(drift_diags[0]["repo"], "mantle-demo");
        assert_eq!(drift_diags[0]["path"], "schemas/hash.ncl");
        assert_eq!(drift_diags[0]["symbol"], "Blake3HexContract");
        assert_eq!(drift_diags[0]["counterpart_path"], "src/hash.rs");
        assert_eq!(drift_diags[0]["counterpart_symbol"], "is_blake3_hex");
        assert_eq!(drift_diags[0]["severity"], "warning");

        let sarif_args = parse_args(&[
            "--output-format",
            "sarif",
            "--rust-nickel-drift",
            "--fail-on-seams",
            path,
        ]);
        let sarif_outcome = execute(&sarif_args, DEFAULT_LIMITS).expect("rust-nickel-drift sarif");
        assert!(sarif_outcome.seams_found);
        assert_eq!(exit_code(&sarif_args, &sarif_outcome), SEAMS_FOUND_EXIT);
        let sarif: serde_json::Value = serde_json::from_str(&sarif_outcome.rendered).expect("valid sarif");
        let results = sarif["runs"][0]["results"].as_array().expect("sarif results");
        let drift_results: Vec<&serde_json::Value> =
            results.iter().filter(|result| result["ruleId"] == "vein/rust-nickel-drift").collect();
        assert_eq!(drift_results.len(), 1, "{sarif:#}");
        assert_eq!(
            drift_results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "mantle-demo/schemas/hash.ncl"
        );
        assert_eq!(
            drift_results[0]["relatedLocations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "mantle-demo/src/hash.rs"
        );

        // Literal-enum tag contract alone stays completely silent.
        let tag_only = temp.path().join("tag-only");
        write(
            &tag_only,
            "src/hash.rs",
            r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );
        write(
            &tag_only,
            "schemas/algo.ncl",
            r#"{
  Blake3Algorithm = std.contract.from_predicate (fun value => std.is_string value && value == "BLAKE3"),
}
"#,
        );
        let tag_args = parse_args(&[
            "--output-format",
            "json",
            "--rust-nickel-drift",
            "--fail-on-seams",
            tag_only.to_str().expect("utf8"),
        ]);
        let tag_outcome = execute(&tag_args, DEFAULT_LIMITS).expect("tag-only rust-nickel-drift");
        let tag_report: serde_json::Value = serde_json::from_str(&tag_outcome.rendered).expect("valid json");
        assert!(tag_report["rule_counts"].get("vein/rust-nickel-drift").is_none(), "{tag_report:#}");
        assert!(!tag_outcome.seams_found, "{tag_report:#}");
        assert_eq!(exit_code(&tag_args, &tag_outcome), 0);
    }

    #[test]
    fn vein_seams_skips_generated_rust_files_and_keeps_handwritten_files() {
        assert!(vein_core::is_generated_source("// @generated by tool\npub fn x() {}\n"));
        assert!(vein_core::is_generated_source("//! Do not edit by hand.\npub fn x() {}\n"));
        assert!(vein_core::is_generated_source("/* DO NOT EDIT */\npub fn x() {}\n"));
        assert!(vein_core::is_generated_source("// Generated by kamacite-validate\npub fn x() {}\n"));
        let late_marker = format!("{}\n// @generated\n", "pub const X: u8 = 1;\n".repeat(12));
        assert!(!vein_core::is_generated_source(&late_marker));

        let temp = tempfile::tempdir().expect("tempdir");
        let repo_a = temp.path().join("crate-a");
        let repo_b = temp.path().join("crate-b");
        let duplicated_generated = r#"//! Generated by kamacite-validate (`kamacite.domain-types-codegen.v1`). Do not edit by hand.
pub fn is_blake3_hex(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 64 {
        return false;
    }
    let mut index = 0usize;
    while index < bytes.len() {
        let b = bytes[index];
        if !((b >= b'0' && b <= b'9') || (b >= b'a' && b <= b'f')) {
            return false;
        }
        index += 1;
    }
    true
}
"#;
        write(&repo_a, "src/domain_types.rs", duplicated_generated);
        write(&repo_b, "src/domain_types.rs", duplicated_generated);
        write(&repo_a, "src/lib.rs", "pub fn alpha() -> u32 { 1 }\n");
        write(&repo_b, "src/lib.rs", "pub fn beta() -> u32 { 2 }\n");

        let report = json_report(&[
            "--output-format",
            "json",
            "--min-tokens",
            "10",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            repo_a.to_str().expect("utf8"),
            repo_b.to_str().expect("utf8"),
        ]);
        assert_eq!(report["files_scanned"], 2, "{report:#}");
        assert!(diagnostics_of(&report).is_empty(), "{report:#}");
        let skipped = report["skipped"].as_array().expect("skipped");
        assert_eq!(skipped.len(), 2, "{report:#}");
        assert!(skipped.iter().all(|s| s["reason"] == SKIP_GENERATED), "{report:#}");
    }

    #[test]
    fn vein_seams_ban_raw_domain_strings_flags_public_boundaries_with_exact_utf8_byte_spans() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("consumer-app");
        let source = r#"use std::borrow::Cow;

// Unicode comment to exercise UTF-8 byte offsets: café — λ
pub struct ReceiptPayload<'a> {
    pub blake3_hex: String,
    pub git_rev: Option<String>,
    pub change_slug: Vec<String>,
    pub repo_slug: Cow<'a, str>,
    pub label: String,
    pub already_typed: Blake3Hex,
    pub b3_digest: B3Digest,
}

pub fn check<'a>(b3_digest: &str, stable_id: &'a str, note: &str) -> bool {
    !b3_digest.is_empty() && !stable_id.is_empty() && !note.is_empty()
}

struct PrivateStruct {
    blake3_hex: String,
}

fn private_helper(b3_digest: &str) -> bool {
    !b3_digest.is_empty()
}
"#;
        write(&repo, "src/lib.rs", source);
        let rustfix_path = temp.path().join("rustfix-plan.json");

        let args = parse_args(&[
            "--ban-raw-domain-strings",
            "--emit-rustfix",
            rustfix_path.to_str().expect("utf8"),
            "--output-format",
            "json",
            "--fail-on-seams",
            repo.to_str().expect("utf8"),
        ]);
        let outcome = execute(&args, DEFAULT_LIMITS).expect("ban-raw-domain-strings");
        assert!(outcome.seams_found);
        assert_eq!(exit_code(&args, &outcome), SEAMS_FOUND_EXIT);

        let report: serde_json::Value = serde_json::from_str(&outcome.rendered).expect("valid json");
        assert_eq!(
            report["rule_counts"]["octet.seams.raw_domain_string_field"], 6,
            "{report:#}"
        );
        let diags = diagnostics_of(&report);
        assert_eq!(diags.len(), 6, "{report:#}");

        let expected = [
            ("ReceiptPayload::blake3_hex", "String", "Blake3Hex"),
            ("ReceiptPayload::git_rev", "Option<String>", "Option<GitRevision>"),
            ("ReceiptPayload::change_slug", "Vec<String>", "Vec<ChangeSlug>"),
            ("ReceiptPayload::repo_slug", "Cow<'a, str>", "RepoSlug"),
            ("check::b3_digest", "&str", "&B3Digest"),
            ("check::stable_id", "&'a str", "&'a StableId"),
        ];
        for (diag, (symbol, expected_raw, expected_replacement)) in diags.iter().zip(expected) {
            assert_eq!(diag["rule_id"], RULE_RAW_DOMAIN_STRING_FIELD);
            assert_eq!(diag["symbol"], symbol, "{diag:#}");
            let fix = &diag["suggested_fix"];
            assert_eq!(fix["replacement_type"], expected_replacement, "{diag:#}");
            let byte_start = fix["byte_start"].as_u64().expect("byte_start") as usize;
            let byte_end = fix["byte_end"].as_u64().expect("byte_end") as usize;
            assert_eq!(&source[byte_start..byte_end], expected_raw, "{diag:#}");
        }

        // Verify the emitted rustfix plan applies mechanically and parses cleanly with syn.
        let plan_json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&rustfix_path).expect("read rustfix")).expect("parse rustfix");
        assert_eq!(plan_json["schema"], RUSTFIX_PLAN_SCHEMA);
        let replacements = plan_json["replacements"].as_array().expect("replacements");
        assert_eq!(replacements.len(), 6, "{plan_json:#}");
        let mut patched = source.to_owned();
        for rep in replacements.iter().rev() {
            let start = rep["byte_start"].as_u64().expect("byte_start") as usize;
            let end = rep["byte_end"].as_u64().expect("byte_end") as usize;
            let text = rep["replacement"].as_str().expect("replacement");
            patched.replace_range(start..end, text);
        }
        syn::parse_file(&patched).expect("patched source must parse as valid Rust");
        assert!(patched.contains("pub blake3_hex: Blake3Hex,"));
        assert!(patched.contains("pub git_rev: Option<GitRevision>,"));
        assert!(patched.contains("pub change_slug: Vec<ChangeSlug>,"));
        assert!(patched.contains("pub repo_slug: RepoSlug,"));
        assert!(patched.contains("pub fn check<'a>(b3_digest: &B3Digest, stable_id: &'a StableId, note: &str)"));
    }

    #[test]
    fn vein_seams_kamacite_receipt_registers_custom_domain_newtypes_and_fails_closed() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("tenant-service");
        write(
            &repo,
            "src/lib.rs",
            r#"pub struct TenantRequest {
    pub tenant_slug: String,
    pub workspace_key: Option<String>,
    pub display_name: String,
}
"#,
        );

        let receipt_a = temp.path().join("receipt-a.json");
        std::fs::write(
            &receipt_a,
            serde_json::json!({
                "passed": true,
                "receipt": {
                    "schema_version": "kamacite.domain-types-codegen.v1",
                    "crate_name": "onix-domain-types",
                    "contracts": [
                        {
                            "type_name": "TenantSlug",
                            "binding_name": "TenantSlugContract",
                            "source_path": "schemas/tenant.ncl",
                            "pattern": "^[a-z0-9-]+$"
                        }
                    ]
                }
            })
            .to_string(),
        )
        .expect("write receipt a");

        let receipt_b = temp.path().join("receipt-b.json");
        std::fs::write(
            &receipt_b,
            serde_json::json!({
                "schema_version": "kamacite.domain-types-codegen.v1",
                "contracts": [
                    {
                        "type_name": "WorkspaceKey",
                        "binding_name": "workspace_key",
                        "source_path": "schemas/workspace.ncl",
                        "pattern": "^[a-z][a-z0-9_]{2,31}$"
                    }
                ]
            })
            .to_string(),
        )
        .expect("write receipt b");

        let report = json_report(&[
            "--ban-raw-domain-strings",
            "--kamacite-receipt",
            receipt_a.to_str().expect("utf8"),
            "--kamacite-receipt",
            receipt_b.to_str().expect("utf8"),
            "--output-format",
            "json",
            repo.to_str().expect("utf8"),
        ]);
        assert_eq!(
            report["rule_counts"]["octet.seams.raw_domain_string_field"], 2,
            "{report:#}"
        );
        let diags = diagnostics_of(&report);
        assert_eq!(diags[0]["symbol"], "TenantRequest::tenant_slug");
        assert_eq!(diags[0]["suggested_fix"]["canonical_import"], "use onix_domain_types::TenantSlug;");
        assert_eq!(diags[0]["suggested_fix"]["replacement_type"], "TenantSlug");
        assert_eq!(diags[1]["symbol"], "TenantRequest::workspace_key");
        assert_eq!(diags[1]["suggested_fix"]["canonical_import"], "use domain_types::WorkspaceKey;");
        assert_eq!(diags[1]["suggested_fix"]["replacement_type"], "Option<WorkspaceKey>");

        // Fail closed on wrong schema_version or passed=false.
        let bad_receipt = temp.path().join("bad-receipt.json");
        std::fs::write(
            &bad_receipt,
            serde_json::json!({ "passed": false, "receipt": null }).to_string(),
        )
        .expect("write bad receipt");
        let bad_args = parse_args(&[
            "--kamacite-receipt",
            bad_receipt.to_str().expect("utf8"),
            repo.to_str().expect("utf8"),
        ]);
        let err = execute(&bad_args, DEFAULT_LIMITS).expect_err("failed receipt must fail closed");
        assert!(err.contains("passed: false"), "{err}");
    }

    #[test]
    fn vein_seams_file_cache_hits_invalidates_recovers_corrupt_and_refuses_symlinks() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("cache-app");
        let initial_source = r#"pub struct Request {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#;
        write(&repo, "src/lib.rs", initial_source);
        write(&repo, "src/generated.rs", "// @generated\npub struct Ignored { pub blake3_hex: String }\n");

        let cache_dir = temp.path().join("seams-cache");
        let repo_str = repo.to_str().expect("utf8");
        let cache_str = cache_dir.to_str().expect("utf8");

        // 1. `--no-cache` does not populate cache_dir even when `--cache-dir` is provided.
        let no_cache_dir = temp.path().join("disabled-cache");
        let no_cache_out = execute_argv(&[
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--cache-dir",
            no_cache_dir.to_str().expect("utf8"),
            "--no-cache",
            "--output-format",
            "json",
            repo_str,
        ]);
        assert!(!no_cache_dir.exists(), "--no-cache must not create or populate cache dir");

        // 2. Cold run populates cache; warm run matches bit-for-bit.
        let cold_out = execute_argv(&[
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--cache-dir",
            cache_str,
            "--output-format",
            "json",
            repo_str,
        ]);
        assert_eq!(cold_out.rendered, no_cache_out.rendered);
        let warm_out = execute_argv(&[
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--cache-dir",
            cache_str,
            "--output-format",
            "json",
            repo_str,
        ]);
        assert_eq!(cold_out.rendered, warm_out.rendered, "cold and warm JSON must match bit-for-bit");

        // Locate written cache files under v1/<prefix>/*.json.
        let v1_dir = cache_dir.join("v1");
        let mut cache_files = Vec::new();
        for bucket in fs::read_dir(&v1_dir).expect("read v1") {
            let bucket_path = bucket.expect("bucket").path();
            if bucket_path.is_dir() {
                for entry in fs::read_dir(bucket_path).expect("read bucket") {
                    let entry_path = entry.expect("entry").path();
                    if entry_path.extension().and_then(|e| e.to_str()) == Some("json") {
                        cache_files.push(entry_path);
                    }
                }
            }
        }
        assert_eq!(cache_files.len(), 2, "expected 2 cached file entries (src/lib.rs + src/generated.rs)");

        // 3. Corrupt/truncate every cache entry and verify graceful fail-safe recovery.
        for path in &cache_files {
            fs::write(path, b"{\"schema\":\"octet.seams.file-cache.v1\",\"truncated").expect("corrupt cache");
        }
        let recovered_out = execute_argv(&[
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--cache-dir",
            cache_str,
            "--output-format",
            "json",
            repo_str,
        ]);
        assert_eq!(cold_out.rendered, recovered_out.rendered, "corrupt cache must recover cleanly");

        // 4. Content change invalidates cache entry and updates diagnostics.
        write(
            &repo,
            "src/lib.rs",
            "pub struct Request { pub label: String }\npub fn clean(s: &str) -> bool { !s.is_empty() }\n",
        );
        let changed_report = json_report(&[
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--cache-dir",
            cache_str,
            "--output-format",
            "json",
            repo_str,
        ]);
        assert!(diagnostics_of(&changed_report).is_empty(), "{changed_report:#}");

        // 5. Symlink refusal: symlinked cache_dir fails closed.
        #[cfg(unix)]
        {
            let real_dir = temp.path().join("real-cache-target");
            fs::create_dir_all(&real_dir).expect("create real target");
            let symlink_dir = temp.path().join("symlink-cache");
            std::os::unix::fs::symlink(&real_dir, &symlink_dir).expect("create symlink");
            let err = execute(
                &parse_args(&["--cache-dir", symlink_dir.to_str().expect("utf8"), repo_str]),
                DEFAULT_LIMITS,
            )
            .expect_err("symlink cache dir must be refused");
            assert!(err.contains("symlink"), "{err}");

            // Symlinked cache entry also fails closed.
            let victim = temp.path().join("victim.json");
            fs::write(&victim, b"{}").expect("write victim");
            let target_entry = &cache_files[0];
            fs::remove_file(target_entry).expect("remove entry");
            std::os::unix::fs::symlink(&victim, target_entry).expect("symlink entry");
            write(&repo, "src/lib.rs", initial_source);
            let err = execute(
                &parse_args(&[
                    "--ban-raw-domain-validators",
                    "--ban-raw-domain-strings",
                    "--cache-dir",
                    cache_str,
                    repo_str,
                ]),
                DEFAULT_LIMITS,
            )
            .expect_err("symlink cache entry must be refused");
            assert!(err.contains("symlink"), "{err}");
        }
    }

    #[test]
    fn vein_seams_changed_only_scans_only_changed_files_and_keeps_diff_base_intact() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = temp.path().join("changed-only-repo");
        write(
            &repo,
            "src/untouched_a.rs",
            "pub struct UntouchedA { pub blake3_hex: String }\n",
        );
        write(
            &repo,
            "src/untouched_b.rs",
            "pub fn is_blake3_hex(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }\n",
        );
        write(&repo, "src/touched.rs", "pub fn clean() -> u32 { 1 }\n");

        let git = git_program().expect("git on PATH");
        run_git_command(&git, &repo, &["init", "-q"]).expect("git init");
        run_git_command(&git, &repo, &["config", "user.email", "test@example.com"]).expect("git email");
        run_git_command(&git, &repo, &["config", "user.name", "Test User"]).expect("git name");
        run_git_command(&git, &repo, &["add", "."]).expect("git add");
        run_git_command(&git, &repo, &["commit", "-q", "-m", "initial"]).expect("git commit");

        // Modify only `src/touched.rs`.
        write(
            &repo,
            "src/touched.rs",
            r#"pub struct TouchedPayload {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
        );

        let repo_str = repo.to_str().expect("utf8");
        let fast_report = json_report(&[
            "--diff-base",
            "HEAD",
            "--changed-only",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--output-format",
            "json",
            repo_str,
        ]);
        assert_eq!(fast_report["files_scanned"], 1, "{fast_report:#}");
        assert_eq!(fast_report["rule_counts"]["octet.seams.raw_domain_validator"], 1, "{fast_report:#}");
        assert_eq!(fast_report["rule_counts"]["octet.seams.raw_domain_string_field"], 1, "{fast_report:#}");
        assert!(
            diagnostics_of(&fast_report).iter().all(|d| d["path"] == "src/touched.rs"),
            "{fast_report:#}"
        );

        // Without `--changed-only`, `--diff-base HEAD` still scans all 3 files (preserving
        // cross-file clone detection against untouched files) and filters to the diff range.
        let full_report = json_report(&[
            "--diff-base",
            "HEAD",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--output-format",
            "json",
            repo_str,
        ]);
        assert_eq!(full_report["files_scanned"], 3, "{full_report:#}");
        assert_eq!(full_report["rule_counts"]["vein/exact-clone"], 1, "{full_report:#}");
        assert_eq!(full_report["rule_counts"]["octet.seams.raw_domain_validator"], 1, "{full_report:#}");
        assert_eq!(full_report["rule_counts"]["octet.seams.raw_domain_string_field"], 1, "{full_report:#}");
        assert!(
            diagnostics_of(&full_report).iter().all(|d| d["path"] == "src/touched.rs"),
            "{full_report:#}"
        );
    }
}
