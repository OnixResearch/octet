use std::io::Write;
use std::process::Command;
use std::process::Output;
use std::process::Stdio;

use serde_json::Value;

fn cargo_octet_bin() -> &'static str {
    env!("CARGO_BIN_EXE_cargo-octet")
}

fn run_guard(args: &[&str], stdin_payload: Option<&str>) -> Output {
    run_guard_in_dir(None, args, stdin_payload)
}

fn run_guard_in_dir(cwd: Option<&std::path::Path>, args: &[&str], stdin_payload: Option<&str>) -> Output {
    let mut cmd = Command::new(cargo_octet_bin());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.arg("octet").arg("guard").args(args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().expect("spawn cargo-octet guard");
    if let Some(payload) = stdin_payload {
        let mut stdin = child.stdin.take().expect("take stdin");
        stdin.write_all(payload.as_bytes()).expect("write stdin");
    }
    child.wait_with_output().expect("wait for cargo-octet guard")
}

fn parse_json_stdout(output: &Output) -> Value {
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout UTF-8");
    serde_json::from_str(&stdout).unwrap_or_else(|err| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        panic!("invalid JSON stdout ({err}):\nstdout:\n{stdout}\nstderr:\n{stderr}");
    })
}

fn finding_rules(report: &Value) -> Vec<String> {
    report["findings"]
        .as_array()
        .expect("findings array")
        .iter()
        .map(|f| f["rule_id"].as_str().expect("rule_id str").to_owned())
        .collect()
}

#[test]
fn guard_rust_safety_structure_and_speed_under_50ms() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("sample.rs");

    let mut long_body = String::new();
    for i in 0..72 {
        long_body.push_str(&format!("    let _v{i} = {i};\n"));
    }

    let source = format!(
        r#"
#[allow(clippy::needless_return)]
pub fn violate_all(
    enabled: bool,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    e: i32,
    f: i32,
    g: i32,
) {{
    let _ = Some(a).unwrap();
    let _ = Some(b).expect("bad");
    if enabled {{
        if a > 0 {{
            if b > 0 {{
                if c > 0 {{
                    assert!(d > 0 && e > 0);
                }}
            }}
        }}
    }}
    if f == 1 {{
        panic!("boom");
    }} else if f == 2 {{
        unimplemented!();
    }} else if f == 3 {{
        unreachable!();
    }} else if f == 4 {{
        todo!();
    }} else if g == 5 {{
        let _ = 5;
    }}
}}

// octet-allow: justified for test
#[allow(clippy::too_many_arguments)]
fn private_bool_ok(flag: bool) -> bool {{
    flag
}}

// justification: also valid justification form
#[allow(octet::custom_lint)]
fn too_long() {{
{long_body}}}
"#
    );
    std::fs::write(&file, &source).expect("write sample.rs");

    let file_str = file.to_string_lossy().into_owned();
    let out = run_guard(&[&file_str, "--output-format", "json", "--fail-on-findings"], None);
    assert_eq!(out.status.code(), Some(1), "expected exit 1 with --fail-on-findings");

    let report = parse_json_stdout(&out);
    assert_eq!(report["schema"], "octet.guard.v1");
    assert_eq!(report["file"], file_str);
    assert_eq!(report["applied_fixes"], 0);
    let elapsed_ms = report["elapsed_ms"].as_u64().expect("elapsed_ms u64");
    assert!(elapsed_ms < 50, "expected <50ms pure-syn guard, took {elapsed_ms}ms");

    let rules = finding_rules(&report);
    for expected in [
        "octet.guard.no_unwrap",
        "octet.guard.no_expect",
        "octet.guard.no_panic",
        "octet.guard.no_todo",
        "octet.guard.unjustified_allow",
        "octet.guard.compound_assertion",
        "octet.guard.function_length",
        "octet.guard.too_many_parameters",
        "octet.guard.raw_bool_parameter",
        "octet.guard.nested_conditionals",
    ] {
        assert!(rules.iter().any(|r| r == expected), "missing `{expected}` in {rules:?}");
    }

    // Justified allows must not be flagged; only the 1 unjustified allow fires.
    assert_eq!(rules.iter().filter(|r| r.as_str() == "octet.guard.unjustified_allow").count(), 1);
    // Private fn taking `bool` must not be flagged; only `pub fn violate_all` fires.
    assert_eq!(rules.iter().filter(|r| r.as_str() == "octet.guard.raw_bool_parameter").count(), 1);
    // Flat `else if` chain must not add a second nested_conditionals finding.
    assert_eq!(rules.iter().filter(|r| r.as_str() == "octet.guard.nested_conditionals").count(), 1);
    // `panic!`, `unimplemented!`, `unreachable!` all map to `octet.guard.no_panic`.
    assert_eq!(rules.iter().filter(|r| r.as_str() == "octet.guard.no_panic").count(), 3);
}

#[test]
fn guard_skips_cfg_test_and_generated_files() {
    let dir = tempfile::tempdir().expect("tempdir");

    let test_only = dir.path().join("only_tests.rs");
    std::fs::write(
        &test_only,
        r#"
#[cfg(test)]
mod tests {
    #[allow(clippy::all)]
    #[test]
    fn ok_in_tests() {
        let _ = Some(1).unwrap();
        let _ = Some(2).expect("fine");
        panic!("fine");
        todo!();
        assert!(true && true);
    }
}

#[test]
fn standalone_test() {
    let _ = Some(3).unwrap();
}
"#,
    )
    .expect("write only_tests.rs");

    let out = run_guard(
        &[
            test_only.to_str().expect("utf8 path"),
            "--output-format=json",
            "--fail-on-findings",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json_stdout(&out);
    assert_eq!(report["finding_count"], 0, "{report:#}");

    let generated = dir.path().join("gen.rs");
    std::fs::write(&generated, "// @generated by kamacite\npub fn generated_fn(x: bool) { Some(x).unwrap(); }\n")
        .expect("write gen.rs");

    let out_gen = run_guard(
        &[
            generated.to_str().expect("utf8 path"),
            "--output-format=json",
            "--fail-on-findings",
        ],
        None,
    );
    assert_eq!(out_gen.status.code(), Some(0));
    let report_gen = parse_json_stdout(&out_gen);
    assert_eq!(report_gen["finding_count"], 0, "{report_gen:#}");
}

#[test]
fn guard_fcis_pure_core_auto_and_explicit_flag() {
    let impure_src = r#"
use std::fs::read_to_string;
use std::net::TcpStream;
use std::process::Command;

pub fn impure() {
    let _ = read_to_string("x");
    let _ = std::env::var("HOME");
    let _ = TcpStream::connect("127.0.0.1:80");
    let _ = Command::new("ls");
    let _ = std::time::SystemTime::now();
    let _ = std::time::Instant::now();
}
"#;

    // 1. Auto-activated when logical path contains `-core/` (using --stdin on nonexistent path!)
    let out_auto = run_guard(
        &[
            "crates/my-domain-core/src/nonexistent.rs",
            "--stdin",
            "--output-format=json",
            "--fail-on-findings",
        ],
        Some(impure_src),
    );
    assert_eq!(out_auto.status.code(), Some(1));
    let report_auto = parse_json_stdout(&out_auto);
    let rules_auto = finding_rules(&report_auto);
    assert!(
        rules_auto.iter().filter(|r| r.as_str() == "octet.guard.impure_core_io").count() >= 4,
        "{rules_auto:?}"
    );
    assert_eq!(rules_auto.iter().filter(|r| r.as_str() == "octet.guard.ambient_clock").count(), 2, "{rules_auto:?}");

    // 2. Non-core path without --pure-core does NOT flag FCIS rules
    let out_cli = run_guard(
        &[
            "crates/my-domain-cli/src/nonexistent.rs",
            "--stdin",
            "--output-format=json",
            "--fail-on-findings",
        ],
        Some(impure_src),
    );
    assert_eq!(out_cli.status.code(), Some(0));
    let report_cli = parse_json_stdout(&out_cli);
    assert_eq!(report_cli["finding_count"], 0, "{report_cli:#}");

    // 3. Explicit --pure-core activates FCIS rules on non-core path
    let out_explicit = run_guard(
        &[
            "crates/my-domain-cli/src/nonexistent.rs",
            "--stdin",
            "--pure-core",
            "--output-format=json",
            "--fail-on-findings",
        ],
        Some(impure_src),
    );
    assert_eq!(out_explicit.status.code(), Some(1));
    let report_explicit = parse_json_stdout(&out_explicit);
    let rules_explicit = finding_rules(&report_explicit);
    assert!(rules_explicit.iter().any(|r| r == "octet.guard.impure_core_io"));
    assert!(rules_explicit.iter().any(|r| r == "octet.guard.ambient_clock"));
}

#[test]
fn guard_domain_boundaries_honors_kamacite_receipt() {
    let dir = tempfile::tempdir().expect("tempdir");
    let receipt_path = dir.path().join("kamacite-receipt.json");
    std::fs::write(
        &receipt_path,
        r#"{
  "schema_version": "kamacite.domain-types-codegen.v1",
  "crate_name": "fleet-domain-types",
  "contracts": [
    {
      "type_name": "StoreId",
      "binding_name": "StoreIdContract",
      "source_path": "src/domain_types.rs"
    }
  ]
}"#,
    )
    .expect("write receipt");

    let src = r#"
pub struct ArtifactSpec {
    pub blake3_hex: String,
    pub store_id: String,
}

pub fn lookup(store_id: &str) -> usize {
    store_id.len()
}
"#;

    let out = run_guard(
        &[
            "crates/consumer/src/spec.rs",
            "--stdin",
            "--kamacite-receipt",
            receipt_path.to_str().expect("utf8 receipt path"),
            "--output-format=json",
            "--fail-on-findings",
        ],
        Some(src),
    );
    assert_eq!(out.status.code(), Some(1));
    let report = parse_json_stdout(&out);
    assert_eq!(report["finding_count"], 3, "{report:#}");
    let rules = finding_rules(&report);
    assert!(rules.iter().all(|r| r == "octet.seams.raw_domain_string_field"));
}

#[test]
fn guard_compound_assertion_fix_rewrites_atomically_and_rechecks_clean() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("asserts.rs");
    std::fs::write(&file, "pub fn verify(x: i32, y: i32) {\n    assert!(x > 0 && y > 0);\n}\n")
        .expect("write asserts.rs");

    let file_str = file.to_string_lossy().into_owned();
    let out = run_guard(&[&file_str, "--fix", "--output-format=json"], None);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json_stdout(&out);
    assert_eq!(report["finding_count"], 1, "{report:#}");
    assert_eq!(report["applied_fixes"], 1, "{report:#}");

    let rewritten = std::fs::read_to_string(&file).expect("read rewritten");
    assert_eq!(rewritten, "pub fn verify(x: i32, y: i32) {\n    assert!(x > 0);\n    assert!(y > 0);\n}\n");

    // Re-running guard after --fix reports 0 findings!
    let recheck = run_guard(&[&file_str, "--output-format=json", "--fail-on-findings"], None);
    assert_eq!(recheck.status.code(), Some(0));
    let recheck_report = parse_json_stdout(&recheck);
    assert_eq!(recheck_report["finding_count"], 0, "{recheck_report:#}");
}

#[test]
fn guard_nickel_drift_detects_witness_and_fixes_atomically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("policy.ncl");
    std::fs::write(
        &file,
        "let Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-fA-F]{64}$\" s) in\n{}\n",
    )
    .expect("write policy.ncl");

    let file_str = file.to_string_lossy().into_owned();

    // 1. Detect via --stdin on a nonexistent .ncl path
    let stdin_out = run_guard(
        &[
            "contracts/does_not_exist_yet.ncl",
            "--stdin",
            "--output-format=json",
            "--fail-on-findings",
        ],
        Some(
            "let Blake3Hex = std.contract.from_predicate (fun s => std.string.is_match \"^[0-9a-fA-F]{64}$\" s) in\n{}\n",
        ),
    );
    assert_eq!(stdin_out.status.code(), Some(1));
    let stdin_report = parse_json_stdout(&stdin_out);
    assert_eq!(stdin_report["finding_count"], 1, "{stdin_report:#}");
    assert_eq!(stdin_report["findings"][0]["rule_id"], "octet.guard.nickel_drift");
    assert!(stdin_report["findings"][0]["witness"].as_str().is_some_and(|w| !w.is_empty()), "{stdin_report:#}");
    assert!(stdin_report["findings"][0]["suggested_fix"].is_object());

    // 2. Apply --fix on disk and verify clean recheck
    let fix_out = run_guard(&[&file_str, "--fix", "--output-format=json"], None);
    assert_eq!(fix_out.status.code(), Some(0));
    let fix_report = parse_json_stdout(&fix_out);
    assert_eq!(fix_report["finding_count"], 1, "{fix_report:#}");
    assert_eq!(fix_report["applied_fixes"], 1, "{fix_report:#}");

    let rewritten = std::fs::read_to_string(&file).expect("read fixed policy.ncl");
    assert!(rewritten.contains("\"^[0-9a-f]{64}$\""), "{rewritten}");

    let recheck = run_guard(&[&file_str, "--output-format=json", "--fail-on-findings"], None);
    assert_eq!(recheck.status.code(), Some(0));
    let recheck_report = parse_json_stdout(&recheck);
    assert_eq!(recheck_report["finding_count"], 0, "{recheck_report:#}");
}

#[test]
fn guard_rejects_stdin_with_fix_fail_closed() {
    let out = run_guard(&["src/nonexistent.rs", "--stdin", "--fix"], Some("pub fn ok() {}\n"));
    assert_eq!(out.status.code(), Some(2), "expected CLI error exit code 2");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--stdin"), "{stderr}");
    assert!(stderr.contains("--fix"), "{stderr}");
}

#[test]
fn guard_human_output_is_crisp() {
    let out = run_guard(
        &["src/clean.rs", "--stdin", "--output-format=human"],
        Some("pub fn clean(x: i32) -> i32 { x + 1 }\n"),
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("octet guard: 0 findings in src/clean.rs"), "{stdout}");
}

#[test]
fn guard_skips_external_test_modules_and_inner_cfg_test() {
    let test_src = r#"
#[test]
fn allows_test_expectations() {
    let _ = Some(1).unwrap();
    let _ = Some(2).expect("ok in test module");
    panic!("ok in test");
}
"#;
    for logical_path in [
        "crates/foo/src/ink/tests.rs",
        "crates/foo/src/parser_tests.rs",
        "crates/foo/src/parser_test.rs",
        "crates/foo/tests/integration/cli.rs",
    ] {
        let out = run_guard(&[logical_path, "--stdin", "--output-format=json", "--fail-on-findings"], Some(test_src));
        assert_eq!(
            out.status.code(),
            Some(0),
            "{logical_path} should be recognized as test module; stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        let report = parse_json_stdout(&out);
        assert_eq!(report["finding_count"], 0, "{logical_path}: {report:#}");
    }

    let inner_cfg = format!("#![cfg(test)]\n{test_src}");
    let inner_out =
        run_guard(&["src/helper.rs", "--stdin", "--output-format=json", "--fail-on-findings"], Some(&inner_cfg));
    assert_eq!(inner_out.status.code(), Some(0));
    assert_eq!(parse_json_stdout(&inner_out)["finding_count"], 0);
}

#[test]
fn guard_supports_directory_batch_and_fail_on_errors() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("mkdir src");

    let mut long_body = String::new();
    for i in 0..72 {
        long_body.push_str(&format!("    let _v{i} = {i};\n"));
    }
    std::fs::write(src_dir.join("warn_only.rs"), format!("pub fn long_fn() {{\n{long_body}}}\n"))
        .expect("write warn_only.rs");
    std::fs::write(src_dir.join("tests.rs"), "fn t() { let _ = Some(1).expect(\"test\"); }\n").expect("write tests.rs");

    let dir_str = dir.path().to_string_lossy().into_owned();
    let warn_only_out = run_guard(&[&dir_str, "--fail-on-errors", "--output-format=json"], None);
    assert_eq!(
        warn_only_out.status.code(),
        Some(0),
        "warnings alone must pass --fail-on-errors: {}",
        String::from_utf8_lossy(&warn_only_out.stdout)
    );
    let warn_report = parse_json_stdout(&warn_only_out);
    assert_eq!(warn_report["schema"], "octet.guard.batch.v1");
    assert_eq!(warn_report["files_scanned"], 2);
    assert_eq!(warn_report["finding_count"], 1);
    assert_eq!(warn_report["error_count"], 0);

    std::fs::write(src_dir.join("err.rs"), "pub fn bad() { let _ = Some(1).unwrap(); }\n").expect("write err.rs");
    let err_out = run_guard(&[&dir_str, "--fail-on-errors", "--output-format=json"], None);
    assert_eq!(err_out.status.code(), Some(1));
    let err_report = parse_json_stdout(&err_out);
    assert_eq!(err_report["files_scanned"], 3);
    assert_eq!(err_report["error_count"], 1);
}

#[test]
fn guard_changed_only_defaults_to_head_and_fails_closed_outside_git() {
    let non_git = tempfile::tempdir().expect("tempdir");
    let non_git_str = non_git.path().to_string_lossy().into_owned();
    let fail_out = run_guard(&["--changed-only", &non_git_str], None);
    assert_eq!(fail_out.status.code(), Some(2));

    let repo = tempfile::tempdir().expect("tempdir");
    let run_git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args(args)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .expect("run git");
        assert!(status.success(), "git {args:?} failed");
    };
    run_git(&["init", "-q"]);
    std::fs::create_dir_all(repo.path().join("src")).expect("mkdir src");
    std::fs::write(repo.path().join("src/clean.rs"), "pub fn ok() -> i32 { 1 }\n").expect("write clean.rs");
    run_git(&["add", "src/clean.rs"]);
    run_git(&["commit", "-q", "-m", "init"]);

    std::fs::write(repo.path().join("src/added.rs"), "pub fn bad() { let _ = Some(1).expect(\"boom\"); }\n")
        .expect("write added.rs");

    let repo_str = repo.path().to_string_lossy().into_owned();
    let out = run_guard(&["--changed-only", "--fail-on-errors", "--output-format=json", &repo_str], None);
    assert_eq!(out.status.code(), Some(1));
    let report = parse_json_stdout(&out);
    assert_eq!(report["schema"], "octet.guard.batch.v1");
    assert_eq!(report["files_scanned"], 1, "{report:#}");
    assert_eq!(report["error_count"], 1, "{report:#}");
}

#[test]
fn guard_auto_discovers_dylint_core_source_scopes_without_pure_core_flag() {
    let repo = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        repo.path().join("dylint.toml"),
        "[octet]\ncore_source_scopes = [\"crates/mneme-notes/src/\"]\n",
    )
    .expect("write dylint.toml");

    let impure_src = r#"
use std::fs::read_to_string;
use std::time::SystemTime;

pub fn impure() {
    let _ = read_to_string("x");
    let _ = SystemTime::now();
}
"#;

    let in_scope_file = repo.path().join("crates/mneme-notes/src/foo.rs");
    let out_of_scope_file = repo.path().join("crates/mneme-cli/src/bar.rs");
    let sibling_prefix_file = repo.path().join("crates/mneme-notes/src_extra/baz.rs");
    for file in [&in_scope_file, &out_of_scope_file, &sibling_prefix_file] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        std::fs::write(file, impure_src).expect("write rs");
    }

    // 1. Non-`*-core/` file listed in dylint.toml's core_source_scopes triggers pure-core findings
    //    under one-shot guard WITHOUT `--pure-core` (tested both with absolute path from external cwd
    //    and relative path from repo root).
    let in_scope_abs = in_scope_file.to_string_lossy().into_owned();
    let out_in_scope = run_guard(&[&in_scope_abs, "--output-format=json", "--fail-on-findings"], None);
    assert_eq!(out_in_scope.status.code(), Some(1), "{out_in_scope:?}");
    let report_in_scope = parse_json_stdout(&out_in_scope);
    let rules_in_scope = finding_rules(&report_in_scope);
    assert!(rules_in_scope.iter().any(|r| r == "octet.guard.impure_core_io"), "{rules_in_scope:?}");
    assert!(rules_in_scope.iter().any(|r| r == "octet.guard.ambient_clock"), "{rules_in_scope:?}");

    let out_in_scope_rel = run_guard_in_dir(
        Some(repo.path()),
        &["crates/mneme-notes/src/foo.rs", "--output-format=json", "--fail-on-findings"],
        None,
    );
    assert_eq!(out_in_scope_rel.status.code(), Some(1));
    let rules_in_scope_rel = finding_rules(&parse_json_stdout(&out_in_scope_rel));
    assert!(rules_in_scope_rel.iter().any(|r| r == "octet.guard.impure_core_io"), "{rules_in_scope_rel:?}");
    assert!(rules_in_scope_rel.iter().any(|r| r == "octet.guard.ambient_clock"), "{rules_in_scope_rel:?}");

    // 2. Files outside core_source_scopes (including sibling directory prefix `src_extra`) do NOT
    //    trigger pure-core findings without `--pure-core`.
    for outside in [&out_of_scope_file, &sibling_prefix_file] {
        let outside_str = outside.to_string_lossy().into_owned();
        let out_outside = run_guard(&[&outside_str, "--output-format=json", "--fail-on-findings"], None);
        assert_eq!(out_outside.status.code(), Some(0), "{}", outside.display());
        let report_outside = parse_json_stdout(&out_outside);
        assert_eq!(report_outside["finding_count"], 0, "{report_outside:#}");
    }

    // 3. Explicit `--pure-core` still forces pure-core checks on all scanned paths.
    let out_of_scope_str = out_of_scope_file.to_string_lossy().into_owned();
    let out_forced = run_guard(&[&out_of_scope_str, "--pure-core", "--output-format=json", "--fail-on-findings"], None);
    assert_eq!(out_forced.status.code(), Some(1));
    let rules_forced = finding_rules(&parse_json_stdout(&out_forced));
    assert!(rules_forced.iter().any(|r| r == "octet.guard.impure_core_io"), "{rules_forced:?}");
    assert!(rules_forced.iter().any(|r| r == "octet.guard.ambient_clock"), "{rules_forced:?}");

    // 4. Batch directory scan applies core_source_scopes per file.
    let repo_str = repo.path().to_string_lossy().into_owned();
    let batch_out = run_guard(&[&repo_str, "--output-format=json", "--fail-on-errors"], None);
    assert_eq!(batch_out.status.code(), Some(1));
    let batch_report = parse_json_stdout(&batch_out);
    assert_eq!(batch_report["schema"], "octet.guard.batch.v1");
    assert_eq!(batch_report["files_scanned"], 3, "{batch_report:#}");
    let flagged_files = batch_report["files"].as_array().expect("files array");
    assert_eq!(flagged_files.len(), 1, "{batch_report:#}");
    assert_eq!(flagged_files[0]["file"], in_scope_abs);

    // 5. `--stdin` with a non-existent logical path inside `core_source_scopes` also auto-discovers dylint.toml.
    let stdin_out = run_guard_in_dir(
        Some(repo.path()),
        &["crates/mneme-notes/src/unwritten.rs", "--stdin", "--output-format=json", "--fail-on-findings"],
        Some(impure_src),
    );
    assert_eq!(stdin_out.status.code(), Some(1));
    let stdin_rules = finding_rules(&parse_json_stdout(&stdin_out));
    assert!(stdin_rules.iter().any(|r| r == "octet.guard.impure_core_io"), "{stdin_rules:?}");
    assert!(stdin_rules.iter().any(|r| r == "octet.guard.ambient_clock"), "{stdin_rules:?}");
}
