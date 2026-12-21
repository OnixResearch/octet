use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn cargo_octet_bin() -> &'static str {
    env!("CARGO_BIN_EXE_cargo-octet")
}

fn run_cargo_octet(args: &[&str], current_dir: &Path) -> std::process::Output {
    Command::new(cargo_octet_bin())
        .args(args)
        .current_dir(current_dir)
        .output()
        .expect("run cargo-octet")
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, contents).expect("write fixture file");
}

#[test]
fn fix_dry_run_and_live_apply_seams_generated_rustfix_plan() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("demo-repo");
    let src_file = repo.join("src/lib.rs");
    let original = r#"pub struct ArtifactRecord {
    pub blake3_hex: String,
    pub store_id: String,
}

pub fn lookup(blake3_hex: &str) -> bool {
    !blake3_hex.is_empty()
}
"#;
    write_file(&src_file, original);

    let plan_path = temp.path().join("rustfix-plan.json");
    let seams_out = run_cargo_octet(
        &[
            "octet",
            "seams",
            "--ban-raw-domain-strings",
            "--emit-rustfix",
            plan_path.to_str().expect("utf8 plan path"),
            "--output-format",
            "json",
            repo.to_str().expect("utf8 repo path"),
        ],
        temp.path(),
    );
    assert!(
        seams_out.status.success(),
        "seams failed: {}",
        String::from_utf8_lossy(&seams_out.stderr)
    );
    assert!(plan_path.is_file(), "rustfix plan should be emitted");

    let plan_json: Value =
        serde_json::from_slice(&fs::read(&plan_path).expect("read plan")).expect("parse plan json");
    assert_eq!(plan_json["schema"], "octet.seams.rustfix-plan.v1");
    let replacement_count = plan_json["replacements"]
        .as_array()
        .expect("replacements array")
        .len();
    assert!(
        replacement_count >= 2,
        "expected >= 2 raw-domain-string replacements, got {plan_json}"
    );

    // 1. Dry-run must validate and emit octet.fix.v1 JSON without modifying disk.
    let dry_out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8 plan path"),
            "--root",
            repo.to_str().expect("utf8 repo path"),
            "--dry-run",
            "--output-format",
            "json",
        ],
        temp.path(),
    );
    assert!(
        dry_out.status.success(),
        "dry-run fix failed: {}",
        String::from_utf8_lossy(&dry_out.stderr)
    );
    let dry_json: Value = serde_json::from_slice(&dry_out.stdout).expect("parse dry-run json");
    assert_eq!(dry_json["schema"], "octet.fix.v1");
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["files_modified"], 1);
    assert_eq!(dry_json["edits_applied"], replacement_count);
    assert_eq!(dry_json["files"][0]["path"], "src/lib.rs");
    assert_eq!(dry_json["files"][0]["syntax_verified"], true);
    assert_eq!(
        fs::read_to_string(&src_file).expect("read after dry-run"),
        original,
        "dry-run must not modify source file"
    );

    // 2. Live application must atomically apply edits and produce valid Rust syntax.
    let live_out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8 plan path"),
            "--root",
            repo.to_str().expect("utf8 repo path"),
            "--output-format",
            "json",
        ],
        temp.path(),
    );
    assert!(
        live_out.status.success(),
        "live fix failed: {}",
        String::from_utf8_lossy(&live_out.stderr)
    );
    let live_json: Value = serde_json::from_slice(&live_out.stdout).expect("parse live json");
    assert_eq!(live_json["schema"], "octet.fix.v1");
    assert_eq!(live_json["dry_run"], false);
    assert_eq!(live_json["files_modified"], 1);
    assert_eq!(live_json["edits_applied"], replacement_count);

    let updated = fs::read_to_string(&src_file).expect("read after live apply");
    assert_ne!(updated, original, "live apply must modify source file");
    assert!(
        updated.contains("pub blake3_hex: Blake3Hex"),
        "expected struct field blake3_hex -> Blake3Hex in:\n{updated}"
    );
    assert!(
        updated.contains("pub fn lookup(blake3_hex: &Blake3Hex)"),
        "expected fn param blake3_hex -> &Blake3Hex in:\n{updated}"
    );
    syn::parse_file(&updated).expect("patched Rust file must parse cleanly");

    // 3. Re-running seams on the fixed repo must report 0 raw-domain-string findings.
    let recheck_out = run_cargo_octet(
        &[
            "octet",
            "seams",
            "--ban-raw-domain-strings",
            "--output-format",
            "json",
            repo.to_str().expect("utf8 repo path"),
        ],
        temp.path(),
    );
    assert!(
        recheck_out.status.success(),
        "recheck seams failed: {}",
        String::from_utf8_lossy(&recheck_out.stderr)
    );
    let recheck_json: Value = serde_json::from_slice(&recheck_out.stdout).expect("parse recheck json");
    let remaining: Vec<&Value> = recheck_json["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|diag| diag["rule_id"] == "octet.seams.raw_domain_string_field")
        .collect();
    assert!(
        remaining.is_empty(),
        "expected 0 remaining raw_domain_string_field diagnostics after fix, got {remaining:?}"
    );
}

#[test]
fn fix_rejects_overlapping_spans_without_writing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    let target = repo.join("src/lib.rs");
    let original = "pub fn answer() -> u32 {\n    42\n}\n";
    write_file(&target, original);

    let plan_path = temp.path().join("overlap.json");
    write_file(
        &plan_path,
        r#"{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {
      "path": "src/lib.rs",
      "byte_start": 4,
      "byte_end": 12,
      "replacement": "fn one()"
    },
    {
      "path": "src/lib.rs",
      "byte_start": 10,
      "byte_end": 16,
      "replacement": "two()"
    }
  ]
}
"#,
    );

    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8 plan path"),
            "--root",
            repo.to_str().expect("utf8 repo path"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "overlapping spans must fail closed");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("overlapping byte spans"), "unexpected stderr: {stderr}");
    assert_eq!(fs::read_to_string(&target).expect("read target"), original);
}

#[test]
fn fix_rejects_invalid_rust_syntax_transactional_all_or_nothing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    let good = repo.join("src/a_good.rs");
    let bad = repo.join("src/b_bad.rs");
    let good_orig = "pub fn ok() -> u32 { 1 }\n";
    let bad_orig = "pub fn broken() -> u32 { 2 }\n";
    write_file(&good, good_orig);
    write_file(&bad, bad_orig);

    let good_start = good_orig.find('1').expect("find 1");
    let bad_start = bad_orig.find('2').expect("find 2");

    let plan_path = temp.path().join("bad-syntax.json");
    write_file(
        &plan_path,
        &format!(
            r#"{{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {{
      "path": "src/a_good.rs",
      "byte_start": {good_start},
      "byte_end": {},
      "replacement": "100"
    }},
    {{
      "path": "src/b_bad.rs",
      "byte_start": {bad_start},
      "byte_end": {},
      "replacement": "{{{{ invalid rust +++"
    }}
  ]
}}
"#,
            good_start + 1,
            bad_start + 1
        ),
    );

    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8 plan path"),
            "--root",
            repo.to_str().expect("utf8 repo path"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "invalid Rust syntax must fail closed");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Rust syntax validation failed"), "unexpected stderr: {stderr}");
    assert_eq!(
        fs::read_to_string(&good).expect("read good"),
        good_orig,
        "transactional fix must not write earlier files when a later file fails syntax validation"
    );
    assert_eq!(fs::read_to_string(&bad).expect("read bad"), bad_orig);
}

#[test]
fn fix_validates_nickel_syntax_and_rejects_broken_nickel() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    let ncl = repo.join("policy/rule.ncl");
    let original = "{ version = 1 }\n";
    write_file(&ncl, original);

    let idx = original.find('1').expect("find 1");
    let bad_plan = temp.path().join("bad-ncl.json");
    write_file(
        &bad_plan,
        &format!(
            r#"{{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {{
      "path": "policy/rule.ncl",
      "byte_start": {idx},
      "byte_end": {},
      "replacement": "\"unterminated"
    }}
  ]
}}
"#,
            idx + 1
        ),
    );

    let bad_out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            bad_plan.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
        ],
        temp.path(),
    );
    assert!(!bad_out.status.success(), "broken Nickel syntax must fail closed");
    let stderr = String::from_utf8_lossy(&bad_out.stderr);
    assert!(stderr.contains("Nickel syntax validation failed"), "unexpected stderr: {stderr}");
    assert_eq!(fs::read_to_string(&ncl).expect("read ncl"), original);

    let good_plan = temp.path().join("good-ncl.json");
    write_file(
        &good_plan,
        &format!(
            r#"{{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {{
      "path": "policy/rule.ncl",
      "byte_start": {idx},
      "byte_end": {},
      "replacement": "2"
    }}
  ]
}}
"#,
            idx + 1
        ),
    );
    let good_out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            good_plan.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
            "--output-format",
            "json",
        ],
        temp.path(),
    );
    assert!(
        good_out.status.success(),
        "valid Nickel fix failed: {}",
        String::from_utf8_lossy(&good_out.stderr)
    );
    let report: Value = serde_json::from_slice(&good_out.stdout).expect("parse json");
    assert_eq!(report["files"][0]["syntax_verified"], true);
    assert_eq!(fs::read_to_string(&ncl).expect("read updated ncl"), "{ version = 2 }\n");
}

#[test]
fn fix_rejects_path_traversal_unknown_schema_and_out_of_bounds() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).expect("create repo");
    let outside = temp.path().join("escape.rs");
    let outside_orig = "pub fn secret() {}\n";
    write_file(&outside, outside_orig);

    // 1. Path traversal `../escape.rs`
    let traversal_plan = temp.path().join("traversal.json");
    write_file(
        &traversal_plan,
        r#"{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {
      "path": "../escape.rs",
      "byte_start": 0,
      "byte_end": 3,
      "replacement": "pub"
    }
  ]
}
"#,
    );
    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            traversal_plan.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "path traversal must fail closed");
    assert_eq!(fs::read_to_string(&outside).expect("read outside"), outside_orig);

    // 2. Unknown schema
    let schema_plan = temp.path().join("bad-schema.json");
    write_file(
        &schema_plan,
        r#"{
  "schema": "octet.seams.rustfix-plan.v999",
  "replacements": []
}
"#,
    );
    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            schema_plan.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "unknown schema must fail closed");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unsupported rustfix plan schema"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 3. Out-of-bounds byte offset
    let inner = repo.join("src/lib.rs");
    write_file(&inner, "pub fn hi() {}\n");
    let oob_plan = temp.path().join("oob.json");
    write_file(
        &oob_plan,
        r#"{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {
      "path": "src/lib.rs",
      "byte_start": 0,
      "byte_end": 9999,
      "replacement": "pub fn bye() {}"
    }
  ]
}
"#,
    );
    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            oob_plan.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "out-of-bounds byte span must fail closed");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("out of bounds"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[cfg(unix)]
#[test]
fn fix_rejects_symlinked_target_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    fs::create_dir_all(repo.join("src")).expect("create src");
    let outside = temp.path().join("real.rs");
    let outside_orig = "pub fn real() -> u32 { 1 }\n";
    write_file(&outside, outside_orig);

    let link = repo.join("src/link.rs");
    std::os::unix::fs::symlink(&outside, &link).expect("create symlink");

    let plan_path = temp.path().join("symlink.json");
    write_file(
        &plan_path,
        r#"{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {
      "path": "src/link.rs",
      "byte_start": 23,
      "byte_end": 24,
      "replacement": "2"
    }
  ]
}
"#,
    );

    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
        ],
        temp.path(),
    );
    assert!(!out.status.success(), "symlinked target must fail closed");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("symlink"), "unexpected stderr: {stderr}");
    assert_eq!(fs::read_to_string(&outside).expect("read outside"), outside_orig);
}

#[test]
fn fix_human_output_format_reports_summary() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path().join("repo");
    let target = repo.join("src/lib.rs");
    let original = "pub fn value() -> u32 { 1 }\n";
    write_file(&target, original);
    let idx = original.find('1').expect("find 1");

    let plan_path = temp.path().join("human.json");
    write_file(
        &plan_path,
        &format!(
            r#"{{
  "schema": "octet.seams.rustfix-plan.v1",
  "replacements": [
    {{
      "path": "src/lib.rs",
      "byte_start": {idx},
      "byte_end": {},
      "replacement": "7"
    }}
  ]
}}
"#,
            idx + 1
        ),
    );

    let out = run_cargo_octet(
        &[
            "octet",
            "fix",
            "--plan",
            plan_path.to_str().expect("utf8"),
            "--root",
            repo.to_str().expect("utf8"),
            "--output-format",
            "human",
        ],
        temp.path(),
    );
    assert!(
        out.status.success(),
        "human output fix failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("applied 1 edit(s) across 1 file(s)"), "unexpected stdout: {stdout}");
    assert!(stdout.contains("src/lib.rs (1 edit(s))"), "unexpected stdout: {stdout}");
    assert_eq!(fs::read_to_string(&target).expect("read target"), "pub fn value() -> u32 { 7 }\n");
}
