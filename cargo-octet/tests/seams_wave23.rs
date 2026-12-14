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
