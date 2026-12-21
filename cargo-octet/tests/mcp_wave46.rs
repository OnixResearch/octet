use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::path::Path;
use std::process::Child;
use std::process::ChildStdin;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;

use serde_json::Value;
use serde_json::json;

struct McpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl McpClient {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-octet"))
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn cargo-octet mcp");
        let stdin = child.stdin.take().expect("take child stdin");
        let stdout = BufReader::new(child.stdout.take().expect("take child stdout"));
        Self { child, stdin, stdout }
    }

    fn send_raw(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").expect("write line to mcp stdin");
        self.stdin.flush().expect("flush mcp stdin");
    }

    fn recv_json(&mut self) -> Value {
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).expect("read line from mcp stdout");
        assert!(n > 0, "unexpected EOF from cargo-octet mcp");
        serde_json::from_str(line.trim()).expect("parse JSON-RPC response line")
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Value {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send_raw(&req.to_string());
        let resp = self.recv_json();
        assert_eq!(resp["jsonrpc"], "2.0");
        assert_eq!(resp["id"], id);
        resp
    }

    fn call_tool(&mut self, id: u64, name: &str, arguments: Value) -> Value {
        let resp = self.call(
            id,
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments,
            }),
        );
        assert!(resp.get("error").is_none(), "unexpected JSON-RPC error: {resp}");
        let result = &resp["result"];
        assert_eq!(result["isError"], false, "unexpected tool error: {result}");
        let text = result["content"][0]["text"].as_str().expect("tool content[0].text string");
        serde_json::from_str(text).expect("tool text payload is valid JSON")
    }

    fn finish(mut self) {
        drop(self.stdin);
        let status = self.child.wait().expect("wait for cargo-octet mcp");
        assert!(status.success(), "cargo-octet mcp exited with {status}");
    }
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write fixture file");
}

#[test]
fn e2e_initialize_tools_list_and_malformed_json_resilience() {
    let mut client = McpClient::spawn();

    let init = client.call(1, "initialize", json!({ "protocolVersion": "2024-11-05" }));
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init["result"]["serverInfo"]["name"], "cargo-octet");

    // Notification must not emit a response.
    client.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    // Malformed JSON must return a JSON-RPC -32700 parse error and keep the server alive.
    client.send_raw("{broken json!!!");
    let parse_err = client.recv_json();
    assert_eq!(parse_err["error"]["code"], -32700);
    assert!(parse_err["id"].is_null());

    // Subsequent tools/list still succeeds cleanly.
    let list = client.call(2, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().expect("tools array");
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, vec![
        "octet_policy_brief",
        "octet_guard_source",
        "octet_check_import",
        "octet_seams_summary",
    ]);

    client.finish();
}

#[test]
fn e2e_policy_brief_reads_cargo_toml_and_dylint_toml() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(
        &dir.path().join("Cargo.toml"),
        r#"[workspace]
resolver = "2"
members = ["crates/foo-core", "crates/foo-cli"]

[workspace.metadata.octet]
profile = "deterministic-core"
default_scope = ["--workspace"]
cargo_check_args = ["--lib"]
"#,
    );
    write_file(
        &dir.path().join("dylint.toml"),
        r#"[octet]
core_source_scopes = ["crates/foo-core/src"]
deny = ["custom_domain_lint"]
"#,
    );

    let mut client = McpClient::spawn();
    let brief = client.call_tool(1, "octet_policy_brief", json!({ "repo_path": dir.path().display().to_string() }));
    assert_eq!(brief["schema"], "octet.mcp.policy-brief.v1");
    assert_eq!(brief["active_profile"], "deterministic-core");
    assert_eq!(brief["profile_source"], "cargo_toml");
    assert_eq!(brief["dylint_toml_present"], true);

    let lints: Vec<&str> = brief["configured_deny_lints"]
        .as_array()
        .expect("configured_deny_lints")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(lints.contains(&"no_unwrap"), "{lints:?}");
    assert!(lints.contains(&"impure_call_in_core"), "{lints:?}");
    assert!(lints.contains(&"custom_domain_lint"), "{lints:?}");

    let core_patterns: Vec<&str> = brief["pure_core_patterns"]
        .as_array()
        .expect("pure_core_patterns")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(core_patterns.contains(&"crates/foo-core/src"), "{core_patterns:?}");
    assert!(core_patterns.contains(&"crates/foo-core"), "{core_patterns:?}");

    // Also test explicit profile override.
    let overridden = client.call_tool(
        2,
        "octet_policy_brief",
        json!({
            "repo_path": dir.path().display().to_string(),
            "profile": "bounded-systems",
        }),
    );
    assert_eq!(overridden["active_profile"], "bounded-systems");
    assert_eq!(overridden["profile_source"], "request");

    client.finish();
}

#[test]
fn e2e_guard_source_catches_rust_and_nickel_violations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let receipt_path = dir.path().join("kamacite-receipt.json");
    write_file(
        &receipt_path,
        r#"{
  "schema_version": "kamacite.domain-types-codegen.v1",
  "crate_name": "fleet-domain",
  "contracts": [
    { "type_name": "StoreId", "binding_name": "StoreIdContract" }
  ]
}"#,
    );

    let mut client = McpClient::spawn();

    // 1. Rust pure-core file with .unwrap(), std::fs, unjustified #[allow], and Kamacite raw string.
    let rust_res = client.call_tool(
        1,
        "octet_guard_source",
        json!({
            "path": "foo-core/src/lib.rs",
            "source": "use std::fs;\n#[allow(dead_code)]\npub struct Req { pub store_id: String }\npub fn read_it(p: &str) -> String { fs::read_to_string(p).unwrap() }\n",
            "kamacite_receipt_path": receipt_path.display().to_string(),
        }),
    );
    assert_eq!(rust_res["passed"], false);
    assert_eq!(rust_res["pure_core"], true);
    assert!(rust_res["elapsed_ms"].as_u64().is_some());
    let rust_rules: Vec<&str> = rust_res["findings"]
        .as_array()
        .expect("findings array")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(rust_rules.contains(&"octet.no_unwrap"), "{rust_rules:?}");
    assert!(rust_rules.contains(&"octet.impure_call_in_core"), "{rust_rules:?}");
    assert!(rust_rules.contains(&"octet.unjustified_allow"), "{rust_rules:?}");
    assert!(rust_rules.contains(&"octet.seams.raw_domain_string_field"), "{rust_rules:?}");

    // 2. Nickel file with strictly-weaker uppercase hex drift.
    let ncl_res = client.call_tool(
        2,
        "octet_guard_source",
        json!({
            "path": "contracts/identity.ncl",
            "source": "{\n  Blake3Hex = std.contract.from_predicate (fun value =>\n    std.is_string value && std.string.is_match \"^[0-9a-fA-F]{64}$\" value),\n}\n",
        }),
    );
    assert_eq!(ncl_res["language"], "nickel");
    assert_eq!(ncl_res["passed"], false);
    let ncl_rules: Vec<&str> = ncl_res["findings"]
        .as_array()
        .expect("nickel findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(ncl_rules.contains(&"vein/nickel-drift"), "{ncl_rules:?}");

    client.finish();
}

#[test]
fn e2e_check_import_enforces_fcis_and_architecture_policy() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(
        &dir.path().join("Cargo.toml"),
        r#"[workspace]
resolver = "2"
members = ["crates/foo-core", "crates/foo-cli"]
"#,
    );

    let mut client = McpClient::spawn();

    // Reject std::fs in foo-core
    let bad_fs = client.call_tool(
        1,
        "octet_check_import",
        json!({
            "repo_path": dir.path().display().to_string(),
            "source_crate": "foo-core",
            "target_import": "std::fs",
        }),
    );
    assert_eq!(bad_fs["allowed"], false);
    assert_eq!(bad_fs["rule_id"], "octet.impure_call_in_core");

    // Reject shell crate foo-cli from foo-core
    let bad_shell = client.call_tool(
        2,
        "octet_check_import",
        json!({
            "repo_path": dir.path().display().to_string(),
            "source_crate": "foo-core",
            "target_import": "foo-cli",
        }),
    );
    assert_eq!(bad_shell["allowed"], false);
    assert_eq!(bad_shell["rule_id"], "octet.fcis.core_depends_on_shell");

    // Allow pure std::collections::BTreeMap in foo-core
    let good_pure = client.call_tool(
        3,
        "octet_check_import",
        json!({
            "repo_path": dir.path().display().to_string(),
            "source_crate": "foo-core",
            "target_import": "std::collections::BTreeMap",
        }),
    );
    assert_eq!(good_pure["allowed"], true);

    // Allow foo-core import from foo-cli (inward dependency)
    let good_inward = client.call_tool(
        4,
        "octet_check_import",
        json!({
            "repo_path": dir.path().display().to_string(),
            "source_crate": "foo-cli",
            "target_import": "foo-core",
        }),
    );
    assert_eq!(good_inward["allowed"], true);

    client.finish();
}

#[test]
fn e2e_seams_summary_returns_rule_counts_and_bounded_diagnostics() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(
        &dir.path().join("src/lib.rs"),
        r#"pub struct ArtifactMeta {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
"#,
    );
    write_file(
        &dir.path().join("contracts/a.ncl"),
        r#"{
  Blake3Hex = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value),
}
"#,
    );
    write_file(
        &dir.path().join("contracts/b.ncl"),
        r#"{
  Blake3HexContract = std.contract.from_predicate (fun value =>
    std.is_string value && std.string.is_match "^[0-9a-fA-F]{64}$" value),
}
"#,
    );

    let mut client = McpClient::spawn();
    let summary = client.call_tool(
        1,
        "octet_seams_summary",
        json!({
            "repo_path": dir.path().display().to_string(),
            "ban_raw_domain_strings": true,
            "ban_raw_domain_validators": true,
            "nickel_drift": true,
        }),
    );
    assert_eq!(summary["schema"], "octet.mcp.seams-summary.v1");
    assert!(summary["files_scanned"].as_u64().unwrap_or(0) >= 3);
    assert!(summary["returned_diagnostics"].as_u64().unwrap_or(0) <= 50);
    assert_eq!(summary["truncated"], false);

    let counts = summary["rule_counts"].as_object().expect("rule_counts object");
    assert!(counts.contains_key("octet.seams.raw_domain_string_field"), "{counts:?}");
    assert!(counts.contains_key("octet.seams.raw_domain_validator"), "{counts:?}");
    assert!(counts.contains_key("vein/nickel-drift"), "{counts:?}");

    client.finish();
}
