//! Valence ABI / Driver-Skew Lock (`cargo octet driver-abi` and `cargo octet check --strict-driver-abi`).
//!
//! Computes a deterministic BLAKE3 fingerprint over the `cargo-octet` lint catalog ABI
//! (`octet.driver-abi.v1` || `CARGO_PKG_VERSION` || sorted `lint_meta_map` keys) and verifies
//! any resolved `OCTET_LINT_LIB` against:
//! - an optional sibling `<lint_lib>.abi.json` stamp (`schema: "octet.driver-abi.v1"`),
//! - an optional `OCTET_EXPECTED_LINT_LIB_BLAKE3` pinned binary digest, and
//! - Nix store path version lag detection (`/nix/store/<hash>-...octet-<ver>/...`).

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cli::OutputFormat;

pub const DRIVER_ABI_SCHEMA: &str = "octet.driver-abi.v1";
const MAX_ABI_STAMP_BYTES: usize = 64 * 1024;
const STREAM_BUF_BYTES: usize = 64 * 1024;

pub const HELP_TEXT: &str = "Inspect or stamp the cargo-octet lint-catalog / driver ABI lock

Usage:
  cargo octet driver-abi [--lint-lib PATH] [--json | --output-format human|json] [--strict | --strict-driver-abi] [--stamp PATH]

Options:
  --lint-lib PATH            Explicit lint library path to verify (defaults to OCTET_LINT_LIB / auto-discovery)
  --json                     Shortcut for --output-format json
  --output-format human|json Output format (default: human)
  --strict                   Fail closed (exit 1) unless driver_abi_status is `verified`
  --strict-driver-abi        Alias for --strict
  --stamp PATH               Write a matching sibling `<PATH>.abi.json` stamp for the current cargo-octet ABI
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverAbiStatus {
    Verified,
    UnstampedWarning,
    Mismatch,
}

impl DriverAbiStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::UnstampedWarning => "unstamped_warning",
            Self::Mismatch => "mismatch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverAbiStamp {
    pub schema: String,
    pub abi_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cargo_octet_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lint_lib_blake3: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverAbiReport {
    pub schema: String,
    pub cargo_octet_version: String,
    pub abi_hash: String,
    pub lint_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lint_lib_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lint_lib_blake3: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamped_abi_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nix_store_version_hint: Option<String>,
    pub driver_abi_status: DriverAbiStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rebuild_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverAbiArgs {
    pub lint_lib: Option<PathBuf>,
    pub stamp: Option<PathBuf>,
    pub strict: bool,
    pub output_format: OutputFormat,
}

pub fn parse_cli(args: &[String]) -> Result<DriverAbiArgs, String> {
    let mut lint_lib: Option<PathBuf> = None;
    let mut stamp: Option<PathBuf> = None;
    let mut strict = false;
    let mut output_format: Option<OutputFormat> = None;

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
            "--json" if inline_value.is_none() => {
                if output_format.is_some() {
                    return Err("output format may be provided only once".to_owned());
                }
                output_format = Some(OutputFormat::Json);
            }
            "--output-format" => {
                if output_format.is_some() {
                    return Err("output format may be provided only once".to_owned());
                }
                let value = take_value()?;
                output_format = Some(match value {
                    "human" => OutputFormat::Human,
                    "json" => OutputFormat::Json,
                    other => {
                        return Err(format!(
                            "unsupported `--output-format` value `{other}`; expected `human` or `json`"
                        ));
                    }
                });
            }
            "--strict" | "--strict-driver-abi" if inline_value.is_none() => {
                strict = true;
            }
            "--lint-lib" => {
                if lint_lib.is_some() {
                    return Err("`--lint-lib` may be provided only once".to_owned());
                }
                lint_lib = Some(PathBuf::from(take_value()?));
            }
            "--stamp" => {
                if stamp.is_some() {
                    return Err("`--stamp` may be provided only once".to_owned());
                }
                stamp = Some(PathBuf::from(take_value()?));
            }
            _ => return Err(format!("unsupported `driver-abi` argument `{arg}`")),
        }
        index += 1;
    }

    Ok(DriverAbiArgs {
        lint_lib,
        stamp,
        strict,
        output_format: output_format.unwrap_or(OutputFormat::Human),
    })
}

/// Pure deterministic BLAKE3 fingerprint over the ABI schema, version, and sorted lint keys.
#[must_use]
pub fn compute_catalog_abi_hash_for(pkg_version: &str, lint_keys: &[&str]) -> String {
    let mut sorted: Vec<&str> = lint_keys.to_vec();
    sorted.sort_unstable();
    sorted.dedup();

    let mut hasher = blake3::Hasher::new();
    hasher.update(DRIVER_ABI_SCHEMA.as_bytes());
    hasher.update(b"\0");
    hasher.update(pkg_version.as_bytes());
    hasher.update(b"\0");
    for key in sorted {
        hasher.update(key.as_bytes());
        hasher.update(b"\0");
    }
    hasher.finalize().to_hex().to_string()
}

/// Deterministic ABI fingerprint for the currently compiled `cargo-octet` lint catalog.
#[must_use]
pub fn compute_catalog_abi_hash() -> String {
    let meta_map = crate::output::lint_meta_map();
    let keys: Vec<&str> = meta_map.keys().copied().collect();
    compute_catalog_abi_hash_for(env!("CARGO_PKG_VERSION"), &keys)
}

#[must_use]
pub fn sibling_abi_stamp_path(lint_lib_path: &Path) -> PathBuf {
    let mut raw = lint_lib_path.as_os_str().to_os_string();
    raw.push(".abi.json");
    PathBuf::from(raw)
}

/// Compute streaming BLAKE3 hex digest of a file without buffering the full binary in memory.
pub fn hash_file_blake3(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("open `{}` for BLAKE3 hashing: {error}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; STREAM_BUF_BYTES];
    loop {
        let read = file
            .read(&mut buf)
            .map_err(|error| format!("read `{}` for BLAKE3 hashing: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Extract an embedded semver-like version suffix from a `/nix/store/<hash>-<name>-<ver>/...` path.
#[must_use]
pub fn extract_nix_store_version_hint(lint_lib_path: &Path) -> Option<String> {
    let raw = lint_lib_path.to_str()?;
    let after_store = raw.strip_prefix("/nix/store/")?;
    let store_entry = after_store.split('/').next()?;
    let (_, name_part) = store_entry.split_once('-')?;
    // Look for `-<digit>...` suffix representing a derivation version (e.g., `octet-0.1.0` or `octet-lint-lib-0.1.1-rc.1`).
    for (idx, _) in name_part.match_indices('-') {
        let candidate = &name_part[idx + 1..];
        let mut chars = candidate.chars();
        if chars.next().is_some_and(|ch| ch.is_ascii_digit()) && candidate.contains('.') {
            return Some(candidate.to_owned());
        }
    }
    None
}

/// Write a sibling `<lint_lib>.abi.json` stamp binding `lint_lib_path` to the current `cargo-octet` ABI.
pub fn write_driver_abi_stamp(lint_lib_path: &Path) -> Result<(PathBuf, DriverAbiStamp), String> {
    let file_hash = hash_file_blake3(lint_lib_path)?;
    let abi_hash = compute_catalog_abi_hash();
    let stamp = DriverAbiStamp {
        schema: DRIVER_ABI_SCHEMA.to_owned(),
        abi_hash,
        cargo_octet_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        lint_lib_blake3: Some(file_hash),
    };
    let stamp_path = sibling_abi_stamp_path(lint_lib_path);
    let mut encoded = serde_json::to_string_pretty(&stamp)
        .map_err(|error| format!("serialize driver ABI stamp: {error}"))?;
    encoded.push('\n');
    fs::write(&stamp_path, encoded.as_bytes())
        .map_err(|error| format!("write driver ABI stamp `{}`: {error}", stamp_path.display()))?;
    Ok((stamp_path, stamp))
}

/// Verify a resolved `lint_lib_path` against the current `cargo-octet` catalog ABI.
#[must_use]
pub fn verify_current_driver_abi(lint_lib_path: Option<&Path>) -> DriverAbiReport {
    let meta_map = crate::output::lint_meta_map();
    let keys: Vec<&str> = meta_map.keys().copied().collect();
    let expected_abi_hash = compute_catalog_abi_hash_for(env!("CARGO_PKG_VERSION"), &keys);
    let expected_lib_blake3 = std::env::var("OCTET_EXPECTED_LINT_LIB_BLAKE3")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    verify_driver_abi(
        lint_lib_path,
        &expected_abi_hash,
        env!("CARGO_PKG_VERSION"),
        keys.len(),
        expected_lib_blake3.as_deref(),
    )
}

/// Pure-parameterized verification routine for both production and unit tests.
#[must_use]
pub fn verify_driver_abi(
    lint_lib_path: Option<&Path>,
    expected_abi_hash: &str,
    expected_version: &str,
    lint_count: usize,
    expected_lint_lib_blake3: Option<&str>,
) -> DriverAbiReport {
    let Some(lib_path) = lint_lib_path else {
        return DriverAbiReport {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            cargo_octet_version: expected_version.to_owned(),
            abi_hash: expected_abi_hash.to_owned(),
            lint_count,
            lint_lib_path: None,
            lint_lib_blake3: None,
            stamp_path: None,
            stamped_abi_hash: None,
            nix_store_version_hint: None,
            driver_abi_status: DriverAbiStatus::UnstampedWarning,
            detail: Some("no lint library resolved from OCTET_LINT_LIB or auto-discovery".to_owned()),
            rebuild_hint: Some(
                "Build/install a matching Octet driver (`nix build .#cargo-octet`) or set `OCTET_LINT_LIB` and stamp it with `cargo octet driver-abi --stamp <lint_lib>`."
                    .to_owned(),
            ),
        };
    };

    let nix_store_version_hint = extract_nix_store_version_hint(lib_path);
    let stamp_path = sibling_abi_stamp_path(lib_path);
    let lib_path_str = lib_path.display().to_string();

    let file_hash = match hash_file_blake3(lib_path) {
        Ok(hash) => hash,
        Err(error) => {
            return DriverAbiReport {
                schema: DRIVER_ABI_SCHEMA.to_owned(),
                cargo_octet_version: expected_version.to_owned(),
                abi_hash: expected_abi_hash.to_owned(),
                lint_count,
                lint_lib_path: Some(lib_path_str),
                lint_lib_blake3: None,
                stamp_path: None,
                stamped_abi_hash: None,
                nix_store_version_hint,
                driver_abi_status: DriverAbiStatus::Mismatch,
                detail: Some(format!("lint library unreadable: {error}")),
                rebuild_hint: Some(
                    "Rebuild the Octet lint library (`nix build .#cargo-octet`) or fix `OCTET_LINT_LIB`."
                        .to_owned(),
                ),
            };
        }
    };

    if let Some(pinned) = expected_lint_lib_blake3
        && !pinned.eq_ignore_ascii_case(&file_hash)
    {
        return DriverAbiReport {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            cargo_octet_version: expected_version.to_owned(),
            abi_hash: expected_abi_hash.to_owned(),
            lint_count,
            lint_lib_path: Some(lib_path_str),
            lint_lib_blake3: Some(file_hash),
            stamp_path: None,
            stamped_abi_hash: None,
            nix_store_version_hint,
            driver_abi_status: DriverAbiStatus::Mismatch,
            detail: Some(format!(
                "lint library BLAKE3 digest does not match pinned OCTET_EXPECTED_LINT_LIB_BLAKE3 (`{pinned}`)"
            )),
            rebuild_hint: Some(
                "Rebuild the Octet lint library (`nix build .#cargo-octet`) and update the pinned digest."
                    .to_owned(),
            ),
        };
    }

    if stamp_path.is_file() {
        let stamp_path_str = stamp_path.display().to_string();
        match read_and_parse_stamp(&stamp_path) {
            Ok(stamp) => {
                if stamp.schema != DRIVER_ABI_SCHEMA {
                    return DriverAbiReport {
                        schema: DRIVER_ABI_SCHEMA.to_owned(),
                        cargo_octet_version: expected_version.to_owned(),
                        abi_hash: expected_abi_hash.to_owned(),
                        lint_count,
                        lint_lib_path: Some(lib_path_str),
                        lint_lib_blake3: Some(file_hash),
                        stamp_path: Some(stamp_path_str),
                        stamped_abi_hash: Some(stamp.abi_hash),
                        nix_store_version_hint,
                        driver_abi_status: DriverAbiStatus::Mismatch,
                        detail: Some(format!(
                            "driver ABI stamp schema `{}` does not match `{DRIVER_ABI_SCHEMA}`",
                            stamp.schema
                        )),
                        rebuild_hint: Some(
                            "Rebuild and restamp the Octet lint library (`nix build .#cargo-octet` or `cargo octet driver-abi --stamp <lint_lib>`)."
                                .to_owned(),
                        ),
                    };
                }
                if stamp.abi_hash != expected_abi_hash {
                    return DriverAbiReport {
                        schema: DRIVER_ABI_SCHEMA.to_owned(),
                        cargo_octet_version: expected_version.to_owned(),
                        abi_hash: expected_abi_hash.to_owned(),
                        lint_count,
                        lint_lib_path: Some(lib_path_str),
                        lint_lib_blake3: Some(file_hash),
                        stamp_path: Some(stamp_path_str),
                        stamped_abi_hash: Some(stamp.abi_hash.clone()),
                        nix_store_version_hint,
                        driver_abi_status: DriverAbiStatus::Mismatch,
                        detail: Some(format!(
                            "driver ABI skew: lint library stamp has `{}`, but cargo-octet `{expected_version}` expects `{expected_abi_hash}`",
                            stamp.abi_hash
                        )),
                        rebuild_hint: Some(
                            "Rebuild both `cargo-octet` and `liboctet` from the same commit (`nix build .#cargo-octet`) to resolve driver/CLI skew."
                                .to_owned(),
                        ),
                    };
                }
                if let Some(ref stamped_ver) = stamp.cargo_octet_version
                    && stamped_ver != expected_version
                {
                    return DriverAbiReport {
                        schema: DRIVER_ABI_SCHEMA.to_owned(),
                        cargo_octet_version: expected_version.to_owned(),
                        abi_hash: expected_abi_hash.to_owned(),
                        lint_count,
                        lint_lib_path: Some(lib_path_str),
                        lint_lib_blake3: Some(file_hash),
                        stamp_path: Some(stamp_path_str),
                        stamped_abi_hash: Some(stamp.abi_hash),
                        nix_store_version_hint,
                        driver_abi_status: DriverAbiStatus::Mismatch,
                        detail: Some(format!(
                            "driver ABI stamp version `{stamped_ver}` differs from cargo-octet `{expected_version}`"
                        )),
                        rebuild_hint: Some(
                            "Rebuild both `cargo-octet` and `liboctet` from the same revision (`nix build .#cargo-octet`)."
                                .to_owned(),
                        ),
                    };
                }
                if let Some(ref stamped_lib_hash) = stamp.lint_lib_blake3
                    && !stamped_lib_hash.eq_ignore_ascii_case(&file_hash)
                {
                    return DriverAbiReport {
                        schema: DRIVER_ABI_SCHEMA.to_owned(),
                        cargo_octet_version: expected_version.to_owned(),
                        abi_hash: expected_abi_hash.to_owned(),
                        lint_count,
                        lint_lib_path: Some(lib_path_str),
                        lint_lib_blake3: Some(file_hash),
                        stamp_path: Some(stamp_path_str),
                        stamped_abi_hash: Some(stamp.abi_hash),
                        nix_store_version_hint,
                        driver_abi_status: DriverAbiStatus::Mismatch,
                        detail: Some(format!(
                            "lint library binary changed after stamp was written (stamp digest `{stamped_lib_hash}`)"
                        )),
                        rebuild_hint: Some(
                            "Rebuild and re-stamp `<lint_lib>.abi.json` (`cargo octet driver-abi --stamp <lint_lib>`)."
                                .to_owned(),
                        ),
                    };
                }
                return DriverAbiReport {
                    schema: DRIVER_ABI_SCHEMA.to_owned(),
                    cargo_octet_version: expected_version.to_owned(),
                    abi_hash: expected_abi_hash.to_owned(),
                    lint_count,
                    lint_lib_path: Some(lib_path_str),
                    lint_lib_blake3: Some(file_hash),
                    stamp_path: Some(stamp_path_str),
                    stamped_abi_hash: Some(stamp.abi_hash),
                    nix_store_version_hint,
                    driver_abi_status: DriverAbiStatus::Verified,
                    detail: Some("sibling ABI stamp matches cargo-octet lint catalog and binary digest".to_owned()),
                    rebuild_hint: None,
                };
            }
            Err(error) => {
                return DriverAbiReport {
                    schema: DRIVER_ABI_SCHEMA.to_owned(),
                    cargo_octet_version: expected_version.to_owned(),
                    abi_hash: expected_abi_hash.to_owned(),
                    lint_count,
                    lint_lib_path: Some(lib_path_str),
                    lint_lib_blake3: Some(file_hash),
                    stamp_path: Some(stamp_path_str),
                    stamped_abi_hash: None,
                    nix_store_version_hint,
                    driver_abi_status: DriverAbiStatus::Mismatch,
                    detail: Some(format!("malformed driver ABI stamp: {error}")),
                    rebuild_hint: Some(
                        "Regenerate the sibling stamp with `cargo octet driver-abi --stamp <lint_lib>` or rebuild via `nix build .#cargo-octet`."
                            .to_owned(),
                    ),
                };
            }
        }
    }

    if let Some(ref store_ver) = nix_store_version_hint
        && store_ver != expected_version
    {
        return DriverAbiReport {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            cargo_octet_version: expected_version.to_owned(),
            abi_hash: expected_abi_hash.to_owned(),
            lint_count,
            lint_lib_path: Some(lib_path_str),
            lint_lib_blake3: Some(file_hash),
            stamp_path: None,
            stamped_abi_hash: None,
            nix_store_version_hint: Some(store_ver.clone()),
            driver_abi_status: DriverAbiStatus::Mismatch,
            detail: Some(format!(
                "Nix store lint library version `{store_ver}` lags behind or differs from cargo-octet `{expected_version}`"
            )),
            rebuild_hint: Some(
                "Rebuild the Octet Nix package (`nix build .#cargo-octet`) or update `OCTET_LINT_LIB` to match the current cargo-octet version."
                    .to_owned(),
            ),
        };
    }

    if expected_lint_lib_blake3.is_some() {
        return DriverAbiReport {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            cargo_octet_version: expected_version.to_owned(),
            abi_hash: expected_abi_hash.to_owned(),
            lint_count,
            lint_lib_path: Some(lib_path_str),
            lint_lib_blake3: Some(file_hash),
            stamp_path: None,
            stamped_abi_hash: None,
            nix_store_version_hint,
            driver_abi_status: DriverAbiStatus::Verified,
            detail: Some("lint library matches pinned OCTET_EXPECTED_LINT_LIB_BLAKE3".to_owned()),
            rebuild_hint: None,
        };
    }

    DriverAbiReport {
        schema: DRIVER_ABI_SCHEMA.to_owned(),
        cargo_octet_version: expected_version.to_owned(),
        abi_hash: expected_abi_hash.to_owned(),
        lint_count,
        lint_lib_path: Some(lib_path_str.clone()),
        lint_lib_blake3: Some(file_hash),
        stamp_path: None,
        stamped_abi_hash: None,
        nix_store_version_hint,
        driver_abi_status: DriverAbiStatus::UnstampedWarning,
        detail: Some(format!(
            "lint library `{lib_path_str}` has no sibling `{}` ABI stamp",
            stamp_path.display()
        )),
        rebuild_hint: Some(format!(
            "Stamp this lint library with `cargo octet driver-abi --stamp {lib_path_str}` or rebuild via `nix build .#cargo-octet`."
        )),
    }
}

fn read_and_parse_stamp(path: &Path) -> Result<DriverAbiStamp, String> {
    let meta = fs::metadata(path)
        .map_err(|error| format!("stat `{}`: {error}", path.display()))?;
    if meta.len() > MAX_ABI_STAMP_BYTES as u64 {
        return Err(format!(
            "stamp `{}` exceeds {MAX_ABI_STAMP_BYTES} byte limit",
            path.display()
        ));
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("read `{}`: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("parse `{}`: {error}", path.display()))
}

fn resolve_lint_lib_from_env() -> Option<PathBuf> {
    let lookup = |name: &str| -> Option<OsString> { std::env::var_os(name) };
    let discovered = crate::init::discover_driver_env(&lookup);
    let resolved = crate::init::resolve_driver_env_with_precedence(&lookup, &discovered);
    resolved.lint_lib.map(PathBuf::from)
}

#[must_use]
pub fn render_human(report: &DriverAbiReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "driver_abi_status: {}\n",
        report.driver_abi_status.as_str()
    ));
    out.push_str(&format!("cargo_octet_version: {}\n", report.cargo_octet_version));
    out.push_str(&format!("abi_hash: {}\n", report.abi_hash));
    out.push_str(&format!("lint_count: {}\n", report.lint_count));
    if let Some(ref path) = report.lint_lib_path {
        out.push_str(&format!("lint_lib_path: {path}\n"));
    }
    if let Some(ref digest) = report.lint_lib_blake3 {
        out.push_str(&format!("lint_lib_blake3: {digest}\n"));
    }
    if let Some(ref stamp_path) = report.stamp_path {
        out.push_str(&format!("stamp_path: {stamp_path}\n"));
    }
    if let Some(ref detail) = report.detail {
        out.push_str(&format!("detail: {detail}\n"));
    }
    if let Some(ref hint) = report.rebuild_hint {
        out.push_str(&format!("rebuild_hint: {hint}\n"));
    }
    out
}

pub(crate) fn enforce_for_check(lint_lib_path: &Path, strict_driver_abi: bool) -> Result<DriverAbiReport, String> {
    let report = verify_current_driver_abi(Some(lint_lib_path));
    match report.driver_abi_status {
        DriverAbiStatus::Verified => Ok(report),
        DriverAbiStatus::UnstampedWarning => {
            if strict_driver_abi {
                let detail = report.detail.as_deref().unwrap_or("lint library is unstamped");
                let hint = report.rebuild_hint.as_deref().unwrap_or("");
                Err(format!(
                    "driver ABI check failed under `--strict-driver-abi` (driver_abi_status=unstamped_warning): {detail}. {hint}"
                ))
            } else {
                Ok(report)
            }
        }
        DriverAbiStatus::Mismatch => {
            let detail = report.detail.as_deref().unwrap_or("lint library ABI mismatch");
            let hint = report.rebuild_hint.as_deref().unwrap_or("");
            if strict_driver_abi {
                Err(format!(
                    "driver ABI check failed under `--strict-driver-abi` (driver_abi_status=mismatch): {detail}. {hint}"
                ))
            } else {
                eprintln!(
                    "warning: driver_abi_status=mismatch: {detail}. {hint}"
                );
                Ok(report)
            }
        }
    }
}

pub(crate) fn run(args: &DriverAbiArgs) -> Result<i32, String> {
    if let Some(ref stamp_target) = args.stamp {
        let _ = write_driver_abi_stamp(stamp_target)?;
    }

    let resolved_lib = args
        .lint_lib
        .clone()
        .or_else(|| args.stamp.clone())
        .or_else(resolve_lint_lib_from_env);

    let report = verify_current_driver_abi(resolved_lib.as_deref());

    match args.output_format {
        OutputFormat::Json => {
            let encoded = serde_json::to_string_pretty(&report)
                .map_err(|error| format!("serialize driver-abi JSON report: {error}"))?;
            println!("{encoded}");
        }
        OutputFormat::Human => {
            print!("{}", render_human(&report));
        }
        OutputFormat::Sarif => {
            return Err("`cargo octet driver-abi` supports `human` or `json` output only".to_owned());
        }
    }

    match report.driver_abi_status {
        DriverAbiStatus::Verified => Ok(0),
        DriverAbiStatus::UnstampedWarning => Ok(if args.strict { 1 } else { 0 }),
        DriverAbiStatus::Mismatch => Ok(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_abi_hash_is_order_independent_and_version_sensitive() {
        let h1 = compute_catalog_abi_hash_for("0.1.1-rc.1", &["b_lint", "a_lint", "c_lint"]);
        let h2 = compute_catalog_abi_hash_for("0.1.1-rc.1", &["c_lint", "a_lint", "b_lint", "a_lint"]);
        let h3 = compute_catalog_abi_hash_for("0.2.0", &["a_lint", "b_lint", "c_lint"]);
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert_eq!(h1.len(), 64);
    }

    #[test]
    fn nix_store_version_hint_detects_versioned_store_paths() {
        let p = Path::new("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-octet-lint-lib-0.1.0/lib/liboctet.so");
        assert_eq!(extract_nix_store_version_hint(p).as_deref(), Some("0.1.0"));

        let rc = Path::new("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-octet-0.1.1-rc.1/lib/liboctet.so");
        assert_eq!(extract_nix_store_version_hint(rc).as_deref(), Some("0.1.1-rc.1"));

        let local = Path::new("/tmp/target/release/liboctet.so");
        assert_eq!(extract_nix_store_version_hint(local), None);
    }

    #[test]
    fn verify_driver_abi_handles_verified_unstamped_and_mismatch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let lib = dir.path().join("liboctet.so");
        fs::write(&lib, b"fake-elf-bytes").expect("write lib");

        let abi = compute_catalog_abi_hash_for("0.1.1-rc.1", &["ambient_clock", "function_length"]);

        // 1. Unstamped
        let unstamped = verify_driver_abi(Some(&lib), &abi, "0.1.1-rc.1", 2, None);
        assert_eq!(unstamped.driver_abi_status, DriverAbiStatus::UnstampedWarning);
        assert!(unstamped.rebuild_hint.is_some());

        // 2. Valid sibling stamp
        let stamp_path = sibling_abi_stamp_path(&lib);
        let stamp = DriverAbiStamp {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            abi_hash: abi.clone(),
            cargo_octet_version: Some("0.1.1-rc.1".to_owned()),
            lint_lib_blake3: unstamped.lint_lib_blake3.clone(),
        };
        fs::write(&stamp_path, serde_json::to_string_pretty(&stamp).expect("json")).expect("write stamp");
        let verified = verify_driver_abi(Some(&lib), &abi, "0.1.1-rc.1", 2, None);
        assert_eq!(verified.driver_abi_status, DriverAbiStatus::Verified);

        // 3. Stale stamp hash => mismatch
        let stale = DriverAbiStamp {
            schema: DRIVER_ABI_SCHEMA.to_owned(),
            abi_hash: "0".repeat(64),
            cargo_octet_version: Some("0.1.1-rc.1".to_owned()),
            lint_lib_blake3: unstamped.lint_lib_blake3.clone(),
        };
        fs::write(&stamp_path, serde_json::to_string_pretty(&stale).expect("json")).expect("write stale");
        let mismatch = verify_driver_abi(Some(&lib), &abi, "0.1.1-rc.1", 2, None);
        assert_eq!(mismatch.driver_abi_status, DriverAbiStatus::Mismatch);
        assert!(mismatch.rebuild_hint.is_some());
    }
}
