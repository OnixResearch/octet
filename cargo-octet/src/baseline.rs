use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::determinism;
use crate::determinism::RunMetadata;
use crate::output::Finding;

const BASELINE_SCHEMA_VERSION: u32 = 1;
pub const BASELINE_INDEX_FILE: &str = "index.json";
pub const WORKSPACE_SHARD_FILE: &str = "workspace.json";

// r[impl octet.runner_self_check.warning_budget]
// r[impl octet.runner_self_check.warning_budget.baseline]
// r[impl octet.runner_self_check.warning_budget.semantic_refresh]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BaselineEvaluation {
    pub baseline_hash: String,
    /// Whether `cargo check` succeeded, so every selected crate was checked.
    pub scan_complete: bool,
    pub accepted_total: usize,
    pub current_total: usize,
    pub accepted_current: usize,
    pub new_total: usize,
    /// `None` when the scan was incomplete: an accepted ID missing from a partial scan may come
    /// from a crate Cargo never checked, so it is unknown rather than stale.
    pub stale_total: Option<usize>,
    pub new_finding_ids: Vec<String>,
    pub stale_finding_ids: Option<Vec<String>>,
}

impl BaselineEvaluation {
    pub fn has_new_findings(&self) -> bool {
        self.new_total > 0
    }
}

/// One shard entry recorded in a crate-sharded baseline directory's `index.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineShardEntry {
    pub shard: String,
    pub finding_count: usize,
    pub baseline_hash: String,
}

/// Deterministic manifest (`index.json`) for a crate-sharded baseline directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineIndex {
    pub schema_version: u32,
    pub baseline_hash: String,
    pub shards: Vec<BaselineShardEntry>,
}

#[derive(Debug, Serialize)]
struct BaselineFile<'a> {
    schema_version: u32,
    finding_schema_version: u32,
    metadata: &'a RunMetadata,
    baseline_hash: String,
    findings: Vec<BaselineFinding<'a>>,
}

#[derive(Debug, Serialize)]
struct BaselineFinding<'a> {
    stable_id: &'a str,
    semantic_id: &'a str,
    identity_status: &'a str,
    lint: &'a str,
    group: &'a str,
    severity: &'a str,
    file: &'a str,
    line: u32,
    column: u32,
    message: &'a str,
    crate_name: &'a str,
}

#[derive(Debug, Deserialize)]
struct StoredBaselineFile {
    schema_version: u32,
    #[serde(default)]
    baseline_hash: Option<String>,
    findings: Vec<StoredBaselineFinding>,
}

#[derive(Debug, Deserialize)]
struct StoredBaselineFinding {
    stable_id: String,
}

fn to_baseline_finding(finding: &Finding) -> BaselineFinding<'_> {
    BaselineFinding {
        stable_id: &finding.stable_id,
        semantic_id: &finding.semantic_id,
        identity_status: &finding.identity_status,
        lint: &finding.lint,
        group: &finding.group,
        severity: &finding.severity,
        file: &finding.file,
        line: finding.line,
        column: finding.column,
        message: &finding.message,
        crate_name: &finding.crate_name,
    }
}

fn unique_findings_by_id(findings: &[Finding]) -> BTreeMap<&str, &Finding> {
    let mut unique = BTreeMap::<&str, &Finding>::new();
    for finding in findings {
        unique.entry(&finding.stable_id).or_insert(finding);
    }
    unique
}

fn render_baseline_file(findings: &[&Finding], metadata: &RunMetadata) -> Result<(String, String), String> {
    let hash = baseline_hash(findings.iter().map(|finding| finding.stable_id.as_str()));
    let baseline_findings = findings.iter().copied().map(to_baseline_finding).collect();

    let baseline = BaselineFile {
        schema_version: BASELINE_SCHEMA_VERSION,
        finding_schema_version: crate::output::finding_version(),
        metadata,
        baseline_hash: hash.clone(),
        findings: baseline_findings,
    };

    let mut rendered =
        serde_json::to_string_pretty(&baseline).map_err(|error| format!("serialize baseline: {error}"))?;
    rendered.push('\n');
    Ok((hash, rendered))
}

fn is_valid_shard_stem(stem: &str) -> bool {
    !stem.is_empty() && stem.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn is_valid_shard_file_name(name: &str) -> bool {
    if name == BASELINE_INDEX_FILE || name.contains('/') || name.contains('\\') || name.contains("..") {
        return false;
    }
    name.strip_suffix(".json").is_some_and(is_valid_shard_stem)
}

/// Deterministically maps a finding to its crate shard filename:
/// `crates/<crate>/...` -> `<crate>.json` (or `crate-index.json` if `<crate> == "index"`),
/// falling back to `workspace.json` for root/non-`crates/` paths.
#[must_use]
pub fn shard_file_name(finding: &Finding) -> String {
    let normalized = determinism::normalize_path_text(&finding.file);
    let trimmed = normalized.trim_start_matches("./");
    let mut segments = trimmed.split('/').filter(|segment| !segment.is_empty());
    if let (Some("crates"), Some(crate_dir), Some(_rest)) = (segments.next(), segments.next(), segments.next())
        && is_valid_shard_stem(crate_dir)
    {
        if crate_dir == "index" {
            return "crate-index.json".to_owned();
        }
        return format!("{crate_dir}.json");
    }
    WORKSPACE_SHARD_FILE.to_owned()
}

pub fn write_baseline(path: &Path, findings: &[Finding], metadata: &RunMetadata) -> Result<(), String> {
    let unique: Vec<&Finding> = unique_findings_by_id(findings).into_values().collect();
    let (_hash, rendered) = render_baseline_file(&unique, metadata)?;

    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }

    fs::write(path, rendered).map_err(|error| format!("write {}: {error}", path.display()))
}

/// Writes crate-sharded baseline files (`<crate>.json`, fallback `workspace.json`) plus a
/// deterministic `index.json` manifest into `dir`.
pub fn write_baseline_dir(dir: &Path, findings: &[Finding], metadata: &RunMetadata) -> Result<(), String> {
    if dir.exists() {
        if !dir.is_dir() {
            return Err(format!("baseline directory {} is not a directory", dir.display()));
        }
        let has_entries =
            fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?.next().is_some();
        if has_entries && !dir.join(BASELINE_INDEX_FILE).is_file() {
            return Err(format!(
                "refusing to write baseline directory {}: directory is not empty and is not an existing sharded \
                 baseline directory (missing `{BASELINE_INDEX_FILE}`)",
                dir.display()
            ));
        }
    } else {
        fs::create_dir_all(dir).map_err(|error| format!("create {}: {error}", dir.display()))?;
    }

    let unique = unique_findings_by_id(findings);
    let overall_hash = baseline_hash(unique.keys().copied());

    let mut shards: BTreeMap<String, Vec<&Finding>> = BTreeMap::new();
    for finding in unique.into_values() {
        shards.entry(shard_file_name(finding)).or_default().push(finding);
    }

    let mut index_entries = Vec::with_capacity(shards.len());
    let mut written_shards = BTreeSet::new();
    for (shard_name, shard_findings) in &shards {
        let (shard_hash, rendered) = render_baseline_file(shard_findings, metadata)?;
        let shard_path = dir.join(shard_name);
        fs::write(&shard_path, rendered).map_err(|error| format!("write {}: {error}", shard_path.display()))?;
        written_shards.insert(shard_name.clone());
        index_entries.push(BaselineShardEntry {
            shard: shard_name.clone(),
            finding_count: shard_findings.len(),
            baseline_hash: shard_hash,
        });
    }

    // Prune stale `.json` shard files left by a prior sharded baseline write.
    for entry in fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))? {
        let entry = entry.map_err(|error| format!("read entry in {}: {error}", dir.display()))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name != BASELINE_INDEX_FILE && name.ends_with(".json") && !written_shards.contains(name) {
            let stale_path = entry.path();
            if stale_path.is_file() {
                fs::remove_file(&stale_path)
                    .map_err(|error| format!("remove stale baseline shard {}: {error}", stale_path.display()))?;
            }
        }
    }

    let index = BaselineIndex {
        schema_version: BASELINE_SCHEMA_VERSION,
        baseline_hash: overall_hash,
        shards: index_entries,
    };
    let mut rendered_index =
        serde_json::to_string_pretty(&index).map_err(|error| format!("serialize baseline index: {error}"))?;
    rendered_index.push('\n');
    let index_path = dir.join(BASELINE_INDEX_FILE);
    fs::write(&index_path, rendered_index).map_err(|error| format!("write {}: {error}", index_path.display()))
}

/// Compares the current findings with the accepted baseline at `path`. `scan_complete` is false
/// when Cargo did not succeed; stale IDs are then withheld.
pub fn evaluate_baseline(path: &Path, findings: &[Finding], scan_complete: bool) -> Result<BaselineEvaluation, String> {
    let contents = fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let stored: StoredBaselineFile =
        serde_json::from_str(&contents).map_err(|error| format!("parse {}: {error}", path.display()))?;

    if stored.schema_version != BASELINE_SCHEMA_VERSION {
        return Err(format!(
            "unsupported baseline schema_version {}; expected {BASELINE_SCHEMA_VERSION}",
            stored.schema_version
        ));
    }

    let accepted_ids: BTreeSet<String> = stored.findings.into_iter().map(|finding| finding.stable_id).collect();
    Ok(evaluate_accepted_ids(&accepted_ids, findings, scan_complete))
}

/// Verifies integrity of a crate-sharded baseline directory (`index.json` + all shards) fail-closed
/// and compares current findings against the union of accepted `stable_id`s.
pub fn evaluate_baseline_dir(
    dir: &Path,
    findings: &[Finding],
    scan_complete: bool,
) -> Result<BaselineEvaluation, String> {
    if !dir.is_dir() {
        return Err(format!("baseline directory {} does not exist or is not a directory", dir.display()));
    }
    let index_path = dir.join(BASELINE_INDEX_FILE);
    let index_contents =
        fs::read_to_string(&index_path).map_err(|error| format!("read {}: {error}", index_path.display()))?;
    let index: BaselineIndex =
        serde_json::from_str(&index_contents).map_err(|error| format!("parse {}: {error}", index_path.display()))?;
    if index.schema_version != BASELINE_SCHEMA_VERSION {
        return Err(format!(
            "unsupported baseline index schema_version {} in {}; expected {BASELINE_SCHEMA_VERSION}",
            index.schema_version,
            index_path.display()
        ));
    }

    let mut declared_shards = BTreeSet::new();
    let mut previous_shard: Option<&str> = None;
    for entry in &index.shards {
        if !is_valid_shard_file_name(&entry.shard) {
            return Err(format!("invalid shard name `{}` in {}", entry.shard, index_path.display()));
        }
        if let Some(prev) = previous_shard
            && entry.shard.as_str() <= prev
        {
            return Err(format!(
                "baseline index {} shards must be strictly sorted and unique (`{}` after `{prev}`)",
                index_path.display(),
                entry.shard
            ));
        }
        previous_shard = Some(entry.shard.as_str());
        declared_shards.insert(entry.shard.clone());
    }

    let mut actual_files = BTreeSet::new();
    for entry in fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))? {
        let entry = entry.map_err(|error| format!("read entry in {}: {error}", dir.display()))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| format!("non-utf8 entry in baseline directory {}", dir.display()))?;
        if name == BASELINE_INDEX_FILE {
            continue;
        }
        if !entry.path().is_file() {
            return Err(format!("unexpected non-file entry `{name}` in baseline directory {}", dir.display()));
        }
        if !declared_shards.contains(&name) {
            return Err(format!(
                "unexpected extra shard `{name}` in baseline directory {} (not declared in `{BASELINE_INDEX_FILE}`)",
                dir.display()
            ));
        }
        actual_files.insert(name);
    }

    for declared in &declared_shards {
        if !actual_files.contains(declared) {
            return Err(format!("missing baseline shard `{declared}` declared in {}", index_path.display()));
        }
    }

    let mut accepted_ids = BTreeSet::new();
    for entry in &index.shards {
        let shard_path = dir.join(&entry.shard);
        let contents =
            fs::read_to_string(&shard_path).map_err(|error| format!("read {}: {error}", shard_path.display()))?;
        let stored: StoredBaselineFile =
            serde_json::from_str(&contents).map_err(|error| format!("parse {}: {error}", shard_path.display()))?;
        if stored.schema_version != BASELINE_SCHEMA_VERSION {
            return Err(format!(
                "unsupported baseline schema_version {} in {}; expected {BASELINE_SCHEMA_VERSION}",
                stored.schema_version,
                shard_path.display()
            ));
        }
        let raw_count = stored.findings.len();
        let shard_ids: BTreeSet<String> = stored.findings.into_iter().map(|finding| finding.stable_id).collect();
        if raw_count != entry.finding_count || shard_ids.len() != entry.finding_count {
            return Err(format!(
                "baseline shard {} finding count mismatch: index declares {}, found {} ({} unique)",
                shard_path.display(),
                entry.finding_count,
                raw_count,
                shard_ids.len()
            ));
        }
        let computed_shard_hash = baseline_hash(shard_ids.iter().map(String::as_str));
        if computed_shard_hash != entry.baseline_hash {
            return Err(format!(
                "baseline shard {} hash mismatch: index declares {}, computed {computed_shard_hash}",
                shard_path.display(),
                entry.baseline_hash
            ));
        }
        if stored.baseline_hash.as_deref() != Some(entry.baseline_hash.as_str()) {
            return Err(format!(
                "baseline shard {} internal baseline_hash {:?} does not match index {}",
                shard_path.display(),
                stored.baseline_hash,
                entry.baseline_hash
            ));
        }
        accepted_ids.extend(shard_ids);
    }

    let computed_overall_hash = baseline_hash(accepted_ids.iter().map(String::as_str));
    if computed_overall_hash != index.baseline_hash {
        return Err(format!(
            "baseline index {} overall baseline_hash mismatch: declared {}, computed {computed_overall_hash}",
            index_path.display(),
            index.baseline_hash
        ));
    }

    Ok(evaluate_accepted_ids(&accepted_ids, findings, scan_complete))
}

fn evaluate_accepted_ids(
    accepted_ids: &BTreeSet<String>,
    findings: &[Finding],
    scan_complete: bool,
) -> BaselineEvaluation {
    let current_ids: BTreeSet<String> = findings.iter().map(|finding| finding.stable_id.clone()).collect();

    let new_finding_ids: Vec<String> = current_ids.difference(accepted_ids).cloned().collect();
    let stale_finding_ids: Option<Vec<String>> =
        scan_complete.then(|| accepted_ids.difference(&current_ids).cloned().collect());
    let accepted_current = current_ids.intersection(accepted_ids).count();
    let baseline_hash = baseline_hash(accepted_ids.iter().map(String::as_str));

    BaselineEvaluation {
        baseline_hash,
        scan_complete,
        accepted_total: accepted_ids.len(),
        current_total: current_ids.len(),
        accepted_current,
        new_total: new_finding_ids.len(),
        stale_total: stale_finding_ids.as_ref().map(Vec::len),
        new_finding_ids,
        stale_finding_ids,
    }
}

fn baseline_hash<'a>(stable_ids: impl IntoIterator<Item = &'a str>) -> String {
    let mut ids: Vec<&str> = stable_ids.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    let payload = serde_json::json!({
        "schema_version": BASELINE_SCHEMA_VERSION,
        "stable_ids": ids,
    });
    determinism::full_hash(&payload.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::EvidenceTier;

    fn sample_metadata() -> RunMetadata {
        RunMetadata {
            tool_name: "cargo-octet",
            tool_version: "0.1.0",
            rustc_version: "rustc 1.96.0-nightly".to_owned(),
            toolchain: "nightly-2026-03-21".to_owned(),
            profile_name: "workspace-metadata".to_owned(),
            profile_hash: "b3:profile".to_owned(),
            config_hash: "b3:config".to_owned(),
        }
    }

    fn sample_finding(id: &str, lint: &str, file: &str, crate_name: &str) -> Finding {
        Finding {
            version: 2,
            index: "F1".to_owned(),
            stable_id: id.to_owned(),
            semantic_id: id.to_owned(),
            identity_status: "computed".to_owned(),
            normalized_snippet_hash: "b3:snippet".to_owned(),
            config_hash: "b3:config".to_owned(),
            cache_status: "disabled".to_owned(),
            lint: lint.to_owned(),
            group: "octet::safety".to_owned(),
            severity: "warning".to_owned(),
            file: file.to_owned(),
            line: 10,
            column: 4,
            message: format!("finding {id}"),
            suggestion: None,
            applicability: None,
            principle: "Safety".to_owned(),
            effect_family: "failure".to_owned(),
            evidence_tier: EvidenceTier::StaticLint,
            crate_name: crate_name.to_owned(),
        }
    }

    #[test]
    fn shard_file_name_partitions_crates_and_falls_back_to_workspace() {
        assert_eq!(
            shard_file_name(&sample_finding("b3:1", "no_unwrap", "crates/mneme-notes/src/lib.rs", "mneme_notes")),
            "mneme-notes.json"
        );
        assert_eq!(
            shard_file_name(&sample_finding("b3:2", "no_unwrap", "./crates/mneme-cli/tests/it.rs", "it")),
            "mneme-cli.json"
        );
        assert_eq!(
            shard_file_name(&sample_finding("b3:3", "no_unwrap", "crates/index/src/lib.rs", "index")),
            "crate-index.json"
        );
        assert_eq!(shard_file_name(&sample_finding("b3:4", "no_unwrap", "src/lib.rs", "root")), "workspace.json");
        assert_eq!(shard_file_name(&sample_finding("b3:5", "no_unwrap", "Cargo.toml", "unknown")), "workspace.json");
    }

    #[test]
    fn sharded_baseline_round_trips_with_monolithic_parity_and_prunes_stale_shards() {
        let temp = tempfile::tempdir().expect("tempdir");
        let mono_path = temp.path().join("octet-baseline.json");
        let dir_path = temp.path().join("baseline-dir");
        let meta = sample_metadata();

        let findings = vec![
            sample_finding("b3:alpha1", "no_unwrap", "crates/alpha/src/lib.rs", "alpha"),
            sample_finding("b3:alpha2", "magic_number", "crates/alpha/src/util.rs", "alpha"),
            sample_finding("b3:beta1", "no_unwrap", "crates/beta/src/main.rs", "beta"),
            sample_finding("b3:root1", "no_unwrap", "src/lib.rs", "root"),
        ];

        write_baseline(&mono_path, &findings, &meta).expect("write monolithic baseline");
        write_baseline_dir(&dir_path, &findings, &meta).expect("write sharded baseline");

        let index: BaselineIndex =
            serde_json::from_str(&fs::read_to_string(dir_path.join(BASELINE_INDEX_FILE)).expect("read index"))
                .expect("parse index");
        assert_eq!(index.schema_version, BASELINE_SCHEMA_VERSION);
        assert_eq!(index.shards.iter().map(|s| (s.shard.as_str(), s.finding_count)).collect::<Vec<_>>(), vec![
            ("alpha.json", 2),
            ("beta.json", 1),
            ("workspace.json", 1)
        ]);

        let mono_eval = evaluate_baseline(&mono_path, &findings, true).expect("evaluate monolithic");
        let dir_eval = evaluate_baseline_dir(&dir_path, &findings, true).expect("evaluate sharded");
        assert_eq!(dir_eval, mono_eval, "sharded baseline must have exact round-trip parity with monolithic");
        assert_eq!(dir_eval.new_total, 0);
        assert_eq!(dir_eval.stale_total, Some(0));

        // New finding detected identically.
        let mut with_new = findings.clone();
        with_new.push(sample_finding("b3:gamma1", "no_unwrap", "crates/gamma/src/lib.rs", "gamma"));
        assert_eq!(
            evaluate_baseline_dir(&dir_path, &with_new, true).expect("evaluate sharded with new"),
            evaluate_baseline(&mono_path, &with_new, true).expect("evaluate monolithic with new")
        );

        // Re-writing after beta drops to 0 findings removes stale beta.json so re-checking passes.
        let reduced = vec![findings[0].clone(), findings[3].clone()];
        write_baseline_dir(&dir_path, &reduced, &meta).expect("rewrite sharded baseline");
        assert!(!dir_path.join("beta.json").exists(), "stale shard must be pruned on rewrite");
        let reduced_eval = evaluate_baseline_dir(&dir_path, &reduced, true).expect("evaluate rewritten sharded dir");
        assert_eq!(reduced_eval.accepted_total, 2);
        assert_eq!(reduced_eval.new_total, 0);
    }

    #[test]
    fn sharded_baseline_fails_closed_on_missing_tampered_or_extra_shards() {
        let meta = sample_metadata();
        let findings = vec![
            sample_finding("b3:alpha1", "no_unwrap", "crates/alpha/src/lib.rs", "alpha"),
            sample_finding("b3:beta1", "no_unwrap", "crates/beta/src/lib.rs", "beta"),
        ];

        // 1. Missing shard.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let dir = temp.path().join("baseline");
            write_baseline_dir(&dir, &findings, &meta).expect("write");
            fs::remove_file(dir.join("beta.json")).expect("delete shard");
            let err = evaluate_baseline_dir(&dir, &findings, true).expect_err("missing shard must fail");
            assert!(err.contains("missing baseline shard"), "{err}");
        }

        // 2. Extra unexpected shard.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let dir = temp.path().join("baseline");
            write_baseline_dir(&dir, &findings, &meta).expect("write");
            fs::write(dir.join("rogue.json"), "{}\n").expect("write extra shard");
            let err = evaluate_baseline_dir(&dir, &findings, true).expect_err("extra shard must fail");
            assert!(err.contains("unexpected extra shard"), "{err}");
        }

        // 3. Tampered stable_id inside shard.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let dir = temp.path().join("baseline");
            write_baseline_dir(&dir, &findings, &meta).expect("write");
            let alpha_path = dir.join("alpha.json");
            let tampered = fs::read_to_string(&alpha_path).expect("read alpha").replace("b3:alpha1", "b3:tampered");
            fs::write(&alpha_path, tampered).expect("write tampered alpha");
            let err = evaluate_baseline_dir(&dir, &findings, true).expect_err("tampered shard must fail");
            assert!(err.contains("hash mismatch"), "{err}");
        }

        // 4. Tampered overall hash in index.json.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let dir = temp.path().join("baseline");
            write_baseline_dir(&dir, &findings, &meta).expect("write");
            let index_path = dir.join(BASELINE_INDEX_FILE);
            let mut index: BaselineIndex =
                serde_json::from_str(&fs::read_to_string(&index_path).expect("read index")).expect("parse");
            index.baseline_hash = "b3:deadbeef".to_owned();
            fs::write(&index_path, serde_json::to_string_pretty(&index).expect("serialize")).expect("write");
            let err = evaluate_baseline_dir(&dir, &findings, true).expect_err("tampered index hash must fail");
            assert!(err.contains("overall baseline_hash mismatch"), "{err}");
        }

        // 5. Foreign non-empty directory refuses write.
        {
            let temp = tempfile::tempdir().expect("tempdir");
            let dir = temp.path().join("foreign");
            fs::create_dir_all(&dir).expect("mkdir");
            fs::write(dir.join("notes.txt"), "keep\n").expect("write note");
            let err = write_baseline_dir(&dir, &findings, &meta).expect_err("foreign dir must refuse write");
            assert!(err.contains("refusing to write baseline directory"), "{err}");
        }
    }
}
