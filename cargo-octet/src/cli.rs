use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Human,
    Json,
    Sarif,
}

impl OutputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Json => "json",
            Self::Sarif => "sarif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoMessageFormat {
    Human,
    Short,
    Json,
    JsonDiagnosticRenderedAnsi,
    JsonRenderDiagnostics,
}

impl CargoMessageFormat {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "human" => Ok(Self::Human),
            "short" => Ok(Self::Short),
            "json" => Ok(Self::Json),
            "json-diagnostic-rendered-ansi" => Ok(Self::JsonDiagnosticRenderedAnsi),
            "json-render-diagnostics" => Ok(Self::JsonRenderDiagnostics),
            other => Err(format!(
                "unsupported `--message-format` value `{other}`; expected `human`, `short`, `json`, \
                 `json-diagnostic-rendered-ansi`, or `json-render-diagnostics`"
            )),
        }
    }

    #[must_use]
    pub fn cargo_flag(self) -> &'static str {
        match self {
            Self::Human => "--message-format=human",
            Self::Short => "--message-format=short",
            Self::Json => "--message-format=json",
            Self::JsonDiagnosticRenderedAnsi => "--message-format=json-diagnostic-rendered-ansi",
            Self::JsonRenderDiagnostics => "--message-format=json-render-diagnostics",
        }
    }

    #[must_use]
    pub fn is_json_passthrough(self) -> bool {
        matches!(self, Self::Json | Self::JsonDiagnosticRenderedAnsi | Self::JsonRenderDiagnostics)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdeConfigArgs {
    pub editor: crate::ide_config::IdeEditor,
    pub profile: crate::ide_config::IdeProfile,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub enum CommandArgs {
    Admit(AdmissionArgs),
    Artifact(ArtifactArgs),
    Benchmark(BenchmarkArgs),
    BenchmarkSelfProfile(BenchmarkSelfProfileArgs),
    Check(CheckArgs),
    Daemon(crate::daemon::DaemonArgs),
    DriverAbi(crate::driver_abi::DriverAbiArgs),
    EvidenceIndex(EvidenceIndexArgs),
    EvidenceRail(EvidenceRailArgs),
    Fingerprint(FingerprintArgs),
    Fix(FixArgs),
    Guard(crate::guard::GuardArgs),
    Lsp(crate::daemon::LspArgs),
    Mcp,
    IdeConfig(IdeConfigArgs),
    Init(InitArgs),
    Migrate(MigrateArgs),
    Object(ObjectArgs),
    ProviderManifest(ProviderManifestArgs),
    Prove(ProveArgs),
    ProofRef(ProofRefArgs),
    Requirements(RequirementsArgs),
    Roadmap(crate::roadmap::RoadmapCommand),
    Seams(SeamsArgs),
    Transcript(TranscriptArgs),
    Help(HelpTopic),
    Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTopic {
    Root,
    Admit,
    Artifact,
    Benchmark,
    Check,
    Daemon,
    DriverAbi,
    EvidenceIndex,
    EvidenceRail,
    Fingerprint,
    Fix,
    Guard,
    Lsp,
    Mcp,
    IdeConfig,
    Init,
    Migrate,
    Object,
    ProviderManifest,
    Prove,
    ProofRef,
    Requirements,
    Roadmap,
    Seams,
    Transcript,
}

/// Arguments for `cargo octet fix`.
#[derive(Debug)]
pub struct FixArgs {
    /// Path to the `octet.seams.rustfix-plan.v1` JSON plan file.
    pub plan: PathBuf,
    /// Root directory confining target files (default `.`).
    pub root: PathBuf,
    /// Validate and report edits without writing any files.
    pub dry_run: bool,
    pub output_format: OutputFormat,
}

/// Arguments for `cargo octet init`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct InitArgs {
    pub repo: PathBuf,
    pub profile: String,
    pub dry_run: bool,
    pub force: bool,
    pub output_format: OutputFormat,
}

/// Arguments for `cargo octet seams`.
#[derive(Debug)]
pub struct SeamsArgs {
    /// Repository or crate directories; one repository per path, `.` when none are given.
    pub paths: Vec<PathBuf>,
    pub output_format: OutputFormat,
    /// Minimum normalized tokens per code unit; vein's default when absent.
    pub min_tokens: Option<usize>,
    pub include_tests: bool,
    /// Explicit pair policy; absent selects same-repo pairs for one path and cross-repo pairs
    /// for two or more.
    pub cross_repo: Option<vein_core::CrossRepoPolicy>,
    pub fail_on_seams: bool,
    /// Optional pre-built vein fleet leaf-crate index JSON (`vein --build-fleet-index`) for
    /// sub-50ms duplicate prevention against owned leaf crates.
    pub fleet_index: Option<PathBuf>,
    /// Enable bounded e-graph algorithmic-equivalence detection (`vein/algo-equiv`) for
    /// non-syntactic pure Rust clones (e.g. `for`-loop vs `.bytes().all(...)`).
    pub algo_equiv: bool,
    /// Enable zero-I/O, domain-affinity-filtered semantic-drift detection (`vein/semantic-drift`)
    /// for same-domain pure Rust validators/helpers diverging from their canonical family.
    pub semantic_drift: bool,
    /// Enable zero-I/O cross-language Rust <-> Nickel contract drift detection
    /// (`vein/rust-nickel-drift`) by walking `.ncl` files alongside `.rs` files.
    pub rust_nickel_drift: bool,
    /// Enable zero-I/O Nickel-vs-Nickel anchored regex contract drift detection
    /// (`vein/nickel-drift`) by walking `.ncl` files and deciding exact DFA language inclusion.
    pub nickel_drift: bool,
    /// Optional git revision (e.g. `origin/main` or `HEAD~1`) to restrict seam and drift
    /// diagnostics to files and line ranges touched since that base revision.
    pub diff_base: Option<String>,
    /// Fast path requiring `--diff-base`: read and parse ONLY files changed since `--diff-base`
    /// instead of walking the entire repository.
    pub changed_only: bool,
    /// Optional directory for a bounded content-addressed per-file single-file seam cache.
    pub cache_dir: Option<PathBuf>,
    /// Explicitly disable the content-addressed per-file seam cache even if `--cache-dir` is set.
    pub no_cache: bool,
    /// Flag ad-hoc `&str -> bool` functions that re-implement or weaken registered canonical
    /// domain validators (`octet.seams.raw_domain_validator`) with structured quick-fix spans.
    pub ban_raw_domain_validators: bool,
    /// Optional MIR / Charon LLBC JSON file (e.g. from `compiler-lab --emit-mir-manifest`)
    /// to feed `vein_core::extract::find_mir_equivalences`.
    pub mir_json: Option<PathBuf>,
    /// Flag public struct fields and public function parameters whose identifier matches a
    /// registered domain boundary name while typed as a raw string
    /// (`octet.seams.raw_domain_string_field`).
    pub ban_raw_domain_strings: bool,
    /// Optional repeatable Kamacite domain-types codegen receipt JSON files
    /// (`kamacite.domain-types-codegen.v1`) registering domain newtypes dynamically.
    pub kamacite_receipts: Vec<PathBuf>,
    /// Optional output path for a deterministic machine-applicable fix plan JSON
    /// (`octet.seams.rustfix-plan.v1`).
    pub emit_rustfix: Option<PathBuf>,
}

#[derive(Debug)]
pub struct AdmissionArgs {
    pub mode: AdmissionMode,
    pub artifact_dir: PathBuf,
    pub output_format: OutputFormat,
    pub command_line: String,
}

#[derive(Debug)]
pub enum AdmissionMode {
    Run {
        profile: String,
        closure: bool,
        policy: PathBuf,
        kamacite_effect_profile: Option<PathBuf>,
        semantic_effect_profile: Option<PathBuf>,
        scope_args: Vec<String>,
        cargo_check_args: Option<Vec<String>>,
    },
    Verify {
        auth_policy: Option<PathBuf>,
        auth_evidence: Option<PathBuf>,
    },
}

#[derive(Debug)]
pub struct ArtifactArgs {
    pub artifact_dir: PathBuf,
    pub output_format: OutputFormat,
    pub emit_valence_provenance: Option<PathBuf>,
}

#[derive(Debug)]
pub struct BenchmarkArgs {
    pub experiment: BenchmarkExperimentArgs,
}

#[derive(Debug)]
pub struct BenchmarkSelfProfileArgs {
    pub profile_config: PathBuf,
    pub workspace_root: PathBuf,
    pub artifact_dir: PathBuf,
    pub artifact: Option<PathBuf>,
    pub is_compare: bool,
    pub is_verify: bool,
    pub controlled_change: Option<PathBuf>,
    pub output_format: OutputFormat,
    pub driver_path: Option<PathBuf>,
    pub lint_library_path: Option<PathBuf>,
}

#[derive(Debug)]
pub struct BenchmarkExperimentArgs {
    pub profile: String,
    pub input: Option<PathBuf>,
    pub execute: bool,
    pub verify: bool,
    pub artifact: Option<PathBuf>,
    pub workspace_root: PathBuf,
    pub artifact_dir: PathBuf,
    pub output_format: OutputFormat,
}

#[allow(clippy::struct_field_names)]
#[derive(Debug)]
pub struct CheckArgs {
    pub scope_args: Vec<String>,
    pub cargo_check_args: Option<Vec<String>>,
    pub profile: Option<String>,
    pub config: Option<PathBuf>,
    pub deny_config: Option<PathBuf>,
    pub output_format: OutputFormat,
    pub message_format: Option<CargoMessageFormat>,
    pub artifact_dir: Option<PathBuf>,
    pub baseline: Option<PathBuf>,
    pub baseline_dir: Option<PathBuf>,
    pub write_baseline: Option<PathBuf>,
    pub write_baseline_dir: Option<PathBuf>,
    pub cache: bool,
    pub strict_driver_abi: bool,
    pub function_addresses: crate::function_address::FunctionAddressCheck,
    pub command_line: String,
}

#[derive(Debug)]
pub struct EvidenceRailArgs {
    pub rail: crate::evidence_rails::EvidenceRailKind,
    pub input: Option<PathBuf>,
    pub artifact_dir: PathBuf,
    pub workspace_root: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub debug_companion: Option<PathBuf>,
    pub function_address_artifact: Option<PathBuf>,
    pub requirement_refs: Option<PathBuf>,
    pub baseline: Option<PathBuf>,
    pub profile: Option<String>,
    pub command: Option<String>,
    pub parent_artifacts: Vec<String>,
    pub external_reports: Vec<PathBuf>,
    pub output_format: OutputFormat,
    pub locked: bool,
    pub update_advisory_database: bool,
    pub run: bool,
    pub command_line: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceIndexMode {
    Render,
    Check,
    CodebaseBuild,
    CodebaseQuery,
    CodebaseHtml,
}

#[derive(Debug)]
pub struct EvidenceIndexArgs {
    pub mode: EvidenceIndexMode,
    pub page: Option<PathBuf>,
    pub payload_commit: Option<String>,
    pub capture_time: Option<String>,
    pub index: Option<PathBuf>,
    pub identity: Option<String>,
    pub artifacts: Vec<PathBuf>,
    pub artifact_dirs: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub advisory: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FingerprintMode {
    Check,
    Write,
    Update,
    Diff,
}

#[derive(Debug)]
pub struct FingerprintArgs {
    pub mode: FingerprintMode,
    pub paths: Vec<PathBuf>,
    pub output_format: OutputFormat,
    pub review_manifest: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectMode {
    Emit,
    Check,
    Update,
    Diff {
        old: PathBuf,
        new: PathBuf,
        pointer_manifest: Option<PathBuf>,
    },
    PointerSet {
        manifest: PathBuf,
        name: String,
        hash: String,
        objects: PathBuf,
        receipt: PathBuf,
    },
    PointerValidate {
        manifest: PathBuf,
        objects: PathBuf,
    },
    BundleExport {
        objects: PathBuf,
        pointers: Option<PathBuf>,
        output: PathBuf,
        replay_command: String,
    },
    CorpusReceipt {
        output: PathBuf,
    },
    CorpusCheck {
        receipt: PathBuf,
    },
    CorpusCaveats,
    CorpusContract,
    SupplementEmit {
        family: SupplementFamilyArg,
        scope: SupplementScopeArg,
    },
    SupplementCheck {
        family: SupplementFamilyArg,
        scope: SupplementScopeArg,
        receipt: PathBuf,
    },
    SupplementFixtures {
        family: SupplementFamilyArg,
        scope: SupplementScopeArg,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplementFamilyArg {
    Hir,
    Thir,
    Mir,
}

impl SupplementFamilyArg {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hir => "hir",
            Self::Thir => "thir",
            Self::Mir => "mir",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplementScopeArg {
    Pilot,
    RustcHirFixtureSpike,
    RustcThirFixtureSpike,
    RustcMirFixtureSpike,
}

impl SupplementScopeArg {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pilot => "pilot",
            Self::RustcHirFixtureSpike => "rustc-hir-fixture-spike",
            Self::RustcThirFixtureSpike => "rustc-thir-fixture-spike",
            Self::RustcMirFixtureSpike => "rustc-mir-fixture-spike",
        }
    }
}

#[derive(Debug)]
pub struct ObjectArgs {
    pub mode: ObjectMode,
    pub paths: Vec<PathBuf>,
    pub function: Option<String>,
    pub output_format: OutputFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrateMode {
    Start,
    Status,
    ApplySafe,
    SessionPlan,
    SessionStatus,
    SessionVerify,
    SessionApply,
}

#[derive(Debug)]
pub struct MigrateArgs {
    pub mode: MigrateMode,
    pub profile: Option<String>,
    pub output_format: OutputFormat,
    pub manifest: PathBuf,
    pub session: Option<PathBuf>,
    pub operation_manifest: Option<PathBuf>,
    pub dry_run: bool,
}

#[derive(Debug)]
pub struct TranscriptArgs {
    pub path: PathBuf,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub struct ProviderManifestArgs {
    pub mode: ProviderManifestMode,
}

/// Where `cargo octet prove` retains the raw stage stdout/stderr it captures.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RawLogRetention {
    /// Write the raw capture into the bundle as `proofs/*.stdout|stderr` and manifest it.
    #[default]
    Bundle,
    /// Write the raw capture to the cargo-octet build log and keep it out of the bundle.
    BuildLog,
}

impl RawLogRetention {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bundle => "bundle",
            Self::BuildLog => "build-log",
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "bundle" => Ok(Self::Bundle),
            "build-log" => Ok(Self::BuildLog),
            _ => Err(format!("unsupported --raw-log-retention `{value}`; expected `bundle` or `build-log`")),
        }
    }
}

#[derive(Debug)]
pub struct ProveArgs {
    pub registry: Option<PathBuf>,
    pub policy_artifacts_dir: Option<PathBuf>,
    pub source: Vec<PathBuf>,
    pub family: Vec<String>,
    pub rail: Vec<String>,
    pub artifact_dir: PathBuf,
    pub output_format: OutputFormat,
    pub command_line: String,
    pub list: bool,
    pub explain: bool,
    pub candidates: bool,
    pub proof_cards: Option<PathBuf>,
    pub proof_refs: Vec<PathBuf>,
    pub trust_boundary: Option<PathBuf>,
    pub negative_check: Option<NegativeCheckArgs>,
    pub raw_log_retention: RawLogRetention,
}

#[derive(Debug)]
pub struct NegativeCheckArgs {
    pub proof_cards: PathBuf,
    pub mutant_cards: PathBuf,
    pub proof_or_property_id: String,
    pub mutant_source: String,
    pub verifier_evidence: Option<PathBuf>,
    pub output: Option<PathBuf>,
}

#[derive(Debug)]
pub struct ProofRefArgs {
    pub mode: ProofRefMode,
}

#[derive(Debug)]
pub enum ProofRefMode {
    Validate(ProofRefValidateArgs),
    Scaffold(ProofRefScaffoldArgs),
}

#[derive(Debug)]
pub struct ProofRefValidateArgs {
    pub proof_cards: PathBuf,
    pub reference: PathBuf,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub struct RequirementsArgs {
    pub mode: RequirementsMode,
}

#[derive(Debug)]
pub enum RequirementsMode {
    Check(RequirementsCheckArgs),
    Verify(RequirementsVerifyArgs),
    Freshness(RequirementsFreshnessArgs),
}

#[derive(Debug)]
pub struct RequirementsCheckArgs {
    pub contract: PathBuf,
    pub evidence: PathBuf,
    pub source_root: PathBuf,
    pub artifact_base: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub struct RequirementsVerifyArgs {
    pub contract: PathBuf,
    pub evidence: PathBuf,
    pub decision: PathBuf,
    pub source_root: PathBuf,
    pub artifact_base: Option<PathBuf>,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub struct RequirementsFreshnessArgs {
    pub contract: PathBuf,
    pub index: PathBuf,
    pub source_root: Option<PathBuf>,
    pub output_format: OutputFormat,
}

#[derive(Debug)]
pub struct ProofRefScaffoldArgs {
    pub proof_cards: PathBuf,
    pub proof_or_property_id: String,
    pub reference_id: String,
    pub consumer_context: String,
    pub consumer_source: PathBuf,
    pub anchor: String,
    pub output: Option<PathBuf>,
}

#[derive(Debug)]
pub enum ProviderManifestMode {
    Export {
        driver: PathBuf,
        lint_library: PathBuf,
        config: PathBuf,
        standards_policy: Option<PathBuf>,
        rustc: Option<PathBuf>,
        profile: Option<String>,
        required_lints: Vec<String>,
    },
    Validate {
        manifest: PathBuf,
    },
}

pub fn parse(argv: impl IntoIterator<Item = OsString>) -> Result<CommandArgs, String> {
    let mut argv = argv
        .into_iter()
        .map(|arg| arg.into_string().map_err(|_| "non-utf8 arguments are not supported".to_owned()))
        .collect::<Result<Vec<_>, _>>()?;

    let program = argv.first().cloned().ok_or_else(|| "missing argv[0]".to_owned())?;
    argv.remove(0);

    let invoked_as_cargo_subcommand =
        argv.first().is_some_and(|arg| matches!(arg.as_str(), "octet" | "slotcar" | "tigerstyle"));
    let command_line = if invoked_as_cargo_subcommand {
        let mut canonical_argv = argv.clone();
        canonical_argv[0].clear();
        canonical_argv[0].push_str("octet");
        format_command_line("cargo", &canonical_argv)
    } else {
        format_command_line(&program, &argv)
    };

    if invoked_as_cargo_subcommand {
        argv.remove(0);
    }

    match argv.first().map(String::as_str) {
        Some("--help" | "-h" | "help") => Ok(CommandArgs::Help(HelpTopic::Root)),
        Some("--version" | "-V" | "version") => Ok(CommandArgs::Version),
        Some("admit") if artifact_wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Admit)),
        Some("admit") => parse_admission(&argv[1..], command_line).map(CommandArgs::Admit),
        Some("artifact") if artifact_wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Artifact)),
        Some("artifact") => parse_artifact(&argv[1..]).map(CommandArgs::Artifact),
        Some("benchmark") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Benchmark)),
        Some("benchmark") => parse_benchmark_command(&argv[1..]),
        Some("check") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Check)),
        Some("check") => parse_check(&argv[1..], command_line).map(CommandArgs::Check),
        Some("daemon") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Daemon)),
        Some("daemon") => crate::daemon::parse_daemon_cli(&argv[1..]).map(CommandArgs::Daemon),
        Some("driver-abi") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::DriverAbi)),
        Some("driver-abi") => crate::driver_abi::parse_cli(&argv[1..]).map(CommandArgs::DriverAbi),
        Some("evidence-index") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::EvidenceIndex)),
        Some("evidence-index") => parse_evidence_index(&argv[1..]).map(CommandArgs::EvidenceIndex),
        Some("evidence") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::EvidenceRail)),
        Some("evidence") => parse_evidence_rail(&argv[1..], command_line).map(CommandArgs::EvidenceRail),
        Some("fingerprint") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Fingerprint)),
        Some("fingerprint") => parse_fingerprint(&argv[1..]).map(CommandArgs::Fingerprint),
        Some("fix") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Fix)),
        Some("fix") => parse_fix(&argv[1..]).map(CommandArgs::Fix),
        Some("guard") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Guard)),
        Some("guard") => crate::guard::parse_cli(&argv[1..]).map(CommandArgs::Guard),
        Some("lsp") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Lsp)),
        Some("lsp") => crate::daemon::parse_lsp_cli(&argv[1..]).map(CommandArgs::Lsp),
        Some("mcp") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Mcp)),
        Some("mcp") => parse_mcp(&argv[1..]).map(|()| CommandArgs::Mcp),
        Some("ide-config") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::IdeConfig)),
        Some("ide-config") => parse_ide_config(&argv[1..]).map(CommandArgs::IdeConfig),
        Some("init") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Init)),
        Some("init") => parse_init(&argv[1..]).map(CommandArgs::Init),
        Some("migrate") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Migrate)),
        Some("migrate") => parse_migrate(&argv[1..]).map(CommandArgs::Migrate),
        Some("object") if object_wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Object)),
        Some("object") => parse_object(&argv[1..]).map(CommandArgs::Object),
        Some("provider-manifest") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::ProviderManifest)),
        Some("provider-manifest") => parse_provider_manifest(&argv[1..]).map(CommandArgs::ProviderManifest),
        Some("prove") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Prove)),
        Some("prove") => parse_prove(&argv[1..], command_line).map(CommandArgs::Prove),
        Some("proof-ref") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::ProofRef)),
        Some("proof-ref") => parse_proof_ref(&argv[1..]).map(CommandArgs::ProofRef),
        Some("requirements") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Requirements)),
        Some("requirements") => parse_requirements(&argv[1..]).map(CommandArgs::Requirements),
        Some("roadmap") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Roadmap)),
        Some("roadmap") => crate::roadmap::parse(&argv[1..]).map(CommandArgs::Roadmap),
        Some("seams") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Seams)),
        Some("seams") => parse_seams(&argv[1..]).map(CommandArgs::Seams),
        Some("transcript") if wants_help(&argv[1..]) => Ok(CommandArgs::Help(HelpTopic::Transcript)),
        Some("transcript") => parse_transcript(&argv[1..]).map(CommandArgs::Transcript),
        Some(other) => Err(format!(
            "unknown subcommand `{other}`; expected `admit`, `artifact`, `benchmark`, `check`, `daemon`, `driver-abi`, `evidence`, `evidence-index`, `fingerprint`, `fix`, `guard`, `ide-config`, `init`, `lsp`, `mcp`, `migrate`, `object`, `proof-ref`, `prove`, `provider-manifest`, `requirements`, `roadmap`, `seams`, or `transcript`"
        )),
        None => Err(
            "missing subcommand; expected `admit`, `artifact`, `benchmark`, `check`, `daemon`, `driver-abi`, `evidence`, `evidence-index`, `fingerprint`, `fix`, `guard`, `ide-config`, `init`, `lsp`, `mcp`, `migrate`, `object`, `proof-ref`, `prove`, `provider-manifest`, `requirements`, `roadmap`, `seams`, or `transcript`"
                .to_owned(),
        ),
    }
}

fn wants_help(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("--help" | "-h" | "help"))
}

fn artifact_wants_help(args: &[String]) -> bool {
    wants_help(args) || args.iter().any(|arg| matches!(arg.as_str(), "--help" | "-h"))
}

fn object_wants_help(args: &[String]) -> bool {
    wants_help(args) || args.iter().any(|arg| matches!(arg.as_str(), "--help" | "-h"))
}

pub fn help_text(topic: HelpTopic) -> &'static str {
    match topic {
        HelpTopic::Root => ROOT_HELP,
        HelpTopic::Admit => ADMIT_HELP,
        HelpTopic::Artifact => ARTIFACT_HELP,
        HelpTopic::Benchmark => BENCHMARK_HELP,
        HelpTopic::Check => CHECK_HELP,
        HelpTopic::Daemon => crate::daemon::DAEMON_HELP_TEXT,
        HelpTopic::DriverAbi => crate::driver_abi::HELP_TEXT,
        HelpTopic::EvidenceIndex => EVIDENCE_INDEX_HELP,
        HelpTopic::EvidenceRail => EVIDENCE_RAIL_HELP,
        HelpTopic::Fingerprint => FINGERPRINT_HELP,
        HelpTopic::Fix => FIX_HELP,
        HelpTopic::Guard => crate::guard::HELP_TEXT,
        HelpTopic::Lsp => crate::daemon::LSP_HELP_TEXT,
        HelpTopic::Mcp => MCP_HELP,
        HelpTopic::IdeConfig => IDE_CONFIG_HELP,
        HelpTopic::Init => INIT_HELP,
        HelpTopic::Migrate => MIGRATE_HELP,
        HelpTopic::Object => OBJECT_HELP,
        HelpTopic::ProviderManifest => PROVIDER_MANIFEST_HELP,
        HelpTopic::Prove => PROVE_HELP,
        HelpTopic::ProofRef => PROOF_REF_HELP,
        HelpTopic::Requirements => REQUIREMENTS_HELP,
        HelpTopic::Roadmap => ROADMAP_HELP,
        HelpTopic::Seams => SEAMS_HELP,
        HelpTopic::Transcript => TRANSCRIPT_HELP,
    }
}

const ROOT_HELP: &str = "Octet operator commands

Usage:
  cargo octet admit --profile deterministic-core --closure [--policy PATH] [--kamacite-effect-profile PATH] [--artifact-dir PATH] [SCOPE] -- --target TARGET [CARGO_CHECK_ARGS]
  cargo octet admit verify --artifact-dir PATH [--auth-policy PATH --auth-evidence PATH] [--output-format human|json]
  cargo octet artifact verify --artifact-dir PATH [--output-format human|json] [--emit-valence-provenance PATH]
  cargo octet benchmark experiment (--input PATH | --execute | --verify [--artifact PATH]) [--profile ID] [--workspace-root PATH] [--artifact-dir PATH] [--output-format human|json]
  cargo octet check [SCOPE] [--profile robust|bounded-systems|deterministic-core] [--config PATH] [--deny-config PATH] [--baseline PATH | --baseline-dir DIR] [--write-baseline PATH | --write-baseline-dir DIR] [--message-format human|short|json|json-diagnostic-rendered-ansi|json-render-diagnostics] [--strict-driver-abi] [--function-addresses off|observe|warn|deny] [--function-address-path PATH] [-- CARGO_CHECK_ARGS]
  cargo octet daemon --socket PATH [--repo DIR] [--quantity-receipt PATH] [--domain-receipt PATH] [--mneme-guards PATH]
  cargo octet driver-abi [--lint-lib PATH] [--json | --output-format human|json] [--strict | --strict-driver-abi] [--stamp PATH]
  cargo octet evidence collect --rail RAIL --input PATH --artifact-dir PATH [--output-format human|json]
  cargo octet evidence-index render --payload-commit HASH --capture-time RFC3339
  cargo octet evidence-index check [--page PATH]
  cargo octet evidence-index codebase build --artifact PATH [--artifact-dir DIR] [--output PATH] [--advisory]
  cargo octet evidence-index codebase query --index PATH --identity ID
  cargo octet evidence-index codebase html --index PATH [--output PATH]
  cargo octet fingerprint [--check|--update|--diff] [PATHS...]
  cargo octet fix --plan PATH [--root PATH] [--dry-run] [--output-format human|json]
  cargo octet guard [PATHS...] [--changed-only] [--diff-base REV] [--stdin] [--pure-core] [--kamacite-receipt PATH]... [--quantity-receipt PATH]... [--daemon-socket PATH] [--fix] [--fail-on-findings] [--fail-on-errors] [--output-format human|json]
  cargo octet lsp [--repo DIR] [--quantity-receipt PATH] [--domain-receipt PATH] [--mneme-guards PATH]
  cargo octet mcp
  cargo octet ide-config --editor rust-analyzer|vscode|helix|zed [--profile robust|bounded-systems|deterministic-core|workspace] [--output-format human|json]
  cargo octet init [--repo PATH] [--profile robust|bounded-systems|deterministic-core] [--dry-run] [--force] [--output-format human|json]
  cargo octet migrate <start|status|apply-safe> [--manifest PATH]
  cargo octet migrate session plan|status|verify --session PATH [--output-format human|json]
  cargo octet migrate session apply --session PATH --operation-manifest PATH [--dry-run]
  cargo octet object emit|check|update [--function NAME] [PATHS...]
  cargo octet object diff --old OLD.json --new NEW.json [--pointer-manifest PATH]
  cargo octet object pointer set --manifest PATH --name NAME --hash HASH --objects OBJECTS.json --receipt PATH
  cargo octet object pointer validate --manifest PATH --objects OBJECTS.json
  cargo octet object bundle export --objects OBJECTS.json [--pointers POINTERS.json] --output BUNDLE.json --replay-command CMD
  cargo octet object corpus receipt --output RECEIPT.json [PATHS...]
  cargo octet object corpus check --receipt RECEIPT.json [PATHS...]
  cargo octet object corpus caveats [--output-format human|json] [PATHS...]
  cargo octet object corpus contract [--output-format human|json]
  cargo octet object supplement fixtures --family hir --spike rustc-hir-fixture [--output-format human|json]
  cargo octet object supplement fixtures --family thir --spike rustc-thir-fixture [--output-format human|json]
  cargo octet object supplement fixtures --family mir --spike rustc-mir-fixture [--output-format human|json]
  cargo octet object supplement emit --family hir|thir|mir [--spike rustc-hir-fixture|rustc-thir-fixture|rustc-mir-fixture] [--fixture-shape checked-arithmetic|branch-control-flow|call-return] [--function NAME] [PATHS...]
  cargo octet object supplement check --family hir|thir|mir [--spike rustc-hir-fixture|rustc-thir-fixture|rustc-mir-fixture] [--fixture-shape checked-arithmetic|branch-control-flow|call-return] --receipt RECEIPT.json [--function NAME] [PATHS...]
  cargo octet provider-manifest export --driver PATH --lint-library PATH --config PATH [--standards-policy PATH]
  cargo octet provider-manifest validate --manifest PATH
  cargo octet prove --candidates [--source PATH] [--proof-cards PATH] [--proof-ref PATH] [--trust-boundary PATH] [--json]
  cargo octet prove --policy-artifacts-dir PATH --source PATH [--artifact-dir artifacts/octet-proofs] [--rail POLICY[#rail-N]] [--list] [--explain] [--output-format human|json]
  cargo octet prove --record-negative-check --proof-cards PATH --mutant-cards PATH --proof-or-property-id ID --mutant-source PATH --verifier-evidence PATH [--output PATH]
  cargo octet proof-ref validate --proof-cards PATH --ref PATH [--output-format human|json]
  cargo octet proof-ref scaffold --proof-cards PATH --proof-or-property-id ID --reference-id ID --consumer-context TEXT --consumer-source PATH --anchor TEXT [--output PATH]
  cargo octet requirements check --contract PATH --evidence PATH [--source-root PATH] [--artifact-base PATH] [--output PATH] [--output-format human|json]
  cargo octet requirements verify --contract PATH --evidence PATH --decision PATH [--source-root PATH] [--artifact-base PATH] [--output-format human|json]
  cargo octet requirements freshness --contract PATH --index PATH [--output-format human|json]
  cargo octet roadmap <artifact|capsule|ability|pointer|session|pure-cache> ...
  cargo octet seams [PATHS...] [--output-format human|json|sarif] [--min-tokens N] [--include-tests] [--include-same-repo|--cross-repo-only] [--fleet-index PATH] [--algo-equiv] [--semantic-drift] [--rust-nickel-drift] [--nickel-drift] [--ban-raw-domain-validators] [--ban-raw-domain-strings] [--kamacite-receipt PATH] [--emit-rustfix PATH] [--mir-json PATH] [--diff-base REV] [--changed-only] [--cache-dir PATH] [--no-cache] [--fail-on-seams]
  cargo octet transcript <PATH>
  cargo octet --version

Release smoke surfaces: fingerprint identity review, migrate manifests, check --cache lint-cache status, effect-summary output in summaries/artifacts, and transcript structure checks.

Nix: nix run path:/path/to/octet#cargo-octet -- check
";

const ADMIT_HELP: &str = "cargo octet admit

Commands:
  cargo octet admit --profile deterministic-core --closure [--policy octet-effect-closure.json] [--kamacite-effect-profile PATH] [--artifact-dir target/octet-admission] [SCOPE] -- --target TARGET [CARGO_CHECK_ARGS]
  cargo octet admit verify --artifact-dir PATH [--auth-policy PATH --auth-evidence PATH] [--output-format human|json]

Runs the existing deterministic-core check first, then computes conservative selected source-token effect closure under exact reviewed call summaries. An explicit Cargo target is required to exclude ambient target ambiguity. Unknown effects, opaque constructs, stale function identities, forbidden role edges, and unadmitted or identity-mismatched calls fail closed. Verification checks stored BLAKE3 artifact integrity without rerunning Cargo. The opt-in --auth-policy and --auth-evidence inputs verify detached Ed25519 signatures, producer authorization, and consumer-supplied key currentness through the pinned artifact-auth crates; both flags are required together, and neither input may come from inside the candidate artifact directory. Unsigned verification remains the default and keeps its integrity-only non-claim.

The optional --kamacite-effect-profile PATH input runs after direct checks and effect closure pass. It compares admitted closure evidence with one frozen Kamacite effect-summary compatibility projection and writes a non-authoritative handoff. It does not invoke Kamacite, change default admission, or grant consumer, publication, or runtime authority.

V1 does not claim complete Rust name resolution, macro or trait-dispatch completeness, MIR call-graph completeness, dependency implementation verification, runtime reachability or ordering, panic freedom, semantic determinism, whole-program correctness, compiler correctness, or release eligibility. A passing Kamacite comparison records bounded agreement only; it does not prove semantic determinism, runtime reachability, handler correctness, replay truth, property satisfaction, or release eligibility.
";

const ARTIFACT_HELP: &str = "cargo octet artifact verify

Options: --artifact-dir PATH, --output-format human|json, --emit-valence-provenance PATH.

Verifies a saved cargo octet check/prove artifact directory or a log-only evidence-log-manifest.json directory without mutating it. The verifier recomputes BLAKE3 hashes, validates provenance coverage, verifies raw log artifacts, rejects stale sidecars, and reports deterministic human or JSON output. The optional Valence provenance export is written only after verification succeeds, and only to a path outside the artifact directory.
";

const BENCHMARK_HELP: &str = "cargo octet benchmark experiment

Usage:
  cargo octet benchmark experiment --input PATH [--profile ID] [--artifact-dir PATH] [--output-format human|json]
  cargo octet benchmark experiment --execute [--profile ID] [--workspace-root PATH] [--artifact-dir PATH] [--output-format human|json]
  cargo octet benchmark experiment --verify [--artifact PATH] [--profile ID] [--output-format human|json]

Runs the opt-in cross-tool experiment contract. Recorded mode consumes a retained observation file; execute mode performs bounded local probes and adoption measurements. The experiment keeps architecture detection, assurance behavior, and adoption cost separate, computes precision and recall only on declared comparable subsets, retains raw observations and unsuccessful runs, freezes adjudicated expected outcomes before candidate output, and verifies every derived artifact field from retained inputs. The same-command benchmark comparator remains stricter and rejects unequal command arguments.

Unavailable tools are recorded as unavailable/unsupported, never clean evidence. Execute mode can establish local scope and timing only for the tools actually present; it does not prove correctness, universal detection, complete Rust coverage, or release eligibility.
";

const CHECK_HELP: &str = "cargo octet check

Options: --profile robust|bounded-systems|deterministic-core, --config PATH, --deny-config PATH, --output-format human|json|sarif, --message-format human|short|json|json-diagnostic-rendered-ansi|json-render-diagnostics, --artifact-dir PATH, --baseline PATH, --baseline-dir DIR, --write-baseline PATH, --write-baseline-dir DIR, --cache, --strict-driver-abi, --function-addresses off|observe|warn|deny, --function-address-path PATH, --function-address-baseline PATH.

Strict profiles activate reviewed deny-level lint floors and minimum function-address modes. They validate direct source-shape policy only; they do not prove transitive effects, whole-program correctness, or release eligibility. Artifacts include summary.txt effect-summary output, findings JSON/SARIF, cache_status fields when --cache enables the lint-cache, and optional function-address diagnostics for gradual content-address adoption.
";

const EVIDENCE_INDEX_HELP: &str = "cargo octet evidence-index

Subcommands:
  render --payload-commit HASH --capture-time RFC3339
  check [--page docs/current-head-valence-evidence.md] [--payload-commit HASH] [--capture-time RFC3339]
  codebase build --artifact PATH [--artifact-dir DIR] [--output PATH] [--advisory]
  codebase query --index PATH --identity ID
  codebase html --index PATH [--output PATH]

Renders or checks the generated current-head Valence evidence Markdown index. Check mode fails closed on stale payload, missing rail/pass signal, or weakened non-claim boundaries.

The codebase subcommands build a deterministic, content-addressed review index over existing Octet evidence artifacts, query it by stable identity, and render static local HTML. The generated index proves artifact identity and linkage only; it is not a correctness, semantic-equivalence, complete-dependency-closure, distributed-execution, or remote-code-mobility proof.
";

const EVIDENCE_RAIL_HELP: &str = "cargo octet evidence collect

Options: --rail dependency-audit|clippy-co-reporting|ast-grep|wasm-artifact|charon-semantic|dependency-trust|api-stability|dynamic-evidence|sarif-import|release-supply-chain|mutation-testing|coverage-baseline|kani-model-check|hegel-property|z4-solver|verifier-fixture|binary-debug-map, --input PATH or --run, --artifact-dir PATH, --workspace-root PATH, --config PATH, --baseline PATH, --profile NAME, --command COMMAND, --debug-companion PATH, --function-address-artifact PATH, --requirement-refs PATH, --parent-artifact PATH, --external-report PATH, --locked, --update-advisory-database, --output-format human|json.

Collects optional non-starter evidence from external tools or saved tool output into a Rust-owned evidence-rail receipt, summary, and provenance bundle. Clippy run mode selects the shipped checked restriction catalog with `--profile production-safety|canonical-determinism|shell-boundary-inventory`; `--config PATH` may supply another checked catalog. It constructs fixed workspace/all-target argv and rejects arbitrary command authority; the blanket `clippy::restriction` group is unsupported. The ast-grep run mode requires a checked generated profile and rejects arbitrary command authority. The wasm-artifact rail requires exact `--input` bytes plus `--config` and `--profile`, never executes the artifact, and embeds JSON/SARIF findings in a self-verifiable exact-byte bundle. SpaceWasm profiles may link identity-verified Mantle, ChaosControl, or Molten observations with repeated `--external-report`; linked observations remain recorded-only and cannot change static conformance. The charon-semantic rail requires the shipped profile, reuses the pinned network-denied Charon stage, rejects arbitrary command authority, and records optional source/token comparisons without merging authority. The `cargo-fuzz-libfuzzer` dynamic profile binds the generated Nickel registry, fixed argv, bounded corpus identities, crash roles, replay argv, and transcript-only non-claims; it rejects arbitrary `--command` input. The `sarif-import` rail accepts only checked local producer profiles and preserves raw and normalized identities without running a scanner. Hegel run mode requires the checked `octet-pure-core-laws-v1` producer profile, uses a fixed command and dedicated bounded summary, and rejects `--command`. Legacy Hegel v1 import remains available. Z4 and verifier-fixture run modes require explicit commands and never bootstrap their tools automatically. These rails are complementary to cargo octet check; they do not upgrade validation evidence into formal proof.

SARIF import remains `--rail sarif-import --profile codeql-local|semgrep-local --config standards/sarif/profiles.json --input PATH`. Bounded local producer execution is opt-in: `--rail sarif-import --profile codeql-exec-local|semgrep-exec-local --config standards/sarif/producers.json --run`. Producer execution rejects `--input`, `--command`, `--baseline`, `--external-report`, `--parent-artifact`, `--debug-companion`, `--function-address-artifact`, and `--requirement-refs`; the shipped profiles pin executable, rules/query packs, source scope, fixed argv, limits, and non-claims. `sarif-producer-execution.json` records the executable/rules/source/argv/outcome/raw-report bindings, and CodeQL database creation and analysis are recorded separately with a database sidecar bound to source, build configuration, and query packs. A missing tool is `unsupported`, never clean evidence. The shipped producer pins are declarative in this environment; tests use an explicitly labeled test-only scanner fixture.
";

const FINGERPRINT_HELP: &str = "cargo octet fingerprint

Modes (mutually exclusive; default --check): --check, --write, --update, --diff. Use --review-manifest PATH to save review records. Fingerprint receipts use stable semantic identity and BLAKE3 hashes.
";

const IDE_CONFIG_HELP: &str = "cargo octet ide-config

Usage:
  cargo octet ide-config --editor rust-analyzer|vscode|helix|zed [--profile robust|bounded-systems|deterministic-core|workspace] [--output-format human|json]

Emits deterministic editor configuration wiring rust-analyzer's check.overrideCommand to `cargo octet check --profile <profile> --message-format=json-diagnostic-rendered-ansi`, alongside `cargo octet lsp` for instant <2ms diagnostics and quick-fixes.
";

const MIGRATE_HELP: &str = "cargo octet migrate

Subcommands:
  start [--profile NAME] [--manifest PATH] [--output-format human|json]
  status|apply-safe [--manifest PATH] [--output-format human|json]
  session plan|status|verify --session PATH [--output-format human|json]
  session apply --session PATH --operation-manifest PATH [--dry-run] [--output-format human|json]

Flags outside the selected subcommand and SARIF output are rejected before any file is read or written.

Migration manifests and structured migration sessions are deterministic and safe-reviewable before applying. Session plan/status/verify are non-mutating; session apply writes a pre-write operation manifest for selected safe record-only operations and preserves non-claims about semantic equivalence and correctness.
";

const OBJECT_HELP: &str = "cargo octet object

Subcommands:
  emit [--function NAME] [PATHS...] --output-format human|json
  check [--function NAME] [PATHS...] --output-format human|json
  update [--function NAME] [PATHS...] --output-format human|json
  diff --old OLD.json --new NEW.json [--pointer-manifest PATH] --output-format human|json
  pointer set --manifest PATH --name NAME --hash HASH --objects OBJECTS.json --receipt PATH
  pointer validate --manifest PATH --objects OBJECTS.json
  bundle export --objects OBJECTS.json [--pointers POINTERS.json] --output BUNDLE.json --replay-command CMD
  corpus receipt --output RECEIPT.json [PATHS...]
  corpus check --receipt RECEIPT.json [PATHS...] --output-format human|json
  corpus caveats [PATHS...] --output-format human|json
  corpus contract --output-format human|json
  supplement fixtures --family hir --spike rustc-hir-fixture --output-format human|json
  supplement fixtures --family thir --spike rustc-thir-fixture --output-format human|json
  supplement fixtures --family mir --spike rustc-mir-fixture --output-format human|json
  supplement emit --family hir|thir|mir [--spike rustc-hir-fixture|rustc-thir-fixture|rustc-mir-fixture] [--fixture-shape checked-arithmetic|branch-control-flow|call-return] [--function NAME] [PATHS...] --output-format human|json
  supplement check --family hir|thir|mir [--spike rustc-hir-fixture|rustc-thir-fixture|rustc-mir-fixture] [--fixture-shape checked-arithmetic|branch-control-flow|call-return] --receipt RECEIPT.json [--function NAME] [PATHS...] --output-format human|json

Function objects are source-token review/provenance evidence. HIR/MIR supplements attach to v1 identity; THIR default supplements are fail-closed unsupported-planned evidence, with only selected rustc-thir-fixture and rustc-mir-fixture cases reporting pilot-supported. Supplements are not correctness proofs.
";

const PROVIDER_MANIFEST_HELP: &str = "cargo octet provider-manifest

Subcommands:
  export --driver PATH --lint-library PATH --config PATH [--standards-policy PATH] [--rustc PATH] [--profile NAME] [--required-lint NAME]
  validate --manifest PATH

Exports or validates the deterministic Octet compiler-policy provider manifest consumed by downstream build systems such as Mantle. The manifest identifies the Dylint driver, Octet lint library, lint config, optional standards policy artifact, compatible rustc identity, required environment, waiver contract, and bounded non-claims. Each --required-lint must name an Octet lint, bare or `tigerstyle::`-qualified; the manifest records the bare name and validation rejects unknown names. Lints the selected config section turns off, through `disabled_lints` or a `lint_levels` entry of `allow`, are recorded in `disabled_lints`, and validation rejects any required lint among them.
";

const PROVE_HELP: &str = "cargo octet prove

Modes:
  --candidates [--source PATH] [--proof-cards PATH] [--proof-ref PATH] [--trust-boundary PATH] [--json]
      Lists Tiger Style allowances and waivers without a validated proof-ref, grouped by lint,
      with the existing rail mapped to the lint when one exists. Ranking uses lint severity and
      trust-boundary membership from the trust-boundary document. Validated references drop off
      the list. This mode runs no verifier and emits no formal_proof provenance.
  --record-negative-check --proof-cards PATH --mutant-cards PATH --proof-or-property-id ID --mutant-source PATH --verifier-evidence PATH [--output PATH]
      Compares a baseline proof-card deck with a mutant-run deck and records the result in the
      card. `--verifier-evidence` supplies typed baseline and mutant verifier outcomes, rejection
      attribution, source/deck identities, mutation identity, and optional retained raw output.
      A positive `property_demonstrated` result requires a passing baseline and a mutant rejection
      attributed to the named obligation; compile errors, crashes, timeouts, missing evidence, or
      an unrelated failure are inconclusive. A rail that still passes against the mutant is
      `property_not_demonstrated`. Without verifier evidence, the recorder is inconclusive.
      `--mutant-source` must match the evidence mutant source path; the baseline source path comes
      from the evidence baseline run. Retained artifacts are recomputed during `proof-ref`
      validation rather than trusting the annotated status.

Run options: --registry PATH or --policy-artifacts-dir PATH, --source PATH (repeatable), --family NAME, --rail POLICY[#rail-N], --artifact-dir PATH (default artifacts/octet-proofs), --raw-log-retention bundle|build-log, --list, --explain, --output-format human|json.

Runs selected standards proof rails through argv-based commands, writes structured proof receipts under the artifact directory, emits formal_proof provenance only for validated receipts with verifier identity and proof artifact identity, and keeps ordinary cargo octet check behavior unchanged. Use --rail to narrow selection to one policy or property ID, --list to show selected rails without executing them, and --explain to prefix failure diagnostics with remediation context.

--raw-log-retention bundle (default) writes each rail's captured stdout/stderr to proofs/*.stdout|stderr, lists them in evidence-log-manifest.json and hashes them in the bundle. --raw-log-retention build-log instead streams the same raw capture to cargo-octet's stderr, framed per rail, stage and stream, and keeps it out of the bundle: no log files, no evidence-log-manifest.json, and nothing in the bundle hashes the raw text. status.json and summary.txt then record raw_log_retention: build-log and a non-claim that the raw logs are in the build log and are not bound by the bundle identity. Checks that consume the capture (pass signals, truncation flags, exit statuses, the Aeneas sorry scan and axiom check) still run on the in-memory capture and their verdicts stay in the receipt.
";

const PROOF_REF_HELP: &str = "cargo octet proof-ref

Commands:
  validate --proof-cards PATH --ref PATH [--output-format human|json]
  scaffold --proof-cards PATH --proof-or-property-id ID --reference-id ID --consumer-context TEXT --consumer-source PATH --anchor TEXT [--output PATH]

Validates a Rust-owned ProofEvidenceRef JSON record against a saved proof-cards.json deck and, when the reference names consumer_source_path/consumer_source_blake3/consumer_source_anchor fields, checks that source/comment anchor too. Scaffold reads a proof card and anchored consumer source to emit ready JSON without rerunning Verus. This command set does not emit formal_proof provenance and does not introduce a consumer-implementable Verified trait.
";

const REQUIREMENTS_HELP: &str = "cargo octet requirements

Commands:
  check --contract PATH --evidence PATH [--source-root PATH] [--artifact-base PATH] [--output PATH] [--output-format human|json]
  verify --contract PATH --evidence PATH --decision PATH [--source-root PATH] [--artifact-base PATH] [--output-format human|json]
  freshness --contract PATH --index PATH [--output-format human|json]

Evaluates a reviewed, Nickel-authored requirement contract against retained evidence. Each clause carries a stable ID, reviewed specification identity, implementation scope, disposition, allowed evidence, required negative controls, and explicit exclusions. Formal-proof clauses require a passing proof card with matching scope, source identities, retained artifact hashes, and provider evidence; empirical checks cannot satisfy a formal-proof requirement. Assumptions are bound to an identity, trusted boundary, and required empirical evidence. A decision is recomputable from the same contract and evidence without an AI model or hosted provider.

--source-root names the reviewed checkout. Proof decks and their artifact roots resolve under it by default; --artifact-base names the realized producer output instead, so retained evidence can use relative locators (for example deck `artifacts/proof-cards.json` and artifact root `.`). A relative locator must stay inside that base: empty, root, prefix, and `..` components are refused. Absolute locators keep resolving exactly as before, with or without the flag, and the base path is never recorded in the decision, so identical producer outputs in different directories yield the same decision bytes.

Freshness consumes the same contract as its required-obligation inventory and compares it with an evidence codebase index. It reports current, stale_binding, missing, failed, unsupported, and incomplete outcomes, shows old/new bindings, and uses bounded typed traversal for related records. Shared labels and content identity establish relatedness only; they never establish causal dependency or proof support. This command never executes providers.
";

const ROADMAP_HELP: &str = "cargo octet roadmap

Unison-inspired agent roadmap fixtures: content-addressed artifacts, ability manifests, name-to-hash pointers, typed session records, structured todos, and pure-result cache receipts.

Actions:
  artifact store|inspect|replay
  capsule capture|inspect|replay (replay: --observed PATH or --execute [--inputs PATH] [--receipt PATH])
  ability registry|summary|enforce
  pointer set|inspect|rollback
  session check|migrate|todo
  pure-cache check
";

const FIX_HELP: &str = "cargo octet fix --plan PATH [--root PATH] [--dry-run] [--output-format human|json]

Options: --plan PATH, --root PATH, --dry-run, --output-format human|json.

Atomically applies a validated `octet.seams.rustfix-plan.v1` JSON replacement plan under --root (default `.`). Fails closed on unknown schema, path traversal outside --root, symlinks, out-of-bounds byte offsets, overlapping spans, or syntax errors in modified `.rs` (checked with `syn::parse_file`) or `.ncl` (checked with `vein_core::nickel_drift::validate_nickel_syntax`) files before writing any file. With --dry-run, validates all edits in memory and emits the deterministic `octet.fix.v1` report without modifying disk.
";

const INIT_HELP: &str = "cargo octet init [--repo PATH] [--profile robust|bounded-systems|deterministic-core] [--dry-run] [--force] [--output-format human|json]

Initializes a Rust repository for Octet by generating a profile-tuned `dylint.toml` and ensuring `[workspace.metadata.octet]` (or `[package.metadata.octet]`) is present in `Cargo.toml`.

Options:
  --repo PATH          Repository root containing `Cargo.toml` (default: `.`)
  --profile PROFILE    Profile: `robust` (default), `bounded-systems`, or `deterministic-core`
  --dry-run            Report planned changes without writing files
  --force              Overwrite an existing `dylint.toml`
  --output-format FMT  Output format: `human` (default) or `json`
";

const SEAMS_HELP: &str = "cargo octet seams [PATHS...]

Options: --output-format human|json|sarif, --min-tokens N, --include-tests, --include-same-repo, --cross-repo-only, --fleet-index PATH, --algo-equiv, --semantic-drift, --rust-nickel-drift, --nickel-drift, --ban-raw-domain-validators, --ban-raw-domain-strings, --kamacite-receipt PATH, --emit-rustfix PATH, --mir-json PATH, --diff-base REV, --changed-only, --cache-dir PATH, --no-cache, --fail-on-seams.

Finds duplicated Rust code seams with vein-core: exact normalized-AST clones (vein/exact-clone), clones differing only in literal values (vein/literal-clone), near clones (vein/near-clone), struct/enum/trait declarations with identical structural shapes (vein/type-shape-clone), when --fleet-index PATH is given, duplicates of owned fleet leaf-crate helpers (vein/fleet-leaf-duplicate) with 1-line delegation suggestions, when --algo-equiv is given, non-syntactic algorithmically equivalent pure Rust functions via bounded e-graph saturation (vein/algo-equiv), when --semantic-drift is given, same-domain pure Rust functions that semantically diverge from their canonical family (vein/semantic-drift), when --rust-nickel-drift is given, domain-aligned Nickel contract predicates (.ncl) that may semantically diverge from paired pure Rust validators (vein/rust-nickel-drift), when --nickel-drift is given, domain-aligned Nickel anchored regex contracts (.ncl) that are strictly weaker than or incomparable with their canonical counterpart via exact DFA language inclusion with counterexample witnesses (vein/nickel-drift), when --ban-raw-domain-validators is given (or when --fleet-index registers canonical domain validators), ad-hoc `&str -> bool` functions re-implementing or weakening canonical domain validators (octet.seams.raw_domain_validator) with structured quick-fix spans, when --ban-raw-domain-strings or --kamacite-receipt PATH is given, public struct fields and public function parameters using raw string types for registered domain boundary names (octet.seams.raw_domain_string_field) with exact UTF-8 byte-span quick fixes (and optional --emit-rustfix PATH deterministic fix plan), and when --mir-json PATH is given, MIR-level cross-crate equivalences via vein-core's MIR bridge (vein/mir-equiv). Each PATH is one repository or crate directory (default `.`). One path compares units within it (--include-same-repo); two or more compare only across paths (--cross-repo-only). Either flag overrides that default.

The walk reads `.rs` files (plus `.ncl` files when --rust-nickel-drift or --nickel-drift is enabled) in sorted order and skips hidden entries (including `.git`), symlinks, `target`, `vendor`, `node_modules`, `result`, and `result-*` directories, and, without --include-tests, `tests`, `benches`, `examples`, and `fixtures` directories plus `#[cfg(test)]` code. Files larger than 2 MiB or not UTF-8 are skipped and listed; more than 20000 source files in total or 64 directory levels below a path fail closed. --min-tokens sets the minimum normalized tokens per code unit (vein default 45). Human and JSON output list one diagnostic per clone side; SARIF output is the vein SARIF 2.1.0 log. --fail-on-seams exits 1 when any seam is found.

Findings are structural similarity evidence for review; they do not prove semantic equivalence or that a shared abstraction is correct.
";

const MCP_HELP: &str = "cargo octet mcp

Run the read-only JSON-RPC 2.0 stdio MCP server exposing T-0 shift-left tools:
  - octet_policy_brief
  - octet_guard_source
  - octet_check_import
  - octet_seams_summary
";

const TRANSCRIPT_HELP: &str = "cargo octet transcript <PATH>

Checks transcript structure for docs-example and release smoke artifacts: every fence closes, fences with `$ ` command lines use octet-transcript, slotcar-transcript, console, or sh, and the transcript has at least one `$ ` command line and one `=> ` expected-output line. Records the transcript BLAKE3 identity. It does not run commands or compare their output.
";

enum RequirementAction {
    Check,
    Verify,
    Freshness,
}
// Flag parsing is one linear match over the subcommand's flags; splitting it would hide which flags
// the command accepts.
fn parse_mcp(args: &[String]) -> Result<(), String> {
    if let Some(unexpected) = args.first() {
        return Err(format!("unexpected argument `{unexpected}` for `cargo octet mcp`"));
    }
    Ok(())
}

fn parse_requirements(args: &[String]) -> Result<RequirementsArgs, String> {
    let (action, mode, rest) = match args.first().map(String::as_str) {
        Some("check") => (RequirementAction::Check, "check", &args[1..]),
        Some("verify") => (RequirementAction::Verify, "verify", &args[1..]),
        Some("freshness") => (RequirementAction::Freshness, "freshness", &args[1..]),
        Some(other) => {
            return Err(format!(
                "unknown requirements subcommand `{other}`; expected `check`, `verify`, or `freshness`"
            ));
        }
        None => return Err("missing requirements subcommand; expected `check`, `verify`, or `freshness`".to_owned()),
    };
    let mut contract = None;
    let mut evidence = None;
    let mut decision = None;
    let mut index = None;
    let mut source_root = PathBuf::from(".");
    let mut artifact_base = None;
    let mut has_source_root = false;
    let mut output = None;
    let mut output_format = OutputFormat::Human;
    let mut position = 0;
    while position < rest.len() {
        let arg = &rest[position];
        let (flag, inline_value) =
            arg.split_once('=').map_or((arg.as_str(), None), |(flag, value)| (flag, Some(value)));
        match flag {
            "--contract" => contract = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?)),
            "--evidence" => evidence = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?)),
            "--decision" => decision = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?)),
            "--index" => index = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?)),
            "--source-root" => {
                source_root = PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?);
                has_source_root = true;
            }
            "--artifact-base" => {
                artifact_base = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?));
            }
            "--output" => output = Some(PathBuf::from(requirement_value(rest, &mut position, flag, inline_value)?)),
            "--output-format" | "--format" => {
                output_format = parse_output_format(&requirement_value(rest, &mut position, flag, inline_value)?)?;
            }
            other => {
                return Err(format!(
                    "unsupported requirements {mode} argument `{other}`; expected --contract, --evidence, --decision, --index, --source-root, --artifact-base, --output, or --output-format"
                ));
            }
        }
        position += 1;
    }
    let contract = contract.ok_or_else(|| format!("requirements {mode} requires `--contract PATH`"))?;
    let mode = match action {
        RequirementAction::Check => RequirementsMode::Check(RequirementsCheckArgs {
            contract,
            evidence: evidence.ok_or_else(|| "requirements check requires `--evidence PATH`".to_owned())?,
            source_root: source_root.clone(),
            artifact_base: artifact_base.clone(),
            output,
            output_format,
        }),
        RequirementAction::Verify => RequirementsMode::Verify(RequirementsVerifyArgs {
            contract,
            evidence: evidence.ok_or_else(|| "requirements verify requires `--evidence PATH`".to_owned())?,
            decision: decision.ok_or_else(|| "requirements verify requires `--decision PATH`".to_owned())?,
            source_root: source_root.clone(),
            artifact_base,
            output_format,
        }),
        RequirementAction::Freshness => RequirementsMode::Freshness(RequirementsFreshnessArgs {
            contract,
            index: index.ok_or_else(|| "requirements freshness requires `--index PATH`".to_owned())?,
            source_root: has_source_root.then_some(source_root),
            output_format,
        }),
    };
    Ok(RequirementsArgs { mode })
}

fn requirement_value(
    args: &[String],
    position: &mut usize,
    flag: &str,
    inline: Option<&str>,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    let next = position.checked_add(1).ok_or_else(|| format!("argument index overflow after `{flag}`"))?;
    let value = args.get(next).cloned().ok_or_else(|| format!("missing value after `{flag}`"))?;
    *position = next;
    Ok(value)
}

fn parse_admission(args: &[String], command_line: String) -> Result<AdmissionArgs, String> {
    const DEFAULT_ARTIFACT_DIR: &str = "target/octet-admission";
    const DEFAULT_POLICY_PATH: &str = crate::effect_closure::WORKSPACE_POLICY_FILE;

    if args.first().is_some_and(|arg| arg == "verify") {
        return parse_admission_verify(&args[1..], command_line);
    }

    let mut state = AdmissionParseState {
        profile: None,
        closure: false,
        policy: PathBuf::from(DEFAULT_POLICY_PATH),
        kamacite_effect_profile: None,
        semantic_effect_profile: None,
        artifact_dir: PathBuf::from(DEFAULT_ARTIFACT_DIR),
        output_format: OutputFormat::Human,
        scope_args: Vec::new(),
        cargo_check_args: None,
    };
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            state.cargo_check_args = Some(args[index + 1..].to_vec());
            break;
        }
        index += parse_admission_step(args, index, arg, &mut state)?;
    }

    let profile = state
        .profile
        .ok_or_else(|| "effect closure admission requires `--profile deterministic-core`".to_owned())?;
    if !state.closure {
        return Err("effect closure admission requires explicit `--closure`".to_owned());
    }
    if state.output_format == OutputFormat::Sarif {
        return Err("effect closure admission supports human or json output, not SARIF".to_owned());
    }

    Ok(AdmissionArgs {
        mode: AdmissionMode::Run {
            profile,
            closure: state.closure,
            policy: state.policy,
            kamacite_effect_profile: state.kamacite_effect_profile,
            semantic_effect_profile: state.semantic_effect_profile,
            scope_args: state.scope_args,
            cargo_check_args: state.cargo_check_args,
        },
        artifact_dir: state.artifact_dir,
        output_format: state.output_format,
        command_line,
    })
}

struct AdmissionParseState {
    profile: Option<String>,
    closure: bool,
    policy: PathBuf,
    kamacite_effect_profile: Option<PathBuf>,
    semantic_effect_profile: Option<PathBuf>,
    artifact_dir: PathBuf,
    output_format: OutputFormat,
    scope_args: Vec<String>,
    cargo_check_args: Option<Vec<String>>,
}

fn parse_admission_step(
    args: &[String],
    index: usize,
    arg: &str,
    state: &mut AdmissionParseState,
) -> Result<usize, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;
    match arg {
        "--profile" => {
            if state.profile.is_some() {
                return Err("`--profile` may be provided only once".to_owned());
            }
            state.profile = Some(required_arg_at(args, index, arg)?);
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--closure" => {
            if state.closure {
                return Err("`--closure` may be provided only once".to_owned());
            }
            state.closure = true;
            Ok(1)
        }
        "--policy" => {
            state.policy = PathBuf::from(required_arg_at(args, index, arg)?);
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--kamacite-effect-profile" => {
            if state.kamacite_effect_profile.is_some() {
                return Err("`--kamacite-effect-profile` may be provided only once".to_owned());
            }
            state.kamacite_effect_profile = Some(PathBuf::from(required_arg_at(args, index, arg)?));
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--semantic-effect-profile" => {
            if state.semantic_effect_profile.is_some() {
                return Err("`--semantic-effect-profile` may be provided only once".to_owned());
            }
            state.semantic_effect_profile = Some(PathBuf::from(required_arg_at(args, index, arg)?));
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--artifact-dir" => {
            state.artifact_dir = PathBuf::from(required_arg_at(args, index, arg)?);
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--output-format" | "--format" => {
            state.output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "-p" | "--package" | "--exclude" => {
            state.scope_args.push(arg.to_owned());
            state.scope_args.push(required_arg_at(args, index, arg)?);
            Ok(FLAG_AND_VALUE_ARGS)
        }
        "--workspace" => {
            state.scope_args.push(arg.to_owned());
            Ok(1)
        }
        _ => parse_admission_inline_flag(arg, state),
    }
}

fn parse_admission_inline_flag(arg: &str, state: &mut AdmissionParseState) -> Result<usize, String> {
    if let Some(value) = arg.strip_prefix("--profile=") {
        if state.profile.is_some() {
            return Err("`--profile` may be provided only once".to_owned());
        }
        if value.is_empty() {
            return Err("missing value after `--profile`".to_owned());
        }
        state.profile = Some(value.to_owned());
    } else if let Some(value) = arg.strip_prefix("--policy=") {
        state.policy = PathBuf::from(value);
    } else if let Some(value) = arg.strip_prefix("--kamacite-effect-profile=") {
        if state.kamacite_effect_profile.is_some() {
            return Err("`--kamacite-effect-profile` may be provided only once".to_owned());
        }
        if value.is_empty() {
            return Err("missing value after `--kamacite-effect-profile`".to_owned());
        }
        state.kamacite_effect_profile = Some(PathBuf::from(value));
    } else if let Some(value) = arg.strip_prefix("--semantic-effect-profile=") {
        if state.semantic_effect_profile.is_some() {
            return Err("`--semantic-effect-profile` may be provided only once".to_owned());
        }
        if value.is_empty() {
            return Err("missing value after `--semantic-effect-profile`".to_owned());
        }
        state.semantic_effect_profile = Some(PathBuf::from(value));
    } else if let Some(value) = arg.strip_prefix("--artifact-dir=") {
        state.artifact_dir = PathBuf::from(value);
    } else if let Some(value) = arg.strip_prefix("--output-format=").or_else(|| arg.strip_prefix("--format=")) {
        state.output_format = parse_output_format(value)?;
    } else {
        return Err(format!("unsupported admission argument `{arg}`"));
    }
    Ok(1)
}

fn parse_admission_verify(args: &[String], command_line: String) -> Result<AdmissionArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;

    let mut artifact_dir = None;
    let mut output_format = OutputFormat::Human;
    let mut auth_policy = None;
    let mut auth_evidence = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--artifact-dir" => {
                artifact_dir = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--output-format" | "--format" => {
                output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
                index += FLAG_AND_VALUE_ARGS;
            }
            "--auth-policy" => {
                if auth_policy.is_some() {
                    return Err("`--auth-policy` may be provided only once".to_owned());
                }
                auth_policy = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--auth-evidence" => {
                if auth_evidence.is_some() {
                    return Err("`--auth-evidence` may be provided only once".to_owned());
                }
                auth_evidence = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            _ if arg.starts_with("--artifact-dir=") => {
                artifact_dir = Some(PathBuf::from(arg.trim_start_matches("--artifact-dir=")));
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ if arg.starts_with("--auth-policy=") => {
                if auth_policy.is_some() {
                    return Err("`--auth-policy` may be provided only once".to_owned());
                }
                auth_policy = Some(PathBuf::from(arg.trim_start_matches("--auth-policy=")));
                index += 1;
            }
            _ if arg.starts_with("--auth-evidence=") => {
                if auth_evidence.is_some() {
                    return Err("`--auth-evidence` may be provided only once".to_owned());
                }
                auth_evidence = Some(PathBuf::from(arg.trim_start_matches("--auth-evidence=")));
                index += 1;
            }
            _ => return Err(format!("unsupported admission verification argument `{arg}`")),
        }
    }
    admission_verification_options(artifact_dir, output_format, auth_policy, auth_evidence, command_line)
}

fn admission_verification_options(
    artifact_dir: Option<PathBuf>,
    output_format: OutputFormat,
    auth_policy: Option<PathBuf>,
    auth_evidence: Option<PathBuf>,
    command_line: String,
) -> Result<AdmissionArgs, String> {
    if auth_policy.is_some() != auth_evidence.is_some() {
        return Err("admission authentication requires both `--auth-policy` and `--auth-evidence`".to_owned());
    }
    if output_format == OutputFormat::Sarif {
        return Err("effect closure admission verification supports human or json output, not SARIF".to_owned());
    }
    Ok(AdmissionArgs {
        mode: AdmissionMode::Verify {
            auth_policy,
            auth_evidence,
        },
        artifact_dir: artifact_dir.ok_or_else(|| "admission verification requires `--artifact-dir PATH`".to_owned())?,
        output_format,
        command_line,
    })
}

fn parse_artifact(args: &[String]) -> Result<ArtifactArgs, String> {
    match args.first().map(String::as_str) {
        Some("verify") => parse_artifact_verify(&args[1..]),
        Some(other) => Err(format!("unknown artifact subcommand `{other}`; expected `verify`")),
        None => Err("missing artifact subcommand; expected `verify`".to_owned()),
    }
}

fn parse_artifact_verify(args: &[String]) -> Result<ArtifactArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;

    let mut artifact_dir = None;
    let mut output_format = OutputFormat::Human;
    let mut emit_valence_provenance = None;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--artifact-dir" => {
                let value = args.get(index + 1).ok_or_else(|| "missing value after `--artifact-dir`".to_owned())?;
                artifact_dir = Some(PathBuf::from(value));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--output-format" | "--format" => {
                let value = args.get(index + 1).ok_or_else(|| format!("missing value after `{arg}`"))?;
                output_format = parse_output_format(value)?;
                index += FLAG_AND_VALUE_ARGS;
            }
            "--emit-valence-provenance" => {
                let value =
                    args.get(index + 1).ok_or_else(|| "missing value after `--emit-valence-provenance`".to_owned())?;
                emit_valence_provenance = Some(PathBuf::from(value));
                index += FLAG_AND_VALUE_ARGS;
            }
            _ if arg.starts_with("--artifact-dir=") => {
                artifact_dir = Some(PathBuf::from(arg.trim_start_matches("--artifact-dir=")));
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ if arg.starts_with("--emit-valence-provenance=") => {
                emit_valence_provenance = Some(PathBuf::from(arg.trim_start_matches("--emit-valence-provenance=")));
                index += 1;
            }
            _ if arg.starts_with('-') => return Err(format!("unsupported artifact verify argument `{arg}`")),
            _ => return Err(format!("unexpected artifact verify path `{arg}`; use `--artifact-dir`")),
        }
    }

    Ok(ArtifactArgs {
        artifact_dir: artifact_dir.ok_or_else(|| "artifact verify requires `--artifact-dir PATH`".to_owned())?,
        output_format,
        emit_valence_provenance,
    })
}

// Flag parsing is one linear match over the subcommand's flags; splitting it would hide which flags
// the command accepts.
fn parse_benchmark_command(args: &[String]) -> Result<CommandArgs, String> {
    if args.first().map(String::as_str) == Some("self-profile") {
        return parse_benchmark_self_profile(&args[1..]).map(CommandArgs::BenchmarkSelfProfile);
    }
    parse_benchmark(args).map(CommandArgs::Benchmark)
}

fn parse_benchmark_self_profile(args: &[String]) -> Result<BenchmarkSelfProfileArgs, String> {
    let mut parsed = BenchmarkSelfProfileArgs {
        profile_config: PathBuf::from("standards/benchmark/self-profile.json"),
        workspace_root: PathBuf::from("."),
        artifact_dir: PathBuf::from("artifacts/octet-self-profile"),
        artifact: None,
        is_compare: false,
        is_verify: false,
        controlled_change: None,
        output_format: OutputFormat::Human,
        driver_path: std::env::var_os("OCTET_UI_DRIVER").map(PathBuf::from),
        lint_library_path: std::env::var_os("OCTET_UI_LIBRARY").map(PathBuf::from),
    };
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let (flag, inline_value) = arg.split_once('=').map_or((arg.as_str(), None), |(f, v)| (f, Some(v)));
        match flag {
            "--profile-config" => {
                parsed.profile_config = PathBuf::from(benchmark_value(args, &mut index, flag, inline_value)?);
            }
            "--workspace-root" => {
                parsed.workspace_root = PathBuf::from(benchmark_value(args, &mut index, flag, inline_value)?);
            }
            "--artifact-dir" => {
                parsed.artifact_dir = PathBuf::from(benchmark_value(args, &mut index, flag, inline_value)?);
            }
            "--artifact" => {
                parsed.artifact = Some(PathBuf::from(benchmark_value(args, &mut index, flag, inline_value)?));
            }
            "--controlled-change" => {
                parsed.controlled_change = Some(PathBuf::from(benchmark_value(args, &mut index, flag, inline_value)?));
            }
            "--output-format" | "--format" => {
                parsed.output_format = parse_output_format(&benchmark_value(args, &mut index, flag, inline_value)?)?;
            }
            "--compare" => {
                if inline_value.is_some() {
                    return Err("`--compare` does not take a value".to_owned());
                }
                parsed.is_compare = true;
            }
            "--verify" => {
                if inline_value.is_some() {
                    return Err("`--verify` does not take a value".to_owned());
                }
                parsed.is_verify = true;
            }
            other => {
                return Err(format!(
                    "unsupported benchmark self-profile argument `{other}`; expected --profile-config, --workspace-root, --artifact-dir, --artifact, --controlled-change, --compare, --verify, or --output-format"
                ));
            }
        }
        index += 1;
    }
    if parsed.output_format == OutputFormat::Sarif {
        return Err("benchmark self-profile supports human or json output, not SARIF".to_owned());
    }
    Ok(parsed)
}

fn parse_benchmark(args: &[String]) -> Result<BenchmarkArgs, String> {
    if args.first().map(String::as_str) != Some("experiment") {
        return Err("unknown benchmark action; expected `experiment`".to_owned());
    }
    let rest = &args[1..];
    let mut experiment = BenchmarkExperimentArgs {
        profile: crate::benchmark::experiment::model::PROFILE_ID.to_owned(),
        input: None,
        execute: false,
        verify: false,
        artifact: None,
        workspace_root: PathBuf::from("standards/benchmark/corpus"),
        artifact_dir: PathBuf::from("artifacts/octet-benchmark"),
        output_format: OutputFormat::Human,
    };
    let mut index = 0;
    while index < rest.len() {
        let arg = &rest[index];
        let (flag, inline_value) =
            arg.split_once('=').map_or((arg.as_str(), None), |(flag, value)| (flag, Some(value)));
        match flag {
            "--profile" => {
                experiment.profile = benchmark_value(rest, &mut index, flag, inline_value)?;
            }
            "--input" => {
                experiment.input = Some(PathBuf::from(benchmark_value(rest, &mut index, flag, inline_value)?));
            }
            "--artifact" => {
                experiment.artifact = Some(PathBuf::from(benchmark_value(rest, &mut index, flag, inline_value)?));
            }
            "--workspace-root" => {
                experiment.workspace_root = PathBuf::from(benchmark_value(rest, &mut index, flag, inline_value)?);
            }
            "--artifact-dir" => {
                experiment.artifact_dir = PathBuf::from(benchmark_value(rest, &mut index, flag, inline_value)?);
            }
            "--output-format" | "--format" => {
                experiment.output_format =
                    parse_output_format(&benchmark_value(rest, &mut index, flag, inline_value)?)?;
            }
            "--execute" => {
                if inline_value.is_some() {
                    return Err("`--execute` does not take a value".to_owned());
                }
                experiment.execute = true;
            }
            "--verify" => {
                if inline_value.is_some() {
                    return Err("`--verify` does not take a value".to_owned());
                }
                experiment.verify = true;
            }
            other => {
                return Err(format!(
                    "unsupported benchmark experiment argument `{other}`; expected --input, --execute, --verify, --artifact, --profile, --workspace-root, --artifact-dir, or --output-format"
                ));
            }
        }
        index += 1;
    }
    validate_benchmark_mode(&experiment)?;
    Ok(BenchmarkArgs { experiment })
}

fn validate_benchmark_mode(experiment: &BenchmarkExperimentArgs) -> Result<(), String> {
    if experiment.execute && experiment.verify {
        return Err("`--execute` and `--verify` are mutually exclusive".to_owned());
    }
    if experiment.verify && experiment.input.is_some() {
        return Err("`--verify` consumes a retained artifact, not `--input`".to_owned());
    }
    if experiment.output_format == OutputFormat::Sarif {
        return Err("benchmark experiment supports human or json output, not SARIF".to_owned());
    }
    Ok(())
}

fn benchmark_value(args: &[String], index: &mut usize, flag: &str, inline: Option<&str>) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    let next = index.checked_add(1).ok_or_else(|| format!("argument index overflow after `{flag}`"))?;
    let value = args.get(next).cloned().ok_or_else(|| format!("missing value after `{flag}`"))?;
    *index = next;
    Ok(value)
}

#[allow(clippy::too_many_lines)]
fn parse_check(args: &[String], command_line: String) -> Result<CheckArgs, String> {
    let mut scope_args = Vec::new();
    let mut cargo_check_args = None;
    let mut profile = None;
    let mut config = None;
    let mut deny_config = None;
    let mut output_format = OutputFormat::Human;
    let mut message_format = None;
    let mut artifact_dir = None;
    let mut baseline = None;
    let mut baseline_dir = None;
    let mut write_baseline = None;
    let mut write_baseline_dir = None;
    let mut cache = false;
    let mut strict_driver_abi = false;
    let mut function_address_mode = crate::function_address::FunctionAddressMode::Off;
    let mut function_address_paths = Vec::new();
    let mut function_address_baseline = None;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            cargo_check_args = Some(args[index + 1..].to_vec());
            break;
        }

        if arg == "--profile" {
            if profile.is_some() {
                return Err("`--profile` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--profile`".to_owned())?;
            profile = Some(value.clone());
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--profile=") {
            if profile.is_some() {
                return Err("`--profile` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--profile`".to_owned());
            }
            profile = Some(value.to_owned());
            index += 1;
        } else if arg == "--config" {
            if config.is_some() {
                return Err("`--config` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--config`".to_owned())?;
            if value.is_empty() {
                return Err("missing value after `--config`".to_owned());
            }
            config = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--config=") {
            if config.is_some() {
                return Err("`--config` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--config`".to_owned());
            }
            config = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--deny-config" {
            if deny_config.is_some() {
                return Err("`--deny-config` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--deny-config`".to_owned())?;
            if value.is_empty() {
                return Err("missing value after `--deny-config`".to_owned());
            }
            deny_config = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--deny-config=") {
            if deny_config.is_some() {
                return Err("`--deny-config` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--deny-config`".to_owned());
            }
            deny_config = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--output-format" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?;
            output_format = parse_output_format(value)?;
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--output-format=") {
            output_format = parse_output_format(value)?;
            index += 1;
        } else if arg == "--message-format" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--message-format`".to_owned())?;
            message_format = Some(CargoMessageFormat::parse(value)?);
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--message-format=") {
            if value.is_empty() {
                return Err("missing value after `--message-format`".to_owned());
            }
            message_format = Some(CargoMessageFormat::parse(value)?);
            index += 1;
        } else if arg == "--artifact-dir" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--artifact-dir`".to_owned())?;
            artifact_dir = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--artifact-dir=") {
            artifact_dir = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--baseline" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--baseline`".to_owned())?;
            baseline = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--baseline=") {
            baseline = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--baseline-dir" {
            if baseline_dir.is_some() {
                return Err("`--baseline-dir` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--baseline-dir`".to_owned())?;
            if value.is_empty() {
                return Err("missing value after `--baseline-dir`".to_owned());
            }
            baseline_dir = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--baseline-dir=") {
            if baseline_dir.is_some() {
                return Err("`--baseline-dir` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--baseline-dir`".to_owned());
            }
            baseline_dir = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--cache" {
            cache = true;
            index += 1;
        } else if arg == "--strict-driver-abi" {
            strict_driver_abi = true;
            index += 1;
        } else if arg == "--function-addresses" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--function-addresses`".to_owned())?;
            function_address_mode = crate::function_address::FunctionAddressMode::parse(value)?;
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--function-addresses=") {
            function_address_mode = crate::function_address::FunctionAddressMode::parse(value)?;
            index += 1;
        } else if arg == "--function-address-path" {
            let value =
                args.get(index + 1).ok_or_else(|| "missing value after `--function-address-path`".to_owned())?;
            function_address_paths.push(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--function-address-path=") {
            function_address_paths.push(PathBuf::from(value));
            index += 1;
        } else if arg == "--function-address-baseline" {
            let value =
                args.get(index + 1).ok_or_else(|| "missing value after `--function-address-baseline`".to_owned())?;
            function_address_baseline = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--function-address-baseline=") {
            function_address_baseline = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--write-baseline" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--write-baseline`".to_owned())?;
            write_baseline = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--write-baseline=") {
            write_baseline = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--write-baseline-dir" {
            if write_baseline_dir.is_some() {
                return Err("`--write-baseline-dir` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--write-baseline-dir`".to_owned())?;
            if value.is_empty() {
                return Err("missing value after `--write-baseline-dir`".to_owned());
            }
            write_baseline_dir = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--write-baseline-dir=") {
            if write_baseline_dir.is_some() {
                return Err("`--write-baseline-dir` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--write-baseline-dir`".to_owned());
            }
            write_baseline_dir = Some(PathBuf::from(value));
            index += 1;
        } else {
            match arg.as_str() {
                "-p" | "--package" | "--exclude" => {
                    let value = args.get(index + 1).ok_or_else(|| format!("missing value after `{arg}`"))?;
                    scope_args.push(arg.clone());
                    scope_args.push(value.clone());
                    index += 2;
                }
                "--workspace" => {
                    scope_args.push(arg.clone());
                    index += 1;
                }
                other => return Err(format!("unsupported argument before `--`: `{other}`")),
            }
        }
    }

    if baseline.is_some() && baseline_dir.is_some() {
        return Err("`--baseline` and `--baseline-dir` are mutually exclusive".to_owned());
    }
    if write_baseline.is_some() && write_baseline_dir.is_some() {
        return Err("`--write-baseline` and `--write-baseline-dir` are mutually exclusive".to_owned());
    }

    Ok(CheckArgs {
        scope_args,
        cargo_check_args,
        profile,
        config,
        deny_config,
        output_format,
        message_format,
        artifact_dir,
        baseline,
        baseline_dir,
        write_baseline,
        write_baseline_dir,
        cache,
        strict_driver_abi,
        function_addresses: crate::function_address::FunctionAddressCheck {
            mode: function_address_mode,
            paths: function_address_paths,
            baseline: function_address_baseline,
        },
        command_line,
    })
}

fn parse_ide_config(args: &[String]) -> Result<IdeConfigArgs, String> {
    let mut editor = None;
    let mut profile = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        if arg == "--editor" {
            if editor.is_some() {
                return Err("`--editor` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--editor`".to_owned())?;
            editor = Some(crate::ide_config::IdeEditor::parse(value)?);
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--editor=") {
            if editor.is_some() {
                return Err("`--editor` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--editor`".to_owned());
            }
            editor = Some(crate::ide_config::IdeEditor::parse(value)?);
            index += 1;
        } else if arg == "--profile" {
            if profile.is_some() {
                return Err("`--profile` may be provided only once".to_owned());
            }
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--profile`".to_owned())?;
            profile = Some(crate::ide_config::IdeProfile::parse(value)?);
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--profile=") {
            if profile.is_some() {
                return Err("`--profile` may be provided only once".to_owned());
            }
            if value.is_empty() {
                return Err("missing value after `--profile`".to_owned());
            }
            profile = Some(crate::ide_config::IdeProfile::parse(value)?);
            index += 1;
        } else if arg == "--output-format" {
            let value = args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?;
            output_format = parse_output_format(value)?;
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--output-format=") {
            output_format = parse_output_format(value)?;
            index += 1;
        } else {
            return Err(format!("unsupported ide-config argument `{arg}`"));
        }
    }

    if output_format == OutputFormat::Sarif {
        return Err("`--output-format sarif` is not supported for `ide-config`; use `human` or `json`".to_owned());
    }

    let editor = editor.ok_or_else(|| {
        "missing required `--editor` flag; expected `rust-analyzer`, `vscode`, `helix`, or `zed`".to_owned()
    })?;

    Ok(IdeConfigArgs {
        editor,
        profile: profile.unwrap_or_default(),
        output_format,
    })
}

fn parse_evidence_index(args: &[String]) -> Result<EvidenceIndexArgs, String> {
    match args.first().map(String::as_str) {
        Some("render") => parse_valence_evidence_index(EvidenceIndexMode::Render, &args[1..]),
        Some("check") => parse_valence_evidence_index(EvidenceIndexMode::Check, &args[1..]),
        Some("codebase") => parse_codebase_evidence_index(&args[1..]),
        Some(other) => {
            Err(format!("unknown evidence-index subcommand `{other}`; expected `render`, `check`, or `codebase`"))
        }
        None => Err("missing evidence-index subcommand; expected `render`, `check`, or `codebase`".to_owned()),
    }
}

const EVIDENCE_INDEX_FLAGS: &[&str] = &[
    "--page",
    "--payload-commit",
    "--capture-time",
    "--index",
    "--identity",
    "--artifact",
    "--artifact-dir",
    "--output",
    "--advisory",
];

fn evidence_index_command_name(mode: EvidenceIndexMode) -> &'static str {
    match mode {
        EvidenceIndexMode::Render => "render",
        EvidenceIndexMode::Check => "check",
        EvidenceIndexMode::CodebaseBuild => "codebase build",
        EvidenceIndexMode::CodebaseQuery => "codebase query",
        EvidenceIndexMode::CodebaseHtml => "codebase html",
    }
}

fn evidence_index_flag_applies(mode: EvidenceIndexMode, flag: &str) -> bool {
    match flag {
        "--page" => mode == EvidenceIndexMode::Check,
        "--payload-commit" | "--capture-time" => matches!(mode, EvidenceIndexMode::Render | EvidenceIndexMode::Check),
        "--index" => matches!(mode, EvidenceIndexMode::CodebaseQuery | EvidenceIndexMode::CodebaseHtml),
        "--identity" => mode == EvidenceIndexMode::CodebaseQuery,
        "--artifact" | "--artifact-dir" | "--advisory" => mode == EvidenceIndexMode::CodebaseBuild,
        "--output" => matches!(mode, EvidenceIndexMode::CodebaseBuild | EvidenceIndexMode::CodebaseHtml),
        _ => false,
    }
}

fn reject_unsupported_evidence_index_arg(mode: EvidenceIndexMode, arg: &str) -> Result<(), String> {
    let flag = arg.split_once('=').map_or(arg, |(flag, _)| flag);
    if !EVIDENCE_INDEX_FLAGS.contains(&flag) || evidence_index_flag_applies(mode, flag) {
        return Ok(());
    }
    Err(unsupported_evidence_index_arg(mode, flag))
}

fn unsupported_evidence_index_arg(mode: EvidenceIndexMode, arg: &str) -> String {
    format!("unsupported evidence-index {} argument `{arg}`", evidence_index_command_name(mode))
}

fn parse_valence_evidence_index(mode: EvidenceIndexMode, args: &[String]) -> Result<EvidenceIndexArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;

    let mut page = None;
    let mut payload_commit = None;
    let mut capture_time = None;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        reject_unsupported_evidence_index_arg(mode, arg)?;
        match arg.as_str() {
            "--page" => {
                page = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--payload-commit" => {
                payload_commit = Some(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--capture-time" => {
                capture_time = Some(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            _ if arg.starts_with("--page=") => {
                page = Some(PathBuf::from(arg.trim_start_matches("--page=")));
                index += 1;
            }
            _ if arg.starts_with("--payload-commit=") => {
                payload_commit = Some(arg.trim_start_matches("--payload-commit=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--capture-time=") => {
                capture_time = Some(arg.trim_start_matches("--capture-time=").to_owned());
                index += 1;
            }
            _ => return Err(unsupported_evidence_index_arg(mode, arg)),
        }
    }

    Ok(EvidenceIndexArgs {
        mode,
        page,
        payload_commit,
        capture_time,
        index: None,
        identity: None,
        artifacts: Vec::new(),
        artifact_dirs: Vec::new(),
        output: None,
        advisory: false,
    })
}

fn parse_codebase_evidence_index(args: &[String]) -> Result<EvidenceIndexArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;
    let mode = match args.first().map(String::as_str) {
        Some("build") => EvidenceIndexMode::CodebaseBuild,
        Some("query") => EvidenceIndexMode::CodebaseQuery,
        Some("html") => EvidenceIndexMode::CodebaseHtml,
        Some(other) => {
            return Err(format!(
                "unknown evidence-index codebase action `{other}`; expected `build`, `query`, or `html`"
            ));
        }
        None => return Err("missing evidence-index codebase action; expected `build`, `query`, or `html`".to_owned()),
    };
    let mut index_path = None;
    let mut identity = None;
    let mut artifacts = Vec::new();
    let mut artifact_dirs = Vec::new();
    let mut output = None;
    let mut advisory = false;
    let mut cursor = 1;

    while cursor < args.len() {
        let arg = &args[cursor];
        reject_unsupported_evidence_index_arg(mode, arg)?;
        match arg.as_str() {
            "--index" => {
                index_path = Some(PathBuf::from(required_arg_at(args, cursor, arg)?));
                cursor += FLAG_AND_VALUE_ARGS;
            }
            "--identity" => {
                identity = Some(required_arg_at(args, cursor, arg)?);
                cursor += FLAG_AND_VALUE_ARGS;
            }
            "--artifact" => {
                artifacts.push(PathBuf::from(required_arg_at(args, cursor, arg)?));
                cursor += FLAG_AND_VALUE_ARGS;
            }
            "--artifact-dir" => {
                artifact_dirs.push(PathBuf::from(required_arg_at(args, cursor, arg)?));
                cursor += FLAG_AND_VALUE_ARGS;
            }
            "--output" => {
                output = Some(PathBuf::from(required_arg_at(args, cursor, arg)?));
                cursor += FLAG_AND_VALUE_ARGS;
            }
            "--advisory" => {
                advisory = true;
                cursor += 1;
            }
            _ if arg.starts_with("--index=") => {
                index_path = Some(PathBuf::from(arg.trim_start_matches("--index=")));
                cursor += 1;
            }
            _ if arg.starts_with("--identity=") => {
                identity = Some(arg.trim_start_matches("--identity=").to_owned());
                cursor += 1;
            }
            _ if arg.starts_with("--artifact=") => {
                artifacts.push(PathBuf::from(arg.trim_start_matches("--artifact=")));
                cursor += 1;
            }
            _ if arg.starts_with("--artifact-dir=") => {
                artifact_dirs.push(PathBuf::from(arg.trim_start_matches("--artifact-dir=")));
                cursor += 1;
            }
            _ if arg.starts_with("--output=") => {
                output = Some(PathBuf::from(arg.trim_start_matches("--output=")));
                cursor += 1;
            }
            _ => return Err(unsupported_evidence_index_arg(mode, arg)),
        }
    }

    match mode {
        EvidenceIndexMode::CodebaseBuild if artifacts.is_empty() && artifact_dirs.is_empty() => {
            return Err(
                "evidence-index codebase build requires at least one `--artifact` or `--artifact-dir`".to_owned()
            );
        }
        EvidenceIndexMode::CodebaseQuery if index_path.is_none() || identity.is_none() => {
            return Err("evidence-index codebase query requires `--index PATH --identity ID`".to_owned());
        }
        EvidenceIndexMode::CodebaseHtml if index_path.is_none() => {
            return Err("evidence-index codebase html requires `--index PATH`".to_owned());
        }
        _ => {}
    }

    Ok(EvidenceIndexArgs {
        mode,
        page: None,
        payload_commit: None,
        capture_time: None,
        index: index_path,
        identity,
        artifacts,
        artifact_dirs,
        output,
        advisory,
    })
}

fn parse_evidence_rail(args: &[String], command_line: String) -> Result<EvidenceRailArgs, String> {
    match args.first().map(String::as_str) {
        Some("collect") => parse_evidence_collect(&args[1..], command_line),
        Some(other) => Err(format!("unknown evidence subcommand `{other}`; expected `collect`")),
        None => Err("missing evidence subcommand; expected `collect`".to_owned()),
    }
}

// Flag parsing is one linear match over the subcommand's flags; splitting it would hide which flags
// the command accepts.
#[allow(clippy::too_many_lines)]
fn parse_evidence_collect(args: &[String], command_line: String) -> Result<EvidenceRailArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;

    let mut rail = None;
    let mut input = None;
    let mut artifact_dir = None;
    let mut workspace_root = None;
    let mut config = None;
    let mut debug_companion = None;
    let mut function_address_artifact = None;
    let mut requirement_refs = None;
    let mut baseline = None;
    let mut profile = None;
    let mut command = None;
    let mut parent_artifacts = Vec::new();
    let mut external_reports = Vec::new();
    let mut output_format = OutputFormat::Human;
    let mut locked = false;
    let mut update_advisory_database = false;
    let mut run = false;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--rail" => {
                rail =
                    Some(crate::evidence_rails::EvidenceRailKind::parse(required_arg_at(args, index, arg)?.as_str())?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--input" => {
                input = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--artifact-dir" => {
                artifact_dir = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--workspace-root" => {
                workspace_root = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--config" => {
                config = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--debug-companion" => {
                debug_companion = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--function-address-artifact" => {
                function_address_artifact = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--requirement-refs" => {
                requirement_refs = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--baseline" => {
                baseline = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--profile" => {
                profile = Some(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--command" => {
                command = Some(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--parent-artifact" => {
                parent_artifacts.push(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--external-report" => {
                external_reports.push(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--output-format" | "--format" => {
                output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
                index += FLAG_AND_VALUE_ARGS;
            }
            "--locked" => {
                locked = true;
                index += 1;
            }
            "--update-advisory-database" => {
                update_advisory_database = true;
                index += 1;
            }
            "--run" => {
                run = true;
                index += 1;
            }
            _ if arg.starts_with("--rail=") => {
                rail = Some(crate::evidence_rails::EvidenceRailKind::parse(arg.trim_start_matches("--rail="))?);
                index += 1;
            }
            _ if arg.starts_with("--input=") => {
                input = Some(PathBuf::from(arg.trim_start_matches("--input=")));
                index += 1;
            }
            _ if arg.starts_with("--artifact-dir=") => {
                artifact_dir = Some(PathBuf::from(arg.trim_start_matches("--artifact-dir=")));
                index += 1;
            }
            _ if arg.starts_with("--workspace-root=") => {
                workspace_root = Some(PathBuf::from(arg.trim_start_matches("--workspace-root=")));
                index += 1;
            }
            _ if arg.starts_with("--config=") => {
                config = Some(PathBuf::from(arg.trim_start_matches("--config=")));
                index += 1;
            }
            _ if arg.starts_with("--debug-companion=") => {
                debug_companion = Some(PathBuf::from(arg.trim_start_matches("--debug-companion=")));
                index += 1;
            }
            _ if arg.starts_with("--function-address-artifact=") => {
                function_address_artifact = Some(PathBuf::from(arg.trim_start_matches("--function-address-artifact=")));
                index += 1;
            }
            _ if arg.starts_with("--requirement-refs=") => {
                requirement_refs = Some(PathBuf::from(arg.trim_start_matches("--requirement-refs=")));
                index += 1;
            }
            _ if arg.starts_with("--baseline=") => {
                baseline = Some(PathBuf::from(arg.trim_start_matches("--baseline=")));
                index += 1;
            }
            _ if arg.starts_with("--profile=") => {
                profile = Some(arg.trim_start_matches("--profile=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--command=") => {
                command = Some(arg.trim_start_matches("--command=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--parent-artifact=") => {
                parent_artifacts.push(arg.trim_start_matches("--parent-artifact=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--external-report=") => {
                external_reports.push(PathBuf::from(arg.trim_start_matches("--external-report=")));
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ => return Err(format!("unsupported evidence collect argument `{arg}`")),
        }
    }

    if output_format == OutputFormat::Sarif {
        return Err("evidence collect does not support SARIF output; use human or json".to_owned());
    }

    Ok(EvidenceRailArgs {
        rail: rail.ok_or_else(|| "evidence collect requires `--rail RAIL`".to_owned())?,
        input,
        artifact_dir: artifact_dir.unwrap_or_else(|| PathBuf::from("artifacts/octet-evidence")),
        workspace_root,
        config,
        debug_companion,
        function_address_artifact,
        requirement_refs,
        baseline,
        profile,
        command,
        parent_artifacts,
        external_reports,
        output_format,
        locked,
        update_advisory_database,
        run,
        command_line,
    })
}

fn parse_fingerprint(args: &[String]) -> Result<FingerprintArgs, String> {
    let mut mode = None;
    let mut paths = Vec::new();
    let mut output_format = OutputFormat::Human;
    let mut review_manifest = None;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--check" | "--write" | "--update" | "--diff" => {
                if let Some((previous, _)) = mode {
                    return Err(if previous == arg.as_str() {
                        format!("`{arg}` may be provided only once")
                    } else {
                        format!("`{previous}` and `{arg}` are mutually exclusive fingerprint modes")
                    });
                }
                let selected = match arg.as_str() {
                    "--check" => FingerprintMode::Check,
                    "--write" => FingerprintMode::Write,
                    "--update" => FingerprintMode::Update,
                    _ => FingerprintMode::Diff,
                };
                mode = Some((arg.as_str(), selected));
                index += 1;
            }
            "--output-format" => {
                let value = args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?;
                output_format = parse_output_format(value)?;
                index += 2;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            "--review-manifest" => {
                let value = args.get(index + 1).ok_or_else(|| "missing value after `--review-manifest`".to_owned())?;
                review_manifest = Some(PathBuf::from(value));
                index += 2;
            }
            _ if arg.starts_with("--review-manifest=") => {
                review_manifest = Some(PathBuf::from(arg.trim_start_matches("--review-manifest=")));
                index += 1;
            }
            _ if arg.starts_with('-') => return Err(format!("unsupported fingerprint argument `{arg}`")),
            _ => {
                paths.push(PathBuf::from(arg));
                index += 1;
            }
        }
    }

    Ok(FingerprintArgs {
        mode: mode.map_or(FingerprintMode::Check, |(_, selected)| selected),
        paths,
        output_format,
        review_manifest,
    })
}

fn parse_migrate(args: &[String]) -> Result<MigrateArgs, String> {
    match args.first().map(String::as_str) {
        Some("start") => parse_migrate_common(MigrateMode::Start, &args[1..]),
        Some("status") => parse_migrate_common(MigrateMode::Status, &args[1..]),
        Some("apply-safe") => parse_migrate_common(MigrateMode::ApplySafe, &args[1..]),
        Some("session") => parse_migrate_session(&args[1..]),
        Some(other) => Err(format!(
            "unknown migrate subcommand `{other}`; expected `start`, `status`, `apply-safe`, or `session`"
        )),
        None => Err("missing migrate subcommand; expected `start`, `status`, `apply-safe`, or `session`".to_owned()),
    }
}

fn parse_migrate_session(args: &[String]) -> Result<MigrateArgs, String> {
    let mode = match args.first().map(String::as_str) {
        Some("plan") => MigrateMode::SessionPlan,
        Some("status") => MigrateMode::SessionStatus,
        Some("verify") => MigrateMode::SessionVerify,
        Some("apply") => MigrateMode::SessionApply,
        Some(other) => {
            return Err(format!(
                "unknown migrate session action `{other}`; expected `plan`, `status`, `verify`, or `apply`"
            ));
        }
        None => {
            return Err("missing migrate session action; expected `plan`, `status`, `verify`, or `apply`".to_owned());
        }
    };
    let parsed = parse_migrate_common(mode, &args[1..])?;
    if parsed.session.is_none() {
        return Err("migrate session requires `--session PATH`".to_owned());
    }
    if mode == MigrateMode::SessionApply && parsed.operation_manifest.is_none() {
        return Err("migrate session apply requires `--operation-manifest PATH`".to_owned());
    }
    Ok(parsed)
}

const MIGRATE_FLAGS: &[&str] = &[
    "--profile",
    "--format",
    "--output-format",
    "--manifest",
    "--session",
    "--operation-manifest",
    "--dry-run",
];

fn migrate_command_name(mode: MigrateMode) -> &'static str {
    match mode {
        MigrateMode::Start => "migrate start",
        MigrateMode::Status => "migrate status",
        MigrateMode::ApplySafe => "migrate apply-safe",
        MigrateMode::SessionPlan => "migrate session plan",
        MigrateMode::SessionStatus => "migrate session status",
        MigrateMode::SessionVerify => "migrate session verify",
        MigrateMode::SessionApply => "migrate session apply",
    }
}

fn migrate_flag_applies(mode: MigrateMode, flag: &str) -> bool {
    let legacy = matches!(mode, MigrateMode::Start | MigrateMode::Status | MigrateMode::ApplySafe);
    match flag {
        "--format" | "--output-format" => true,
        "--profile" => mode == MigrateMode::Start,
        "--manifest" => legacy,
        "--session" => !legacy,
        "--operation-manifest" | "--dry-run" => mode == MigrateMode::SessionApply,
        _ => false,
    }
}

fn parse_migrate_common(mode: MigrateMode, args: &[String]) -> Result<MigrateArgs, String> {
    const FLAG_AND_VALUE_ARGS: usize = 2;

    let mut profile = None;
    let mut output_format = OutputFormat::Human;
    let mut manifest = PathBuf::from(".octet/migrations/octet-migration.json");
    let mut session = None;
    let mut operation_manifest = None;
    let mut dry_run = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let flag = arg.split_once('=').map_or(arg.as_str(), |(flag, _)| flag);
        if MIGRATE_FLAGS.contains(&flag) && !migrate_flag_applies(mode, flag) {
            return Err(format!("`{flag}` is not supported by `{}`", migrate_command_name(mode)));
        }
        match arg.as_str() {
            "--profile" => {
                profile = Some(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--format" | "--output-format" => {
                output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
                index += FLAG_AND_VALUE_ARGS;
            }
            "--manifest" => {
                manifest = PathBuf::from(required_arg_at(args, index, arg)?);
                index += FLAG_AND_VALUE_ARGS;
            }
            "--session" => {
                session = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--operation-manifest" => {
                operation_manifest = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += FLAG_AND_VALUE_ARGS;
            }
            "--dry-run" => {
                dry_run = true;
                index += 1;
            }
            _ if arg.starts_with("--profile=") => {
                profile = Some(arg.trim_start_matches("--profile=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--manifest=") => {
                manifest = PathBuf::from(arg.trim_start_matches("--manifest="));
                index += 1;
            }
            _ if arg.starts_with("--session=") => {
                session = Some(PathBuf::from(arg.trim_start_matches("--session=")));
                index += 1;
            }
            _ if arg.starts_with("--operation-manifest=") => {
                operation_manifest = Some(PathBuf::from(arg.trim_start_matches("--operation-manifest=")));
                index += 1;
            }
            _ => return Err(format!("unsupported migrate argument `{arg}`")),
        }
    }
    if output_format == OutputFormat::Sarif {
        return Err("migrate does not support SARIF output; use human or json".to_owned());
    }
    Ok(MigrateArgs {
        mode,
        profile,
        output_format,
        manifest,
        session,
        operation_manifest,
        dry_run,
    })
}

fn parse_object(args: &[String]) -> Result<ObjectArgs, String> {
    match args.first().map(String::as_str) {
        Some("emit") => parse_object_scan(ObjectMode::Emit, &args[1..]),
        Some("check") => parse_object_scan(ObjectMode::Check, &args[1..]),
        Some("update") => parse_object_scan(ObjectMode::Update, &args[1..]),
        Some("diff") => parse_object_diff(&args[1..]),
        Some("pointer") => parse_object_pointer(&args[1..]),
        Some("bundle") => parse_object_bundle(&args[1..]),
        Some("corpus") => parse_object_corpus(&args[1..]),
        Some("supplement") => parse_object_supplement(&args[1..]),
        Some(other) => Err(format!(
            "unknown object subcommand `{other}`; expected `emit`, `check`, `update`, `diff`, `pointer`, `bundle`, `corpus`, or `supplement`"
        )),
        None => Err(
            "missing object subcommand; expected `emit`, `check`, `update`, `diff`, `pointer`, `bundle`, `corpus`, or `supplement`"
                .to_owned(),
        ),
    }
}

fn parse_object_scan(mode: ObjectMode, args: &[String]) -> Result<ObjectArgs, String> {
    let mut paths = Vec::new();
    let mut function = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--function" => {
                function =
                    Some(args.get(index + 1).ok_or_else(|| "missing value after `--function`".to_owned())?.clone());
                index += 2;
            }
            _ if arg.starts_with("--function=") => {
                function = Some(arg.trim_start_matches("--function=").to_owned());
                index += 1;
            }
            "--output-format" => {
                let value = args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?;
                output_format = parse_output_format(value)?;
                index += 2;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with('-') => return Err(format!("unsupported object argument `{arg}`")),
            _ => {
                paths.push(PathBuf::from(arg));
                index += 1;
            }
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    Ok(ObjectArgs {
        mode,
        paths,
        function,
        output_format,
    })
}

fn parse_object_diff(args: &[String]) -> Result<ObjectArgs, String> {
    let mut old = None;
    let mut new = None;
    let mut pointer_manifest = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--old" => {
                old = Some(PathBuf::from(args.get(index + 1).ok_or_else(|| "missing value after `--old`".to_owned())?));
                index += 2;
            }
            "--new" => {
                new = Some(PathBuf::from(args.get(index + 1).ok_or_else(|| "missing value after `--new`".to_owned())?));
                index += 2;
            }
            "--pointer-manifest" => {
                pointer_manifest = Some(PathBuf::from(
                    args.get(index + 1).ok_or_else(|| "missing value after `--pointer-manifest`".to_owned())?,
                ));
                index += 2;
            }
            "--output-format" => {
                output_format = parse_output_format(
                    args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                )?;
                index += 2;
            }
            _ if arg.starts_with("--old=") => {
                old = Some(PathBuf::from(arg.trim_start_matches("--old=")));
                index += 1;
            }
            _ if arg.starts_with("--new=") => {
                new = Some(PathBuf::from(arg.trim_start_matches("--new=")));
                index += 1;
            }
            _ if arg.starts_with("--pointer-manifest=") => {
                pointer_manifest = Some(PathBuf::from(arg.trim_start_matches("--pointer-manifest=")));
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ => return Err(format!("unsupported object diff argument `{arg}`")),
        }
    }
    Ok(ObjectArgs {
        mode: ObjectMode::Diff {
            old: old.ok_or_else(|| "missing `--old`".to_owned())?,
            new: new.ok_or_else(|| "missing `--new`".to_owned())?,
            pointer_manifest,
        },
        paths: Vec::new(),
        function: None,
        output_format,
    })
}

fn parse_object_pointer(args: &[String]) -> Result<ObjectArgs, String> {
    let mode = match args.first().map(String::as_str) {
        Some("set") => {
            let [manifest, name, hash, objects, receipt] = parse_object_flags("object pointer set", &args[1..], [
                "--manifest",
                "--name",
                "--hash",
                "--objects",
                "--receipt",
            ])?;
            ObjectMode::PointerSet {
                manifest: PathBuf::from(required_object_flag(manifest, "--manifest")?),
                name: required_object_flag(name, "--name")?,
                hash: required_object_flag(hash, "--hash")?,
                objects: PathBuf::from(required_object_flag(objects, "--objects")?),
                receipt: PathBuf::from(required_object_flag(receipt, "--receipt")?),
            }
        }
        Some("validate") => {
            let [manifest, objects] =
                parse_object_flags("object pointer validate", &args[1..], ["--manifest", "--objects"])?;
            ObjectMode::PointerValidate {
                manifest: PathBuf::from(required_object_flag(manifest, "--manifest")?),
                objects: PathBuf::from(required_object_flag(objects, "--objects")?),
            }
        }
        Some(other) => {
            return Err(format!("unknown object pointer action `{other}`; expected `set` or `validate`"));
        }
        None => return Err("missing object pointer action; expected `set` or `validate`".to_owned()),
    };
    Ok(ObjectArgs {
        mode,
        paths: Vec::new(),
        function: None,
        output_format: OutputFormat::Json,
    })
}

fn parse_object_bundle(args: &[String]) -> Result<ObjectArgs, String> {
    match args.first().map(String::as_str) {
        Some("export") => {
            let [objects, pointers, output, replay_command] =
                parse_object_flags("object bundle export", &args[1..], [
                    "--objects",
                    "--pointers",
                    "--output",
                    "--replay-command",
                ])?;
            Ok(ObjectArgs {
                mode: ObjectMode::BundleExport {
                    objects: PathBuf::from(required_object_flag(objects, "--objects")?),
                    pointers: pointers.map(PathBuf::from),
                    output: PathBuf::from(required_object_flag(output, "--output")?),
                    replay_command: required_object_flag(replay_command, "--replay-command")?,
                },
                paths: Vec::new(),
                function: None,
                output_format: OutputFormat::Json,
            })
        }
        Some(other) => Err(format!("unknown object bundle action `{other}`; expected `export`")),
        None => Err("missing object bundle action; expected `export`".to_owned()),
    }
}

/// Walks `args` once, accepting only `flags` as `--flag VALUE` or `--flag=VALUE`; the last
/// occurrence wins. Unknown arguments and separate values that look like flags are rejected.
fn parse_object_flags<const N: usize>(
    command: &str,
    args: &[String],
    flags: [&str; N],
) -> Result<[Option<String>; N], String> {
    let mut values: [Option<String>; N] = std::array::from_fn(|_| None);
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let (flag, inline_value) =
            arg.split_once('=').map_or((arg.as_str(), None), |(flag, value)| (flag, Some(value)));
        let Some(slot) = flags
            .iter()
            .zip(values.iter_mut())
            .find_map(|(candidate, slot)| (*candidate == flag).then_some(slot))
        else {
            return Err(format!("unsupported {command} argument `{arg}`"));
        };
        if let Some(value) = inline_value {
            *slot = Some(value.to_owned());
            index += 1;
        } else {
            let value = required_arg_at(args, index, flag)?;
            if value.starts_with('-') {
                return Err(format!("missing value after `{flag}`; found flag-like `{value}`"));
            }
            *slot = Some(value);
            index += 2;
        }
    }
    Ok(values)
}

fn required_object_flag(value: Option<String>, flag: &str) -> Result<String, String> {
    value.ok_or_else(|| format!("missing `{flag}`"))
}

#[allow(clippy::too_many_lines)]
fn parse_object_corpus(args: &[String]) -> Result<ObjectArgs, String> {
    match args.first().map(String::as_str) {
        Some("receipt") => {
            let mut paths = Vec::new();
            let mut output = None;
            let mut index = 1;
            while index < args.len() {
                let arg = &args[index];
                if arg == "--output" {
                    output = Some(PathBuf::from(
                        args.get(index + 1).ok_or_else(|| "missing value after `--output`".to_owned())?,
                    ));
                    index += 2;
                } else if let Some(value) = arg.strip_prefix("--output=") {
                    output = Some(PathBuf::from(value));
                    index += 1;
                } else if arg.starts_with('-') {
                    return Err(format!("unsupported object corpus receipt argument `{arg}`"));
                } else {
                    paths.push(PathBuf::from(arg));
                    index += 1;
                }
            }
            if paths.is_empty() {
                paths.push(PathBuf::from("."));
            }
            Ok(ObjectArgs {
                mode: ObjectMode::CorpusReceipt {
                    output: output.ok_or_else(|| "missing `--output`".to_owned())?,
                },
                paths,
                function: None,
                output_format: OutputFormat::Json,
            })
        }
        Some("check") => {
            let mut paths = Vec::new();
            let mut receipt = None;
            let mut output_format = OutputFormat::Human;
            let mut index = 1;
            while index < args.len() {
                let arg = &args[index];
                if arg == "--receipt" {
                    receipt = Some(PathBuf::from(
                        args.get(index + 1).ok_or_else(|| "missing value after `--receipt`".to_owned())?,
                    ));
                    index += 2;
                } else if let Some(value) = arg.strip_prefix("--receipt=") {
                    receipt = Some(PathBuf::from(value));
                    index += 1;
                } else if arg == "--output-format" {
                    output_format = parse_output_format(
                        args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                    )?;
                    index += 2;
                } else if let Some(value) = arg.strip_prefix("--output-format=") {
                    output_format = parse_output_format(value)?;
                    index += 1;
                } else if arg.starts_with('-') {
                    return Err(format!("unsupported object corpus check argument `{arg}`"));
                } else {
                    paths.push(PathBuf::from(arg));
                    index += 1;
                }
            }
            if paths.is_empty() {
                paths.push(PathBuf::from("."));
            }
            Ok(ObjectArgs {
                mode: ObjectMode::CorpusCheck {
                    receipt: receipt.ok_or_else(|| "missing `--receipt`".to_owned())?,
                },
                paths,
                function: None,
                output_format,
            })
        }
        Some("caveats") => {
            let mut paths = Vec::new();
            let mut output_format = OutputFormat::Human;
            let mut index = 1;
            while index < args.len() {
                let arg = &args[index];
                if arg == "--output-format" {
                    output_format = parse_output_format(
                        args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                    )?;
                    index += 2;
                } else if let Some(value) = arg.strip_prefix("--output-format=") {
                    output_format = parse_output_format(value)?;
                    index += 1;
                } else if arg.starts_with('-') {
                    return Err(format!("unsupported object corpus caveats argument `{arg}`"));
                } else {
                    paths.push(PathBuf::from(arg));
                    index += 1;
                }
            }
            if paths.is_empty() {
                paths.push(PathBuf::from("."));
            }
            Ok(ObjectArgs {
                mode: ObjectMode::CorpusCaveats,
                paths,
                function: None,
                output_format,
            })
        }
        Some("contract") => {
            let mut output_format = OutputFormat::Human;
            let mut index = 1;
            while index < args.len() {
                let arg = &args[index];
                if arg == "--output-format" {
                    output_format = parse_output_format(
                        args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                    )?;
                    index += 2;
                } else if let Some(value) = arg.strip_prefix("--output-format=") {
                    output_format = parse_output_format(value)?;
                    index += 1;
                } else {
                    return Err(format!("unsupported object corpus contract argument `{arg}`"));
                }
            }
            Ok(ObjectArgs {
                mode: ObjectMode::CorpusContract,
                paths: Vec::new(),
                function: None,
                output_format,
            })
        }
        Some(other) => Err(format!(
            "unknown object corpus action `{other}`; expected `receipt`, `check`, `caveats`, or `contract`"
        )),
        None => Err("missing object corpus action; expected `receipt`, `check`, `caveats`, or `contract`".to_owned()),
    }
}

fn parse_object_supplement(args: &[String]) -> Result<ObjectArgs, String> {
    match args.first().map(String::as_str) {
        Some("fixtures") => parse_object_supplement_fixtures(&args[1..]),
        Some("emit") => parse_object_supplement_scan(true, &args[1..]),
        Some("check") => parse_object_supplement_scan(false, &args[1..]),
        Some(other) => {
            Err(format!("unknown object supplement action `{other}`; expected `fixtures`, `emit`, or `check`"))
        }
        None => Err("missing object supplement action; expected `fixtures`, `emit`, or `check`".to_owned()),
    }
}

fn parse_object_supplement_fixtures(args: &[String]) -> Result<ObjectArgs, String> {
    let mut family = None;
    let mut scope = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--family" => {
                family = Some(parse_supplement_family(
                    args.get(index + 1).ok_or_else(|| "missing value after `--family`".to_owned())?,
                )?);
                index += 2;
            }
            "--spike" => {
                scope = Some(parse_supplement_spike_scope(
                    args.get(index + 1).ok_or_else(|| "missing value after `--spike`".to_owned())?,
                )?);
                index += 2;
            }
            "--output-format" => {
                output_format = parse_output_format(
                    args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                )?;
                index += 2;
            }
            _ if arg.starts_with("--family=") => {
                family = Some(parse_supplement_family(arg.trim_start_matches("--family="))?);
                index += 1;
            }
            _ if arg.starts_with("--spike=") => {
                scope = Some(parse_supplement_spike_scope(arg.trim_start_matches("--spike="))?);
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unsupported object supplement fixtures argument `{arg}`"));
            }
            _ => return Err(format!("unexpected object supplement fixtures path `{arg}`")),
        }
    }
    let family = family.ok_or_else(|| {
        "object supplement fixtures requires `--family hir`, `--family thir`, or `--family mir`".to_owned()
    })?;
    let scope = scope.ok_or_else(|| {
        "object supplement fixtures requires `--spike rustc-hir-fixture`, `--spike rustc-thir-fixture`, or `--spike rustc-mir-fixture`".to_owned()
    })?;
    match (family, scope) {
        (SupplementFamilyArg::Hir, SupplementScopeArg::RustcHirFixtureSpike)
        | (SupplementFamilyArg::Thir, SupplementScopeArg::RustcThirFixtureSpike)
        | (SupplementFamilyArg::Mir, SupplementScopeArg::RustcMirFixtureSpike) => {}
        (SupplementFamilyArg::Hir, _) => {
            return Err("object supplement fixtures for `--family hir` requires `--spike rustc-hir-fixture`".to_owned());
        }
        (SupplementFamilyArg::Thir, _) => {
            return Err(
                "object supplement fixtures for `--family thir` requires `--spike rustc-thir-fixture`".to_owned()
            );
        }
        (SupplementFamilyArg::Mir, _) => {
            return Err("object supplement fixtures for `--family mir` requires `--spike rustc-mir-fixture`".to_owned());
        }
    }
    Ok(ObjectArgs {
        mode: ObjectMode::SupplementFixtures { family, scope },
        paths: Vec::new(),
        function: None,
        output_format,
    })
}

#[allow(clippy::too_many_lines)]
fn parse_object_supplement_scan(emit: bool, args: &[String]) -> Result<ObjectArgs, String> {
    let mut paths = Vec::new();
    let mut function = None;
    let mut family = None;
    let mut scope = SupplementScopeArg::Pilot;
    let mut receipt = None;
    let mut output_format = OutputFormat::Human;
    let mut fixture_shape = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--family" => {
                family = Some(parse_supplement_family(
                    args.get(index + 1).ok_or_else(|| "missing value after `--family`".to_owned())?,
                )?);
                index += 2;
            }
            "--function" => {
                function =
                    Some(args.get(index + 1).ok_or_else(|| "missing value after `--function`".to_owned())?.clone());
                index += 2;
            }
            "--receipt" => {
                receipt = Some(PathBuf::from(
                    args.get(index + 1).ok_or_else(|| "missing value after `--receipt`".to_owned())?,
                ));
                index += 2;
            }
            "--spike" => {
                scope = parse_supplement_spike_scope(
                    args.get(index + 1).ok_or_else(|| "missing value after `--spike`".to_owned())?,
                )?;
                index += 2;
            }
            "--fixture-shape" => {
                fixture_shape = Some(
                    args.get(index + 1).ok_or_else(|| "missing value after `--fixture-shape`".to_owned())?.clone(),
                );
                index += 2;
            }
            "--output-format" => {
                output_format = parse_output_format(
                    args.get(index + 1).ok_or_else(|| "missing value after `--output-format`".to_owned())?,
                )?;
                index += 2;
            }
            _ if arg.starts_with("--family=") => {
                family = Some(parse_supplement_family(arg.trim_start_matches("--family="))?);
                index += 1;
            }
            _ if arg.starts_with("--function=") => {
                function = Some(arg.trim_start_matches("--function=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--receipt=") => {
                receipt = Some(PathBuf::from(arg.trim_start_matches("--receipt=")));
                index += 1;
            }
            _ if arg.starts_with("--spike=") => {
                scope = parse_supplement_spike_scope(arg.trim_start_matches("--spike="))?;
                index += 1;
            }
            _ if arg.starts_with("--fixture-shape=") => {
                fixture_shape = Some(arg.trim_start_matches("--fixture-shape=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with('-') => return Err(format!("unsupported object supplement argument `{arg}`")),
            _ => {
                paths.push(PathBuf::from(arg));
                index += 1;
            }
        }
    }
    let fixture_shape_was_provided = fixture_shape.is_some();
    if let Some(shape) = fixture_shape {
        if !matches!(
            scope,
            SupplementScopeArg::RustcHirFixtureSpike
                | SupplementScopeArg::RustcThirFixtureSpike
                | SupplementScopeArg::RustcMirFixtureSpike
        ) {
            return Err(
                "`--fixture-shape` requires `--spike rustc-hir-fixture`, `--spike rustc-thir-fixture`, or `--spike rustc-mir-fixture`".to_owned()
            );
        }
        if !paths.is_empty() || function.is_some() {
            return Err("`--fixture-shape` cannot be combined with explicit fixture paths or `--function`".to_owned());
        }
        if matches!(scope, SupplementScopeArg::RustcMirFixtureSpike)
            && !matches!(shape.trim(), "checked-arithmetic" | "call-return" | "branch-control-flow")
        {
            return Err(
                "`--spike rustc-mir-fixture` currently supports only `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`".to_owned()
            );
        }
        let selected = parse_supplement_fixture_shape(scope, &shape)?;
        paths.push(selected.path);
        function = Some(selected.function);
    }
    let family = family.ok_or_else(|| "missing `--family`".to_owned())?;
    match (family, scope) {
        (SupplementFamilyArg::Hir | SupplementFamilyArg::Mir, SupplementScopeArg::RustcThirFixtureSpike) => {
            return Err("rustc THIR fixture spike only supports `--family thir`".to_owned());
        }
        (SupplementFamilyArg::Thir | SupplementFamilyArg::Mir, SupplementScopeArg::RustcHirFixtureSpike) => {
            return Err("rustc HIR fixture spike only supports `--family hir`".to_owned());
        }
        (SupplementFamilyArg::Hir | SupplementFamilyArg::Thir, SupplementScopeArg::RustcMirFixtureSpike) => {
            return Err("rustc MIR fixture spike only supports `--family mir`".to_owned());
        }
        _ => {}
    }
    if matches!((family, scope), (SupplementFamilyArg::Thir, SupplementScopeArg::RustcThirFixtureSpike))
        && !fixture_shape_was_provided
    {
        return Err(
            "`--family thir --spike rustc-thir-fixture` requires explicit `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`"
                .to_owned(),
        );
    }
    if matches!((family, scope), (SupplementFamilyArg::Mir, SupplementScopeArg::RustcMirFixtureSpike))
        && !fixture_shape_was_provided
    {
        return Err("`--family mir --spike rustc-mir-fixture` requires explicit `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`"
            .to_owned());
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    let mode = if emit {
        ObjectMode::SupplementEmit { family, scope }
    } else {
        ObjectMode::SupplementCheck {
            family,
            scope,
            receipt: receipt.ok_or_else(|| "missing `--receipt`".to_owned())?,
        }
    };
    Ok(ObjectArgs {
        mode,
        paths,
        function,
        output_format,
    })
}

fn parse_supplement_family(value: &str) -> Result<SupplementFamilyArg, String> {
    match value {
        "hir" => Ok(SupplementFamilyArg::Hir),
        "thir" => Ok(SupplementFamilyArg::Thir),
        "mir" => Ok(SupplementFamilyArg::Mir),
        other => Err(format!("unsupported supplement family `{other}`; expected `hir`, `thir`, or `mir`")),
    }
}

fn parse_supplement_spike_scope(value: &str) -> Result<SupplementScopeArg, String> {
    match value {
        "rustc-hir-fixture" | "rustc-hir-fixture-spike" => Ok(SupplementScopeArg::RustcHirFixtureSpike),
        "rustc-thir-fixture" | "rustc-thir-fixture-spike" => Ok(SupplementScopeArg::RustcThirFixtureSpike),
        "rustc-mir-fixture" | "rustc-mir-fixture-spike" => Ok(SupplementScopeArg::RustcMirFixtureSpike),
        other => Err(format!(
            "unsupported supplement spike `{other}`; expected `rustc-hir-fixture`, `rustc-thir-fixture`, or `rustc-mir-fixture`"
        )),
    }
}

fn parse_supplement_fixture_shape(
    scope: SupplementScopeArg,
    value: &str,
) -> Result<crate::object_core::SupplementFixtureSelection, String> {
    crate::object_core::parse_supplement_fixture_shape(scope, value)
}

fn required_arg_at(args: &[String], index: usize, flag: &str) -> Result<String, String> {
    let value_index = index.checked_add(1).ok_or_else(|| format!("argument index overflow while parsing `{flag}`"))?;
    args.get(value_index).cloned().ok_or_else(|| format!("missing value after `{flag}`"))
}

// Flag parsing is one linear match over the subcommand's flags; splitting it would hide which flags
// the command accepts.
#[allow(clippy::too_many_lines)]
fn parse_prove(args: &[String], command_line: String) -> Result<ProveArgs, String> {
    let mut registry = None;
    let mut policy_artifacts_dir = None;
    let mut source = Vec::new();
    let mut family = Vec::new();
    let mut rail = Vec::new();
    let mut artifact_dir = None;
    let mut output_format = OutputFormat::Human;
    let mut list = false;
    let mut explain = false;
    let mut candidates = false;
    let mut proof_cards = None;
    let mut proof_refs = Vec::new();
    let mut trust_boundary = None;
    let mut record_negative_check = false;
    let mut mutant_cards = None;
    let mut proof_or_property_id = None;
    let mut mutant_source = None;
    let mut verifier_evidence = None;
    let mut output = None;
    let mut raw_log_retention = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--registry" => {
                registry = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--policy-artifacts-dir" => {
                policy_artifacts_dir = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--source" => {
                source.push(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--family" => {
                family.push(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--rail" => {
                rail.push(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--artifact-dir" => {
                artifact_dir = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--output-format" | "--format" => {
                output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
                index += 2;
            }
            "--list" => {
                list = true;
                index += 1;
            }
            "--explain" => {
                explain = true;
                index += 1;
            }
            "--candidates" => {
                candidates = true;
                index += 1;
            }
            "--json" => {
                output_format = OutputFormat::Json;
                index += 1;
            }
            "--proof-cards" => {
                proof_cards = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--proof-ref" => {
                proof_refs.push(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--trust-boundary" => {
                trust_boundary = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--record-negative-check" => {
                record_negative_check = true;
                index += 1;
            }
            "--mutant-cards" => {
                mutant_cards = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--proof-or-property-id" => {
                proof_or_property_id = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--mutant-source" => {
                mutant_source = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--verifier-evidence" => {
                verifier_evidence = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--output" => {
                output = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--raw-log-retention" => {
                raw_log_retention = Some(RawLogRetention::parse(&required_arg_at(args, index, arg)?)?);
                index += 2;
            }
            _ if arg.starts_with("--registry=") => {
                registry = Some(PathBuf::from(arg.trim_start_matches("--registry=")));
                index += 1;
            }
            _ if arg.starts_with("--policy-artifacts-dir=") => {
                policy_artifacts_dir = Some(PathBuf::from(arg.trim_start_matches("--policy-artifacts-dir=")));
                index += 1;
            }
            _ if arg.starts_with("--source=") => {
                source.push(PathBuf::from(arg.trim_start_matches("--source=")));
                index += 1;
            }
            _ if arg.starts_with("--family=") => {
                family.push(arg.trim_start_matches("--family=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--rail=") => {
                rail.push(arg.trim_start_matches("--rail=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--artifact-dir=") => {
                artifact_dir = Some(PathBuf::from(arg.trim_start_matches("--artifact-dir=")));
                index += 1;
            }
            _ if arg.starts_with("--proof-cards=") => {
                proof_cards = Some(PathBuf::from(arg.trim_start_matches("--proof-cards=")));
                index += 1;
            }
            _ if arg.starts_with("--proof-ref=") => {
                proof_refs.push(PathBuf::from(arg.trim_start_matches("--proof-ref=")));
                index += 1;
            }
            _ if arg.starts_with("--trust-boundary=") => {
                trust_boundary = Some(PathBuf::from(arg.trim_start_matches("--trust-boundary=")));
                index += 1;
            }
            _ if arg.starts_with("--mutant-cards=") => {
                mutant_cards = Some(PathBuf::from(arg.trim_start_matches("--mutant-cards=")));
                index += 1;
            }
            _ if arg.starts_with("--proof-or-property-id=") => {
                proof_or_property_id = Some(arg.trim_start_matches("--proof-or-property-id=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--mutant-source=") => {
                mutant_source = Some(arg.trim_start_matches("--mutant-source=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--verifier-evidence=") => {
                verifier_evidence = Some(PathBuf::from(arg.trim_start_matches("--verifier-evidence=")));
                index += 1;
            }
            _ if arg.starts_with("--output=") => {
                output = Some(PathBuf::from(arg.trim_start_matches("--output=")));
                index += 1;
            }
            _ if arg.starts_with("--raw-log-retention=") => {
                raw_log_retention = Some(RawLogRetention::parse(arg.trim_start_matches("--raw-log-retention="))?);
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ => return Err(format!("unsupported prove argument `{arg}`")),
        }
    }

    if output_format == OutputFormat::Sarif {
        return Err("prove does not support SARIF output; use human or json".to_owned());
    }
    if (candidates || record_negative_check) && raw_log_retention.is_some() {
        return Err("`--raw-log-retention` applies only when running proof rails".to_owned());
    }
    let raw_log_retention = raw_log_retention.unwrap_or_default();

    if record_negative_check {
        if candidates || list || explain {
            return Err(
                "`--record-negative-check` cannot be combined with `--candidates`, `--list`, or `--explain`".to_owned()
            );
        }
        let proof_cards =
            proof_cards.ok_or_else(|| "`--record-negative-check` requires `--proof-cards PATH`".to_owned())?;
        let mutant_cards =
            mutant_cards.ok_or_else(|| "`--record-negative-check` requires `--mutant-cards PATH`".to_owned())?;
        let proof_or_property_id = proof_or_property_id
            .ok_or_else(|| "`--record-negative-check` requires `--proof-or-property-id ID`".to_owned())?;
        let mutant_source =
            mutant_source.ok_or_else(|| "`--record-negative-check` requires `--mutant-source PATH`".to_owned())?;
        return Ok(ProveArgs {
            registry,
            policy_artifacts_dir,
            source,
            family,
            rail,
            artifact_dir: artifact_dir.unwrap_or_else(|| PathBuf::from("artifacts/octet-proofs")),
            output_format,
            command_line,
            list,
            explain,
            candidates,
            proof_cards: Some(proof_cards.clone()),
            proof_refs,
            trust_boundary,
            negative_check: Some(NegativeCheckArgs {
                proof_cards,
                mutant_cards,
                proof_or_property_id,
                mutant_source,
                verifier_evidence,
                output,
            }),
            raw_log_retention,
        });
    }

    if (proof_cards.is_some() || !proof_refs.is_empty() || trust_boundary.is_some()) && !candidates {
        return Err("`--proof-cards`, `--proof-ref`, and `--trust-boundary` require `--candidates`".to_owned());
    }
    if mutant_cards.is_some()
        || proof_or_property_id.is_some()
        || mutant_source.is_some()
        || verifier_evidence.is_some()
        || output.is_some()
    {
        return Err("negative-check flags require `--record-negative-check`".to_owned());
    }
    if candidates {
        if !rail.is_empty() || !family.is_empty() {
            return Err("`--candidates` does not accept `--rail` or `--family`".to_owned());
        }
        return Ok(ProveArgs {
            registry,
            policy_artifacts_dir,
            source,
            family,
            rail,
            artifact_dir: artifact_dir.unwrap_or_else(|| PathBuf::from("artifacts/octet-proofs")),
            output_format,
            command_line,
            list,
            explain,
            candidates,
            proof_cards,
            proof_refs,
            trust_boundary,
            negative_check: None,
            raw_log_retention,
        });
    }

    if registry.is_some() == policy_artifacts_dir.is_some() {
        return Err("prove requires exactly one of `--registry PATH` or `--policy-artifacts-dir PATH`".to_owned());
    }
    if source.is_empty() {
        return Err("prove requires at least one `--source PATH`".to_owned());
    }

    Ok(ProveArgs {
        registry,
        policy_artifacts_dir,
        source,
        family,
        rail,
        artifact_dir: artifact_dir.unwrap_or_else(|| PathBuf::from("artifacts/octet-proofs")),
        output_format,
        command_line,
        list,
        explain,
        candidates,
        proof_cards,
        proof_refs,
        trust_boundary,
        negative_check: None,
        raw_log_retention,
    })
}

fn parse_proof_ref(args: &[String]) -> Result<ProofRefArgs, String> {
    match args.first().map(String::as_str) {
        Some("validate") => parse_proof_ref_validate(&args[1..]),
        Some("scaffold") => parse_proof_ref_scaffold(&args[1..]),
        Some(other) => Err(format!("unsupported proof-ref subcommand `{other}`; expected `validate` or `scaffold`")),
        None => Err("missing proof-ref subcommand; expected `validate` or `scaffold`".to_owned()),
    }
}

fn parse_proof_ref_validate(args: &[String]) -> Result<ProofRefArgs, String> {
    let mut proof_cards = None;
    let mut reference = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--proof-cards" => {
                proof_cards = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--ref" => {
                reference = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--output-format" | "--format" => {
                output_format = parse_output_format(&required_arg_at(args, index, arg)?)?;
                index += 2;
            }
            _ if arg.starts_with("--proof-cards=") => {
                proof_cards = Some(PathBuf::from(arg.trim_start_matches("--proof-cards=")));
                index += 1;
            }
            _ if arg.starts_with("--ref=") => {
                reference = Some(PathBuf::from(arg.trim_start_matches("--ref=")));
                index += 1;
            }
            _ if arg.starts_with("--output-format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--output-format="))?;
                index += 1;
            }
            _ if arg.starts_with("--format=") => {
                output_format = parse_output_format(arg.trim_start_matches("--format="))?;
                index += 1;
            }
            _ => return Err(format!("unsupported proof-ref validate argument `{arg}`")),
        }
    }
    if output_format == OutputFormat::Sarif {
        return Err("proof-ref does not support SARIF output; use human or json".to_owned());
    }
    Ok(ProofRefArgs {
        mode: ProofRefMode::Validate(ProofRefValidateArgs {
            proof_cards: proof_cards.ok_or_else(|| "proof-ref validate requires `--proof-cards PATH`".to_owned())?,
            reference: reference.ok_or_else(|| "proof-ref validate requires `--ref PATH`".to_owned())?,
            output_format,
        }),
    })
}

fn parse_proof_ref_scaffold(args: &[String]) -> Result<ProofRefArgs, String> {
    let mut proof_cards = None;
    let mut proof_or_property_id = None;
    let mut reference_id = None;
    let mut consumer_context = None;
    let mut consumer_source = None;
    let mut anchor = None;
    let mut output = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--proof-cards" => {
                proof_cards = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--proof-or-property-id" => {
                proof_or_property_id = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--reference-id" => {
                reference_id = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--consumer-context" => {
                consumer_context = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--consumer-source" => {
                consumer_source = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            "--anchor" => {
                anchor = Some(required_arg_at(args, index, arg)?);
                index += 2;
            }
            "--output" => {
                output = Some(PathBuf::from(required_arg_at(args, index, arg)?));
                index += 2;
            }
            _ if arg.starts_with("--proof-cards=") => {
                proof_cards = Some(PathBuf::from(arg.trim_start_matches("--proof-cards=")));
                index += 1;
            }
            _ if arg.starts_with("--proof-or-property-id=") => {
                proof_or_property_id = Some(arg.trim_start_matches("--proof-or-property-id=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--reference-id=") => {
                reference_id = Some(arg.trim_start_matches("--reference-id=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--consumer-context=") => {
                consumer_context = Some(arg.trim_start_matches("--consumer-context=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--consumer-source=") => {
                consumer_source = Some(PathBuf::from(arg.trim_start_matches("--consumer-source=")));
                index += 1;
            }
            _ if arg.starts_with("--anchor=") => {
                anchor = Some(arg.trim_start_matches("--anchor=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--output=") => {
                output = Some(PathBuf::from(arg.trim_start_matches("--output=")));
                index += 1;
            }
            _ => return Err(format!("unsupported proof-ref scaffold argument `{arg}`")),
        }
    }
    Ok(ProofRefArgs {
        mode: ProofRefMode::Scaffold(ProofRefScaffoldArgs {
            proof_cards: proof_cards.ok_or_else(|| "proof-ref scaffold requires `--proof-cards PATH`".to_owned())?,
            proof_or_property_id: proof_or_property_id
                .ok_or_else(|| "proof-ref scaffold requires `--proof-or-property-id ID`".to_owned())?,
            reference_id: reference_id.ok_or_else(|| "proof-ref scaffold requires `--reference-id ID`".to_owned())?,
            consumer_context: consumer_context
                .ok_or_else(|| "proof-ref scaffold requires `--consumer-context TEXT`".to_owned())?,
            consumer_source: consumer_source
                .ok_or_else(|| "proof-ref scaffold requires `--consumer-source PATH`".to_owned())?,
            anchor: anchor.ok_or_else(|| "proof-ref scaffold requires `--anchor TEXT`".to_owned())?,
            output,
        }),
    })
}

fn parse_provider_manifest(args: &[String]) -> Result<ProviderManifestArgs, String> {
    match args.first().map(String::as_str) {
        Some("export") => parse_provider_manifest_export(&args[1..]),
        Some("validate") => parse_provider_manifest_validate(&args[1..]),
        Some(other) => Err(format!("unsupported provider-manifest subcommand `{other}`")),
        None => Err("missing provider-manifest subcommand".to_owned()),
    }
}

fn parse_provider_manifest_export(args: &[String]) -> Result<ProviderManifestArgs, String> {
    let mut driver = None;
    let mut lint_library = None;
    let mut config = None;
    let mut standards_policy = None;
    let mut rustc = None;
    let mut profile = None;
    let mut required_lints = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--driver" => {
                driver = Some(PathBuf::from(required_arg_at(args, index, "--driver")?));
                index += 2;
            }
            "--lint-library" => {
                lint_library = Some(PathBuf::from(required_arg_at(args, index, "--lint-library")?));
                index += 2;
            }
            "--config" => {
                config = Some(PathBuf::from(required_arg_at(args, index, "--config")?));
                index += 2;
            }
            "--standards-policy" => {
                standards_policy = Some(PathBuf::from(required_arg_at(args, index, "--standards-policy")?));
                index += 2;
            }
            "--rustc" => {
                rustc = Some(PathBuf::from(required_arg_at(args, index, "--rustc")?));
                index += 2;
            }
            "--profile" => {
                profile = Some(required_arg_at(args, index, "--profile")?);
                index += 2;
            }
            "--required-lint" => {
                required_lints.push(required_arg_at(args, index, "--required-lint")?);
                index += 2;
            }
            _ if arg.starts_with("--driver=") => {
                driver = Some(PathBuf::from(arg.trim_start_matches("--driver=")));
                index += 1;
            }
            _ if arg.starts_with("--lint-library=") => {
                lint_library = Some(PathBuf::from(arg.trim_start_matches("--lint-library=")));
                index += 1;
            }
            _ if arg.starts_with("--config=") => {
                config = Some(PathBuf::from(arg.trim_start_matches("--config=")));
                index += 1;
            }
            _ if arg.starts_with("--standards-policy=") => {
                standards_policy = Some(PathBuf::from(arg.trim_start_matches("--standards-policy=")));
                index += 1;
            }
            _ if arg.starts_with("--rustc=") => {
                rustc = Some(PathBuf::from(arg.trim_start_matches("--rustc=")));
                index += 1;
            }
            _ if arg.starts_with("--profile=") => {
                profile = Some(arg.trim_start_matches("--profile=").to_owned());
                index += 1;
            }
            _ if arg.starts_with("--required-lint=") => {
                required_lints.push(arg.trim_start_matches("--required-lint=").to_owned());
                index += 1;
            }
            _ => return Err(format!("unsupported provider-manifest export argument `{arg}`")),
        }
    }
    Ok(ProviderManifestArgs {
        mode: ProviderManifestMode::Export {
            driver: driver.ok_or_else(|| "missing `--driver`".to_owned())?,
            lint_library: lint_library.ok_or_else(|| "missing `--lint-library`".to_owned())?,
            config: config.ok_or_else(|| "missing `--config`".to_owned())?,
            standards_policy,
            rustc,
            profile,
            required_lints,
        },
    })
}

fn parse_provider_manifest_validate(args: &[String]) -> Result<ProviderManifestArgs, String> {
    let mut manifest = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--manifest" {
            manifest = Some(PathBuf::from(required_arg_at(args, index, "--manifest")?));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--manifest=") {
            manifest = Some(PathBuf::from(value));
            index += 1;
        } else {
            return Err(format!("unsupported provider-manifest validate argument `{arg}`"));
        }
    }
    Ok(ProviderManifestArgs {
        mode: ProviderManifestMode::Validate {
            manifest: manifest.ok_or_else(|| "missing `--manifest`".to_owned())?,
        },
    })
}

fn parse_transcript(args: &[String]) -> Result<TranscriptArgs, String> {
    let mut path = None;
    let mut output_format = OutputFormat::Human;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--output-format" || arg == "--format" {
            output_format =
                parse_output_format(args.get(index + 1).ok_or_else(|| format!("missing value after `{arg}`"))?)?;
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--output-format=").or_else(|| arg.strip_prefix("--format=")) {
            output_format = parse_output_format(value)?;
            index += 1;
        } else if arg.starts_with('-') {
            return Err(format!("unsupported transcript argument `{arg}`"));
        } else if path.is_none() {
            path = Some(PathBuf::from(arg));
            index += 1;
        } else {
            return Err(format!("unexpected extra transcript path `{arg}`"));
        }
    }
    Ok(TranscriptArgs {
        path: path.ok_or_else(|| "missing transcript path".to_owned())?,
        output_format,
    })
}

fn parse_fix(args: &[String]) -> Result<FixArgs, String> {
    let mut plan: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut output_format: Option<OutputFormat> = None;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(flag, value)| (flag, Some(value)));
        let mut take_value = || {
            if let Some(value) = inline_value {
                return Ok(value);
            }
            index += 1;
            args.get(index).map(String::as_str).ok_or_else(|| format!("missing value after `{flag}`"))
        };
        match flag {
            "--plan" if plan.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--plan` expects a non-empty file path".to_owned());
                }
                plan = Some(PathBuf::from(value));
            }
            "--root" if root.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--root` expects a non-empty directory path".to_owned());
                }
                root = Some(PathBuf::from(value));
            }
            "--dry-run" if inline_value.is_none() && !dry_run => dry_run = true,
            "--output-format" if output_format.is_none() => {
                let parsed = parse_output_format(take_value()?)?;
                if parsed == OutputFormat::Sarif {
                    return Err("`cargo octet fix` supports `--output-format human|json` only".to_owned());
                }
                output_format = Some(parsed);
            }
            "--plan" | "--root" | "--output-format" => {
                return Err(format!("`{flag}` may be provided only once"));
            }
            "--dry-run" if inline_value.is_none() => {
                return Err("`--dry-run` may be provided only once".to_owned());
            }
            _ => return Err(format!("unsupported fix argument `{arg}`")),
        }
        index += 1;
    }

    let plan = plan.ok_or_else(|| "`cargo octet fix` requires `--plan <RUSTFIX_JSON>`".to_owned())?;
    Ok(FixArgs {
        plan,
        root: root.unwrap_or_else(|| PathBuf::from(".")),
        dry_run,
        output_format: output_format.unwrap_or(OutputFormat::Human),
    })
}

// Flag parsing is one linear match over the subcommand's flags; splitting it would hide which flags
// the command accepts.
fn parse_seams(args: &[String]) -> Result<SeamsArgs, String> {
    let mut paths = Vec::new();
    let mut output_format = None;
    let mut min_tokens = None;
    let mut include_tests = false;
    let mut cross_repo: Option<(&str, vein_core::CrossRepoPolicy)> = None;
    let mut fail_on_seams = false;
    let mut fleet_index: Option<PathBuf> = None;
    let mut algo_equiv = false;
    let mut semantic_drift = false;
    let mut rust_nickel_drift = false;
    let mut nickel_drift = false;
    let mut diff_base: Option<String> = None;
    let mut changed_only = false;
    let mut cache_dir: Option<PathBuf> = None;
    let mut no_cache = false;
    let mut ban_raw_domain_validators = false;
    let mut mir_json: Option<PathBuf> = None;
    let mut ban_raw_domain_strings = false;
    let mut kamacite_receipts: Vec<PathBuf> = Vec::new();
    let mut emit_rustfix: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(flag, value)| (flag, Some(value)));
        let mut take_value = || {
            if let Some(value) = inline_value {
                return Ok(value);
            }
            index += 1;
            args.get(index).map(String::as_str).ok_or_else(|| format!("missing value after `{flag}`"))
        };
        match flag {
            "--output-format" if output_format.is_none() => output_format = Some(parse_output_format(take_value()?)?),
            "--min-tokens" if min_tokens.is_none() => {
                let value = take_value()?;
                let tokens = value
                    .parse::<usize>()
                    .ok()
                    .filter(|tokens| *tokens > 0)
                    .ok_or_else(|| format!("`--min-tokens` expects a positive integer, got `{value}`"))?;
                min_tokens = Some(tokens);
            }
            "--include-tests" if inline_value.is_none() && !include_tests => include_tests = true,
            "--fail-on-seams" if inline_value.is_none() && !fail_on_seams => fail_on_seams = true,
            "--algo-equiv" if inline_value.is_none() && !algo_equiv => algo_equiv = true,
            "--semantic-drift" if inline_value.is_none() && !semantic_drift => semantic_drift = true,
            "--rust-nickel-drift" if inline_value.is_none() && !rust_nickel_drift => rust_nickel_drift = true,
            "--nickel-drift" if inline_value.is_none() && !nickel_drift => nickel_drift = true,
            "--ban-raw-domain-validators" if inline_value.is_none() && !ban_raw_domain_validators => {
                ban_raw_domain_validators = true;
            }
            "--ban-raw-domain-strings" if inline_value.is_none() && !ban_raw_domain_strings => {
                ban_raw_domain_strings = true;
            }
            "--kamacite-receipt" => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--kamacite-receipt` expects a non-empty file path".to_owned());
                }
                kamacite_receipts.push(PathBuf::from(value));
            }
            "--emit-rustfix" if emit_rustfix.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--emit-rustfix` expects a non-empty file path".to_owned());
                }
                emit_rustfix = Some(PathBuf::from(value));
            }
            "--fleet-index" if fleet_index.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--fleet-index` expects a non-empty file path".to_owned());
                }
                fleet_index = Some(PathBuf::from(value));
            }
            "--mir-json" if mir_json.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--mir-json` expects a non-empty file path".to_owned());
                }
                mir_json = Some(PathBuf::from(value));
            }
            "--diff-base" if diff_base.is_none() => {
                let value = take_value()?.trim();
                if value.is_empty() || value.starts_with('-') {
                    return Err(format!("`--diff-base` expects a git revision, got `{value}`"));
                }
                diff_base = Some(value.to_owned());
            }
            "--changed-only" if inline_value.is_none() && !changed_only => changed_only = true,
            "--cache-dir" if cache_dir.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--cache-dir` expects a non-empty directory path".to_owned());
                }
                cache_dir = Some(PathBuf::from(value));
            }
            "--no-cache" if inline_value.is_none() && !no_cache => no_cache = true,
            "--include-same-repo" | "--cross-repo-only" if inline_value.is_none() => {
                if let Some((previous, _)) = cross_repo {
                    return Err(if previous == flag {
                        format!("`{flag}` may be provided only once")
                    } else {
                        format!("`{previous}` and `{flag}` select conflicting seam pair policies")
                    });
                }
                let policy = if flag == "--include-same-repo" {
                    vein_core::CrossRepoPolicy::IncludeSameRepo
                } else {
                    vein_core::CrossRepoPolicy::CrossRepoOnly
                };
                cross_repo = Some((flag, policy));
            }
            "--output-format" | "--min-tokens" | "--fleet-index" | "--mir-json" | "--diff-base" | "--emit-rustfix"
            | "--cache-dir" => {
                return Err(format!("`{flag}` may be provided only once"));
            }
            "--include-tests"
            | "--fail-on-seams"
            | "--algo-equiv"
            | "--semantic-drift"
            | "--rust-nickel-drift"
            | "--nickel-drift"
            | "--ban-raw-domain-validators"
            | "--ban-raw-domain-strings"
            | "--changed-only"
            | "--no-cache"
                if inline_value.is_none() =>
            {
                return Err(format!("`{flag}` may be provided only once"));
            }
            _ if arg.starts_with('-') => return Err(format!("unsupported seams argument `{arg}`")),
            _ => paths.push(PathBuf::from(arg)),
        }
        index += 1;
    }
    if changed_only && diff_base.is_none() {
        return Err("`--changed-only` requires `--diff-base <REV>`".to_owned());
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    Ok(SeamsArgs {
        paths,
        output_format: output_format.unwrap_or(OutputFormat::Human),
        min_tokens,
        include_tests,
        cross_repo: cross_repo.map(|(_, policy)| policy),
        fail_on_seams,
        fleet_index,
        algo_equiv,
        semantic_drift,
        rust_nickel_drift,
        nickel_drift,
        diff_base,
        changed_only,
        cache_dir,
        no_cache,
        ban_raw_domain_validators,
        mir_json,
        ban_raw_domain_strings,
        kamacite_receipts,
        emit_rustfix,
    })
}

fn parse_init(args: &[String]) -> Result<InitArgs, String> {
    let mut repo: Option<PathBuf> = None;
    let mut profile: Option<String> = None;
    let mut dry_run = false;
    let mut force = false;
    let mut output_format: Option<OutputFormat> = None;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(flag, value)| (flag, Some(value)));
        let mut take_value = || {
            if let Some(value) = inline_value {
                return Ok(value);
            }
            index += 1;
            args.get(index).map(String::as_str).ok_or_else(|| format!("missing value after `{flag}`"))
        };

        match flag {
            "--repo" if repo.is_none() => {
                let value = take_value()?;
                if value.is_empty() {
                    return Err("`--repo` must not be empty".to_owned());
                }
                repo = Some(PathBuf::from(value));
            }
            "--profile" if profile.is_none() => {
                let value = take_value()?;
                crate::init::validate_profile(value)?;
                profile = Some(value.to_owned());
            }
            "--dry-run" if inline_value.is_none() && !dry_run => dry_run = true,
            "--force" if inline_value.is_none() && !force => force = true,
            "--output-format" if output_format.is_none() => {
                let parsed = parse_output_format(take_value()?)?;
                if parsed == OutputFormat::Sarif {
                    return Err(
                        "`cargo octet init` does not support `--output-format sarif`; use `human` or `json`".to_owned()
                    );
                }
                output_format = Some(parsed);
            }
            "--repo" | "--profile" | "--output-format" => {
                return Err(format!("`{flag}` may be provided only once"));
            }
            "--dry-run" | "--force" if inline_value.is_none() => {
                return Err(format!("`{flag}` may be provided only once"));
            }
            _ => return Err(format!("unsupported init argument `{arg}`")),
        }
        index += 1;
    }

    Ok(InitArgs {
        repo: repo.unwrap_or_else(|| PathBuf::from(".")),
        profile: profile.unwrap_or_else(|| "robust".to_owned()),
        dry_run,
        force,
        output_format: output_format.unwrap_or(OutputFormat::Human),
    })
}

fn parse_output_format(value: &str) -> Result<OutputFormat, String> {
    match value {
        "human" => Ok(OutputFormat::Human),
        "json" => Ok(OutputFormat::Json),
        "sarif" => Ok(OutputFormat::Sarif),
        other => Err(format!("unsupported output format `{other}`; expected `human`, `json`, or `sarif`")),
    }
}

pub(crate) fn format_command_line(program: &str, args: &[String]) -> String {
    std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(shell_quote)
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(argument: &str) -> String {
    if !argument.is_empty() && argument.chars().all(is_shell_safe) {
        return argument.to_owned();
    }

    format!("'{}'", argument.replace('\'', "'\"'\"'"))
}

fn is_shell_safe(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '/' | ':' | '=' | '@')
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use super::AdmissionMode;
    use super::CommandArgs;
    use super::EvidenceIndexMode;
    use super::FingerprintMode;
    use super::HelpTopic;
    use super::MigrateMode;
    use super::ObjectMode;
    use super::OutputFormat;
    use super::ProofRefMode;
    use super::RequirementsMode;
    use super::format_command_line;
    use super::help_text;
    use super::parse;

    const EXPECTED_BINARY_DECLARATION_COUNT: usize = 1;

    #[test]
    fn octet_identity_surfaces() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let manifest = std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", manifest_path.display()));

        assert!(manifest.contains("[package]\nname = \"cargo-octet\""));
        assert_eq!(
            manifest.matches("[[bin]]\nname = \"cargo-octet\"\npath = \"src/main.rs\"").count(),
            EXPECTED_BINARY_DECLARATION_COUNT,
            "canonical cargo-octet binary must be declared exactly once"
        );
        assert_eq!(
            manifest.matches("[[bin]]\nname = \"cargo-slotcar\"\npath = \"src/bin/cargo-slotcar.rs\"").count(),
            EXPECTED_BINARY_DECLARATION_COUNT,
            "legacy cargo-slotcar binary remains one explicit compatibility alias"
        );
        assert_eq!(
            manifest
                .matches("[[bin]]\nname = \"cargo-tigerstyle\"\npath = \"src/bin/cargo-tigerstyle.rs\"")
                .count(),
            EXPECTED_BINARY_DECLARATION_COUNT,
            "Tiger Style binary remains one explicit compatibility alias"
        );
        assert!(!manifest.contains("[package]\nname = \"cargo-slotcar\""));

        let canonical = parse(["cargo", "octet", "check", "--output-format", "json"].map(OsString::from))
            .expect("parse canonical check args");
        let alias = parse(["cargo", "slotcar", "check", "--output-format", "json"].map(OsString::from))
            .expect("parse compatibility check args");
        match (canonical, alias) {
            (CommandArgs::Check(canonical_args), CommandArgs::Check(alias_args)) => {
                assert_eq!(canonical_args.command_line, "cargo octet check --output-format json");
                assert_eq!(alias_args.command_line, canonical_args.command_line);
            }
            other => panic!("expected check args, got {other:?}"),
        }
    }

    #[test]
    fn octet_config_and_command_paths() {
        let parsed = parse(["cargo", "octet", "check", "--", "--all-targets"].map(OsString::from))
            .expect("parse canonical check command");
        match parsed {
            CommandArgs::Check(args) => {
                assert_eq!(args.command_line, "cargo octet check -- --all-targets");
                assert_eq!(args.cargo_check_args.as_deref(), Some(["--all-targets".to_owned()].as_slice()));
            }
            other => panic!("expected check args, got {other:?}"),
        }

        let error = parse(["cargo", "octet", "unknown"].map(OsString::from)).expect_err("unknown command should fail");
        assert!(error.contains("unknown subcommand"));
    }

    #[test]
    fn check_parse_accepts_one_strict_profile_selection() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "check",
                "--profile=deterministic-core",
                "-p",
                "domain",
            ]
            .map(OsString::from),
        )
        .expect("parse strict profile selection");

        match parsed {
            CommandArgs::Check(args) => {
                assert_eq!(args.profile.as_deref(), Some("deterministic-core"));
                assert_eq!(args.scope_args, ["-p", "domain"]);
            }
            other => panic!("expected check args, got {other:?}"),
        }

        let missing = parse(["cargo", "octet", "check", "--profile"].map(OsString::from))
            .expect_err("missing profile value fails");
        let duplicate = parse(
            [
                "cargo",
                "octet",
                "check",
                "--profile",
                "robust",
                "--profile=bounded-systems",
            ]
            .map(OsString::from),
        )
        .expect_err("duplicate profile selection fails");
        assert!(missing.contains("missing value after `--profile`"));
        assert!(duplicate.contains("may be provided only once"));
    }

    // r[verify octet.effect_closure.cli]
    #[test]
    fn admission_parse_requires_explicit_profile_and_closure() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "admit",
                "--profile=deterministic-core",
                "--closure",
                "--policy",
                "policy.json",
                "--artifact-dir=artifacts/admission",
                "-p",
                "domain",
                "--",
                "--lib",
            ]
            .map(OsString::from),
        )
        .expect("parse closure admission");

        match parsed {
            CommandArgs::Admit(args) => {
                assert_eq!(args.artifact_dir, std::path::PathBuf::from("artifacts/admission"));
                match args.mode {
                    AdmissionMode::Run {
                        profile,
                        closure,
                        policy,
                        kamacite_effect_profile,
                        semantic_effect_profile: _,
                        scope_args,
                        cargo_check_args,
                    } => {
                        assert_eq!(profile, "deterministic-core");
                        assert!(closure);
                        assert_eq!(policy, std::path::PathBuf::from("policy.json"));
                        assert_eq!(kamacite_effect_profile, None);
                        assert_eq!(scope_args, ["-p", "domain"]);
                        assert_eq!(cargo_check_args.as_deref(), Some(["--lib".to_owned()].as_slice()));
                    }
                    AdmissionMode::Verify { .. } => panic!("expected admission run mode"),
                }
            }
            other => panic!("expected admission args, got {other:?}"),
        }

        let missing_profile =
            parse(["cargo", "octet", "admit", "--closure"].map(OsString::from)).expect_err("missing profile fails");
        let missing_closure = parse(["cargo", "octet", "admit", "--profile", "deterministic-core"].map(OsString::from))
            .expect_err("missing closure fails");
        assert!(missing_profile.contains("requires `--profile deterministic-core`"));
        assert!(missing_closure.contains("requires explicit `--closure`"));
    }

    // r[verify octet.effect_closure.kamacite_cli]
    #[test]
    fn admission_parse_accepts_optional_kamacite_profile_once() {
        for flag in ["--kamacite-effect-profile", "--kamacite-effect-profile=kamacite.json"] {
            let mut args = vec![
                "cargo".to_owned(),
                "octet".to_owned(),
                "admit".to_owned(),
                "--profile".to_owned(),
                "deterministic-core".to_owned(),
                "--closure".to_owned(),
            ];
            if flag.starts_with("--kamacite-effect-profile=") {
                args.push(flag.to_owned());
            } else {
                args.push(flag.to_owned());
                args.push("kamacite.json".to_owned());
            }
            args.push("--".to_owned());
            args.push("--target".to_owned());
            args.push("x86_64-unknown-linux-gnu".to_owned());
            let parsed = parse(args.into_iter().map(OsString::from)).expect("parse Kamacite profile");
            match parsed {
                CommandArgs::Admit(args) => match args.mode {
                    AdmissionMode::Run {
                        kamacite_effect_profile,
                        ..
                    } => {
                        assert_eq!(kamacite_effect_profile, Some(std::path::PathBuf::from("kamacite.json")));
                    }
                    AdmissionMode::Verify { .. } => panic!("expected admission run mode"),
                },
                other => panic!("expected admission args, got {other:?}"),
            }
        }
        let duplicate = parse(
            [
                "cargo",
                "octet",
                "admit",
                "--profile",
                "deterministic-core",
                "--closure",
                "--kamacite-effect-profile",
                "a.json",
                "--kamacite-effect-profile=b.json",
            ]
            .map(OsString::from),
        )
        .expect_err("duplicate Kamacite profile fails");
        assert!(duplicate.contains("may be provided only once"), "{duplicate}");
    }

    #[test]
    fn admission_help_does_not_overclaim_comparison_authority() {
        let help = help_text(HelpTopic::Admit);
        assert!(
            crate::kamacite_effect_closure::validate_claim_boundary(help).is_empty(),
            "{:?}",
            crate::kamacite_effect_closure::validate_claim_boundary(help)
        );
    }

    // r[verify octet.effect_closure.evidence.tamper]
    #[test]
    fn admission_verify_parse_requires_artifact_dir_and_rejects_sarif() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "admit",
                "verify",
                "--artifact-dir",
                "artifacts/admission",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse admission verification");
        match parsed {
            CommandArgs::Admit(args) => {
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(matches!(args.mode, AdmissionMode::Verify { .. }));
            }
            other => panic!("expected admission args, got {other:?}"),
        }

        let missing = parse(["cargo", "octet", "admit", "verify"].map(OsString::from))
            .expect_err("missing artifact directory fails");
        let sarif = parse(
            [
                "cargo",
                "octet",
                "admit",
                "verify",
                "--artifact-dir",
                "artifacts/admission",
                "--output-format=sarif",
            ]
            .map(OsString::from),
        )
        .expect_err("SARIF verification fails");
        assert!(missing.contains("requires `--artifact-dir PATH`"));
        assert!(sarif.contains("supports human or json"));
    }

    #[test]
    fn admission_verify_parse_requires_auth_inputs_together() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "admit",
                "verify",
                "--artifact-dir",
                "artifacts/admission",
                "--auth-policy",
                "consumer-auth-policy.json",
                "--auth-evidence=consumer-auth-evidence.json",
            ]
            .map(OsString::from),
        )
        .expect("parse admission authentication");
        match parsed {
            CommandArgs::Admit(args) => match args.mode {
                AdmissionMode::Verify {
                    auth_policy,
                    auth_evidence,
                } => {
                    assert_eq!(auth_policy, Some(std::path::PathBuf::from("consumer-auth-policy.json")));
                    assert_eq!(auth_evidence, Some(std::path::PathBuf::from("consumer-auth-evidence.json")));
                }
                AdmissionMode::Run { .. } => panic!("expected admission verification"),
            },
            other => panic!("expected admission args, got {other:?}"),
        }

        let missing = parse(
            [
                "cargo",
                "octet",
                "admit",
                "verify",
                "--artifact-dir",
                "artifacts/admission",
                "--auth-policy",
                "consumer-auth-policy.json",
            ]
            .map(OsString::from),
        )
        .expect_err("auth policy without evidence fails");
        assert!(missing.contains("requires both `--auth-policy` and `--auth-evidence`"));

        let duplicate = parse(
            [
                "cargo",
                "octet",
                "admit",
                "verify",
                "--artifact-dir",
                "artifacts/admission",
                "--auth-policy",
                "a.json",
                "--auth-policy",
                "b.json",
            ]
            .map(OsString::from),
        )
        .expect_err("duplicate auth policy fails");
        assert!(duplicate.contains("`--auth-policy` may be provided only once"));
    }

    #[test]
    fn benchmark_parse_accepts_recorded_execute_and_verify_modes() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "benchmark",
                "experiment",
                "--input",
                "standards/benchmark/benchmark-experiment-observations.json",
                "--artifact-dir",
                "artifacts/octet-benchmark",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse recorded benchmark");
        match parsed {
            CommandArgs::Benchmark(args) => {
                assert_eq!(
                    args.experiment.input,
                    Some(std::path::PathBuf::from("standards/benchmark/benchmark-experiment-observations.json"))
                );
                assert!(!args.experiment.execute);
                assert!(!args.experiment.verify);
                assert_eq!(args.experiment.output_format, OutputFormat::Json);
            }
            other => panic!("expected benchmark args, got {other:?}"),
        }

        let parsed = parse(
            [
                "cargo",
                "octet",
                "benchmark",
                "experiment",
                "--execute",
                "--workspace-root",
                "corpus",
            ]
            .map(OsString::from),
        )
        .expect("parse executed benchmark");
        match parsed {
            CommandArgs::Benchmark(args) => {
                assert!(args.experiment.execute);
                assert_eq!(args.experiment.workspace_root, std::path::PathBuf::from("corpus"));
            }
            other => panic!("expected benchmark args, got {other:?}"),
        }

        let parsed = parse(
            [
                "cargo",
                "octet",
                "benchmark",
                "experiment",
                "--verify",
                "--artifact",
                "artifact.json",
            ]
            .map(OsString::from),
        )
        .expect("parse benchmark verification");
        match parsed {
            CommandArgs::Benchmark(args) => {
                assert!(args.experiment.verify);
                assert_eq!(args.experiment.artifact, Some(std::path::PathBuf::from("artifact.json")));
            }
            other => panic!("expected benchmark args, got {other:?}"),
        }

        let error = parse(["cargo", "octet", "benchmark", "experiment", "--execute", "--verify"].map(OsString::from))
            .expect_err("execute and verify conflict");
        assert!(error.contains("mutually exclusive"));
    }

    #[test]
    fn check_parse_accepts_function_address_adoption_options() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "check",
                "--function-addresses=warn",
                "--function-address-path",
                "crates/core/src",
                "--function-address-baseline=artifacts/function-addresses.json",
                "--",
                "--all-targets",
            ]
            .map(OsString::from),
        )
        .expect("parse function-address check options");

        match parsed {
            CommandArgs::Check(args) => {
                assert_eq!(args.function_addresses.mode, crate::function_address::FunctionAddressMode::Warn);
                assert_eq!(args.function_addresses.paths, vec![std::path::PathBuf::from("crates/core/src")]);
                assert_eq!(
                    args.function_addresses.baseline,
                    Some(std::path::PathBuf::from("artifacts/function-addresses.json"))
                );
                assert_eq!(args.cargo_check_args.as_deref(), Some(["--all-targets".to_owned()].as_slice()));
            }
            other => panic!("expected check args, got {other:?}"),
        }

        let error = parse(["cargo", "octet", "check", "--function-addresses=strict"].map(OsString::from))
            .expect_err("invalid mode fails");
        assert!(error.contains("unsupported function-address mode"));
    }

    #[test]
    fn artifact_verify_parse_accepts_dir_json_report_and_valence_export() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "artifact",
                "verify",
                "--artifact-dir",
                "artifacts/octet",
                "--output-format",
                "json",
                "--emit-valence-provenance",
                "artifacts/octet/valence-provenance.json",
            ]
            .map(OsString::from),
        )
        .expect("parse artifact verify args");

        match parsed {
            CommandArgs::Artifact(args) => {
                assert_eq!(args.artifact_dir, Path::new("artifacts/octet"));
                assert_eq!(args.output_format, OutputFormat::Json);
                assert_eq!(
                    args.emit_valence_provenance.as_deref(),
                    Some(Path::new("artifacts/octet/valence-provenance.json"))
                );
            }
            other => panic!("expected artifact args, got {other:?}"),
        }

        let missing_dir = parse(["cargo", "octet", "artifact", "verify"].map(OsString::from))
            .expect_err("artifact verify requires artifact dir");
        assert!(missing_dir.contains("artifact verify requires `--artifact-dir PATH`"));

        let missing_emit_path = parse(
            [
                "cargo",
                "octet",
                "artifact",
                "verify",
                "--artifact-dir",
                "artifacts/octet",
                "--emit-valence-provenance",
            ]
            .map(OsString::from),
        )
        .expect_err("artifact verify emit requires output path");
        assert!(missing_emit_path.contains("missing value after `--emit-valence-provenance`"));
    }

    #[test]
    fn starter_check_parse_stays_separate_from_dynamic_evidence() {
        let parsed = parse(["cargo", "octet", "check"].map(OsString::from)).expect("parse starter check");
        match parsed {
            CommandArgs::Check(args) => {
                assert!(args.scope_args.is_empty());
                assert_eq!(args.output_format, OutputFormat::Human);
                assert_eq!(args.command_line, "cargo octet check");
                assert!(args.config.is_none());
                assert!(args.deny_config.is_none());
                assert!(args.baseline_dir.is_none());
                assert!(args.write_baseline_dir.is_none());
            }
            other => panic!("expected starter check args, got {other:?}"),
        }
    }

    #[test]
    fn check_parses_config_deny_config_and_sharded_baseline_flags_and_enforces_mutual_exclusion() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "check",
                "--config",
                "dylint-all.toml",
                "--deny-config=dylint.toml",
                "--baseline-dir",
                ".octet/baseline",
                "--write-baseline-dir=.octet/baseline-out",
            ]
            .map(OsString::from),
        )
        .expect("parse single-pass check flags");
        match parsed {
            CommandArgs::Check(args) => {
                assert_eq!(args.config, Some(std::path::PathBuf::from("dylint-all.toml")));
                assert_eq!(args.deny_config, Some(std::path::PathBuf::from("dylint.toml")));
                assert_eq!(args.baseline_dir, Some(std::path::PathBuf::from(".octet/baseline")));
                assert_eq!(args.write_baseline_dir, Some(std::path::PathBuf::from(".octet/baseline-out")));
            }
            other => panic!("expected check args, got {other:?}"),
        }

        let baseline_conflict = parse(
            [
                "cargo",
                "octet",
                "check",
                "--baseline",
                "octet-baseline.json",
                "--baseline-dir",
                ".octet/baseline",
            ]
            .map(OsString::from),
        )
        .expect_err("baseline and baseline-dir must be mutually exclusive");
        assert!(baseline_conflict.contains("mutually exclusive"), "{baseline_conflict}");

        let write_conflict = parse(
            [
                "cargo",
                "octet",
                "check",
                "--write-baseline=octet-baseline.json",
                "--write-baseline-dir=.octet/baseline",
            ]
            .map(OsString::from),
        )
        .expect_err("write-baseline and write-baseline-dir must be mutually exclusive");
        assert!(write_conflict.contains("mutually exclusive"), "{write_conflict}");

        for bad in [
            vec!["cargo", "octet", "check", "--config="],
            vec!["cargo", "octet", "check", "--deny-config="],
            vec!["cargo", "octet", "check", "--baseline-dir="],
            vec!["cargo", "octet", "check", "--write-baseline-dir="],
            vec!["cargo", "octet", "check", "--config", "a.toml", "--config", "b.toml"],
            vec![
                "cargo",
                "octet",
                "check",
                "--deny-config",
                "a.toml",
                "--deny-config",
                "b.toml",
            ],
        ] {
            assert!(parse(bad.into_iter().map(OsString::from)).is_err());
        }
    }

    #[test]
    fn evidence_index_codebase_parse_accepts_build_query_and_html() {
        let build = parse(
            [
                "cargo",
                "octet",
                "evidence-index",
                "codebase",
                "build",
                "--artifact",
                "artifacts/octet/findings.jsonl",
                "--artifact-dir=artifacts/proofs",
                "--output",
                "artifacts/octet/evidence-index.json",
                "--advisory",
            ]
            .map(OsString::from),
        )
        .expect("parse evidence codebase build");
        match build {
            CommandArgs::EvidenceIndex(args) => {
                assert_eq!(args.mode, EvidenceIndexMode::CodebaseBuild);
                assert_eq!(args.artifacts, vec![std::path::PathBuf::from("artifacts/octet/findings.jsonl")]);
                assert_eq!(args.artifact_dirs, vec![std::path::PathBuf::from("artifacts/proofs")]);
                assert_eq!(args.output, Some(std::path::PathBuf::from("artifacts/octet/evidence-index.json")));
                assert!(args.advisory);
            }
            other => panic!("expected evidence index build args, got {other:?}"),
        }

        let query = parse(
            [
                "cargo",
                "octet",
                "evidence-index",
                "codebase",
                "query",
                "--index",
                "artifacts/octet/evidence-index.json",
                "--identity=r[octet.example]",
            ]
            .map(OsString::from),
        )
        .expect("parse evidence codebase query");
        match query {
            CommandArgs::EvidenceIndex(args) => {
                assert_eq!(args.mode, EvidenceIndexMode::CodebaseQuery);
                assert_eq!(args.index, Some(std::path::PathBuf::from("artifacts/octet/evidence-index.json")));
                assert_eq!(args.identity.as_deref(), Some("r[octet.example]"));
            }
            other => panic!("expected evidence index query args, got {other:?}"),
        }

        let html = parse(
            [
                "cargo",
                "octet",
                "evidence-index",
                "codebase",
                "html",
                "--index=artifacts/octet/evidence-index.json",
                "--output=site/index.html",
            ]
            .map(OsString::from),
        )
        .expect("parse evidence codebase html");
        match html {
            CommandArgs::EvidenceIndex(args) => {
                assert_eq!(args.mode, EvidenceIndexMode::CodebaseHtml);
                assert_eq!(args.index, Some(std::path::PathBuf::from("artifacts/octet/evidence-index.json")));
                assert_eq!(args.output, Some(std::path::PathBuf::from("site/index.html")));
            }
            other => panic!("expected evidence index html args, got {other:?}"),
        }
    }

    #[test]
    fn evidence_index_codebase_parse_rejects_missing_inputs() {
        let build_error = parse(["cargo", "octet", "evidence-index", "codebase", "build"].map(OsString::from))
            .expect_err("build requires inputs");
        assert!(build_error.contains("requires at least one `--artifact` or `--artifact-dir`"));

        let query_error = parse(
            [
                "cargo",
                "octet",
                "evidence-index",
                "codebase",
                "query",
                "--index",
                "index.json",
            ]
            .map(OsString::from),
        )
        .expect_err("query requires identity");
        assert!(query_error.contains("requires `--index PATH --identity ID`"));
    }

    fn parse_evidence_index_argv(args: &[&str]) -> Result<super::EvidenceIndexArgs, String> {
        let command = ["cargo", "octet", "evidence-index"].iter().chain(args).map(OsString::from).collect::<Vec<_>>();
        match parse(command)? {
            CommandArgs::EvidenceIndex(args) => Ok(args),
            other => panic!("expected evidence index args, got {other:?}"),
        }
    }

    #[test]
    fn evidence_index_parse_accepts_each_action_own_flags() {
        let render = parse_evidence_index_argv(&[
            "render",
            "--payload-commit",
            "abc",
            "--capture-time=2026-05-23T12:00:00Z",
        ])
        .expect("render accepts payload commit and capture time");
        assert_eq!(render.mode, EvidenceIndexMode::Render);
        assert_eq!(render.payload_commit.as_deref(), Some("abc"));
        assert_eq!(render.capture_time.as_deref(), Some("2026-05-23T12:00:00Z"));

        let check = parse_evidence_index_argv(&[
            "check",
            "--page=page.md",
            "--payload-commit",
            "abc",
            "--capture-time",
            "2026-05-23T12:00:00Z",
        ])
        .expect("check accepts page and expected values");
        assert_eq!(check.mode, EvidenceIndexMode::Check);
        assert_eq!(check.page, Some(std::path::PathBuf::from("page.md")));
        assert_eq!(check.payload_commit.as_deref(), Some("abc"));

        let build = parse_evidence_index_argv(&[
            "codebase",
            "build",
            "--artifact=a.json",
            "--artifact-dir",
            "bundle",
            "--output=index.json",
            "--advisory",
        ])
        .expect("build accepts artifact, artifact-dir, output, and advisory");
        assert_eq!(build.mode, EvidenceIndexMode::CodebaseBuild);
        assert_eq!(build.output, Some(std::path::PathBuf::from("index.json")));
        assert!(build.advisory);

        let query = parse_evidence_index_argv(&["codebase", "query", "--index=index.json", "--identity", "X"])
            .expect("query accepts index and identity");
        assert_eq!(query.mode, EvidenceIndexMode::CodebaseQuery);
        assert_eq!(query.identity.as_deref(), Some("X"));

        let html = parse_evidence_index_argv(&["codebase", "html", "--index", "index.json", "--output", "index.html"])
            .expect("html accepts index and output");
        assert_eq!(html.mode, EvidenceIndexMode::CodebaseHtml);
        assert_eq!(html.output, Some(std::path::PathBuf::from("index.html")));
    }

    #[test]
    fn evidence_index_parse_rejects_other_actions_flags() {
        let cases: &[(&[&str], &str, &str)] = &[
            (
                &[
                    "render",
                    "--payload-commit",
                    "abc",
                    "--capture-time",
                    "t",
                    "--page",
                    "p.md",
                ],
                "render",
                "--page",
            ),
            (&["check", "--output=out.json"], "check", "--output"),
            (&["codebase", "build", "--artifact", "a.json", "--index", "i.json"], "codebase build", "--index"),
            (&["codebase", "build", "--artifact", "a.json", "--identity=X"], "codebase build", "--identity"),
            (&["codebase", "build", "--artifact", "a.json", "--page", "p.md"], "codebase build", "--page"),
            (
                &[
                    "codebase",
                    "query",
                    "--index",
                    "i.json",
                    "--identity",
                    "X",
                    "--output",
                    "q.json",
                ],
                "codebase query",
                "--output",
            ),
            (
                &[
                    "codebase",
                    "query",
                    "--index",
                    "i.json",
                    "--identity",
                    "X",
                    "--advisory",
                ],
                "codebase query",
                "--advisory",
            ),
            (
                &[
                    "codebase",
                    "query",
                    "--index",
                    "i.json",
                    "--identity",
                    "X",
                    "--artifact=a.json",
                ],
                "codebase query",
                "--artifact",
            ),
            (
                &[
                    "codebase",
                    "query",
                    "--index",
                    "i.json",
                    "--identity",
                    "X",
                    "--artifact-dir",
                    "d",
                ],
                "codebase query",
                "--artifact-dir",
            ),
            (&["codebase", "html", "--index", "i.json", "--advisory"], "codebase html", "--advisory"),
            (&["codebase", "html", "--index", "i.json", "--identity", "X"], "codebase html", "--identity"),
            (&["codebase", "html", "--index", "i.json", "--artifact", "a.json"], "codebase html", "--artifact"),
            (&["codebase", "html", "--index", "i.json", "--artifact-dir=d"], "codebase html", "--artifact-dir"),
        ];
        for (args, action, flag) in cases {
            let error = parse_evidence_index_argv(args).expect_err("flag from another action must be rejected");
            assert!(error.contains(&format!("unsupported evidence-index {action} argument")), "{args:?}: {error}");
            assert!(error.contains(&format!("`{flag}`")), "{args:?}: {error}");
        }
    }

    #[test]
    fn evidence_collect_parse_accepts_import_bundle_options_and_rejects_sarif() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail",
                "dependency-audit",
                "--input",
                "deny.json",
                "--artifact-dir=artifacts/dependency-audit",
                "--workspace-root",
                ".",
                "--config",
                "deny.toml",
                "--locked",
                "--parent-artifact",
                "artifacts/octet/status.json",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse evidence collect args");

        match parsed {
            CommandArgs::EvidenceRail(args) => {
                assert_eq!(args.rail, crate::evidence_rails::EvidenceRailKind::DependencyAudit);
                assert_eq!(args.input, Some(std::path::PathBuf::from("deny.json")));
                assert_eq!(args.artifact_dir, std::path::PathBuf::from("artifacts/dependency-audit"));
                assert_eq!(args.workspace_root, Some(std::path::PathBuf::from(".")));
                assert_eq!(args.config, Some(std::path::PathBuf::from("deny.toml")));
                assert_eq!(args.parent_artifacts, vec!["artifacts/octet/status.json".to_owned()]);
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(args.locked);
            }
            other => panic!("expected evidence rail args, got {other:?}"),
        }

        let sarif = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail=clippy",
                "--input=clippy.jsonl",
                "--output-format=sarif",
            ]
            .map(OsString::from),
        )
        .expect_err("evidence collect rejects SARIF");
        assert!(sarif.contains("does not support SARIF"));
    }

    #[test]
    fn spacewasm_collect_parse_accepts_external_reports_and_rejects_missing_path() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail=wasm-artifact",
                "--input=module.wasm",
                "--config=standards/wasm-artifact/generated/profiles.json",
                "--profile=spacewasm-mvp",
                "--external-report=chaoscontrol.json",
            ]
            .map(OsString::from),
        )
        .expect("parse SpaceWasm evidence collect args");

        match parsed {
            CommandArgs::EvidenceRail(args) => {
                assert_eq!(args.profile.as_deref(), Some("spacewasm-mvp"));
                assert_eq!(args.external_reports, vec![std::path::PathBuf::from("chaoscontrol.json")]);
            }
            other => panic!("expected evidence rail args, got {other:?}"),
        }

        let missing = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail=wasm-artifact",
                "--external-report",
            ]
            .map(OsString::from),
        )
        .expect_err("missing external report path fails");
        assert!(missing.contains("missing value after `--external-report`"));
    }

    #[test]
    fn binary_debug_map_collect_parse_binds_explicit_companion_and_linkage_inputs() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail=binary-debug-map",
                "--input=target/release/example",
                "--debug-companion=target/release/example.debug",
                "--config=standards/binary-debug-map/profiles.json",
                "--profile=elf-dwarf-v1",
                "--function-address-artifact=artifacts/function-addresses.json",
                "--requirement-refs=artifacts/requirement-refs.json",
            ]
            .map(OsString::from),
        )
        .expect("parse binary debug-map evidence collect args");

        match parsed {
            CommandArgs::EvidenceRail(args) => {
                assert_eq!(args.rail, crate::evidence_rails::EvidenceRailKind::BinaryDebugMap);
                assert_eq!(args.debug_companion, Some(std::path::PathBuf::from("target/release/example.debug")));
                assert_eq!(
                    args.function_address_artifact,
                    Some(std::path::PathBuf::from("artifacts/function-addresses.json"))
                );
                assert_eq!(args.requirement_refs, Some(std::path::PathBuf::from("artifacts/requirement-refs.json")));
            }
            other => panic!("expected evidence rail args, got {other:?}"),
        }

        let missing = parse(
            [
                "cargo",
                "octet",
                "evidence",
                "collect",
                "--rail=binary-debug-map",
                "--debug-companion",
            ]
            .map(OsString::from),
        )
        .expect_err("missing companion path fails");
        assert!(missing.contains("missing value after `--debug-companion`"));
    }

    #[test]
    fn migrate_session_parse_accepts_apply_manifest_and_dry_run() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "migrate",
                "session",
                "apply",
                "--session",
                "migration-session.json",
                "--operation-manifest=operation-manifest.json",
                "--output-format",
                "json",
                "--dry-run",
            ]
            .map(OsString::from),
        )
        .expect("parse migrate session apply");

        match parsed {
            CommandArgs::Migrate(args) => {
                assert_eq!(args.mode, MigrateMode::SessionApply);
                assert_eq!(args.session, Some(std::path::PathBuf::from("migration-session.json")));
                assert_eq!(args.operation_manifest, Some(std::path::PathBuf::from("operation-manifest.json")));
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(args.dry_run);
            }
            other => panic!("expected migrate session apply args, got {other:?}"),
        }
    }

    #[test]
    fn migrate_session_parse_rejects_missing_session_or_manifest() {
        let missing_session = parse(["cargo", "octet", "migrate", "session", "verify"].map(OsString::from))
            .expect_err("session commands require session path");
        assert!(missing_session.contains("migrate session requires `--session PATH`"));

        let missing_manifest = parse(
            [
                "cargo",
                "octet",
                "migrate",
                "session",
                "apply",
                "--session",
                "migration-session.json",
            ]
            .map(OsString::from),
        )
        .expect_err("apply requires operation manifest");
        assert!(missing_manifest.contains("migrate session apply requires `--operation-manifest PATH`"));
    }

    #[test]
    fn migrate_parse_rejects_flags_outside_selected_mode() {
        let cases: &[(&[&str], &str)] = &[
            (&["migrate", "start", "--dry-run"], "`--dry-run` is not supported by `migrate start`"),
            (&["migrate", "apply-safe", "--dry-run"], "`--dry-run` is not supported by `migrate apply-safe`"),
            (&["migrate", "status", "--session", "s.json"], "`--session` is not supported by `migrate status`"),
            (
                &["migrate", "start", "--operation-manifest=m.json"],
                "`--operation-manifest` is not supported by `migrate start`",
            ),
            (&["migrate", "status", "--profile", "starter"], "`--profile` is not supported by `migrate status`"),
            (
                &["migrate", "session", "verify", "--session", "s.json", "--dry-run"],
                "`--dry-run` is not supported by `migrate session verify`",
            ),
            (
                &[
                    "migrate",
                    "session",
                    "plan",
                    "--session",
                    "s.json",
                    "--manifest",
                    "m.json",
                ],
                "`--manifest` is not supported by `migrate session plan`",
            ),
            (
                &[
                    "migrate",
                    "session",
                    "status",
                    "--session",
                    "s.json",
                    "--operation-manifest",
                    "m.json",
                ],
                "`--operation-manifest` is not supported by `migrate session status`",
            ),
            (
                &[
                    "migrate",
                    "session",
                    "apply",
                    "--session",
                    "s.json",
                    "--operation-manifest",
                    "m.json",
                    "--profile=x",
                ],
                "`--profile` is not supported by `migrate session apply`",
            ),
        ];
        for (args, expected) in cases {
            let argv = ["cargo", "octet"].iter().chain(args.iter()).map(OsString::from);
            let error = parse(argv).expect_err("inapplicable migrate flag must fail");
            assert!(error.contains(expected), "{args:?}: {error}");
        }
    }

    #[test]
    fn migrate_parse_rejects_sarif_before_any_write() {
        let cases: &[&[&str]] = &[
            &["migrate", "start", "--output-format", "sarif"],
            &["migrate", "status", "--format=sarif"],
            &["migrate", "apply-safe", "--output-format=sarif"],
            &[
                "migrate",
                "session",
                "verify",
                "--session",
                "s.json",
                "--output-format",
                "sarif",
            ],
            &[
                "migrate",
                "session",
                "apply",
                "--session",
                "s.json",
                "--operation-manifest",
                "m.json",
                "--format",
                "sarif",
            ],
        ];
        for args in cases {
            let argv = ["cargo", "octet"].iter().chain(args.iter()).map(OsString::from);
            let error = parse(argv).expect_err("migrate SARIF must fail at parse time");
            assert!(error.contains("migrate does not support SARIF output"), "{args:?}: {error}");
        }
    }

    #[test]
    fn object_pointer_and_bundle_parse_reject_unknown_flags_and_flag_values() {
        let cases: &[(&[&str], &str)] = &[
            (
                &[
                    "bundle",
                    "export",
                    "--objects",
                    "objects.json",
                    "--pointer",
                    "pointers.json",
                    "--output",
                    "bundle.json",
                    "--replay-command",
                    "cargo octet object emit",
                ],
                "unsupported object bundle export argument `--pointer`",
            ),
            (
                &[
                    "bundle",
                    "export",
                    "--objects",
                    "objects.json",
                    "stray.json",
                    "--output",
                    "bundle.json",
                    "--replay-command",
                    "cargo octet object emit",
                ],
                "unsupported object bundle export argument `stray.json`",
            ),
            (
                &[
                    "pointer",
                    "set",
                    "--manifest",
                    "--name",
                    "crate::f",
                    "--hash",
                    "b3:00",
                    "--objects",
                    "objects.json",
                    "--receipt",
                    "receipt.json",
                ],
                "missing value after `--manifest`",
            ),
            (
                &[
                    "pointer",
                    "validate",
                    "--manifest",
                    "pointers.json",
                    "--objects",
                    "objects.json",
                    "--strict",
                ],
                "unsupported object pointer validate argument `--strict`",
            ),
            (
                &["pointer", "validate", "--manifest", "pointers.json", "--objects"],
                "missing value after `--objects`",
            ),
        ];
        for (args, expected) in cases {
            let argv = ["cargo", "octet", "object"].iter().chain(args.iter()).map(OsString::from);
            let error = parse(argv).expect_err("malformed object pointer/bundle args must fail");
            assert!(error.contains(expected), "{args:?}: {error}");
        }
    }

    #[test]
    fn object_bundle_parse_accepts_inline_and_separate_values() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "bundle",
                "export",
                "--objects=objects.json",
                "--pointers",
                "pointers.json",
                "--output",
                "bundle.json",
                "--replay-command",
                "cargo octet object emit --output-format=json lib.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse object bundle export");

        match parsed {
            CommandArgs::Object(args) => match args.mode {
                ObjectMode::BundleExport {
                    objects,
                    pointers,
                    output,
                    replay_command,
                } => {
                    assert_eq!(objects, std::path::PathBuf::from("objects.json"));
                    assert_eq!(pointers, Some(std::path::PathBuf::from("pointers.json")));
                    assert_eq!(output, std::path::PathBuf::from("bundle.json"));
                    assert_eq!(replay_command, "cargo octet object emit --output-format=json lib.rs");
                }
                other => panic!("expected bundle export mode, got {other:?}"),
            },
            other => panic!("expected object args, got {other:?}"),
        }
    }

    fn parse_seams_argv(flags: &[&str]) -> Result<super::SeamsArgs, String> {
        let argv = ["cargo", "octet", "seams"].iter().chain(flags).map(OsString::from);
        match parse(argv)? {
            CommandArgs::Seams(args) => Ok(args),
            other => panic!("expected seams args, got {other:?}"),
        }
    }

    #[test]
    fn seams_parse_defaults_to_current_directory_and_human_output() {
        let args = parse_seams_argv(&[]).expect("parse seams defaults");
        assert_eq!(args.paths, vec![Path::new(".").to_path_buf()]);
        assert_eq!(args.output_format, OutputFormat::Human);
        assert_eq!(args.min_tokens, None);
        assert!(!args.include_tests);
        assert_eq!(args.cross_repo, None);
        assert!(!args.fail_on_seams);
        assert_eq!(args.fleet_index, None);
        assert!(!args.algo_equiv);
        assert!(!args.semantic_drift);
        assert!(!args.rust_nickel_drift);
        assert!(!args.nickel_drift);
        assert_eq!(args.diff_base, None);
        assert!(!args.changed_only);
        assert_eq!(args.cache_dir, None);
        assert!(!args.no_cache);
        assert!(!args.ban_raw_domain_validators);
        assert_eq!(args.mir_json, None);
        assert!(!args.ban_raw_domain_strings);
        assert!(args.kamacite_receipts.is_empty());
        assert_eq!(args.emit_rustfix, None);
    }

    #[test]
    fn seams_parse_accepts_every_flag_in_split_and_inline_forms() {
        let args = parse_seams_argv(&[
            "repo-a",
            "--output-format",
            "sarif",
            "--min-tokens",
            "30",
            "--include-tests",
            "--include-same-repo",
            "--fleet-index",
            "fleet-index.json",
            "--algo-equiv",
            "--semantic-drift",
            "--rust-nickel-drift",
            "--nickel-drift",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--kamacite-receipt",
            "receipt-a.json",
            "--kamacite-receipt=receipt-b.json",
            "--emit-rustfix",
            "fixes.json",
            "--mir-json",
            "mir-manifest.json",
            "--diff-base",
            "origin/main",
            "--changed-only",
            "--cache-dir",
            "target/seams-cache",
            "--no-cache",
            "--fail-on-seams",
            "repo-b",
        ])
        .expect("parse split seams flags");
        assert_eq!(args.paths, vec![Path::new("repo-a").to_path_buf(), Path::new("repo-b").to_path_buf()]);
        assert_eq!(args.output_format, OutputFormat::Sarif);
        assert_eq!(args.min_tokens, Some(30));
        assert!(args.include_tests);
        assert_eq!(args.cross_repo, Some(vein_core::CrossRepoPolicy::IncludeSameRepo));
        assert_eq!(args.fleet_index, Some(Path::new("fleet-index.json").to_path_buf()));
        assert!(args.algo_equiv);
        assert!(args.semantic_drift);
        assert!(args.rust_nickel_drift);
        assert!(args.nickel_drift);
        assert!(args.ban_raw_domain_validators);
        assert!(args.ban_raw_domain_strings);
        assert_eq!(args.kamacite_receipts, vec![
            Path::new("receipt-a.json").to_path_buf(),
            Path::new("receipt-b.json").to_path_buf()
        ]);
        assert_eq!(args.emit_rustfix, Some(Path::new("fixes.json").to_path_buf()));
        assert_eq!(args.mir_json, Some(Path::new("mir-manifest.json").to_path_buf()));
        assert_eq!(args.diff_base.as_deref(), Some("origin/main"));
        assert!(args.changed_only);
        assert_eq!(args.cache_dir, Some(Path::new("target/seams-cache").to_path_buf()));
        assert!(args.no_cache);
        assert!(args.fail_on_seams);

        let args = parse_seams_argv(&[
            "--output-format=json",
            "--min-tokens=12",
            "--cross-repo-only",
            "--fleet-index=custom/index.json",
            "--kamacite-receipt=custom/receipt.json",
            "--emit-rustfix=custom/rustfix.json",
            "--mir-json=custom/mir.json",
            "--diff-base=HEAD~1",
            "--cache-dir=custom/cache",
            "x",
        ])
        .expect("parse inline seams flags");
        assert_eq!(args.output_format, OutputFormat::Json);
        assert_eq!(args.min_tokens, Some(12));
        assert_eq!(args.cross_repo, Some(vein_core::CrossRepoPolicy::CrossRepoOnly));
        assert_eq!(args.fleet_index, Some(Path::new("custom/index.json").to_path_buf()));
        assert_eq!(args.kamacite_receipts, vec![Path::new("custom/receipt.json").to_path_buf()]);
        assert_eq!(args.emit_rustfix, Some(Path::new("custom/rustfix.json").to_path_buf()));
        assert_eq!(args.mir_json, Some(Path::new("custom/mir.json").to_path_buf()));
        assert!(!args.algo_equiv);
        assert!(!args.semantic_drift);
        assert!(!args.rust_nickel_drift);
        assert!(!args.nickel_drift);
        assert!(!args.ban_raw_domain_validators);
        assert!(!args.ban_raw_domain_strings);
        assert_eq!(args.diff_base.as_deref(), Some("HEAD~1"));
        assert!(!args.changed_only);
        assert_eq!(args.cache_dir, Some(Path::new("custom/cache").to_path_buf()));
        assert!(!args.no_cache);
        assert_eq!(args.paths, vec![Path::new("x").to_path_buf()]);
    }

    #[test]
    fn seams_parse_rejects_invalid_repeated_or_conflicting_flags() {
        for (flags, expected) in [
            (&["--min-tokens", "0"][..], "`--min-tokens` expects a positive integer, got `0`"),
            (&["--min-tokens=many"][..], "`--min-tokens` expects a positive integer, got `many`"),
            (&["--min-tokens"][..], "missing value after `--min-tokens`"),
            (&["--fleet-index"][..], "missing value after `--fleet-index`"),
            (&["--fleet-index="][..], "`--fleet-index` expects a non-empty file path"),
            (&["--fleet-index=a.json", "--fleet-index=b.json"][..], "`--fleet-index` may be provided only once"),
            (&["--mir-json"][..], "missing value after `--mir-json`"),
            (&["--mir-json="][..], "`--mir-json` expects a non-empty file path"),
            (&["--mir-json=a.json", "--mir-json=b.json"][..], "`--mir-json` may be provided only once"),
            (&["--diff-base"][..], "missing value after `--diff-base`"),
            (&["--diff-base="][..], "`--diff-base` expects a git revision"),
            (&["--diff-base=-bad"][..], "`--diff-base` expects a git revision"),
            (&["--diff-base=main", "--diff-base=HEAD"][..], "`--diff-base` may be provided only once"),
            (&["--changed-only"][..], "`--changed-only` requires `--diff-base <REV>`"),
            (
                &["--diff-base=HEAD", "--changed-only", "--changed-only"][..],
                "`--changed-only` may be provided only once",
            ),
            (&["--diff-base=HEAD", "--changed-only=yes"][..], "unsupported seams argument `--changed-only=yes`"),
            (&["--cache-dir"][..], "missing value after `--cache-dir`"),
            (&["--cache-dir="][..], "`--cache-dir` expects a non-empty directory path"),
            (&["--cache-dir=a", "--cache-dir=b"][..], "`--cache-dir` may be provided only once"),
            (&["--no-cache", "--no-cache"][..], "`--no-cache` may be provided only once"),
            (&["--no-cache=yes"][..], "unsupported seams argument `--no-cache=yes`"),
            (&["--output-format", "xml"][..], "unsupported output format `xml`"),
            (&["--include-same-repo", "--cross-repo-only"][..], "conflicting seam pair policies"),
            (&["--cross-repo-only", "--cross-repo-only"][..], "`--cross-repo-only` may be provided only once"),
            (&["--fail-on-seams", "--fail-on-seams"][..], "`--fail-on-seams` may be provided only once"),
            (&["--algo-equiv", "--algo-equiv"][..], "`--algo-equiv` may be provided only once"),
            (&["--semantic-drift", "--semantic-drift"][..], "`--semantic-drift` may be provided only once"),
            (
                &["--rust-nickel-drift", "--rust-nickel-drift"][..],
                "`--rust-nickel-drift` may be provided only once",
            ),
            (&["--nickel-drift", "--nickel-drift"][..], "`--nickel-drift` may be provided only once"),
            (&["--nickel-drift=yes"][..], "unsupported seams argument `--nickel-drift=yes`"),
            (
                &["--ban-raw-domain-validators", "--ban-raw-domain-validators"][..],
                "`--ban-raw-domain-validators` may be provided only once",
            ),
            (
                &["--ban-raw-domain-strings", "--ban-raw-domain-strings"][..],
                "`--ban-raw-domain-strings` may be provided only once",
            ),
            (&["--kamacite-receipt"][..], "missing value after `--kamacite-receipt`"),
            (&["--kamacite-receipt="][..], "`--kamacite-receipt` expects a non-empty file path"),
            (&["--emit-rustfix"][..], "missing value after `--emit-rustfix`"),
            (&["--emit-rustfix="][..], "`--emit-rustfix` expects a non-empty file path"),
            (
                &["--emit-rustfix=a.json", "--emit-rustfix=b.json"][..],
                "`--emit-rustfix` may be provided only once",
            ),
            (&["--algo-equiv=yes"][..], "unsupported seams argument `--algo-equiv=yes`"),
            (&["--semantic-drift=yes"][..], "unsupported seams argument `--semantic-drift=yes`"),
            (&["--rust-nickel-drift=yes"][..], "unsupported seams argument `--rust-nickel-drift=yes`"),
            (
                &["--ban-raw-domain-validators=yes"][..],
                "unsupported seams argument `--ban-raw-domain-validators=yes`",
            ),
            (&["--ban-raw-domain-strings=yes"][..], "unsupported seams argument `--ban-raw-domain-strings=yes`"),
            (&["--output-format=json", "--output-format=json"][..], "`--output-format` may be provided only once"),
            (&["--include-tests=yes"][..], "unsupported seams argument `--include-tests=yes`"),
            (&["--exclude", "x"][..], "unsupported seams argument `--exclude`"),
        ] {
            let error = parse_seams_argv(flags).expect_err("invalid seams flags");
            assert!(error.contains(expected), "{flags:?}: {error}");
        }
    }

    #[test]
    fn seams_help_lists_every_flag() {
        for argv in [["cargo", "octet", "seams", "--help"], ["cargo", "octet", "seams", "-h"]] {
            let parsed = parse(argv.map(OsString::from)).expect("parse seams help");
            assert!(matches!(parsed, CommandArgs::Help(HelpTopic::Seams)), "{parsed:?}");
        }
        let help = help_text(HelpTopic::Seams);
        for flag in [
            "--output-format human|json|sarif",
            "--min-tokens N",
            "--include-tests",
            "--include-same-repo",
            "--cross-repo-only",
            "--fleet-index PATH",
            "--algo-equiv",
            "--semantic-drift",
            "--rust-nickel-drift",
            "--nickel-drift",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--kamacite-receipt PATH",
            "--emit-rustfix PATH",
            "--mir-json PATH",
            "--diff-base REV",
            "--changed-only",
            "--cache-dir PATH",
            "--no-cache",
            "--fail-on-seams",
        ] {
            assert!(help.contains(flag), "seams help lacks `{flag}`");
        }
        assert!(help_text(HelpTopic::Root).contains("cargo octet seams [PATHS...]"));
    }

    #[test]
    fn fingerprint_parse_accepts_default_check() {
        let parsed =
            parse(["cargo", "octet", "fingerprint", "src/lib.rs"].map(OsString::from)).expect("parse fingerprint args");
        match parsed {
            CommandArgs::Fingerprint(args) => {
                assert_eq!(args.mode, FingerprintMode::Check);
                assert_eq!(args.paths.len(), 1);
            }
            other => panic!("expected fingerprint args, got {other:?}"),
        }
    }

    #[test]
    fn fingerprint_parse_accepts_compatibility_alias() {
        let parsed = parse(["cargo", "tigerstyle", "fingerprint", "src/lib.rs"].map(OsString::from))
            .expect("parse fingerprint args");
        match parsed {
            CommandArgs::Fingerprint(args) => {
                assert_eq!(args.mode, FingerprintMode::Check);
                assert_eq!(args.paths.len(), 1);
            }
            other => panic!("expected fingerprint args, got {other:?}"),
        }
    }

    #[test]
    fn fingerprint_parse_rejects_conflicting_or_repeated_modes() {
        let fingerprint = |flags: &[&str]| {
            let argv = ["cargo", "octet", "fingerprint"]
                .iter()
                .chain(flags)
                .chain(&["src"])
                .map(OsString::from)
                .collect::<Vec<_>>();
            parse(argv)
        };
        for (first, second) in [
            ("--check", "--update"),
            ("--write", "--check"),
            ("--diff", "--write"),
            ("--update", "--diff"),
        ] {
            let error = fingerprint(&[first, second]).expect_err("conflicting fingerprint modes must fail");
            assert!(error.contains(first) && error.contains(second), "{first} {second}: {error}");
        }
        let repeated = fingerprint(&["--update", "--update"]).expect_err("repeated fingerprint mode must fail");
        assert!(repeated.contains("--update"), "{repeated}");
        for (flag, mode) in [
            ("--check", FingerprintMode::Check),
            ("--write", FingerprintMode::Write),
            ("--update", FingerprintMode::Update),
            ("--diff", FingerprintMode::Diff),
        ] {
            match fingerprint(&[flag]).unwrap_or_else(|error| panic!("{flag}: {error}")) {
                CommandArgs::Fingerprint(args) => assert_eq!(args.mode, mode),
                other => panic!("expected fingerprint args, got {other:?}"),
            }
        }
    }

    #[test]
    fn object_parse_accepts_emit_selection() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "emit",
                "--function",
                "checked",
                "src/lib.rs",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse object emit args");
        match parsed {
            CommandArgs::Object(args) => {
                assert_eq!(args.paths.len(), 1);
                assert_eq!(args.function.as_deref(), Some("checked"));
                assert_eq!(args.output_format, OutputFormat::Json);
            }
            other => panic!("expected object args, got {other:?}"),
        }
    }

    #[test]
    fn provider_manifest_parse_accepts_export() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "provider-manifest",
                "export",
                "--driver",
                "driver",
                "--lint-library=liboctet.so",
                "--config",
                "dylint.toml",
                "--standards-policy",
                "octet-policies.json",
                "--required-lint",
                "no_unwrap",
            ]
            .map(OsString::from),
        )
        .expect("parse provider manifest export args");
        match parsed {
            CommandArgs::ProviderManifest(args) => match args.mode {
                super::ProviderManifestMode::Export {
                    driver,
                    lint_library,
                    config,
                    standards_policy,
                    required_lints,
                    ..
                } => {
                    assert_eq!(driver, std::path::PathBuf::from("driver"));
                    assert_eq!(lint_library, std::path::PathBuf::from("liboctet.so"));
                    assert_eq!(config, std::path::PathBuf::from("dylint.toml"));
                    assert_eq!(standards_policy, Some(std::path::PathBuf::from("octet-policies.json")));
                    assert_eq!(required_lints, vec!["no_unwrap".to_owned()]);
                }
                super::ProviderManifestMode::Validate { .. } => {
                    panic!("expected provider manifest export mode")
                }
            },
            other => panic!("expected provider manifest args, got {other:?}"),
        }
    }

    #[test]
    fn provider_manifest_parse_rejects_missing_driver() {
        let error = parse(
            [
                "cargo",
                "octet",
                "provider-manifest",
                "export",
                "--lint-library",
                "liboctet.so",
                "--config",
                "dylint.toml",
            ]
            .map(OsString::from),
        )
        .expect_err("missing driver should fail");
        assert_eq!(error, "missing `--driver`");
    }

    #[test]
    fn prove_parse_accepts_rail_selector() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "prove",
                "--registry",
                "octet-policies.json",
                "--source",
                "src/verified",
                "--rail",
                "octet.verus_proof_rails.addition-bound#rail-0",
                "--rail=octet.verus_proof_rails.ordering-reflexive-production",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse prove rail selector args");

        match parsed {
            CommandArgs::Prove(args) => {
                assert_eq!(args.registry, Some(std::path::PathBuf::from("octet-policies.json")));
                assert_eq!(args.source, vec![std::path::PathBuf::from("src/verified")]);
                assert_eq!(args.rail, vec![
                    "octet.verus_proof_rails.addition-bound#rail-0".to_owned(),
                    "octet.verus_proof_rails.ordering-reflexive-production".to_owned(),
                ]);
                assert_eq!(args.output_format, OutputFormat::Json);
            }
            other => panic!("expected prove args, got {other:?}"),
        }
    }

    #[test]
    fn prove_parse_defaults_artifact_dir_to_proof_bundle_directory() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "prove",
                "--registry",
                "octet-policies.json",
                "--source",
                "src/verified",
            ]
            .map(OsString::from),
        )
        .expect("parse prove args without artifact dir");

        match parsed {
            CommandArgs::Prove(args) => {
                assert_eq!(args.artifact_dir, std::path::PathBuf::from("artifacts/octet-proofs"));
            }
            other => panic!("expected prove args, got {other:?}"),
        }
    }

    #[test]
    fn proof_ref_parse_accepts_validate_paths_and_json_output() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "proof-ref",
                "validate",
                "--proof-cards",
                "artifacts/octet-proofs/proof-cards.json",
                "--ref=proof-ref.json",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse proof-ref validate args");

        match parsed {
            CommandArgs::ProofRef(args) => match args.mode {
                ProofRefMode::Validate(validate_args) => {
                    assert_eq!(
                        validate_args.proof_cards,
                        std::path::PathBuf::from("artifacts/octet-proofs/proof-cards.json")
                    );
                    assert_eq!(validate_args.reference, std::path::PathBuf::from("proof-ref.json"));
                    assert_eq!(validate_args.output_format, OutputFormat::Json);
                }
                ProofRefMode::Scaffold(_) => panic!("expected proof-ref validate mode"),
            },
            other => panic!("expected proof-ref args, got {other:?}"),
        }
    }

    #[test]
    fn proof_ref_parse_accepts_scaffold_args() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "proof-ref",
                "scaffold",
                "--proof-cards",
                "artifacts/octet-proofs/proof-cards.json",
                "--proof-or-property-id=octet.verus#rail-0",
                "--reference-id",
                "unchecked-narrowing-range-proof",
                "--consumer-context",
                "allow tigerstyle::unchecked_narrowing at src/codec.rs:42",
                "--consumer-source=src/codec.rs",
                "--anchor",
                "octet-proof-ref: unchecked-narrowing-range-proof -> octet.verus#rail-0",
                "--output",
                "proof-ref.json",
            ]
            .map(OsString::from),
        )
        .expect("parse proof-ref scaffold args");

        match parsed {
            CommandArgs::ProofRef(args) => match args.mode {
                ProofRefMode::Scaffold(scaffold_args) => {
                    assert_eq!(
                        scaffold_args.proof_cards,
                        std::path::PathBuf::from("artifacts/octet-proofs/proof-cards.json")
                    );
                    assert_eq!(scaffold_args.proof_or_property_id, "octet.verus#rail-0");
                    assert_eq!(scaffold_args.reference_id, "unchecked-narrowing-range-proof");
                    assert_eq!(scaffold_args.consumer_source, std::path::PathBuf::from("src/codec.rs"));
                    assert_eq!(scaffold_args.output, Some(std::path::PathBuf::from("proof-ref.json")));
                }
                ProofRefMode::Validate(_) => panic!("expected proof-ref scaffold mode"),
            },
            other => panic!("expected proof-ref args, got {other:?}"),
        }
    }

    #[test]
    fn proof_ref_parse_rejects_sarif_and_help_is_bounded() {
        let error = parse(
            [
                "cargo",
                "octet",
                "proof-ref",
                "validate",
                "--proof-cards",
                "proof-cards.json",
                "--ref",
                "proof-ref.json",
                "--output-format",
                "sarif",
            ]
            .map(OsString::from),
        )
        .expect_err("proof-ref rejects sarif");
        assert!(error.contains("proof-ref does not support SARIF"));

        let help = parse(["cargo", "octet", "proof-ref", "--help"].map(OsString::from)).expect("parse proof-ref help");
        assert!(matches!(help, CommandArgs::Help(HelpTopic::ProofRef)));
        assert!(
            super::help_text(HelpTopic::ProofRef)
                .contains("does not introduce a consumer-implementable Verified trait")
        );
    }

    #[test]
    fn object_parse_accepts_corpus_receipt() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "corpus",
                "receipt",
                "--output",
                "receipt.json",
                "cargo-octet/src/object.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse object corpus receipt args");
        match parsed {
            CommandArgs::Object(args) => {
                assert_eq!(args.paths.len(), 1);
                assert_eq!(args.output_format, OutputFormat::Json);
                match args.mode {
                    super::ObjectMode::CorpusReceipt { output } => {
                        assert_eq!(output, std::path::PathBuf::from("receipt.json"));
                    }
                    other => panic!("expected corpus receipt mode, got {other:?}"),
                }
            }
            other => panic!("expected object args, got {other:?}"),
        }
    }

    #[test]
    fn object_parse_accepts_corpus_contract() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "corpus",
                "contract",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse object corpus contract args");
        match parsed {
            CommandArgs::Object(args) => {
                assert!(matches!(args.mode, super::ObjectMode::CorpusContract));
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(args.paths.is_empty());
            }
            other => panic!("expected object args, got {other:?}"),
        }
    }

    #[test]
    fn object_parse_accepts_corpus_caveats() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "corpus",
                "caveats",
                "--output-format",
                "json",
                "cargo-octet/src/object.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse object corpus caveats args");
        match parsed {
            CommandArgs::Object(args) => {
                assert!(matches!(args.mode, super::ObjectMode::CorpusCaveats));
                assert_eq!(args.output_format, OutputFormat::Json);
                assert_eq!(args.paths.len(), 1);
            }
            other => panic!("expected object args, got {other:?}"),
        }
    }

    #[test]
    fn object_parse_accepts_corpus_check() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "object",
                "corpus",
                "check",
                "--receipt",
                "receipt.json",
                "--output-format",
                "json",
                "cargo-octet/src/object.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse object corpus check args");
        match parsed {
            CommandArgs::Object(args) => {
                assert_eq!(args.paths.len(), 1);
                assert_eq!(args.output_format, OutputFormat::Json);
                match args.mode {
                    super::ObjectMode::CorpusCheck { receipt } => {
                        assert_eq!(receipt, std::path::PathBuf::from("receipt.json"));
                    }
                    other => panic!("expected corpus check mode, got {other:?}"),
                }
            }
            other => panic!("expected object args, got {other:?}"),
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn object_parse_accepts_supplement_emit_and_check() {
        let emit = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family",
                "hir",
                "--function",
                "checked",
                "src/lib.rs",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse supplement emit args");
        match emit {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("checked"));
                assert_eq!(args.paths.len(), 1);
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Hir,
                    scope: super::SupplementScopeArg::Pilot,
                }));
            }
            other => panic!("expected object supplement emit args, got {other:?}"),
        }

        let check = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "check",
                "--family=mir",
                "--receipt",
                "supplement.json",
                "src/lib.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse supplement check args");
        match check {
            CommandArgs::Object(args) => match args.mode {
                super::ObjectMode::SupplementCheck { family, scope, receipt } => {
                    assert_eq!(family, super::SupplementFamilyArg::Mir);
                    assert_eq!(scope, super::SupplementScopeArg::Pilot);
                    assert_eq!(receipt, std::path::PathBuf::from("supplement.json"));
                }
                other => panic!("expected supplement check mode, got {other:?}"),
            },
            other => panic!("expected object supplement check args, got {other:?}"),
        }

        let thir = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--function",
                "checked",
                "src/lib.rs",
            ]
            .map(OsString::from),
        )
        .expect("parse THIR supplement emit args");
        match thir {
            CommandArgs::Object(args) => match args.mode {
                super::ObjectMode::SupplementEmit { family, scope } => {
                    assert_eq!(family, super::SupplementFamilyArg::Thir);
                    assert_eq!(scope, super::SupplementScopeArg::Pilot);
                }
                other => panic!("expected THIR supplement emit mode, got {other:?}"),
            },
            other => panic!("expected object THIR supplement args, got {other:?}"),
        }

        let spike = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=hir",
                "--spike=rustc-hir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse rustc HIR spike supplement args");
        match spike {
            CommandArgs::Object(args) => match args.mode {
                super::ObjectMode::SupplementEmit { family, scope } => {
                    assert_eq!(family, super::SupplementFamilyArg::Hir);
                    assert_eq!(scope, super::SupplementScopeArg::RustcHirFixtureSpike);
                }
                other => panic!("expected supplement spike emit mode, got {other:?}"),
            },
            other => panic!("expected object supplement spike args, got {other:?}"),
        }

        let branch_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=hir",
                "--spike=rustc-hir-fixture",
                "--fixture-shape=branch-control-flow",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse branch fixture shape supplement args");
        match branch_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("clamp_to_limit"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/hir-spike/clamp.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Hir,
                    scope: super::SupplementScopeArg::RustcHirFixtureSpike,
                }));
            }
            other => panic!("expected branch fixture shape args, got {other:?}"),
        }

        let shape_without_spike = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=hir",
                "--fixture-shape=branch-control-flow",
            ]
            .map(OsString::from),
        )
        .expect_err("fixture shape requires rustc spike scope");
        assert!(shape_without_spike.contains(
            "requires `--spike rustc-hir-fixture`, `--spike rustc-thir-fixture`, or `--spike rustc-mir-fixture`"
        ));

        let thir_without_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect_err("THIR fixture spike requires explicit fixture shape");
        assert!(
            thir_without_shape
                .contains("requires explicit `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`")
        );

        let thir_unknown_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--fixture-shape=not-selected",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect_err("THIR fixture spike rejects non-selected fixture shape");
        assert!(
            thir_unknown_shape.contains(
                "unsupported THIR supplement fixture shape `not-selected`; expected `checked-arithmetic`, `call-return`, or `branch-control-flow`"
            ),
            "unexpected THIR unknown fixture shape error: {thir_unknown_shape}"
        );

        let thir_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--fixture-shape=checked-arithmetic",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse THIR fixture shape supplement args");
        match thir_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("checked"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/thir-spike/checked.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Thir,
                    scope: super::SupplementScopeArg::RustcThirFixtureSpike,
                }));
            }
            other => panic!("expected THIR fixture shape args, got {other:?}"),
        }

        let thir_call_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--fixture-shape=call-return",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse THIR call-return fixture shape supplement args");
        match thir_call_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("call_then_return"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/thir-spike/call_return.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Thir,
                    scope: super::SupplementScopeArg::RustcThirFixtureSpike,
                }));
            }
            other => panic!("expected THIR call-return fixture shape args, got {other:?}"),
        }

        let thir_branch_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--fixture-shape=branch-control-flow",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse THIR branch-control-flow fixture shape supplement args");
        match thir_branch_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("choose_branch"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/thir-spike/branch_control_flow.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Thir,
                    scope: super::SupplementScopeArg::RustcThirFixtureSpike,
                }));
            }
            other => panic!("expected THIR branch-control-flow fixture shape args, got {other:?}"),
        }
        let mir_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--fixture-shape=checked-arithmetic",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse MIR fixture shape supplement args");
        match mir_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("checked"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/mir-spike/checked.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Mir,
                    scope: super::SupplementScopeArg::RustcMirFixtureSpike,
                }));
            }
            other => panic!("expected MIR fixture shape args, got {other:?}"),
        }

        let mir_without_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect_err("MIR fixture spike requires explicit fixture shape");
        assert!(
            mir_without_shape
                .contains("requires explicit `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`")
        );

        let mir_checked_alias = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--fixture-shape=checked",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect_err("MIR fixture spike rejects aliases outside inventory selector");
        assert!(
            mir_checked_alias
                .contains("supports only `--fixture-shape checked-arithmetic`, `--fixture-shape call-return`, or `--fixture-shape branch-control-flow`"),
            "unexpected MIR checked alias fixture shape error: {mir_checked_alias}"
        );

        let mir_call_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--fixture-shape=call-return",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse MIR call-return fixture shape supplement args");
        match mir_call_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("call_then_return"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/mir-spike/call_return.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Mir,
                    scope: super::SupplementScopeArg::RustcMirFixtureSpike,
                }));
            }
            other => panic!("expected MIR call-return fixture shape args, got {other:?}"),
        }

        let mir_branch_shape = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "emit",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--fixture-shape=branch-control-flow",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse MIR branch-control-flow fixture shape supplement args");
        match mir_branch_shape {
            CommandArgs::Object(args) => {
                assert_eq!(args.function.as_deref(), Some("choose_branch"));
                assert_eq!(args.paths, vec![std::path::PathBuf::from(
                    "cargo-octet/tests/fixtures/mir-spike/branch_control_flow.rs"
                )]);
                assert!(matches!(args.mode, super::ObjectMode::SupplementEmit {
                    family: super::SupplementFamilyArg::Mir,
                    scope: super::SupplementScopeArg::RustcMirFixtureSpike,
                }));
            }
            other => panic!("expected MIR branch-control-flow fixture shape args, got {other:?}"),
        }
    }

    #[test]
    fn object_parse_accepts_supplement_fixture_inventory() {
        let inventory = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "fixtures",
                "--family=hir",
                "--spike=rustc-hir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse supplement fixture inventory args");
        match inventory {
            CommandArgs::Object(args) => {
                assert_eq!(args.paths, Vec::<std::path::PathBuf>::new());
                assert_eq!(args.function, None);
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(matches!(args.mode, super::ObjectMode::SupplementFixtures {
                    family: super::SupplementFamilyArg::Hir,
                    scope: super::SupplementScopeArg::RustcHirFixtureSpike,
                }));
            }
            other => panic!("expected object supplement fixtures args, got {other:?}"),
        }

        let missing_scope =
            parse(["cargo", "octet", "object", "supplement", "fixtures", "--family=hir"].map(OsString::from))
                .expect_err("fixture inventory requires rustc spike scope");
        assert!(missing_scope.contains("requires `--spike rustc-hir-fixture`"));

        let thir_inventory = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "fixtures",
                "--family=thir",
                "--spike=rustc-thir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse THIR supplement fixture inventory args");
        match thir_inventory {
            CommandArgs::Object(args) => {
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(matches!(args.mode, super::ObjectMode::SupplementFixtures {
                    family: super::SupplementFamilyArg::Thir,
                    scope: super::SupplementScopeArg::RustcThirFixtureSpike,
                }));
            }
            other => panic!("expected THIR object supplement fixtures args, got {other:?}"),
        }

        let mir_inventory = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "fixtures",
                "--family=mir",
                "--spike=rustc-mir-fixture",
                "--output-format=json",
            ]
            .map(OsString::from),
        )
        .expect("parse MIR supplement fixture inventory args");
        match mir_inventory {
            CommandArgs::Object(args) => {
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(matches!(args.mode, super::ObjectMode::SupplementFixtures {
                    family: super::SupplementFamilyArg::Mir,
                    scope: super::SupplementScopeArg::RustcMirFixtureSpike,
                }));
            }
            other => panic!("expected MIR object supplement fixtures args, got {other:?}"),
        }

        let mir_wrong_scope = parse(
            [
                "cargo",
                "octet",
                "object",
                "supplement",
                "fixtures",
                "--family=mir",
                "--spike=rustc-hir-fixture",
            ]
            .map(OsString::from),
        )
        .expect_err("MIR fixture inventory rejects HIR scope");
        assert!(mir_wrong_scope.contains("requires `--spike rustc-mir-fixture`"));
    }

    #[test]
    fn help_parse_accepts_root_and_subcommand_help() {
        let root = parse(["cargo", "octet", "--help"].map(OsString::from)).expect("parse root help");
        assert!(matches!(root, CommandArgs::Help(HelpTopic::Root)));

        let artifact =
            parse(["cargo", "octet", "artifact", "verify", "--help"].map(OsString::from)).expect("parse artifact help");
        assert!(matches!(artifact, CommandArgs::Help(HelpTopic::Artifact)));

        let check = parse(["cargo", "octet", "check", "--help"].map(OsString::from)).expect("parse check help");
        assert!(matches!(check, CommandArgs::Help(HelpTopic::Check)));

        for args in [
            &["cargo", "octet", "object", "--help"][..],
            &["cargo", "octet", "object", "supplement", "fixtures", "--help"][..],
            &["cargo", "octet", "object", "supplement", "emit", "--help"][..],
            &["cargo", "octet", "object", "supplement", "check", "--help"][..],
        ] {
            let parsed = parse(args.iter().map(OsString::from)).expect("parse object help");
            assert!(matches!(parsed, CommandArgs::Help(HelpTopic::Object)));
        }
    }

    #[test]
    fn version_parse_accepts_root_version_aliases() {
        for args in [
            ["cargo", "octet", "--version"],
            ["cargo", "octet", "-V"],
            ["cargo", "octet", "version"],
            ["cargo", "tigerstyle", "--version"],
        ] {
            let parsed = parse(args.map(OsString::from)).expect("parse version");
            assert!(matches!(parsed, CommandArgs::Version));
        }
    }

    #[test]
    fn command_line_quoting_matches_contract() {
        assert_eq!(format_command_line("cargo", &["octet".to_owned(), "check".to_owned()]), "cargo octet check");
        assert_eq!(format_command_line("cargo", &["arg with spaces".to_owned()]), "cargo 'arg with spaces'");
        assert_eq!(format_command_line("cargo", &["can't".to_owned()]), "cargo 'can'\"'\"'t'");
        assert_eq!(format_command_line("cargo", &[String::new()]), "cargo ''");
    }

    #[test]
    fn prove_parse_accepts_candidate_mode_without_registry() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "prove",
                "--candidates",
                "--source",
                "fixtures/proof-candidates/src",
                "--proof-cards",
                "artifacts/octet-proofs/proof-cards.json",
                "--proof-ref",
                "fixtures/proof-candidates/proof-ref.json",
                "--trust-boundary",
                "fixtures/proof-candidates/trust-boundary.md",
                "--json",
            ]
            .map(OsString::from),
        )
        .expect("parse candidate mode");

        match parsed {
            CommandArgs::Prove(args) => {
                assert!(args.candidates);
                assert!(args.registry.is_none());
                assert_eq!(args.source, vec![std::path::PathBuf::from("fixtures/proof-candidates/src")]);
                assert_eq!(args.proof_cards, Some(std::path::PathBuf::from("artifacts/octet-proofs/proof-cards.json")));
                assert_eq!(args.proof_refs, vec![std::path::PathBuf::from("fixtures/proof-candidates/proof-ref.json")]);
                assert_eq!(
                    args.trust_boundary,
                    Some(std::path::PathBuf::from("fixtures/proof-candidates/trust-boundary.md"))
                );
                assert_eq!(args.output_format, OutputFormat::Json);
                assert!(args.negative_check.is_none());
            }
            other => panic!("expected prove args, got {other:?}"),
        }
    }

    #[test]
    fn prove_parse_accepts_record_negative_check_mode() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "prove",
                "--record-negative-check",
                "--proof-cards",
                "baseline/proof-cards.json",
                "--mutant-cards",
                "mutant/proof-cards.json",
                "--proof-or-property-id",
                "octet.verus_proof_rails.addition-bound-production#rail-0",
                "--mutant-source",
                "src/codec_mutant.rs",
                "--verifier-evidence",
                "mutant/evidence.json",
            ]
            .map(OsString::from),
        )
        .expect("parse negative-check mode");

        match parsed {
            CommandArgs::Prove(args) => {
                let negative = args.negative_check.expect("negative check args");
                assert_eq!(negative.proof_cards, std::path::PathBuf::from("baseline/proof-cards.json"));
                assert_eq!(negative.mutant_cards, std::path::PathBuf::from("mutant/proof-cards.json"));
                assert_eq!(negative.proof_or_property_id, "octet.verus_proof_rails.addition-bound-production#rail-0");
                assert_eq!(negative.mutant_source, "src/codec_mutant.rs");
                assert_eq!(negative.verifier_evidence, Some(std::path::PathBuf::from("mutant/evidence.json")));
                assert!(negative.output.is_none());
            }
            other => panic!("expected prove args, got {other:?}"),
        }
    }

    #[test]
    fn prove_parse_rejects_candidate_only_flags_in_run_mode() {
        let error = parse(
            [
                "cargo",
                "octet",
                "prove",
                "--registry",
                "octet-policies.json",
                "--source",
                "src/verified",
                "--proof-cards",
                "artifacts/octet-proofs/proof-cards.json",
            ]
            .map(OsString::from),
        )
        .expect_err("proof cards require candidate mode");

        assert!(error.contains("require `--candidates`"));
    }

    #[test]
    fn requirements_parse_accepts_check_verify_and_freshness() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "requirements",
                "check",
                "--contract",
                "standards/requirements/example-contract.json",
                "--evidence=standards/requirements/fixtures/example/evidence.json",
                "--source-root",
                ".",
                "--artifact-base",
                "producer-output",
                "--output",
                "artifacts/requirements/decision.json",
                "--output-format",
                "json",
            ]
            .map(OsString::from),
        )
        .expect("parse requirements check");
        match parsed {
            CommandArgs::Requirements(args) => match args.mode {
                RequirementsMode::Check(check) => {
                    assert_eq!(
                        check.contract,
                        std::path::PathBuf::from("standards/requirements/example-contract.json")
                    );
                    assert_eq!(
                        check.evidence,
                        std::path::PathBuf::from("standards/requirements/fixtures/example/evidence.json")
                    );
                    assert_eq!(check.source_root, std::path::PathBuf::from("."));
                    assert_eq!(check.artifact_base, Some(std::path::PathBuf::from("producer-output")));
                    assert_eq!(check.output, Some(std::path::PathBuf::from("artifacts/requirements/decision.json")));
                    assert_eq!(check.output_format, OutputFormat::Json);
                }
                other => panic!("expected requirements check, got {other:?}"),
            },
            other => panic!("expected requirements args, got {other:?}"),
        }

        let parsed = parse(
            [
                "cargo",
                "octet",
                "requirements",
                "verify",
                "--contract",
                "contract.json",
                "--evidence",
                "evidence.json",
                "--decision",
                "decision.json",
                "--artifact-base=producer-output",
            ]
            .map(OsString::from),
        )
        .expect("parse requirements verify");
        match parsed {
            CommandArgs::Requirements(args) => match args.mode {
                RequirementsMode::Verify(verify) => {
                    assert_eq!(verify.artifact_base, Some(std::path::PathBuf::from("producer-output")));
                }
                other => panic!("expected requirements verify, got {other:?}"),
            },
            other => panic!("expected requirements args, got {other:?}"),
        }

        let parsed_no_root = parse(
            [
                "cargo",
                "octet",
                "requirements",
                "freshness",
                "--contract",
                "contract.json",
                "--index",
                "index.json",
            ]
            .map(OsString::from),
        )
        .expect("parse requirements freshness");
        match parsed_no_root {
            CommandArgs::Requirements(args) => match args.mode {
                RequirementsMode::Freshness(fresh) => assert!(fresh.source_root.is_none()),
                other => panic!("expected freshness mode, got {other:?}"),
            },
            other => panic!("expected requirements args, got {other:?}"),
        }
    }

    #[test]
    fn requirements_parse_accepts_freshness_source_root() {
        let parsed = parse(
            [
                "cargo",
                "octet",
                "requirements",
                "freshness",
                "--contract",
                "contract.json",
                "--index",
                "index.json",
                "--source-root",
                "ws",
            ]
            .map(OsString::from),
        )
        .expect("parse requirements freshness with source root");
        match parsed {
            CommandArgs::Requirements(args) => match args.mode {
                RequirementsMode::Freshness(fresh) => {
                    assert_eq!(fresh.source_root, Some(std::path::PathBuf::from("ws")));
                }
                other => panic!("expected freshness mode, got {other:?}"),
            },
            other => panic!("expected requirements args, got {other:?}"),
        }
    }

    #[test]
    fn requirements_parse_rejects_unknown_or_missing_arguments() {
        let error =
            parse(["cargo", "octet", "requirements", "check", "--contract", "contract.json"].map(OsString::from))
                .expect_err("missing evidence");
        assert!(error.contains("--evidence"));

        let error = parse(
            [
                "cargo",
                "octet",
                "requirements",
                "freshness",
                "--contract",
                "contract.json",
                "--index",
                "index.json",
                "--observed",
                "observed.json",
            ]
            .map(OsString::from),
        )
        .expect_err("unsupported flag");
        assert!(error.contains("unsupported requirements freshness argument"));
    }
}
