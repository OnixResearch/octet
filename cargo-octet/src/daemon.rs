//! Resident `<2ms` Unified Trust Daemon (`cargo octet daemon`) and LSP (`cargo octet lsp`).
//!
//! Maintains hot in-memory `DaemonState` caching `dylint.toml`, `Cargo.toml`, architecture
//! policy (`octet-self-architecture.ncl` + JSON export), `kamacite.domain-types-codegen.v1`,
//! `kamacite.quantities-codegen.v1`, and `mneme-compiled-guards.v1`, auto-reloading a watched
//! file ONLY when its `(mtime, len, blake3)` changes.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use octet_standards::project_architecture_policy::{
    ArchitectureCapabilityFamily, ArchitectureRole, ArchitectureScopeKind, CoreCapabilityHandling,
    ProjectArchitecturePolicy, parse_project_architecture_policy,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::driver_abi::compute_catalog_abi_hash;
use crate::guard::{
    GUARD_SCHEMA_VERSION, GuardFinding, GuardReport, LineIndex, MnemeCompiledGuards, MnemeGuardRule, QuantityReceipt,
    RegisteredDomainType, analyze_nickel_source_with_context, analyze_nssa_source, analyze_rust_source_with_context,
    build_domain_type_registry, collect_mneme_guard_findings, load_sibling_nickel_sources,
    parse_kamacite_receipt_bytes, parse_mneme_guards_bytes, parse_quantity_receipt_bytes, path_is_pure_core,
    sort_findings,
};

pub const DAEMON_RPC_SCHEMA: &str = "octet.daemon.rpc.v1";

const MAX_WATCHED_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_RPC_LINE_BYTES: usize = 8 * 1024 * 1024;
const MAX_LSP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const DAEMON_CLIENT_TIMEOUT: Duration = Duration::from_secs(2);

pub const DAEMON_HELP_TEXT: &str = "Resident <2ms Unified Trust Daemon over Unix domain socket

Usage:
  cargo octet daemon --socket <PATH> [--repo <DIR>] [--quantity-receipt <PATH>] [--domain-receipt <PATH>] [--mneme-guards <PATH>]

Options:
  --socket PATH            Unix domain socket path to listen on (required)
  --repo DIR               Repository root to watch for dylint.toml, architecture policy, and receipts (default: .)
  --quantity-receipt PATH  Explicit kamacite.quantities-codegen.v1 receipt JSON path
  --domain-receipt PATH    Explicit kamacite.domain-types-codegen.v1 receipt JSON path
  --mneme-guards PATH      Explicit mneme-compiled-guards.v1 rules JSON path
";

pub const LSP_HELP_TEXT: &str = "Resident <2ms Octet Language Server Protocol (stdio)

Usage:
  cargo octet lsp [--repo <DIR>] [--quantity-receipt <PATH>] [--domain-receipt <PATH>] [--mneme-guards <PATH>]

Options:
  --repo DIR               Repository root to watch for dylint.toml, architecture policy, and receipts (default: .)
  --quantity-receipt PATH  Explicit kamacite.quantities-codegen.v1 receipt JSON path
  --domain-receipt PATH    Explicit kamacite.domain-types-codegen.v1 receipt JSON path
  --mneme-guards PATH      Explicit mneme-compiled-guards.v1 rules JSON path
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonConfig {
    pub repo: PathBuf,
    pub quantity_receipt: Option<PathBuf>,
    pub domain_receipt: Option<PathBuf>,
    pub mneme_guards: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonArgs {
    pub socket: PathBuf,
    pub config: DaemonConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspArgs {
    pub config: DaemonConfig,
    pub repo_explicit: bool,
}

pub fn parse_daemon_cli(args: &[String]) -> Result<DaemonArgs, String> {
    let mut socket: Option<PathBuf> = None;
    let mut repo: Option<PathBuf> = None;
    let mut quantity_receipt: Option<PathBuf> = None;
    let mut domain_receipt: Option<PathBuf> = None;
    let mut mneme_guards: Option<PathBuf> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(f, v)| (f, Some(v)));
        let mut take_value = || -> Result<&str, String> {
            if let Some(value) = inline_value {
                if value.is_empty() {
                    return Err(format!("missing value after `{flag}`"));
                }
                return Ok(value);
            }
            index += 1;
            args.get(index)
                .map(String::as_str)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("missing value after `{flag}`"))
        };

        match flag {
            "--socket" => {
                if socket.is_some() {
                    return Err("`--socket` may be provided only once".to_owned());
                }
                socket = Some(PathBuf::from(take_value()?));
            }
            "--repo" => {
                if repo.is_some() {
                    return Err("`--repo` may be provided only once".to_owned());
                }
                repo = Some(PathBuf::from(take_value()?));
            }
            "--quantity-receipt" => {
                if quantity_receipt.is_some() {
                    return Err("`--quantity-receipt` may be provided only once".to_owned());
                }
                quantity_receipt = Some(PathBuf::from(take_value()?));
            }
            "--domain-receipt" | "--kamacite-receipt" => {
                if domain_receipt.is_some() {
                    return Err("`--domain-receipt` may be provided only once".to_owned());
                }
                domain_receipt = Some(PathBuf::from(take_value()?));
            }
            "--mneme-guards" => {
                if mneme_guards.is_some() {
                    return Err("`--mneme-guards` may be provided only once".to_owned());
                }
                mneme_guards = Some(PathBuf::from(take_value()?));
            }
            _ => return Err(format!("unsupported `daemon` argument `{arg}`")),
        }
        index += 1;
    }

    let socket = socket.ok_or_else(|| "missing required `--socket <PATH>` for `cargo octet daemon`".to_owned())?;
    Ok(DaemonArgs {
        socket,
        config: DaemonConfig {
            repo: repo.unwrap_or_else(|| PathBuf::from(".")),
            quantity_receipt,
            domain_receipt,
            mneme_guards,
        },
    })
}

pub fn parse_lsp_cli(args: &[String]) -> Result<LspArgs, String> {
    let mut repo: Option<PathBuf> = None;
    let mut quantity_receipt: Option<PathBuf> = None;
    let mut domain_receipt: Option<PathBuf> = None;
    let mut mneme_guards: Option<PathBuf> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline_value) = arg.split_once('=').map_or((arg, None), |(f, v)| (f, Some(v)));
        let mut take_value = || -> Result<&str, String> {
            if let Some(value) = inline_value {
                if value.is_empty() {
                    return Err(format!("missing value after `{flag}`"));
                }
                return Ok(value);
            }
            index += 1;
            args.get(index)
                .map(String::as_str)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("missing value after `{flag}`"))
        };

        match flag {
            "--repo" => {
                if repo.is_some() {
                    return Err("`--repo` may be provided only once".to_owned());
                }
                repo = Some(PathBuf::from(take_value()?));
            }
            "--quantity-receipt" => {
                if quantity_receipt.is_some() {
                    return Err("`--quantity-receipt` may be provided only once".to_owned());
                }
                quantity_receipt = Some(PathBuf::from(take_value()?));
            }
            "--domain-receipt" | "--kamacite-receipt" => {
                if domain_receipt.is_some() {
                    return Err("`--domain-receipt` may be provided only once".to_owned());
                }
                domain_receipt = Some(PathBuf::from(take_value()?));
            }
            "--mneme-guards" => {
                if mneme_guards.is_some() {
                    return Err("`--mneme-guards` may be provided only once".to_owned());
                }
                mneme_guards = Some(PathBuf::from(take_value()?));
            }
            _ => return Err(format!("unsupported `lsp` argument `{arg}`")),
        }
        index += 1;
    }

    let repo_explicit = repo.is_some();
    Ok(LspArgs {
        config: DaemonConfig {
            repo: repo.unwrap_or_else(|| PathBuf::from(".")),
            quantity_receipt,
            domain_receipt,
            mneme_guards,
        },
        repo_explicit,
    })
}

// ============================================================================
// Watched Hot-Cache State (`(mtime, len, blake3)`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    mtime_nanos: u128,
    len: u64,
    blake3: String,
}

#[derive(Debug)]
struct WatchedFile<T> {
    path: Option<PathBuf>,
    stamp: Option<FileStamp>,
    value: Option<T>,
}

impl<T> Default for WatchedFile<T> {
    fn default() -> Self {
        Self {
            path: None,
            stamp: None,
            value: None,
        }
    }
}

impl<T> WatchedFile<T> {
    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            stamp: None,
            value: None,
        }
    }

    fn set_path(&mut self, path: Option<PathBuf>) {
        if self.path != path {
            self.path = path;
            self.stamp = None;
            self.value = None;
        }
    }

    /// Reloads and re-parses ONLY when `(mtime, len)` changed AND content `blake3` changed.
    /// Returns `Ok(true)` if the cached value changed, `Ok(false)` on hot cache hit.
    fn refresh_if_changed<F>(&mut self, parser: F) -> Result<bool, String>
    where
        F: FnOnce(&[u8], &str) -> Result<T, String>,
    {
        let Some(ref path) = self.path else {
            let had_value = self.value.take().is_some();
            self.stamp = None;
            return Ok(had_value);
        };
        let Ok(meta) = fs::metadata(path) else {
            let had_value = self.value.take().is_some();
            self.stamp = None;
            return Ok(had_value);
        };
        if !meta.is_file() || meta.len() > MAX_WATCHED_FILE_BYTES as u64 {
            let had_value = self.value.take().is_some();
            self.stamp = None;
            return Ok(had_value);
        }
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        let len = meta.len();

        if let Some(ref existing) = self.stamp
            && existing.mtime_nanos == mtime_nanos
            && existing.len == len
            && self.value.is_some()
        {
            return Ok(false);
        }

        let bytes = fs::read(path).map_err(|error| format!("read `{}`: {error}", path.display()))?;
        let blake3_hex = blake3::hash(&bytes).to_hex().to_string();

        if let Some(ref mut existing) = self.stamp
            && existing.blake3 == blake3_hex
            && self.value.is_some()
        {
            existing.mtime_nanos = mtime_nanos;
            existing.len = len;
            return Ok(false);
        }

        let label = path.display().to_string();
        let parsed = parser(&bytes, &label)?;
        self.stamp = Some(FileStamp {
            mtime_nanos,
            len,
            blake3: blake3_hex,
        });
        self.value = Some(parsed);
        Ok(true)
    }
}

#[derive(Debug, Default, Clone)]
struct DylintHotConfig {
    core_source_scopes: Vec<String>,
}

#[derive(Debug, Default, Clone)]
struct CargoHotConfig {
    architecture_policy_path: Option<String>,
}

#[derive(Debug)]
pub struct DaemonState {
    repo: PathBuf,
    abi_hash: String,
    dylint: WatchedFile<DylintHotConfig>,
    cargo_toml: WatchedFile<CargoHotConfig>,
    arch_policy_source: WatchedFile<()>,
    arch_policy_json: WatchedFile<ProjectArchitecturePolicy>,
    domain_receipt: WatchedFile<Vec<RegisteredDomainType>>,
    quantity_receipt: WatchedFile<QuantityReceipt>,
    mneme_guards: WatchedFile<MnemeCompiledGuards>,
    domain_registry: Vec<RegisteredDomainType>,
    quantity_receipts_cache: Vec<QuantityReceipt>,
    mneme_rules_cache: Vec<MnemeGuardRule>,
    reload_count: u64,
}

impl DaemonState {
    pub fn new(config: DaemonConfig) -> Result<Self, String> {
        let domain_path = config
            .domain_receipt
            .or_else(|| auto_discover_file(&config.repo, &[
                ".kamacite/domain-types-codegen.json",
                "kamacite-domain-types.json",
                "artifacts/kamacite-domain-types.json",
            ]));
        let quantity_path = config
            .quantity_receipt
            .or_else(|| auto_discover_file(&config.repo, &[
                ".kamacite/quantities-codegen.json",
                "kamacite-quantities.json",
                "artifacts/kamacite-quantities.json",
            ]));
        let mneme_path = config
            .mneme_guards
            .or_else(|| auto_discover_file(&config.repo, &[
                ".mneme/compiled-guards.json",
                "mneme-compiled-guards.json",
                "artifacts/mneme-compiled-guards.json",
            ]));

        let mut state = Self {
            dylint: WatchedFile::new(Some(config.repo.join("dylint.toml"))),
            cargo_toml: WatchedFile::new(Some(config.repo.join("Cargo.toml"))),
            arch_policy_source: WatchedFile::default(),
            arch_policy_json: WatchedFile::default(),
            domain_receipt: WatchedFile::new(domain_path),
            quantity_receipt: WatchedFile::new(quantity_path),
            mneme_guards: WatchedFile::new(mneme_path),
            repo: config.repo,
            abi_hash: compute_catalog_abi_hash(),
            domain_registry: build_domain_type_registry(&[]),
            quantity_receipts_cache: Vec::new(),
            mneme_rules_cache: Vec::new(),
            reload_count: 0,
        };
        state.refresh();
        Ok(state)
    }

    pub fn set_repo_if_unconfigured(&mut self, new_repo: PathBuf) {
        self.repo = new_repo;
        self.dylint.set_path(Some(self.repo.join("dylint.toml")));
        self.cargo_toml.set_path(Some(self.repo.join("Cargo.toml")));
        if self.domain_receipt.path.is_none() {
            self.domain_receipt.set_path(auto_discover_file(&self.repo, &[
                ".kamacite/domain-types-codegen.json",
                "kamacite-domain-types.json",
                "artifacts/kamacite-domain-types.json",
            ]));
        }
        if self.quantity_receipt.path.is_none() {
            self.quantity_receipt.set_path(auto_discover_file(&self.repo, &[
                ".kamacite/quantities-codegen.json",
                "kamacite-quantities.json",
                "artifacts/kamacite-quantities.json",
            ]));
        }
        if self.mneme_guards.path.is_none() {
            self.mneme_guards.set_path(auto_discover_file(&self.repo, &[
                ".mneme/compiled-guards.json",
                "mneme-compiled-guards.json",
                "artifacts/mneme-compiled-guards.json",
            ]));
        }
        self.refresh();
    }

    /// Checks `(mtime, len, blake3)` for all watched files and reloads only what changed.
    pub fn refresh(&mut self) -> bool {
        let mut any_reloaded = false;

        if matches!(self.dylint.refresh_if_changed(parse_dylint_hot_config), Ok(true)) {
            any_reloaded = true;
        }
        if matches!(self.cargo_toml.refresh_if_changed(parse_cargo_hot_config), Ok(true)) {
            any_reloaded = true;
            let (src_path, json_path) = resolve_architecture_policy_paths(
                &self.repo,
                self.cargo_toml
                    .value
                    .as_ref()
                    .and_then(|c| c.architecture_policy_path.as_deref()),
            );
            self.arch_policy_source.set_path(src_path);
            self.arch_policy_json.set_path(json_path);
        } else if self.arch_policy_json.path.is_none() {
            let (src_path, json_path) = resolve_architecture_policy_paths(&self.repo, None);
            if src_path.is_some() || json_path.is_some() {
                self.arch_policy_source.set_path(src_path);
                self.arch_policy_json.set_path(json_path);
            }
        }

        if matches!(
            self.arch_policy_source.refresh_if_changed(|_, _| Ok(())),
            Ok(true)
        ) {
            any_reloaded = true;
        }
        if matches!(
            self.arch_policy_json.refresh_if_changed(parse_arch_policy_json_bytes),
            Ok(true)
        ) {
            any_reloaded = true;
        }

        if matches!(
            self.domain_receipt.refresh_if_changed(parse_kamacite_receipt_bytes),
            Ok(true)
        ) {
            any_reloaded = true;
            let loaded = self.domain_receipt.value.as_deref().unwrap_or(&[]);
            self.domain_registry = build_domain_type_registry(loaded);
        }

        if matches!(
            self.quantity_receipt.refresh_if_changed(parse_quantity_receipt_bytes),
            Ok(true)
        ) {
            any_reloaded = true;
            self.quantity_receipts_cache = self
                .quantity_receipt
                .value
                .clone()
                .into_iter()
                .collect();
        }

        if matches!(
            self.mneme_guards.refresh_if_changed(parse_mneme_guards_bytes),
            Ok(true)
        ) {
            any_reloaded = true;
            self.mneme_rules_cache = self
                .mneme_guards
                .value
                .as_ref()
                .map_or_else(Vec::new, |g| g.rules.clone());
        }

        if any_reloaded {
            self.reload_count = self.reload_count.saturating_add(1);
        }
        any_reloaded
    }

    #[must_use]
    pub fn abi_hash(&self) -> &str {
        &self.abi_hash
    }

    #[must_use]
    pub fn loaded_quantities_count(&self) -> usize {
        self.quantity_receipts_cache
            .iter()
            .map(|r| r.quantities.len())
            .sum()
    }

    #[must_use]
    pub fn loaded_mneme_rules_count(&self) -> usize {
        self.mneme_rules_cache.len()
    }

    #[must_use]
    pub fn reload_count(&self) -> u64 {
        self.reload_count
    }

    fn is_path_pure_core(&self, logical_path: &Path) -> bool {
        if path_is_pure_core(logical_path) {
            return true;
        }
        let normalized = logical_path.to_string_lossy().replace('\\', "/");
        if let Some(ref dylint) = self.dylint.value {
            for scope in &dylint.core_source_scopes {
                let clean = scope.trim().trim_matches('/');
                if !clean.is_empty()
                    && (normalized == clean
                        || normalized.starts_with(&format!("{clean}/"))
                        || normalized.contains(&format!("/{clean}/")))
                {
                    return true;
                }
            }
        }
        false
    }

    pub fn guard_source(
        &mut self,
        logical_path: &Path,
        source: &str,
        pure_core_override: Option<bool>,
    ) -> Result<(GuardReport, u64), String> {
        let started = Instant::now();
        self.refresh();

        let pure_core = pure_core_override.unwrap_or_else(|| self.is_path_pure_core(logical_path));
        let extension = logical_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase);

        let mut findings = if vein_core::is_generated_source(source) {
            Vec::new()
        } else {
            match extension.as_deref() {
                Some("rs") => analyze_rust_source_with_context(
                    logical_path,
                    source,
                    pure_core,
                    &self.domain_registry,
                    &self.quantity_receipts_cache,
                    &self.mneme_rules_cache,
                )?,
                Some("ncl") => {
                    let siblings = load_sibling_nickel_sources(logical_path);
                    analyze_nickel_source_with_context(
                        logical_path,
                        source,
                        &siblings,
                        &self.quantity_receipts_cache,
                        &self.mneme_rules_cache,
                    )
                }
                Some("nssa") => analyze_nssa_source(logical_path, source, &self.mneme_rules_cache),
                _ => {
                    let mut other = Vec::new();
                    let line_index = LineIndex::new(source);
                    collect_mneme_guard_findings(logical_path, source, &line_index, &self.mneme_rules_cache, &mut other);
                    other
                }
            }
        };

        sort_findings(&mut findings);
        let elapsed = started.elapsed();
        let elapsed_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);

        let report = GuardReport {
            schema: GUARD_SCHEMA_VERSION.to_owned(),
            file: logical_path.display().to_string(),
            elapsed_ms,
            finding_count: findings.len(),
            applied_fixes: 0,
            findings,
        };
        Ok((report, elapsed_us))
    }

    pub fn check_import(&mut self, from_crate: &str, to_crate: &str) -> (CheckImportResult, u64) {
        let started = Instant::now();
        self.refresh();

        let policy = self.arch_policy_json.value.as_ref();
        let core_scopes = self
            .dylint
            .value
            .as_ref()
            .map_or(&[][..], |cfg| cfg.core_source_scopes.as_slice());

        let result = evaluate_import_policy(from_crate, to_crate, policy, core_scopes);
        let elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        (result, elapsed_us)
    }

    pub fn ping_response(&mut self) -> Value {
        self.refresh();
        json!({
            "schema": DAEMON_RPC_SCHEMA,
            "ok": true,
            "op": "ping",
            "abi_hash": self.abi_hash,
            "loaded_quantities": self.loaded_quantities_count(),
            "loaded_mneme_rules": self.loaded_mneme_rules_count(),
            "loaded_domain_types": self.domain_registry.len(),
            "architecture_policy_loaded": self.arch_policy_json.value.is_some(),
            "reload_count": self.reload_count,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckImportResult {
    pub from_crate: String,
    pub to_crate: String,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

fn evaluate_import_policy(
    from_crate: &str,
    to_crate: &str,
    policy: Option<&ProjectArchitecturePolicy>,
    core_source_scopes: &[String],
) -> CheckImportResult {
    let source_norm = normalize_crate_name(from_crate);
    let target_clean = to_crate.trim().trim_start_matches("::");
    let target_root = target_clean.split("::").next().unwrap_or(target_clean);
    let target_root_norm = normalize_crate_name(target_root);

    let source_role = policy.and_then(|p| find_package_role(p, &source_norm));
    let target_role = policy.and_then(|p| find_package_role(p, &target_root_norm));

    let source_is_pure_core = source_role == Some(ArchitectureRole::DomainCore)
        || looks_like_core_name(from_crate)
        || core_source_scopes
            .iter()
            .any(|scope| scope.split('/').any(|seg| normalize_crate_name(seg) == source_norm));

    if let (Some(policy), Some(caller_role), Some(callee_role)) = (policy, source_role, target_role)
        && let Some(rule) = policy.dependency_rules.iter().find(|r| r.caller_role == caller_role)
        && !rule.allowed_callee_roles.contains(&callee_role)
    {
        return CheckImportResult {
            from_crate: from_crate.to_owned(),
            to_crate: to_crate.to_owned(),
            allowed: false,
            rule_id: Some("octet.architecture.forbidden_layer_dependency".to_owned()),
            reason: format!(
                "crate `{from_crate}` ({caller_role:?}) cannot depend on `{target_root}` ({callee_role:?}); allowed callee roles: {:?}",
                rule.allowed_callee_roles
            ),
            suggestion: Some(
                "invert the dependency via a domain trait/port or move shared pure types into a domain-core crate"
                    .to_owned(),
            ),
        };
    }

    if let (Some(policy), Some(caller_role)) = (policy, source_role)
        && let Some(provider) = policy
            .provider_classifications
            .iter()
            .find(|prov| normalize_crate_name(&prov.package) == target_root_norm)
        && !provider.permitted_caller_roles.contains(&caller_role)
    {
        return CheckImportResult {
            from_crate: from_crate.to_owned(),
            to_crate: to_crate.to_owned(),
            allowed: false,
            rule_id: Some("octet.architecture.forbidden_provider_dependency".to_owned()),
            reason: format!(
                "external provider `{}` ({:?}) is not permitted for role `{caller_role:?}` (permitted: {:?})",
                provider.package, provider.kind, provider.permitted_caller_roles
            ),
            suggestion: Some("confine this provider behind an adapter or composition root".to_owned()),
        };
    }

    if source_is_pure_core {
        if let Some((rule_id, detail)) = classify_impure_std_path(target_clean) {
            if let Some(policy) = policy
                && let Some(family) = std_path_to_capability_family(target_clean)
                && let Some(cap) = policy.capability_classifications.iter().find(|c| c.family == family)
            {
                let handling_desc = match cap.core_handling {
                    CoreCapabilityHandling::ExplicitFact => "must be passed as an explicit fact",
                    CoreCapabilityHandling::EffectPlan => "must be returned as an effect plan",
                    CoreCapabilityHandling::Forbidden => "is strictly forbidden in domain-core",
                };
                return CheckImportResult {
                    from_crate: from_crate.to_owned(),
                    to_crate: to_crate.to_owned(),
                    allowed: false,
                    rule_id: Some(rule_id.to_owned()),
                    reason: format!(
                        "`{to_crate}` ({detail}) is disallowed in pure-core crate `{from_crate}`: capability `{family:?}` {handling_desc}"
                    ),
                    suggestion: Some(
                        "pass observations as values or emit an effect plan for the imperative shell".to_owned(),
                    ),
                };
            }
            return CheckImportResult {
                from_crate: from_crate.to_owned(),
                to_crate: to_crate.to_owned(),
                allowed: false,
                rule_id: Some(rule_id.to_owned()),
                reason: format!("`{to_crate}` ({detail}) violates FCIS pure-core rules in `{from_crate}`"),
                suggestion: Some("keep I/O, environment, process, and clock access in the imperative shell".to_owned()),
            };
        }

        if is_impure_runtime_crate(&target_root_norm) {
            return CheckImportResult {
                from_crate: from_crate.to_owned(),
                to_crate: to_crate.to_owned(),
                allowed: false,
                rule_id: Some("octet.fcis.impure_crate_in_core".to_owned()),
                reason: format!(
                    "impure runtime/I/O crate `{target_root}` is forbidden in pure-core crate `{from_crate}`"
                ),
                suggestion: Some(
                    "depend on pure value crates only in core; move runtime adapters to the shell".to_owned(),
                ),
            };
        }

        if target_root_norm != source_norm && looks_like_shell_or_adapter_crate(&target_root_norm) {
            return CheckImportResult {
                from_crate: from_crate.to_owned(),
                to_crate: to_crate.to_owned(),
                allowed: false,
                rule_id: Some("octet.fcis.core_depends_on_shell".to_owned()),
                reason: format!(
                    "pure-core crate `{from_crate}` must not depend on shell/adapter crate `{target_root}`"
                ),
                suggestion: Some(
                    "dependencies must point inward from shell/CLI crates to core crates, never outward".to_owned(),
                ),
            };
        }
    }

    CheckImportResult {
        from_crate: from_crate.to_owned(),
        to_crate: to_crate.to_owned(),
        allowed: true,
        rule_id: None,
        reason: format!("import `{to_crate}` is allowed in `{from_crate}`"),
        suggestion: None,
    }
}

fn auto_discover_file(repo: &Path, candidates: &[&str]) -> Option<PathBuf> {
    for rel in candidates {
        let candidate = repo.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn parse_dylint_hot_config(bytes: &[u8], label: &str) -> Result<DylintHotConfig, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| format!("UTF-8 decode `{label}`: {error}"))?;
    let doc: toml::Table = text.parse().map_err(|error| format!("parse `{label}`: {error}"))?;
    let mut core_source_scopes = Vec::new();
    for section in ["octet", "slotcar", "tigerstyle"] {
        if let Some(table) = doc.get(section).and_then(toml::Value::as_table)
            && let Some(items) = table.get("core_source_scopes").and_then(toml::Value::as_array)
        {
            for item in items {
                if let Some(s) = item.as_str() {
                    core_source_scopes.push(s.to_owned());
                }
            }
            if !core_source_scopes.is_empty() {
                break;
            }
        }
    }
    Ok(DylintHotConfig { core_source_scopes })
}

fn parse_cargo_hot_config(bytes: &[u8], label: &str) -> Result<CargoHotConfig, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| format!("UTF-8 decode `{label}`: {error}"))?;
    let doc: toml::Table = text.parse().map_err(|error| format!("parse `{label}`: {error}"))?;
    let mut architecture_policy_path = None;
    for root_key in ["workspace", "package"] {
        if let Some(meta) = doc
            .get(root_key)
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get("metadata"))
            .and_then(toml::Value::as_table)
        {
            for key in ["octet", "slotcar", "tigerstyle"] {
                if let Some(path) = meta
                    .get(key)
                    .and_then(toml::Value::as_table)
                    .and_then(|t| t.get("architecture_policy"))
                    .and_then(toml::Value::as_str)
                {
                    architecture_policy_path = Some(path.to_owned());
                    break;
                }
            }
        }
        if architecture_policy_path.is_some() {
            break;
        }
    }
    Ok(CargoHotConfig {
        architecture_policy_path,
    })
}

fn resolve_architecture_policy_paths(repo: &Path, configured_rel: Option<&str>) -> (Option<PathBuf>, Option<PathBuf>) {
    if let Some(raw_rel) = configured_rel
        && let Ok(rel) = safe_workspace_relative_path(raw_rel)
    {
        let src = repo.join(&rel);
        let json = if rel.extension().and_then(|e| e.to_str()) == Some("json") {
            repo.join(&rel)
        } else {
            repo.join(rel.with_extension("json"))
        };
        return (Some(src), Some(json));
    }
    let default_ncl = repo.join("standards/project-architecture/octet-self-architecture.ncl");
    let default_json = repo.join("standards/project-architecture/octet-self-architecture.json");
    if default_ncl.is_file() || default_json.is_file() {
        return (Some(default_ncl), Some(default_json));
    }
    (None, None)
}

fn parse_arch_policy_json_bytes(bytes: &[u8], label: &str) -> Result<ProjectArchitecturePolicy, String> {
    parse_project_architecture_policy(bytes).map_err(|diagnostics| {
        let joined = diagnostics
            .iter()
            .map(|d| format!("{}:{}: {}", d.code, d.field, d.message))
            .collect::<Vec<_>>()
            .join("; ");
        format!("parse architecture policy `{label}`: {joined}")
    })
}

fn safe_workspace_relative_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("architecture_policy path must not be empty".to_owned());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err("architecture_policy path must be workspace-relative".to_owned());
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("architecture_policy path must not escape workspace".to_owned());
            }
        }
    }
    Ok(normalized)
}

fn normalize_crate_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('-', "_")
}

fn looks_like_core_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let leaf = lower.rsplit('/').next().unwrap_or(lower.as_str());
    leaf == "core" || leaf.ends_with("-core") || leaf.ends_with("_core")
}

fn find_package_role(policy: &ProjectArchitecturePolicy, normalized_crate: &str) -> Option<ArchitectureRole> {
    policy
        .roles
        .iter()
        .find(|entry| {
            entry.scope_kind == ArchitectureScopeKind::Package && normalize_crate_name(&entry.scope) == normalized_crate
        })
        .map(|entry| entry.role)
}

fn classify_impure_std_path(path: &str) -> Option<(&'static str, &'static str)> {
    let normalized = path.trim().trim_start_matches("::");
    if normalized == "std::fs"
        || normalized.starts_with("std::fs::")
        || normalized == "tokio::fs"
        || normalized.starts_with("tokio::fs::")
        || normalized == "async_std::fs"
        || normalized.starts_with("async_std::fs::")
    {
        return Some(("octet.impure_call_in_core", "filesystem I/O"));
    }
    if normalized == "std::net"
        || normalized.starts_with("std::net::")
        || normalized == "tokio::net"
        || normalized.starts_with("tokio::net::")
    {
        return Some(("octet.impure_call_in_core", "network I/O"));
    }
    if normalized == "std::process"
        || normalized.starts_with("std::process::")
        || normalized == "tokio::process"
        || normalized.starts_with("tokio::process::")
    {
        return Some(("octet.impure_call_in_core", "child process execution"));
    }
    if normalized == "std::env" || normalized.starts_with("std::env::") {
        return Some(("octet.ambient_env", "ambient environment access"));
    }
    if normalized == "std::time::SystemTime"
        || normalized.starts_with("std::time::SystemTime::")
        || normalized == "SystemTime::now"
        || normalized == "std::time::Instant::now"
        || normalized == "Instant::now"
    {
        return Some(("octet.ambient_clock", "ambient clock access"));
    }
    None
}

fn std_path_to_capability_family(path: &str) -> Option<ArchitectureCapabilityFamily> {
    if path.contains("::fs") {
        Some(ArchitectureCapabilityFamily::Filesystem)
    } else if path.contains("::net") {
        Some(ArchitectureCapabilityFamily::Network)
    } else if path.contains("::process") {
        Some(ArchitectureCapabilityFamily::Process)
    } else if path.contains("::env") {
        Some(ArchitectureCapabilityFamily::Environment)
    } else if path.contains("SystemTime") || path.contains("Instant") {
        Some(ArchitectureCapabilityFamily::Time)
    } else {
        None
    }
}

fn is_impure_runtime_crate(normalized_crate: &str) -> bool {
    matches!(
        normalized_crate,
        "tokio" | "async_std" | "reqwest" | "hyper" | "sqlx" | "rusqlite" | "cap_std" | "nix" | "libc" | "std_fs"
    )
}

fn looks_like_shell_or_adapter_crate(normalized_crate: &str) -> bool {
    const SHELL_SUFFIXES: &[&str] = &[
        "_cli",
        "_shell",
        "_server",
        "_daemon",
        "_adapter",
        "_adapters",
        "_app",
        "_bin",
        "_http",
        "_grpc",
        "_tui",
        "_web",
        "_worker",
        "_runner",
    ];
    SHELL_SUFFIXES.iter().any(|suffix| normalized_crate.ends_with(suffix))
}

// ============================================================================
// Subcommand 1: Unix Domain Socket Daemon (`cargo octet daemon`)
// ============================================================================

pub(crate) fn run_daemon(args: &DaemonArgs) -> Result<i32, String> {
    let state = Arc::new(Mutex::new(DaemonState::new(args.config.clone())?));
    let shutdown_flag = Arc::new(AtomicBool::new(false));

    if let Some(parent) = args.socket.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("create daemon socket directory `{}`: {error}", parent.display()))?;
    }
    if args.socket.exists() {
        // Remove stale socket file only if nobody is actively listening on it.
        if UnixStream::connect(&args.socket).is_ok() {
            return Err(format!(
                "daemon socket `{}` is already in use by another running daemon",
                args.socket.display()
            ));
        }
        let _ = fs::remove_file(&args.socket);
    }

    let listener = UnixListener::bind(&args.socket)
        .map_err(|error| format!("bind Unix socket `{}`: {error}", args.socket.display()))?;

    let mut worker_handles = Vec::new();
    for incoming in listener.incoming() {
        if shutdown_flag.load(Ordering::Acquire) {
            break;
        }
        let stream = match incoming {
            Ok(stream) => stream,
            Err(error) => {
                if shutdown_flag.load(Ordering::Acquire) {
                    break;
                }
                eprintln!("cargo-octet daemon: accept error: {error}");
                continue;
            }
        };
        let state_ref = Arc::clone(&state);
        let shutdown_ref = Arc::clone(&shutdown_flag);
        let socket_path = args.socket.clone();
        let handle = std::thread::spawn(move || {
            handle_daemon_connection(stream, &state_ref, &shutdown_ref, &socket_path);
        });
        worker_handles.push(handle);
        if worker_handles.len() > 64 {
            worker_handles.retain(|h| !h.is_finished());
        }
    }

    for handle in worker_handles {
        let _ = handle.join();
    }
    let _ = fs::remove_file(&args.socket);
    Ok(0)
}

fn handle_daemon_connection(
    stream: UnixStream,
    state: &Arc<Mutex<DaemonState>>,
    shutdown_flag: &Arc<AtomicBool>,
    socket_path: &Path,
) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line_buf = Vec::new();

    loop {
        line_buf.clear();
        match read_bounded_rpc_line(&mut reader, &mut line_buf, MAX_RPC_LINE_BYTES) {
            Ok(RpcLineRead::Eof) => break,
            Ok(RpcLineRead::Oversized) => {
                let err = json!({
                    "schema": DAEMON_RPC_SCHEMA,
                    "ok": false,
                    "error": format!("request line exceeds {MAX_RPC_LINE_BYTES} byte limit"),
                });
                let _ = write_json_line(&mut writer, &err);
                continue;
            }
            Err(_) => break,
            Ok(RpcLineRead::Line) => {}
        }

        let Ok(line_str) = std::str::from_utf8(&line_buf) else {
            let err = json!({
                "schema": DAEMON_RPC_SCHEMA,
                "ok": false,
                "error": "request line is not valid UTF-8",
            });
            let _ = write_json_line(&mut writer, &err);
            continue;
        };
        let trimmed = line_str.trim();
        if trimmed.is_empty() {
            continue;
        }

        let (response, should_shutdown) = dispatch_daemon_request(trimmed, state);
        if write_json_line(&mut writer, &response).is_err() {
            break;
        }
        if should_shutdown {
            shutdown_flag.store(true, Ordering::Release);
            // Wake up the blocking `listener.accept()` immediately with zero polling.
            let _ = UnixStream::connect(socket_path);
            break;
        }
    }
}

fn dispatch_daemon_request(line: &str, state: &Arc<Mutex<DaemonState>>) -> (Value, bool) {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            return (
                json!({
                    "schema": DAEMON_RPC_SCHEMA,
                    "ok": false,
                    "error": format!("invalid JSON request: {error}"),
                }),
                false,
            );
        }
    };
    let Some(obj) = parsed.as_object() else {
        return (
            json!({
                "schema": DAEMON_RPC_SCHEMA,
                "ok": false,
                "error": "request must be a JSON object",
            }),
            false,
        );
    };
    let Some(op) = obj.get("op").and_then(Value::as_str) else {
        return (
            json!({
                "schema": DAEMON_RPC_SCHEMA,
                "ok": false,
                "error": "missing required string field `op`",
            }),
            false,
        );
    };

    match op {
        "ping" => {
            let mut guard = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (guard.ping_response(), false)
        }
        "guard" => {
            let Some(path) = obj.get("path").and_then(Value::as_str) else {
                return (
                    json!({
                        "schema": DAEMON_RPC_SCHEMA,
                        "ok": false,
                        "op": "guard",
                        "error": "missing required string field `path`",
                    }),
                    false,
                );
            };
            let Some(source) = obj.get("source").and_then(Value::as_str) else {
                return (
                    json!({
                        "schema": DAEMON_RPC_SCHEMA,
                        "ok": false,
                        "op": "guard",
                        "error": "missing required string field `source`",
                    }),
                    false,
                );
            };
            let pure_core = obj.get("pure_core").and_then(Value::as_bool);
            let mut guard = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match guard.guard_source(Path::new(path), source, pure_core) {
                Ok((report, elapsed_us)) => (
                    json!({
                        "schema": DAEMON_RPC_SCHEMA,
                        "ok": true,
                        "op": "guard",
                        "elapsed_us": elapsed_us,
                        "elapsed_ms": report.elapsed_ms,
                        "finding_count": report.finding_count,
                        "findings": report.findings,
                        "report": report,
                    }),
                    false,
                ),
                Err(error) => (
                    json!({
                        "schema": DAEMON_RPC_SCHEMA,
                        "ok": false,
                        "op": "guard",
                        "error": error,
                    }),
                    false,
                ),
            }
        }
        "check_import" => {
            let from_crate = obj
                .get("from_crate")
                .or_else(|| obj.get("source_crate"))
                .and_then(Value::as_str);
            let to_crate = obj
                .get("to_crate")
                .or_else(|| obj.get("target_import"))
                .and_then(Value::as_str);
            let (Some(from_crate), Some(to_crate)) = (from_crate, to_crate) else {
                return (
                    json!({
                        "schema": DAEMON_RPC_SCHEMA,
                        "ok": false,
                        "op": "check_import",
                        "error": "missing required string fields `from_crate` and `to_crate`",
                    }),
                    false,
                );
            };
            let mut guard = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (decision, elapsed_us) = guard.check_import(from_crate, to_crate);
            (
                json!({
                    "schema": DAEMON_RPC_SCHEMA,
                    "ok": true,
                    "op": "check_import",
                    "elapsed_us": elapsed_us,
                    "from_crate": decision.from_crate,
                    "to_crate": decision.to_crate,
                    "allowed": decision.allowed,
                    "rule_id": decision.rule_id,
                    "reason": decision.reason,
                    "suggestion": decision.suggestion,
                }),
                false,
            )
        }
        "shutdown" => (
            json!({
                "schema": DAEMON_RPC_SCHEMA,
                "ok": true,
                "op": "shutdown",
            }),
            true,
        ),
        other => (
            json!({
                "schema": DAEMON_RPC_SCHEMA,
                "ok": false,
                "error": format!("unsupported daemon op `{other}`; expected `ping`, `guard`, `check_import`, or `shutdown`"),
            }),
            false,
        ),
    }
}

/// Client helper used by `cargo octet guard --daemon-socket <PATH>`.
/// Returns `None` if the socket is missing, unreachable, or returns an error so the caller
/// falls back cleanly to local in-process analysis.
pub(crate) fn try_guard_via_daemon_socket(
    socket_path: &Path,
    logical_path: &Path,
    source: &str,
    pure_core: Option<bool>,
) -> Option<GuardReport> {
    let mut stream = UnixStream::connect(socket_path).ok()?;
    let _ = stream.set_read_timeout(Some(DAEMON_CLIENT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(DAEMON_CLIENT_TIMEOUT));

    let request = json!({
        "schema": DAEMON_RPC_SCHEMA,
        "op": "guard",
        "path": logical_path.display().to_string(),
        "source": source,
        "pure_core": pure_core,
    });
    write_json_line(&mut stream, &request).ok()?;

    let mut reader = BufReader::new(stream);
    let mut line_buf = Vec::new();
    match read_bounded_rpc_line(&mut reader, &mut line_buf, MAX_RPC_LINE_BYTES).ok()? {
        RpcLineRead::Line => {}
        RpcLineRead::Eof | RpcLineRead::Oversized => return None,
    }
    let response: Value = serde_json::from_slice(&line_buf).ok()?;
    if response.get("ok").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let report_val = response.get("report")?.clone();
    serde_json::from_value::<GuardReport>(report_val).ok()
}

fn write_json_line(writer: &mut impl Write, value: &Value) -> Result<(), String> {
    let mut encoded = serde_json::to_string(value).map_err(|error| format!("serialize JSON: {error}"))?;
    encoded.push('\n');
    writer
        .write_all(encoded.as_bytes())
        .and_then(|()| writer.flush())
        .map_err(|error| format!("write socket response: {error}"))
}

enum RpcLineRead {
    Eof,
    Oversized,
    Line,
}

fn read_bounded_rpc_line(reader: &mut impl BufRead, out: &mut Vec<u8>, max_bytes: usize) -> Result<RpcLineRead, String> {
    let mut oversized = false;
    let mut saw_any = false;
    loop {
        let available = reader.fill_buf().map_err(|error| format!("read RPC line: {error}"))?;
        if available.is_empty() {
            if !saw_any {
                return Ok(RpcLineRead::Eof);
            }
            return Ok(if oversized {
                RpcLineRead::Oversized
            } else {
                RpcLineRead::Line
            });
        }
        saw_any = true;
        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            if !oversized {
                let chunk = &available[..newline_pos];
                if out.len().saturating_add(chunk.len()) > max_bytes {
                    oversized = true;
                    out.clear();
                } else {
                    out.extend_from_slice(chunk);
                }
            }
            reader.consume(newline_pos + 1);
            if out.ends_with(b"\r") {
                out.pop();
            }
            return Ok(if oversized {
                RpcLineRead::Oversized
            } else {
                RpcLineRead::Line
            });
        }
        let len = available.len();
        if !oversized {
            if out.len().saturating_add(len) > max_bytes {
                oversized = true;
                out.clear();
            } else {
                out.extend_from_slice(available);
            }
        }
        reader.consume(len);
    }
}

// ============================================================================
// Subcommand 2: Content-Length Framed LSP Server (`cargo octet lsp`)
// ============================================================================

struct OpenDocument {
    path: PathBuf,
    text: String,
    findings: Vec<GuardFinding>,
}

pub(crate) fn run_lsp(args: &LspArgs) -> Result<i32, String> {
    let state = DaemonState::new(args.config.clone())?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_lsp(
        &mut BufReader::new(stdin.lock()),
        &mut stdout.lock(),
        state,
        args.repo_explicit,
    )
}

pub(crate) fn serve_lsp(
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    mut state: DaemonState,
    repo_explicit: bool,
) -> Result<i32, String> {
    let mut documents: BTreeMap<String, OpenDocument> = BTreeMap::new();
    let mut shutdown_requested = false;

    loop {
        let Some(payload) = read_lsp_message(reader)? else {
            return Ok(0);
        };

        let message: Value = match serde_json::from_slice(&payload) {
            Ok(val) => val,
            Err(error) => {
                let err = lsp_error_response(Value::Null, -32700, &format!("parse error: {error}"));
                write_lsp_message(writer, &err)?;
                continue;
            }
        };

        let Some(obj) = message.as_object() else {
            let err = lsp_error_response(Value::Null, -32600, "invalid request: expected JSON object");
            write_lsp_message(writer, &err)?;
            continue;
        };

        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            if let Some(req_id) = id {
                let err = lsp_error_response(req_id, -32600, "invalid request: missing `method`");
                write_lsp_message(writer, &err)?;
            }
            continue;
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                if !repo_explicit
                    && let Some(root_path) = extract_lsp_root_path(&params)
                    && root_path.is_dir()
                {
                    state.set_repo_if_unconfigured(root_path);
                }
                if let Some(req_id) = id {
                    let result = json!({
                        "capabilities": {
                            "textDocumentSync": {
                                "openClose": true,
                                "change": 1,
                                "save": { "includeText": true }
                            },
                            "codeActionProvider": true
                        },
                        "serverInfo": {
                            "name": "cargo-octet-lsp",
                            "version": env!("CARGO_PKG_VERSION"),
                        }
                    });
                    write_lsp_message(writer, &lsp_ok_response(req_id, result))?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    write_lsp_message(writer, &lsp_ok_response(req_id, Value::Null))?;
                }
            }
            "exit" => {
                return Ok(if shutdown_requested { 0 } else { 1 });
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.get("textDocument").and_then(Value::as_object)
                    && let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(Value::as_str),
                        td.get("text").and_then(Value::as_str),
                    )
                {
                    let path = uri_to_path(uri);
                    analyze_and_publish(&mut state, &mut documents, writer, uri, path, text.to_owned())?;
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Value::as_str)
                    && let Some(changes) = params.get("contentChanges").and_then(Value::as_array)
                    && let Some(last_text) = changes
                        .last()
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)
                {
                    let path = documents
                        .get(uri)
                        .map_or_else(|| uri_to_path(uri), |doc| doc.path.clone());
                    analyze_and_publish(&mut state, &mut documents, writer, uri, path, last_text.to_owned())?;
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Value::as_str)
                {
                    let path = documents
                        .get(uri)
                        .map_or_else(|| uri_to_path(uri), |doc| doc.path.clone());
                    let text_opt = params
                        .get("text")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                        .or_else(|| fs::read_to_string(&path).ok())
                        .or_else(|| documents.get(uri).map(|doc| doc.text.clone()));
                    if let Some(text) = text_opt {
                        analyze_and_publish(&mut state, &mut documents, writer, uri, path, text)?;
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|td| td.get("uri"))
                    .and_then(Value::as_str)
                {
                    documents.remove(uri);
                    let notification = json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": {
                            "uri": uri,
                            "diagnostics": []
                        }
                    });
                    write_lsp_message(writer, &notification)?;
                }
            }
            "textDocument/codeAction" => {
                if let Some(req_id) = id {
                    let actions = build_lsp_code_actions(&params, &documents);
                    write_lsp_message(writer, &lsp_ok_response(req_id, Value::Array(actions)))?;
                }
            }
            _ => {
                if let Some(req_id) = id {
                    let err = lsp_error_response(req_id, -32601, &format!("method not found: `{method}`"));
                    write_lsp_message(writer, &err)?;
                }
            }
        }
    }
}

fn analyze_and_publish(
    state: &mut DaemonState,
    documents: &mut BTreeMap<String, OpenDocument>,
    writer: &mut impl Write,
    uri: &str,
    path: PathBuf,
    text: String,
) -> Result<(), String> {
    let findings = match state.guard_source(&path, &text, None) {
        Ok((report, _elapsed_us)) => report.findings,
        Err(syntax_err) => vec![GuardFinding {
            rule_id: "octet.guard.syntax_error".to_owned(),
            severity: "error".to_owned(),
            line: 1,
            column: 1,
            message: syntax_err,
            symbol: None,
            witness: None,
            suggested_fix: None,
        }],
    };

    let line_index = LineIndex::new(&text);
    let diagnostics: Vec<Value> = findings
        .iter()
        .map(|finding| finding_to_lsp_diagnostic(finding, &text, &line_index))
        .collect();

    documents.insert(
        uri.to_owned(),
        OpenDocument { path, text, findings },
    );

    let notification = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics,
        }
    });
    write_lsp_message(writer, &notification)
}

fn finding_lsp_range(finding: &GuardFinding, source: &str, line_index: &LineIndex) -> (u32, u32, u32, u32) {
    if let Some(ref fix) = finding.suggested_fix
        && fix.byte_start < fix.byte_end
        && fix.byte_end <= source.len()
    {
        let (sl, sc) = line_index.lsp_position_for_byte(source, fix.byte_start);
        let (el, ec) = line_index.lsp_position_for_byte(source, fix.byte_end);
        return (sl, sc, el, ec);
    }
    let line_0 = u32::try_from(finding.line.saturating_sub(1)).unwrap_or(0);
    let col_0 = u32::try_from(finding.column.saturating_sub(1)).unwrap_or(0);
    (line_0, col_0, line_0, col_0.saturating_add(1))
}

fn finding_to_lsp_diagnostic(finding: &GuardFinding, source: &str, line_index: &LineIndex) -> Value {
    let (sl, sc, el, ec) = finding_lsp_range(finding, source, line_index);
    let severity = match finding.severity.as_str() {
        "error" => 1u32,
        "warning" => 2u32,
        _ => 3u32,
    };
    json!({
        "range": {
            "start": { "line": sl, "character": sc },
            "end": { "line": el, "character": ec }
        },
        "severity": severity,
        "code": finding.rule_id,
        "source": "octet",
        "message": finding.message,
    })
}

fn build_lsp_code_actions(params: &Value, documents: &BTreeMap<String, OpenDocument>) -> Vec<Value> {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|td| td.get("uri"))
        .and_then(Value::as_str)
    else {
        return Vec::new();
    };
    let Some(doc) = documents.get(uri) else {
        return Vec::new();
    };

    let req_range = params.get("range").and_then(parse_lsp_range);
    let line_index = LineIndex::new(&doc.text);
    let mut actions = Vec::new();

    for finding in &doc.findings {
        let Some(ref fix) = finding.suggested_fix else {
            continue;
        };
        if fix.byte_start >= fix.byte_end || fix.byte_end > doc.text.len() {
            continue;
        }
        let (sl, sc, el, ec) = finding_lsp_range(finding, &doc.text, &line_index);
        if let Some((r_sl, r_sc, r_el, r_ec)) = req_range
            && !ranges_overlap((sl, sc, el, ec), (r_sl, r_sc, r_el, r_ec))
        {
            continue;
        }

        let diagnostic = finding_to_lsp_diagnostic(finding, &doc.text, &line_index);
        let mut changes = serde_json::Map::new();
        changes.insert(
            uri.to_owned(),
            json!([
                {
                    "range": {
                        "start": { "line": sl, "character": sc },
                        "end": { "line": el, "character": ec }
                    },
                    "newText": fix.replacement,
                }
            ]),
        );

        actions.push(json!({
            "title": fix.description,
            "kind": "quickfix",
            "diagnostics": [diagnostic],
            "isPreferred": true,
            "edit": {
                "changes": Value::Object(changes)
            }
        }));
    }

    actions
}

fn parse_lsp_range(val: &Value) -> Option<(u32, u32, u32, u32)> {
    let start = val.get("start")?;
    let end = val.get("end")?;
    let sl = u32::try_from(start.get("line")?.as_u64()?).ok()?;
    let sc = u32::try_from(start.get("character")?.as_u64()?).ok()?;
    let el = u32::try_from(end.get("line")?.as_u64()?).ok()?;
    let ec = u32::try_from(end.get("character")?.as_u64()?).ok()?;
    Some((sl, sc, el, ec))
}

fn ranges_overlap(a: (u32, u32, u32, u32), b: (u32, u32, u32, u32)) -> bool {
    let (a_start, a_end) = ((a.0, a.1), (a.2, a.3));
    let (b_start, b_end) = ((b.0, b.1), (b.2, b.3));
    a_start <= b_end && b_start <= a_end
}

fn extract_lsp_root_path(params: &Value) -> Option<PathBuf> {
    if let Some(root_uri) = params.get("rootUri").and_then(Value::as_str)
        && !root_uri.is_empty()
    {
        return Some(uri_to_path(root_uri));
    }
    if let Some(root_path) = params.get("rootPath").and_then(Value::as_str)
        && !root_path.is_empty()
    {
        return Some(PathBuf::from(root_path));
    }
    None
}

fn uri_to_path(uri: &str) -> PathBuf {
    let stripped = uri
        .strip_prefix("file://localhost")
        .or_else(|| uri.strip_prefix("file://"))
        .unwrap_or(uri);
    PathBuf::from(percent_decode(stripped))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(decoded) = u8::from_str_radix(hex, 16)
        {
            out.push(decoded);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn lsp_ok_response(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn lsp_error_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

pub(crate) fn read_lsp_message(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>, String> {
    let mut content_length: Option<usize> = None;
    let mut saw_header = false;

    loop {
        let mut header_line = String::new();
        let read = reader
            .read_line(&mut header_line)
            .map_err(|error| format!("read LSP header: {error}"))?;
        if read == 0 {
            if !saw_header {
                return Ok(None);
            }
            return Err("unexpected EOF while reading LSP headers".to_owned());
        }
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_header {
                break;
            }
            continue;
        }
        saw_header = true;
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed = value
                .trim()
                .parse::<usize>()
                .map_err(|error| format!("invalid LSP Content-Length `{value}`: {error}"))?;
            if parsed > MAX_LSP_MESSAGE_BYTES {
                return Err(format!(
                    "LSP Content-Length {parsed} exceeds {MAX_LSP_MESSAGE_BYTES} byte limit"
                ));
            }
            content_length = Some(parsed);
        }
    }

    let length = content_length.ok_or_else(|| "missing LSP Content-Length header".to_owned())?;
    let mut body = vec![0u8; length];
    reader
        .read_exact(&mut body)
        .map_err(|error| format!("read LSP body ({length} bytes): {error}"))?;
    Ok(Some(body))
}

pub(crate) fn write_lsp_message(writer: &mut impl Write, payload: &Value) -> Result<(), String> {
    let body = serde_json::to_string(payload).map_err(|error| format!("serialize LSP message: {error}"))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer
        .write_all(header.as_bytes())
        .and_then(|()| writer.write_all(body.as_bytes()))
        .and_then(|()| writer.flush())
        .map_err(|error| format!("write LSP message: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_state_reloads_only_when_watched_file_changes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let qty_path = dir.path().join("quantities.json");
        let receipt_v1 = r#"{
  "schema": "kamacite.quantities-codegen.v1",
  "crate_name": "fleet-quantities",
  "quantities": [
    {
      "type_name": "DurationMs",
      "meaning": "elapsed duration in milliseconds",
      "dimension": "time",
      "unit": "ms",
      "character": "scalar",
      "non_negative": true,
      "field_stems": ["timeout_ms", "delay_ms"],
      "banned_raw_types": ["u64", "Duration"]
    }
  ]
}"#;
        fs::write(&qty_path, receipt_v1).expect("write v1");

        let mut state = DaemonState::new(DaemonConfig {
            repo: dir.path().to_path_buf(),
            quantity_receipt: Some(qty_path.clone()),
            domain_receipt: None,
            mneme_guards: None,
        })
        .expect("init state");
        assert_eq!(state.loaded_quantities_count(), 1);
        let initial_reloads = state.reload_count();

        // Hot hit: no changes -> must not reload
        assert!(!state.refresh());
        assert_eq!(state.reload_count(), initial_reloads);

        // Update file with a second quantity -> must reload
        let receipt_v2 = r#"{
  "schema": "kamacite.quantities-codegen.v1",
  "crate_name": "fleet-quantities",
  "quantities": [
    {
      "type_name": "DurationMs",
      "meaning": "elapsed duration in milliseconds",
      "dimension": "time",
      "unit": "ms",
      "character": "scalar",
      "non_negative": true,
      "field_stems": ["timeout_ms"],
      "banned_raw_types": ["u64"]
    },
    {
      "type_name": "ByteSize",
      "meaning": "buffer capacity in bytes",
      "dimension": "information",
      "unit": "bytes",
      "character": "scalar",
      "non_negative": true,
      "field_stems": ["bytes", "size_bytes"],
      "banned_raw_types": ["usize", "u64"]
    }
  ]
}"#;
        fs::write(&qty_path, receipt_v2).expect("write v2");
        assert!(state.refresh());
        assert_eq!(state.loaded_quantities_count(), 2);
        assert_eq!(state.reload_count(), initial_reloads + 1);
    }

    #[test]
    fn lsp_framing_round_trips_messages() {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "shutdown"});
        let mut wire = Vec::new();
        write_lsp_message(&mut wire, &msg).expect("write");
        let mut reader = BufReader::new(wire.as_slice());
        let payload = read_lsp_message(&mut reader).expect("read").expect("some");
        let decoded: Value = serde_json::from_slice(&payload).expect("json");
        assert_eq!(decoded, msg);
    }
}
