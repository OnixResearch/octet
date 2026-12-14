use std::fs;
use std::path::Path;
use std::process::Command;

const CARGO_OCTET_BIN: &str = env!("CARGO_BIN_EXE_cargo-octet");

fn write_source(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("fixture parent")).expect("create fixture dirs");
    fs::write(path, contents).expect("write fixture");
}

#[test]
fn cli_seams_algo_equiv_detects_for_loop_vs_iterator_and_gates_exit_code() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo_a = temp.path().join("iter-repo");
    let repo_b = temp.path().join("loop-repo");
    write_source(
        &repo_a,
        "src/lib.rs",
        r#"pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &repo_b,
        "src/lib.rs",
        r#"pub fn check_digest_loop(input: &str) -> bool {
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

    // Without `--algo-equiv`, default output stays backwards-compatible (clean exit 0).
    let default_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--output-format", "json", "--fail-on-seams"])
        .arg(&repo_a)
        .arg(&repo_b)
        .output()
        .expect("run default seams");
    assert!(
        default_out.status.success(),
        "default seams should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&default_out.stdout),
        String::from_utf8_lossy(&default_out.stderr),
    );
    let default_json: serde_json::Value =
        serde_json::from_slice(&default_out.stdout).expect("parse default seams JSON");
    assert!(default_json["diagnostics"].as_array().expect("diagnostics").is_empty());

    // With `--algo-equiv --fail-on-seams`, non-syntactic clone is flagged and exits 1.
    let algo_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--algo-equiv",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo_a)
        .arg(&repo_b)
        .output()
        .expect("run algo-equiv seams");
    assert_eq!(
        algo_out.status.code(),
        Some(1),
        "algo-equiv seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&algo_out.stdout),
        String::from_utf8_lossy(&algo_out.stderr),
    );
    let algo_json: serde_json::Value = serde_json::from_slice(&algo_out.stdout).expect("parse algo-equiv JSON");
    assert_eq!(algo_json["rule_counts"]["vein/algo-equiv"], 2, "{algo_json:#}");
}

#[test]
fn cli_seams_semantic_drift_flags_uppercase_hex_and_ignores_length_only_diffs() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo_a = temp.path().join("canon-a");
    let repo_b = temp.path().join("canon-b");
    let repo_c = temp.path().join("drift-upper");
    write_source(
        &repo_a,
        "src/lib.rs",
        r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &repo_b,
        "src/lib.rs",
        r#"pub fn valid_digest(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
"#,
    );
    write_source(
        &repo_c,
        "src/lib.rs",
        r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())
}
"#,
    );

    let drift_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--semantic-drift",
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo_a)
        .arg(&repo_b)
        .arg(&repo_c)
        .output()
        .expect("run semantic-drift seams");
    assert_eq!(
        drift_out.status.code(),
        Some(1),
        "semantic-drift seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&drift_out.stdout),
        String::from_utf8_lossy(&drift_out.stderr),
    );
    let sarif: serde_json::Value = serde_json::from_slice(&drift_out.stdout).expect("parse semantic-drift SARIF");
    assert_eq!(sarif["version"], "2.1.0");
    let results = sarif["runs"][0]["results"].as_array().expect("SARIF results");
    assert!(
        results.iter().any(|result| result["ruleId"] == "vein/semantic-drift"
            && result["locations"][0]["physicalLocation"]["artifactLocation"]["uri"] == "drift-upper/src/lib.rs"),
        "{sarif:#}"
    );

    // 40-vs-64 length-only diff must stay silent and exit 0.
    let len_64 = temp.path().join("hex-64");
    let len_40 = temp.path().join("hex-40");
    write_source(
        &len_64,
        "src/lib.rs",
        r#"pub fn is_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &len_40,
        "src/lib.rs",
        r#"pub fn is_hex(v: &str) -> bool {
    v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    let len_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--min-tokens",
            "400",
            "--semantic-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&len_64)
        .arg(&len_40)
        .output()
        .expect("run length-only semantic-drift seams");
    assert!(
        len_out.status.success(),
        "40-vs-64 length-only diff should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&len_out.stdout),
        String::from_utf8_lossy(&len_out.stderr),
    );
    let len_json: serde_json::Value = serde_json::from_slice(&len_out.stdout).expect("parse length-only JSON");
    assert!(len_json["rule_counts"].get("vein/semantic-drift").is_none(), "{len_json:#}");
}

#[test]
fn cli_seams_rust_nickel_drift_flags_weaker_hex_contract_and_ignores_blake3_algorithm_tag() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("rust-nickel-demo");
    write_source(
        &repo,
        "src/lib.rs",
        r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &repo,
        "schemas/contracts.ncl",
        r#"{
  Blake3Algorithm = std.contract.from_predicate (fun value => std.is_string value && value == "BLAKE3"),
  Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-fA-F]{64}$" s),
}
"#,
    );

    // Without `--rust-nickel-drift`, default mode stays backwards-compatible and exits 0.
    let default_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--output-format", "json", "--fail-on-seams"])
        .arg(&repo)
        .output()
        .expect("run default seams");
    assert!(
        default_out.status.success(),
        "default seams should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&default_out.stdout),
        String::from_utf8_lossy(&default_out.stderr),
    );
    let default_json: serde_json::Value =
        serde_json::from_slice(&default_out.stdout).expect("parse default seams JSON");
    assert!(default_json["diagnostics"].as_array().expect("diagnostics").is_empty());

    // With `--rust-nickel-drift --fail-on-seams`, weaker `Blake3Hex` contract is flagged with
    // `vein/rust-nickel-drift` while `Blake3Algorithm` literal-enum tag is suppressed.
    let drift_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--rust-nickel-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run rust-nickel-drift seams");
    assert_eq!(
        drift_out.status.code(),
        Some(1),
        "rust-nickel-drift seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&drift_out.stdout),
        String::from_utf8_lossy(&drift_out.stderr),
    );
    let drift_json: serde_json::Value =
        serde_json::from_slice(&drift_out.stdout).expect("parse rust-nickel-drift JSON");
    assert_eq!(drift_json["rule_counts"]["vein/rust-nickel-drift"], 1, "{drift_json:#}");
    let diagnostics = drift_json["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 1, "{drift_json:#}");
    assert_eq!(diagnostics[0]["rule_id"], "vein/rust-nickel-drift");
    assert_eq!(diagnostics[0]["symbol"], "Blake3Hex");
    assert_eq!(diagnostics[0]["path"], "schemas/contracts.ncl");
    assert_eq!(diagnostics[0]["counterpart_symbol"], "is_blake3_hex");
    assert_eq!(diagnostics[0]["counterpart_path"], "src/lib.rs");

    // SARIF output emits `vein/rust-nickel-drift` anchored at the Nickel contract.
    let sarif_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--rust-nickel-drift",
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run rust-nickel-drift sarif");
    assert_eq!(sarif_out.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&sarif_out.stdout).expect("parse rust-nickel-drift SARIF");
    assert_eq!(sarif["version"], "2.1.0");
    let results = sarif["runs"][0]["results"].as_array().expect("SARIF results");
    assert!(
        results.iter().any(|result| result["ruleId"] == "vein/rust-nickel-drift"
            && result["locations"][0]["physicalLocation"]["artifactLocation"]["uri"]
                == "rust-nickel-demo/schemas/contracts.ncl"),
        "{sarif:#}"
    );

    // Repository with only `Blake3Algorithm` literal-enum tag stays silent and exits 0.
    let tag_only = temp.path().join("blake3-tag-only");
    write_source(
        &tag_only,
        "src/lib.rs",
        r#"pub fn is_blake3_hex(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &tag_only,
        "schemas/algo.ncl",
        r#"{
  Blake3Algorithm = std.contract.from_predicate (fun value => std.is_string value && value == "BLAKE3"),
}
"#,
    );
    let tag_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--rust-nickel-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&tag_only)
        .output()
        .expect("run tag-only rust-nickel-drift");
    assert!(
        tag_out.status.success(),
        "Blake3Algorithm tag-only repo should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&tag_out.stdout),
        String::from_utf8_lossy(&tag_out.stderr),
    );
    let tag_json: serde_json::Value = serde_json::from_slice(&tag_out.stdout).expect("parse tag-only JSON");
    assert!(tag_json["rule_counts"].get("vein/rust-nickel-drift").is_none(), "{tag_json:#}");
}

#[test]
fn cli_seams_rust_nickel_drift_catches_wave26_digest_alias_and_wave27_idioms() {
    let temp = tempfile::tempdir().expect("tempdir");

    // Wave 27 idioms: const arithmetic (`blake3::OUT_LEN * 2`), ASCII `chars().all(...)`
    // lowering, and bare `u8::is_ascii_hexdigit` function-path predicates.
    let wave27_repo = temp.path().join("wave27-idioms");
    write_source(
        &wave27_repo,
        "src/lib.rs",
        r#"const BLAKE3_HEX_LENGTH: usize = blake3::OUT_LEN * 2;

pub fn is_blake3_hex_chars(s: &str) -> bool {
    s.len() == BLAKE3_HEX_LENGTH && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn is_blake3_hex_bytes_fn_path(s: &str) -> bool {
    s.len() == BLAKE3_HEX_LENGTH && s.as_bytes().iter().all(u8::is_ascii_hexdigit)
}
"#,
    );
    write_source(
        &wave27_repo,
        "schemas/contracts.ncl",
        r#"{
  Blake3HexWeaker = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-fA-F]{64}$" s),
  Blake3HexStrict = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-f]{64}$" s),
}
"#,
    );

    let wave27_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--rust-nickel-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&wave27_repo)
        .output()
        .expect("run wave27 rust-nickel-drift seams");
    assert_eq!(
        wave27_out.status.code(),
        Some(1),
        "wave27 rust-nickel-drift should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&wave27_out.stdout),
        String::from_utf8_lossy(&wave27_out.stderr),
    );
    let wave27_json: serde_json::Value =
        serde_json::from_slice(&wave27_out.stdout).expect("parse wave27 rust-nickel-drift JSON");
    let wave27_diags = wave27_json["diagnostics"].as_array().expect("diagnostics");
    assert!(
        wave27_diags.iter().any(|diag| diag["rule_id"] == "vein/rust-nickel-drift"
            && diag["symbol"] == "Blake3HexWeaker"
            && diag["counterpart_symbol"] == "is_blake3_hex_chars"),
        "expected Blake3HexWeaker <-> is_blake3_hex_chars drift: {wave27_json:#}"
    );
    assert!(
        wave27_diags.iter().any(|diag| diag["rule_id"] == "vein/rust-nickel-drift"
            && diag["symbol"] == "Blake3HexStrict"
            && diag["counterpart_symbol"] == "is_blake3_hex_bytes_fn_path"),
        "expected Blake3HexStrict <-> is_blake3_hex_bytes_fn_path drift: {wave27_json:#}"
    );

    // Wave 26 digest-domain stem alias: consolidated `valid_digest` pairs with `Blake3Hex`
    // while `Blake3Algorithm` literal-enum tag remains suppressed.
    let digest_repo = temp.path().join("wave26-digest-alias");
    write_source(
        &digest_repo,
        "src/lib.rs",
        r#"const BLAKE3_HEX_LENGTH: usize = blake3::OUT_LEN * 2;

pub fn valid_digest(v: &str) -> bool {
    v.len() == BLAKE3_HEX_LENGTH && v.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
"#,
    );
    write_source(
        &digest_repo,
        "cairn-policy/contracts.ncl",
        r#"{
  Blake3Algorithm = std.contract.from_predicate (fun s => std.is_string s && s == "BLAKE3"),
  Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match "^[0-9a-fA-F]{64}$" s),
}
"#,
    );

    let digest_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--rust-nickel-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&digest_repo)
        .output()
        .expect("run digest-alias rust-nickel-drift seams");
    assert_eq!(
        digest_out.status.code(),
        Some(1),
        "digest-alias rust-nickel-drift should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&digest_out.stdout),
        String::from_utf8_lossy(&digest_out.stderr),
    );
    let digest_json: serde_json::Value = serde_json::from_slice(&digest_out.stdout).expect("parse digest-alias JSON");
    assert_eq!(digest_json["rule_counts"]["vein/rust-nickel-drift"], 1, "{digest_json:#}");
    let digest_diags = digest_json["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(digest_diags.len(), 1, "{digest_json:#}");
    assert_eq!(digest_diags[0]["rule_id"], "vein/rust-nickel-drift");
    assert_eq!(digest_diags[0]["symbol"], "Blake3Hex");
    assert_eq!(digest_diags[0]["counterpart_symbol"], "valid_digest");
    assert!(
        digest_diags[0]["message"].as_str().expect("message").contains("shared stems: digest"),
        "expected digest stem alias note: {digest_json:#}"
    );
}
