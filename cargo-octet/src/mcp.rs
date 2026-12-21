//! `cargo octet mcp`: T-0 read-only JSON-RPC 2.0 stdio MCP server.
//!
//! Transport: newline-delimited JSON-RPC 2.0 on stdin/stdout (one request per line, one
//! response per line); diagnostics go to stderr only. Request lines are capped at
//! [`MAX_LINE_BYTES`] (4 MiB); batches are rejected. The server is strictly read-only and
//! never modifies target repositories.
//!
//! Shift-left tools exposed:
//! 1. `octet_policy_brief`: inspect `[workspace.metadata.octet]`, `dylint.toml`, and
//!    `architecture_policy` to return active profile, deny lints, pure-core patterns, and declared
//!    architecture layers/rules before writing line 1.
//! 2. `octet_guard_source`: fast `<10ms` in-memory AST check of proposed `.rs` or `.ncl` source
//!    (panics/unwraps/todo, unjustified `#[allow(...)]`, pure-core effect imports, raw domain
//!    validators/strings, and Nickel weaker-drift via `vein-core`).
//! 3. `octet_check_import`: verify whether adding a `use` path or crate dependency from
//!    `source_crate` violates FCIS pure-core rules or `architecture_policy` layer rules.
//! 4. `octet_seams_summary`: run `vein_seams` read-only and return rule counts + top bounded
//!    diagnostics (`<= 50`).

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::BufRead;
use std::io::Write;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use octet_standards::project_architecture_policy::ArchitectureCapabilityFamily;
use octet_standards::project_architecture_policy::ArchitectureRole;
use octet_standards::project_architecture_policy::ArchitectureScopeKind;
use octet_standards::project_architecture_policy::CoreCapabilityHandling;
use octet_standards::project_architecture_policy::ProjectArchitecturePolicy;
use octet_standards::project_architecture_policy::parse_project_architecture_policy;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use syn::spanned::Spanned;
use syn::visit::Visit;
use vein_core::algo_equiv::canonicalize_algo_expr;
use vein_core::algo_equiv::lower_item_fn;
use vein_core::nickel_drift::find_nickel_contract_drifts;
use vein_core::nickel_drift::plan_nickel_regex_repair;
use vein_core::semantic_drift::DriftRelation;

/// MCP protocol revision implemented by this server.
const PROTOCOL_VERSION: &str = "2024-11-05";
/// Maximum accepted JSON-RPC request line size in bytes (4 MiB).
const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum file size read by read-only policy/receipt inspection (16 MiB).
const MAX_READ_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum diagnostics returned by `octet_seams_summary`.
const MAX_SEAMS_DIAGNOSTICS: usize = 50;
/// Default strict profile when none is configured in the request, `Cargo.toml`, or `dylint.toml`.
const DEFAULT_PROFILE: &str = "robust";
/// Expected Kamacite domain-types receipt schema.
const KAMACITE_DOMAIN_TYPES_SCHEMA: &str = "kamacite.domain-types-codegen.v1";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const CANONICAL_NICKEL_BASELINE_REPO: &str = "<canonical-baseline>";
const CANONICAL_NICKEL_BASELINE_PATH: &str = "canonical_domain_contracts.ncl";
const CANDIDATE_NICKEL_REPO: &str = "<candidate>";

const CANONICAL_NICKEL_BASELINE_SOURCE: &str = r#"{
  Blake3Hex = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value),
  B3Digest = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^b3:[0-9a-f]{64}$" value),
  GitRevision = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[0-9a-f]{40}$" value),
  StableId = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[a-z0-9][a-z0-9_-]*$" value),
}
"#;

struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

enum LineRead {
    Eof,
    Oversized,
    Line,
}

/// Serve JSON-RPC 2.0 MCP requests from stdin until EOF.
pub(crate) fn run_mcp_stdio() -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock())
}

fn serve(reader: &mut impl BufRead, out: &mut impl Write) -> Result<(), String> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let response = match read_bounded_line(reader, &mut buf)? {
            LineRead::Eof => return Ok(()),
            LineRead::Oversized => {
                eprintln!("cargo-octet mcp: rejected request line over {MAX_LINE_BYTES} bytes");
                Some(encode_json(&error_response(
                    Value::Null,
                    &RpcError::new(
                        INVALID_REQUEST,
                        format!("invalid request: line exceeds {MAX_LINE_BYTES} byte limit"),
                    ),
                )))
            }
            LineRead::Line => match std::str::from_utf8(&buf) {
                Ok(line) => handle_rpc_line(line),
                Err(error) => {
                    eprintln!("cargo-octet mcp: request line is not UTF-8: {error}");
                    Some(encode_json(&error_response(
                        Value::Null,
                        &RpcError::new(PARSE_ERROR, "parse error: request line is not valid UTF-8"),
                    )))
                }
            },
        };
        if let Some(response) = response {
            out.write_all(response.as_bytes())
                .and_then(|()| out.write_all(b"\n"))
                .and_then(|()| out.flush())
                .map_err(|error| format!("write MCP response: {error}"))?;
        }
    }
}

fn read_bounded_line(reader: &mut impl BufRead, out: &mut Vec<u8>) -> Result<LineRead, String> {
    let mut oversized = false;
    let mut saw_any = false;
    loop {
        let available = reader.fill_buf().map_err(|error| format!("read stdin: {error}"))?;
        if available.is_empty() {
            if !saw_any {
                return Ok(LineRead::Eof);
            }
            return Ok(if oversized { LineRead::Oversized } else { LineRead::Line });
        }
        saw_any = true;
        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            if !oversized {
                let chunk = &available[..newline_pos];
                if out.len().saturating_add(chunk.len()) > MAX_LINE_BYTES {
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
            return Ok(if oversized { LineRead::Oversized } else { LineRead::Line });
        }
        let len = available.len();
        if !oversized {
            if out.len().saturating_add(len) > MAX_LINE_BYTES {
                oversized = true;
                out.clear();
            } else {
                out.extend_from_slice(available);
            }
        }
        reader.consume(len);
    }
}

pub(crate) fn handle_rpc_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed: Value = match serde_json::from_str(trimmed) {
        Ok(value) => value,
        Err(error) => {
            return Some(encode_json(&error_response(
                Value::Null,
                &RpcError::new(PARSE_ERROR, format!("parse error: {error}")),
            )));
        }
    };
    let Some(obj) = parsed.as_object() else {
        return Some(encode_json(&error_response(
            Value::Null,
            &RpcError::new(INVALID_REQUEST, "invalid request: expected a single JSON-RPC 2.0 object"),
        )));
    };
    let id = obj.get("id").cloned();
    let is_notification = id.is_none();
    let response_id = id.unwrap_or(Value::Null);

    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(encode_json(&error_response(
            response_id,
            &RpcError::new(INVALID_REQUEST, "invalid request: `jsonrpc` must be \"2.0\""),
        )));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(encode_json(&error_response(
            response_id,
            &RpcError::new(INVALID_REQUEST, "invalid request: missing string `method`"),
        )));
    };

    if is_notification {
        // JSON-RPC 2.0 notifications (e.g. `notifications/initialized`) never receive a response.
        return None;
    }

    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    let outcome = match method {
        "initialize" => Ok(handle_initialize()),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(handle_tools_list()),
        "tools/call" => handle_tools_call(&params),
        _ => Err(RpcError::new(METHOD_NOT_FOUND, format!("method not found: `{method}`"))),
    };

    let response = match outcome {
        Ok(result) => json!({
            "jsonrpc": "2.0",
            "id": response_id,
            "result": result,
        }),
        Err(error) => error_response(response_id, &error),
    };
    Some(encode_json(&response))
}

fn error_response(id: Value, error: &RpcError) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": error.code,
            "message": error.message,
        }
    })
}

fn encode_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| {
        "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32603,\"message\":\"serialization failure\"}}".to_owned()
    })
}

fn handle_initialize() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "cargo-octet",
            "version": env!("CARGO_PKG_VERSION"),
        }
    })
}

fn handle_tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "octet_policy_brief",
                "description": "Inspect [workspace.metadata.octet] in Cargo.toml, dylint.toml, and architecture_policy to return a structured T-0 brief (active profile, deny lints, pure-core crate patterns, and declared architecture layers/rules).",
                "inputSchema": {
                    "type": "object",
                    "required": ["repo_path"],
                    "properties": {
                        "repo_path": {
                            "type": "string",
                            "description": "Path to the target repository or workspace root."
                        },
                        "profile": {
                            "type": "string",
                            "description": "Optional strict profile override (robust, bounded-systems, or deterministic-core)."
                        }
                    }
                }
            },
            {
                "name": "octet_guard_source",
                "description": "Fast (<10ms) in-memory AST check of proposed .rs or .ncl source: flags unwrap/expect/panic/todo, unjustified #[allow(...)], impure std::{fs,net,env,process}/SystemTime::now in pure-core files, raw domain validators/strings, and Nickel weaker-drift.",
                "inputSchema": {
                    "type": "object",
                    "required": ["path", "source"],
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Workspace-relative or virtual file path (e.g. foo-core/src/lib.rs or contracts/id.ncl)."
                        },
                        "source": {
                            "type": "string",
                            "description": "Proposed full source contents to guard."
                        },
                        "pure_core": {
                            "type": "boolean",
                            "description": "Optional override forcing pure-core checks on or off (auto-detected from path when omitted)."
                        },
                        "kamacite_receipt_path": {
                            "type": "string",
                            "description": "Optional path to a Kamacite domain-types-codegen.v1 receipt JSON registering domain newtypes."
                        }
                    }
                }
            },
            {
                "name": "octet_check_import",
                "description": "Check whether adding target_import (a Rust use path like std::fs or another workspace crate like foo-cli) from source_crate violates FCIS pure-core rules or architecture_policy layer rules before editing Cargo.toml or .rs files.",
                "inputSchema": {
                    "type": "object",
                    "required": ["repo_path", "source_crate", "target_import"],
                    "properties": {
                        "repo_path": {
                            "type": "string",
                            "description": "Path to the target repository or workspace root."
                        },
                        "source_crate": {
                            "type": "string",
                            "description": "Crate name where the import is being added (e.g. foo-core)."
                        },
                        "target_import": {
                            "type": "string",
                            "description": "Rust use path or dependency crate name (e.g. std::fs or foo-cli)."
                        }
                    }
                }
            },
            {
                "name": "octet_seams_summary",
                "description": "Run cargo octet seams read-only on a repository and return rule counts plus top bounded diagnostics (<= 50).",
                "inputSchema": {
                    "type": "object",
                    "required": ["repo_path"],
                    "properties": {
                        "repo_path": {
                            "type": "string",
                            "description": "Path to the target repository."
                        },
                        "diff_base": {
                            "type": "string",
                            "description": "Optional git revision to scope findings to changed lines."
                        },
                        "changed_only": {
                            "type": "boolean",
                            "description": "Read and parse only files changed since diff_base."
                        },
                        "ban_raw_domain_strings": {
                            "type": "boolean",
                            "description": "Flag public struct fields/params using raw strings for registered domain types."
                        },
                        "ban_raw_domain_validators": {
                            "type": "boolean",
                            "description": "Flag ad-hoc &str -> bool functions duplicating canonical domain validators."
                        },
                        "nickel_drift": {
                            "type": "boolean",
                            "description": "Enable Nickel-vs-Nickel anchored regex contract drift detection."
                        },
                        "kamacite_receipt_path": {
                            "type": "string",
                            "description": "Optional Kamacite domain-types-codegen.v1 receipt JSON path."
                        },
                        "fleet_index_path": {
                            "type": "string",
                            "description": "Optional pre-built vein fleet leaf-crate index JSON path."
                        }
                    }
                }
            }
        ]
    })
}

fn handle_tools_call(params: &Value) -> Result<Value, RpcError> {
    let Some(obj) = params.as_object() else {
        return Err(RpcError::new(INVALID_PARAMS, "invalid params: expected object"));
    };
    let Some(name) = obj.get("name").and_then(Value::as_str) else {
        return Err(RpcError::new(INVALID_PARAMS, "invalid params: missing string `name`"));
    };
    let args = match obj.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => {
            return Err(RpcError::new(INVALID_PARAMS, "invalid params: `arguments` must be an object"));
        }
    };

    let tool_outcome = match name {
        "octet_policy_brief" => tool_policy_brief(&args)?,
        "octet_guard_source" => tool_guard_source(&args)?,
        "octet_check_import" => tool_check_import(&args)?,
        "octet_seams_summary" => tool_seams_summary(&args)?,
        _ => return Err(RpcError::new(INVALID_PARAMS, format!("unknown tool: `{name}`"))),
    };

    match tool_outcome {
        Ok(payload) => {
            let text = encode_json(&payload);
            Ok(json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": payload,
                "isError": false,
            }))
        }
        Err(message) => Ok(json!({
            "content": [{ "type": "text", "text": message }],
            "isError": true,
        })),
    }
}

fn required_string_arg<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, RpcError> {
    let Some(value) = args.get(key).and_then(Value::as_str) else {
        return Err(RpcError::new(INVALID_PARAMS, format!("missing required string argument `{key}`")));
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(RpcError::new(INVALID_PARAMS, format!("argument `{key}` must not be empty")));
    }
    Ok(trimmed)
}

fn required_raw_string_arg<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, RpcError> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::new(INVALID_PARAMS, format!("missing required string argument `{key}`")))
}

fn optional_string_arg<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, RpcError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        Some(_) => Err(RpcError::new(INVALID_PARAMS, format!("argument `{key}` must be a string"))),
    }
}

fn optional_bool_arg(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, RpcError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(RpcError::new(INVALID_PARAMS, format!("argument `{key}` must be a boolean"))),
    }
}

fn read_bounded_utf8(path: &Path, label: &str) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|error| format!("stat {label} `{}`: {error}", path.display()))?;
    if meta.len() > MAX_READ_BYTES {
        return Err(format!("{label} `{}` exceeds {MAX_READ_BYTES} byte limit ({} bytes)", path.display(), meta.len()));
    }
    fs::read_to_string(path).map_err(|error| format!("read {label} `{}`: {error}", path.display()))
}

// ---------------------------------------------------------------------------
// Tool 1: octet_policy_brief
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ParsedCargoMetadata {
    default_scope: Vec<String>,
    cargo_check_args: Vec<String>,
    profile: Option<String>,
    architecture_policy_path: Option<String>,
    workspace_members: Vec<String>,
    package_name: Option<String>,
}

#[derive(Debug, Default)]
struct ParsedDylintConfig {
    present: bool,
    profile: Option<String>,
    core_source_scopes: Vec<String>,
    extra_deny_lints: Vec<String>,
}

#[derive(Debug)]
struct LoadedPolicyInfo {
    source_path: String,
    policy: Option<ProjectArchitecturePolicy>,
    warning: Option<String>,
}

fn tool_policy_brief(args: &Map<String, Value>) -> Result<Result<Value, String>, RpcError> {
    let repo_path_str = required_string_arg(args, "repo_path")?;
    let requested_profile = optional_string_arg(args, "profile")?;

    let repo_path = PathBuf::from(repo_path_str);
    if !repo_path.is_dir() {
        return Ok(Err(format!("repository path `{}` is not an existing directory", repo_path.display())));
    }

    let cargo_meta = match parse_repo_cargo_toml(&repo_path) {
        Ok(meta) => meta,
        Err(error) => return Ok(Err(error)),
    };
    let dylint_cfg = match parse_repo_dylint_toml(&repo_path) {
        Ok(cfg) => cfg,
        Err(error) => return Ok(Err(error)),
    };

    let (active_profile_id, profile_source) = if let Some(profile) = requested_profile {
        (profile.to_owned(), "request")
    } else if let Some(profile) = cargo_meta.profile.clone() {
        (profile, "cargo_toml")
    } else if let Some(profile) = dylint_cfg.profile.clone() {
        (profile, "dylint_toml")
    } else {
        (DEFAULT_PROFILE.to_owned(), "default")
    };

    let strict = match octet_lint_metadata::strict_profile::strict_profile(&active_profile_id) {
        Ok(profile) => profile,
        Err(error) => return Ok(Err(error)),
    };

    let mut deny_lints: BTreeSet<String> = strict.required_lints.iter().cloned().collect();
    for lint in &dylint_cfg.extra_deny_lints {
        deny_lints.insert(lint.clone());
    }

    let policy_info = load_repo_architecture_policy(&repo_path, cargo_meta.architecture_policy_path.as_deref());

    let mut pure_core_patterns: BTreeSet<String> = BTreeSet::new();
    pure_core_patterns.insert("*-core".to_owned());
    for scope in &dylint_cfg.core_source_scopes {
        pure_core_patterns.insert(scope.clone());
    }
    for member in &cargo_meta.workspace_members {
        if looks_like_core_name(member) {
            pure_core_patterns.insert(member.clone());
        }
    }
    if let Some(pkg) = &cargo_meta.package_name
        && looks_like_core_name(pkg)
    {
        pure_core_patterns.insert(pkg.clone());
    }

    let arch_json = match &policy_info {
        Some(info) => {
            if let Some(policy) = &info.policy {
                for assignment in &policy.roles {
                    if assignment.role == ArchitectureRole::DomainCore {
                        pure_core_patterns.insert(assignment.scope.clone());
                    }
                }
                Some(summarize_architecture_policy(&info.source_path, policy))
            } else {
                Some(json!({
                    "source_path": info.source_path,
                    "status": "source_only",
                    "warning": info.warning,
                }))
            }
        }
        None => None,
    };

    Ok(Ok(json!({
        "schema": "octet.mcp.policy-brief.v1",
        "repo_path": repo_path.display().to_string(),
        "active_profile": strict.profile_id,
        "profile_source": profile_source,
        "profile_summary": strict.summary,
        "effect_families": strict.effect_families,
        "requires_core_scopes": strict.requires_core_scopes,
        "minimum_function_address_mode": strict.minimum_function_address_mode,
        "configured_deny_lints": deny_lints.into_iter().collect::<Vec<_>>(),
        "pure_core_patterns": pure_core_patterns.into_iter().collect::<Vec<_>>(),
        "default_scope": cargo_meta.default_scope,
        "cargo_check_args": cargo_meta.cargo_check_args,
        "dylint_toml_present": dylint_cfg.present,
        "dylint_toml_core_scopes": dylint_cfg.core_source_scopes,
        "architecture_policy": arch_json,
    })))
}

fn summarize_architecture_policy(source_path: &str, policy: &ProjectArchitecturePolicy) -> Value {
    let roles: Vec<Value> = policy
        .roles
        .iter()
        .map(|entry| {
            json!({
                "scope_kind": entry.scope_kind,
                "scope": entry.scope,
                "role": entry.role,
            })
        })
        .collect();
    let dependency_rules: Vec<Value> = policy
        .dependency_rules
        .iter()
        .map(|rule| {
            json!({
                "caller_role": rule.caller_role,
                "allowed_callee_roles": rule.allowed_callee_roles,
                "edge_kinds": rule.edge_kinds,
            })
        })
        .collect();
    let capability_classifications: Vec<Value> = policy
        .capability_classifications
        .iter()
        .map(|cap| {
            json!({
                "family": cap.family,
                "core_handling": cap.core_handling,
                "executor_role": cap.executor_role,
            })
        })
        .collect();
    json!({
        "source_path": source_path,
        "status": "loaded",
        "project_id": policy.project_id,
        "mode": policy.mode,
        "roles": roles,
        "dependency_rules": dependency_rules,
        "capability_classifications": capability_classifications,
    })
}

fn parse_repo_cargo_toml(repo_path: &Path) -> Result<ParsedCargoMetadata, String> {
    let manifest_path = repo_path.join("Cargo.toml");
    if !manifest_path.is_file() {
        return Ok(ParsedCargoMetadata::default());
    }
    let text = read_bounded_utf8(&manifest_path, "Cargo.toml")?;
    let doc: toml::Table = text.parse().map_err(|error| format!("parse {}: {error}", manifest_path.display()))?;

    let mut out = ParsedCargoMetadata::default();
    if let Some(pkg_name) = doc
        .get("package")
        .and_then(toml::Value::as_table)
        .and_then(|pkg| pkg.get("name"))
        .and_then(toml::Value::as_str)
    {
        out.package_name = Some(pkg_name.to_owned());
    }
    if let Some(members) = doc
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|ws| ws.get("members"))
        .and_then(toml::Value::as_array)
    {
        for member in members {
            if let Some(s) = member.as_str() {
                out.workspace_members.push(s.to_owned());
            }
        }
    }

    let octet_table = extract_octet_metadata_table(&doc);
    if let Some(table) = octet_table {
        out.default_scope = extract_string_array(table, "default_scope");
        out.cargo_check_args = extract_string_array(table, "cargo_check_args");
        out.profile = table.get("profile").and_then(toml::Value::as_str).map(ToOwned::to_owned);
        out.architecture_policy_path =
            table.get("architecture_policy").and_then(toml::Value::as_str).map(ToOwned::to_owned);
    }
    Ok(out)
}

fn extract_octet_metadata_table(doc: &toml::Table) -> Option<&toml::Table> {
    for root_key in ["workspace", "package"] {
        if let Some(meta) = doc
            .get(root_key)
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get("metadata"))
            .and_then(toml::Value::as_table)
        {
            for key in ["octet", "slotcar", "tigerstyle"] {
                if let Some(table) = meta.get(key).and_then(toml::Value::as_table) {
                    return Some(table);
                }
            }
        }
    }
    None
}

fn parse_repo_dylint_toml(repo_path: &Path) -> Result<ParsedDylintConfig, String> {
    let config_path = repo_path.join("dylint.toml");
    if !config_path.is_file() {
        return Ok(ParsedDylintConfig::default());
    }
    let text = read_bounded_utf8(&config_path, "dylint.toml")?;
    let doc: toml::Table = text.parse().map_err(|error| format!("parse {}: {error}", config_path.display()))?;

    let mut out = ParsedDylintConfig {
        present: true,
        ..ParsedDylintConfig::default()
    };

    let mut deny_set = BTreeSet::new();
    for section in ["octet", "slotcar", "tigerstyle"] {
        if let Some(table) = doc.get(section).and_then(toml::Value::as_table) {
            if out.profile.is_none() {
                out.profile = table.get("profile").and_then(toml::Value::as_str).map(ToOwned::to_owned);
            }
            if out.core_source_scopes.is_empty() {
                out.core_source_scopes = extract_string_array(table, "core_source_scopes");
            }
            for key in ["deny", "deny_lints", "required_lints"] {
                for lint in extract_string_array(table, key) {
                    deny_set.insert(lint);
                }
            }
            if let Some(lints_table) = table.get("lints").and_then(toml::Value::as_table) {
                for (lint_name, level) in lints_table {
                    if level.as_str() == Some("deny") {
                        deny_set.insert(lint_name.clone());
                    }
                }
            }
        }
    }
    // Also inspect top-level lint sections that explicitly configure `level = "deny"`.
    for (key, value) in &doc {
        if matches!(key.as_str(), "octet" | "slotcar" | "tigerstyle") {
            continue;
        }
        if let Some(table) = value.as_table()
            && table.get("level").and_then(toml::Value::as_str) == Some("deny")
        {
            deny_set.insert(key.clone());
        }
    }
    out.extra_deny_lints = deny_set.into_iter().collect();
    Ok(out)
}

fn extract_string_array(table: &toml::Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map(|items| items.iter().filter_map(|item| item.as_str().map(ToOwned::to_owned)).collect())
        .unwrap_or_default()
}

fn load_repo_architecture_policy(repo_path: &Path, configured_rel: Option<&str>) -> Option<LoadedPolicyInfo> {
    // First try full validated activation via crate::config::load when available.
    if let Ok(ws_cfg) = crate::config::load(repo_path)
        && let Some(selected) = ws_cfg.architecture_policy
    {
        return Some(LoadedPolicyInfo {
            source_path: selected.source_path.display().to_string(),
            policy: Some(selected.policy),
            warning: None,
        });
    }

    let raw_rel = configured_rel?;
    let rel_path = match safe_workspace_relative_path(raw_rel) {
        Ok(p) => p,
        Err(error) => {
            return Some(LoadedPolicyInfo {
                source_path: raw_rel.to_owned(),
                policy: None,
                warning: Some(error),
            });
        }
    };

    let candidate_json = if rel_path.extension().and_then(|e| e.to_str()) == Some("json") {
        repo_path.join(&rel_path)
    } else {
        repo_path.join(rel_path.with_extension("json"))
    };

    if candidate_json.is_file() {
        match fs::read(&candidate_json) {
            Ok(bytes) if (bytes.len() as u64) <= MAX_READ_BYTES => match parse_project_architecture_policy(&bytes) {
                Ok(policy) => {
                    return Some(LoadedPolicyInfo {
                        source_path: raw_rel.to_owned(),
                        policy: Some(policy),
                        warning: None,
                    });
                }
                Err(diagnostics) => {
                    let msg = diagnostics
                        .iter()
                        .map(|d| format!("{}:{}: {}", d.code, d.field, d.message))
                        .collect::<Vec<_>>()
                        .join("; ");
                    return Some(LoadedPolicyInfo {
                        source_path: raw_rel.to_owned(),
                        policy: None,
                        warning: Some(format!("invalid architecture policy JSON: {msg}")),
                    });
                }
            },
            Ok(_) => {
                return Some(LoadedPolicyInfo {
                    source_path: raw_rel.to_owned(),
                    policy: None,
                    warning: Some("architecture policy JSON exceeds byte limit".to_owned()),
                });
            }
            Err(error) => {
                return Some(LoadedPolicyInfo {
                    source_path: raw_rel.to_owned(),
                    policy: None,
                    warning: Some(format!("read architecture policy JSON: {error}")),
                });
            }
        }
    }

    Some(LoadedPolicyInfo {
        source_path: raw_rel.to_owned(),
        policy: None,
        warning: Some(format!(
            "architecture policy `{raw_rel}` configured, but companion JSON `{}` was not found",
            candidate_json.display()
        )),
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

// ---------------------------------------------------------------------------
// Tool 2: octet_guard_source
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct GuardFinding {
    rule_id: &'static str,
    severity: &'static str,
    line: usize,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    suggestion: Option<String>,
}

struct BuiltinDomainValidatorSpec {
    canonical_symbol: &'static str,
    newtype_name: &'static str,
    canonical_import: &'static str,
    aliases: &'static [&'static str],
    canonical_source: &'static str,
}

const BUILTIN_VALIDATORS: &[BuiltinDomainValidatorSpec] = &[
    BuiltinDomainValidatorSpec {
        canonical_symbol: "is_blake3_hex",
        newtype_name: "Blake3Hex",
        canonical_import: "content_identity_core::Blake3Hex",
        aliases: &[
            "is_blake3_hex",
            "valid_blake3_hex",
            "is_valid_blake3_hex",
            "check_blake3_hex",
        ],
        canonical_source: "pub fn is_blake3_hex(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }",
    },
    BuiltinDomainValidatorSpec {
        canonical_symbol: "is_b3_digest",
        newtype_name: "B3Digest",
        canonical_import: "content_identity_core::B3Digest",
        aliases: &[
            "is_b3_digest",
            "valid_b3_digest",
            "is_valid_b3_digest",
            "is_prefixed_blake3",
        ],
        canonical_source: "pub fn is_b3_digest(s: &str) -> bool { s.strip_prefix(\"b3:\").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())) }",
    },
    BuiltinDomainValidatorSpec {
        canonical_symbol: "is_git_revision",
        newtype_name: "GitRevision",
        canonical_import: "content_identity_core::GitRevision",
        aliases: &[
            "is_git_revision",
            "valid_git_revision",
            "is_valid_git_revision",
            "is_git_sha",
            "is_git_oid",
        ],
        canonical_source: "pub fn is_git_revision(s: &str) -> bool { s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }",
    },
    BuiltinDomainValidatorSpec {
        canonical_symbol: "is_stable_id",
        newtype_name: "StableId",
        canonical_import: "content_identity_core::StableId",
        aliases: &["is_stable_id", "valid_stable_id", "is_valid_stable_id"],
        canonical_source: "pub fn is_stable_id(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_') }",
    },
];

struct DomainTypeRule {
    newtype_name: String,
    qualified_type: String,
    field_names: BTreeSet<String>,
}

fn builtin_domain_type_rules() -> Vec<DomainTypeRule> {
    let specs: &[(&str, &str, &[&str])] = &[
        ("Blake3Hex", "content_identity_core::Blake3Hex", &[
            "blake3_hex",
            "blake3",
            "content_hash",
            "digest_hex",
            "sha_hex",
        ]),
        ("B3Digest", "content_identity_core::B3Digest", &["b3_digest", "prefixed_blake3"]),
        ("GitRevision", "content_identity_core::GitRevision", &[
            "git_revision",
            "git_sha",
            "commit_sha",
            "git_oid",
        ]),
        ("StableId", "content_identity_core::StableId", &["stable_id"]),
    ];
    specs
        .iter()
        .map(|(newtype_name, qualified_type, fields)| DomainTypeRule {
            newtype_name: (*newtype_name).to_owned(),
            qualified_type: (*qualified_type).to_owned(),
            field_names: fields.iter().map(|f| (*f).to_owned()).collect(),
        })
        .collect()
}

#[derive(Deserialize)]
struct KamaciteReceiptEnvelope {
    passed: Option<bool>,
    receipt: Option<KamaciteDomainTypesReceipt>,
}

#[derive(Deserialize)]
struct KamaciteDomainTypesReceipt {
    schema_version: String,
    crate_name: Option<String>,
    #[serde(default)]
    contracts: Vec<KamaciteContractEntry>,
}

#[derive(Deserialize)]
struct KamaciteContractEntry {
    type_name: String,
    #[serde(default)]
    binding_name: String,
}

fn load_kamacite_domain_rules(path: &Path) -> Result<Vec<DomainTypeRule>, String> {
    let text = read_bounded_utf8(path, "Kamacite receipt")?;
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("parse Kamacite receipt `{}`: {error}", path.display()))?;
    let receipt: KamaciteDomainTypesReceipt = if value.get("receipt").is_some() {
        let env: KamaciteReceiptEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("parse Kamacite receipt envelope `{}`: {error}", path.display()))?;
        if env.passed == Some(false) {
            return Err(format!("Kamacite receipt `{}` reports `passed: false`", path.display()));
        }
        env.receipt
            .ok_or_else(|| format!("Kamacite receipt `{}` has null `receipt` payload", path.display()))?
    } else {
        serde_json::from_value(value)
            .map_err(|error| format!("parse Kamacite receipt `{}`: {error}", path.display()))?
    };
    if receipt.schema_version != KAMACITE_DOMAIN_TYPES_SCHEMA {
        return Err(format!(
            "unsupported Kamacite receipt schema_version `{}`; expected `{KAMACITE_DOMAIN_TYPES_SCHEMA}`",
            receipt.schema_version
        ));
    }
    let canonical_crate = receipt
        .crate_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("domain_types")
        .replace('-', "_");
    let mut rules = Vec::with_capacity(receipt.contracts.len());
    for contract in receipt.contracts {
        let type_name = contract.type_name.trim().to_owned();
        if type_name.is_empty() {
            continue;
        }
        let mut field_names = BTreeSet::new();
        let from_type = camel_to_snake_case(&type_name);
        if !from_type.is_empty() {
            field_names.insert(from_type);
        }
        let binding = contract.binding_name.trim();
        if !binding.is_empty() {
            let stripped =
                binding.strip_suffix("Contract").or_else(|| binding.strip_suffix("_contract")).unwrap_or(binding);
            let from_binding = camel_to_snake_case(stripped);
            if !from_binding.is_empty() {
                field_names.insert(from_binding);
            }
        }
        rules.push(DomainTypeRule {
            qualified_type: format!("{canonical_crate}::{type_name}"),
            newtype_name: type_name,
            field_names,
        });
    }
    Ok(rules)
}

fn camel_to_snake_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    let mut prev_lower_or_digit = false;
    for ch in input.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower_or_digit && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else if ch == '-' || ch == '_' {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            prev_lower_or_digit = false;
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        }
    }
    out
}

fn tool_guard_source(args: &Map<String, Value>) -> Result<Result<Value, String>, RpcError> {
    let start = Instant::now();
    let path = required_string_arg(args, "path")?;
    let source = required_raw_string_arg(args, "source")?;
    let pure_core_override = optional_bool_arg(args, "pure_core")?;
    let kamacite_receipt_path = optional_string_arg(args, "kamacite_receipt_path")?;

    let effective_pure_core = pure_core_override.unwrap_or_else(|| path_looks_like_pure_core(path));
    let mut domain_rules = builtin_domain_type_rules();
    if let Some(receipt_path) = kamacite_receipt_path {
        match load_kamacite_domain_rules(Path::new(receipt_path)) {
            Ok(extra) => domain_rules.extend(extra),
            Err(error) => return Ok(Err(error)),
        }
    }

    let (language, mut findings) = if path.ends_with(".rs") {
        ("rust", guard_rust_source(source, effective_pure_core, &domain_rules))
    } else if path.ends_with(".ncl") {
        ("nickel", guard_nickel_source(path, source))
    } else {
        ("unsupported", Vec::new())
    };

    findings.sort_by(|a, b| (a.line, a.rule_id, a.message.as_str()).cmp(&(b.line, b.rule_id, b.message.as_str())));
    let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);

    Ok(Ok(json!({
        "schema": "octet.mcp.guard-source.v1",
        "path": path,
        "language": language,
        "pure_core": effective_pure_core,
        "passed": findings.is_empty(),
        "finding_count": findings.len(),
        "elapsed_ms": elapsed_ms,
        "findings": findings,
    })))
}

fn guard_rust_source(source: &str, pure_core: bool, domain_rules: &[DomainTypeRule]) -> Vec<GuardFinding> {
    let parsed = match syn::parse_file(source) {
        Ok(file) => file,
        Err(error) => {
            return vec![GuardFinding {
                rule_id: "octet.syntax_error",
                severity: "error",
                line: error.span().start().line,
                message: format!("Rust syntax error: {error}"),
                suggestion: None,
            }];
        }
    };

    let validator_hashes = builtin_validator_algo_hashes();
    let mut visitor = RustGuardVisitor {
        pure_core,
        domain_rules,
        validator_hashes: &validator_hashes,
        findings: Vec::new(),
    };
    visitor.check_attrs(&parsed.attrs);
    visitor.visit_file(&parsed);
    visitor.findings
}

fn builtin_validator_algo_hashes() -> BTreeMap<String, &'static BuiltinDomainValidatorSpec> {
    let mut map = BTreeMap::new();
    for spec in BUILTIN_VALIDATORS {
        if let Ok(file) = syn::parse_file(spec.canonical_source)
            && let Some(syn::Item::Fn(item_fn)) = file.items.first()
            && let Some(expr) = lower_item_fn(item_fn)
            && let Some((_, hash)) = canonicalize_algo_expr(&expr)
        {
            map.insert(hash, spec);
        }
    }
    map
}

struct RustGuardVisitor<'a> {
    pure_core: bool,
    domain_rules: &'a [DomainTypeRule],
    validator_hashes: &'a BTreeMap<String, &'static BuiltinDomainValidatorSpec>,
    findings: Vec<GuardFinding>,
}

impl RustGuardVisitor<'_> {
    fn check_attrs(&mut self, attrs: &[syn::Attribute]) {
        for attr in attrs {
            if !attr.path().is_ident("allow") {
                continue;
            }
            let tokens_str = quote::quote!(#attr).to_string();
            let has_reason = tokens_str.contains("reason");
            let is_broad = tokens_str.contains("warnings")
                || tokens_str.contains("clippy :: all")
                || tokens_str.contains("clippy::all");
            if is_broad || !has_reason {
                self.findings.push(GuardFinding {
                    rule_id: "octet.unjustified_allow",
                    severity: "error",
                    line: attr.span().start().line,
                    message: format!("unjustified `#[allow(...)]` attribute: `{tokens_str}`"),
                    suggestion: Some(
                        "fix the underlying lint or replace with a narrow `#[expect(..., reason = \"...\")]`"
                            .to_owned(),
                    ),
                });
            }
        }
    }

    fn check_macro(&mut self, mac: &syn::Macro) {
        let Some(last) = mac.path.segments.last() else {
            return;
        };
        let name = last.ident.to_string();
        let line = mac.path.span().start().line;
        match name.as_str() {
            "panic" | "unimplemented" | "unreachable" => {
                self.findings.push(GuardFinding {
                    rule_id: "octet.no_panic",
                    severity: "error",
                    line,
                    message: format!("panicking macro `{name}!` is forbidden in production code"),
                    suggestion: Some("return a typed `Result<_, _>` error instead of panicking".to_owned()),
                });
            }
            "todo" => {
                self.findings.push(GuardFinding {
                    rule_id: "octet.no_todo",
                    severity: "error",
                    line,
                    message: "unfinished `todo!` macro is forbidden in production code".to_owned(),
                    suggestion: Some("implement the behavior or return an explicit error".to_owned()),
                });
            }
            _ => {}
        }
    }

    fn check_impure_path_segments(&mut self, segments: &[String], line: usize) {
        if !self.pure_core || segments.is_empty() {
            return;
        }
        let joined = segments.join("::");
        if let Some((rule_id, detail)) = classify_impure_std_path(&joined) {
            self.findings.push(GuardFinding {
                rule_id,
                severity: "error",
                line,
                message: format!("impure import/path `{joined}` is forbidden in pure-core code ({detail})"),
                suggestion: Some(
                    "pass data/observations as explicit inputs or return a pure plan to the shell".to_owned(),
                ),
            });
        }
    }

    fn collect_use_tree(&mut self, prefix: &mut Vec<String>, tree: &syn::UseTree, line: usize) {
        match tree {
            syn::UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.check_impure_path_segments(prefix, path.ident.span().start().line);
                self.collect_use_tree(prefix, &path.tree, line);
                prefix.pop();
            }
            syn::UseTree::Name(name) => {
                prefix.push(name.ident.to_string());
                self.check_impure_path_segments(prefix, name.ident.span().start().line);
                prefix.pop();
            }
            syn::UseTree::Rename(rename) => {
                prefix.push(rename.ident.to_string());
                self.check_impure_path_segments(prefix, rename.ident.span().start().line);
                prefix.pop();
            }
            syn::UseTree::Glob(_) => {
                self.check_impure_path_segments(prefix, line);
            }
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.collect_use_tree(prefix, item, line);
                }
            }
        }
    }

    fn check_raw_domain_validator_fn(&mut self, item_fn: &syn::ItemFn) {
        if !is_single_str_to_bool_sig(&item_fn.sig) {
            return;
        }
        let fn_name = item_fn.sig.ident.to_string();
        let lower_name = fn_name.to_ascii_lowercase();
        let line = item_fn.sig.ident.span().start().line;

        if let Some(spec) = BUILTIN_VALIDATORS
            .iter()
            .find(|spec| spec.canonical_symbol == lower_name || spec.aliases.contains(&lower_name.as_str()))
        {
            self.findings.push(GuardFinding {
                rule_id: "octet.seams.raw_domain_validator",
                severity: "error",
                line,
                message: format!(
                    "ad-hoc validator `{fn_name}` re-implements canonical domain validator `{}`",
                    spec.canonical_symbol
                ),
                suggestion: Some(format!(
                    "use validated newtype `{}` (`{}`)",
                    spec.newtype_name, spec.canonical_import
                )),
            });
            return;
        }

        if let Some(expr) = lower_item_fn(item_fn)
            && let Some((_, hash)) = canonicalize_algo_expr(&expr)
            && let Some(spec) = self.validator_hashes.get(&hash)
        {
            self.findings.push(GuardFinding {
                rule_id: "octet.seams.raw_domain_validator",
                severity: "error",
                line,
                message: format!(
                    "ad-hoc validator `{fn_name}` is algorithmically equivalent to canonical `{}`",
                    spec.canonical_symbol
                ),
                suggestion: Some(format!(
                    "use validated newtype `{}` (`{}`)",
                    spec.newtype_name, spec.canonical_import
                )),
            });
        }
    }

    fn check_raw_domain_string_binding(&mut self, ident_name: &str, ty: &syn::Type, line: usize, context: &str) {
        if !is_raw_string_type(ty) {
            return;
        }
        let lower = ident_name.to_ascii_lowercase();
        for rule in self.domain_rules {
            if rule.field_names.contains(&lower) {
                self.findings.push(GuardFinding {
                    rule_id: "octet.seams.raw_domain_string_field",
                    severity: "error",
                    line,
                    message: format!(
                        "{context} `{ident_name}` uses a raw string type instead of domain newtype `{}`",
                        rule.newtype_name
                    ),
                    suggestion: Some(format!("replace raw string type with `{}`", rule.qualified_type)),
                });
                return;
            }
        }
    }
}

impl<'ast> Visit<'ast> for RustGuardVisitor<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if has_cfg_test(&node.attrs) {
            return;
        }
        self.check_attrs(&node.attrs);
        syn::visit::visit_item_mod(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if has_cfg_test(&node.attrs) {
            return;
        }
        self.check_attrs(&node.attrs);
        self.check_raw_domain_validator_fn(node);
        if matches!(node.vis, syn::Visibility::Public(_)) {
            for input in &node.sig.inputs {
                if let syn::FnArg::Typed(pat_type) = input
                    && let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref()
                {
                    self.check_raw_domain_string_binding(
                        &pat_ident.ident.to_string(),
                        &pat_type.ty,
                        pat_ident.ident.span().start().line,
                        "public function parameter",
                    );
                }
            }
        }
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        if has_cfg_test(&node.attrs) {
            return;
        }
        self.check_attrs(&node.attrs);
        if matches!(node.vis, syn::Visibility::Public(_))
            && let syn::Fields::Named(named) = &node.fields
        {
            for field in &named.named {
                if matches!(field.vis, syn::Visibility::Public(_))
                    && let Some(ident) = &field.ident
                {
                    self.check_raw_domain_string_binding(
                        &ident.to_string(),
                        &field.ty,
                        ident.span().start().line,
                        "public struct field",
                    );
                }
            }
        }
        syn::visit::visit_item_struct(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if has_cfg_test(&node.attrs) {
            return;
        }
        self.check_attrs(&node.attrs);
        syn::visit::visit_item_impl(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if has_cfg_test(&node.attrs) {
            return;
        }
        self.check_attrs(&node.attrs);
        let mut prefix = Vec::new();
        self.collect_use_tree(&mut prefix, &node.tree, node.use_token.span.start().line);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let method = node.method.to_string();
        if matches!(method.as_str(), "unwrap" | "expect") {
            self.findings.push(GuardFinding {
                rule_id: "octet.no_unwrap",
                severity: "error",
                line: node.method.span().start().line,
                message: format!("`.{method}()` is forbidden in production code"),
                suggestion: Some("propagate errors with `?` or handle the `None`/`Err` branch explicitly".to_owned()),
            });
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        let segments: Vec<String> = node.path.segments.iter().map(|s| s.ident.to_string()).collect();
        self.check_impure_path_segments(&segments, node.path.span().start().line);
        syn::visit::visit_expr_path(self, node);
    }

    fn visit_expr_macro(&mut self, node: &'ast syn::ExprMacro) {
        self.check_macro(&node.mac);
        syn::visit::visit_expr_macro(self, node);
    }

    fn visit_stmt_macro(&mut self, node: &'ast syn::StmtMacro) {
        self.check_macro(&node.mac);
        syn::visit::visit_stmt_macro(self, node);
    }
}

fn has_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if attr.path().is_ident("test") {
            return true;
        }
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let tokens = quote::quote!(#attr).to_string();
        tokens.contains("test")
    })
}

fn is_single_str_to_bool_sig(sig: &syn::Signature) -> bool {
    if sig.inputs.len() != 1 {
        return false;
    }
    let Some(syn::FnArg::Typed(pat_type)) = sig.inputs.first() else {
        return false;
    };
    let is_str_ref = matches!(
        pat_type.ty.as_ref(),
        syn::Type::Reference(r) if matches!(r.elem.as_ref(), syn::Type::Path(p) if p.path.is_ident("str"))
    );
    if !is_str_ref {
        return false;
    }
    matches!(
        &sig.output,
        syn::ReturnType::Type(_, ty) if matches!(ty.as_ref(), syn::Type::Path(p) if p.path.is_ident("bool"))
    )
}

fn is_raw_string_type(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Reference(r) => matches!(r.elem.as_ref(), syn::Type::Path(p) if p.path.is_ident("str")),
        syn::Type::Path(p) => {
            let Some(last) = p.path.segments.last() else {
                return false;
            };
            let ident = last.ident.to_string();
            if ident == "String" && matches!(last.arguments, syn::PathArguments::None) {
                return true;
            }
            if matches!(ident.as_str(), "Option" | "Vec" | "Box" | "Arc" | "Rc" | "Cow")
                && let syn::PathArguments::AngleBracketed(ab) = &last.arguments
            {
                return ab.args.iter().any(|arg| match arg {
                    syn::GenericArgument::Type(inner) => {
                        if matches!(inner, syn::Type::Path(ip) if ip.path.is_ident("str")) {
                            true
                        } else {
                            is_raw_string_type(inner)
                        }
                    }
                    _ => false,
                });
            }
            false
        }
        _ => false,
    }
}

fn guard_nickel_source(path: &str, source: &str) -> Vec<GuardFinding> {
    let corpus = vec![
        (
            CANONICAL_NICKEL_BASELINE_REPO.to_owned(),
            CANONICAL_NICKEL_BASELINE_PATH.to_owned(),
            CANONICAL_NICKEL_BASELINE_SOURCE.to_owned(),
        ),
        (CANDIDATE_NICKEL_REPO.to_owned(), path.to_owned(), source.to_owned()),
    ];
    let report = find_nickel_contract_drifts(&corpus);
    let mut findings = Vec::new();
    for finding in report.findings {
        if finding.drift_repo != CANDIDATE_NICKEL_REPO {
            continue;
        }
        let relation = match finding.relation {
            DriftRelation::StrictlyWeaker => "strictly-weaker",
            DriftRelation::StrictlyStronger => "strictly-stronger",
            DriftRelation::Incomparable => "incomparable",
            DriftRelation::ProvenEquivalent => "proven-equivalent",
        };
        let suggestion =
            plan_nickel_regex_repair(source, &finding.drift_symbol, finding.drift_line, &finding.canonical_regex)
                .map_or_else(
                    || format!("tighten `{}` regex to `{}`", finding.drift_symbol, finding.canonical_regex),
                    |repair| {
                        format!(
                            "tighten `{}` regex to {} (canonical `{}`)",
                            finding.drift_symbol, repair.replacement, finding.canonical_symbol
                        )
                    },
                );
        findings.push(GuardFinding {
            rule_id: "vein/nickel-drift",
            severity: "error",
            line: finding.drift_line.max(1),
            message: format!(
                "Nickel contract `{}` ({}) is {relation} compared to canonical `{}` ({}); witness: `{}`",
                finding.drift_symbol,
                finding.drift_regex,
                finding.canonical_symbol,
                finding.canonical_regex,
                finding.witness
            ),
            suggestion: Some(suggestion),
        });
    }
    findings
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

fn path_looks_like_pure_core(path: &str) -> bool {
    for part in path.split(['/', '\\']) {
        if looks_like_core_name(part) {
            return true;
        }
    }
    false
}

fn looks_like_core_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let leaf = lower.rsplit('/').next().unwrap_or(lower.as_str());
    leaf == "core" || leaf.ends_with("-core") || leaf.ends_with("_core")
}

// ---------------------------------------------------------------------------
// Tool 3: octet_check_import
// ---------------------------------------------------------------------------

fn tool_check_import(args: &Map<String, Value>) -> Result<Result<Value, String>, RpcError> {
    let repo_path_str = required_string_arg(args, "repo_path")?;
    let source_crate = required_string_arg(args, "source_crate")?;
    let target_import = required_string_arg(args, "target_import")?;

    let repo_path = PathBuf::from(repo_path_str);
    if !repo_path.is_dir() {
        return Ok(Err(format!("repository path `{}` is not an existing directory", repo_path.display())));
    }

    let cargo_meta = match parse_repo_cargo_toml(&repo_path) {
        Ok(meta) => meta,
        Err(error) => return Ok(Err(error)),
    };
    let dylint_cfg = match parse_repo_dylint_toml(&repo_path) {
        Ok(cfg) => cfg,
        Err(error) => return Ok(Err(error)),
    };
    let policy_info = load_repo_architecture_policy(&repo_path, cargo_meta.architecture_policy_path.as_deref());
    let policy = policy_info.as_ref().and_then(|info| info.policy.as_ref());

    let source_norm = normalize_crate_name(source_crate);
    let target_clean = target_import.trim().trim_start_matches("::");
    let target_root = target_clean.split("::").next().unwrap_or(target_clean);
    let target_root_norm = normalize_crate_name(target_root);

    let source_role = policy.and_then(|p| find_package_role(p, &source_norm));
    let target_role = policy.and_then(|p| find_package_role(p, &target_root_norm));

    let source_is_pure_core = source_role == Some(ArchitectureRole::DomainCore)
        || looks_like_core_name(source_crate)
        || dylint_cfg
            .core_source_scopes
            .iter()
            .any(|scope| scope.split('/').any(|seg| normalize_crate_name(seg) == source_norm));

    // 1. Check declared architecture_policy dependency rules between workspace crates.
    if let (Some(policy), Some(caller_role), Some(callee_role)) = (policy, source_role, target_role)
        && let Some(rule) = policy.dependency_rules.iter().find(|r| r.caller_role == caller_role)
        && !rule.allowed_callee_roles.contains(&callee_role)
    {
        return Ok(Ok(CheckImportDecision {
            repo_path: &repo_path,
            source_crate,
            target_import,
            source_role,
            target_role,
            allowed: false,
            rule_id: Some("octet.architecture.forbidden_layer_dependency"),
            reason: format!(
                "crate `{source_crate}` ({caller_role:?}) cannot depend on `{target_root}` ({callee_role:?}); allowed callee roles: {:?}",
                rule.allowed_callee_roles
            ),
            suggestion: Some("invert the dependency via a domain trait/port or move shared pure types into a domain-core crate"),
        }
        .into_json()));
    }

    // 2. Check declared architecture_policy external provider classifications.
    if let (Some(policy), Some(caller_role)) = (policy, source_role)
        && let Some(provider) = policy
            .provider_classifications
            .iter()
            .find(|prov| normalize_crate_name(&prov.package) == target_root_norm)
        && !provider.permitted_caller_roles.contains(&caller_role)
    {
        return Ok(Ok(CheckImportDecision {
            repo_path: &repo_path,
            source_crate,
            target_import,
            source_role,
            target_role,
            allowed: false,
            rule_id: Some("octet.architecture.forbidden_provider_dependency"),
            reason: format!(
                "external provider `{}` ({:?}) is not permitted for role `{caller_role:?}` (permitted: {:?})",
                provider.package, provider.kind, provider.permitted_caller_roles
            ),
            suggestion: Some("confine this provider behind an adapter or composition root"),
        }
        .into_json()));
    }

    // 3. Check pure-core capability / stdlib effect restrictions.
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
                return Ok(Ok(CheckImportDecision {
                    repo_path: &repo_path,
                    source_crate,
                    target_import,
                    source_role,
                    target_role,
                    allowed: false,
                    rule_id: Some(rule_id),
                    reason: format!(
                        "`{target_import}` ({detail}) is disallowed in pure-core crate `{source_crate}`: capability `{family:?}` {handling_desc}"
                    ),
                    suggestion: Some("pass observations as values or emit an effect plan for the imperative shell"),
                }
                .into_json()));
            }
            return Ok(Ok(CheckImportDecision {
                repo_path: &repo_path,
                source_crate,
                target_import,
                source_role,
                target_role,
                allowed: false,
                rule_id: Some(rule_id),
                reason: format!("`{target_import}` ({detail}) violates FCIS pure-core rules in `{source_crate}`"),
                suggestion: Some("keep I/O, environment, process, and clock access in the imperative shell"),
            }
            .into_json()));
        }

        if is_impure_runtime_crate(&target_root_norm) {
            return Ok(Ok(CheckImportDecision {
                repo_path: &repo_path,
                source_crate,
                target_import,
                source_role,
                target_role,
                allowed: false,
                rule_id: Some("octet.fcis.impure_crate_in_core"),
                reason: format!(
                    "impure runtime/I/O crate `{target_root}` is forbidden in pure-core crate `{source_crate}`"
                ),
                suggestion: Some("depend on pure value crates only in core; move runtime adapters to the shell"),
            }
            .into_json()));
        }

        if target_root_norm != source_norm && looks_like_shell_or_adapter_crate(&target_root_norm) {
            return Ok(Ok(CheckImportDecision {
                repo_path: &repo_path,
                source_crate,
                target_import,
                source_role,
                target_role,
                allowed: false,
                rule_id: Some("octet.fcis.core_depends_on_shell"),
                reason: format!(
                    "pure-core crate `{source_crate}` must not depend on shell/adapter crate `{target_root}`"
                ),
                suggestion: Some("dependencies must point inward from shell/CLI crates to core crates, never outward"),
            }
            .into_json()));
        }
    }

    Ok(Ok(CheckImportDecision {
        repo_path: &repo_path,
        source_crate,
        target_import,
        source_role,
        target_role,
        allowed: true,
        rule_id: None,
        reason: format!("import `{target_import}` is allowed in `{source_crate}`"),
        suggestion: None,
    }
    .into_json()))
}

struct CheckImportDecision<'a> {
    repo_path: &'a Path,
    source_crate: &'a str,
    target_import: &'a str,
    source_role: Option<ArchitectureRole>,
    target_role: Option<ArchitectureRole>,
    allowed: bool,
    rule_id: Option<&'a str>,
    reason: String,
    suggestion: Option<&'a str>,
}

impl CheckImportDecision<'_> {
    fn into_json(self) -> Value {
        json!({
            "schema": "octet.mcp.check-import.v1",
            "repo_path": self.repo_path.display().to_string(),
            "source_crate": self.source_crate,
            "target_import": self.target_import,
            "source_role": self.source_role,
            "target_role": self.target_role,
            "allowed": self.allowed,
            "rule_id": self.rule_id,
            "reason": self.reason,
            "suggestion": self.suggestion,
        })
    }
}

fn normalize_crate_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('-', "_")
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

// ---------------------------------------------------------------------------
// Tool 4: octet_seams_summary
// ---------------------------------------------------------------------------

fn tool_seams_summary(args: &Map<String, Value>) -> Result<Result<Value, String>, RpcError> {
    let repo_path_str = required_string_arg(args, "repo_path")?;
    let diff_base = optional_string_arg(args, "diff_base")?;
    let changed_only = optional_bool_arg(args, "changed_only")?.unwrap_or(false);
    let ban_raw_domain_strings = optional_bool_arg(args, "ban_raw_domain_strings")?.unwrap_or(false);
    let ban_raw_domain_validators = optional_bool_arg(args, "ban_raw_domain_validators")?.unwrap_or(false);
    let nickel_drift = optional_bool_arg(args, "nickel_drift")?.unwrap_or(false);
    let kamacite_receipt_path = optional_string_arg(args, "kamacite_receipt_path")?;
    let fleet_index_path = optional_string_arg(args, "fleet_index_path")?;

    let repo_path = PathBuf::from(repo_path_str);
    if !repo_path.is_dir() {
        return Ok(Err(format!("repository path `{}` is not an existing directory", repo_path.display())));
    }
    if changed_only && diff_base.is_none() {
        return Ok(Err("`changed_only: true` requires `diff_base`".to_owned()));
    }

    let exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => return Ok(Err(format!("resolve current executable for seams summary: {error}"))),
    };

    let mut cmd = Command::new(&exe);
    cmd.arg("seams").arg("--output-format").arg("json").arg("--no-cache");
    if let Some(base) = diff_base {
        cmd.arg("--diff-base").arg(base);
    }
    if changed_only {
        cmd.arg("--changed-only");
    }
    if ban_raw_domain_strings {
        cmd.arg("--ban-raw-domain-strings");
    }
    if ban_raw_domain_validators {
        cmd.arg("--ban-raw-domain-validators");
    }
    if nickel_drift {
        cmd.arg("--nickel-drift");
    }
    if let Some(receipt) = kamacite_receipt_path {
        cmd.arg("--kamacite-receipt").arg(receipt);
    }
    if let Some(fleet) = fleet_index_path {
        cmd.arg("--fleet-index").arg(fleet);
    }
    cmd.arg(&repo_path);

    let output = match cmd.output() {
        Ok(output) => output,
        Err(error) => return Ok(Err(format!("invoke `cargo-octet seams`: {error}"))),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Ok(Err(format!("`cargo-octet seams` failed (status {}): {stderr}", output.status)));
    }

    let report: Value = match serde_json::from_slice(&output.stdout) {
        Ok(value) => value,
        Err(error) => return Ok(Err(format!("parse `cargo-octet seams` JSON output: {error}"))),
    };

    let files_scanned = report.get("files_scanned").and_then(Value::as_u64).unwrap_or(0);
    let skipped_count = report.get("skipped").and_then(Value::as_array).map_or(0, Vec::len);
    let rule_counts = report.get("rule_counts").cloned().unwrap_or_else(|| json!({}));
    let all_diagnostics = report.get("diagnostics").and_then(Value::as_array).cloned().unwrap_or_default();
    let total_diagnostics = all_diagnostics.len();
    let bounded: Vec<Value> = all_diagnostics.into_iter().take(MAX_SEAMS_DIAGNOSTICS).collect();
    let returned_diagnostics = bounded.len();

    Ok(Ok(json!({
        "schema": "octet.mcp.seams-summary.v1",
        "repo_path": repo_path.display().to_string(),
        "files_scanned": files_scanned,
        "skipped_count": skipped_count,
        "rule_counts": rule_counts,
        "total_diagnostics": total_diagnostics,
        "returned_diagnostics": returned_diagnostics,
        "truncated": total_diagnostics > MAX_SEAMS_DIAGNOSTICS,
        "diagnostics": bounded,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_response(line: &str) -> Value {
        let raw = handle_rpc_line(line).expect("expected JSON-RPC response");
        serde_json::from_str(&raw).expect("valid JSON response")
    }

    #[test]
    fn initialize_and_tools_list_expose_four_tools() {
        let init = parse_response(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(init["result"]["serverInfo"]["name"], "cargo-octet");

        assert!(handle_rpc_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

        let list = parse_response(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
        let tools = list["result"]["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names, vec![
            "octet_policy_brief",
            "octet_guard_source",
            "octet_check_import",
            "octet_seams_summary",
        ]);
    }

    #[test]
    fn malformed_json_returns_parse_error() {
        let resp = parse_response("{not valid json");
        assert_eq!(resp["error"]["code"], PARSE_ERROR);
        assert!(resp["id"].is_null());
    }

    #[test]
    fn guard_source_catches_unwrap_impure_core_and_nickel_drift() {
        let rust_src = r#"
use std::fs;
#[allow(dead_code)]
pub fn bad(blake3_hex: &str) -> String {
    fs::read_to_string(blake3_hex).unwrap()
}
"#;
        let findings = guard_rust_source(rust_src, true, &builtin_domain_type_rules());
        let rules: BTreeSet<&str> = findings.iter().map(|f| f.rule_id).collect();
        assert!(rules.contains("octet.no_unwrap"), "{rules:?}");
        assert!(rules.contains("octet.impure_call_in_core"), "{rules:?}");
        assert!(rules.contains("octet.unjustified_allow"), "{rules:?}");
        assert!(rules.contains("octet.seams.raw_domain_string_field"), "{rules:?}");

        let ncl_src = r#"{
  Blake3HexContract = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[0-9a-fA-F]{64}$" value),
}
"#;
        let ncl_findings = guard_nickel_source("contracts/id.ncl", ncl_src);
        assert!(ncl_findings.iter().any(|f| f.rule_id == "vein/nickel-drift"), "{ncl_findings:?}");
    }

    #[test]
    fn guard_source_skips_cfg_test_modules() {
        let rust_src = r#"
pub fn clean(x: i32) -> i32 { x + 1 }

#[cfg(test)]
mod tests {
    #[test]
    fn ok() {
        let _ = Some(1).unwrap();
    }
}
"#;
        let findings = guard_rust_source(rust_src, true, &builtin_domain_type_rules());
        assert!(findings.is_empty(), "{findings:?}");
    }
}
