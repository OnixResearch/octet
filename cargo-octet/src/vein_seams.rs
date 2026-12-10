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

use vein_core::Analyzer;
use vein_core::CrossRepoPolicy;
use vein_core::TestPolicy;
use vein_core::fleet_index::FleetLeafIndex;
use vein_core::octet_api::OctetSeamCheckConfig;
use vein_core::octet_api::OctetSeamDiagnostic;
use vein_core::octet_api::SeamSeverity;

use crate::cap_fs::RootEntryKind;
use crate::cap_fs::RootRelativePath;
use crate::cap_fs::SourceRoot;
use crate::cli::OutputFormat;
use crate::cli::SeamsArgs;

const SCHEMA_VERSION: &str = "octet-seams/v1";
const SEAMS_FOUND_EXIT: i32 = 1;
const MAX_TARGETS: usize = 64;
const RUST_SOURCE_SUFFIX: &str = ".rs";
/// Directory names never descended into; hidden entries are skipped separately.
const SKIPPED_DIRS: [&str; 4] = ["target", "vendor", "node_modules", "result"];
/// Prefix of Nix output links such as `result-bin`.
const SKIPPED_DIR_PREFIX: &str = "result-";
/// Directory names skipped unless `--include-tests` is given.
const TEST_DIRS: [&str; 4] = ["tests", "benches", "examples", "fixtures"];
const SKIP_OVERSIZE: &str = "exceeds the per-file byte limit";
const SKIP_NOT_UTF8: &str = "contents are not UTF-8";
const SKIP_NAME_NOT_UTF8: &str = "entry name is not UTF-8";

const DEFAULT_LIMITS: WalkLimits = WalkLimits {
    max_files: 20_000,
    max_file_bytes: 2 * 1024 * 1024,
    max_depth: 64,
};
/// Maximum allowed serialized `FleetLeafIndex` JSON file size (16 MiB).
const MAX_FLEET_INDEX_BYTES: u64 = 16 * 1024 * 1024;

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

#[derive(Debug, Default)]
struct Corpus {
    /// `(repo, path, source)` triples, sorted by repo then path.
    sources: Vec<(String, String, String)>,
    skipped: Vec<SkippedSource>,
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
    diagnostics: &'a [OctetSeamDiagnostic],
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
    let targets = resolve_targets(&args.paths)?;
    let mut corpus = Corpus::default();
    for (target, path) in targets.iter().zip(&args.paths) {
        let walker = Walker {
            root: SourceRoot::open_existing(path)?,
            repo: &target.repo,
            include_tests: args.include_tests,
            limits,
        };
        walker.collect(&mut corpus)?;
    }
    corpus.sources.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    corpus.skipped.sort_by(|left, right| (&left.repo, &left.path).cmp(&(&right.repo, &right.path)));
    let fleet_index = match &args.fleet_index {
        Some(path) if args.output_format == OutputFormat::Sarif => {
            return Err(
                "`--fleet-index` cannot be combined with `--output-format sarif`; use `human` or `json`".to_owned()
            );
        }
        Some(path) => Some(load_fleet_index(path)?),
        None => None,
    };
    let config = seam_config(args);
    match args.output_format {
        OutputFormat::Human => {
            let diagnostics = collect_diagnostics(&corpus.sources, fleet_index.as_ref(), &config);
            Ok(SeamsOutcome {
                rendered: render_human(&targets, &corpus, &config, &diagnostics),
                seams_found: !diagnostics.is_empty(),
            })
        }
        OutputFormat::Json => {
            let diagnostics = collect_diagnostics(&corpus.sources, fleet_index.as_ref(), &config);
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
            let report = analyzer.finish();
            let mut rendered = vein_core::sarif::render_sarif(&report)?;
            rendered.push('\n');
            Ok(SeamsOutcome {
                rendered,
                seams_found: !report.matches.is_empty() || !report.structural_type_clusters.is_empty(),
            })
        }
    }
}

fn collect_diagnostics(
    sources: &[(String, String, String)],
    fleet_index: Option<&FleetLeafIndex>,
    config: &OctetSeamCheckConfig,
) -> Vec<OctetSeamDiagnostic> {
    let mut diagnostics = vein_core::octet_api::check_sources_for_seams(sources, config);
    if let Some(index) = fleet_index {
        diagnostics.extend(vein_core::octet_api::check_sources_against_fleet_index(sources, index, config));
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
    limits: WalkLimits,
}

impl Walker<'_> {
    fn collect(&self, corpus: &mut Corpus) -> Result<(), String> {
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
                        self.read_source(corpus, &child, entry.len)?;
                    }
                    RootEntryKind::File | RootEntryKind::Symlink | RootEntryKind::Other => {}
                }
            }
        }
        Ok(())
    }

    fn read_source(&self, corpus: &mut Corpus, relative: &RootRelativePath, len: u64) -> Result<(), String> {
        if len > self.limits.max_file_bytes {
            self.skip(corpus, relative, SKIP_OVERSIZE);
            return Ok(());
        }
        if corpus.sources.len() >= self.limits.max_files {
            return Err(format!(
                "seams walk exceeds {} source files at `{}/{}`; narrow the target paths",
                self.limits.max_files,
                self.repo,
                relative.display()
            ));
        }
        let bytes = self.root.read_bounded(relative, self.limits.max_file_bytes)?;
        match String::from_utf8(bytes) {
            Ok(source) => corpus.sources.push((self.repo.to_owned(), relative.display(), source)),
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

fn rule_counts(diagnostics: &[OctetSeamDiagnostic]) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for diagnostic in diagnostics {
        *counts.entry(diagnostic.rule_id.as_str()).or_insert(0) += 1;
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
    diagnostics: &[OctetSeamDiagnostic],
) -> String {
    let mut out = String::new();
    for diagnostic in diagnostics {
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
        corpus.sources.len(),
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
    diagnostics: &[OctetSeamDiagnostic],
) -> Result<String, String> {
    let report = SeamsJsonReport {
        schema_version: SCHEMA_VERSION,
        cross_repo: config.analysis.cross_repo,
        test_policy: config.analysis.test_policy,
        min_fn_tokens: config.analysis.min_fn_tokens,
        targets,
        files_scanned: corpus.sources.len(),
        skipped: &corpus.skipped,
        rule_counts: rule_counts(diagnostics),
        diagnostics,
    };
    let mut rendered =
        serde_json::to_string_pretty(&report).map_err(|error| format!("serialize seams report: {error}"))?;
    rendered.push('\n');
    Ok(rendered)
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
}
