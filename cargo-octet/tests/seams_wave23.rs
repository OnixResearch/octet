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

fn run_git(repo: &Path, args: &[&str]) {
    let status = Command::new("git").arg("-C").arg(repo).args(args).status().expect("run git");
    assert!(status.success(), "git {args:?} failed with {status}");
}

#[test]
fn cli_seams_wave36_non_empty_guard_drift_caught_and_cross_domain_suppressed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let canon_a = temp.path().join("canon-a");
    let canon_b = temp.path().join("canon-b");
    let drift_repo = temp.path().join("drift-empty");
    let other_domain = temp.path().join("other-domain");

    write_source(
        &canon_a,
        "src/lib.rs",
        r#"pub fn is_stable_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );
    write_source(
        &canon_b,
        "src/lib.rs",
        r#"pub fn valid_stable_id(s: &str) -> bool {
    s.len() >= 1 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );
    write_source(
        &drift_repo,
        "src/lib.rs",
        r#"pub fn is_stable_id(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );
    write_source(
        &other_domain,
        "src/lib.rs",
        r#"pub fn is_driver_mode(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );

    let out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--semantic-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&canon_a)
        .arg(&canon_b)
        .arg(&drift_repo)
        .output()
        .expect("run wave36 non-empty-guard semantic-drift");
    assert_eq!(
        out.status.code(),
        Some(1),
        "wave36 non-empty-guard drift should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("parse wave36 JSON");
    let drift_diags: Vec<&serde_json::Value> = json["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|diag| diag["rule_id"] == "vein/semantic-drift")
        .collect();
    assert_eq!(drift_diags.len(), 1, "expected same-domain non-empty-guard drift: {json:#}");
    assert_eq!(drift_diags[0]["repo"], "drift-empty");
    assert_eq!(drift_diags[0]["symbol"], "is_stable_id");

    // Cross-domain function with no shared name/stem must stay suppressed.
    let cross_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--semantic-drift", "--output-format", "json"])
        .arg(&canon_a)
        .arg(&canon_b)
        .arg(&other_domain)
        .output()
        .expect("run cross-domain semantic-drift");
    assert!(cross_out.status.success(), "{}", String::from_utf8_lossy(&cross_out.stderr));
    let cross_json: serde_json::Value = serde_json::from_slice(&cross_out.stdout).expect("parse cross-domain JSON");
    assert!(
        cross_json["rule_counts"].get("vein/semantic-drift").is_none(),
        "cross-domain function should not trigger semantic-drift: {cross_json:#}"
    );

    // Verify Wave 36 witness synthesis in vein-core produces the empty-string witness `""`.
    let ir_non_empty = "(and (ge (len $P0) int(1)) (iter_all (bytes $P0) $B0 (or (byte_set_contains $B0 [45]) (is_ascii_alphanumeric $B0))))";
    let ir_allow_empty = "(iter_all (bytes $P0) $B0 (or (byte_set_contains $B0 [45]) (is_ascii_alphanumeric $B0)))";
    assert_eq!(
        vein_core::semantic_drift::synthesize_full_input_witness(ir_non_empty, ir_allow_empty, None).as_deref(),
        Some("")
    );
}

#[test]
fn cli_seams_diff_base_filters_to_touched_hunks_and_fails_closed_on_non_git() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("diff-scoped-repo");
    fs::create_dir_all(&repo).expect("create repo dir");

    run_git(&repo, &["init"]);
    run_git(&repo, &["config", "user.name", "Octet Test"]);
    run_git(&repo, &["config", "user.email", "octet-test@example.com"]);

    // Base commit: two canonical non-empty validators plus an untouched exact-clone pair.
    write_source(
        &repo,
        "src/old.rs",
        r#"pub fn compute_old_a(xs: &[u64]) -> u64 {
    let mut acc = 0u64;
    for &x in xs {
        if x % 2 == 0 {
            acc = acc.wrapping_add(x.wrapping_mul(3).wrapping_add(1));
        } else {
            acc = acc.wrapping_add(x.wrapping_mul(5).wrapping_add(2));
        }
    }
    acc
}

pub fn compute_old_b(ys: &[u64]) -> u64 {
    let mut total = 0u64;
    for &y in ys {
        if y % 2 == 0 {
            total = total.wrapping_add(y.wrapping_mul(3).wrapping_add(1));
        } else {
            total = total.wrapping_add(y.wrapping_mul(5).wrapping_add(2));
        }
    }
    total
}
"#,
    );
    write_source(
        &repo,
        "src/canon.rs",
        r#"pub fn is_stable_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn valid_stable_id(s: &str) -> bool {
    s.len() >= 1 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "-m", "base"]);

    // Second commit: introduce a new drifting validator without touching src/old.rs.
    write_source(
        &repo,
        "src/new_drift.rs",
        r#"pub fn check_stable_id(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
"#,
    );
    run_git(&repo, &["add", "src/new_drift.rs"]);
    run_git(&repo, &["commit", "-m", "add drifting validator"]);

    // Without --diff-base, both untouched clones in src/old.rs and the drift in src/new_drift.rs
    // appear.
    let full_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--semantic-drift",
            "--min-tokens",
            "10",
            "--output-format",
            "json",
        ])
        .arg(&repo)
        .output()
        .expect("run unscoped seams");
    assert!(full_out.status.success(), "{}", String::from_utf8_lossy(&full_out.stderr));
    let full_json: serde_json::Value = serde_json::from_slice(&full_out.stdout).expect("parse full JSON");
    assert!(
        full_json["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .iter()
            .any(|diag| diag["path"] == "src/old.rs"),
        "unscoped scan should include src/old.rs clones: {full_json:#}"
    );

    // With --diff-base HEAD~1, only src/new_drift.rs survives; untouched src/old.rs is filtered out.
    let diff_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--semantic-drift",
            "--min-tokens",
            "10",
            "--diff-base",
            "HEAD~1",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run diff-base seams");
    assert_eq!(
        diff_out.status.code(),
        Some(1),
        "diff-base seams should exit 1 on touched drift; stdout={} stderr={}",
        String::from_utf8_lossy(&diff_out.stdout),
        String::from_utf8_lossy(&diff_out.stderr),
    );
    let diff_json: serde_json::Value = serde_json::from_slice(&diff_out.stdout).expect("parse diff-base JSON");
    let diff_diags = diff_json["diagnostics"].as_array().expect("diagnostics");
    assert!(!diff_diags.is_empty(), "expected diff-touched diagnostics: {diff_json:#}");
    assert!(
        diff_diags.iter().all(|diag| diag["path"] == "src/new_drift.rs"),
        "expected every diagnostic to be scoped to src/new_drift.rs (no src/old.rs or src/canon.rs): {diff_json:#}"
    );
    let drift_diags: Vec<&serde_json::Value> =
        diff_diags.iter().filter(|diag| diag["rule_id"] == "vein/semantic-drift").collect();
    assert_eq!(drift_diags.len(), 1, "expected 1 semantic-drift diagnostic: {diff_json:#}");
    assert_eq!(drift_diags[0]["path"], "src/new_drift.rs");
    assert_eq!(drift_diags[0]["symbol"], "check_stable_id");

    // With --diff-base HEAD (no working-tree changes), zero diagnostics survive and exit code is 0.
    let clean_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--semantic-drift",
            "--min-tokens",
            "10",
            "--diff-base",
            "HEAD",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run clean diff-base seams");
    assert!(
        clean_out.status.success(),
        "clean diff-base should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&clean_out.stdout),
        String::from_utf8_lossy(&clean_out.stderr),
    );
    let clean_json: serde_json::Value = serde_json::from_slice(&clean_out.stdout).expect("parse clean JSON");
    assert!(clean_json["diagnostics"].as_array().expect("diagnostics").is_empty());

    // On a non-git directory, --diff-base must fail closed with an error.
    let non_git = temp.path().join("not-a-git-repo");
    write_source(&non_git, "src/lib.rs", "pub fn id(x: u32) -> u32 { x }\n");
    let err_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--diff-base", "HEAD"])
        .arg(&non_git)
        .output()
        .expect("run diff-base on non-git dir");
    assert!(
        !err_out.status.success(),
        "diff-base on non-git dir must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&err_out.stdout),
        String::from_utf8_lossy(&err_out.stderr),
    );
}

#[test]
fn cli_seams_ban_raw_domain_validators_emits_structured_quick_fix_in_json_and_sarif() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("consumer-app");
    write_source(
        &repo,
        "src/lib.rs",
        r#"// Ad-hoc weakened re-implementation of canonical `is_blake3_hex` (allows uppercase).
pub fn is_blake3_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

// Renamed imperative loop re-implementation caught via canonical `algo_hash`.
pub fn custom_digest_check(s: &str) -> bool {
    if s.len() != 64 {
        return false;
    }
    for byte in s.bytes() {
        if !(byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) {
            return false;
        }
    }
    true
}

// Direct delegation to canonical validator must NOT be flagged.
pub fn delegated_check(s: &str) -> bool {
    content_identity_core::is_blake3_hex(s)
}
"#,
    );

    // Without `--ban-raw-domain-validators`, default mode exits 0.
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

    // JSON output with `--ban-raw-domain-validators --fail-on-seams`.
    let json_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--ban-raw-domain-validators",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run ban-raw-domain-validators json");
    assert_eq!(
        json_out.status.code(),
        Some(1),
        "ban-raw-domain-validators should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&json_out.stdout),
        String::from_utf8_lossy(&json_out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&json_out.stdout).expect("parse JSON");
    assert_eq!(report["rule_counts"]["octet.seams.raw_domain_validator"], 2, "{report:#}");
    let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 2, "{report:#}");

    let first = &diagnostics[0];
    assert_eq!(first["rule_id"], "octet.seams.raw_domain_validator");
    assert_eq!(first["path"], "src/lib.rs");
    assert_eq!(first["symbol"], "is_blake3_hex");
    assert_eq!(first["start_line"], 2);
    assert_eq!(first["end_line"], 4);
    assert_eq!(first["suggested_fix"]["canonical_import"], "use content_identity_core::is_blake3_hex;");
    assert_eq!(first["suggested_fix"]["newtype_recommendation"], "Blake3Hex::try_from(digest)");
    assert!(
        first["suggested_fix"]["replacement_snippet"]
            .as_str()
            .is_some_and(|snippet| snippet.contains("use content_identity_core::is_blake3_hex;")),
        "{first:#}"
    );

    let second = &diagnostics[1];
    assert_eq!(second["rule_id"], "octet.seams.raw_domain_validator");
    assert_eq!(second["symbol"], "custom_digest_check");
    assert_eq!(second["start_line"], 7);
    assert_eq!(second["end_line"], 17);
    assert_eq!(second["suggested_fix"]["canonical_import"], "use content_identity_core::is_blake3_hex;");
    assert_eq!(second["suggested_fix"]["newtype_recommendation"], "Blake3Hex::try_from(s)");

    // SARIF output with `--ban-raw-domain-validators --fail-on-seams`.
    let sarif_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--ban-raw-domain-validators",
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run ban-raw-domain-validators sarif");
    assert_eq!(sarif_out.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&sarif_out.stdout).expect("parse SARIF");
    assert_eq!(sarif["version"], "2.1.0");
    let results = sarif["runs"][0]["results"].as_array().expect("SARIF results");
    let raw_results: Vec<&serde_json::Value> =
        results.iter().filter(|result| result["ruleId"] == "octet.seams.raw_domain_validator").collect();
    assert_eq!(raw_results.len(), 2, "{sarif:#}");
    let sarif_first = raw_results[0];
    assert_eq!(
        sarif_first["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "consumer-app/src/lib.rs"
    );
    assert_eq!(sarif_first["locations"][0]["physicalLocation"]["region"]["startLine"], 2);
    assert_eq!(sarif_first["locations"][0]["physicalLocation"]["region"]["endLine"], 4);
    assert_eq!(
        sarif_first["properties"]["suggested_fix"]["canonical_import"],
        "use content_identity_core::is_blake3_hex;"
    );
    assert_eq!(sarif_first["properties"]["suggested_fix"]["newtype_recommendation"], "Blake3Hex::try_from(digest)");
    assert!(
        sarif_first["fixes"][0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"]
            .as_str()
            .is_some_and(|snippet| snippet.contains("use content_identity_core::is_blake3_hex;")),
        "{sarif_first:#}"
    );
}

#[test]
fn cli_seams_mir_json_passthrough_detects_mir_level_equivalence_and_fails_closed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("mir-workspace");
    write_source(&repo, "src/lib.rs", "pub fn noop() {}\n");

    let mir_manifest = temp.path().join("mir-manifest.json");
    fs::write(
        &mir_manifest,
        serde_json::json!({
            "schema_version": 1,
            "functions": [
                {
                    "repo": "alpha-repo",
                    "crate_name": "alpha_core",
                    "symbol": "validate_hex_a",
                    "path": "src/alpha.rs",
                    "line": 10,
                    "param_types": ["&str"],
                    "return_type": "bool",
                    "is_pure": true,
                    "has_mut_ref": false,
                    "normalized_mir_ops": [
                        "len($0)",
                        "eq(tmp0, 64)",
                        "bytes_all_lower_hex($0)",
                        "and(tmp1, tmp2)"
                    ]
                },
                {
                    "repo": "beta-repo",
                    "crate_name": "beta_core",
                    "symbol": "validate_hex_b",
                    "path": "src/beta.rs",
                    "line": 24,
                    "param_types": ["&str"],
                    "return_type": "bool",
                    "is_pure": true,
                    "has_mut_ref": false,
                    "normalized_mir_ops": [
                        "len($0)",
                        "eq(tmp0, 64)",
                        "bytes_all_lower_hex($0)",
                        "and(tmp1, tmp2)"
                    ]
                },
                {
                    "repo": "gamma-repo",
                    "crate_name": "gamma_io",
                    "symbol": "impure_check",
                    "path": "src/gamma.rs",
                    "line": 5,
                    "param_types": ["&str"],
                    "return_type": "bool",
                    "is_pure": true,
                    "has_mut_ref": false,
                    "normalized_mir_ops": [
                        "std::fs::read_to_string($0)",
                        "len($0)"
                    ]
                }
            ]
        })
        .to_string(),
    )
    .expect("write MIR JSON manifest");

    // JSON output with `--mir-json <PATH> --fail-on-seams`.
    let json_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--mir-json",
            mir_manifest.to_str().expect("utf8 mir path"),
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run mir-json seams");
    assert_eq!(
        json_out.status.code(),
        Some(1),
        "mir-json seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&json_out.stdout),
        String::from_utf8_lossy(&json_out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&json_out.stdout).expect("parse MIR seams JSON");
    assert_eq!(report["rule_counts"]["vein/mir-equiv"], 2, "{report:#}");
    let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
    assert!(
        diagnostics.iter().any(|d| d["rule_id"] == "vein/mir-equiv"
            && d["symbol"] == "alpha_core::validate_hex_a"
            && d["counterpart_symbol"] == "beta_core::validate_hex_b"),
        "{report:#}"
    );
    assert!(
        diagnostics.iter().all(|d| d["symbol"] != "gamma_io::impure_check"),
        "impure MIR function must be rejected fail-closed: {report:#}"
    );

    // SARIF output deduplicates the symmetric MIR equivalence pair into 1 result.
    let sarif_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--mir-json",
            mir_manifest.to_str().expect("utf8 mir path"),
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run mir-json sarif");
    assert_eq!(sarif_out.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&sarif_out.stdout).expect("parse MIR SARIF");
    let mir_results: Vec<&serde_json::Value> = sarif["runs"][0]["results"]
        .as_array()
        .expect("SARIF results")
        .iter()
        .filter(|result| result["ruleId"] == "vein/mir-equiv")
        .collect();
    assert_eq!(mir_results.len(), 1, "{sarif:#}");

    // Invalid MIR JSON fails closed with non-zero exit.
    let bad_mir = temp.path().join("bad-mir.json");
    fs::write(&bad_mir, r#"{"schema_version": 999, "functions": []}"#).expect("write bad MIR JSON");
    let err_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--mir-json", bad_mir.to_str().expect("utf8")])
        .arg(&repo)
        .output()
        .expect("run invalid mir-json");
    assert!(
        !err_out.status.success(),
        "invalid mir-json must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&err_out.stdout),
        String::from_utf8_lossy(&err_out.stderr),
    );
}

#[test]
fn cli_seams_ban_raw_domain_strings_kamacite_receipt_rustfix_and_sarif() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("boundary-app");
    let original_source = r#"use std::borrow::Cow;

pub struct Envelope {
    pub blake3_hex: String,
    pub tenant_slug: Option<String>,
    pub repo_slug: Cow<'static, str>,
    pub label: String,
    pub stable_id: StableId,
}

pub fn verify(b3_digest: &str, commit_sha: &str) -> bool {
    !b3_digest.is_empty() && !commit_sha.is_empty()
}

fn private_check(blake3_hex: &str) -> bool {
    !blake3_hex.is_empty()
}
"#;
    write_source(&repo, "src/lib.rs", original_source);

    let receipt_path = temp.path().join("kamacite-receipt.json");
    fs::write(
        &receipt_path,
        serde_json::json!({
            "passed": true,
            "receipt": {
                "schema_version": "kamacite.domain-types-codegen.v1",
                "crate_name": "onix-domain-types",
                "contracts": [
                    {
                        "type_name": "TenantSlug",
                        "binding_name": "TenantSlugContract",
                        "source_path": "schemas/tenant.ncl",
                        "pattern": "^[a-z0-9]+(-[a-z0-9]+)*$"
                    }
                ]
            }
        })
        .to_string(),
    )
    .expect("write kamacite receipt");

    let rustfix_path = temp.path().join("rustfix-plan.json");

    // 1. JSON output + --emit-rustfix
    let json_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--ban-raw-domain-strings",
            "--kamacite-receipt",
            receipt_path.to_str().expect("utf8 receipt path"),
            "--emit-rustfix",
            rustfix_path.to_str().expect("utf8 rustfix path"),
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run ban-raw-domain-strings json");
    assert_eq!(
        json_out.status.code(),
        Some(1),
        "ban-raw-domain-strings should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&json_out.stdout),
        String::from_utf8_lossy(&json_out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&json_out.stdout).expect("parse JSON");
    assert_eq!(report["rule_counts"]["octet.seams.raw_domain_string_field"], 5, "{report:#}");
    let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 5, "{report:#}");
    assert!(
        diagnostics.iter().all(|d| d["symbol"] != "Envelope::label"
            && d["symbol"] != "Envelope::stable_id"
            && d["symbol"] != "private_check::blake3_hex"),
        "unexpected non-boundary or private finding: {report:#}"
    );

    // 2. SARIF 2.1.0 output includes properties.suggested_fix AND fixes[] with exact byte/line regions.
    let sarif_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--ban-raw-domain-strings",
            "--kamacite-receipt",
            receipt_path.to_str().expect("utf8 receipt path"),
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run ban-raw-domain-strings sarif");
    assert_eq!(sarif_out.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&sarif_out.stdout).expect("parse SARIF");
    assert_eq!(sarif["version"], "2.1.0");
    let boundary_results: Vec<&serde_json::Value> = sarif["runs"][0]["results"]
        .as_array()
        .expect("SARIF results")
        .iter()
        .filter(|result| result["ruleId"] == "octet.seams.raw_domain_string_field")
        .collect();
    assert_eq!(boundary_results.len(), 5, "{sarif:#}");
    let first_sarif = boundary_results[0];
    assert_eq!(first_sarif["properties"]["suggested_fix"]["replacement_type"], "Blake3Hex");
    assert!(first_sarif["properties"]["suggested_fix"]["byte_start"].as_u64().is_some());
    assert!(first_sarif["properties"]["suggested_fix"]["byte_end"].as_u64().is_some());
    assert_eq!(
        first_sarif["fixes"][0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"],
        "Blake3Hex"
    );
    assert!(
        first_sarif["fixes"][0]["artifactChanges"][0]["replacements"][0]["deletedRegion"]["byteOffset"]
            .as_u64()
            .is_some()
    );

    // 3. Apply the emitted rustfix plan mechanically and verify re-running seams exits 0.
    let plan: serde_json::Value =
        serde_json::from_slice(&fs::read(&rustfix_path).expect("read rustfix plan")).expect("parse rustfix plan");
    assert_eq!(plan["schema"], "octet.seams.rustfix-plan.v1");
    let replacements = plan["replacements"].as_array().expect("replacements");
    assert_eq!(replacements.len(), 5, "{plan:#}");
    let mut patched = original_source.to_owned();
    for rep in replacements.iter().rev() {
        assert_eq!(rep["rule_id"], "octet.seams.raw_domain_string_field");
        assert_eq!(rep["path"], "src/lib.rs");
        let start = rep["byte_start"].as_u64().expect("byte_start") as usize;
        let end = rep["byte_end"].as_u64().expect("byte_end") as usize;
        let replacement = rep["replacement"].as_str().expect("replacement");
        patched.replace_range(start..end, replacement);
    }
    write_source(&repo, "src/lib.rs", &patched);

    let after_fix = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--ban-raw-domain-strings",
            "--kamacite-receipt",
            receipt_path.to_str().expect("utf8 receipt path"),
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run seams after rustfix");
    assert!(
        after_fix.status.success(),
        "after applying rustfix plan, seams should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&after_fix.stdout),
        String::from_utf8_lossy(&after_fix.stderr),
    );
    let after_report: serde_json::Value = serde_json::from_slice(&after_fix.stdout).expect("parse post-fix JSON");
    assert!(after_report["diagnostics"].as_array().expect("diagnostics").is_empty());

    // 4. Invalid Kamacite receipt fails closed.
    let bad_receipt = temp.path().join("bad-kamacite-receipt.json");
    fs::write(&bad_receipt, r#"{"schema_version": "unknown.v0", "contracts": []}"#).expect("write bad receipt");
    let err_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--kamacite-receipt",
            bad_receipt.to_str().expect("utf8"),
        ])
        .arg(&repo)
        .output()
        .expect("run invalid kamacite receipt");
    assert!(
        !err_out.status.success(),
        "invalid kamacite receipt must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&err_out.stdout),
        String::from_utf8_lossy(&err_out.stderr),
    );
}

#[test]
fn cli_seams_skips_generated_domain_types_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let crate_a = temp.path().join("service-a");
    let crate_b = temp.path().join("service-b");
    let generated_domain_types = r#"//! Generated by kamacite-validate (`kamacite.domain-types-codegen.v1`). Do not edit by hand.
pub struct RawMirror {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 64 {
        return false;
    }
    bytes.iter().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#;
    write_source(&crate_a, "src/domain_types.rs", generated_domain_types);
    write_source(&crate_b, "src/domain_types.rs", generated_domain_types);
    write_source(
        &crate_a,
        "src/auto.rs",
        "// @generated\npub fn dup(x: u32) -> u32 { let y = x + 1; let z = y * 2; z + x }\n",
    );
    write_source(
        &crate_b,
        "src/auto.rs",
        "// @generated\npub fn dup(x: u32) -> u32 { let y = x + 1; let z = y * 2; z + x }\n",
    );
    write_source(&crate_a, "src/lib.rs", "pub fn a_only() -> u32 { 1 }\n");
    write_source(&crate_b, "src/lib.rs", "pub fn b_only() -> u32 { 2 }\n");

    let out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--min-tokens",
            "10",
            "--ban-raw-domain-validators",
            "--ban-raw-domain-strings",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&crate_a)
        .arg(&crate_b)
        .output()
        .expect("run seams with generated files");
    assert!(
        out.status.success(),
        "generated files should produce 0 findings; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("parse JSON");
    assert_eq!(report["files_scanned"], 2, "{report:#}");
    assert!(report["diagnostics"].as_array().expect("diagnostics").is_empty(), "{report:#}");
    let skipped = report["skipped"].as_array().expect("skipped");
    assert_eq!(skipped.len(), 4, "{report:#}");
    assert!(skipped.iter().all(|entry| entry["reason"] == "generated source file"), "{report:#}");
}

#[test]
fn cli_seams_changed_only_scans_only_changed_files_and_rejects_missing_diff_base() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("changed-only-e2e");

    // 1. `--changed-only` without `--diff-base` must fail closed with a clear CLI error.
    let err_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--changed-only"])
        .arg(&repo)
        .output()
        .expect("run changed-only without diff-base");
    assert!(
        !err_out.status.success(),
        "--changed-only without --diff-base must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&err_out.stdout),
        String::from_utf8_lossy(&err_out.stderr),
    );
    let stderr = String::from_utf8_lossy(&err_out.stderr);
    assert!(stderr.contains("--diff-base"), "expected --diff-base hint in stderr: {stderr}");

    // 2. Multi-file git repository where only 1 file is modified.
    write_source(&repo, "src/untouched_1.rs", "pub struct U1 { pub blake3_hex: String }\n");
    write_source(&repo, "src/untouched_2.rs", "pub struct U2 { pub git_rev: String }\n");
    write_source(
        &repo,
        "src/untouched_3.rs",
        "pub fn is_blake3_hex(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }\n",
    );
    write_source(&repo, "src/changed.rs", "pub fn ok() -> u32 { 42 }\n");

    let run_git = |args: &[&str]| {
        let status = Command::new("git").args(args).current_dir(&repo).status().expect("run git");
        assert!(status.success(), "git {args:?} failed");
    };
    run_git(&["init", "-q"]);
    run_git(&["config", "user.email", "test@example.com"]);
    run_git(&["config", "user.name", "Test User"]);
    run_git(&["add", "."]);
    run_git(&["commit", "-q", "-m", "initial"]);

    write_source(
        &repo,
        "src/changed.rs",
        r#"pub struct ChangedEnvelope {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );

    let out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--diff-base",
            "HEAD",
            "--changed-only",
            "--ban-raw-domain-strings",
            "--ban-raw-domain-validators",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo)
        .output()
        .expect("run changed-only seams");
    assert_eq!(
        out.status.code(),
        Some(1),
        "changed-only seams should exit 1 on violations in changed file; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("parse changed-only JSON");
    assert_eq!(report["files_scanned"], 1, "{report:#}");
    assert_eq!(report["rule_counts"]["octet.seams.raw_domain_string_field"], 1, "{report:#}");
    assert_eq!(report["rule_counts"]["octet.seams.raw_domain_validator"], 1, "{report:#}");
    let diagnostics = report["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 2, "{report:#}");
    assert!(
        diagnostics.iter().all(|d| d["path"] == "src/changed.rs"),
        "only changed file diagnostics should be reported: {report:#}"
    );
}

#[test]
fn cli_seams_cache_dir_is_bit_identical_across_cold_warm_and_invalidates_on_change() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("cached-e2e");
    let cache_dir = temp.path().join("cache-store");

    write_source(
        &repo,
        "src/lib.rs",
        r#"pub struct Payload {
    pub blake3_hex: String,
}

pub fn is_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
"#,
    );
    write_source(&repo, "src/generated.rs", "// @generated\npub struct Gen { pub blake3_hex: String }\n");

    let run_seams = |extra: &[&str]| {
        Command::new(CARGO_OCTET_BIN)
            .args([
                "octet",
                "seams",
                "--ban-raw-domain-strings",
                "--ban-raw-domain-validators",
                "--output-format",
                "json",
            ])
            .args(extra)
            .arg(&repo)
            .output()
            .expect("run seams")
    };

    let cache_str = cache_dir.to_str().expect("utf8 cache dir");
    let cold = run_seams(&["--cache-dir", cache_str]);
    assert!(cold.status.success(), "cold run failed: {}", String::from_utf8_lossy(&cold.stderr));
    let warm = run_seams(&["--cache-dir", cache_str]);
    assert!(warm.status.success(), "warm run failed: {}", String::from_utf8_lossy(&warm.stderr));
    let uncached = run_seams(&["--cache-dir", cache_str, "--no-cache"]);
    assert!(uncached.status.success(), "uncached run failed: {}", String::from_utf8_lossy(&uncached.stderr));

    assert_eq!(cold.stdout, warm.stdout, "cold and warm JSON must be bit-for-bit identical");
    assert_eq!(cold.stdout, uncached.stdout, "cached and --no-cache JSON must be bit-for-bit identical");
    let cold_json: serde_json::Value = serde_json::from_slice(&cold.stdout).expect("parse cold JSON");
    assert_eq!(cold_json["schema_version"], "octet-seams/v1");
    assert_eq!(cold_json["rule_counts"]["octet.seams.raw_domain_string_field"], 1);
    assert_eq!(cold_json["rule_counts"]["octet.seams.raw_domain_validator"], 1);

    // Modify file -> cache invalidates and reflects new clean file.
    write_source(
        &repo,
        "src/lib.rs",
        "pub struct Payload { pub label: String }\npub fn clean(s: &str) -> bool { !s.is_empty() }\n",
    );
    let after_edit = run_seams(&["--cache-dir", cache_str]);
    assert!(after_edit.status.success(), "post-edit run failed: {}", String::from_utf8_lossy(&after_edit.stderr));
    let after_json: serde_json::Value = serde_json::from_slice(&after_edit.stdout).expect("parse post-edit JSON");
    assert!(after_json["diagnostics"].as_array().expect("diagnostics").is_empty(), "{after_json:#}");
}

#[test]
fn cli_seams_nickel_drift_detects_uppercase_hex_in_json_and_sarif_with_witness_and_fix() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo_canon = temp.path().join("canon-policy");
    let repo_drift = temp.path().join("drift-policy");

    write_source(
        &repo_canon,
        "contracts.ncl",
        r#"let Blake3HexContract = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.is_match "^[0-9a-f]{64}$" value
) in
{ Blake3HexContract }
"#,
    );
    write_source(
        &repo_drift,
        "contracts.ncl",
        r#"let Blake3HexContract = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.is_match "^[0-9a-fA-F]{64}$" value
) in
{ Blake3HexContract }
"#,
    );

    // Without `--nickel-drift`, default seams stays clean (exit 0).
    let default_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--output-format", "json", "--fail-on-seams"])
        .arg(&repo_canon)
        .arg(&repo_drift)
        .output()
        .expect("run default seams");
    assert!(
        default_out.status.success(),
        "default seams should exit 0; stdout={} stderr={}",
        String::from_utf8_lossy(&default_out.stdout),
        String::from_utf8_lossy(&default_out.stderr),
    );

    let expected_witness = "A".repeat(64);

    // JSON output (`octet-seams/v1`) with `--nickel-drift --fail-on-seams`.
    let json_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--nickel-drift",
            "--output-format",
            "json",
            "--fail-on-seams",
        ])
        .arg(&repo_canon)
        .arg(&repo_drift)
        .output()
        .expect("run nickel-drift json");
    assert_eq!(
        json_out.status.code(),
        Some(1),
        "nickel-drift --fail-on-seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&json_out.stdout),
        String::from_utf8_lossy(&json_out.stderr),
    );
    let report: serde_json::Value = serde_json::from_slice(&json_out.stdout).expect("parse nickel-drift JSON");
    assert_eq!(report["schema_version"], "octet-seams/v1");
    assert_eq!(report["rule_counts"]["vein/nickel-drift"], 1, "{report:#}");
    let diag = report["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .find(|d| d["rule_id"] == "vein/nickel-drift")
        .expect("vein/nickel-drift diagnostic");
    assert_eq!(diag["drift_symbol"], "Blake3HexContract", "{diag:#}");
    assert_eq!(diag["drift_path"], "contracts.ncl", "{diag:#}");
    assert_eq!(diag["drift_line"], 1, "{diag:#}");
    assert_eq!(diag["relation"], "strictly-weaker", "{diag:#}");
    assert_eq!(diag["witness"], expected_witness, "{diag:#}");
    let suggested_fix = diag["suggested_fix"].as_object().expect("suggested_fix object");
    assert_eq!(suggested_fix["replacement_snippet"].as_str(), Some("\"^[0-9a-f]{64}$\""), "{diag:#}");
    assert!(suggested_fix["byte_start"].as_u64().is_some(), "{diag:#}");
    assert!(suggested_fix["byte_end"].as_u64().is_some(), "{diag:#}");

    // SARIF 2.1.0 output with `--nickel-drift --fail-on-seams`.
    let sarif_out = Command::new(CARGO_OCTET_BIN)
        .args([
            "octet",
            "seams",
            "--nickel-drift",
            "--output-format",
            "sarif",
            "--fail-on-seams",
        ])
        .arg(&repo_canon)
        .arg(&repo_drift)
        .output()
        .expect("run nickel-drift sarif");
    assert_eq!(
        sarif_out.status.code(),
        Some(1),
        "nickel-drift sarif --fail-on-seams should exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&sarif_out.stdout),
        String::from_utf8_lossy(&sarif_out.stderr),
    );
    let sarif: serde_json::Value = serde_json::from_slice(&sarif_out.stdout).expect("parse nickel-drift SARIF");
    assert_eq!(sarif["version"], "2.1.0");
    let results = sarif["runs"][0]["results"].as_array().expect("SARIF results");
    let result = results.iter().find(|r| r["ruleId"] == "vein/nickel-drift").expect("vein/nickel-drift SARIF result");
    let props = result["properties"].as_object().expect("SARIF properties");
    assert_eq!(props["drift_symbol"], "Blake3HexContract", "{result:#}");
    assert_eq!(props["drift_path"], "contracts.ncl", "{result:#}");
    assert_eq!(props["drift_line"], 1, "{result:#}");
    assert_eq!(props["relation"], "strictly-weaker", "{result:#}");
    assert_eq!(props["witness"], expected_witness, "{result:#}");
    assert!(props["suggested_fix"].is_object(), "{result:#}");
    let fixes = result["fixes"].as_array().expect("SARIF fixes[]");
    assert_eq!(fixes.len(), 1, "{result:#}");
    assert_eq!(
        fixes[0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"], "\"^[0-9a-f]{64}$\"",
        "{result:#}"
    );
}

#[test]
fn seams_skips_external_test_module_files_unless_include_tests() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("external-tests-skip");
    write_source(&repo, "src/lib.rs", "pub fn ok() -> i32 { 1 }\n");
    write_source(
        &repo,
        "src/ink/tests.rs",
        r#"
fn helper_a(x: i32) -> i32 {
    let a = x + 1;
    let b = a * 2;
    let c = b + 3;
    let d = c * 4;
    let e = d + 5;
    let f = e * 6;
    f + a + b + c + d + e
}

fn helper_b(x: i32) -> i32 {
    let a = x + 1;
    let b = a * 2;
    let c = b + 3;
    let d = c * 4;
    let e = d + 5;
    let f = e * 6;
    f + a + b + c + d + e
}
"#,
    );

    let default_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--output-format", "json"])
        .arg(&repo)
        .output()
        .expect("run seams default");
    assert!(default_out.status.success(), "{}", String::from_utf8_lossy(&default_out.stderr));
    let default_report: serde_json::Value = serde_json::from_slice(&default_out.stdout).expect("parse default json");
    assert_eq!(
        default_report["files_scanned"], 1,
        "src/ink/tests.rs must be skipped by default: {default_report:#}"
    );

    let include_out = Command::new(CARGO_OCTET_BIN)
        .args(["octet", "seams", "--include-tests", "--output-format", "json"])
        .arg(&repo)
        .output()
        .expect("run seams --include-tests");
    assert!(include_out.status.success(), "{}", String::from_utf8_lossy(&include_out.stderr));
    let include_report: serde_json::Value = serde_json::from_slice(&include_out.stdout).expect("parse include json");
    assert_eq!(
        include_report["files_scanned"], 2,
        "src/ink/tests.rs must be scanned with --include-tests: {include_report:#}"
    );
}
