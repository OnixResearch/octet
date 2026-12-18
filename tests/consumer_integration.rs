use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

mod support {
    pub mod consumer_fixture;
}

use support::consumer_fixture::ConsumerFixture;
use support::consumer_fixture::TempDir;
use support::consumer_fixture::bash_path;
use support::consumer_fixture::build_standalone_cargo_octet;
use support::consumer_fixture::built_cargo_octet_bin;
use support::consumer_fixture::expected_repo_toolchain;
use support::consumer_fixture::metadata;
use support::consumer_fixture::write_executable;
use support::consumer_fixture::write_file;

const EXPECTED_SELF_CHECK_SCOPE: [&str; 1] = ["--workspace"];
const EXPECTED_SELF_CHECK_CARGO_ARGS: [&str; 1] = ["--lib"];

#[test]
fn cargo_style_argv_prefix_parses_like_bare_check() {
    let fixture = ConsumerFixture::new("cargo-style-argv", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_raw_os(
        vec![OsString::from("tigerstyle"), OsString::from("check")],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-style argv prefix should behave like bare check: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("ARGS:check"), "cargo-style argv prefix should still invoke cargo check, got: {log}");
    assert!(
        log.contains("-p consumer"),
        "cargo-style argv prefix should preserve metadata default scope, got: {log}"
    );
    assert!(
        log.contains("--lib"),
        "cargo-style argv prefix should preserve metadata cargo_check_args, got: {log}"
    );
}

#[test]
fn no_argument_check_uses_workspace_metadata_defaults() {
    let fixture = ConsumerFixture::new("metadata-defaults", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("ARGS:check"), "expected cargo check invocation, got: {log}");
    assert!(log.contains("-p consumer"), "expected metadata default scope, got: {log}");
    assert!(log.contains("--lib"), "expected metadata cargo_check_args, got: {log}");
    assert!(log.contains("DYLINT_NO_DEPS=1"), "expected DYLINT_NO_DEPS=1, got: {log}");
}

#[test]
fn project_without_architecture_policy_gets_no_collector_state_or_artifacts() {
    let fixture =
        ConsumerFixture::new("inactive-architecture-policy", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let artifact_dir = fixture.repo.join("artifacts/octet");

    let output = fixture.run(
        &["--artifact-dir", "artifacts/octet"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert!(
        output.status.success(),
        "inactive architecture run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fixture.log().contains("OCTET_COMPILER_ARCHITECTURE_CONTEXT="));
    assert!(!fixture.log().contains("OCTET_COMPILER_ARCHITECTURE_CONTEXT=/"));
    assert!(!fixture.repo.join(".octet/compiler-architecture").exists());
    for name in [
        "compiler-architecture-ir.json",
        "compiler-architecture-coverage.json",
        "compiler-architecture-issues.json",
        "compiler-architecture-receipt.json",
        "project-architecture-policy-source.ncl",
        "project-architecture-policy.json",
        "project-architecture-cargo-graph.json",
        "project-architecture-receipt.json",
        "effect-closure.json",
        "effect-closure-policy.json",
        "effect-closure-dependency-graph.json",
        "effect-closure-parent-status.json",
    ] {
        assert!(!artifact_dir.join(name).exists(), "inactive project emitted {name}");
    }
}

// r[impl octet.runner_self_check.metadata]
// r[verify octet.runner_self_check.metadata.scoped]
// r[impl octet.runner_self_check.execution]
// r[verify octet.runner_self_check.execution.pass]
// r[impl octet.runner_self_check.boundary]
// r[verify octet.runner_self_check.boundary.non_claims]
#[test]
fn repository_root_declares_the_bounded_self_check() {
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest_path = repository_root.join("Cargo.toml");
    let manifest_source = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|error| panic!("read root manifest {}: {error}", manifest_path.display()));
    let manifest = manifest_source.parse::<toml::Table>().expect("parse root Cargo.toml");
    let octet_metadata = manifest
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("metadata"))
        .and_then(toml::Value::as_table)
        .and_then(|metadata| metadata.get("octet"))
        .and_then(toml::Value::as_table)
        .expect("root [workspace.metadata.octet] table");

    let scope = required_string_array(octet_metadata, "default_scope");
    let cargo_args = required_string_array(octet_metadata, "cargo_check_args");
    assert_eq!(scope, EXPECTED_SELF_CHECK_SCOPE);
    assert_eq!(cargo_args, EXPECTED_SELF_CHECK_CARGO_ARGS);
}

fn required_string_array<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a str> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("root metadata requires `{key}` array"))
        .iter()
        .map(|value| value.as_str().unwrap_or_else(|| panic!("root metadata `{key}` values must be strings")))
        .collect()
}

#[test]
fn known_strict_profile_is_handed_to_cargo_and_unknown_profile_fails_before_cargo() {
    let selected = ConsumerFixture::new("strict-profile-selected", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let selected_output = selected.run_with_launcher_and_env(
        None,
        &[("OCTET_STRICT_PROFILE", "deterministic-core")],
        &["--profile", "robust"],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(selected.driver_path.as_path()),
        Some(selected.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        selected_output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "known profile should run: stdout={} stderr={}",
        String::from_utf8_lossy(&selected_output.stdout),
        String::from_utf8_lossy(&selected_output.stderr)
    );
    assert!(selected.log().contains("OCTET_STRICT_PROFILE=robust"));
    assert!(String::from_utf8_lossy(&selected_output.stderr).contains("Profile: robust"));

    let unknown = ConsumerFixture::new("strict-profile-unknown", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let unknown_output = unknown.run(
        &["--profile", "not-a-profile"],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(unknown.driver_path.as_path()),
        Some(unknown.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(unknown_output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE));
    let unknown_stderr = String::from_utf8_lossy(&unknown_output.stderr);
    assert!(unknown_stderr.contains("unknown strict profile `not-a-profile`"));
    assert!(unknown_stderr.contains("bounded-systems, deterministic-core, robust"));
    assert!(!unknown.log().contains("ARGS:check"), "unknown profile must fail before Cargo");
}

#[test]
fn deterministic_core_requires_scopes_and_default_check_scrubs_ambient_profile_selection() {
    let missing_scope =
        ConsumerFixture::new("strict-profile-missing-core", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let missing_output = missing_scope.run(
        &["--profile", "deterministic-core"],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(missing_scope.driver_path.as_path()),
        Some(missing_scope.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(missing_output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE));
    let missing_stderr = String::from_utf8_lossy(&missing_output.stderr);
    assert!(missing_stderr.contains("deterministic-core"));
    assert!(missing_stderr.contains("core_source_scopes"));
    assert!(!missing_scope.log().contains("ARGS:check"), "missing scope must fail before Cargo");

    let default = ConsumerFixture::new("strict-profile-env-scrub", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let default_output = default.run_with_launcher_and_env(
        None,
        &[("OCTET_STRICT_PROFILE", "deterministic-core")],
        &[],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(default.driver_path.as_path()),
        Some(default.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(default_output.status.code(), Some(EXIT_CODE_SUCCESS));
    assert!(default.log().contains("OCTET_STRICT_PROFILE=\n"));
    assert!(String::from_utf8_lossy(&default_output.stderr).contains("Profile: workspace-metadata"));
}

#[test]
fn deterministic_core_uses_reviewed_core_scope_function_address_baseline() {
    let fixture = ConsumerFixture::new(
        "strict-profile-deterministic-baseline",
        &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#),
    );
    write_file(&fixture.repo.join("dylint.toml"), "[octet]\ncore_source_scopes = [\"src\"]\n");
    let observed_dir = artifact_dir(&fixture, "deterministic-observe");
    let observed = run_with_check_args(
        &fixture,
        &[
            "--function-addresses",
            "observe",
            "--function-address-path",
            "src",
            "--artifact-dir",
            observed_dir.to_str().expect("observe artifact dir utf8"),
        ],
        &[cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        observed.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "observe bootstrap should pass: stdout={} stderr={}",
        String::from_utf8_lossy(&observed.stdout),
        String::from_utf8_lossy(&observed.stderr)
    );

    let baseline = observed_dir.join("function-addresses.json");
    let admitted_dir = artifact_dir(&fixture, "deterministic-admitted");
    let admitted = run_with_check_args(
        &fixture,
        &[
            "--profile",
            "deterministic-core",
            "--function-address-baseline",
            baseline.to_str().expect("baseline path utf8"),
            "--artifact-dir",
            admitted_dir.to_str().expect("admitted artifact dir utf8"),
        ],
        &[cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        admitted.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "reviewed deterministic core should pass: stdout={} stderr={}",
        String::from_utf8_lossy(&admitted.stdout),
        String::from_utf8_lossy(&admitted.stderr)
    );
    let status = read_json_artifact(&admitted_dir.join(STATUS_JSON_FILE));
    assert_eq!(status["metadata"]["profile_name"], "deterministic-core");
    let report = read_json_artifact(&admitted_dir.join("function-addresses.json"));
    assert_eq!(report["mode"], "deny");
    assert_eq!(report["source_envelopes"][0]["path"], "src/lib.rs");
    assert!(fixture.log().contains("OCTET_STRICT_PROFILE=deterministic-core"));
}

#[test]
fn function_address_paths_outside_workspace_are_rejected_before_cargo() {
    let fixture =
        ConsumerFixture::new("function-address-escaping-scope", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let shared = fixture.repo.parent().expect("fixture root").join("shared");
    write_file(&shared.join("src/lib.rs"), "pub fn shared() -> u32 { 1 }\n");
    let absolute_shared = shared.join("src");
    for escaping in ["../shared/src", absolute_shared.to_str().expect("shared path utf8")] {
        let output = run_with_check_args(
            &fixture,
            &["--function-addresses", "observe", "--function-address-path", escaping],
            &[cargo_build_finished(true)],
            EXIT_CODE_SUCCESS,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "{escaping}: stderr={stderr}");
        assert!(stderr.contains("`--function-address-path`"), "{escaping} should name the flag: {stderr}");
        assert!(!fixture.log().contains("ARGS:check"), "{escaping} must be rejected before Cargo runs");
    }
}

#[test]
fn symlinked_core_source_scope_is_rejected_before_cargo_and_named_as_config() {
    let escaping =
        ConsumerFixture::new("core-scope-symlink-escape", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let shared = escaping.repo.parent().expect("fixture root").join("shared");
    write_file(&shared.join("src/lib.rs"), "pub fn shared() -> u32 { 1 }\n");
    std::os::unix::fs::symlink(&shared, escaping.repo.join("linked")).expect("symlink shared into repo");
    write_file(&escaping.repo.join("dylint.toml"), "[octet]\ncore_source_scopes = [\"linked/src\"]\n");
    let output = run_with_check_args(
        &escaping,
        &["--profile", "deterministic-core"],
        &[cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "stderr={stderr}");
    assert!(stderr.contains("`core_source_scopes`"), "the config entry should be named: {stderr}");
    assert!(!stderr.contains("--function-address-path"), "no flag was passed: {stderr}");
    assert!(!escaping.log().contains("ARGS:check"), "symlinked scope must be rejected before Cargo runs");

    let inside = ConsumerFixture::new("core-scope-in-root", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    std::os::unix::fs::symlink(inside.repo.join("src"), inside.repo.join("linked")).expect("symlink inside repo");
    write_file(&inside.repo.join("dylint.toml"), "[octet]\ncore_source_scopes = [\"linked\"]\n");
    let output = run_with_check_args(
        &inside,
        &["--profile", "deterministic-core"],
        &[cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_ne!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "in-root link is a valid scope: {stderr}");
    assert!(inside.log().contains("ARGS:check"), "in-root scope should reach Cargo: {stderr}");
}

#[test]
fn function_address_options_without_mode_or_profile_are_rejected_before_cargo() {
    let fixture =
        ConsumerFixture::new("function-address-inert-options", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    for (flag, args) in [
        ("--function-address-baseline", ["--function-address-baseline", "missing.json"]),
        ("--function-address-path", ["--function-address-path", "src"]),
    ] {
        let output = run_with_check_args(&fixture, &args, &[cargo_build_finished(true)], EXIT_CODE_SUCCESS);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "{flag}: stderr={stderr}");
        assert!(stderr.contains(&format!("`{flag}`")), "{flag} should be named: {stderr}");
        assert!(!fixture.log().contains("ARGS:check"), "{flag} must be rejected before Cargo runs");
    }
}

#[test]
fn dylint_toml_env_override_is_rejected_before_any_cargo_invocation() {
    let fixture = ConsumerFixture::new("dylint-toml-env-override", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    for value in ["[octet]\ndisabled_lints = [\"no_unwrap\"]\n", ""] {
        let output = fixture.run_with_launcher_and_env(
            None,
            &[("DYLINT_TOML", value)],
            &[],
            EXIT_CODE_SUCCESS,
            false,
            Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
            Some(fixture.driver_path.as_path()),
            Some(fixture.lint_lib_path.as_path()),
            None,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "{value:?}: stderr={stderr}");
        assert!(stderr.contains("`DYLINT_TOML`"), "{value:?} should name the variable: {stderr}");
        assert!(stderr.contains("dylint.toml"), "{value:?} should point at dylint.toml: {stderr}");
        assert!(!fixture.log().contains("ARGS:"), "{value:?} must be rejected before any Cargo invocation");
    }

    let output = fixture.run(
        &[],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "without DYLINT_TOML the check runs: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fixture.log().contains("ARGS:check"));
}

// r[verify octet.effect_closure.cli.check_failure]
#[test]
fn effect_closure_admission_stops_after_failed_direct_check() {
    let fixture =
        ConsumerFixture::new("effect-closure-blocked-check", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    write_file(&fixture.repo.join("dylint.toml"), "[octet]\ncore_source_scopes = [\"src/lib.rs\"]\n");
    write_file(&fixture.repo.join("function-addresses.json"), "{}\n");
    write_file(
        &fixture.repo.join("octet-effect-closure.json"),
        r#"{
  "schema_version": "octet-effect-closure-workspace-policy/v1",
  "profile_id": "deterministic-core",
  "function_address_baseline": "function-addresses.json",
  "module_roles": [{ "path": "src/lib.rs", "role": "core" }],
  "call_summaries": [],
  "non_claims": ["selected source-token closure only"]
}
"#,
    );
    let artifacts = artifact_dir(&fixture, "effect-closure-blocked");
    let output = fixture.run_raw_os(
        [
            "admit",
            "--profile",
            "deterministic-core",
            "--closure",
            "--artifact-dir",
            artifacts.to_str().expect("artifact path utf8"),
        ]
        .into_iter()
        .map(OsString::from)
        .collect(),
        EXIT_CODE_LINT_FAILURE,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert!(!output.status.success(), "failed direct check must deny admission");
    let status = read_json_artifact(&artifacts.join(STATUS_JSON_FILE));
    assert_eq!(status["status"], "denied");
    assert_eq!(status["phase"], "direct-check");
    assert!(!artifacts.join("effect-closure.json").exists());
    assert!(fixture.log().contains("ARGS:check"));
}

#[test]
fn no_argument_check_from_nested_workspace_subdirectory_uses_workspace_metadata_defaults() {
    let fixture = ConsumerFixture::new("metadata-defaults-subdir", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let nested_dir = fixture.repo.join("nested/deeper");
    fs::create_dir_all(&nested_dir).unwrap_or_else(|error| panic!("create {}: {error}", nested_dir.display()));

    let output = fixture.run_from_dir_with_launcher_and_env(
        &nested_dir,
        None,
        &[],
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet from a nested workspace subdirectory should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("ARGS:check"), "expected cargo check invocation, got: {log}");
    assert!(log.contains("-p consumer"), "expected metadata default scope from nested dir, got: {log}");
    assert!(log.contains("--lib"), "expected metadata cargo_check_args from nested dir, got: {log}");
    assert!(log.contains("DYLINT_NO_DEPS=1"), "expected DYLINT_NO_DEPS=1 from nested dir, got: {log}");
}

#[test]
fn temp_workspace_launch_uses_built_binary_and_preserves_consumer_cwd() {
    let fixture = ConsumerFixture::new("temp-workspace-launch", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let nested_dir = fixture.repo.join("nested/deeper");
    fs::create_dir_all(&nested_dir).unwrap_or_else(|error| panic!("create {}: {error}", nested_dir.display()));
    let launcher = built_cargo_octet_bin().expect("build cargo-octet binary");

    let output = fixture.run_from_dir_with_launcher_and_env(
        &nested_dir,
        Some(launcher.as_path()),
        &[],
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "built-binary launcher from a nested consumer subdirectory should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(
        log.contains(&format!("LAUNCHER:{}", launcher.display())),
        "expected explicit built-binary launcher path in log, got: {log}"
    );
    assert!(log.contains("ARGS:check"), "expected cargo check invocation, got: {log}");
    assert!(log.contains("-p consumer"), "expected metadata default scope from nested dir, got: {log}");
    assert!(log.contains("--lib"), "expected metadata cargo_check_args from nested dir, got: {log}");
}

#[test]
fn explicit_workspace_scope_override_beats_metadata_defaults() {
    let fixture = ConsumerFixture::new("workspace-override", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--workspace"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed with explicit --workspace: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("--workspace"), "expected explicit --workspace scope override, got: {log}");
    assert!(!log.contains("-p consumer"), "explicit --workspace should replace metadata default scope: {log}");
    assert!(
        log.contains("--lib"),
        "metadata cargo_check_args should still apply without explicit cargo tail args: {log}"
    );
}

#[test]
fn repeated_package_scope_flags_forward_in_order_and_replace_metadata_defaults() {
    let fixture =
        ConsumerFixture::new("repeated-package-overrides", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--package", "consumer", "-p", "other"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed with repeated package scope flags: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    let consumer_pos = log.find("--package consumer").expect("expected --package consumer in cargo log");
    let other_pos = log.find("-p other").expect("expected -p other in cargo log");
    assert!(consumer_pos < other_pos, "repeated package scope flags should preserve order: {log}");
    assert!(
        !log.contains("-p consumer"),
        "repeated package scope flags should replace metadata default scope: {log}"
    );
    assert!(
        log.contains("--lib"),
        "metadata cargo_check_args should still apply without explicit cargo tail args: {log}"
    );
}

#[test]
fn bare_double_dash_replaces_metadata_cargo_check_args_with_nothing() {
    let fixture = ConsumerFixture::new("bare-double-dash", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed with a bare -- override: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("-p consumer"), "bare -- should keep metadata default scope: {log}");
    assert!(
        !log.contains("--lib"),
        "bare -- should replace metadata cargo_check_args with an empty explicit tail: {log}"
    );
}

#[test]
fn explicit_workspace_scope_with_cargo_tail_replaces_metadata_scope_and_args() {
    let fixture = ConsumerFixture::new("workspace-tail-overrides", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--workspace", "--", "--all-targets"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed with explicit --workspace plus cargo tail: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("--workspace"), "expected explicit --workspace scope override, got: {log}");
    assert!(log.contains("--all-targets"), "expected explicit cargo tail args, got: {log}");
    assert!(!log.contains("-p consumer"), "explicit --workspace should replace metadata default scope: {log}");
    assert!(
        !log.contains("--lib"),
        "explicit cargo tail args should replace metadata defaults even with --workspace: {log}"
    );
}

#[test]
fn explicit_scope_and_check_args_override_metadata_defaults() {
    let fixture = ConsumerFixture::new("explicit-overrides", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["-p", "override-crate", "--", "--all-targets"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "cargo-octet should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("-p override-crate"), "expected explicit scope override, got: {log}");
    assert!(log.contains("--all-targets"), "expected explicit cargo tail args, got: {log}");
    assert!(!log.contains("--lib"), "explicit cargo tail args should replace metadata defaults: {log}");
}

#[test]
fn resolves_toolchain_from_repo_when_env_is_missing() {
    let fixture = ConsumerFixture::new("toolchain-fallback", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert!(
        output.status.success(),
        "toolchain fallback should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    let expected = expected_repo_toolchain();
    assert!(
        log.contains(&format!("RUSTUP_TOOLCHAIN={expected}")),
        "expected derived toolchain `{expected}` in cargo env log, got: {log}"
    );
}

#[test]
fn bootstraps_driver_when_explicit_path_is_missing() {
    let fixture = ConsumerFixture::new("driver-bootstrap", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        None,
        Some(fixture.lint_lib_path.as_path()),
        Some("test-rev"),
    );
    let log = fixture.log();
    assert!(
        output.status.success(),
        "driver bootstrap should succeed: stdout={} stderr={} log={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
        log,
    );

    let build_pos = log.find("ARGS:build").expect("saw bootstrap build in cargo log");
    let check_pos = log.find("ARGS:check").expect("saw consumer cargo check in cargo log");
    assert!(build_pos < check_pos, "bootstrap build should happen before cargo check: {log}");
    assert!(
        !log.contains(&format!("RUSTC_WORKSPACE_WRAPPER={}\n", fixture.driver_path.display())),
        "bootstrap path should not reuse the explicit fixture driver path: {log}"
    );
}

#[test]
fn invalid_metadata_exits_with_integration_failure_code() {
    let fixture = ConsumerFixture::new(
        "invalid-metadata",
        r#"[workspace.metadata.tigerstyle]
default_scope = ["-p", "consumer"]
"#,
    );

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid metadata should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "invalid metadata should fail before invoking cargo: {log}");
}

#[test]
fn missing_metadata_block_exits_with_integration_failure_code() {
    let fixture = ConsumerFixture::new("missing-metadata", "");

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "missing workspace.metadata.octet should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "missing metadata should fail before invoking cargo: {log}");
}

// r[impl octet.runner_self_check.failure]
// r[verify octet.runner_self_check.failure.malformed]
#[test]
fn non_string_metadata_array_entries_exit_with_integration_failure_code() {
    let fixture = ConsumerFixture::new(
        "non-string-metadata",
        r#"[workspace.metadata.tigerstyle]
default_scope = ["-p", 7]
cargo_check_args = ["--lib"]
"#,
    );

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "non-string metadata entries should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "non-string metadata should fail before invoking cargo: {log}");
}

#[test]
fn equals_sign_package_form_is_rejected_as_unsupported() {
    let fixture = ConsumerFixture::new("equals-sign-package", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--package=consumer"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "equals-sign package form should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: unsupported argument before `--`: `--package=consumer`"),
        "equals-sign package form should preserve diagnostic stderr: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "equals-sign package form should fail before invoking cargo: {log}");
}

#[test]
fn unsupported_arguments_before_double_dash_exit_with_integration_failure_code() {
    let fixture = ConsumerFixture::new("unsupported-arg", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--all-targets"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "unsupported arguments before `--` should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "unsupported arguments should fail before invoking cargo: {log}");
}

#[test]
fn unsupported_arguments_before_double_dash_preserve_diagnostic_stderr() {
    let fixture = ConsumerFixture::new("unsupported-arg-stderr", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &["--all-targets"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: unsupported argument before `--`: `--all-targets`"),
        "unsupported-argument parse failure should preserve diagnostic stderr: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
}

#[test]
fn non_utf8_cli_arguments_exit_with_integration_failure_code_and_preserve_diagnostic() {
    let fixture = ConsumerFixture::new("non-utf8-arg", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_raw_os(
        vec![OsString::from("check"), OsString::from_vec(vec![b'f', 0x80, b'o'])],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "non-utf8 CLI arguments should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: non-utf8 arguments are not supported"),
        "non-utf8 CLI arguments should preserve diagnostic stderr: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "non-utf8 CLI arguments should fail before invoking cargo: {log}");
}

#[test]
fn missing_and_unknown_subcommands_preserve_diagnostics_and_skip_cargo() {
    const EXPECTED_SUBCOMMANDS: &str = "expected `admit`, `artifact`, `benchmark`, `check`, `evidence`, `evidence-index`, `fingerprint`, `migrate`, `object`, `provider-manifest`, `prove`, `proof-ref`, `requirements`, `roadmap`, `seams`, or `transcript`";

    let assert_subcommand_failure = |label: &str, args: Vec<OsString>, expected_stderr: &str| {
        let fixture = ConsumerFixture::new(label, &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
        let output = fixture.run_raw_os(
            args,
            0,
            false,
            Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
            Some(fixture.driver_path.as_path()),
            Some(fixture.lint_lib_path.as_path()),
            None,
        );
        assert_eq!(
            output.status.code(),
            Some(2),
            "{label} should exit 2 for CLI misuse: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected_stderr),
            "{label} should preserve exact diagnostic stderr: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr
        );
        let log = fixture.log();
        assert!(!log.contains("ARGS:"), "{label} should fail before invoking cargo: {log}");
    };

    assert_subcommand_failure(
        "missing-subcommand",
        vec![],
        &format!("error: missing subcommand; {EXPECTED_SUBCOMMANDS}"),
    );
    assert_subcommand_failure(
        "unknown-subcommand",
        vec![OsString::from("lint")],
        &format!("error: unknown subcommand `lint`; {EXPECTED_SUBCOMMANDS}"),
    );
}

#[test]
fn missing_package_value_after_scope_flag_exits_with_integration_failure_code_and_preserves_diagnostic() {
    let assert_missing_value_failure = |label: &str, args: &[&str], expected_stderr: &str| {
        let fixture = ConsumerFixture::new(label, &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
        let output = fixture.run(
            args,
            0,
            false,
            Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
            Some(fixture.driver_path.as_path()),
            Some(fixture.lint_lib_path.as_path()),
            None,
        );
        assert_eq!(
            output.status.code(),
            Some(2),
            "{label} should exit 2 for a dangling scope flag: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected_stderr),
            "{label} should preserve exact diagnostic stderr: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr
        );
        let log = fixture.log();
        assert!(!log.contains("ARGS:"), "{label} should fail before invoking cargo: {log}");
    };

    assert_missing_value_failure("missing-package-short", &["-p"], "error: missing value after `-p`");
    assert_missing_value_failure("missing-package-long", &["--package"], "error: missing value after `--package`");
}

#[test]
fn cargo_termination_without_exit_code_exits_two_and_restores_lockfile() {
    let fixture = ConsumerFixture::new("signal-terminated-cargo", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_with_launcher_and_env(
        None,
        &[("TS_KILL_SELF", "1")],
        &[],
        0,
        true,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "signal-terminated cargo should exit 2 from cargo-octet: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: cargo check terminated without an exit code"),
        "signal-terminated cargo should preserve the no-exit-code diagnostic: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    assert!(
        stderr.contains("cargo octet check modified"),
        "signal-terminated cargo should also report fail-closed lockfile restoration: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    assert_eq!(
        fixture.lockfile(),
        fixture.original_lockfile,
        "signal-terminated cargo should restore the consumer lockfile"
    );
}

#[test]
fn cargo_termination_without_exit_code_and_without_lockfile_mutation_reports_only_root_cause() {
    let fixture =
        ConsumerFixture::new("signal-terminated-clean-lockfile", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_with_launcher_and_env(
        None,
        &[("TS_KILL_SELF", "1")],
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "clean signal-terminated cargo should exit 2 from cargo-octet: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: cargo check terminated without an exit code"),
        "clean signal-terminated cargo should preserve the no-exit-code diagnostic: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    assert!(
        !stderr.contains("cargo octet check modified"),
        "clean signal-terminated cargo should not claim lockfile restoration when no mutation happened: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr
    );
    assert_eq!(
        fixture.lockfile(),
        fixture.original_lockfile,
        "clean signal-terminated cargo should leave the consumer lockfile unchanged"
    );
}

#[test]
fn explicit_empty_tigerstyle_env_vars_exit_with_integration_failure_code() {
    let assert_empty_env_failure = |label: &str,
                                    toolchain_env: Option<&str>,
                                    driver_env: Option<&Path>,
                                    lint_lib_env: Option<&Path>,
                                    dylint_rev_env: Option<&str>| {
        let fixture = ConsumerFixture::new(label, &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
        let output = fixture.run(&[], 0, false, toolchain_env, driver_env, lint_lib_env, dylint_rev_env);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{label} should exit 2 for an explicit empty TIGERSTYLE env var: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let log = fixture.log();
        assert!(!log.contains("ARGS:"), "{label} should fail before invoking cargo: {log}");
    };

    let toolchain_fixture =
        ConsumerFixture::new("empty-toolchain-fixture", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    assert_empty_env_failure(
        "empty-toolchain",
        Some(""),
        Some(toolchain_fixture.driver_path.as_path()),
        Some(toolchain_fixture.lint_lib_path.as_path()),
        None,
    );

    let driver_fixture =
        ConsumerFixture::new("empty-driver-fixture", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    assert_empty_env_failure(
        "empty-driver-path",
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(Path::new("")),
        Some(driver_fixture.lint_lib_path.as_path()),
        None,
    );

    let lint_fixture =
        ConsumerFixture::new("empty-lint-lib-fixture", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    assert_empty_env_failure(
        "empty-lint-lib",
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(lint_fixture.driver_path.as_path()),
        Some(Path::new("")),
        None,
    );

    let dylint_rev_fixture =
        ConsumerFixture::new("empty-dylint-rev-fixture", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    assert_empty_env_failure(
        "empty-dylint-rev",
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        None,
        Some(dylint_rev_fixture.lint_lib_path.as_path()),
        Some(""),
    );
}

#[test]
fn octet_runner_env_names_take_precedence_over_tigerstyle_aliases() {
    const TOOLCHAIN: &str = "nightly-2026-03-21-x86_64-unknown-linux-gnu";
    let run_with_env = |label: &str, env: &dyn Fn(&ConsumerFixture) -> Vec<(String, String)>| {
        let fixture = ConsumerFixture::new(label, &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
        let env = env(&fixture);
        let env: Vec<(&str, &str)> = env.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
        let output = fixture.run_with_launcher_and_env(None, &env, &[], 0, false, None, None, None, None);
        (fixture, output)
    };
    let canonical_env = |fixture: &ConsumerFixture| {
        vec![
            ("OCTET_TOOLCHAIN".to_owned(), TOOLCHAIN.to_owned()),
            ("OCTET_DRIVER_PATH".to_owned(), fixture.driver_path.display().to_string()),
            ("OCTET_LINT_LIB".to_owned(), fixture.lint_lib_path.display().to_string()),
        ]
    };

    for (label, alias_value) in [("octet-env-only", None), ("octet-env-over-empty-aliases", Some(""))] {
        let (fixture, output) = run_with_env(label, &|fixture| {
            let mut env = canonical_env(fixture);
            if let Some(alias_value) = alias_value {
                for alias in ["TIGERSTYLE_TOOLCHAIN", "TIGERSTYLE_DRIVER_PATH", "TIGERSTYLE_LINT_LIB"] {
                    env.push((alias.to_owned(), alias_value.to_owned()));
                }
            }
            env
        });
        let log = fixture.log();
        assert!(
            output.status.success(),
            "{label}: OCTET_* runner env should configure the check: stdout={} stderr={} log={log}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            log.contains(&format!("RUSTUP_TOOLCHAIN={TOOLCHAIN}\n")),
            "{label}: toolchain from OCTET_TOOLCHAIN: {log}"
        );
        assert!(
            log.contains(&format!("RUSTC_WORKSPACE_WRAPPER={}\n", fixture.driver_path.display())),
            "{label}: driver from OCTET_DRIVER_PATH: {log}"
        );
        assert!(
            log.contains(&format!("DYLINT_LIBS=[\"{}\"]\n", fixture.lint_lib_path.display())),
            "{label}: lint library from OCTET_LINT_LIB: {log}"
        );
    }

    let (fixture, output) = run_with_env("empty-octet-driver-over-valid-alias", &|fixture| {
        let mut env = canonical_env(fixture);
        env[1].1 = String::new();
        env.push(("TIGERSTYLE_DRIVER_PATH".to_owned(), fixture.driver_path.display().to_string()));
        env
    });
    assert_eq!(
        output.status.code(),
        Some(2),
        "an explicit empty OCTET_DRIVER_PATH must not fall back to its alias: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let log = fixture.log();
    assert!(!log.contains("ARGS:"), "empty OCTET_DRIVER_PATH should fail before invoking cargo: {log}");
}

// rustc fails a compile that hit an error-level lint, so real Cargo exits 101 for denied findings.
#[test]
fn error_level_lint_findings_exit_with_code_one() {
    let fixture = ConsumerFixture::new("lint-failure", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message_with_level(
            "consumer",
            "no_unwrap",
            ERROR_LEVEL,
            "use of `.unwrap()`",
            "src/lib.rs",
            10,
            5,
            None,
        ),
        cargo_top_level_diagnostic("consumer", ERROR_LEVEL, "aborting due to 1 previous error"),
        cargo_build_finished(false),
    ];

    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, CARGO_COMPILE_FAILURE_EXIT);
    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_LINT_FAILURE),
        "lint failures should exit 1: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("Status: {STATUS_LINT_FAILURE}")),
        "lint failure summary should report lint-failure: {stderr}"
    );
    assert!(
        stderr.contains("Errors: 1"),
        "lint failure summary should count one error and skip rustc's abort summary: {stderr}"
    );
    assert_eq!(fixture.lockfile(), fixture.original_lockfile, "lint failure should not dirty lockfile");

    let sarif_output = run_with_output_format(&fixture, SARIF_OUTPUT_FORMAT, &lines, CARGO_COMPILE_FAILURE_EXIT);
    assert_eq!(sarif_output.status.code(), Some(EXIT_CODE_LINT_FAILURE));
    let sarif: serde_json::Value =
        serde_json::from_slice(&sarif_output.stdout).expect("parse lint-failure SARIF output");
    let invocation = &sarif["runs"][0]["invocations"][0];
    assert_eq!(invocation["exitCode"], EXIT_CODE_LINT_FAILURE);
    assert_eq!(invocation["executionSuccessful"], true, "denied findings are a successful scan: {invocation}");
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_LINT_FAILURE);
}

#[test]
fn non_lint_compile_errors_beside_denied_findings_exit_two() {
    let fixture =
        ConsumerFixture::new("lint-failure-compile-error", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let denied = cargo_compiler_message_with_level(
        "consumer",
        "no_unwrap",
        ERROR_LEVEL,
        "use of `.unwrap()`",
        "src/lib.rs",
        10,
        5,
        None,
    );
    let coded_error = cargo_compiler_message_with_level(
        "consumer",
        "E0308",
        ERROR_LEVEL,
        "mismatched types",
        "src/lib.rs",
        12,
        9,
        None,
    );
    let uncoded_error =
        cargo_top_level_diagnostic("consumer", ERROR_LEVEL, "cannot find macro `missing` in this scope");

    for (label, compile_error) in [("coded", coded_error), ("uncoded", uncoded_error)] {
        let lines = vec![
            denied.clone(),
            compile_error,
            cargo_top_level_diagnostic("consumer", "failure-note", "For more information about this error"),
            cargo_build_finished(false),
        ];
        let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, CARGO_COMPILE_FAILURE_EXIT);
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "{label} compile error must stay an integration failure: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(&format!("Status: {STATUS_INTEGRATION_FAILURE}")), "{label}: {stderr}");
    }
}

#[test]
fn non_json_cargo_stdout_lines_are_skipped_without_losing_the_run() {
    const PROC_MACRO_LINE: &str = "proc macro debug: expanding derive(Example)";

    let fixture = ConsumerFixture::new("non-json-stdout", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        PROC_MACRO_LINE.to_owned(),
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        String::new(),
        "{ not json".to_owned(),
        cargo_build_finished(true),
    ];

    let json = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, EXIT_CODE_SUCCESS);
    assert_eq!(
        json.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "non-JSON Cargo stdout must not abort the check: stdout={} stderr={}",
        String::from_utf8_lossy(&json.stdout),
        String::from_utf8_lossy(&json.stderr)
    );
    let stdout = String::from_utf8_lossy(&json.stdout);
    let findings: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("structured stdout stays JSON lines"))
        .collect();
    assert_eq!(findings.len(), 1, "the finding after the non-JSON line must be kept: {stdout}");
    assert!(!stdout.contains(PROC_MACRO_LINE), "non-JSON lines must not leak into structured stdout: {stdout}");

    let dir = artifact_dir(&fixture, "non-json-human");
    let human = run_with_check_args(
        &fixture,
        &["--artifact-dir", dir.to_str().expect("artifact dir utf8")],
        &lines,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(human.status.code(), Some(EXIT_CODE_SUCCESS));
    let stderr = String::from_utf8_lossy(&human.stderr);
    assert!(stderr.contains(PROC_MACRO_LINE), "human mode should echo non-JSON Cargo stdout to stderr: {stderr}");
    assert!(stderr.contains("Warnings: 1"), "human summary should count the finding: {stderr}");
    assert!(artifact_bundle_is_valid(&dir, "human"), "the bundle must still be written");
}

#[test]
fn warning_level_lint_findings_exit_with_code_zero() {
    let fixture = ConsumerFixture::new("lint-warning", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(true),
    ];

    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, EXIT_CODE_SUCCESS);
    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "warning-only lint findings should stay non-fatal: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let findings: Vec<serde_json::Value> =
        stdout.lines().map(|line| serde_json::from_str(line).expect("parse warning finding")).collect();
    assert_eq!(findings.len(), 1, "warning-only run should emit exactly one finding: {stdout}");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Status: warning-only"), "warning-only summary should report warning-only: {stderr}");
    assert!(stderr.contains("Warnings: 1"), "warning-only summary should count one warning: {stderr}");
    assert_eq!(fixture.lockfile(), fixture.original_lockfile, "warning-only lint finding should not dirty lockfile");
}

#[test]
fn lockfile_mutation_restores_original_and_exits_two() {
    let fixture = ConsumerFixture::new("lockfile-restore", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &[],
        0,
        true,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "lockfile mutation should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fixture.lockfile(), fixture.original_lockfile, "lockfile should be restored after mutation");
}

#[test]
fn lockfile_mutation_artifact_bundle_reports_final_exit_code() {
    let fixture =
        ConsumerFixture::new("lockfile-restore-artifact-dir", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "lockfile-mutation");
    let stdout_file = write_json_stdout_file(&fixture, &[cargo_build_finished(true)]);
    let output = fixture.run_with_launcher_and_env(
        None,
        &[("TS_STDOUT_FILE", stdout_file.to_str().expect("stdout file utf8"))],
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        EXIT_CODE_SUCCESS,
        true,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "lockfile mutation should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fixture.lockfile(), fixture.original_lockfile, "lockfile should be restored after mutation");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("restored the original lockfile"),
        "lockfile mutation should report the restore: {stderr}"
    );
    assert!(
        stderr.contains("Status: integration-failure"),
        "lockfile mutation summary should report integration-failure: {stderr}"
    );

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(status["exit_code"], output.status.code().expect("lockfile mutation exit code"));
    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert!(
        summary.contains("Status: integration-failure"),
        "lockfile mutation summary.txt should report integration-failure: {summary}"
    );
    let sarif = read_json_artifact(&dir.join(RESULTS_SARIF_FILE));
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(
        sarif["runs"][0]["invocations"][0]["exitCode"],
        output.status.code().expect("lockfile mutation exit code")
    );
    assert_eq!(sarif["runs"][0]["invocations"][0]["executionSuccessful"], false);
    assert_provenance_matches_artifacts(&dir, SARIF_OUTPUT_FORMAT);
}

#[test]
fn missing_lockfile_mutation_removes_generated_lockfile_and_exits_two() {
    let fixture = ConsumerFixture::new("missing-lockfile-restore", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    fs::remove_file(fixture.repo.join("Cargo.lock")).expect("remove consumer Cargo.lock before test");
    assert!(
        !fixture.repo.join("Cargo.lock").exists(),
        "consumer Cargo.lock should start missing for the missing-lockfile contract"
    );

    let output = fixture.run(
        &[],
        0,
        true,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "missing-lockfile mutation should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !fixture.repo.join("Cargo.lock").exists(),
        "generated consumer Cargo.lock should be removed again after fail-closed restoration"
    );
}

#[test]
fn missing_lockfile_clean_success_preserves_absence() {
    let fixture = ConsumerFixture::new("missing-lockfile-success", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    fs::remove_file(fixture.repo.join("Cargo.lock")).expect("remove consumer Cargo.lock before clean-success test");
    assert!(
        !fixture.repo.join("Cargo.lock").exists(),
        "consumer Cargo.lock should start missing for the clean-success missing-lockfile contract"
    );

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        None,
        Some(fixture.lint_lib_path.as_path()),
        Some("test-rev"),
    );
    assert!(
        output.status.success(),
        "missing-lockfile clean success should stay green: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !fixture.repo.join("Cargo.lock").exists(),
        "clean successful run should preserve the absence of consumer Cargo.lock"
    );
}

#[test]
fn bootstrap_lockfile_mutation_restores_original_and_exits_two() {
    let fixture =
        ConsumerFixture::new("bootstrap-lockfile-restore", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_with_bootstrap_lockfile_mutation(
        &[],
        0,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        None,
        Some(fixture.lint_lib_path.as_path()),
        Some("test-rev"),
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "bootstrap-phase lockfile mutation should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fixture.lockfile(),
        fixture.original_lockfile,
        "bootstrap mutation should restore the consumer lockfile"
    );
}

#[test]
fn bootstraps_lint_library_when_explicit_path_is_missing() {
    let fixture = ConsumerFixture::new("lint-lib-bootstrap", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run(
        &[],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        output.status.success(),
        "lint-library bootstrap should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    let build_pos = log.find("ARGS:build").expect("saw lint-library build in cargo log");
    let check_pos = log.find("ARGS:check").expect("saw consumer cargo check in cargo log");
    assert!(build_pos < check_pos, "lint-library build should happen before cargo check: {log}");
    assert!(
        !log.contains(&format!("DYLINT_LIBS=[\"{}\"]\n", fixture.lint_lib_path.display())),
        "lint-library bootstrap should not reuse the explicit fixture lint path: {log}"
    );
    assert!(
        log.contains("liboctet@nightly-2026-03-21-x86_64-unknown-linux-gnu.so"),
        "bootstrapped lint library should use the toolchain-suffixed dylint path: {log}"
    );
}

fn first_embedded_source_dir(cache_home: &Path) -> PathBuf {
    let sources_root = cache_home.join("octet/sources");
    let entries = fs::read_dir(&sources_root)
        .unwrap_or_else(|error| panic!("read embedded source cache {}: {error}", sources_root.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1, "expected exactly one embedded source dir under {}", sources_root.display());
    entries.into_iter().next().expect("embedded source dir")
}

fn set_tree_permissions(root: &Path, dir_mode: u32, file_mode: u32) {
    let metadata = fs::metadata(root).unwrap_or_else(|error| panic!("metadata {}: {error}", root.display()));
    let mode = if metadata.is_dir() { dir_mode } else { file_mode };
    let mut perms = metadata.permissions();
    perms.set_mode(mode);
    fs::set_permissions(root, perms).unwrap_or_else(|error| panic!("chmod {}: {error}", root.display()));
    if metadata.is_dir() {
        for entry in fs::read_dir(root).unwrap_or_else(|error| panic!("read dir {}: {error}", root.display())) {
            let entry = entry.unwrap_or_else(|error| panic!("dir entry under {}: {error}", root.display()));
            set_tree_permissions(&entry.path(), dir_mode, file_mode);
        }
    }
}

#[test]
fn installed_cargo_subcommand_works_without_repo_checkout() {
    let standalone = build_standalone_cargo_octet();
    let fixture = ConsumerFixture::new("installed-subcommand", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));

    let output = fixture.run_with_launcher(
        Some(&standalone.bin_path),
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        output.status.success(),
        "installed cargo-octet should succeed without a repo checkout: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    let build_pos = log.find("ARGS:build").expect("saw embedded lint-library build in cargo log");
    let check_pos = log.find("ARGS:check").expect("saw consumer cargo check in cargo log");
    assert!(build_pos < check_pos, "lint-library build should happen before cargo check: {log}");
    assert!(
        !log.contains(&standalone.source_root.display().to_string()),
        "installed cargo-octet should not rely on the removed standalone source tree: {log}"
    );
}

#[test]
fn installed_cargo_subcommand_reuses_valid_embedded_source_cache_without_reextracting() {
    let standalone = build_standalone_cargo_octet();
    let fixture = ConsumerFixture::new("installed-cache-hit", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let cache_home_tmp = TempDir::new("installed-cache-hit-home");
    let cache_home = cache_home_tmp.path().join("cache-home");
    let cache_home_value = cache_home.display().to_string();

    let first_output = fixture.run_with_launcher_and_env(
        Some(&standalone.bin_path),
        &[("XDG_CACHE_HOME", cache_home_value.as_str())],
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        first_output.status.success(),
        "first installed cargo-octet run should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&first_output.stdout),
        String::from_utf8_lossy(&first_output.stderr)
    );

    let source_dir = first_embedded_source_dir(&cache_home);
    set_tree_permissions(&source_dir, 0o555, 0o444);

    let second_output = fixture.run_with_launcher_and_env(
        Some(&standalone.bin_path),
        &[("XDG_CACHE_HOME", cache_home_value.as_str())],
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        second_output.status.success(),
        "cached installed cargo-octet run should succeed without re-extracting: stdout={} stderr={}",
        String::from_utf8_lossy(&second_output.stdout),
        String::from_utf8_lossy(&second_output.stderr)
    );
    let marker_mode = fs::metadata(source_dir.join(".tigerstyle-source-blake3"))
        .expect("embedded source marker metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(marker_mode, 0o444, "embedded source marker should stay read-only when cache is reused");
    set_tree_permissions(&source_dir, 0o755, 0o644);
}

#[test]
fn installed_cargo_subcommand_recovers_corrupt_embedded_source_cache() {
    let standalone = build_standalone_cargo_octet();
    let fixture = ConsumerFixture::new("installed-cache-recovery", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let cache_home_tmp = TempDir::new("installed-cache-recovery-home");
    let cache_home = cache_home_tmp.path().join("cache-home");
    let cache_home_value = cache_home.display().to_string();

    let first_output = fixture.run_with_launcher_and_env(
        Some(&standalone.bin_path),
        &[("XDG_CACHE_HOME", cache_home_value.as_str())],
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        first_output.status.success(),
        "first installed cargo-octet run should succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&first_output.stdout),
        String::from_utf8_lossy(&first_output.stderr)
    );

    let source_dir = first_embedded_source_dir(&cache_home);
    let marker_path = source_dir.join(".tigerstyle-source-blake3");
    fs::write(&marker_path, "corrupt-marker\n")
        .unwrap_or_else(|error| panic!("write {}: {error}", marker_path.display()));

    let second_output = fixture.run_with_launcher_and_env(
        Some(&standalone.bin_path),
        &[("XDG_CACHE_HOME", cache_home_value.as_str())],
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        second_output.status.success(),
        "installed cargo-octet should recover corrupt embedded source cache: stdout={} stderr={}",
        String::from_utf8_lossy(&second_output.stdout),
        String::from_utf8_lossy(&second_output.stderr)
    );
    let marker =
        fs::read_to_string(&marker_path).unwrap_or_else(|error| panic!("read {}: {error}", marker_path.display()));
    assert_ne!(
        marker.trim_end(),
        "corrupt-marker",
        "embedded source cache marker should be rewritten after recovery"
    );
}

#[test]
fn installed_cargo_subcommand_falls_back_to_temp_cache_when_home_caches_are_unwritable() {
    let standalone = build_standalone_cargo_octet();
    let fixture =
        ConsumerFixture::new("installed-temp-cache-fallback", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let blocked_roots = TempDir::new("installed-temp-cache-blocked");
    let blocked_xdg = blocked_roots.path().join("blocked-xdg");
    let blocked_home = blocked_roots.path().join("blocked-home");
    fs::create_dir_all(&blocked_xdg).unwrap_or_else(|error| panic!("create {}: {error}", blocked_xdg.display()));
    fs::create_dir_all(&blocked_home).unwrap_or_else(|error| panic!("create {}: {error}", blocked_home.display()));
    set_tree_permissions(&blocked_xdg, 0o555, 0o444);
    set_tree_permissions(&blocked_home, 0o555, 0o444);

    let temp_root_tmp = TempDir::new("installed-temp-cache-root");
    let temp_root = temp_root_tmp.path().join("tmp-root");
    fs::create_dir_all(&temp_root).unwrap_or_else(|error| panic!("create {}: {error}", temp_root.display()));

    let blocked_xdg_value = blocked_xdg.display().to_string();
    let blocked_home_value = blocked_home.display().to_string();
    let temp_root_value = temp_root.display().to_string();
    let output = fixture.run_with_launcher_and_env(
        Some(&standalone.bin_path),
        &[
            ("XDG_CACHE_HOME", blocked_xdg_value.as_str()),
            ("HOME", blocked_home_value.as_str()),
            ("TMPDIR", temp_root_value.as_str()),
        ],
        &[],
        0,
        false,
        None,
        Some(fixture.driver_path.as_path()),
        None,
        None,
    );
    assert!(
        output.status.success(),
        "installed cargo-octet should fall back to temp cache when home caches are unwritable: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let temp_cache_root = temp_root.join("octet-cache");
    let source_dir = first_embedded_source_dir(&temp_cache_root);
    assert!(
        source_dir.starts_with(&temp_cache_root),
        "embedded source cache should be materialized under temp fallback root {} but got {}",
        temp_cache_root.display(),
        source_dir.display()
    );
    assert!(
        !blocked_xdg.join("tigerstyle").exists(),
        "unwritable XDG cache root should stay unused: {}",
        blocked_xdg.display()
    );
    assert!(
        !blocked_home.join(".cache").exists(),
        "unwritable HOME cache root should stay unused: {}",
        blocked_home.display()
    );

    set_tree_permissions(&blocked_xdg, 0o755, 0o644);
    set_tree_permissions(&blocked_home, 0o755, 0o644);
}

#[test]
fn installed_cargo_subcommand_handles_concurrent_first_use_of_shared_embedded_source_cache() {
    let standalone = build_standalone_cargo_octet();
    let cache_home_tmp = TempDir::new("installed-concurrent-cache-home");
    let cache_home = cache_home_tmp.path().join("cache-home");
    fs::create_dir_all(&cache_home).unwrap_or_else(|error| panic!("create {}: {error}", cache_home.display()));

    let mut handles = Vec::new();
    for label in ["installed-concurrent-cache-a", "installed-concurrent-cache-b"] {
        let bin_path = standalone.bin_path.clone();
        let cache_home = cache_home.clone();
        handles.push(std::thread::spawn(move || {
            let fixture = ConsumerFixture::new(label, &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
            let cache_home_value = cache_home.display().to_string();
            let output = fixture.run_with_launcher_and_env(
                Some(bin_path.as_path()),
                &[("XDG_CACHE_HOME", cache_home_value.as_str())],
                &[],
                0,
                false,
                None,
                Some(fixture.driver_path.as_path()),
                None,
                None,
            );
            (label, output)
        }));
    }

    for handle in handles {
        let (label, output) = handle.join().expect("join concurrent installed cargo-octet run");
        assert!(
            output.status.success(),
            "{label} should succeed during concurrent first-use cache extraction: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let source_dir = first_embedded_source_dir(&cache_home);
    let file_name = source_dir.file_name().and_then(|value| value.to_str()).expect("embedded source dir name");
    assert!(
        !file_name.starts_with('.'),
        "concurrent cache extraction should leave the final hash dir, not a staging dir: {}",
        source_dir.display()
    );
    assert!(
        source_dir.join(".tigerstyle-source-blake3").is_file(),
        "concurrent cache extraction should leave a valid hash marker in {}",
        source_dir.display()
    );
}

#[test]
fn checked_in_nix_consumer_fixture_is_reviewable() {
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/consumer-integration/nix-consumer");
    let cargo_toml = fs::read_to_string(fixture_root.join("Cargo.toml")).unwrap_or_else(|error| {
        panic!("read checked-in nix consumer Cargo.toml under {}: {error}", fixture_root.display())
    });
    let flake = fs::read_to_string(fixture_root.join("flake.nix"))
        .unwrap_or_else(|error| panic!("read checked-in nix consumer flake under {}: {error}", fixture_root.display()));

    assert!(
        cargo_toml.contains("[workspace.metadata.octet]"),
        "checked-in nix consumer fixture must carry workspace octet metadata: {}",
        fixture_root.display()
    );
    assert!(
        flake.contains("mkConsumerCheck"),
        "checked-in nix consumer fixture must exercise the first-party Nix helper: {}",
        fixture_root.display()
    );
}

#[test]
fn pre_commit_deny_all_hook_launches_pinned_runner_with_deny_flags() {
    let fixture = ConsumerFixture::new("pre-commit-deny-all", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let shell = bash_path().expect("find bash");
    write_executable(
        &fixture.fakebin.join("nix"),
        &format!(
            r#"#!{shell}
set -euo pipefail
printf 'NIX_ARGS:%s\n' "$*" >> "$TS_LOG"
printf 'DYLINT_RUSTFLAGS:%s\n' "${{DYLINT_RUSTFLAGS:-}}" >> "$TS_LOG"
"#,
            shell = shell.display(),
        ),
    );

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let hook_path = repo_root.join("hooks/octet-deny-all.sh");
    let path = format!("{}:{}", fixture.fakebin.display(), env::var("PATH").expect("PATH"));
    let output = Command::new(&hook_path)
        .arg("--workspace")
        .current_dir(&fixture.repo)
        .env("PATH", path)
        .env("TS_LOG", &fixture.log_path)
        .output()
        .expect("run deny-all pre-commit hook");

    assert!(
        output.status.success(),
        "deny-all pre-commit hook should delegate successfully to fake nix: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let log = fixture.log();
    assert!(log.contains("NIX_ARGS:run path:"), "hook should use the pinned flake path: {log}");
    assert!(
        log.contains("#cargo-octet -- check --workspace"),
        "hook should run cargo-octet check and preserve explicit args: {log}"
    );
    for required in [
        "-D unknown_lints",
        "-D numeric_units",
        "-D raw_arithmetic_overflow",
        "-D no_recursion",
    ] {
        assert!(log.contains(required), "hook should inject deny flag `{required}` through DYLINT_RUSTFLAGS: {log}");
    }
}

// Cargo aliases expand only to Cargo arguments, so the default-on gate ships as a wrapper script.
#[test]
fn octet_check_wrapper_template_runs_gate_before_cargo_check() {
    let tmp = TempDir::new("octet-check-wrapper");
    let shell = bash_path().expect("find bash");
    let fakebin = tmp.path().join("bin");
    let log_path = tmp.path().join("cargo.log");
    write_executable(
        &fakebin.join("cargo"),
        &format!(
            r#"#!{shell}
printf '%s\n' "$*" >> "$TS_LOG"
if [[ "${{1:-}}" == "octet" ]]; then
  exit "${{TS_GATE_EXIT:?}}"
fi
"#,
            shell = shell.display(),
        ),
    );
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/octet-check.sh");
    let template_source = fs::read_to_string(&template)
        .unwrap_or_else(|error| panic!("read wrapper template {}: {error}", template.display()));
    assert!(template_source.starts_with("#!/bin/sh\n"), "wrapper template must stay POSIX sh");
    let path = format!("{}:{}", fakebin.display(), env::var("PATH").expect("PATH"));

    for (gate_exit, expected_log) in [
        (EXIT_CODE_SUCCESS, "octet check\ncheck --lib\n"),
        (EXIT_CODE_LINT_FAILURE, "octet check\n"),
        (EXIT_CODE_INTEGRATION_FAILURE, "octet check\n"),
    ] {
        let _ = fs::remove_file(&log_path);
        let output = Command::new(&shell)
            .arg(&template)
            .arg("--lib")
            .current_dir(tmp.path())
            .env("PATH", &path)
            .env("TS_LOG", &log_path)
            .env("TS_GATE_EXIT", gate_exit.to_string())
            .output()
            .expect("run wrapper template");
        assert_eq!(
            output.status.code(),
            Some(gate_exit),
            "wrapper should return the gate status: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::read_to_string(&log_path).unwrap_or_default(),
            expected_log,
            "gate exit {gate_exit} should run the gate first and stop before `cargo check` on failure"
        );
    }
}

#[test]
fn thin_wrapper_fixture_delegates_without_policy_logic() {
    let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/consumer-integration/justfile");
    let source = fs::read_to_string(&fixture_path)
        .unwrap_or_else(|error| panic!("read thin-wrapper fixture {}: {error}", fixture_path.display()));

    assert!(
        source.contains("cargo octet check"),
        "thin-wrapper fixture must delegate to cargo octet check: {}",
        fixture_path.display()
    );
    for forbidden in [
        "RUSTC_WORKSPACE_WRAPPER",
        "DYLINT_LIBS",
        "DYLINT_NO_DEPS",
        "TIGERSTYLE_TOOLCHAIN",
        "cargo check",
        "cargo dylint",
    ] {
        assert!(
            !source.contains(forbidden),
            "thin-wrapper fixture must not reimplement rollout policy with `{forbidden}`: {}",
            fixture_path.display()
        );
    }
}

// --- Structured output integration tests ---

const EXIT_CODE_SUCCESS: i32 = 0;
const EXIT_CODE_LINT_FAILURE: i32 = 1;
const EXIT_CODE_INTEGRATION_FAILURE: i32 = 2;
const WARNING_LEVEL: &str = "warning";
const ERROR_LEVEL: &str = "error";
const CARGO_COMPILE_FAILURE_EXIT: i32 = 101;
const JSON_OUTPUT_FORMAT: &str = "json";
const SARIF_OUTPUT_FORMAT: &str = "sarif";
const STATUS_CLEAN: &str = "clean";
const STATUS_WARNING_ONLY: &str = "warning-only";
const STATUS_LINT_FAILURE: &str = "lint-failure";
const STATUS_INTEGRATION_FAILURE: &str = "integration-failure";
const BASELINE_SCHEMA_VERSION: u64 = 1;
const FINDING_SCHEMA_VERSION: u64 = 2;
const STATUS_JSON_FILE: &str = "status.json";
const COMMAND_TXT_FILE: &str = "command.txt";
const SUMMARY_TXT_FILE: &str = "summary.txt";
const RESULTS_JSONL_FILE: &str = "results.jsonl";
const RESULTS_SARIF_FILE: &str = "results.sarif";
const PROVENANCE_JSONL_FILE: &str = "provenance.jsonl";

fn cargo_compiler_message(
    target_name: &str,
    lint_name: &str,
    message: &str,
    file: &str,
    line: u32,
    col: u32,
    suggestion: Option<(&str, &str)>,
) -> String {
    cargo_compiler_message_with_level(target_name, lint_name, WARNING_LEVEL, message, file, line, col, suggestion)
}

fn cargo_compiler_message_with_level(
    target_name: &str,
    lint_name: &str,
    level: &str,
    message: &str,
    file: &str,
    line: u32,
    col: u32,
    suggestion: Option<(&str, &str)>,
) -> String {
    let children = match suggestion {
        Some((replacement, applicability)) => format!(
            r#"[{{"message":"try this","code":null,"level":"help","spans":[{{"file_name":"{file}","byte_start":0,"byte_end":1,"line_start":{line},"line_end":{line},"column_start":{col},"column_end":{col},"is_primary":true,"text":[],"label":null,"suggested_replacement":"{replacement}","suggestion_applicability":"{applicability}","expansion":null}}],"children":[],"rendered":null}}]"#
        ),
        None => "[]".to_owned(),
    };
    format!(
        r#"{{"reason":"compiler-message","package_id":"path+file:///fake#{target_name}@0.1.0","manifest_path":"/fake/Cargo.toml","target":{{"kind":["lib"],"crate_types":["lib"],"name":"{target_name}","src_path":"/fake/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true}},"message":{{"$message_type":"diagnostic","message":"{message}","code":{{"code":"{lint_name}","explanation":null}},"level":"{level}","spans":[{{"file_name":"{file}","byte_start":0,"byte_end":1,"line_start":{line},"line_end":{line},"column_start":{col},"column_end":{col},"is_primary":true,"text":[],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}}],"children":{children},"rendered":"{level}[{lint_name}]: {message}\n --> {file}:{line}:{col}\n"}}}}"#
    )
}

fn cargo_compiler_message_with_source_text(
    target_name: &str,
    lint_name: &str,
    message: &str,
    file: &str,
    line: u32,
    col: u32,
    source_text: &str,
) -> String {
    format!(
        r#"{{"reason":"compiler-message","package_id":"path+file:///fake#{target_name}@0.1.0","manifest_path":"/fake/Cargo.toml","target":{{"kind":["lib"],"crate_types":["lib"],"name":"{target_name}","src_path":"/fake/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true}},"message":{{"$message_type":"diagnostic","message":"{message}","code":{{"code":"{lint_name}","explanation":null}},"level":"warning","spans":[{{"file_name":"{file}","byte_start":0,"byte_end":1,"line_start":{line},"line_end":{line},"column_start":{col},"column_end":{col},"is_primary":true,"text":[{{"text":"{source_text}","highlight_start":{col},"highlight_end":{col}}}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}}],"children":[],"rendered":"warning[{lint_name}]: {message}\n --> {file}:{line}:{col}\n"}}}}"#
    )
}

fn cargo_build_finished(success: bool) -> String {
    format!(r#"{{"reason":"build-finished","success":{success}}}"#)
}

fn cargo_top_level_diagnostic(target_name: &str, level: &str, message: &str) -> String {
    format!(
        r#"{{"reason":"compiler-message","package_id":"path+file:///fake#{target_name}@0.1.0","manifest_path":"/fake/Cargo.toml","target":{{"kind":["lib"],"crate_types":["lib"],"name":"{target_name}","src_path":"/fake/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true}},"message":{{"rendered":"{level}: {message}\n","$message_type":"diagnostic","children":[],"level":"{level}","message":"{message}","spans":[],"code":null}}}}"#
    )
}

fn cargo_compiler_artifact(target_name: &str, fresh: bool) -> String {
    format!(
        r#"{{"reason":"compiler-artifact","package_id":"path+file:///fake#{target_name}@0.1.0","manifest_path":"/fake/Cargo.toml","target":{{"kind":["lib"],"crate_types":["lib"],"name":"{target_name}","src_path":"/fake/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true}},"profile":{{"opt_level":"0","debuginfo":2,"debug_assertions":true,"overflow_checks":true,"test":false}},"features":[],"filenames":["/fake/target/debug/lib{target_name}.rlib"],"executable":null,"fresh":{fresh}}}"#
    )
}

fn write_json_stdout_file(fixture: &ConsumerFixture, lines: &[String]) -> PathBuf {
    let path = fixture.repo.join("../.cargo-json-stdout");
    fs::write(&path, lines.join("\n") + "\n").expect("write JSON stdout file");
    path
}

fn run_with_check_args(
    fixture: &ConsumerFixture,
    check_args: &[&str],
    json_lines: &[String],
    cargo_exit: i32,
) -> std::process::Output {
    let stdout_file = write_json_stdout_file(fixture, json_lines);
    fixture.run_with_launcher_and_env(
        None,
        &[("TS_STDOUT_FILE", stdout_file.to_str().unwrap())],
        check_args,
        cargo_exit,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    )
}

fn run_with_output_format(
    fixture: &ConsumerFixture,
    output_format: &str,
    json_lines: &[String],
    cargo_exit: i32,
) -> std::process::Output {
    run_with_check_args(fixture, &["--output-format", output_format], json_lines, cargo_exit)
}

fn artifact_dir(fixture: &ConsumerFixture, label: &str) -> PathBuf {
    fixture.repo.join("artifacts").join(label)
}

fn read_artifact(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn read_json_artifact(path: &Path) -> serde_json::Value {
    let contents = read_artifact(path);
    serde_json::from_str(&contents)
        .unwrap_or_else(|error| panic!("parse {} as JSON: {error}\n{}", path.display(), contents))
}

fn artifact_file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
        .map(|entry| entry.expect("artifact dir entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn sorted_object_keys(value: &serde_json::Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .unwrap_or_else(|| panic!("expected JSON object, got: {value}"))
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

fn assert_metadata_shape(metadata: &serde_json::Value) {
    assert_eq!(
        sorted_object_keys(metadata),
        vec![
            "config_hash".to_owned(),
            "profile_hash".to_owned(),
            "profile_name".to_owned(),
            "rustc_version".to_owned(),
            "tool_name".to_owned(),
            "tool_version".to_owned(),
            "toolchain".to_owned(),
        ],
        "metadata should expose deterministic replay fields"
    );
    assert_eq!(metadata["tool_name"], "cargo-octet");
    assert!(metadata["config_hash"].as_str().expect("config hash").starts_with("b3:"));
    assert!(metadata["profile_hash"].as_str().expect("profile hash").starts_with("b3:"));
    assert!(metadata["rustc_version"].as_str().expect("rustc version").starts_with("rustc "));
}

fn expected_artifact_files(output_format: &str) -> Vec<String> {
    let mut names = match output_format {
        "human" => vec![
            COMMAND_TXT_FILE.to_owned(),
            PROVENANCE_JSONL_FILE.to_owned(),
            STATUS_JSON_FILE.to_owned(),
            SUMMARY_TXT_FILE.to_owned(),
        ],
        JSON_OUTPUT_FORMAT => vec![
            COMMAND_TXT_FILE.to_owned(),
            PROVENANCE_JSONL_FILE.to_owned(),
            RESULTS_JSONL_FILE.to_owned(),
            STATUS_JSON_FILE.to_owned(),
            SUMMARY_TXT_FILE.to_owned(),
        ],
        SARIF_OUTPUT_FORMAT => vec![
            COMMAND_TXT_FILE.to_owned(),
            PROVENANCE_JSONL_FILE.to_owned(),
            RESULTS_SARIF_FILE.to_owned(),
            STATUS_JSON_FILE.to_owned(),
            SUMMARY_TXT_FILE.to_owned(),
        ],
        other => panic!("unexpected output format: {other}"),
    };
    names.sort();
    names
}

fn artifact_bundle_is_valid(dir: &Path, output_format: &str) -> bool {
    if !dir.is_dir() {
        return false;
    }

    let expected = expected_artifact_files(output_format);
    if artifact_file_names(dir) != expected {
        return false;
    }

    expected.iter().all(|name| dir.join(name).is_file())
}

fn assert_provenance_matches_artifacts(dir: &Path, output_format: &str) {
    let records = read_provenance_records(dir);
    let artifact_names = expected_artifact_files(output_format)
        .into_iter()
        .filter(|name| name != PROVENANCE_JSONL_FILE)
        .collect::<Vec<_>>();

    assert_eq!(
        records.len(),
        artifact_names.len(),
        "one provenance record should cover each non-provenance artifact"
    );

    for artifact_name in artifact_names {
        let record = records
            .iter()
            .find(|candidate| candidate["artifact_locator"] == artifact_name)
            .unwrap_or_else(|| panic!("missing provenance record for {artifact_name}: {records:#?}"));
        let artifact_bytes = fs::read(dir.join(&artifact_name)).expect("read provenanced artifact");
        let artifact_hash = blake3::hash(&artifact_bytes).to_hex().to_string();
        assert_eq!(record["schema_version"], "octet-provenance-record/v1");
        assert_eq!(record["checker_id"], "cargo-octet");
        assert_eq!(record["blake3"], artifact_hash);
        assert_eq!(record["checked_scope"], "profile:workspace-metadata");
        if artifact_name == RESULTS_JSONL_FILE || artifact_name == RESULTS_SARIF_FILE {
            assert_eq!(record["source_id"], "octet.runner.static-findings");
            assert_eq!(record["evidence_tier"], "static_lint");
        } else {
            assert_eq!(record["source_id"], "octet.runner.artifact-bundle");
            assert_eq!(record["evidence_tier"], "manual_review_required");
            assert!(
                record["human_action"].as_str().expect("manual review action").contains("review runner status"),
                "manual review provenance should carry a human action: {record:#?}"
            );
        }
    }
}

fn read_provenance_records(dir: &Path) -> Vec<serde_json::Value> {
    read_artifact(&dir.join(PROVENANCE_JSONL_FILE))
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("parse provenance line: {error}: {line}")))
        .collect()
}

fn launcher_path_from_log(log: &str) -> &str {
    log.lines()
        .find_map(|line| line.strip_prefix("LAUNCHER:"))
        .unwrap_or_else(|| panic!("missing launcher line in log: {log}"))
}

fn trailing_summary(stderr: &str) -> &str {
    let summary_header = "--- octet summary ---";
    let start = stderr.find(summary_header).unwrap_or_else(|| panic!("missing summary header in stderr: {stderr}"));
    &stderr[start..]
}

fn three_finding_json_lines() -> Vec<String> {
    vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message(
            "aspen-core",
            "no_unwrap",
            "use of `.unwrap()`",
            "src/connection.rs",
            42,
            5,
            Some((".expect(\\\"reason\\\")", "MaybeIncorrect")),
        ),
        cargo_compiler_message(
            "aspen-core",
            "function_length",
            "function `handle_request` is 82 lines long (limit: 70)",
            "src/router.rs",
            15,
            1,
            None,
        ),
        cargo_compiler_artifact("aspen-dns", false),
        cargo_compiler_message(
            "aspen-dns",
            "unbounded_channel",
            "use of unbounded channel",
            "src/resolver.rs",
            28,
            9,
            None,
        ),
        cargo_build_finished(true),
    ]
}

fn duplicated_finding_json_lines() -> Vec<String> {
    const FIRST_FINDING_INDEX: usize = 1;

    let mut lines = three_finding_json_lines();
    lines.insert(FIRST_FINDING_INDEX, lines[FIRST_FINDING_INDEX].clone());
    lines
}

fn four_finding_json_lines() -> Vec<String> {
    let mut lines = three_finding_json_lines();
    lines.insert(
        lines.len() - 1,
        cargo_compiler_message(
            "aspen-core",
            "no_unwrap",
            "use of `.unwrap()` in new path",
            "src/new_connection.rs",
            7,
            3,
            None,
        ),
    );
    lines
}

#[test]
fn structured_json_output_contains_all_required_fields() {
    let fixture = ConsumerFixture::new("json-output", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &three_finding_json_lines(), EXIT_CODE_SUCCESS);

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "warning-only findings should exit 0: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let findings: Vec<serde_json::Value> =
        stdout.lines().map(|line| serde_json::from_str(line).expect("parse JSON finding")).collect();

    assert_eq!(findings.len(), 3, "expected 3 findings, got: {stdout}");

    for (i, f) in findings.iter().enumerate() {
        assert_eq!(f["version"], FINDING_SCHEMA_VERSION, "finding {i} missing version");
        assert!(f["index"].as_str().is_some(), "finding {i} missing index");
        assert!(f["stable_id"].as_str().is_some(), "finding {i} missing stable_id");
        assert!(f["lint"].as_str().is_some(), "finding {i} missing lint");
        assert!(f["group"].as_str().is_some(), "finding {i} missing group");
        assert!(f["severity"].as_str().is_some(), "finding {i} missing severity");
        assert!(f["file"].as_str().is_some(), "finding {i} missing file");
        assert!(f["line"].is_number(), "finding {i} missing line");
        assert!(f["column"].is_number(), "finding {i} missing column");
        assert!(f["message"].as_str().is_some(), "finding {i} missing message");
        assert!(f["principle"].as_str().is_some(), "finding {i} missing principle");
        assert!(f["crate_name"].as_str().is_some(), "finding {i} missing crate_name");
    }

    assert_eq!(findings[0]["lint"], "no_unwrap");
    assert_eq!(findings[0]["group"], "tigerstyle::safety");
    assert_eq!(findings[0]["file"], "src/connection.rs");
    assert_eq!(findings[0]["line"], 42);
    assert_eq!(findings[0]["crate_name"], "aspen-core");

    assert_eq!(findings[1]["lint"], "unbounded_channel");
    assert_eq!(findings[1]["crate_name"], "aspen-dns");

    assert_eq!(findings[2]["lint"], "function_length");
    assert_eq!(findings[2]["group"], "tigerstyle::structure");
}

#[test]
fn semantic_identity_survives_file_rename() {
    let fixture = ConsumerFixture::new("semantic-identity-rename", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let original = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/old_name.rs", 10, 5, None),
        cargo_build_finished(true),
    ];
    let renamed = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/new_name.rs", 10, 5, None),
        cargo_build_finished(true),
    ];

    let first = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &original, EXIT_CODE_SUCCESS);
    let second = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &renamed, EXIT_CODE_SUCCESS);
    assert_eq!(first.status.code(), Some(EXIT_CODE_SUCCESS));
    assert_eq!(second.status.code(), Some(EXIT_CODE_SUCCESS));

    let first_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&first.stdout).lines().next().expect("first finding"))
            .expect("json");
    let second_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&second.stdout).lines().next().expect("second finding"))
            .expect("json");
    assert_eq!(first_finding["semantic_id"], second_finding["semantic_id"]);
    assert_eq!(first_finding["stable_id"], second_finding["stable_id"]);
    assert_eq!(first_finding["identity_status"], "unsupported");
    assert_eq!(first_finding["normalized_snippet_hash"], "unsupported");
}

#[test]
fn json_findings_report_effect_family_cache_status_and_unknown_lints() {
    let fixture = ConsumerFixture::new("effect-cache-output", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_compiler_message("aspen-core", "mystery_lint", "unknown diagnostic", "src/lib.rs", 11, 5, None),
        cargo_build_finished(true),
    ];
    let output =
        run_with_check_args(&fixture, &["--output-format", JSON_OUTPUT_FORMAT, "--cache"], &lines, EXIT_CODE_SUCCESS);
    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let findings: Vec<serde_json::Value> =
        stdout.lines().map(|line| serde_json::from_str(line).expect("parse JSON finding")).collect();
    assert_eq!(findings[0]["effect_family"], "failure");
    assert_eq!(findings[0]["cache_status"], "bypassed");
    assert_eq!(findings[1]["lint"], "mystery_lint");
    assert_eq!(findings[1]["group"], "tigerstyle::unknown");
    assert_eq!(findings[1]["effect_family"], "unknown");
}

#[test]
fn human_summary_aggregates_by_effect_family() {
    let fixture = ConsumerFixture::new("effect-summary", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, "human", &three_finding_json_lines(), EXIT_CODE_SUCCESS);
    assert_eq!(output.status.code(), Some(EXIT_CODE_SUCCESS));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let summary = trailing_summary(&stderr);
    assert!(summary.contains("By effect:"), "summary should include effect aggregation: {summary}");
    assert!(summary.contains("failure"), "summary should include failure effect: {summary}");
    assert!(summary.contains("resource"), "summary should include resource effect: {summary}");
}

#[test]
fn cache_uses_content_identity_and_bypasses_unsupported_inputs() {
    let fixture = ConsumerFixture::new("content-cache", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let computed = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message_with_source_text(
            "aspen-core",
            "no_unwrap",
            "use of `.unwrap()`",
            "src/lib.rs",
            10,
            5,
            "let value = input.unwrap();",
        ),
        cargo_build_finished(true),
    ];

    let first = run_with_check_args(
        &fixture,
        &["--output-format", JSON_OUTPUT_FORMAT, "--cache"],
        &computed,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(first.status.code(), Some(EXIT_CODE_SUCCESS));
    let first_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&first.stdout).lines().next().expect("first finding"))
            .expect("json");
    assert_eq!(first_finding["identity_status"], "computed");
    assert_eq!(first_finding["cache_status"], "miss");

    let second = run_with_check_args(
        &fixture,
        &["--output-format", JSON_OUTPUT_FORMAT, "--cache"],
        &computed,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(second.status.code(), Some(EXIT_CODE_SUCCESS));
    let second_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&second.stdout).lines().next().expect("second finding"))
            .expect("json");
    assert_eq!(second_finding["cache_status"], "hit");

    write_file(&fixture.repo.join("dylint.toml"), "[octet]\n# changed config\n");
    let changed_config = run_with_check_args(
        &fixture,
        &["--output-format", JSON_OUTPUT_FORMAT, "--cache"],
        &computed,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(changed_config.status.code(), Some(EXIT_CODE_SUCCESS));
    let changed_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&changed_config.stdout).lines().next().expect("changed finding"))
            .expect("json");
    assert_eq!(changed_finding["cache_status"], "miss");
    assert_ne!(changed_finding["semantic_id"], first_finding["semantic_id"]);

    let unsupported = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(true),
    ];
    let bypass = run_with_check_args(
        &fixture,
        &["--output-format", JSON_OUTPUT_FORMAT, "--cache"],
        &unsupported,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(bypass.status.code(), Some(EXIT_CODE_SUCCESS));
    let bypass_finding: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&bypass.stdout).lines().next().expect("bypass finding"))
            .expect("json");
    assert_eq!(bypass_finding["identity_status"], "unsupported");
    assert_eq!(bypass_finding["cache_status"], "bypassed");
}

#[test]
fn baseline_matches_semantic_identity_after_rename() {
    let fixture = ConsumerFixture::new("baseline-semantic-rename", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");
    let original = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/old_name.rs", 10, 5, None),
        cargo_build_finished(true),
    ];
    let renamed = vec![
        cargo_compiler_artifact("aspen-core", false),
        cargo_compiler_message("aspen-core", "no_unwrap", "use of `.unwrap()`", "src/new_name.rs", 10, 5, None),
        cargo_build_finished(true),
    ];

    let write_output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &original,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(write_output.status.code(), Some(EXIT_CODE_SUCCESS));

    let accepted_output = run_with_check_args(
        &fixture,
        &["--output-format", JSON_OUTPUT_FORMAT, "--baseline", baseline_path_str],
        &renamed,
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(accepted_output.status.code(), Some(EXIT_CODE_SUCCESS));
    let baseline = read_json_artifact(&baseline_path);
    let stored = &baseline["findings"][0];
    assert!(stored["semantic_id"].as_str().is_some(), "baseline stores semantic_id: {stored}");
    assert_eq!(stored["identity_status"], "unsupported");
}

#[test]
fn migration_manifest_commands_are_deterministic_and_safe() {
    let fixture = ConsumerFixture::new("migration-manifest", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let manifest = fixture.repo.join(".octet/migrations/starter.json");
    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");

    let start = Command::new(&bin)
        .args([
            "migrate",
            "start",
            "--profile",
            "starter",
            "--manifest",
            manifest.to_str().expect("manifest utf8"),
            "--format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run migrate start");
    assert_eq!(start.status.code(), Some(EXIT_CODE_SUCCESS), "stderr={}", String::from_utf8_lossy(&start.stderr));
    let manifest_json = read_json_artifact(&manifest);
    assert_eq!(manifest_json["schema_version"], 1);
    assert_eq!(manifest_json["profile"], "starter");
    assert!(manifest_json["config_hash"].as_str().expect("config hash").starts_with("b3:"));
    assert!(manifest_json["crate_graph_hash"].as_str().expect("crate graph hash").starts_with("b3:"));

    let status = Command::new(&bin)
        .args([
            "migrate",
            "status",
            "--manifest",
            manifest.to_str().expect("manifest utf8"),
            "--format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run migrate status");
    assert_eq!(status.status.code(), Some(EXIT_CODE_SUCCESS));
    let status_json: serde_json::Value = serde_json::from_slice(&status.stdout).expect("status json");
    assert_eq!(status_json["unresolved"], 0);
    assert_eq!(status_json["manual_review_required"], 0);

    let before = fs::read_to_string(&manifest).expect("read manifest before apply-safe");
    let apply = Command::new(&bin)
        .args([
            "migrate",
            "apply-safe",
            "--manifest",
            manifest.to_str().expect("manifest utf8"),
            "--format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run migrate apply-safe");
    assert_eq!(apply.status.code(), Some(EXIT_CODE_SUCCESS));
    let after = fs::read_to_string(&manifest).expect("read manifest after apply-safe");
    assert_eq!(before, after, "safe apply must not mutate manual-review state without machine-applicable fixes");
}

#[test]
fn migrate_rejected_invocations_do_not_write_files() {
    let fixture = ConsumerFixture::new("migration-rejected", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let manifest = fixture.repo.join(".octet/migrations/starter.json");
    let manifest_arg = manifest.to_str().expect("manifest utf8");
    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");
    let run = |args: &[&str]| Command::new(&bin).args(args).current_dir(&fixture.repo).output().expect("run migrate");

    let start = run(&["migrate", "start", "--profile", "starter", "--manifest", manifest_arg]);
    assert_eq!(start.status.code(), Some(EXIT_CODE_SUCCESS), "stderr={}", String::from_utf8_lossy(&start.stderr));
    let mut reviewed = read_json_artifact(&manifest);
    reviewed["accepted_findings"] = serde_json::json!(["finding-accepted"]);
    reviewed["deferred_findings"] = serde_json::json!(["finding-b", "finding-a"]);
    write_file(&manifest, &format!("{}\n", serde_json::to_string_pretty(&reviewed).expect("render manifest")));
    let before = fs::read_to_string(&manifest).expect("read reviewed manifest");

    for args in [
        ["migrate", "start", "--dry-run", "--manifest", manifest_arg].as_slice(),
        ["migrate", "apply-safe", "--dry-run", "--manifest", manifest_arg].as_slice(),
        [
            "migrate",
            "start",
            "--manifest",
            manifest_arg,
            "--output-format",
            "sarif",
        ]
        .as_slice(),
        [
            "migrate",
            "apply-safe",
            "--manifest",
            manifest_arg,
            "--output-format",
            "sarif",
        ]
        .as_slice(),
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE), "{args:?} must be rejected");
        assert_eq!(
            fs::read_to_string(&manifest).expect("read manifest"),
            before,
            "{args:?} must not rewrite the reviewed manifest"
        );
    }

    let session = fixture.repo.join("migration-session.json");
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/structured-migration-session.json");
    write_file(&session, &fs::read_to_string(template).expect("read session template"));
    let operation_manifest = fixture.repo.join("artifacts/migration/operation-manifest.json");
    let rejected_apply = run(&[
        "migrate",
        "session",
        "apply",
        "--session",
        session.to_str().expect("session utf8"),
        "--operation-manifest",
        operation_manifest.to_str().expect("operation manifest utf8"),
        "--output-format",
        "sarif",
    ]);
    assert_eq!(rejected_apply.status.code(), Some(EXIT_CODE_INTEGRATION_FAILURE));
    assert!(!operation_manifest.exists(), "rejected session apply must not write the operation manifest");
}

#[test]
fn migrate_session_apply_writes_only_clean_safe_record_only_manifests() {
    let fixture = ConsumerFixture::new("migration-session-apply", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");
    let template_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/structured-migration-session.json");
    let template: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(template_path).expect("read session template"))
            .expect("template json");
    let apply = |session: &serde_json::Value, label: &str| {
        let session_path = fixture.repo.join(format!("{label}-session.json"));
        write_file(&session_path, &serde_json::to_string_pretty(session).expect("render session"));
        let manifest = fixture.repo.join(format!("artifacts/migration/{label}-operation-manifest.json"));
        let output = Command::new(&bin)
            .args(["migrate", "session", "apply", "--session"])
            .arg(&session_path)
            .arg("--operation-manifest")
            .arg(&manifest)
            .args(["--output-format", JSON_OUTPUT_FORMAT])
            .current_dir(&fixture.repo)
            .output()
            .expect("run migrate session apply");
        (output, manifest)
    };

    let (clean, clean_manifest) = apply(&template, "clean");
    assert_eq!(clean.status.code(), Some(EXIT_CODE_SUCCESS), "stderr={}", String::from_utf8_lossy(&clean.stderr));
    assert_eq!(read_json_artifact(&clean_manifest)["operations"].as_array().map(Vec::len), Some(1));

    let mut manual_review = template.clone();
    manual_review["planned_operations"]
        .as_array_mut()
        .expect("planned operations")
        .push(serde_json::json!({
            "operation_id": "rewrite-release-doc",
            "operation_kind": "rewrite",
            "target_locator": "docs/release-candidate.md",
            "safety": "manual-review",
            "dry_run_preview": "rewrite cargo-slotcar mentions"
        }));
    let (rejected, rejected_manifest) = apply(&manual_review, "manual-review");
    assert_eq!(rejected.status.code(), Some(EXIT_CODE_LINT_FAILURE));
    assert!(!rejected_manifest.exists(), "apply with diagnostics must not write the operation manifest");
    let report: serde_json::Value = serde_json::from_slice(&rejected.stdout).expect("apply report json");
    let operations = report["operations"].as_array().expect("report operations");
    assert!(
        operations
            .iter()
            .all(|operation| operation["operation_kind"] == "record-only" && operation["safety"] == "safe"),
        "{report}"
    );
    assert!(
        report["diagnostics"].as_array().expect("report diagnostics").iter().any(|diagnostic| diagnostic
            .as_str()
            .is_some_and(|text| text.contains("apply.unsupported_operation `rewrite-release-doc`"))),
        "{report}"
    );
}

#[test]
fn transcript_reports_content_hash_and_fails_closed() {
    let fixture = ConsumerFixture::new("transcript-report", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let good = fixture.repo.join("docs/good.md");
    write_file(
        &good,
        r#"# Example

```octet-transcript
$ cargo octet check --output-format json
=> {"version":1
```
"#,
    );
    let bad = fixture.repo.join("docs/bad.md");
    write_file(&bad, "# Missing expected output\n\n```octet-transcript\n$ cargo octet check\n```\n");
    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");

    let good_output = Command::new(&bin)
        .args([
            "transcript",
            good.to_str().expect("good utf8"),
            "--format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run transcript good");
    assert_eq!(good_output.status.code(), Some(EXIT_CODE_SUCCESS));
    let good_json: serde_json::Value = serde_json::from_slice(&good_output.stdout).expect("good transcript json");
    assert_eq!(good_json["status"], "passed");
    assert!(good_json["transcript_hash"].as_str().expect("transcript hash").starts_with("b3:"));
    assert_eq!(good_json["provenance"]["checker_id"], "octet-transcript");
    assert_eq!(good_json["provenance"]["source_id"], "octet.transcript.assertion");
    assert_eq!(good_json["provenance"]["evidence_tier"], "transcript_assertion");
    assert_eq!(good_json["provenance"]["artifact_locator"], good.display().to_string());

    let bad_output = Command::new(&bin)
        .args([
            "transcript",
            bad.to_str().expect("bad utf8"),
            "--format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run transcript bad");
    assert_eq!(bad_output.status.code(), Some(EXIT_CODE_LINT_FAILURE));
    let bad_json: serde_json::Value = serde_json::from_slice(&bad_output.stdout).expect("bad transcript json");
    assert_eq!(bad_json["status"], "failed");
    assert!(
        bad_json["failures"]
            .as_array()
            .expect("failures")
            .iter()
            .any(|failure| failure.as_str().unwrap_or_default().contains("expected-output"))
    );
}

#[test]
fn baseline_file_deduplicates_repeated_stable_id_records() {
    const UNIQUE_FINDING_TOTAL: usize = 3;

    let fixture = ConsumerFixture::new("baseline-deduplicates", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &duplicated_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(output.status.code(), Some(EXIT_CODE_SUCCESS));
    let baseline = read_json_artifact(&baseline_path);
    let findings = baseline["findings"].as_array().expect("baseline findings array");
    assert_eq!(findings.len(), UNIQUE_FINDING_TOTAL);
    let stable_ids = findings
        .iter()
        .map(|finding| finding["stable_id"].as_str().expect("stable id"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(stable_ids.len(), UNIQUE_FINDING_TOTAL);
}

// r[verify octet.runner_self_check.warning_budget]
// r[verify octet.runner_self_check.warning_budget.baseline]
// r[verify octet.runner_self_check.warning_budget.regression]
#[test]
fn baseline_file_accepts_current_findings_and_gates_new_ids() {
    let fixture = ConsumerFixture::new("baseline-file", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");

    let write_output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        write_output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "writing a warning-only baseline should keep the normal exit code: stderr={}",
        String::from_utf8_lossy(&write_output.stderr)
    );

    let baseline = read_json_artifact(&baseline_path);
    assert_eq!(baseline["schema_version"], BASELINE_SCHEMA_VERSION);
    assert_eq!(baseline["finding_schema_version"], FINDING_SCHEMA_VERSION);
    assert!(baseline["baseline_hash"].as_str().is_some(), "baseline should carry a deterministic hash");
    assert_metadata_shape(&baseline["metadata"]);
    assert_eq!(baseline["findings"].as_array().expect("baseline findings array").len(), 3);
    assert!(
        baseline["findings"]
            .as_array()
            .expect("baseline findings array")
            .iter()
            .all(|finding| finding["stable_id"].as_str().is_some()),
        "every accepted finding should store a stable_id"
    );

    let accepted_dir = artifact_dir(&fixture, "baseline-accepted");
    let accepted_output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--baseline",
            baseline_path_str,
            "--artifact-dir",
            accepted_dir.to_str().expect("accepted artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        accepted_output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "fully accepted warning-only findings should stay exit 0: stderr={}",
        String::from_utf8_lossy(&accepted_output.stderr)
    );
    let accepted_status = read_json_artifact(&accepted_dir.join(STATUS_JSON_FILE));
    assert_eq!(accepted_status["status"], STATUS_WARNING_ONLY);
    assert_eq!(accepted_status["baseline"]["accepted_total"], 3);
    assert_eq!(accepted_status["baseline"]["accepted_current"], 3);
    assert_eq!(accepted_status["baseline"]["new_total"], 0);
    assert_eq!(accepted_status["baseline"]["stale_total"], 0);
    assert_eq!(
        accepted_status["baseline"]["baseline_hash"], baseline["baseline_hash"],
        "evaluating a just-written baseline should report the stored baseline hash"
    );

    let drift_dir = artifact_dir(&fixture, "baseline-drift");
    let drift_output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--baseline",
            baseline_path_str,
            "--artifact-dir",
            drift_dir.to_str().expect("drift artifact dir utf8"),
        ],
        &four_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        drift_output.status.code(),
        Some(EXIT_CODE_LINT_FAILURE),
        "one unaccepted stable_id should fail the drift gate: stdout={} stderr={}",
        String::from_utf8_lossy(&drift_output.stdout),
        String::from_utf8_lossy(&drift_output.stderr)
    );
    let drift_stdout = String::from_utf8_lossy(&drift_output.stdout);
    assert_eq!(drift_stdout.lines().count(), 4, "drift run should still emit all current findings");
    let drift_status = read_json_artifact(&drift_dir.join(STATUS_JSON_FILE));
    assert_eq!(drift_status["status"], STATUS_LINT_FAILURE);
    assert_eq!(drift_status["baseline"]["accepted_total"], 3);
    assert_eq!(drift_status["baseline"]["accepted_current"], 3);
    assert_eq!(drift_status["baseline"]["new_total"], 1);
    assert_eq!(drift_status["baseline"]["stale_total"], 0);
    assert_eq!(drift_status["baseline"]["new_finding_ids"].as_array().expect("new finding ids").len(), 1);
}

#[test]
fn baseline_write_and_gate_follow_denied_lint_classification() {
    let fixture =
        ConsumerFixture::new("baseline-write-lint-failure", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");
    let refused_dir = artifact_dir(&fixture, "baseline-write-refused");
    let dir = artifact_dir(&fixture, "baseline-lint-failure");
    let finding = |level, line| {
        cargo_compiler_message_with_level(
            "consumer",
            "no_unwrap",
            level,
            "use of `.unwrap()`",
            "src/lib.rs",
            line,
            5,
            None,
        )
    };

    // Denied lints stop Cargo before every crate is checked, so no baseline is written from that
    // run.
    let refused = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
            "--artifact-dir",
            refused_dir.to_str().expect("artifact dir utf8"),
        ],
        &[finding(ERROR_LEVEL, 10), cargo_build_finished(false)],
        CARGO_COMPILE_FAILURE_EXIT,
    );
    assert_eq!(
        refused.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "a requested baseline that cannot be produced should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&refused.stdout),
        String::from_utf8_lossy(&refused.stderr)
    );
    let refused_stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        refused_stderr.contains("denied lints made Cargo fail")
            && refused_stderr.contains("lower those lints to `warn`"),
        "the refusal should name the cause and the remedy: {refused_stderr}"
    );
    assert!(!baseline_path.exists(), "an incomplete scan must not create a baseline");
    let refused_status = read_json_artifact(&refused_dir.join(STATUS_JSON_FILE));
    assert_eq!(refused_status["status"], STATUS_INTEGRATION_FAILURE);

    // With the lint lowered to warn, Cargo completes and the baseline records the finding.
    let written = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &[finding(WARNING_LEVEL, 10), cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        written.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "a complete warning-only scan should write the baseline: stdout={} stderr={}",
        String::from_utf8_lossy(&written.stdout),
        String::from_utf8_lossy(&written.stderr)
    );
    let baseline = read_json_artifact(&baseline_path);
    assert_eq!(baseline["findings"].as_array().map(Vec::len), Some(1), "baseline should record the finding");

    let gated = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--baseline",
            baseline_path_str,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &[
            finding(ERROR_LEVEL, 10),
            cargo_compiler_message_with_level(
                "consumer",
                "no_panic",
                ERROR_LEVEL,
                "use of `panic!`",
                "src/lib.rs",
                20,
                5,
                None,
            ),
            cargo_build_finished(false),
        ],
        CARGO_COMPILE_FAILURE_EXIT,
    );
    assert_eq!(gated.status.code(), Some(EXIT_CODE_LINT_FAILURE));
    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["status"], STATUS_LINT_FAILURE);
    assert_eq!(status["baseline"]["new_total"], 1, "baseline gate should evaluate the denied run: {status}");
}

#[test]
fn baseline_write_skips_incomplete_cargo_runs() {
    let fixture = ConsumerFixture::new("baseline-write-failed", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(false),
    ];

    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &lines,
        EXIT_CODE_LINT_FAILURE,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "failed cargo runs should report integration failure: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!baseline_path.exists(), "failed cargo runs must not create or overwrite acceptance baselines");
}

#[test]
fn baseline_evaluation_withholds_stale_ids_when_cargo_stops_early() {
    let fixture = ConsumerFixture::new("baseline-stale-incomplete", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let baseline_path = fixture.repo.join("octet-baseline.json");
    let baseline_path_str = baseline_path.to_str().expect("baseline path utf8");
    let finding = |lint, level, message, line| {
        cargo_compiler_message_with_level("consumer", lint, level, message, "src/lib.rs", line, 5, None)
    };
    let written = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--write-baseline",
            baseline_path_str,
        ],
        &[
            finding("no_unwrap", WARNING_LEVEL, "use of `.unwrap()`", 10),
            finding("no_panic", WARNING_LEVEL, "use of `panic!`", 20),
            cargo_build_finished(true),
        ],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(written.status.code(), Some(EXIT_CODE_SUCCESS), "{}", String::from_utf8_lossy(&written.stderr));

    // A complete scan that no longer reports `no_panic` marks that accepted ID stale.
    let complete_dir = artifact_dir(&fixture, "baseline-stale-complete");
    let complete = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--baseline",
            baseline_path_str,
            "--artifact-dir",
            complete_dir.to_str().expect("artifact dir utf8"),
        ],
        &[
            finding("no_unwrap", WARNING_LEVEL, "use of `.unwrap()`", 10),
            cargo_build_finished(true),
        ],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(complete.status.code(), Some(EXIT_CODE_SUCCESS), "{}", String::from_utf8_lossy(&complete.stderr));

    // A denied lint stops Cargo before every crate is checked, so absent accepted IDs are unknown,
    // not stale.
    let incomplete_dir = artifact_dir(&fixture, "baseline-stale-incomplete");
    let incomplete = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--baseline",
            baseline_path_str,
            "--artifact-dir",
            incomplete_dir.to_str().expect("artifact dir utf8"),
        ],
        &[
            finding("no_unwrap", ERROR_LEVEL, "use of `.unwrap()`", 10),
            cargo_build_finished(false),
        ],
        CARGO_COMPILE_FAILURE_EXIT,
    );
    assert_eq!(
        incomplete.status.code(),
        Some(EXIT_CODE_LINT_FAILURE),
        "{}",
        String::from_utf8_lossy(&incomplete.stderr)
    );
    let status = read_json_artifact(&incomplete_dir.join(STATUS_JSON_FILE));
    let sarif = read_json_artifact(&incomplete_dir.join(RESULTS_SARIF_FILE));
    for baseline in [&status["baseline"], &sarif["runs"][0]["properties"]["baseline"]] {
        assert!(baseline["stale_total"].is_null(), "incomplete scan must not report stale IDs: {baseline}");
        assert!(baseline["stale_finding_ids"].is_null(), "incomplete scan must not report stale IDs: {baseline}");
        assert_eq!(baseline["scan_complete"], false, "{baseline}");
        assert_eq!(baseline["accepted_current"], 1, "{baseline}");
        assert_eq!(baseline["new_total"], 0, "{baseline}");
    }
    let complete_status = read_json_artifact(&complete_dir.join(STATUS_JSON_FILE));
    assert_eq!(complete_status["baseline"]["scan_complete"], true, "{complete_status}");
    assert_eq!(complete_status["baseline"]["stale_total"], 1);
    assert_eq!(complete_status["baseline"]["stale_finding_ids"].as_array().map(Vec::len), Some(1));
}

#[test]
fn json_output_coexists_with_summary_on_stderr() {
    let fixture = ConsumerFixture::new("json-stderr", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &three_finding_json_lines(), EXIT_CODE_SUCCESS);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // stdout is pure JSON-lines
    for line in stdout.lines() {
        assert!(serde_json::from_str::<serde_json::Value>(line).is_ok(), "stdout line is not valid JSON: {line}");
    }

    // stderr has summary but no human diagnostics
    assert!(stderr.contains("--- octet summary ---"), "stderr missing summary header: {stderr}");
    assert!(stderr.contains("Findings: 3"), "stderr missing finding count: {stderr}");
    assert!(
        !stderr.contains("warning[no_unwrap]"),
        "stderr should not contain human diagnostics in json mode: {stderr}"
    );
}

#[test]
fn sarif_output_has_required_structural_fields() {
    let fixture = ConsumerFixture::new("sarif-output", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, SARIF_OUTPUT_FORMAT, &three_finding_json_lines(), EXIT_CODE_SUCCESS);

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "warning-only findings should exit 0: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let sarif: serde_json::Value = serde_json::from_str(&stdout).expect("parse SARIF JSON");

    assert_eq!(
        sarif["$schema"].as_str().unwrap(),
        "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/main/sarif-2.1/schema/sarif-schema-2.1.0.json"
    );
    assert_eq!(sarif["version"], "2.1.0");

    let run = &sarif["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "cargo-octet");
    assert!(run["tool"]["driver"]["version"].as_str().is_some(), "missing driver version");

    let rules = run["tool"]["driver"]["rules"].as_array().expect("rules array");
    assert_eq!(rules.len(), 3, "expected 3 rules for 3 distinct lints");

    let invocations = run["invocations"].as_array().expect("invocations array");
    assert_eq!(invocations.len(), 1, "expected one SARIF invocation");
    assert!(invocations[0]["commandLine"].as_str().is_some(), "missing SARIF invocation command line");
    assert_eq!(invocations[0]["exitCode"], EXIT_CODE_SUCCESS);

    assert_eq!(run["properties"]["status"], STATUS_WARNING_ONLY);
    assert_eq!(run["properties"]["exitCode"], EXIT_CODE_SUCCESS);
    assert_eq!(run["properties"]["warningFindings"], 3);
    assert_eq!(run["properties"]["errorFindings"], 0);

    let results = run["results"].as_array().expect("results array");
    assert_eq!(results.len(), 3, "expected 3 results");

    for (i, r) in results.iter().enumerate() {
        assert!(r["ruleId"].as_str().is_some(), "result {i} missing ruleId");
        assert!(r["level"].as_str().is_some(), "result {i} missing level");
        assert!(r["message"]["text"].as_str().is_some(), "result {i} missing message text");
        assert!(
            r["locations"][0]["physicalLocation"]["artifactLocation"]["uri"].as_str().is_some(),
            "result {i} missing location uri"
        );
        assert!(r["properties"]["findingIndex"].as_str().is_some(), "result {i} missing findingIndex property");
        assert!(r["properties"]["stableId"].as_str().is_some(), "result {i} missing stableId property");
    }

    assert_eq!(results[0]["properties"]["findingIndex"], "F1");
    assert_eq!(results[2]["properties"]["findingIndex"], "F3");
}

#[test]
fn summary_format_for_noisy_run() {
    let fixture = ConsumerFixture::new("summary-noisy", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &three_finding_json_lines(), EXIT_CODE_SUCCESS);

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("--- octet summary ---"), "missing summary header: {stderr}");
    assert!(stderr.contains("Status: warning-only"), "missing warning-only status: {stderr}");
    assert!(stderr.contains("Findings: 3"), "missing total count: {stderr}");
    assert!(stderr.contains("Warnings: 3"), "missing warning count: {stderr}");
    assert!(stderr.contains("Errors: 0"), "missing error count: {stderr}");
    assert!(stderr.contains("Autofixable: 0"), "missing autofixable count: {stderr}");
    assert!(stderr.contains("By crate:"), "missing by-crate section: {stderr}");
    assert!(stderr.contains("aspen-core"), "missing aspen-core in summary: {stderr}");
    assert!(stderr.contains("aspen-dns"), "missing aspen-dns in summary: {stderr}");
    assert!(stderr.contains("By lint:"), "missing by-lint section: {stderr}");
    assert!(stderr.contains("no_unwrap"), "missing no_unwrap in summary: {stderr}");
    assert!(stderr.contains("Index:"), "missing index section: {stderr}");
    assert!(stderr.contains("F1"), "missing F1 in index: {stderr}");
    assert!(stderr.contains("F3"), "missing F3 in index: {stderr}");
    assert!(stderr.ends_with("---\n"), "missing summary closing delimiter: {stderr}");
}

#[test]
fn summary_for_clean_run() {
    let fixture = ConsumerFixture::new("summary-clean", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![cargo_build_finished(true)];
    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, EXIT_CODE_SUCCESS);

    assert!(
        output.status.success(),
        "clean run should exit 0: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--- octet summary ---"), "missing summary header: {stderr}");
    assert!(stderr.contains("Status: clean"), "clean run should show clean status: {stderr}");
    assert!(stderr.contains("Findings: 0"), "clean run should show Findings: 0: {stderr}");
    assert!(stderr.contains("Warnings: 0"), "clean run should show zero warnings: {stderr}");
    assert!(stderr.contains("Errors: 0"), "clean run should show zero errors: {stderr}");
    assert!(stderr.contains("Autofixable: 0"), "clean run should show zero autofixable findings: {stderr}");
    assert!(!stderr.contains("By crate:"), "clean run should not have by-crate section: {stderr}");
    assert!(!stderr.contains("By lint:"), "clean run should not have by-lint section: {stderr}");
}

#[test]
fn clean_structured_run_stays_exit_zero() {
    let fixture = ConsumerFixture::new("clean-structured-run", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![cargo_build_finished(true)];
    let output = run_with_output_format(&fixture, SARIF_OUTPUT_FORMAT, &lines, EXIT_CODE_SUCCESS);

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "clean structured run should exit 0: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Status: clean"), "clean structured run should report clean status: {stderr}");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let sarif: serde_json::Value = serde_json::from_str(&stdout).expect("parse clean SARIF");
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_CLEAN);
    assert_eq!(sarif["runs"][0]["invocations"][0]["exitCode"], EXIT_CODE_SUCCESS);
    assert_eq!(sarif["runs"][0]["results"].as_array().expect("clean SARIF results array").len(), 0);
}

// r[verify octet.runner_self_check.failure.child_failure]
#[test]
fn cargo_compilation_failure_uses_integration_failure_exit_code() {
    let fixture =
        ConsumerFixture::new("integration-failure-exit-code", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(false),
    ];

    for output_format in [JSON_OUTPUT_FORMAT, SARIF_OUTPUT_FORMAT] {
        let output = run_with_output_format(&fixture, output_format, &lines, EXIT_CODE_LINT_FAILURE);
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "compile failure should exit 2 in {output_format} mode: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let stdout = String::from_utf8_lossy(&output.stdout);
        match output_format {
            JSON_OUTPUT_FORMAT => {
                for line in stdout.lines() {
                    assert!(
                        serde_json::from_str::<serde_json::Value>(line).is_ok(),
                        "stdout line is not valid JSON during compile failure: {line}"
                    );
                }
            }
            SARIF_OUTPUT_FORMAT => {
                let sarif: serde_json::Value = serde_json::from_str(&stdout).expect("parse integration-failure SARIF");
                assert!(
                    sarif["runs"][0]["results"].as_array().is_some(),
                    "compile failure SARIF should keep results array"
                );
                assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
            }
            _ => unreachable!("structured output formats are exhaustively covered"),
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Status: integration-failure"),
            "compile failure summary should report integration-failure in {output_format} mode: {stderr}"
        );
    }
}

#[test]
fn artifact_directory_captures_structured_run() {
    let fixture = ConsumerFixture::new("artifact-dir-structured", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "structured-run");
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "structured artifact run should exit 0 because findings are warning-only: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        artifact_file_names(&dir),
        expected_artifact_files(SARIF_OUTPUT_FORMAT),
        "artifact directory should contain exactly the expected files"
    );
    assert_provenance_matches_artifacts(&dir, SARIF_OUTPUT_FORMAT);

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(
        sorted_object_keys(&status),
        vec![
            "autofixable_findings".to_owned(),
            "cargo_process_exit".to_owned(),
            "error_findings".to_owned(),
            "exit_code".to_owned(),
            "metadata".to_owned(),
            "output_format".to_owned(),
            "status".to_owned(),
            "total_findings".to_owned(),
            "warning_findings".to_owned(),
        ],
        "status.json should use the exact top-level key set"
    );
    assert_eq!(sorted_object_keys(&status["cargo_process_exit"]), vec![
        "classification".to_owned(),
        "code".to_owned()
    ]);
    assert_eq!(status["status"], STATUS_WARNING_ONLY);
    assert_eq!(status["exit_code"], output.status.code().expect("structured artifact exit code"));
    assert_eq!(status["output_format"], SARIF_OUTPUT_FORMAT);
    assert_eq!(status["total_findings"], 3);
    assert_eq!(status["warning_findings"], 3);
    assert_eq!(status["error_findings"], 0);
    assert_eq!(status["cargo_process_exit"]["classification"], "success");
    assert_eq!(status["cargo_process_exit"]["code"], EXIT_CODE_SUCCESS);
    assert_metadata_shape(&status["metadata"]);

    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert_eq!(
        summary,
        String::from_utf8_lossy(&output.stderr),
        "summary.txt should byte-match stderr summary output"
    );
    assert!(summary.contains("Status: warning-only"), "artifact summary should report warning-only: {summary}");
    assert!(summary.contains("Findings: 3"), "artifact summary should report total findings: {summary}");

    let command = read_artifact(&dir.join(COMMAND_TXT_FILE));
    let fixture_log = fixture.log();
    let launcher = launcher_path_from_log(&fixture_log);
    let expected_command = format!("{launcher} check --output-format sarif --artifact-dir {}\n", dir.display());
    assert_eq!(command, expected_command, "command.txt should store the exact shell-ready command line");
    let sh_parse_status = Command::new("sh")
        .arg("-n")
        .arg("-c")
        .arg(command.trim_end())
        .status()
        .expect("parse command.txt with sh -n");
    assert!(sh_parse_status.success(), "command.txt should be valid POSIX sh syntax: {command}");

    let sarif = read_json_artifact(&dir.join(RESULTS_SARIF_FILE));
    assert_eq!(sarif["runs"][0]["properties"]["status"], status["status"]);
    assert_eq!(
        sarif["runs"][0]["properties"]["exitCode"],
        output.status.code().expect("structured artifact exit code")
    );
    assert_eq!(sarif["runs"][0]["properties"]["totalFindings"], status["total_findings"]);
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitCode"], status["cargo_process_exit"]["code"]);
}

#[test]
fn artifact_directory_captures_json_run() {
    let fixture = ConsumerFixture::new("artifact-dir-json", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "json-run");
    let previous_run = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(previous_run.status.code(), Some(EXIT_CODE_SUCCESS), "previous SARIF bundle should be written");
    let foreign_note = dir.join("notes.txt");
    let foreign_proofs = dir.join("proofs/rail.receipt");
    let stale_sarif_file = dir.join(RESULTS_SARIF_FILE);
    write_file(&foreign_note, "operator note\n");
    write_file(&foreign_proofs, "receipt\n");
    assert!(stale_sarif_file.is_file(), "previous SARIF bundle should leave results.sarif behind");
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "json artifact run should exit 0 because findings are warning-only: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mut expected_entries = expected_artifact_files(JSON_OUTPUT_FORMAT);
    expected_entries.extend(["notes.txt".to_owned(), "proofs".to_owned()]);
    expected_entries.sort();
    assert_eq!(
        artifact_file_names(&dir),
        expected_entries,
        "json artifact directory should hold this run's outputs beside the untouched foreign entries"
    );
    assert_eq!(read_artifact(&foreign_note), "operator note\n", "pruning must keep entries Octet did not write");
    assert_eq!(read_artifact(&foreign_proofs), "receipt\n", "pruning must keep directories Octet did not write");
    assert!(
        !stale_sarif_file.exists(),
        "runner should remove stale non-selected structured sidecars before writing the final bundle"
    );
    fs::remove_file(&foreign_note).expect("remove foreign note");
    fs::remove_dir_all(dir.join("proofs")).expect("remove foreign proofs");
    assert_provenance_matches_artifacts(&dir, JSON_OUTPUT_FORMAT);

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["status"], STATUS_WARNING_ONLY);
    assert_eq!(status["exit_code"], output.status.code().expect("json artifact exit code"));
    assert_eq!(status["output_format"], JSON_OUTPUT_FORMAT);
    assert_eq!(status["total_findings"], 3);
    assert_eq!(status["warning_findings"], 3);
    assert_eq!(status["error_findings"], 0);
    assert_eq!(status["autofixable_findings"], 0);
    assert_eq!(status["cargo_process_exit"]["classification"], "success");
    assert_eq!(status["cargo_process_exit"]["code"], EXIT_CODE_SUCCESS);
    assert_metadata_shape(&status["metadata"]);

    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert_eq!(
        summary,
        String::from_utf8_lossy(&output.stderr),
        "json summary.txt should byte-match stderr summary output"
    );
    assert!(
        summary.contains("Status: warning-only"),
        "json artifact summary should report warning-only: {summary}"
    );

    let json_lines = read_artifact(&dir.join(RESULTS_JSONL_FILE));
    assert_eq!(
        json_lines,
        String::from_utf8_lossy(&output.stdout),
        "results.jsonl should byte-match the emitted JSON stdout stream"
    );
    for line in json_lines.lines() {
        assert!(
            serde_json::from_str::<serde_json::Value>(line).is_ok(),
            "artifact JSON line should stay valid on success: {line}"
        );
    }
}

#[test]
fn baseline_and_cache_paths_inside_artifact_dir_are_rejected_before_cargo() {
    let fixture = ConsumerFixture::new("artifact-dir-owned-paths", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "owned-paths");
    let dir_arg = dir.to_str().expect("artifact dir utf8");
    let outside_baseline = fixture.repo.join("artifacts/owned-paths-baseline.json");
    let outside_baseline_arg = outside_baseline.to_str().expect("baseline path utf8");

    // A sibling whose name merely shares the artifact directory's prefix stays allowed.
    let accepted = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir_arg,
            "--write-baseline",
            outside_baseline_arg,
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        accepted.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "baseline beside the artifact directory should be accepted: stdout={} stderr={}",
        String::from_utf8_lossy(&accepted.stdout),
        String::from_utf8_lossy(&accepted.stderr)
    );
    let inside_baseline = dir.join("accepted-baseline.json");
    fs::copy(&outside_baseline, &inside_baseline).expect("place baseline inside the existing bundle");
    let inside_baseline_arg = inside_baseline.to_str().expect("baseline path utf8");
    let dotted_write_baseline = format!("{dir_arg}/../owned-paths/new-baseline.json");

    for (flag, args) in [
        ("--baseline", vec!["--artifact-dir", dir_arg, "--baseline", inside_baseline_arg]),
        ("--write-baseline", vec![
            "--artifact-dir",
            dir_arg,
            "--write-baseline",
            dotted_write_baseline.as_str(),
        ]),
        ("--write-baseline", vec!["--artifact-dir", dir_arg, "--write-baseline", dir_arg]),
        ("--cache", vec!["--artifact-dir", "./.octet", "--cache"]),
    ] {
        let mut check_args = vec!["--output-format", JSON_OUTPUT_FORMAT];
        check_args.extend(args.iter().copied());
        let output = run_with_check_args(&fixture, &check_args, &three_finding_json_lines(), EXIT_CODE_SUCCESS);
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "{args:?} must be rejected: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("`{flag}`")) && stderr.contains("inside `--artifact-dir`"),
            "{args:?} should name the conflicting flag: {stderr}"
        );
        assert!(!fixture.log().contains("ARGS:check"), "{args:?} must be rejected before Cargo runs");
        assert!(inside_baseline.is_file(), "{args:?} must not prune the accepted baseline");
    }
    assert!(!fixture.repo.join(".octet").exists(), "a rejected cache run must not create the cache directory");
}

#[test]
fn workspace_root_or_ancestor_artifact_dir_is_rejected_before_cargo() {
    let fixture =
        ConsumerFixture::new("artifact-dir-workspace-root", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    // Bundle markers at the root make it look like an earlier check bundle, which pruning accepts.
    write_file(&fixture.repo.join(STATUS_JSON_FILE), r#"{"status":"clean","exit_code":0}"#);
    write_file(&fixture.repo.join(PROVENANCE_JSONL_FILE), "{}\n");
    let parent = fixture.repo.parent().expect("fixture root").to_str().expect("fixture root utf8").to_owned();

    for artifact_dir in [".", "./src/..", parent.as_str()] {
        let output = run_with_check_args(
            &fixture,
            &["--output-format", JSON_OUTPUT_FORMAT, "--artifact-dir", artifact_dir],
            &three_finding_json_lines(),
            EXIT_CODE_SUCCESS,
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        for kept in ["Cargo.toml", "Cargo.lock", "dylint.toml", "src/lib.rs"] {
            assert!(fixture.repo.join(kept).is_file(), "`--artifact-dir {artifact_dir}` must keep {kept}: {stderr}");
        }
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "`--artifact-dir {artifact_dir}` must be rejected: {stderr}"
        );
        assert!(stderr.contains("`--artifact-dir`") && stderr.contains("workspace root"), "{stderr}");
        assert!(!fixture.log().contains("ARGS:check"), "`--artifact-dir {artifact_dir}` must fail before Cargo runs");
    }
}

#[test]
fn artifact_directory_records_integration_failure_cleanly() {
    let fixture = ConsumerFixture::new("artifact-dir-error", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "integration-failure");
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(false),
    ];
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &lines,
        EXIT_CODE_LINT_FAILURE,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "integration-failure artifact run should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        artifact_file_names(&dir),
        expected_artifact_files(JSON_OUTPUT_FORMAT),
        "integration-failure artifact directory should contain exactly the expected files"
    );
    assert_provenance_matches_artifacts(&dir, JSON_OUTPUT_FORMAT);

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(
        sorted_object_keys(&status),
        vec![
            "autofixable_findings".to_owned(),
            "cargo_process_exit".to_owned(),
            "error_findings".to_owned(),
            "exit_code".to_owned(),
            "metadata".to_owned(),
            "output_format".to_owned(),
            "status".to_owned(),
            "total_findings".to_owned(),
            "warning_findings".to_owned(),
        ],
        "integration-failure status.json should keep the exact top-level key set"
    );
    assert_eq!(sorted_object_keys(&status["cargo_process_exit"]), vec![
        "classification".to_owned(),
        "code".to_owned()
    ]);
    assert_eq!(status["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(status["exit_code"], output.status.code().expect("integration-failure exit code"));
    assert_eq!(status["cargo_process_exit"]["classification"], "exit-code");
    assert_eq!(status["cargo_process_exit"]["code"], EXIT_CODE_LINT_FAILURE);
    assert_metadata_shape(&status["metadata"]);

    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert_eq!(
        summary,
        String::from_utf8_lossy(&output.stderr),
        "integration-failure summary.txt should byte-match stderr summary output"
    );
    assert!(
        summary.contains("Status: integration-failure"),
        "integration-failure summary should report integration-failure: {summary}"
    );

    let json_lines = read_artifact(&dir.join(RESULTS_JSONL_FILE));
    assert_eq!(
        json_lines,
        String::from_utf8_lossy(&output.stdout),
        "results.jsonl should byte-match the emitted JSON stdout stream"
    );
    for line in json_lines.lines() {
        assert!(
            serde_json::from_str::<serde_json::Value>(line).is_ok(),
            "artifact JSON line should stay valid on integration failure: {line}"
        );
    }
}

#[test]
fn artifact_directory_captures_human_run() {
    let fixture = ConsumerFixture::new("artifact-dir-human", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "human-run");
    let output = run_with_check_args(
        &fixture,
        &["--artifact-dir", dir.to_str().expect("artifact dir utf8")],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "human artifact run should exit 0 for warning-only findings: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        artifact_file_names(&dir),
        expected_artifact_files("human"),
        "human artifact directory should omit structured-output sidecars"
    );
    assert_provenance_matches_artifacts(&dir, "human");
    assert!(output.stdout.is_empty(), "human artifact run should not emit stdout: {:?}", output.stdout);

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["output_format"], "human");
    assert_eq!(status["exit_code"], output.status.code().expect("human artifact exit code"));

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("warning[no_unwrap]"),
        "human artifact run should preserve rendered diagnostics: {stderr}"
    );
    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert_eq!(summary, trailing_summary(&stderr), "human summary.txt should match trailing stderr summary block");
}

#[test]
fn strict_profile_bundle_binds_profile_identity_and_passes_artifact_verification() {
    let fixture = ConsumerFixture::new("strict-profile-artifact", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    // The robust profile scans the implicit whole-workspace scope, which skips a directory link
    // that resolves outside the root and must record the skip.
    let linked_crate = fixture.repo.parent().expect("fixture parent").join("linked-crate");
    write_file(&linked_crate.join("src/lib.rs"), "pub fn linked() -> u32 { 1 }\n");
    std::os::unix::fs::symlink("../linked-crate", fixture.repo.join("linked")).expect("link crate into fixture");
    let dir = artifact_dir(&fixture, "strict-profile-run");
    let output = run_with_check_args(
        &fixture,
        &[
            "--profile",
            "robust",
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &[cargo_build_finished(true)],
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "strict-profile bundle should be emitted: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["metadata"]["profile_name"], "robust");
    assert!(status["metadata"]["profile_hash"].as_str().expect("profile hash").starts_with("b3:"));
    assert!(status["metadata"]["config_hash"].as_str().expect("config hash").starts_with("b3:"));
    let summary = read_artifact(&dir.join(SUMMARY_TXT_FILE));
    assert!(summary.contains("Profile: robust"));
    let function_addresses = read_json_artifact(&dir.join("function-addresses.json"));
    assert_eq!(function_addresses["mode"], "observe");
    assert_eq!(function_addresses["skipped_directory_links"], serde_json::json!(["linked"]));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("`linked` -> `../linked-crate`"),
        "skipped directory link should be announced: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let provenance = read_artifact(&dir.join(PROVENANCE_JSONL_FILE));
    for line in provenance.lines() {
        let record: serde_json::Value = serde_json::from_str(line).expect("profile provenance record");
        assert_eq!(record["checked_scope"], "profile:robust");
    }

    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");
    let verify = Command::new(&bin)
        .args([
            "artifact",
            "verify",
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
            "--output-format",
            JSON_OUTPUT_FORMAT,
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("verify strict-profile bundle");
    assert_eq!(
        verify.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "strict-profile bundle should verify: stdout={} stderr={}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&verify.stdout).expect("artifact verification report");
    assert_eq!(report["status"], "valid");
}

#[test]
fn artifact_verifier_accepts_real_bundle_and_rejects_tamper_without_mutation() {
    let fixture = ConsumerFixture::new("artifact-verifier", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "verifier-json-run");
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );
    assert_eq!(output.status.code(), Some(EXIT_CODE_SUCCESS));

    let bin = built_cargo_octet_bin().expect("build cargo-octet binary");
    let valence_export = fixture.repo.join("valence-provenance.json");
    let verify = Command::new(&bin)
        .args([
            "artifact",
            "verify",
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--emit-valence-provenance",
            valence_export.to_str().expect("valence export path utf8"),
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run artifact verifier");
    assert_eq!(
        verify.status.code(),
        Some(EXIT_CODE_SUCCESS),
        "complete bundle should verify: stdout={} stderr={}",
        String::from_utf8_lossy(&verify.stdout),
        String::from_utf8_lossy(&verify.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&verify.stdout).expect("artifact verifier json");
    assert_eq!(report["status"], "valid");
    assert_eq!(report["output_format"], JSON_OUTPUT_FORMAT);
    assert!(report["diagnostics"].as_array().expect("diagnostics").is_empty());
    let export_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&valence_export).expect("read Valence export")).expect("Valence export json");
    assert_eq!(export_json["schema_version"], "octet-valence-provenance-export/v1");
    assert!(
        export_json["provenance_records"]
            .as_array()
            .expect("provenance records")
            .iter()
            .any(|record| { record["artifact"] == RESULTS_JSONL_FILE && record["evidence_tier"] == "static_lint" })
    );

    let files_before_tamper = artifact_file_names(&dir);
    let tampered_path = dir.join(RESULTS_JSONL_FILE);
    let tampered_contents = format!("{}tamper\n", read_artifact(&tampered_path));
    write_file(&tampered_path, &tampered_contents);
    let tampered_before_verify = fs::read(&tampered_path).expect("read tampered artifact before verify");

    let tampered = Command::new(&bin)
        .args([
            "artifact",
            "verify",
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ])
        .current_dir(&fixture.repo)
        .output()
        .expect("run artifact verifier on tampered bundle");
    assert_eq!(
        tampered.status.code(),
        Some(EXIT_CODE_LINT_FAILURE),
        "tampered bundle should fail verification: stdout={} stderr={}",
        String::from_utf8_lossy(&tampered.stdout),
        String::from_utf8_lossy(&tampered.stderr)
    );
    let tampered_stdout = String::from_utf8_lossy(&tampered.stdout);
    assert!(
        tampered_stdout.contains("hash mismatch for artifact locator `results.jsonl`"),
        "tampered verifier output should name hash mismatch: {tampered_stdout}"
    );
    assert_eq!(artifact_file_names(&dir), files_before_tamper, "verifier must not mutate file set");
    assert_eq!(
        fs::read(&tampered_path).expect("read tampered artifact after verify"),
        tampered_before_verify,
        "verifier must not rewrite artifact contents"
    );
}

#[test]
fn partial_artifact_bundle_is_invalid() {
    let tmp = TempDir::new("partial-artifact-bundle");

    let human_dir = tmp.path().join("human");
    fs::create_dir_all(&human_dir).expect("create partial human dir");
    write_file(&human_dir.join(COMMAND_TXT_FILE), "cmd\n");
    write_file(&human_dir.join(STATUS_JSON_FILE), "{}\n");
    assert!(!artifact_bundle_is_valid(&human_dir, "human"), "human bundle missing summary must be invalid");
    write_file(&human_dir.join(SUMMARY_TXT_FILE), "summary\n");
    assert!(!artifact_bundle_is_valid(&human_dir, "human"), "human bundle missing provenance must be invalid");
    write_file(&human_dir.join(PROVENANCE_JSONL_FILE), "{}\n");
    assert!(artifact_bundle_is_valid(&human_dir, "human"), "complete human bundle should be valid");
    write_file(&human_dir.join("extra.txt"), "extra\n");
    assert!(!artifact_bundle_is_valid(&human_dir, "human"), "human bundle with extra sidecar must be invalid");

    let json_dir = tmp.path().join("json");
    fs::create_dir_all(&json_dir).expect("create partial json dir");
    write_file(&json_dir.join(COMMAND_TXT_FILE), "cmd\n");
    write_file(&json_dir.join(STATUS_JSON_FILE), "{}\n");
    write_file(&json_dir.join(SUMMARY_TXT_FILE), "summary\n");
    write_file(&json_dir.join(PROVENANCE_JSONL_FILE), "{}\n");
    assert!(
        !artifact_bundle_is_valid(&json_dir, JSON_OUTPUT_FORMAT),
        "json bundle missing results.jsonl must be invalid"
    );
    write_file(&json_dir.join(RESULTS_JSONL_FILE), "{}\n");
    assert!(artifact_bundle_is_valid(&json_dir, JSON_OUTPUT_FORMAT), "complete json bundle should be valid");
    write_file(&json_dir.join("extra.txt"), "extra\n");
    assert!(
        !artifact_bundle_is_valid(&json_dir, JSON_OUTPUT_FORMAT),
        "json bundle with extra sidecar must be invalid"
    );

    let sarif_dir = tmp.path().join("sarif");
    fs::create_dir_all(&sarif_dir).expect("create partial sarif dir");
    write_file(&sarif_dir.join(COMMAND_TXT_FILE), "cmd\n");
    write_file(&sarif_dir.join(STATUS_JSON_FILE), "{}\n");
    write_file(&sarif_dir.join(SUMMARY_TXT_FILE), "summary\n");
    write_file(&sarif_dir.join(PROVENANCE_JSONL_FILE), "{}\n");
    assert!(
        !artifact_bundle_is_valid(&sarif_dir, SARIF_OUTPUT_FORMAT),
        "sarif bundle missing results.sarif must be invalid"
    );
    write_file(&sarif_dir.join(RESULTS_SARIF_FILE), "{}\n");
    assert!(artifact_bundle_is_valid(&sarif_dir, SARIF_OUTPUT_FORMAT), "complete sarif bundle should be valid");
    write_file(&sarif_dir.join("extra.txt"), "extra\n");
    assert!(
        !artifact_bundle_is_valid(&sarif_dir, SARIF_OUTPUT_FORMAT),
        "sarif bundle with extra sidecar must be invalid"
    );
}

#[test]
fn artifact_directory_mid_write_failure_exits_two_and_invalidates_bundle() {
    let fixture =
        ConsumerFixture::new("artifact-dir-mid-write-failure", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "mid-write-failure");
    write_file(&dir.join(STATUS_JSON_FILE), "{}\n");
    write_file(&dir.join(PROVENANCE_JSONL_FILE), "{}\n");
    fs::create_dir_all(dir.join(RESULTS_SARIF_FILE)).expect("create blocking results.sarif directory");
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(true),
    ];
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &lines,
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "mid-write artifact failure should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    let summary_index = stderr.find("--- octet summary ---").expect("summary header in stderr");
    let error_index = stderr.find("error:").expect("artifact write error in stderr");
    assert!(
        summary_index < error_index,
        "late artifact write error should happen after summary emission: {stderr}"
    );
    assert!(
        stderr.contains("Status: integration-failure"),
        "artifact write failure summary should report integration-failure: {stderr}"
    );
    assert!(
        !output.stdout.is_empty(),
        "structured stdout should still be emitted after artifact failure finalization"
    );
    assert!(
        !artifact_bundle_is_valid(&dir, SARIF_OUTPUT_FORMAT),
        "missing required results.sarif file must invalidate the bundle"
    );

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(status["exit_code"], EXIT_CODE_INTEGRATION_FAILURE);
    assert_eq!(status["cargo_process_exit"]["classification"], "success");
    assert_eq!(status["cargo_process_exit"]["code"], EXIT_CODE_SUCCESS);

    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout).expect("parse emitted SARIF stdout");
    assert_eq!(sarif["runs"][0]["invocations"][0]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitClassification"], "success");
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitCode"], EXIT_CODE_SUCCESS);
}

#[test]
fn artifact_directory_setup_failure_exits_two() {
    let fixture =
        ConsumerFixture::new("artifact-dir-setup-failure", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let artifact_target = fixture.repo.join("occupied-artifact-path");
    write_file(&artifact_target, "occupied\n");
    let lines = vec![cargo_build_finished(true)];
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            artifact_target.to_str().expect("artifact target utf8"),
        ],
        &lines,
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "artifact-dir setup failure should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    let summary_index = stderr.find("--- octet summary ---").expect("summary header in stderr");
    let error_index = stderr.find("error:").expect("artifact-dir error in stderr");
    assert!(summary_index < error_index, "artifact-dir error should be reported after the summary: {stderr}");
    assert!(
        stderr.contains("Status: integration-failure"),
        "artifact-dir setup failure should finalize as integration-failure: {stderr}"
    );
    assert!(
        !artifact_target.join(STATUS_JSON_FILE).exists(),
        "invalid artifact path must not produce a status sidecar path"
    );

    let sarif: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("parse emitted setup-failure SARIF stdout");
    assert_eq!(sarif["runs"][0]["invocations"][0]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitClassification"], "success");
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitCode"], EXIT_CODE_SUCCESS);
}

#[test]
fn artifact_directory_refuses_non_bundle_directory_without_deleting() {
    let fixture =
        ConsumerFixture::new("artifact-dir-foreign-directory", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "cargo-target");
    let cache_tag = dir.join("CACHEDIR.TAG");
    let fingerprint = dir.join("debug/.fingerprint/consumer-hash/lib-consumer");
    write_file(&cache_tag, "Signature: 8a477f597d28d172789f06886806bc55\n");
    write_file(&fingerprint, "fingerprint\n");
    let files_before = artifact_file_names(&dir);

    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &three_finding_json_lines(),
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "non-bundle artifact directory should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not an existing `cargo octet check` bundle"),
        "refusal should name the bundle requirement: {stderr}"
    );
    assert!(
        stderr.contains("Status: integration-failure"),
        "refusal should finalize as integration-failure: {stderr}"
    );
    assert_eq!(artifact_file_names(&dir), files_before, "refused artifact directory must keep its entries");
    assert_eq!(read_artifact(&cache_tag), "Signature: 8a477f597d28d172789f06886806bc55\n");
    assert_eq!(read_artifact(&fingerprint), "fingerprint\n");
    assert!(!dir.join(STATUS_JSON_FILE).exists(), "refused artifact directory must not receive sidecars");
}

#[test]
fn rustc_failure_note_keeps_structured_compile_failure_report() {
    let fixture = ConsumerFixture::new("rustc-failure-note", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message_with_level(
            "consumer",
            "E0425",
            ERROR_LEVEL,
            "cannot find value `missing_value` in this scope",
            "src/lib.rs",
            1,
            21,
            None,
        ),
        cargo_top_level_diagnostic(
            "consumer",
            "failure-note",
            "For more information about this error, try `rustc --explain E0425`.",
        ),
        cargo_build_finished(false),
    ];

    for output_format in [JSON_OUTPUT_FORMAT, SARIF_OUTPUT_FORMAT] {
        let output = run_with_output_format(&fixture, output_format, &lines, CARGO_COMPILE_FAILURE_EXIT);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "compile error with failure-note should exit 2 in {output_format} mode: stdout={stdout} stderr={stderr}"
        );
        assert!(!stderr.contains("invalid finding domain values"), "failure-note must not abort rendering: {stderr}");
        assert!(stderr.contains("Status: integration-failure"), "{output_format} summary: {stderr}");
        assert!(stderr.contains("Findings: 1"), "only the E0425 error is a finding: {stderr}");
        assert_structured_compile_failure(output_format, &stdout, &[("E0425", ERROR_LEVEL)]);
    }
}

#[test]
fn internal_compiler_error_stays_structured_integration_failure() {
    let fixture = ConsumerFixture::new("rustc-ice", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_top_level_diagnostic("consumer", "error: internal compiler error", "unexpected panic"),
        cargo_top_level_diagnostic("consumer", "note", "we would appreciate a bug report"),
        cargo_build_finished(false),
    ];

    for output_format in [JSON_OUTPUT_FORMAT, SARIF_OUTPUT_FORMAT] {
        let output = run_with_output_format(&fixture, output_format, &lines, CARGO_COMPILE_FAILURE_EXIT);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(EXIT_CODE_INTEGRATION_FAILURE),
            "ICE should exit 2 in {output_format} mode: stdout={stdout} stderr={stderr}"
        );
        assert!(!stderr.contains("invalid finding domain values"), "ICE must not abort rendering: {stderr}");
        assert!(stderr.contains("Status: integration-failure"), "{output_format} summary: {stderr}");
        assert_structured_compile_failure(output_format, &stdout, &[("compiler_error", ERROR_LEVEL)]);
    }
}

fn assert_structured_compile_failure(output_format: &str, stdout: &str, expected: &[(&str, &str)]) {
    let observed: Vec<(String, String)> = match output_format {
        JSON_OUTPUT_FORMAT => stdout
            .lines()
            .map(|line| {
                let finding: serde_json::Value = serde_json::from_str(line).expect("JSON finding line");
                (
                    finding["lint"].as_str().expect("lint").to_owned(),
                    finding["severity"].as_str().expect("severity").to_owned(),
                )
            })
            .collect(),
        SARIF_OUTPUT_FORMAT => {
            let sarif: serde_json::Value = serde_json::from_str(stdout).expect("parse compile-failure SARIF");
            assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
            assert_eq!(sarif["runs"][0]["properties"]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);
            sarif["runs"][0]["results"]
                .as_array()
                .expect("SARIF results")
                .iter()
                .map(|result| {
                    (
                        result["ruleId"].as_str().expect("ruleId").to_owned(),
                        result["level"].as_str().expect("level").to_owned(),
                    )
                })
                .collect()
        }
        _ => unreachable!("structured output formats are exhaustively covered"),
    };
    let expected: Vec<(String, String)> =
        expected.iter().map(|(lint, level)| ((*lint).to_owned(), (*level).to_owned())).collect();
    assert_eq!(observed, expected, "{output_format} findings");
}

#[test]
fn terminated_child_artifact_records_terminated_classification() {
    let fixture = ConsumerFixture::new("terminated-artifact", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "terminated");
    let output = fixture.run_with_launcher_and_env(
        None,
        &[("TS_KILL_SELF", "1")],
        &[
            "--output-format",
            JSON_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "terminated cargo child should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    assert_eq!(status["cargo_process_exit"]["classification"], "terminated");
    assert!(
        status["cargo_process_exit"]["code"].is_null(),
        "terminated cargo child should store null code: {status}"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cargo check terminated without an exit code"),
        "terminated cargo child should preserve the root-cause error: {stderr}"
    );
}

#[test]
fn sarif_carries_invocation_metadata() {
    let fixture = ConsumerFixture::new("sarif-invocation", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let dir = artifact_dir(&fixture, "sarif-invocation");
    let lines = vec![
        cargo_compiler_message_with_level(
            "consumer",
            "no_unwrap",
            ERROR_LEVEL,
            "use of `.unwrap()`",
            "src/lib.rs",
            10,
            5,
            None,
        ),
        cargo_build_finished(true),
    ];
    let output = run_with_check_args(
        &fixture,
        &[
            "--output-format",
            SARIF_OUTPUT_FORMAT,
            "--artifact-dir",
            dir.to_str().expect("artifact dir utf8"),
        ],
        &lines,
        EXIT_CODE_SUCCESS,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_LINT_FAILURE),
        "lint-failure SARIF run should exit 1: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let status = read_json_artifact(&dir.join(STATUS_JSON_FILE));
    let sarif = read_json_artifact(&dir.join(RESULTS_SARIF_FILE));
    let invocation = &sarif["runs"][0]["invocations"][0];
    assert!(
        invocation["commandLine"].as_str().unwrap().contains("--output-format sarif"),
        "SARIF invocation should record the command line"
    );
    assert_eq!(invocation["exitCode"], output.status.code().expect("sarif invocation exit code"));
    assert_eq!(
        invocation["executionSuccessful"], true,
        "a complete scan with error-level findings is still a successful tool execution"
    );
    assert_eq!(
        sorted_object_keys(&sarif["runs"][0]["properties"]),
        vec![
            "autofixableFindings".to_owned(),
            "cargoProcessExitClassification".to_owned(),
            "cargoProcessExitCode".to_owned(),
            "errorFindings".to_owned(),
            "exitCode".to_owned(),
            "metadata".to_owned(),
            "status".to_owned(),
            "totalFindings".to_owned(),
            "warningFindings".to_owned(),
        ],
        "SARIF run properties should use the exact key set"
    );
    assert_eq!(sarif["runs"][0]["properties"]["status"], status["status"]);
    assert_eq!(sarif["runs"][0]["properties"]["exitCode"], output.status.code().expect("sarif property exit code"));
    assert_eq!(
        sarif["runs"][0]["properties"]["cargoProcessExitClassification"],
        status["cargo_process_exit"]["classification"]
    );
    assert_eq!(sarif["runs"][0]["properties"]["cargoProcessExitCode"], status["cargo_process_exit"]["code"]);
}

#[test]
fn finding_indices_are_unique_and_monotonic() {
    let fixture = ConsumerFixture::new("finding-index", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = run_with_output_format(&fixture, "json", &three_finding_json_lines(), 0);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let findings: Vec<serde_json::Value> =
        stdout.lines().map(|line| serde_json::from_str(line).expect("parse JSON finding")).collect();

    let indices: Vec<&str> = findings.iter().map(|f| f["index"].as_str().unwrap()).collect();
    assert_eq!(indices, vec!["F1", "F2", "F3"], "indices should be F1, F2, F3 in order");

    // Check uniqueness
    let mut unique = indices.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), indices.len(), "all indices must be unique");
}

#[test]
fn default_human_mode_preserves_diagnostics_on_stderr_with_summary() {
    let fixture = ConsumerFixture::new("default-human", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let json_lines = three_finding_json_lines();
    let stdout_file = write_json_stdout_file(&fixture, &json_lines);
    let output = fixture.run_with_launcher_and_env(
        None,
        &[("TS_STDOUT_FILE", stdout_file.to_str().unwrap())],
        &[], // no --output-format flag = human default
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(output.status.code(), Some(EXIT_CODE_SUCCESS), "warning-only findings should exit 0");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // (a) stderr has human-readable diagnostics
    assert!(
        stderr.contains("warning[no_unwrap]"),
        "human mode should show rendered diagnostics on stderr: {stderr}"
    );

    // (b) stderr has trailing summary
    assert!(stderr.contains("--- octet summary ---"), "human mode should append summary: {stderr}");

    // (c) no structured output on stdout
    assert!(stdout.is_empty(), "human mode should produce no stdout output: {stdout}");
}

#[test]
fn invalid_output_format_rejected() {
    let fixture = ConsumerFixture::new("invalid-format", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = fixture.run(
        &["--output-format", "xml"],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "invalid format should exit 2: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unsupported output format"), "should report unsupported format: {stderr}");
}

#[test]
fn missing_artifact_dir_value_is_rejected() {
    let fixture = ConsumerFixture::new("missing-artifact-dir", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = fixture.run(
        &["--artifact-dir"],
        EXIT_CODE_SUCCESS,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "missing artifact dir should exit 2: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("missing value after `--artifact-dir`"),
        "missing artifact dir diagnostic should mention the flag: {stderr}"
    );
}

#[test]
fn compilation_error_during_json_output_produces_valid_json() {
    let fixture = ConsumerFixture::new("error-json", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(false),
    ];
    let output = run_with_output_format(&fixture, JSON_OUTPUT_FORMAT, &lines, EXIT_CODE_LINT_FAILURE);

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "error path should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        assert!(
            serde_json::from_str::<serde_json::Value>(line).is_ok(),
            "stdout line is not valid JSON during error path: {line}"
        );
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--- octet summary ---"), "summary should print even during error: {stderr}");
    assert!(
        stderr.contains("Status: integration-failure"),
        "summary should report integration-failure on compile error: {stderr}"
    );
}

#[test]
fn compilation_error_during_sarif_output_produces_valid_sarif() {
    let fixture = ConsumerFixture::new("error-sarif", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let lines = vec![
        cargo_compiler_message("consumer", "no_unwrap", "use of `.unwrap()`", "src/lib.rs", 10, 5, None),
        cargo_build_finished(false),
    ];
    let output = run_with_output_format(&fixture, SARIF_OUTPUT_FORMAT, &lines, EXIT_CODE_LINT_FAILURE);

    assert_eq!(
        output.status.code(),
        Some(EXIT_CODE_INTEGRATION_FAILURE),
        "error path should exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let sarif: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("SARIF must be valid JSON even on error path: {error}\nstdout: {stdout}"));
    assert_eq!(sarif["version"], "2.1.0", "SARIF version must be present on error path");
    assert!(sarif["runs"][0]["results"].as_array().is_some(), "SARIF results must be present on error path");
    assert_eq!(sarif["runs"][0]["properties"]["status"], STATUS_INTEGRATION_FAILURE);
    assert_eq!(sarif["runs"][0]["invocations"][0]["exitCode"], EXIT_CODE_INTEGRATION_FAILURE);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--- octet summary ---"), "summary should print even during error: {stderr}");
    assert!(
        stderr.contains("Status: integration-failure"),
        "summary should report integration-failure on compile error: {stderr}"
    );
}

#[test]
fn conflicting_message_format_in_passthrough_args_rejected() {
    let fixture = ConsumerFixture::new("msg-format-conflict", &metadata(r#"["-p", "consumer"]"#, r#"["--lib"]"#));
    let output = fixture.run(
        &["--", "--message-format=short"],
        0,
        false,
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu"),
        Some(fixture.driver_path.as_path()),
        Some(fixture.lint_lib_path.as_path()),
        None,
    );

    assert_eq!(
        output.status.code(),
        Some(2),
        "conflicting --message-format should exit 2: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--message-format"), "should mention --message-format in error: {stderr}");
}

mod implementation_bound_effect_closure_tests {
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use std::process::Command;

    use crate::read_json_artifact;
    use crate::support::consumer_fixture::TempDir;
    use crate::support::consumer_fixture::bash_path;
    use crate::support::consumer_fixture::built_cargo_octet_bin;
    use crate::support::consumer_fixture::write_executable;
    use crate::support::consumer_fixture::write_file;

    struct MultiCrateFixture {
        _tmp: TempDir,
        ws_root: PathBuf,
        ext_root: PathBuf,
        trans_root: PathBuf,
        fakebin: PathBuf,
        driver: PathBuf,
        lint_lib: PathBuf,
        target_dir: PathBuf,
        xdg_cache: PathBuf,
    }

    fn write_multicrate_sources(ws_root: &Path, ext_root: &Path, trans_root: &Path) {
        write_file(
            &trans_root.join("Cargo.toml"),
            "[package]\nname = \"trans_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_file(&trans_root.join("src/lib.rs"), "pub fn leaf() -> u32 { 1 }\n");
        write_file(
            &ext_root.join("Cargo.toml"),
            "[package]\nname = \"ext_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_file(&ext_root.join("src/lib.rs"), "pub fn pure_fn() -> u32 { 7 }\n");
        write_file(
            &ws_root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"app\", \"ws_dep\"]\nresolver = \"2\"\n\n[workspace.metadata.octet]\ndefault_scope = [\"-p\", \"app\"]\ncargo_check_args = [\"--lib\"]\n",
        );
        write_file(
            &ws_root.join("app/Cargo.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nws_dep = { path = \"../ws_dep\" }\next_dep = { path = \"../../ext_dep\" }\n",
        );
        write_file(
            &ws_root.join("app/src/lib.rs"),
            "pub fn run() -> u32 {\n    let a = ws_dep::pure_fn();\n    let b = ext_dep::pure_fn();\n    if a > b { a } else { b }\n}\n",
        );
        write_file(
            &ws_root.join("ws_dep/Cargo.toml"),
            "[package]\nname = \"ws_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nextra = []\n\n[dependencies]\ntrans_dep = { path = \"../../trans_dep\" }\n",
        );
        write_file(&ws_root.join("ws_dep/src/data.txt"), "rev1\n");
        write_file(
            &ws_root.join("ws_dep/src/lib.rs"),
            "pub const DATA: &str = include_str!(\"data.txt\");\npub fn pure_fn() -> u32 { trans_dep::leaf() }\n",
        );
        write_file(&ws_root.join("dylint.toml"), "[octet]\ncore_source_scopes = [\"app/src\"]\n");
    }

    fn setup_multicrate(label: &str, base_dir: Option<&Path>) -> MultiCrateFixture {
        let bash = bash_path().expect("find bash");
        let tmp = TempDir::new(label);
        let root = base_dir.unwrap_or_else(|| tmp.path());
        let ws_root = root.join("ws");
        let ext_root = root.join("ext_dep");
        let trans_root = root.join("trans_dep");
        let fakebin = tmp.path().join("fakebin");
        let driver = tmp.path().join("bin/dylint-driver");
        let lint_lib = tmp.path().join("lib/liboctet.so");
        let target_dir = tmp.path().join("target");
        let xdg_cache = tmp.path().join("xdg-cache");

        write_multicrate_sources(&ws_root, &ext_root, &trans_root);
        let real_cargo = std::env::var_os("CARGO").expect("CARGO env var");
        let lock_status = Command::new(&real_cargo)
            .args(["generate-lockfile", "--offline"])
            .current_dir(&ws_root)
            .status()
            .expect("generate Cargo.lock");
        assert!(lock_status.success(), "cargo generate-lockfile failed");

        let cargo_script = format!(
            "#!{}\nset -euo pipefail\ncase \"${{1:-}}\" in\n  metadata) exec \"${{TS_REAL_CARGO:?}}\" \"$@\" --offline ;;\n  check) printf '{{\"reason\":\"build-finished\",\"success\":true}}\\n'; exit 0 ;;\n  *) echo \"unexpected cargo command: $*\" >&2; exit 97 ;;\nesac\n",
            bash.display()
        );
        write_executable(&fakebin.join("cargo"), &cargo_script);
        write_executable(&driver, &format!("#!{}\necho fake dylint\n", bash.display()));
        write_file(&lint_lib, "fake lint lib");

        MultiCrateFixture {
            _tmp: tmp,
            ws_root,
            ext_root,
            trans_root,
            fakebin,
            driver,
            lint_lib,
            target_dir,
            xdg_cache,
        }
    }

    fn run_octet(fixture: &MultiCrateFixture, args: &[&str]) -> std::process::Output {
        let bin = built_cargo_octet_bin().expect("built cargo-octet");
        let path = format!("{}:{}", fixture.fakebin.display(), std::env::var("PATH").expect("PATH"));
        let mut cmd = Command::new(bin);
        cmd.args(args)
            .current_dir(&fixture.ws_root)
            .env("PATH", path)
            .env("TS_REAL_CARGO", std::env::var_os("CARGO").expect("CARGO"))
            .env("CARGO_TARGET_DIR", &fixture.target_dir)
            .env("XDG_CACHE_HOME", &fixture.xdg_cache)
            .env("TIGERSTYLE_TOOLCHAIN", "nightly-2026-03-21-x86_64-unknown-linux-gnu")
            .env("TIGERSTYLE_DRIVER_PATH", &fixture.driver)
            .env("TIGERSTYLE_LINT_LIB", &fixture.lint_lib);
        for name in [
            "OCTET_TOOLCHAIN",
            "OCTET_DRIVER_PATH",
            "OCTET_LINT_LIB",
            "OCTET_DYLINT_REV",
        ] {
            cmd.env_remove(name);
        }
        cmd.output().expect("execute cargo-octet")
    }

    fn observe_baseline(fixture: &MultiCrateFixture) -> PathBuf {
        let dir = fixture.ws_root.join("artifacts/observe");
        let out = run_octet(fixture, &[
            "check",
            "--function-addresses",
            "observe",
            "--function-address-path",
            "app/src",
            "--artifact-dir",
            dir.to_str().expect("dir utf8"),
        ]);
        assert!(out.status.success(), "observe failed: {}", String::from_utf8_lossy(&out.stderr));
        dir.join("function-addresses.json")
    }

    fn build_v2_policy(baseline: &Path, receipt: &serde_json::Value, graph: &serde_json::Value) -> serde_json::Value {
        let envelopes = graph["provider_envelopes"].as_array().expect("provider_envelopes");
        let find_env = |name: &str| {
            envelopes
                .iter()
                .find(|env| env["provider"]["name"] == name)
                .unwrap_or_else(|| panic!("missing envelope for `{name}`"))
        };
        let ws_env = find_env("ws_dep");
        let ext_env = find_env("ext_dep");
        let build_ctx = graph["build_context_blake3"].as_str().expect("build_context_blake3");

        let mut summaries = Vec::new();
        for call in receipt["nodes"][0]["calls"].as_array().expect("calls") {
            let shape = call["shape"].as_str().expect("shape");
            let env = if shape.contains("ws_dep") {
                ws_env
            } else if shape.contains("ext_dep") {
                ext_env
            } else {
                continue;
            };
            let closure = env["implementation_closure_blake3"].as_str().expect("closure_blake3");
            let mut summary = serde_json::json!({
                "call_site_id": call["call_site_id"],
                "review_label": format!("reviewed {shape}"),
                "callee": shape.trim_start_matches("call:"),
                "provider": env["provider"],
                "effects": [],
                "evidence": {
                    "kind": "reviewed-implementation-summary-v1",
                    "locator": format!("envelope#{}", env["provider"]["name"].as_str().expect("name")),
                    "blake3": closure,
                },
                "implementation_binding": {
                    "profile": "implementation-bound-v1",
                    "package_envelope_blake3": env["package_envelope_blake3"],
                    "closure_blake3": closure,
                    "build_context_blake3": build_ctx,
                    "justification": "reviewed-assumption",
                }
            });
            if let Some(gen_inputs) = env.get("generated_inputs").and_then(|v| v.as_array())
                && !gen_inputs.is_empty()
            {
                summary["implementation_binding"]["generated_inputs"] = serde_json::Value::Array(gen_inputs.clone());
            }
            summaries.push(summary);
        }
        summaries.sort_by(|a, b| a["call_site_id"].as_str().cmp(&b["call_site_id"].as_str()));

        serde_json::json!({
            "schema_version": "octet-effect-closure-workspace-policy/v2",
            "profile_id": "deterministic-core",
            "binding_profile": "implementation-bound-v1",
            "function_address_baseline": baseline.file_name().and_then(|name| name.to_str()).expect("baseline filename"),
            "module_roles": [{ "path": "app/src/lib.rs", "role": "core" }],
            "call_summaries": summaries,
            "non_claims": ["reviewed dependency summaries are assumptions, not semantic proofs"],
        })
    }

    fn run_admit_target(
        fixture: &MultiCrateFixture,
        dir_rel: &str,
        extra_cargo_args: &[&str],
    ) -> (std::process::Output, PathBuf) {
        let dir = fixture.ws_root.join(dir_rel);
        let dir_str = dir.to_str().expect("dir utf8").to_owned();
        let mut args = vec![
            "admit",
            "--profile",
            "deterministic-core",
            "--closure",
            "--artifact-dir",
            &dir_str,
            "--",
        ];
        args.extend_from_slice(extra_cargo_args);
        let out = run_octet(fixture, &args);
        (out, dir)
    }

    fn seed_v2_policy(fixture: &MultiCrateFixture, baseline_copy: &Path) -> (serde_json::Value, serde_json::Value) {
        let seed_policy = serde_json::json!({
            "schema_version": "octet-effect-closure-workspace-policy/v2",
            "profile_id": "deterministic-core",
            "binding_profile": "implementation-bound-v1",
            "function_address_baseline": "function-addresses.json",
            "module_roles": [{ "path": "app/src/lib.rs", "role": "core" }],
            "call_summaries": [],
            "non_claims": ["seed policy"],
        });
        fs::write(
            fixture.ws_root.join("octet-effect-closure.json"),
            serde_json::to_vec_pretty(&seed_policy).expect("seed json"),
        )
        .expect("write seed policy");

        let (seed_out, seed_dir) =
            run_admit_target(fixture, "artifacts/seed", &["--target", "x86_64-unknown-linux-gnu"]);
        assert!(!seed_out.status.success(), "seed admit without summaries must deny");
        let seed_receipt = read_json_artifact(&seed_dir.join("effect-closure.json"));
        let seed_graph = read_json_artifact(&seed_dir.join("dependency-graph.json"));
        assert_eq!(seed_graph["schema_version"], "octet-effect-closure-dependency-graph/v2");
        let v2_policy = build_v2_policy(baseline_copy, &seed_receipt, &seed_graph);
        (v2_policy, seed_graph)
    }

    fn assert_diagnostic_code(receipt: &serde_json::Value, code: &str) {
        assert!(
            receipt["diagnostics"].as_array().expect("diagnostics").iter().any(|d| d["code"] == code),
            "expected diagnostic `{code}` in {receipt}"
        );
    }

    fn assert_relocated_matches(baseline_copy: &Path, v2_bytes: &[u8], seed_graph: &serde_json::Value) {
        let relocated_parent = TempDir::new("impl-bound-relocated");
        let relocated = setup_multicrate("impl-bound-reloc-inner", Some(relocated_parent.path()));
        fs::copy(baseline_copy, relocated.ws_root.join("function-addresses.json")).expect("copy baseline");
        fs::write(relocated.ws_root.join("octet-effect-closure.json"), v2_bytes).expect("write v2 policy");
        let (reloc_out, reloc_dir) =
            run_admit_target(&relocated, "artifacts/admit-reloc", &["--target", "x86_64-unknown-linux-gnu"]);
        assert!(reloc_out.status.success(), "relocated admit failed: {}", String::from_utf8_lossy(&reloc_out.stderr));
        let reloc_graph = read_json_artifact(&reloc_dir.join("dependency-graph.json"));
        assert_eq!(reloc_graph["provider_envelopes"], seed_graph["provider_envelopes"]);
    }

    fn assert_source_and_build_mutations_deny(fixture: &MultiCrateFixture) {
        let lock_before = fs::read(fixture.ws_root.join("Cargo.lock")).expect("read Cargo.lock");
        write_file(
            &fixture.ext_root.join("src/lib.rs"),
            "pub fn pure_fn() -> u32 { let _ = std::fs::read(\"x\"); 7 }\n",
        );
        let (stale_ext_out, stale_ext_dir) =
            run_admit_target(fixture, "artifacts/stale-ext", &["--target", "x86_64-unknown-linux-gnu"]);
        assert!(!stale_ext_out.status.success(), "mutated external dep must deny");
        assert_eq!(fs::read(fixture.ws_root.join("Cargo.lock")).expect("lock"), lock_before);
        assert_diagnostic_code(
            &read_json_artifact(&stale_ext_dir.join("effect-closure.json")),
            "summary_implementation_stale",
        );
        write_file(&fixture.ext_root.join("src/lib.rs"), "pub fn pure_fn() -> u32 { 7 }\n");

        write_file(&fixture.trans_root.join("src/lib.rs"), "pub fn leaf() -> u32 { 99 }\n");
        let (stale_trans_out, stale_trans_dir) =
            run_admit_target(fixture, "artifacts/stale-trans", &["--target", "x86_64-unknown-linux-gnu"]);
        assert!(!stale_trans_out.status.success());
        assert_diagnostic_code(
            &read_json_artifact(&stale_trans_dir.join("effect-closure.json")),
            "summary_implementation_stale",
        );
        write_file(&fixture.trans_root.join("src/lib.rs"), "pub fn leaf() -> u32 { 1 }\n");

        write_file(&fixture.ws_root.join("ws_dep/src/data.txt"), "rev2\n");
        let (_, stale_inc_dir) =
            run_admit_target(fixture, "artifacts/stale-inc", &["--target", "x86_64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&stale_inc_dir.join("effect-closure.json")),
            "summary_implementation_stale",
        );
        write_file(&fixture.ws_root.join("ws_dep/src/data.txt"), "rev1\n");

        let (_, target_dir) =
            run_admit_target(fixture, "artifacts/wrong-target", &["--target", "aarch64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&target_dir.join("effect-closure.json")),
            "dependency_provider_mismatch",
        );

        let (_, feat_dir) = run_admit_target(fixture, "artifacts/feat-change", &[
            "--target",
            "x86_64-unknown-linux-gnu",
            "--features",
            "ws_dep/extra",
        ]);
        assert_eq!(read_json_artifact(&feat_dir.join("effect-closure.json"))["status"], "denied");
    }

    fn assert_distinct_policy_and_envelope_failures(
        fixture: &MultiCrateFixture,
        v2_policy: &serde_json::Value,
        v2_bytes: &[u8],
    ) {
        let mut legacy_v1 = v2_policy.clone();
        legacy_v1["schema_version"] = serde_json::json!("octet-effect-closure-workspace-policy/v1");
        legacy_v1.as_object_mut().expect("obj").remove("binding_profile");
        for sum in legacy_v1["call_summaries"].as_array_mut().expect("summaries") {
            sum.as_object_mut().expect("sum").remove("implementation_binding");
            sum["evidence"]["kind"] = serde_json::json!("cargo-lock-review-v1");
        }
        fs::write(
            fixture.ws_root.join("octet-effect-closure.json"),
            serde_json::to_vec_pretty(&legacy_v1).expect("v1 json"),
        )
        .expect("write v1");
        let (_, v1_dir) = run_admit_target(fixture, "artifacts/legacy-v1", &["--target", "x86_64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&v1_dir.join("effect-closure.json")),
            "legacy_lockfile_summary_unsupported",
        );

        let mut edited_digest = v2_policy.clone();
        edited_digest["call_summaries"][0]["evidence"]["blake3"] =
            serde_json::json!("b3:0000000000000000000000000000000000000000000000000000000000000000");
        fs::write(
            fixture.ws_root.join("octet-effect-closure.json"),
            serde_json::to_vec_pretty(&edited_digest).expect("edited json"),
        )
        .expect("write edited digest");
        let (_, digest_dir) =
            run_admit_target(fixture, "artifacts/edited-digest", &["--target", "x86_64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&digest_dir.join("effect-closure.json")),
            "summary_evidence_digest_mismatch",
        );

        fs::write(fixture.ws_root.join("octet-effect-closure.json"), v2_bytes).expect("restore v2");
        std::os::unix::fs::symlink(fixture.ext_root.join("src/lib.rs"), fixture.ext_root.join("src/link.rs"))
            .expect("symlink in ext_dep");
        let (_, sym_dir) =
            run_admit_target(fixture, "artifacts/symlink-dep", &["--target", "x86_64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&sym_dir.join("effect-closure.json")),
            "dependency_envelope_incomplete",
        );
        fs::remove_file(fixture.ext_root.join("src/link.rs")).expect("remove symlink");

        write_file(&fixture.ext_root.join("build.rs"), "fn main() {}\n");
        let (_, bld_dir) =
            run_admit_target(fixture, "artifacts/build-rs-dep", &["--target", "x86_64-unknown-linux-gnu"]);
        assert_diagnostic_code(
            &read_json_artifact(&bld_dir.join("effect-closure.json")),
            "dependency_unsupported_generated_input",
        );
    }

    #[test]
    fn implementation_bound_workspace_and_path_deps_enforce_freshness_relocation_and_distinct_failures() {
        let fixture = setup_multicrate("impl-bound-e2e", None);
        let baseline = observe_baseline(&fixture);
        let baseline_copy = fixture.ws_root.join("function-addresses.json");
        fs::copy(&baseline, &baseline_copy).expect("copy baseline");
        let (v2_policy, seed_graph) = seed_v2_policy(&fixture, &baseline_copy);
        let v2_bytes = serde_json::to_vec_pretty(&v2_policy).expect("v2 policy json");
        fs::write(fixture.ws_root.join("octet-effect-closure.json"), &v2_bytes).expect("write v2 policy");

        let (admit_out, admit_dir) =
            run_admit_target(&fixture, "artifacts/admit-ok", &["--target", "x86_64-unknown-linux-gnu"]);
        assert!(
            admit_out.status.success(),
            "fresh admit should pass: stdout={} stderr={}",
            String::from_utf8_lossy(&admit_out.stdout),
            String::from_utf8_lossy(&admit_out.stderr)
        );
        let ok_receipt = read_json_artifact(&admit_dir.join("effect-closure.json"));
        assert_eq!(ok_receipt["schema_version"], "octet-effect-closure-receipt/v3");
        assert_eq!(ok_receipt["binding_profile"], "implementation-bound-v1");
        assert_eq!(ok_receipt["justification_summary"]["reviewed_assumptions"], 2);
        assert_eq!(ok_receipt["justification_summary"]["formal_proof_promoted"], false);

        let verify_out = run_octet(&fixture, &[
            "admit",
            "verify",
            "--artifact-dir",
            admit_dir.to_str().expect("admit dir"),
            "--output-format",
            "json",
        ]);
        assert!(verify_out.status.success(), "admit verify failed: {}", String::from_utf8_lossy(&verify_out.stderr));

        assert_relocated_matches(&baseline_copy, &v2_bytes, &seed_graph);
        assert_source_and_build_mutations_deny(&fixture);
        assert_distinct_policy_and_envelope_failures(&fixture, &v2_policy, &v2_bytes);
    }

    fn write_requirements_contract_and_index(
        fixture: &MultiCrateFixture,
        ws_env: &serde_json::Value,
    ) -> (PathBuf, PathBuf) {
        let app_bytes = fs::read(fixture.ws_root.join("app/src/lib.rs")).expect("read app");
        let app_hash = blake3::hash(&app_bytes).to_hex().to_string();
        let spec_bytes = b"effect closure requirement spec\n";
        write_file(&fixture.ws_root.join("spec.md"), "effect closure requirement spec\n");
        let spec_hash = blake3::hash(spec_bytes).to_hex().to_string();
        let contract = serde_json::json!({
            "schema_version": "octet-requirement-contract/v1",
            "contract_id": "test.impl-bound",
            "reviewed_specification": { "path": "spec.md", "blake3": spec_hash },
            "clauses": [{
                "clause_id": "clause.ws_dep",
                "statement": "ws_dep implementation matches reviewed summary",
                "required": true,
                "disposition": "accepted_assumption",
                "checked_scope": ["ws_dep"],
                "expected_evidence_tier": "policy_check",
                "allowed_evidence_ids": ["ws_dep.summary"],
                "assumption_id": "assumption.ws_dep",
                "required_bindings": { "binding_profile": "implementation-bound-v1", "evidence_tier": "policy_check" },
                "source_bindings": [{ "locator": "app/src/lib.rs", "blake3": app_hash }],
                "dependency_bindings": [{
                    "provider_name": "ws_dep",
                    "manifest_path": "ws_dep/Cargo.toml",
                    "package_envelope_blake3": ws_env["package_envelope_blake3"],
                    "binding_profile": "implementation-bound-v1",
                    "transitive_manifest_paths": ["../trans_dep/Cargo.toml"],
                    "closure_blake3": ws_env["implementation_closure_blake3"],
                    "dependency_graph_path": "artifacts/seed/dependency-graph.json"
                }]
            }],
            "assumptions": [{
                "assumption_id": "assumption.ws_dep",
                "statement": "ws_dep reviewed",
                "identity": "ws_dep:v1",
                "trusted_boundary_identity": "ws_dep-boundary",
                "affected_clause_ids": ["clause.ws_dep"],
                "required_empirical_evidence": ["ws_dep.summary"]
            }],
            "non_claims": ["bounded"]
        });
        let index = serde_json::json!({
            "schema_version": "octet-evidence-codebase-index/v1",
            "normalization_version": "v1",
            "index_hash": "idx-hash",
            "boundary": "identity and linkage only",
            "source_artifact_count": 1,
            "record_count": 1,
            "records": [{
                "record_id": "rec-1",
                "artifact_family": "octet-effect-closure-receipt",
                "stable_id": "ws_dep.summary",
                "artifact_locator": "effect-closure.json",
                "artifact_blake3": "hash",
                "evidence_tier": "policy_check",
                "source_ids": [],
                "requirement_ids": ["clause.ws_dep"],
                "lint_ids": [],
                "policy_ids": [],
                "fingerprints": [],
                "artifact_hashes": [],
                "provenance_source_ids": [],
                "replay_commands": [],
                "parent_links": [],
                "caveats": [],
                "summary": "admitted"
            }],
            "issues": []
        });
        let contract_path = fixture.ws_root.join("req-contract.json");
        let index_path = fixture.ws_root.join("req-index.json");
        fs::write(&contract_path, serde_json::to_vec_pretty(&contract).expect("contract json"))
            .expect("write contract");
        fs::write(&index_path, serde_json::to_vec_pretty(&index).expect("index json")).expect("write index");
        (contract_path, index_path)
    }

    #[test]
    fn requirements_freshness_cli_checks_live_source_root_and_dependency_envelopes() {
        let fixture = setup_multicrate("req-freshness-e2e", None);
        let baseline = observe_baseline(&fixture);
        let baseline_copy = fixture.ws_root.join("function-addresses.json");
        fs::copy(&baseline, &baseline_copy).expect("copy baseline");
        let (_, seed_graph) = seed_v2_policy(&fixture, &baseline_copy);
        let ws_env = seed_graph["provider_envelopes"]
            .as_array()
            .expect("envelopes")
            .iter()
            .find(|env| env["provider"]["name"] == "ws_dep")
            .expect("ws_dep envelope");
        let (contract_path, index_path) = write_requirements_contract_and_index(&fixture, ws_env);

        let fresh_out = run_octet(&fixture, &[
            "requirements",
            "freshness",
            "--contract",
            contract_path.to_str().expect("contract"),
            "--index",
            index_path.to_str().expect("index"),
            "--source-root",
            fixture.ws_root.to_str().expect("ws_root"),
            "--output-format",
            "json",
        ]);
        assert!(fresh_out.status.success(), "freshness should pass: {}", String::from_utf8_lossy(&fresh_out.stderr));
        let fresh_json: serde_json::Value = serde_json::from_slice(&fresh_out.stdout).expect("fresh json");
        assert_eq!(fresh_json["aggregate_result"], "current");

        write_file(&fixture.trans_root.join("src/lib.rs"), "pub fn leaf() -> u32 { 99 }\n");
        let trans_stale_out = run_octet(&fixture, &[
            "requirements",
            "freshness",
            "--contract",
            contract_path.to_str().expect("contract"),
            "--index",
            index_path.to_str().expect("index"),
            "--source-root",
            fixture.ws_root.to_str().expect("ws_root"),
            "--output-format",
            "json",
        ]);
        assert!(!trans_stale_out.status.success());
        let trans_stale_json: serde_json::Value =
            serde_json::from_slice(&trans_stale_out.stdout).expect("trans stale json");
        assert_eq!(trans_stale_json["clauses"][0]["status"], "stale_binding");
        write_file(&fixture.trans_root.join("src/lib.rs"), "pub fn leaf() -> u32 { 1 }\n");

        write_file(
            &fixture.ws_root.join("ws_dep/src/lib.rs"),
            "pub const DATA: &str = include_str!(\"data.txt\");\npub fn pure_fn() -> u32 { 42 }\n",
        );
        let stale_out = run_octet(&fixture, &[
            "requirements",
            "freshness",
            "--contract",
            contract_path.to_str().expect("contract"),
            "--index",
            index_path.to_str().expect("index"),
            "--source-root",
            fixture.ws_root.to_str().expect("ws_root"),
            "--output-format",
            "json",
        ]);
        assert!(!stale_out.status.success());
        let stale_json: serde_json::Value = serde_json::from_slice(&stale_out.stdout).expect("stale json");
        assert_eq!(stale_json["clauses"][0]["status"], "stale_binding");

        std::os::unix::fs::symlink(fixture.trans_root.join("src/lib.rs"), fixture.trans_root.join("src/link.rs"))
            .expect("symlink trans_dep");
        let inc_out = run_octet(&fixture, &[
            "requirements",
            "freshness",
            "--contract",
            contract_path.to_str().expect("contract"),
            "--index",
            index_path.to_str().expect("index"),
            "--source-root",
            fixture.ws_root.to_str().expect("ws_root"),
            "--output-format",
            "json",
        ]);
        assert!(!inc_out.status.success());
        let inc_json: serde_json::Value = serde_json::from_slice(&inc_out.stdout).expect("inc json");
        assert_eq!(inc_json["clauses"][0]["status"], "incomplete");
    }
}
