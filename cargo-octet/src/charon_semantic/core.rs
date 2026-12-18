use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde_json::Value;

const EXPECTED_PROVIDER_PACKAGE: &str = "octet-aeneas-lean-provider-closure";
const EXPECTED_PROVIDER_PROFILE: &str = "octet-aeneas-lean-0.1.0-bc2eb6f";
const EXPECTED_COMPATIBILITY_MATRIX: &str = "octet-aeneas-lean-compatibility-0.1.0-bc2eb6f-cb50ff16";
const EXPECTED_EXECUTABLE_ENV: &str = "OCTET_AENEAS_CHARON";
const EXPECTED_SANDBOX_ENV: &str = "OCTET_AENEAS_NETWORK_SANDBOX";
const EXPECTED_SERIALIZATION_FORMAT: &str = "llbc-json-v1";
const EXPECTED_VERIFICATION_ROLE: &str = "recorded_only";
const BLAKE3_PREFIX: &str = "b3:";
const EXPECTED_FACT_KINDS: [&str; 10] = [
    "selected-item",
    "source-span",
    "local-call",
    "item-dependency",
    "trait-resolution",
    "control-flow-shape",
    "call-cycle",
    "opacity",
    "unsupported-marker",
    "target-metadata",
];
const EXPECTED_EFFECT_CANDIDATES: [&str; 4] = ["panic", "drop", "unsafe-boundary", "unknown-call"];
const REQUIRED_ARTIFACT_ROLES: [&str; 5] = [
    "raw-charon-snapshot",
    "normalized-semantic-projection",
    "bounded-semantic-analysis",
    "source-token-comparison",
    "recorded-only-receipt",
];
const REQUIRED_NON_CLAIM_MARKERS: [&str; 6] = [
    "Charon or rustc correctness",
    "complete Rust support",
    "effect absence",
    "formal-proof",
    "mechanized-llbc or charon-rudra",
    "Valence or Kamacite",
];
const KNOWN_STATEMENT_KINDS: [&str; 12] = [
    "StorageLive",
    "StorageDead",
    "Assign",
    "Return",
    "Call",
    "Drop",
    "Assert",
    "Nop",
    "Break",
    "Continue",
    "Switch",
    "Loop",
];

#[derive(Debug)]
pub(crate) struct CoreOutput {
    pub(crate) projection: super::model::SemanticProjection,
    pub(crate) analysis: super::model::SemanticAnalysis,
    pub(crate) source_identity: String,
    pub(crate) findings: Vec<super::model::SemanticFinding>,
}

#[derive(Clone, Debug)]
struct RawFunction {
    run_local_id: u64,
    qualified_name: String,
    source_file: String,
    begin_line: u64,
    end_line: u64,
    opacity: String,
    control_flow: String,
    statement_count: u64,
    body: Option<Value>,
    signature: Value,
    local_calls: Vec<u64>,
    trait_impl_calls: Vec<u64>,
    unresolved_calls: Vec<&'static str>,
    unknown_statement_kinds: Vec<String>,
}

pub(crate) fn parse_profile(text: &str) -> Result<super::model::CharonSemanticProfile, String> {
    serde_json::from_str(text).map_err(|error| format!("parse Charon semantic profile: {error}"))
}

pub(crate) fn validate_profile(profile: &super::model::CharonSemanticProfile) -> Vec<String> {
    let mut diagnostics = validate_provider_and_bounds(profile);
    require_equal(&mut diagnostics, "schema_version", &profile.schema_version, super::model::PROFILE_SCHEMA);
    require_equal(&mut diagnostics, "profile_id", &profile.profile_id, super::model::PROFILE_ID);
    validate_profile_selection(profile, &mut diagnostics);
    validate_profile_extraction(profile, &mut diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}

pub(crate) fn validate_provider_and_bounds(profile: &super::model::CharonSemanticProfile) -> Vec<String> {
    let mut diagnostics = Vec::new();
    require_equal(&mut diagnostics, "provider.package", &profile.provider.package, EXPECTED_PROVIDER_PACKAGE);
    require_equal(&mut diagnostics, "provider.profile_id", &profile.provider.profile_id, EXPECTED_PROVIDER_PROFILE);
    require_equal(
        &mut diagnostics,
        "provider.profile_blake3",
        &format!("{BLAKE3_PREFIX}{}", profile.provider.profile_blake3),
        super::model::EXPECTED_PROVIDER_PROFILE_IDENTITY,
    );
    require_equal(
        &mut diagnostics,
        "provider.compatibility_matrix_id",
        &profile.provider.compatibility_matrix_id,
        EXPECTED_COMPATIBILITY_MATRIX,
    );
    require_equal(
        &mut diagnostics,
        "provider.compatibility_matrix_blake3",
        &format!("{BLAKE3_PREFIX}{}", profile.provider.compatibility_matrix_blake3),
        super::model::EXPECTED_COMPATIBILITY_IDENTITY,
    );
    require_equal(
        &mut diagnostics,
        "provider.charon_revision",
        &profile.provider.charon_revision,
        super::model::EXPECTED_CHARON_REVISION,
    );
    require_equal(
        &mut diagnostics,
        "provider.executable_env",
        &profile.provider.executable_env,
        EXPECTED_EXECUTABLE_ENV,
    );
    require_equal(
        &mut diagnostics,
        "provider.network_sandbox_env",
        &profile.provider.network_sandbox_env,
        EXPECTED_SANDBOX_ENV,
    );
    validate_exact_vocabulary(&mut diagnostics, "fact_vocabulary", &profile.fact_vocabulary, &EXPECTED_FACT_KINDS);
    validate_exact_vocabulary(
        &mut diagnostics,
        "effect_candidate_vocabulary",
        &profile.effect_candidate_vocabulary,
        &EXPECTED_EFFECT_CANDIDATES,
    );
    validate_positive_limits(profile, &mut diagnostics);
    validate_exact_vocabulary(&mut diagnostics, "artifact_roles", &profile.artifact_roles, &REQUIRED_ARTIFACT_ROLES);
    validate_references(profile, &mut diagnostics);
    require_equal(&mut diagnostics, "verification_role", &profile.verification_role, EXPECTED_VERIFICATION_ROLE);
    for marker in REQUIRED_NON_CLAIM_MARKERS {
        if !profile.non_claims.iter().any(|non_claim| non_claim.contains(marker)) {
            diagnostics.push(format!("profile non-claims are missing required boundary marker `{marker}`"));
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}

fn validate_profile_selection(profile: &super::model::CharonSemanticProfile, diagnostics: &mut Vec<String>) {
    if profile.source.root.trim().is_empty() || profile.source.crate_name.trim().is_empty() {
        diagnostics.push("profile source root and crate name must be non-empty".to_owned());
    }
    if profile.source.broad_selection_allowed {
        diagnostics.push("profile must reject broad source or item selection".to_owned());
    }
    if profile.source.selected_items.is_empty() {
        diagnostics.push("profile must select at least one exact item".to_owned());
    }
    let mut names = BTreeSet::new();
    for item in &profile.source.selected_items {
        if !names.insert(item.qualified_name.clone()) {
            diagnostics.push(format!("profile contains duplicate selected item `{}`", item.qualified_name));
        }
        if item.kind != "function" {
            diagnostics
                .push(format!("profile selected item `{}` has unsupported kind `{}`", item.qualified_name, item.kind));
        }
        if item.begin_line == 0 || item.end_line < item.begin_line {
            diagnostics.push(format!("profile selected item `{}` has an invalid source span", item.qualified_name));
        }
        if !super::is_b3_identity(&item.source_identity) {
            diagnostics
                .push(format!("profile selected item `{}` has a malformed source identity", item.qualified_name));
        }
    }
}

fn validate_profile_extraction(profile: &super::model::CharonSemanticProfile, diagnostics: &mut Vec<String>) {
    let expected_argv = [
        "charon",
        "cargo",
        "--preset",
        "aeneas",
        "--dest-file",
        "snapshot.llbc",
        "--start-from",
        "real_fixture::safe_add",
    ];
    if profile.extraction.command_argv.iter().map(String::as_str).collect::<Vec<_>>() != expected_argv {
        diagnostics.push("profile extraction argv must exactly reuse the reviewed Charon cargo preset".to_owned());
    }
    if profile.extraction.has_errors {
        diagnostics.push("profile must reject errorful Charon extraction".to_owned());
    }
    if profile.extraction.skip_borrowck || !profile.extraction.borrow_check_preserved {
        diagnostics.push("profile must preserve Charon borrow checking".to_owned());
    }
    if profile.extraction.preset != "Aeneas" {
        diagnostics.push("profile extraction preset must be `Aeneas`".to_owned());
    }
    if profile.extraction.serialization_format != EXPECTED_SERIALIZATION_FORMAT {
        diagnostics.push(format!("profile serialization format must be `{EXPECTED_SERIALIZATION_FORMAT}`"));
    }
    let expected_environment = ["PATH", "CHARON_TOOLCHAIN_IS_IN_PATH", "LD_LIBRARY_PATH", "HOME"];
    if profile.extraction.environment_allowlist.iter().map(String::as_str).collect::<Vec<_>>() != expected_environment {
        diagnostics.push("profile extraction environment allowlist drifted".to_owned());
    }
}

fn validate_positive_limits(profile: &super::model::CharonSemanticProfile, diagnostics: &mut Vec<String>) {
    if profile.limits.timeout_ms == 0
        || profile.limits.stdout_max_bytes == 0
        || profile.limits.stderr_max_bytes == 0
        || profile.limits.snapshot_max_bytes == 0
        || profile.limits.item_max_count == 0
        || profile.limits.edge_max_count == 0
    {
        diagnostics.push("profile limits must all be positive".to_owned());
    }
}

fn validate_references(profile: &super::model::CharonSemanticProfile, diagnostics: &mut Vec<String>) {
    let references = profile
        .references
        .iter()
        .map(|reference| (reference.repository.as_str(), reference))
        .collect::<BTreeMap<_, _>>();
    validate_reference(
        &references,
        "https://github.com/AeneasVerif/mechanized-llbc",
        super::model::EXPECTED_MECHANIZED_LLBC_REVISION,
        "README.md:Mechanized LLBC",
        diagnostics,
    );
    validate_reference(
        &references,
        "https://github.com/AeneasVerif/charon-rudra",
        super::model::EXPECTED_CHARON_RUDRA_REVISION,
        "src/main.rs:crate::rudra::lib::analyze",
        diagnostics,
    );
}

fn validate_reference(
    references: &BTreeMap<&str, &super::model::ReferenceMetadata>,
    repository: &str,
    revision: &str,
    sentinel: &str,
    diagnostics: &mut Vec<String>,
) {
    let Some(reference) = references.get(repository) else {
        diagnostics.push(format!("profile is missing recorded-only reference `{repository}`"));
        return;
    };
    if reference.revision != revision
        || reference.license != "Apache-2.0"
        || reference.source_sentinel != sentinel
        || reference.r#use.trim().is_empty()
        || !reference.recorded_only
    {
        diagnostics.push(format!("profile reference `{repository}` has stale or promoted metadata"));
    }
}

fn validate_exact_vocabulary(diagnostics: &mut Vec<String>, field: &str, observed: &[String], expected: &[&str]) {
    let observed = observed.iter().map(String::as_str).collect::<BTreeSet<_>>();
    let expected = expected.iter().copied().collect::<BTreeSet<_>>();
    if observed != expected {
        diagnostics.push(format!("profile `{field}` does not match the closed reviewed vocabulary"));
    }
}

fn require_equal(diagnostics: &mut Vec<String>, field: &str, observed: &str, expected: &str) {
    if observed != expected {
        diagnostics.push(format!("profile `{field}` must be `{expected}`, observed `{observed}`"));
    }
}

pub(crate) fn adapt_workspace_profile(
    profile: &super::consumer::WorkspaceProfile,
    command_argv: Vec<String>,
) -> super::model::CharonSemanticProfile {
    let s = &profile.source;
    let e = &profile.extraction;
    super::model::CharonSemanticProfile {
        schema_version: super::model::PROFILE_SCHEMA.to_owned(),
        profile_id: profile.profile_id.clone(),
        provider: profile.provider.clone(),
        source: super::model::SourceSelection {
            root: s.root.clone(),
            crate_name: s.crate_name.clone(),
            selected_items: s.selected_roots.clone(),
            broad_selection_allowed: s.broad_selection_allowed,
        },
        extraction: super::model::ExtractionContract {
            command_argv,
            preset: e.preset.clone(),
            has_errors: e.has_errors,
            skip_borrowck: e.skip_borrowck,
            borrow_check_preserved: e.borrow_check_preserved,
            target_triple: e.target_triple.clone(),
            pointer_width_bytes: e.pointer_width_bytes,
            endianness: e.endianness.clone(),
            serialization_format: e.serialization_format.clone(),
            environment_allowlist: e.environment_allowlist.clone(),
        },
        fact_vocabulary: profile.fact_vocabulary.clone(),
        effect_candidate_vocabulary: profile.effect_candidate_vocabulary.clone(),
        limits: profile.limits.clone(),
        artifact_roles: profile.artifact_roles.clone(),
        references: profile.references.clone(),
        verification_role: profile.verification_role.clone(),
        non_claims: profile.non_claims.clone(),
    }
}

pub(crate) fn analyze_snapshot(
    profile: &super::model::CharonSemanticProfile,
    snapshot_text: &str,
) -> Result<CoreOutput, Vec<String>> {
    analyze_inner(profile, None, snapshot_text)
}

pub(crate) fn analyze_workspace_snapshot(
    validated: &super::consumer::ValidatedWorkspace,
    snapshot_text: &str,
) -> Result<CoreOutput, Vec<String>> {
    analyze_inner(&validated.profile, Some(validated), snapshot_text)
}

fn analyze_inner(
    profile: &super::model::CharonSemanticProfile,
    workspace: Option<&super::consumer::ValidatedWorkspace>,
    snapshot_text: &str,
) -> Result<CoreOutput, Vec<String>> {
    let mut diagnostics = if workspace.is_some() {
        Vec::new()
    } else {
        validate_profile(profile)
    };
    if snapshot_text.len() > profile.limits.snapshot_max_bytes {
        diagnostics.push(format!(
            "Charon snapshot exceeds configured byte limit: {} > {}",
            snapshot_text.len(),
            profile.limits.snapshot_max_bytes
        ));
    }
    let snapshot = match serde_json::from_str::<Value>(snapshot_text) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            diagnostics.push(format!("parse Charon snapshot: {error}"));
            return Err(sorted(diagnostics));
        }
    };
    let Some(translated) = snapshot.get("translated") else {
        diagnostics.push("Charon snapshot is missing `translated`".to_owned());
        return Err(sorted(diagnostics));
    };
    validate_extraction_observation(profile, &snapshot, translated, &mut diagnostics);
    let sources = project_sources(translated, &mut diagnostics);
    let source_identity = validate_selected_sources(profile, workspace, &sources, translated, &mut diagnostics);
    let foreign_ids = collect_foreign_fun_ids(translated);
    let raw_functions = project_raw_functions(translated, &sources, &mut diagnostics);
    let root_names = validate_selected_or_reachable(profile, workspace, translated, &raw_functions, &mut diagnostics);
    if raw_functions.len() > profile.limits.item_max_count {
        diagnostics.push(format!(
            "Charon item count exceeds configured limit: {} > {}",
            raw_functions.len(),
            profile.limits.item_max_count
        ));
    }
    let trait_methods = local_trait_impl_methods(translated);
    let (mut items, mut edges, mut unknowns, candidates) =
        normalize_functions(&raw_functions, &foreign_ids, &trait_methods, &mut diagnostics);
    if let Some(roots) = root_names.as_ref() {
        for item in &mut items {
            let role = if roots.contains(&item.qualified_name) {
                "requested_root"
            } else {
                "local_dependency"
            };
            item.selection_role = Some(role.to_owned());
        }
    }
    let trait_rows = project_trait_rows(translated, &raw_functions, &mut unknowns, &mut diagnostics);
    edges.sort();
    edges.dedup();
    if edges.len() > profile.limits.edge_max_count {
        diagnostics.push(format!(
            "Charon edge count exceeds configured limit: {} > {}",
            edges.len(),
            profile.limits.edge_max_count
        ));
    }
    validate_candidate_vocabulary(profile, &candidates, &mut diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let Some(target) = target_metadata(profile, translated) else {
        return Err(vec!["validated target metadata must be present".to_owned()]);
    };
    let charon_version = snapshot.get("charon_version").and_then(Value::as_str).unwrap_or("unknown").to_owned();
    let analyzed = AnalyzedFacts {
        sources,
        items,
        edges,
        trait_rows,
        unknowns,
        candidates,
        source_identity,
        target,
        charon_version,
    };
    Ok(build_core_output(profile, analyzed))
}

struct AnalyzedFacts {
    sources: Vec<super::model::SourceIdentity>,
    items: Vec<super::model::SemanticItem>,
    edges: Vec<super::model::SemanticEdge>,
    trait_rows: Vec<super::model::TraitResolutionRow>,
    unknowns: Vec<super::model::UnknownFact>,
    candidates: Vec<super::model::EffectCandidate>,
    source_identity: String,
    target: super::model::TargetMetadata,
    charon_version: String,
}

fn build_core_output(profile: &super::model::CharonSemanticProfile, mut facts: AnalyzedFacts) -> CoreOutput {
    facts.candidates.sort();
    facts.candidates.dedup();
    facts.unknowns.sort();
    facts.unknowns.dedup();
    let cycles = call_cycles(&facts.items, &facts.edges);
    let status = if facts.unknowns.is_empty() {
        "recorded"
    } else {
        "unknown"
    };
    let analysis = super::model::SemanticAnalysis {
        schema_version: super::model::ANALYSIS_SCHEMA.to_owned(),
        status: status.to_owned(),
        item_count: u64::try_from(facts.items.len()).unwrap_or(u64::MAX),
        edge_count: u64::try_from(facts.edges.len()).unwrap_or(u64::MAX),
        cycle_count: u64::try_from(cycles.len()).unwrap_or(u64::MAX),
        cycles,
        effect_candidates: facts.candidates.clone(),
        unknowns: facts.unknowns.clone(),
    };
    let mut findings = findings_for_analysis(&facts.candidates, &facts.unknowns, &analysis.cycles);
    findings.sort_by(|left, right| {
        (&left.family, &left.message, &left.file, left.line).cmp(&(
            &right.family,
            &right.message,
            &right.file,
            right.line,
        ))
    });
    let projection = super::model::SemanticProjection {
        schema_version: super::model::PROJECTION_SCHEMA.to_owned(),
        crate_name: profile.source.crate_name.clone(),
        charon_version: facts.charon_version,
        target: facts.target,
        sources: facts.sources,
        items: facts.items,
        edges: facts.edges,
        trait_rows: facts.trait_rows,
    };
    CoreOutput {
        projection,
        analysis,
        source_identity: facts.source_identity,
        findings,
    }
}

fn validate_extraction_observation(
    profile: &super::model::CharonSemanticProfile,
    snapshot: &Value,
    translated: &Value,
    diagnostics: &mut Vec<String>,
) {
    if snapshot.get("has_errors").and_then(Value::as_bool) != Some(false) {
        diagnostics.push("Charon snapshot is partial or errorful".to_owned());
    }
    if translated.pointer("/options/skip_borrowck").and_then(Value::as_bool) != Some(false) {
        diagnostics.push("Charon snapshot skipped borrow checking".to_owned());
    }
    if translated.pointer("/options/preset").and_then(Value::as_str) != Some(profile.extraction.preset.as_str()) {
        diagnostics.push("Charon snapshot preset does not match the profile".to_owned());
    }
    if translated.pointer("/options/start_from_pub").and_then(Value::as_bool) == Some(true) {
        diagnostics.push("Charon snapshot used broad public-item selection".to_owned());
    }
    if translated.get("crate_name").and_then(Value::as_str) != Some(profile.source.crate_name.as_str()) {
        diagnostics.push("Charon snapshot crate name does not match the profile".to_owned());
    }
    if target_metadata(profile, translated).is_none() {
        diagnostics.push("Charon snapshot target metadata does not match the profile".to_owned());
    }
}

fn target_metadata(
    profile: &super::model::CharonSemanticProfile,
    translated: &Value,
) -> Option<super::model::TargetMetadata> {
    let targets = translated.get("target_information")?.as_array()?;
    let row = targets
        .iter()
        .find(|row| row.get("key").and_then(Value::as_str) == Some(&profile.extraction.target_triple))?;
    let pointer_width_bytes = row.pointer("/value/target_pointer_size")?.as_u64()?;
    let little_endian = row.pointer("/value/is_little_endian")?.as_bool()?;
    let endianness = if little_endian { "little" } else { "big" };
    if pointer_width_bytes != profile.extraction.pointer_width_bytes || endianness != profile.extraction.endianness {
        return None;
    }
    Some(super::model::TargetMetadata {
        triple: profile.extraction.target_triple.clone(),
        pointer_width_bytes,
        endianness: endianness.to_owned(),
    })
}

fn project_sources(translated: &Value, diagnostics: &mut Vec<String>) -> Vec<super::model::SourceIdentity> {
    let Some(files) = translated.get("files").and_then(Value::as_array) else {
        diagnostics.push("Charon snapshot is missing files".to_owned());
        return Vec::new();
    };
    let mut sources = files
        .iter()
        .filter_map(|file| {
            let path = file.pointer("/name/Local").and_then(Value::as_str)?;
            let contents = file.get("contents").and_then(Value::as_str)?;
            Some(super::model::SourceIdentity {
                path: path.to_owned(),
                identity: super::prefixed_identity(contents.as_bytes()),
            })
        })
        .collect::<Vec<_>>();
    let mut paths = BTreeSet::new();
    for source in &sources {
        if !paths.insert(source.path.as_str()) {
            diagnostics.push(format!("Charon snapshot contains duplicate source path `{}`", source.path));
        }
    }
    sources.sort_by(|left, right| left.path.cmp(&right.path));
    sources
}

fn validate_selected_sources(
    profile: &super::model::CharonSemanticProfile,
    workspace: Option<&super::consumer::ValidatedWorkspace>,
    sources: &[super::model::SourceIdentity],
    translated: &Value,
    diagnostics: &mut Vec<String>,
) -> String {
    let source_map = sources
        .iter()
        .map(|source| (source.path.as_str(), source.identity.as_str()))
        .collect::<BTreeMap<_, _>>();
    if let Some(workspace) = workspace {
        for file in &workspace.source_files {
            if source_map.get(file.path.as_str()).copied() != Some(file.identity.as_str()) {
                diagnostics.push(format!("selected source identity mismatch for `{}`", file.path));
            }
        }
    }
    for item in &profile.source.selected_items {
        if source_map.get(item.source_file.as_str()).copied() != Some(item.source_identity.as_str()) {
            diagnostics.push(format!("selected source identity mismatch for `{}`", item.source_file));
        }
        validate_profile_span_against_source(item, translated, diagnostics);
    }
    if let Some(workspace) = workspace {
        aggregate_source_identity(&workspace.source_files)
    } else {
        profile.source.selected_items.first().map_or_else(String::new, |item| item.source_identity.clone())
    }
}

fn aggregate_source_identity(source_files: &[super::consumer::FileDigest]) -> String {
    let mut sorted = source_files.to_vec();
    sorted.sort_by(|left, right| left.path.cmp(&right.path));
    let mut buffer = String::new();
    for entry in sorted {
        buffer.push_str(&entry.path);
        buffer.push('\0');
        buffer.push_str(&entry.identity);
        buffer.push('\n');
    }
    super::prefixed_identity(buffer.as_bytes())
}

fn validate_profile_span_against_source(
    item: &super::model::SelectedItem,
    translated: &Value,
    diagnostics: &mut Vec<String>,
) {
    let contents = translated
        .get("files")
        .and_then(Value::as_array)
        .and_then(|files| {
            files
                .iter()
                .find(|file| file.pointer("/name/Local").and_then(Value::as_str) == Some(&item.source_file))
        })
        .and_then(|file| file.get("contents"))
        .and_then(Value::as_str);
    let Some(contents) = contents else {
        return;
    };
    let line_count = u64::try_from(contents.lines().count()).unwrap_or(u64::MAX);
    if item.begin_line == 0 || item.end_line < item.begin_line || item.end_line > line_count {
        diagnostics.push(format!("profile source span for `{}` is stale", item.qualified_name));
    }
}

fn project_raw_functions(
    translated: &Value,
    sources: &[super::model::SourceIdentity],
    diagnostics: &mut Vec<String>,
) -> Vec<RawFunction> {
    let Some(functions) = translated.get("fun_decls").and_then(Value::as_array) else {
        diagnostics.push("Charon snapshot is missing function declarations".to_owned());
        return Vec::new();
    };
    let file_names = file_name_map(translated);
    let source_paths = sources.iter().map(|source| source.path.as_str()).collect::<BTreeSet<_>>();
    let mut projected = Vec::new();
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for function in functions.iter().filter(|function| !function.is_null()) {
        if function.pointer("/item_meta/is_local").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let Some(run_local_id) = function.get("def_id").and_then(Value::as_u64) else {
            diagnostics.push("local Charon function is missing def_id".to_owned());
            continue;
        };
        let qualified_name = qualified_name(function.pointer("/item_meta/name").and_then(Value::as_array));
        let span = function.pointer("/item_meta/span/data");
        let file_id = span.and_then(|span| span.get("file_id")).and_then(Value::as_u64);
        let source_file = file_id.and_then(|id| file_names.get(&id)).cloned().unwrap_or_default();
        let begin_line = span.and_then(|span| span.pointer("/beg/line")).and_then(Value::as_u64).unwrap_or_default();
        let end_line = span.and_then(|span| span.pointer("/end/line")).and_then(Value::as_u64).unwrap_or_default();
        let opacity = function.pointer("/item_meta/opacity").and_then(Value::as_str).unwrap_or("Unknown").to_owned();
        let body = function.get("body").filter(|body| !body.is_null()).cloned();
        let control_flow = body.as_ref().map_or("unsupported", |body| {
            if body.get("Structured").is_some() {
                "structured"
            } else if body.get("Unstructured").is_some() {
                "unstructured"
            } else {
                "unknown"
            }
        });
        let statement_count = body.as_ref().map_or(0, statement_count);
        let mut local_calls = Vec::new();
        let mut trait_impl_calls = Vec::new();
        let mut unresolved_calls = Vec::new();
        if let Some(body) = &body {
            collect_calls(body, &mut local_calls, &mut trait_impl_calls, &mut unresolved_calls);
        }
        local_calls.sort_unstable();
        local_calls.dedup();
        trait_impl_calls.sort_unstable();
        trait_impl_calls.dedup();
        unresolved_calls.sort_unstable();
        unresolved_calls.dedup();
        let mut unknown_statement_kinds = Vec::new();
        if let Some(body) = &body {
            collect_unknown_statement_kinds(body, &mut unknown_statement_kinds);
        }
        unknown_statement_kinds.sort();
        unknown_statement_kinds.dedup();
        if !ids.insert(run_local_id) {
            diagnostics.push(format!("duplicate local Charon function def_id `{run_local_id}`"));
        }
        if !names.insert(qualified_name.clone()) {
            diagnostics.push(format!("duplicate local Charon function name `{qualified_name}`"));
        }
        if qualified_name.is_empty()
            || !source_paths.contains(source_file.as_str())
            || begin_line == 0
            || end_line < begin_line
        {
            diagnostics.push(format!("local Charon function `{qualified_name}` has stale name or source span"));
        }
        projected.push(RawFunction {
            run_local_id,
            qualified_name,
            source_file,
            begin_line,
            end_line,
            opacity,
            control_flow: control_flow.to_owned(),
            statement_count,
            body,
            signature: function.get("signature").cloned().unwrap_or(Value::Null),
            local_calls,
            trait_impl_calls,
            unresolved_calls,
            unknown_statement_kinds,
        });
    }
    projected.sort_by(|left, right| left.qualified_name.cmp(&right.qualified_name));
    projected
}

fn file_name_map(translated: &Value) -> BTreeMap<u64, String> {
    translated
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let id = file.get("id")?.as_u64()?;
            let path = file.pointer("/name/Local")?.as_str()?;
            Some((id, path.to_owned()))
        })
        .collect()
}

fn qualified_name(segments: Option<&Vec<Value>>) -> String {
    segments
        .into_iter()
        .flatten()
        .filter_map(|segment| {
            if let Some(identifier) = segment.pointer("/Ident/0").and_then(Value::as_str) {
                Some(identifier.to_owned())
            } else if segment.get("Impl").is_some() {
                Some("{impl}".to_owned())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("::")
}

fn collect_foreign_fun_ids(translated: &Value) -> BTreeSet<u64> {
    translated
        .get("fun_decls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|function| {
            !function.is_null() && function.pointer("/item_meta/is_local").and_then(Value::as_bool) == Some(false)
        })
        .filter_map(|function| function.get("def_id").and_then(Value::as_u64))
        .collect()
}

fn local_trait_impl_methods(translated: &Value) -> BTreeMap<u64, Vec<u64>> {
    let mut map = BTreeMap::new();
    for implementation in translated.get("trait_impls").and_then(Value::as_array).into_iter().flatten() {
        if implementation.is_null()
            || implementation.pointer("/item_meta/is_local").and_then(Value::as_bool) != Some(true)
        {
            continue;
        }
        let Some(impl_id) = implementation.get("def_id").and_then(Value::as_u64) else {
            continue;
        };
        let methods = implementation
            .get("methods")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|method| method.pointer("/skip_binder/id").and_then(Value::as_u64))
            .collect::<Vec<_>>();
        map.insert(impl_id, methods);
    }
    map
}

fn validate_selected_or_reachable(
    profile: &super::model::CharonSemanticProfile,
    workspace: Option<&super::consumer::ValidatedWorkspace>,
    translated: &Value,
    functions: &[RawFunction],
    diagnostics: &mut Vec<String>,
) -> Option<BTreeSet<String>> {
    let Some(_) = workspace else {
        validate_selected_items(profile, functions, diagnostics);
        return None;
    };
    let function_by_name = functions
        .iter()
        .map(|function| (function.qualified_name.as_str(), function))
        .collect::<BTreeMap<_, _>>();
    for expected_item in &profile.source.selected_items {
        match function_by_name.get(expected_item.qualified_name.as_str()) {
            None => diagnostics
                .push(format!("requested root `{}` missing from Charon snapshot", expected_item.qualified_name)),
            Some(function)
                if function.source_file != expected_item.source_file
                    || function.begin_line != expected_item.begin_line
                    || function.end_line != expected_item.end_line =>
            {
                diagnostics.push(format!("selected item `{}` has stale source linkage", function.qualified_name));
            }
            Some(_) => {}
        }
    }
    let trait_methods = local_trait_impl_methods(translated);
    let local_ids = functions.iter().map(|function| function.run_local_id).collect::<Vec<_>>();
    let local_names = functions
        .iter()
        .map(|function| (function.run_local_id, function.qualified_name.clone()))
        .collect::<BTreeMap<_, _>>();
    let direct_calls = functions
        .iter()
        .map(|function| (function.run_local_id, function.local_calls.clone()))
        .collect::<BTreeMap<_, _>>();
    let trait_calls = functions
        .iter()
        .map(|function| {
            let targets = function
                .trait_impl_calls
                .iter()
                .flat_map(|impl_id| trait_methods.get(impl_id).into_iter().flatten().copied())
                .collect::<Vec<_>>();
            (function.run_local_id, targets)
        })
        .collect::<BTreeMap<_, _>>();
    match validate_reachability(&profile.source.selected_items, &local_ids, &local_names, &direct_calls, &trait_calls) {
        Ok(roots) => Some(roots),
        Err(reach_diagnostics) => {
            diagnostics.extend(reach_diagnostics);
            None
        }
    }
}

fn validate_reachability(
    requested_roots: &[super::model::SelectedItem],
    local_ids: &[u64],
    local_names: &BTreeMap<u64, String>,
    direct_calls: &BTreeMap<u64, Vec<u64>>,
    trait_calls: &BTreeMap<u64, Vec<u64>>,
) -> Result<BTreeSet<String>, Vec<String>> {
    let name_to_id = local_names.iter().map(|(id, name)| (name.as_str(), *id)).collect::<BTreeMap<_, _>>();
    let mut diagnostics = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    let mut visited_ids = BTreeSet::new();
    let mut root_names = BTreeSet::new();
    for root in requested_roots {
        root_names.insert(root.qualified_name.clone());
        match name_to_id.get(root.qualified_name.as_str()) {
            Some(id) if visited_ids.insert(*id) => queue.push_back(*id),
            Some(_) => {}
            None => diagnostics.push(format!("requested root `{}` missing from Charon snapshot", root.qualified_name)),
        }
    }
    while let Some(current) = queue.pop_front() {
        for next in direct_calls
            .get(&current)
            .into_iter()
            .flatten()
            .chain(trait_calls.get(&current).into_iter().flatten())
        {
            if local_names.contains_key(next) && visited_ids.insert(*next) {
                queue.push_back(*next);
            }
        }
    }
    for id in local_ids {
        if !visited_ids.contains(id) {
            let name = local_names.get(id).map_or("<unknown>", String::as_str);
            diagnostics
                .push(format!("unexplained local scope expansion: `{name}` is not reachable from requested roots"));
        }
    }
    if diagnostics.is_empty() {
        Ok(root_names)
    } else {
        Err(diagnostics)
    }
}

fn validate_selected_items(
    profile: &super::model::CharonSemanticProfile,
    functions: &[RawFunction],
    diagnostics: &mut Vec<String>,
) {
    let expected = profile
        .source
        .selected_items
        .iter()
        .map(|item| item.qualified_name.as_str())
        .collect::<BTreeSet<_>>();
    let observed = functions.iter().map(|function| function.qualified_name.as_str()).collect::<BTreeSet<_>>();
    if observed != expected {
        diagnostics.push(format!("exact selected item set mismatch: expected {expected:?}, observed {observed:?}"));
    }
    let profile_items = profile
        .source
        .selected_items
        .iter()
        .map(|item| (item.qualified_name.as_str(), item))
        .collect::<BTreeMap<_, _>>();
    for function in functions {
        let Some(expected_item) = profile_items.get(function.qualified_name.as_str()) else {
            continue;
        };
        if function.source_file != expected_item.source_file
            || function.begin_line != expected_item.begin_line
            || function.end_line != expected_item.end_line
        {
            diagnostics.push(format!("selected item `{}` has stale source linkage", function.qualified_name));
        }
    }
}

// One walk over Charon functions emits items, edges, unknowns, and effect candidates from the same
// per-function state.
#[allow(clippy::too_many_lines)]
fn normalize_functions(
    functions: &[RawFunction],
    foreign_ids: &BTreeSet<u64>,
    trait_methods: &BTreeMap<u64, Vec<u64>>,
    diagnostics: &mut Vec<String>,
) -> (
    Vec<super::model::SemanticItem>,
    Vec<super::model::SemanticEdge>,
    Vec<super::model::UnknownFact>,
    Vec<super::model::EffectCandidate>,
) {
    let id_to_name = functions
        .iter()
        .map(|function| (function.run_local_id, function.qualified_name.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut items = Vec::new();
    let mut edges = Vec::new();
    let mut unknowns = Vec::new();
    let mut candidates = Vec::new();
    for function in functions {
        let stable_id = stable_item_id(function);
        let unsupported = function.body.is_none();
        items.push(super::model::SemanticItem {
            stable_id,
            run_local_id: function.run_local_id,
            qualified_name: function.qualified_name.clone(),
            kind: "function".to_owned(),
            source_file: function.source_file.clone(),
            begin_line: function.begin_line,
            end_line: function.end_line,
            opacity: function.opacity.clone(),
            control_flow: function.control_flow.clone(),
            statement_count: function.statement_count,
            unsupported,
            selection_role: None,
        });
        if function.opacity != "Transparent" {
            unknowns.push(super::model::UnknownFact {
                item: function.qualified_name.clone(),
                fact: "opacity".to_owned(),
                reason: format!("selected item opacity is `{}`", function.opacity),
            });
        }
        if unsupported {
            unknowns.push(super::model::UnknownFact {
                item: function.qualified_name.clone(),
                fact: "unsupported-marker".to_owned(),
                reason: "selected item has no translated body".to_owned(),
            });
        }
        for kind in &function.unknown_statement_kinds {
            unknowns.push(super::model::UnknownFact {
                item: function.qualified_name.clone(),
                fact: "control-flow-shape".to_owned(),
                reason: format!("unknown explicit statement kind `{kind}`"),
            });
        }
        for target_id in &function.local_calls {
            let Some(target_name) = id_to_name.get(target_id) else {
                if foreign_ids.contains(target_id) {
                    candidates.push(super::model::EffectCandidate {
                        item: function.qualified_name.clone(),
                        candidate: "unknown-call".to_owned(),
                        evidence: "unresolved call through a foreign function".to_owned(),
                    });
                    unknowns.push(super::model::UnknownFact {
                        item: function.qualified_name.clone(),
                        fact: "local-call".to_owned(),
                        reason: "call through a foreign function does not resolve to a local function".to_owned(),
                    });
                } else {
                    diagnostics.push(format!(
                        "local call from `{}` references missing function def_id `{target_id}`",
                        function.qualified_name
                    ));
                    candidates.push(super::model::EffectCandidate {
                        item: function.qualified_name.clone(),
                        candidate: "unknown-call".to_owned(),
                        evidence: format!("missing local function def_id {target_id}"),
                    });
                }
                continue;
            };
            edges.push(super::model::SemanticEdge {
                from: function.qualified_name.clone(),
                to: target_name.clone(),
                kind: "local-call".to_owned(),
            });
            edges.push(super::model::SemanticEdge {
                from: function.qualified_name.clone(),
                to: target_name.clone(),
                kind: "item-dependency".to_owned(),
            });
        }
        for impl_id in &function.trait_impl_calls {
            for method_id in trait_methods.get(impl_id).into_iter().flatten() {
                if let Some(target_name) = id_to_name.get(method_id) {
                    edges.push(super::model::SemanticEdge {
                        from: function.qualified_name.clone(),
                        to: target_name.clone(),
                        kind: "item-dependency".to_owned(),
                    });
                }
            }
        }
        for callee in &function.unresolved_calls {
            candidates.push(super::model::EffectCandidate {
                item: function.qualified_name.clone(),
                candidate: "unknown-call".to_owned(),
                evidence: format!("unresolved call through {callee}"),
            });
            unknowns.push(super::model::UnknownFact {
                item: function.qualified_name.clone(),
                fact: "local-call".to_owned(),
                reason: format!("call through {callee} does not resolve to a local function"),
            });
        }
        if function.signature.pointer("/is_unsafe").and_then(Value::as_bool) == Some(true) {
            candidates.push(super::model::EffectCandidate {
                item: function.qualified_name.clone(),
                candidate: "unsafe-boundary".to_owned(),
                evidence: "explicit unsafe function signature".to_owned(),
            });
        }
        if let Some(body) = &function.body {
            if contains_string(body, "Panic") || contains_object_key(body, "Assert") {
                candidates.push(super::model::EffectCandidate {
                    item: function.qualified_name.clone(),
                    candidate: "panic".to_owned(),
                    evidence: "explicit Charon panic/assert construct".to_owned(),
                });
            }
            if contains_object_key(body, "Drop") {
                candidates.push(super::model::EffectCandidate {
                    item: function.qualified_name.clone(),
                    candidate: "drop".to_owned(),
                    evidence: "explicit Charon drop construct".to_owned(),
                });
            }
            if contains_object_key(body, "RawPtr") {
                candidates.push(super::model::EffectCandidate {
                    item: function.qualified_name.clone(),
                    candidate: "unsafe-boundary".to_owned(),
                    evidence: "explicit Charon raw-pointer construct".to_owned(),
                });
            }
        }
    }
    items.sort_by(|left, right| left.qualified_name.cmp(&right.qualified_name));
    edges.sort();
    edges.dedup();
    (items, edges, unknowns, candidates)
}

fn stable_item_id(function: &RawFunction) -> String {
    let identity_input = format!(
        "function\0{}\0{}\0{}\0{}\0{}",
        function.qualified_name, function.source_file, function.begin_line, function.end_line, function.opacity
    );
    super::prefixed_identity(identity_input.as_bytes())
}

fn statement_count(value: &Value) -> u64 {
    match value {
        Value::Array(values) => values.iter().map(statement_count).sum(),
        Value::Object(values) => {
            let own = values
                .get("statements")
                .and_then(Value::as_array)
                .map_or(0, |statements| u64::try_from(statements.len()).unwrap_or(u64::MAX));
            own.saturating_add(values.values().map(statement_count).sum())
        }
        _ => 0,
    }
}

fn collect_calls(
    value: &Value,
    local_calls: &mut Vec<u64>,
    trait_impl_calls: &mut Vec<u64>,
    unresolved_calls: &mut Vec<&'static str>,
) {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_calls(value, local_calls, trait_impl_calls, unresolved_calls);
            }
        }
        Value::Object(values) => {
            if let Some(trait_impl_id) =
                values.get("TraitImpl").and_then(|entry| entry.get("id")).and_then(Value::as_u64)
            {
                trait_impl_calls.push(trait_impl_id);
            }
            if let Some(call) = values.get("Call") {
                let func = call.pointer("/call/func");
                match func.and_then(|func| func.pointer("/Regular/kind/Fun/Regular")).and_then(Value::as_u64) {
                    Some(id) => local_calls.push(id),
                    None => unresolved_calls.push(unresolved_callee(func)),
                }
            }
            for value in values.values() {
                collect_calls(value, local_calls, trait_impl_calls, unresolved_calls);
            }
        }
        _ => {}
    }
}

fn unresolved_callee(func: Option<&Value>) -> &'static str {
    let Some(func) = func else {
        return "an unrecognized callee";
    };
    if func.get("Dynamic").is_some() {
        "a function pointer"
    } else if func.pointer("/Regular/kind/Trait").is_some() {
        "a trait method"
    } else if func.pointer("/Regular/kind/Fun/Builtin").is_some() {
        "a builtin function"
    } else {
        "an unrecognized callee"
    }
}

fn collect_unknown_statement_kinds(value: &Value, unknowns: &mut Vec<String>) {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_unknown_statement_kinds(value, unknowns);
            }
        }
        Value::Object(values) => {
            let statement_kind = values
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|_| values.get("kind"))
                .and_then(Value::as_object)
                .and_then(|kind| kind.keys().next());
            match statement_kind {
                Some(kind) if !KNOWN_STATEMENT_KINDS.contains(&kind.as_str()) => unknowns.push(kind.clone()),
                Some(_) | None => {}
            }
            for value in values.values() {
                collect_unknown_statement_kinds(value, unknowns);
            }
        }
        _ => {}
    }
}

fn contains_string(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text == needle,
        Value::Array(values) => values.iter().any(|value| contains_string(value, needle)),
        Value::Object(values) => values.values().any(|value| contains_string(value, needle)),
        _ => false,
    }
}

fn contains_object_key(value: &Value, needle: &str) -> bool {
    match value {
        Value::Array(values) => values.iter().any(|value| contains_object_key(value, needle)),
        Value::Object(values) => {
            values.contains_key(needle) || values.values().any(|value| contains_object_key(value, needle))
        }
        _ => false,
    }
}

fn project_trait_rows(
    translated: &Value,
    functions: &[RawFunction],
    unknowns: &mut Vec<super::model::UnknownFact>,
    diagnostics: &mut Vec<String>,
) -> Vec<super::model::TraitResolutionRow> {
    let trait_names = translated
        .get("trait_decls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|row| !row.is_null())
        .filter_map(|row| {
            let id = row.get("def_id")?.as_u64()?;
            let name = qualified_name(row.pointer("/item_meta/name").and_then(Value::as_array));
            Some((id, name))
        })
        .collect::<BTreeMap<_, _>>();
    let function_names = functions
        .iter()
        .map(|function| (function.run_local_id, function.qualified_name.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut rows = Vec::new();
    for implementation in translated.get("trait_impls").and_then(Value::as_array).into_iter().flatten() {
        if implementation.is_null()
            || implementation.pointer("/item_meta/is_local").and_then(Value::as_bool) != Some(true)
        {
            continue;
        }
        let trait_id = implementation.pointer("/impl_trait/id").and_then(Value::as_u64);
        let Some(trait_name) = trait_id.and_then(|id| trait_names.get(&id)).cloned() else {
            diagnostics.push("local Charon trait implementation references a missing trait declaration".to_owned());
            continue;
        };
        let implementation_name = qualified_name(implementation.pointer("/item_meta/name").and_then(Value::as_array));
        let mut method_items = Vec::new();
        let methods = implementation.get("methods").and_then(Value::as_array).into_iter().flatten();
        for method in methods.filter(|method| !method.is_null()) {
            let id = method.pointer("/skip_binder/id").and_then(Value::as_u64);
            match id.map(|id| (id, function_names.get(&id))) {
                Some((_, Some(name))) => method_items.push(name.clone()),
                Some((id, None)) => unknowns.push(super::model::UnknownFact {
                    item: implementation_name.clone(),
                    fact: "trait-resolution".to_owned(),
                    reason: format!("trait method def_id `{id}` does not resolve to a local function"),
                }),
                None => unknowns.push(super::model::UnknownFact {
                    item: implementation_name.clone(),
                    fact: "trait-resolution".to_owned(),
                    reason: "trait method entry is missing a def_id".to_owned(),
                }),
            }
        }
        method_items.sort();
        method_items.dedup();
        rows.push(super::model::TraitResolutionRow {
            trait_name,
            implementation_name,
            method_items,
        });
    }
    rows.sort();
    rows.dedup();
    rows
}

fn validate_candidate_vocabulary(
    profile: &super::model::CharonSemanticProfile,
    candidates: &[super::model::EffectCandidate],
    diagnostics: &mut Vec<String>,
) {
    let allowed = profile.effect_candidate_vocabulary.iter().map(String::as_str).collect::<BTreeSet<_>>();
    for candidate in candidates {
        if !allowed.contains(candidate.candidate.as_str()) {
            diagnostics.push(format!("unknown effect candidate `{}`", candidate.candidate));
        }
    }
}

fn call_cycles(items: &[super::model::SemanticItem], edges: &[super::model::SemanticEdge]) -> Vec<Vec<String>> {
    let graph = edges.iter().filter(|edge| edge.kind == "local-call").fold(
        BTreeMap::<String, Vec<String>>::new(),
        |mut graph, edge| {
            graph.entry(edge.from.clone()).or_default().push(edge.to.clone());
            graph
        },
    );
    let mut cycles = BTreeSet::new();
    for item in items {
        let mut path = Vec::new();
        find_cycles(&item.qualified_name, &graph, &mut path, &mut cycles);
    }
    cycles.into_iter().collect()
}

fn find_cycles(
    node: &str,
    graph: &BTreeMap<String, Vec<String>>,
    path: &mut Vec<String>,
    cycles: &mut BTreeSet<Vec<String>>,
) {
    if let Some(position) = path.iter().position(|entry| entry == node) {
        let mut cycle = path[position..].to_vec();
        cycle.push(node.to_owned());
        cycles.insert(canonical_cycle(cycle));
        return;
    }
    path.push(node.to_owned());
    if let Some(targets) = graph.get(node) {
        for target in targets {
            find_cycles(target, graph, path, cycles);
        }
    }
    let removed = path.pop();
    assert!(removed.is_some(), "cycle traversal path must remain balanced");
}

fn canonical_cycle(mut cycle: Vec<String>) -> Vec<String> {
    if cycle.len() <= 2 {
        return cycle;
    }
    let closing = cycle.pop();
    assert!(closing.is_some(), "cycle must have a closing node");
    let Some((index, _)) = cycle.iter().enumerate().min_by_key(|(_, value)| *value) else {
        return cycle;
    };
    cycle.rotate_left(index);
    if let Some(first) = cycle.first().cloned() {
        cycle.push(first);
    }
    cycle
}

fn findings_for_analysis(
    candidates: &[super::model::EffectCandidate],
    unknowns: &[super::model::UnknownFact],
    cycles: &[Vec<String>],
) -> Vec<super::model::SemanticFinding> {
    let mut findings = candidates
        .iter()
        .map(|candidate| super::model::SemanticFinding {
            family: "effect-candidate".to_owned(),
            severity: "manual_review".to_owned(),
            message: format!("{}: {}", candidate.candidate, candidate.evidence),
            file: None,
            line: None,
        })
        .collect::<Vec<_>>();
    findings.extend(unknowns.iter().map(|unknown| super::model::SemanticFinding {
        family: "unknown-fact".to_owned(),
        severity: "manual_review".to_owned(),
        message: format!("{}: {}", unknown.fact, unknown.reason),
        file: None,
        line: None,
    }));
    findings.extend(cycles.iter().map(|cycle| super::model::SemanticFinding {
        family: "call-cycle".to_owned(),
        severity: "manual_review".to_owned(),
        message: format!("resolved local call cycle: {}", cycle.join(" -> ")),
        file: None,
        line: None,
    }));
    findings
}

fn sorted(mut diagnostics: Vec<String>) -> Vec<String> {
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::super::model::*;
    use super::*;

    const PROFILE_JSON: &str = include_str!("../../../standards/charon-semantic/generated/profile.json");
    const SNAPSHOT_JSON: &str =
        include_str!("../../../standards/proof-rails/aeneas-lean/fixtures/valid/artifacts/proofs/aeneas/llbc.llbc");
    const SELF_CALL_ID: u64 = 0;
    const MISSING_CALL_ID: u64 = 99;

    fn profile() -> CharonSemanticProfile {
        parse_profile(PROFILE_JSON).expect("embedded test profile must parse")
    }

    fn snapshot() -> Value {
        serde_json::from_str(SNAPSHOT_JSON).expect("frozen Charon snapshot must parse")
    }

    fn rendered(value: &Value) -> String {
        serde_json::to_string(value).expect("snapshot mutation must serialize")
    }

    fn add_call(snapshot: &mut Value, target_id: u64) {
        add_call_through(snapshot, &serde_json::json!({ "Regular": { "kind": { "Fun": { "Regular": target_id } } } }));
    }

    fn add_call_through(snapshot: &mut Value, func: &Value) {
        snapshot["translated"]["fun_decls"][0]["body"]["Structured"]["body"]["statements"] = serde_json::json!([{
            "id": 0,
            "kind": {
                "Call": {
                    "call": { "func": func }
                }
            }
        }]);
    }

    #[test]
    fn exact_snapshot_projects_deterministically() {
        let profile = profile();
        let first = analyze_snapshot(&profile, SNAPSHOT_JSON).expect("positive snapshot must pass");
        let second = analyze_snapshot(&profile, SNAPSHOT_JSON).expect("positive snapshot must replay");
        assert_eq!(first.projection, second.projection);
        assert_eq!(first.analysis, second.analysis);
        assert_eq!(first.projection.items.len(), 1);
        assert!(first.projection.edges.is_empty());
        assert!(first.analysis.effect_candidates.iter().any(|candidate| candidate.candidate == "panic"));
    }

    #[test]
    fn rejects_partial_borrow_skipped_target_and_source_drift() {
        let profile = profile();
        let mut value = snapshot();
        value["has_errors"] = Value::Bool(true);
        value["translated"]["options"]["skip_borrowck"] = Value::Bool(true);
        value["translated"]["target_information"][0]["value"]["target_pointer_size"] = Value::from(4_u64);
        value["translated"]["files"][0]["contents"] = Value::String("pub fn drift() {}\n".to_owned());
        let diagnostics = analyze_snapshot(&profile, &rendered(&value)).expect_err("drift must fail");
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("errorful")));
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("borrow checking")));
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("target metadata")));
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("source identity mismatch")));
    }

    #[test]
    fn rejects_duplicate_source_paths_in_either_order() {
        let profile = profile();
        let original = snapshot()["translated"]["files"][0].clone();
        let mut drifted = original.clone();
        drifted["id"] = Value::from(1_u64);
        drifted["contents"] = Value::String("// drift\n// drift\n// drift\n".to_owned());
        for files in [vec![drifted.clone(), original.clone()], vec![original, drifted]] {
            let mut value = snapshot();
            value["translated"]["files"] = Value::Array(files);
            let diagnostics =
                analyze_snapshot(&profile, &rendered(&value)).expect_err("duplicate source path must fail");
            assert!(
                diagnostics.iter().any(|diagnostic| diagnostic.contains("duplicate source path `src/lib.rs`")),
                "{diagnostics:?}"
            );
        }
    }

    #[test]
    fn rejects_missing_call_endpoint() {
        let profile = profile();
        let mut value = snapshot();
        add_call(&mut value, MISSING_CALL_ID);
        let diagnostics = analyze_snapshot(&profile, &rendered(&value)).expect_err("missing call endpoint must fail");
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("missing function def_id")));
    }

    #[test]
    fn records_unresolved_calls_as_unknown() {
        let profile = profile();
        let callees = [
            (serde_json::json!({ "Dynamic": { "Move": { "kind": { "Local": 1 } } } }), "function pointer"),
            (
                serde_json::json!({ "Regular": { "kind": { "Trait": [{ "kind": { "Clause": 0 } }, "method"] } } }),
                "trait method",
            ),
            (serde_json::json!({ "Regular": { "kind": { "Fun": { "Builtin": "BoxNew" } } } }), "builtin function"),
        ];
        for (func, label) in callees {
            let mut value = snapshot();
            add_call_through(&mut value, &func);
            let output = analyze_snapshot(&profile, &rendered(&value)).expect("unresolved call remains recorded");
            assert_eq!(output.analysis.status, "unknown", "{label}");
            assert!(output.projection.edges.is_empty(), "{label}");
            assert!(
                output
                    .analysis
                    .effect_candidates
                    .iter()
                    .any(|candidate| candidate.candidate == "unknown-call" && candidate.evidence.contains(label)),
                "{label}: {:?}",
                output.analysis.effect_candidates
            );
            assert!(
                output
                    .analysis
                    .unknowns
                    .iter()
                    .any(|unknown| unknown.fact == "local-call" && unknown.reason.contains(label)),
                "{label}: {:?}",
                output.analysis.unknowns
            );
        }
    }

    #[test]
    fn records_unresolved_trait_methods_as_unknown() {
        let profile = profile();
        let mut value = snapshot();
        value["translated"]["trait_decls"] = serde_json::json!([{
            "def_id": 0,
            "item_meta": { "name": [{ "Ident": ["real_fixture", 0] }, { "Ident": ["Marker", 0] }] }
        }]);
        value["translated"]["trait_impls"] = serde_json::json!([{
            "def_id": 0,
            "item_meta": { "name": [{ "Ident": ["real_fixture", 0] }, { "Impl": {} }], "is_local": true },
            "impl_trait": { "id": 0 },
            "methods": [
                { "skip_binder": { "id": SELF_CALL_ID } },
                { "skip_binder": { "id": MISSING_CALL_ID } },
                { "skip_binder": {} },
                null
            ]
        }]);
        let output = analyze_snapshot(&profile, &rendered(&value)).expect("unresolved trait method remains recorded");
        assert_eq!(output.projection.trait_rows.len(), 1);
        assert_eq!(output.projection.trait_rows[0].method_items, vec!["real_fixture::safe_add"]);
        assert_eq!(output.analysis.status, "unknown");
        let trait_unknowns = output
            .analysis
            .unknowns
            .iter()
            .filter(|unknown| unknown.fact == "trait-resolution" && unknown.item == "real_fixture::{impl}")
            .map(|unknown| unknown.reason.as_str())
            .collect::<Vec<_>>();
        assert_eq!(trait_unknowns, vec![
            "trait method def_id `99` does not resolve to a local function",
            "trait method entry is missing a def_id",
        ]);
    }

    #[test]
    fn records_opaque_unsupported_and_unknown_statement_facts() {
        let profile = profile();
        let mut value = snapshot();
        value["translated"]["fun_decls"][0]["item_meta"]["opacity"] = Value::String("Opaque".to_owned());
        value["translated"]["fun_decls"][0]["body"] = serde_json::json!({
            "Structured": {
                "body": {
                    "statements": [{ "id": 0, "kind": { "MagicEffect": null } }]
                }
            }
        });
        let output = analyze_snapshot(&profile, &rendered(&value)).expect("unknown facts remain recorded");
        assert_eq!(output.analysis.status, "unknown");
        assert!(output.analysis.unknowns.iter().any(|unknown| unknown.fact == "opacity"));
        assert!(output.analysis.unknowns.iter().any(|unknown| unknown.reason.contains("MagicEffect")));
    }

    #[test]
    fn records_resolved_call_cycles_without_promoting_them() {
        let profile = profile();
        let mut value = snapshot();
        add_call(&mut value, SELF_CALL_ID);
        let output = analyze_snapshot(&profile, &rendered(&value)).expect("resolved self-call is valid");
        assert_eq!(output.analysis.cycle_count, 1);
        assert_eq!(output.analysis.cycles[0], vec!["real_fixture::safe_add", "real_fixture::safe_add"]);
    }

    #[test]
    fn rejects_broad_or_duplicate_profile_selection() {
        let mut profile = profile();
        profile.source.broad_selection_allowed = true;
        profile.source.selected_items.push(profile.source.selected_items[0].clone());
        let diagnostics = validate_profile(&profile);
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("broad")));
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("duplicate selected")));
    }
}
