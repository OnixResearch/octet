use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

fn cargo_octet_bin() -> &'static str {
    env!("CARGO_BIN_EXE_cargo-octet")
}

fn sample_quantity_receipt_json() -> &'static str {
    r#"{
  "schema": "kamacite.quantities-codegen.v1",
  "crate_name": "fleet-quantities",
  "quantities": [
    {
      "type_name": "DurationMs",
      "meaning": "wall or monotonic timeout duration",
      "dimension": "time",
      "unit": "milliseconds",
      "character": "scalar",
      "non_negative": true,
      "field_stems": ["timeout_ms", "delay_ms", "interval_ms"],
      "banned_raw_types": ["u64", "i64", "Duration"]
    },
    {
      "type_name": "ByteSize",
      "meaning": "payload or buffer size",
      "dimension": "information",
      "unit": "bytes",
      "character": "scalar",
      "non_negative": true,
      "field_stems": ["bytes", "size_bytes"],
      "banned_raw_types": ["usize", "u64"]
    }
  ]
}"#
}

fn sample_mneme_guards_json() -> &'static str {
    r#"{
  "schema": "mneme-compiled-guards.v1",
  "rules": [
    {
      "rule_id": "mneme.guard.no_raw_sql_format",
      "kind": "banned_pattern",
      "match_pattern": "SELECT * FROM",
      "scope_glob": "**/*.rs",
      "replacement_hint": "use_typed_query_builder"
    }
  ]
}"#
}

fn wait_for_socket(socket_path: &Path, timeout: Duration) -> UnixStream {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(stream) = UnixStream::connect(socket_path) {
            return stream;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for daemon socket `{}`",
            socket_path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn daemon_rpc(socket_path: &Path, request: &Value) -> Value {
    let mut stream = UnixStream::connect(socket_path).expect("connect daemon socket");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    let mut line = serde_json::to_string(request).expect("serialize request");
    line.push('\n');
    stream.write_all(line.as_bytes()).expect("write request");
    stream.flush().expect("flush request");

    let mut reader = BufReader::new(stream);
    let mut response_line = String::new();
    let n = reader.read_line(&mut response_line).expect("read response line");
    assert!(n > 0, "daemon closed connection without responding");
    serde_json::from_str(&response_line)
        .unwrap_or_else(|err| panic!("invalid daemon JSON response ({err}): {response_line}"))
}

fn write_lsp_frame(writer: &mut impl Write, payload: &Value) {
    let body = serde_json::to_string(payload).expect("serialize LSP payload");
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).expect("write LSP header");
    writer.write_all(body.as_bytes()).expect("write LSP body");
    writer.flush().expect("flush LSP message");
}

fn read_lsp_frame(reader: &mut impl BufRead) -> Value {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read LSP header line");
        assert!(n > 0, "unexpected EOF while reading LSP header");
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = Some(v.trim().parse::<usize>().expect("parse Content-Length"));
        }
    }
    let len = content_length.expect("Content-Length header present");
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).expect("read LSP payload body");
    serde_json::from_slice(&buf).expect("parse LSP JSON body")
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn daemon_unix_socket_ping_guard_check_import_and_shutdown() {
    let dir = TempDir::new().expect("tempdir");
    let socket_path = dir.path().join("octet-daemon.sock");
    let qty_path = dir.path().join("quantities-codegen.json");
    let mneme_path = dir.path().join("mneme-compiled-guards.json");

    fs::write(&qty_path, sample_quantity_receipt_json()).expect("write quantities receipt");
    fs::write(&mneme_path, sample_mneme_guards_json()).expect("write mneme guards");
    fs::write(
        dir.path().join("dylint.toml"),
        "[octet]\ncore_source_scopes = [\"crates/domain-core/src\"]\n",
    )
    .expect("write dylint.toml");

    let child = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "daemon",
            "--socket",
            socket_path.to_str().expect("utf8 socket"),
            "--repo",
            dir.path().to_str().expect("utf8 repo"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--mneme-guards",
            mneme_path.to_str().expect("utf8 mneme"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cargo-octet daemon");
    let mut daemon_guard = ChildGuard(child);

    // Wait for socket readiness
    let _conn = wait_for_socket(&socket_path, Duration::from_secs(5));
    drop(_conn);

    // 1. ping
    let ping = daemon_rpc(&socket_path, &json!({"op": "ping"}));
    assert_eq!(ping["schema"], "octet.daemon.rpc.v1");
    assert_eq!(ping["ok"], true);
    assert_eq!(ping["loaded_quantities"], 2);
    assert_eq!(ping["loaded_mneme_rules"], 1);
    let abi_hash = ping["abi_hash"].as_str().expect("abi_hash str");
    assert_eq!(abi_hash.len(), 64);

    // 2. guard with quantity receipt + mneme guard + Tier-0 unwrap (measure warm latency)
    let sample_source = r#"
pub struct TransportConfig {
    pub retry_timeout_ms: u64,
    pub max_bytes: usize,
}

pub fn run_query(delay_ms: Duration) -> &'static str {
    let _ = Some(1).unwrap();
    "SELECT * FROM jobs"
}
"#;
    // Warm up once and then check resident hot latency
    let _ = daemon_rpc(
        &socket_path,
        &json!({
            "op": "guard",
            "path": "crates/app/src/transport.rs",
            "source": sample_source,
        }),
    );

    let started = Instant::now();
    let guard_resp = daemon_rpc(
        &socket_path,
        &json!({
            "op": "guard",
            "path": "crates/app/src/transport.rs",
            "source": sample_source,
        }),
    );
    let round_trip_ms = started.elapsed().as_millis();
    assert_eq!(guard_resp["ok"], true);
    assert!(
        guard_resp["elapsed_ms"].as_u64().expect("elapsed_ms") < 50,
        "expected fast resident guard, got: {guard_resp:#}"
    );
    assert!(
        round_trip_ms < 50,
        "expected fast Unix socket round-trip, took {round_trip_ms}ms"
    );

    let findings = guard_resp["findings"].as_array().expect("findings array");
    let rules: Vec<&str> = findings
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(
        rules.contains(&"octet.guard.raw_quantity_primitive"),
        "expected raw_quantity_primitive in {rules:?}"
    );
    assert!(
        rules.contains(&"mneme.guard.no_raw_sql_format"),
        "expected mneme rule in {rules:?}"
    );
    assert!(
        rules.contains(&"octet.guard.no_unwrap"),
        "expected no_unwrap in {rules:?}"
    );

    // Verify all 3 quantity sites fired with autofix replacement spans and dimension/unit messages
    let qty_findings: Vec<&Value> = findings
        .iter()
        .filter(|f| f["rule_id"] == "octet.guard.raw_quantity_primitive")
        .collect();
    assert_eq!(qty_findings.len(), 3, "expected 3 quantity findings: {qty_findings:#?}");
    for qf in &qty_findings {
        let msg = qf["message"].as_str().expect("message");
        assert!(msg.contains("dimension:"), "{msg}");
        assert!(msg.contains("unit:"), "{msg}");
        let fix = qf["suggested_fix"].as_object().expect("suggested_fix");
        let start = fix["byte_start"].as_u64().expect("byte_start") as usize;
        let end = fix["byte_end"].as_u64().expect("byte_end") as usize;
        assert!(start < end && end <= sample_source.len());
    }

    // 3. check_import from hot RAM
    let forbidden = daemon_rpc(
        &socket_path,
        &json!({
            "op": "check_import",
            "from_crate": "domain-core",
            "to_crate": "std::fs",
        }),
    );
    assert_eq!(forbidden["ok"], true);
    assert_eq!(forbidden["allowed"], false);
    assert_eq!(forbidden["rule_id"], "octet.impure_call_in_core");

    let allowed = daemon_rpc(
        &socket_path,
        &json!({
            "op": "check_import",
            "from_crate": "domain-cli",
            "to_crate": "domain-core",
        }),
    );
    assert_eq!(allowed["ok"], true);
    assert_eq!(allowed["allowed"], true);

    // 4. `cargo octet guard --daemon-socket` round-trip uses the running daemon (gets quantity + mneme findings!)
    let target_file = dir.path().join("transport.rs");
    fs::write(&target_file, sample_source).expect("write target_file");
    let cli_via_daemon = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            target_file.to_str().expect("utf8 file"),
            "--daemon-socket",
            socket_path.to_str().expect("utf8 socket"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cargo octet guard --daemon-socket");
    assert_eq!(cli_via_daemon.status.code(), Some(1));
    let cli_report: Value = serde_json::from_slice(&cli_via_daemon.stdout).expect("parse guard json");
    let cli_rules: Vec<&str> = cli_report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(
        cli_rules.contains(&"octet.guard.raw_quantity_primitive"),
        "expected daemon quantity finding via --daemon-socket: {cli_rules:?}"
    );
    assert!(
        cli_rules.contains(&"mneme.guard.no_raw_sql_format"),
        "expected daemon mneme finding via --daemon-socket: {cli_rules:?}"
    );

    // 5. shutdown -> clean exit 0
    let shutdown = daemon_rpc(&socket_path, &json!({"op": "shutdown"}));
    assert_eq!(shutdown["ok"], true);
    assert_eq!(shutdown["op"], "shutdown");

    let status = daemon_guard.0.wait().expect("wait for daemon exit");
    assert!(status.success(), "daemon should exit cleanly on shutdown: {status}");
    assert!(!socket_path.exists(), "daemon should remove socket file on clean shutdown");

    // 6. Graceful fallback when daemon socket is absent/unreachable
    let missing_socket = dir.path().join("nonexistent-daemon.sock");
    let fallback = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            target_file.to_str().expect("utf8 file"),
            "--daemon-socket",
            missing_socket.to_str().expect("utf8 missing socket"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cargo octet guard fallback");
    assert_eq!(fallback.status.code(), Some(1));
    let fallback_report: Value = serde_json::from_slice(&fallback.stdout).expect("parse fallback json");
    let fallback_rules: Vec<&str> = fallback_report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(
        fallback_rules.contains(&"octet.guard.no_unwrap"),
        "local fallback must still catch Tier-0 unwrap: {fallback_rules:?}"
    );
}

#[test]
fn guard_cli_quantity_receipt_flag_enforces_raw_quantity_primitive() {
    let dir = TempDir::new().expect("tempdir");
    let qty_path = dir.path().join("quantities.json");
    let src_file = dir.path().join("client.rs");
    fs::write(&qty_path, sample_quantity_receipt_json()).expect("write quantities");
    fs::write(
        &src_file,
        "pub struct ClientConfig {\n    pub request_timeout_ms: u64,\n}\n\npub fn sleep_for(delay_ms: u64) {}\n",
    )
    .expect("write client.rs");

    let out = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            src_file.to_str().expect("utf8 src"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run guard --quantity-receipt");
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).expect("parse json");
    assert_eq!(report["finding_count"], 2, "{report:#}");
    for finding in report["findings"].as_array().expect("findings") {
        assert_eq!(finding["rule_id"], "octet.guard.raw_quantity_primitive");
        assert_eq!(finding["suggested_fix"]["replacement"], "DurationMs");
        let msg = finding["message"].as_str().expect("msg");
        assert!(msg.contains("time") && msg.contains("milliseconds"), "{msg}");
    }
}

#[test]
fn lsp_stdio_session_publishes_diagnostics_and_serves_code_action_workspace_edit() {
    let dir = TempDir::new().expect("tempdir");
    let qty_path = dir.path().join("quantities.json");
    let mneme_path = dir.path().join("mneme.json");
    fs::write(&qty_path, sample_quantity_receipt_json()).expect("write quantities");
    fs::write(&mneme_path, sample_mneme_guards_json()).expect("write mneme");

    let mut child = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "lsp",
            "--repo",
            dir.path().to_str().expect("utf8 repo"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--mneme-guards",
            mneme_path.to_str().expect("utf8 mneme"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cargo-octet lsp");

    let mut stdin = child.stdin.take().expect("lsp stdin");
    let stdout = child.stdout.take().expect("lsp stdout");
    let mut reader = BufReader::new(stdout);

    // 1. initialize
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "processId": null,
                "rootUri": format!("file://{}", dir.path().display()),
                "capabilities": {}
            }
        }),
    );
    let init_resp = read_lsp_frame(&mut reader);
    assert_eq!(init_resp["id"], 1);
    assert_eq!(init_resp["result"]["capabilities"]["codeActionProvider"], true);
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "cargo-octet-lsp");

    // 2. initialized notification
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }),
    );

    // 3. didOpen with raw_quantity_primitive + no_unwrap
    let doc_path = dir.path().join("src/net.rs");
    let doc_uri = format!("file://{}", doc_path.display());
    let doc_text = "pub struct NetOpts {\n    pub connect_timeout_ms: u64,\n}\n\npub fn boom(x: Option<u32>) -> u32 {\n    x.unwrap()\n}\n";

    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": doc_uri,
                    "languageId": "rust",
                    "version": 1,
                    "text": doc_text
                }
            }
        }),
    );

    let diag_notif = read_lsp_frame(&mut reader);
    assert_eq!(diag_notif["method"], "textDocument/publishDiagnostics");
    assert_eq!(diag_notif["params"]["uri"], doc_uri);
    let diagnostics = diag_notif["params"]["diagnostics"].as_array().expect("diagnostics");
    let codes: Vec<&str> = diagnostics.iter().filter_map(|d| d["code"].as_str()).collect();
    assert!(
        codes.contains(&"octet.guard.raw_quantity_primitive"),
        "missing raw_quantity_primitive in {codes:?}"
    );
    assert!(
        codes.contains(&"octet.guard.no_unwrap"),
        "missing no_unwrap in {codes:?}"
    );

    // 4. codeAction on line 1 (`pub connect_timeout_ms: u64,`) -> WorkspaceEdit replacing `u64` with `DurationMs`
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": doc_uri },
                "range": {
                    "start": { "line": 1, "character": 0 },
                    "end": { "line": 1, "character": 40 }
                },
                "context": { "diagnostics": [] }
            }
        }),
    );
    let code_action_resp = read_lsp_frame(&mut reader);
    assert_eq!(code_action_resp["id"], 2);
    let actions = code_action_resp["result"].as_array().expect("codeAction array");
    assert_eq!(actions.len(), 1, "expected 1 quickfix action: {actions:#?}");
    assert_eq!(actions[0]["kind"], "quickfix");
    let edits = actions[0]["edit"]["changes"][&doc_uri]
        .as_array()
        .expect("WorkspaceEdit changes for uri");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0]["newText"], "DurationMs");
    assert_eq!(edits[0]["range"]["start"]["line"], 1);
    assert_eq!(edits[0]["range"]["end"]["line"], 1);

    // 5. didChange to clean source -> publishes 0 diagnostics
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": doc_uri, "version": 2 },
                "contentChanges": [{ "text": "pub fn clean(x: u32) -> u32 { x + 1 }\n" }]
            }
        }),
    );
    let clean_notif = read_lsp_frame(&mut reader);
    assert_eq!(clean_notif["method"], "textDocument/publishDiagnostics");
    assert_eq!(
        clean_notif["params"]["diagnostics"].as_array().expect("diags").len(),
        0
    );

    // 6. shutdown + exit
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "shutdown",
            "params": null
        }),
    );
    let shutdown_resp = read_lsp_frame(&mut reader);
    assert_eq!(shutdown_resp["id"], 3);
    assert!(shutdown_resp["result"].is_null());

    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        }),
    );
    drop(stdin);

    let status = child.wait().expect("wait lsp exit");
    assert!(status.success(), "LSP should exit 0 after shutdown + exit: {status}");
}

#[test]
fn driver_abi_determinism_stamping_skew_and_strict_check_enforcement() {
    let dir = TempDir::new().expect("tempdir");
    let fake_lib = dir.path().join("liboctet@nightly-test.so");
    let fake_driver = dir.path().join("dylint-driver");
    fs::write(&fake_lib, b"fake-liboctet-payload-v1").expect("write fake lib");
    fs::write(&fake_driver, b"fake-driver").expect("write fake driver");

    // 1. Unstamped lint lib -> `unstamped_warning` (exit 0 normally, exit 1 under --strict-driver-abi)
    let unstamped = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "driver-abi",
            "--lint-lib",
            fake_lib.to_str().expect("utf8 lib"),
            "--json",
        ])
        .output()
        .expect("run driver-abi unstamped");
    assert_eq!(unstamped.status.code(), Some(0));
    let unstamped_json: Value = serde_json::from_slice(&unstamped.stdout).expect("parse json");
    assert_eq!(unstamped_json["schema"], "octet.driver-abi.v1");
    assert_eq!(unstamped_json["driver_abi_status"], "unstamped_warning");
    let abi_hash_1 = unstamped_json["abi_hash"].as_str().expect("abi_hash").to_owned();
    assert_eq!(abi_hash_1.len(), 64);
    assert!(unstamped_json["rebuild_hint"].as_str().is_some_and(|h| !h.is_empty()));

    // Determinism: second invocation produces identical abi_hash
    let unstamped_2 = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "driver-abi",
            "--lint-lib",
            fake_lib.to_str().expect("utf8 lib"),
            "--json",
            "--strict-driver-abi",
        ])
        .output()
        .expect("run driver-abi strict");
    assert_eq!(unstamped_2.status.code(), Some(1), "strict mode must fail closed on unstamped lib");
    let unstamped_2_json: Value = serde_json::from_slice(&unstamped_2.stdout).expect("parse json");
    assert_eq!(unstamped_2_json["abi_hash"], abi_hash_1);
    assert_eq!(unstamped_2_json["driver_abi_status"], "unstamped_warning");

    // 2. Stamp sibling `<lint_lib>.abi.json` -> `verified` (exit 0 even under --strict)
    let stamped = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "driver-abi",
            "--stamp",
            fake_lib.to_str().expect("utf8 lib"),
            "--strict",
            "--json",
        ])
        .output()
        .expect("run driver-abi --stamp");
    assert_eq!(stamped.status.code(), Some(0));
    let stamped_json: Value = serde_json::from_slice(&stamped.stdout).expect("parse json");
    assert_eq!(stamped_json["driver_abi_status"], "verified");
    assert_eq!(stamped_json["abi_hash"], abi_hash_1);
    assert_eq!(stamped_json["stamped_abi_hash"], abi_hash_1);

    // 3. Tamper with sibling stamp to simulate driver/CLI skew -> `mismatch` (exit 1)
    let stamp_path = PathBuf::from(format!("{}.abi.json", fake_lib.display()));
    assert!(stamp_path.is_file());
    fs::write(
        &stamp_path,
        serde_json::to_string_pretty(&json!({
            "schema": "octet.driver-abi.v1",
            "abi_hash": "deadbeef".repeat(8),
            "cargo_octet_version": env!("CARGO_PKG_VERSION"),
            "lint_lib_blake3": stamped_json["lint_lib_blake3"],
        }))
        .expect("json"),
    )
    .expect("write skewed stamp");

    let skewed = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "driver-abi",
            "--lint-lib",
            fake_lib.to_str().expect("utf8 lib"),
            "--json",
        ])
        .output()
        .expect("run driver-abi skewed");
    assert_eq!(skewed.status.code(), Some(1), "mismatch must exit 1");
    let skewed_json: Value = serde_json::from_slice(&skewed.stdout).expect("parse json");
    assert_eq!(skewed_json["driver_abi_status"], "mismatch");
    assert!(skewed_json["detail"].as_str().is_some_and(|d| d.contains("skew")));
    assert!(skewed_json["rebuild_hint"].as_str().is_some_and(|h| !h.is_empty()));

    // 4. `cargo octet check --strict-driver-abi` fails closed BEFORE spawning cargo when ABI is mismatched!
    let repo = TempDir::new().expect("temp repo");
    fs::create_dir_all(repo.path().join("src")).expect("create src");
    fs::write(repo.path().join("src/lib.rs"), "pub fn ok() -> u32 { 1 }\n").expect("write lib.rs");
    fs::write(
        repo.path().join("Cargo.toml"),
        "[package]\nname = \"abi-skew-demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[workspace.metadata.octet]\ndefault_scope = [\"--workspace\"]\ncargo_check_args = [\"--all-targets\"]\n",
    )
    .expect("write Cargo.toml");

    let check_strict = Command::new(cargo_octet_bin())
        .current_dir(repo.path())
        .env("OCTET_LINT_LIB", &fake_lib)
        .env("OCTET_DRIVER_PATH", &fake_driver)
        .env("OCTET_TOOLCHAIN", "nightly-2026-03-21-x86_64-unknown-linux-gnu")
        .args(["octet", "check", "--strict-driver-abi"])
        .output()
        .expect("run cargo octet check --strict-driver-abi");
    assert!(
        !check_strict.status.success(),
        "expected strict-driver-abi check to fail closed"
    );
    let stderr = String::from_utf8_lossy(&check_strict.stderr);
    assert!(
        stderr.contains("driver_abi_status=mismatch") && stderr.contains("--strict-driver-abi"),
        "expected driver ABI mismatch error on stderr, got: {stderr}"
    );
}

#[test]
fn nickel_and_noble_nssa_enforced_across_cli_daemon_and_lsp() {
    let dir = TempDir::new().expect("tempdir");
    let qty_path = dir.path().join("quantities.json");
    let mneme_path = dir.path().join("mneme.json");
    let socket_path = dir.path().join("polyglot-daemon.sock");

    fs::write(&qty_path, sample_quantity_receipt_json()).expect("write quantities");
    fs::write(
        &mneme_path,
        r#"{
  "schema": "mneme-compiled-guards.v1",
  "rules": [
    {
      "rule_id": "mneme.guard.ncl_tighten_hex",
      "kind": "KamaciteContractTightening",
      "match_pattern": "std.string.is_match \"^.*$\"",
      "scope_glob": "**/*.ncl",
      "replacement_hint": "std.string.is_match \"^[0-9a-f]{64}$\""
    },
    {
      "rule_id": "mneme.guard.nssa_no_debug_trap",
      "kind": "banned_pattern",
      "match_pattern": "debug.trap",
      "scope_glob": "**/*.nssa",
      "replacement_hint": "ret %err"
    }
  ]
}"#,
    )
    .expect("write mneme");

    // --- 1. CLI `cargo octet guard` on `.ncl` (bare quantity + syntax error; typed record passes) ---
    let ncl_file = dir.path().join("config.ncl");
    let ncl_source = r#"{
  typed_timeout_ms = {
    specification = "DurationMs",
    value = 5000,
  },
  retry_timeout_ms = 3000,
  max_bytes = 4096,
  loose = std.string.is_match "^.*$" "x",
}
"#;
    fs::write(&ncl_file, ncl_source).expect("write config.ncl");

    let ncl_cli = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            ncl_file.to_str().expect("utf8 ncl"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cli guard on .ncl");
    assert_eq!(ncl_cli.status.code(), Some(1));
    let ncl_cli_report: Value = serde_json::from_slice(&ncl_cli.stdout).expect("parse ncl json");
    let ncl_cli_findings = ncl_cli_report["findings"].as_array().expect("findings");
    assert_eq!(
        ncl_cli_findings.len(),
        2,
        "only bare retry_timeout_ms and max_bytes should fire (typed record must NOT fire): {ncl_cli_findings:#?}"
    );
    assert!(
        ncl_cli_findings
            .iter()
            .all(|f| f["rule_id"] == "octet.guard.nickel_bare_quantity")
    );

    let bad_ncl = dir.path().join("broken.ncl");
    fs::write(&bad_ncl, "{\n  retry_timeout_ms = 3000,\n").expect("write broken.ncl");
    let bad_ncl_cli = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            bad_ncl.to_str().expect("utf8 broken ncl"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cli guard on broken .ncl");
    assert_eq!(bad_ncl_cli.status.code(), Some(1));
    let bad_ncl_report: Value = serde_json::from_slice(&bad_ncl_cli.stdout).expect("parse broken ncl json");
    assert!(
        bad_ncl_report["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .any(|f| f["rule_id"] == "octet.guard.nickel_syntax"),
        "{bad_ncl_report:#}"
    );

    // --- 2. CLI `cargo octet guard` on `.nssa` (bad vs clean) ---
    let bad_nssa = dir.path().join("bad_kernel.nssa");
    let bad_nssa_source = r#"fn bad_fill(buf.u8 %out, %len: i64) -> i64 {
  while %len {
    call_indirect %out
    unsafe
    debug.trap
  }
  ret %len
}
"#;
    fs::write(&bad_nssa, bad_nssa_source).expect("write bad_kernel.nssa");
    let nssa_cli = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            bad_nssa.to_str().expect("utf8 nssa"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cli guard on bad .nssa");
    assert_eq!(nssa_cli.status.code(), Some(1));
    let nssa_cli_report: Value = serde_json::from_slice(&nssa_cli.stdout).expect("parse nssa json");
    let nssa_cli_rules: Vec<&str> = nssa_cli_report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(nssa_cli_rules.contains(&"octet.guard.nssa_missing_precondition"), "{nssa_cli_rules:?}");
    assert!(nssa_cli_rules.contains(&"octet.guard.nssa_unbounded_loop"), "{nssa_cli_rules:?}");
    assert!(nssa_cli_rules.contains(&"octet.guard.nssa_forbidden_construct"), "{nssa_cli_rules:?}");

    let clean_nssa = dir.path().join("clean_kernel.nssa");
    let clean_nssa_source = r#"@pre readable_const 0 8
fn noble_mem_fill(buf.u8 %ro, buf.u8 %out, %len: i64, %val: i64) -> i64 {
  %c255 = const 255
  %byte = i64.and %val, %c255
  for %i in 0..%len {
    buf.store.u8 %out, %i, %byte
  }
  ret %len
}
"#;
    fs::write(&clean_nssa, clean_nssa_source).expect("write clean_kernel.nssa");
    let clean_nssa_cli = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "guard",
            clean_nssa.to_str().expect("utf8 clean nssa"),
            "--output-format=json",
            "--fail-on-findings",
        ])
        .output()
        .expect("run cli guard on clean .nssa");
    assert_eq!(clean_nssa_cli.status.code(), Some(0));
    let clean_nssa_report: Value = serde_json::from_slice(&clean_nssa_cli.stdout).expect("parse clean nssa json");
    assert_eq!(clean_nssa_report["finding_count"], 0, "{clean_nssa_report:#}");

    // --- 3. Live Unix socket daemon on `.ncl` and `.nssa` (including mneme rules!) ---
    let child = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "daemon",
            "--socket",
            socket_path.to_str().expect("utf8 socket"),
            "--repo",
            dir.path().to_str().expect("utf8 repo"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--mneme-guards",
            mneme_path.to_str().expect("utf8 mneme"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn polyglot daemon");
    let mut daemon_guard = ChildGuard(child);
    let _conn = wait_for_socket(&socket_path, Duration::from_secs(5));
    drop(_conn);

    let daemon_ncl = daemon_rpc(
        &socket_path,
        &json!({
            "op": "guard",
            "path": "contracts/config.ncl",
            "source": ncl_source,
        }),
    );
    assert_eq!(daemon_ncl["ok"], true);
    let daemon_ncl_rules: Vec<&str> = daemon_ncl["findings"]
        .as_array()
        .expect("ncl findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(daemon_ncl_rules.contains(&"octet.guard.nickel_bare_quantity"), "{daemon_ncl_rules:?}");
    assert!(daemon_ncl_rules.contains(&"mneme.guard.ncl_tighten_hex"), "{daemon_ncl_rules:?}");

    let daemon_nssa = daemon_rpc(
        &socket_path,
        &json!({
            "op": "guard",
            "path": "kernels/bad_kernel.nssa",
            "source": bad_nssa_source,
        }),
    );
    assert_eq!(daemon_nssa["ok"], true);
    let daemon_nssa_rules: Vec<&str> = daemon_nssa["findings"]
        .as_array()
        .expect("nssa findings")
        .iter()
        .filter_map(|f| f["rule_id"].as_str())
        .collect();
    assert!(daemon_nssa_rules.contains(&"octet.guard.nssa_missing_precondition"), "{daemon_nssa_rules:?}");
    assert!(daemon_nssa_rules.contains(&"octet.guard.nssa_unbounded_loop"), "{daemon_nssa_rules:?}");
    assert!(daemon_nssa_rules.contains(&"octet.guard.nssa_forbidden_construct"), "{daemon_nssa_rules:?}");
    assert!(daemon_nssa_rules.contains(&"mneme.guard.nssa_no_debug_trap"), "{daemon_nssa_rules:?}");

    let _ = daemon_rpc(&socket_path, &json!({"op": "shutdown"}));
    assert!(daemon_guard.0.wait().expect("daemon wait").success());

    // --- 4. Live LSP stdio session handling `.ncl` AND `.nssa` URIs + `codeAction` ---
    let mut lsp = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "lsp",
            "--repo",
            dir.path().to_str().expect("utf8 repo"),
            "--quantity-receipt",
            qty_path.to_str().expect("utf8 qty"),
            "--mneme-guards",
            mneme_path.to_str().expect("utf8 mneme"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn polyglot lsp");

    let mut stdin = lsp.stdin.take().expect("lsp stdin");
    let stdout = lsp.stdout.take().expect("lsp stdout");
    let mut reader = BufReader::new(stdout);

    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "processId": null, "rootUri": format!("file://{}", dir.path().display()), "capabilities": {} }
        }),
    );
    let _init = read_lsp_frame(&mut reader);
    write_lsp_frame(&mut stdin, &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));

    // Open `.ncl` document
    let ncl_uri = format!("file://{}", ncl_file.display());
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": ncl_uri,
                    "languageId": "nickel",
                    "version": 1,
                    "text": ncl_source
                }
            }
        }),
    );
    let ncl_diag = read_lsp_frame(&mut reader);
    assert_eq!(ncl_diag["method"], "textDocument/publishDiagnostics");
    let ncl_codes: Vec<&str> = ncl_diag["params"]["diagnostics"]
        .as_array()
        .expect("ncl diags")
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(ncl_codes.contains(&"octet.guard.nickel_bare_quantity"), "{ncl_codes:?}");
    assert!(ncl_codes.contains(&"mneme.guard.ncl_tighten_hex"), "{ncl_codes:?}");

    // Request codeAction on line 5 (`  retry_timeout_ms = 3000,`)
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": ncl_uri },
                "range": { "start": { "line": 5, "character": 0 }, "end": { "line": 5, "character": 40 } },
                "context": { "diagnostics": [] }
            }
        }),
    );
    let ncl_actions_resp = read_lsp_frame(&mut reader);
    assert_eq!(ncl_actions_resp["id"], 2);
    let ncl_actions = ncl_actions_resp["result"].as_array().expect("ncl actions");
    assert_eq!(ncl_actions.len(), 1, "{ncl_actions:#?}");
    assert!(
        ncl_actions[0]["edit"]["changes"][&ncl_uri][0]["newText"]
            .as_str()
            .is_some_and(|t| t.contains("DurationMs") && t.contains("3000")),
        "{ncl_actions:#?}"
    );

    // Open `.nssa` document
    let nssa_uri = format!("file://{}", bad_nssa.display());
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": nssa_uri,
                    "languageId": "nssa",
                    "version": 1,
                    "text": bad_nssa_source
                }
            }
        }),
    );
    let nssa_diag = read_lsp_frame(&mut reader);
    assert_eq!(nssa_diag["method"], "textDocument/publishDiagnostics");
    let nssa_codes: Vec<&str> = nssa_diag["params"]["diagnostics"]
        .as_array()
        .expect("nssa diags")
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(nssa_codes.contains(&"octet.guard.nssa_missing_precondition"), "{nssa_codes:?}");
    assert!(nssa_codes.contains(&"octet.guard.nssa_unbounded_loop"), "{nssa_codes:?}");
    assert!(nssa_codes.contains(&"octet.guard.nssa_forbidden_construct"), "{nssa_codes:?}");
    assert!(nssa_codes.contains(&"mneme.guard.nssa_no_debug_trap"), "{nssa_codes:?}");

    // Request codeAction on line 0 (`fn bad_fill(...)`)
    write_lsp_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": nssa_uri },
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 30 } },
                "context": { "diagnostics": [] }
            }
        }),
    );
    let nssa_actions_resp = read_lsp_frame(&mut reader);
    assert_eq!(nssa_actions_resp["id"], 3);
    let nssa_actions = nssa_actions_resp["result"].as_array().expect("nssa actions");
    assert_eq!(nssa_actions.len(), 1, "{nssa_actions:#?}");
    assert!(
        nssa_actions[0]["edit"]["changes"][&nssa_uri][0]["newText"]
            .as_str()
            .is_some_and(|t| t.contains("@pre")),
        "{nssa_actions:#?}"
    );

    // Shutdown + exit cleanly
    write_lsp_frame(&mut stdin, &json!({"jsonrpc": "2.0", "id": 4, "method": "shutdown", "params": null}));
    let _shutdown = read_lsp_frame(&mut reader);
    write_lsp_frame(&mut stdin, &json!({"jsonrpc": "2.0", "method": "exit", "params": null}));
    drop(stdin);
    assert!(lsp.wait().expect("wait lsp").success());
}
