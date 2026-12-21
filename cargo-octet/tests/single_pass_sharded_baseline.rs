#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Output;

use tempfile::TempDir;

fn cargo_octet_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-octet"))
}

struct WorkspaceFixture {
    _temp: TempDir,
    root: PathBuf,
    driver_path: PathBuf,
    lint_lib_path: PathBuf,
    log_path: PathBuf,
    toolchain: String,
}

impl WorkspaceFixture {
    fn new() -> Self {
        let temp = TempDir::new().expect("create workspace fixture");
        let root = temp.path().join("workspace");
        fs::create_dir_all(root.join("crates/alpha/src")).expect("create alpha src");
        fs::create_dir_all(root.join("crates/beta/src")).expect("create beta src");
        fs::create_dir_all(root.join("src")).expect("create root src");

        fs::write(
            root.join("Cargo.toml"),
            r#"[workspace]
resolver = "2"
members = ["crates/alpha", "crates/beta"]

[workspace.metadata.octet]
default_scope = ["--workspace"]
cargo_check_args = ["--lib", "--offline"]

[package]
name = "root_pkg"
version = "0.1.0"
edition = "2021"
"#,
        )
        .expect("write workspace Cargo.toml");

        fs::write(
            root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write alpha Cargo.toml");
        fs::write(
            root.join("crates/beta/Cargo.toml"),
            "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write beta Cargo.toml");

        fs::write(root.join("crates/alpha/src/lib.rs"), "pub fn alpha() -> u32 { 1 }\n// line 2\n")
            .expect("write alpha lib.rs");
        fs::write(root.join("crates/beta/src/lib.rs"), "pub fn beta() -> u32 { 2 }\n// line 2\n")
            .expect("write beta lib.rs");
        fs::write(root.join("src/lib.rs"), "pub fn root_fn() -> u32 { 3 }\n").expect("write root lib.rs");

        // Strict deny config (like Mneme's dylint.toml).
        fs::write(
            root.join("dylint.toml"),
            r#"[octet]
core_source_scopes = ["crates/alpha/src"]
disabled_lints = ["magic_number"]

[octet.lint_levels]
no_panic = "deny"
no_unwrap = "warn"
"#,
        )
        .expect("write dylint.toml");

        // Full-catalog warn config (like Mneme's dylint-all.toml).
        fs::write(
            root.join("dylint-all.toml"),
            r#"[octet]
core_source_scopes = ["crates/alpha/src"]

[octet.lint_levels]
no_panic = "warn"
no_unwrap = "warn"
magic_number = "warn"
"#,
        )
        .expect("write dylint-all.toml");

        let lint_lib_path = temp.path().join("liboctet@test.so");
        fs::write(&lint_lib_path, b"mock-lint-lib").expect("write mock lint lib");

        let log_path = temp.path().join("driver-dylint-toml.log");
        let driver_path = temp.path().join("mock-dylint-driver.sh");
        let script = r#"#!/usr/bin/env bash
set -euo pipefail

crate=""
is_json=0
prev=""
for arg in "$@"; do
  if [ "$prev" = "--crate-name" ]; then
    crate="$arg"
  fi
  case "$arg" in
    --error-format=json*|json) is_json=1 ;;
  esac
  prev="$arg"
done

if [ -n "${MOCK_DYLINT_LOG:-}" ] && [ -n "$crate" ] && [ "$crate" != "___" ]; then
  if [ "${DYLINT_TOML+x}" = "x" ]; then
    printf 'SET:%s\n---END---\n' "$DYLINT_TOML" > "$MOCK_DYLINT_LOG"
  else
    printf 'UNSET\n' > "$MOCK_DYLINT_LOG"
  fi
fi

mode="${MOCK_EMIT_MODE:-warn-only}"
if [ "$is_json" -eq 1 ]; then
  case "$crate" in
    alpha)
      printf '%s\n' '{"$message_type":"diagnostic","message":"use of `.unwrap()`","code":{"code":"no_unwrap","explanation":null},"level":"warning","spans":[{"file_name":"crates/alpha/src/lib.rs","byte_start":0,"byte_end":1,"line_start":1,"line_end":1,"column_start":1,"column_end":2,"is_primary":true,"text":[{"text":"pub fn alpha() -> u32 { 1 }","highlight_start":1,"highlight_end":2}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning: use of `.unwrap()`\n"}' >&2
      if [ "$mode" = "with-deny" ]; then
        printf '%s\n' '{"$message_type":"diagnostic","message":"explicit panic call","code":{"code":"no_panic","explanation":null},"level":"warning","spans":[{"file_name":"crates/alpha/src/lib.rs","byte_start":0,"byte_end":1,"line_start":2,"line_end":2,"column_start":1,"column_end":2,"is_primary":true,"text":[{"text":"// line 2","highlight_start":1,"highlight_end":2}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning: explicit panic call\n"}' >&2
      fi
      ;;
    beta)
      printf '%s\n' '{"$message_type":"diagnostic","message":"magic number literal","code":{"code":"magic_number","explanation":null},"level":"warning","spans":[{"file_name":"crates/beta/src/lib.rs","byte_start":0,"byte_end":1,"line_start":1,"line_end":1,"column_start":1,"column_end":2,"is_primary":true,"text":[{"text":"pub fn beta() -> u32 { 2 }","highlight_start":1,"highlight_end":2}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning: magic number literal\n"}' >&2
      if [ "$mode" = "with-new-warn" ]; then
        printf '%s\n' '{"$message_type":"diagnostic","message":"new magic number literal","code":{"code":"magic_number","explanation":null},"level":"warning","spans":[{"file_name":"crates/beta/src/lib.rs","byte_start":0,"byte_end":1,"line_start":2,"line_end":2,"column_start":1,"column_end":2,"is_primary":true,"text":[{"text":"// line 2","highlight_start":1,"highlight_end":2}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning: new magic number literal\n"}' >&2
      fi
      ;;
    root_pkg)
      printf '%s\n' '{"$message_type":"diagnostic","message":"use of `.unwrap()`","code":{"code":"no_unwrap","explanation":null},"level":"warning","spans":[{"file_name":"src/lib.rs","byte_start":0,"byte_end":1,"line_start":1,"line_end":1,"column_start":1,"column_end":2,"is_primary":true,"text":[{"text":"pub fn root_fn() -> u32 { 3 }","highlight_start":1,"highlight_end":2}],"label":null,"suggested_replacement":null,"suggestion_applicability":null,"expansion":null}],"children":[],"rendered":"warning: use of `.unwrap()`\n"}' >&2
      ;;
  esac
fi

exec "$@"
"#;
        fs::write(&driver_path, script).expect("write mock driver");
        let mut perms = fs::metadata(&driver_path).expect("stat mock driver").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&driver_path, perms).expect("chmod mock driver");

        let toolchain = std::env::var("RUSTUP_TOOLCHAIN").unwrap_or_else(|_| "stable".to_owned());
        Self {
            _temp: temp,
            root,
            driver_path,
            lint_lib_path,
            log_path,
            toolchain,
        }
    }

    fn run_check(&self, args: &[&str], emit_mode: &str, ambient_dylint_toml: Option<&str>) -> Output {
        let target_dir = TempDir::new().expect("target dir");
        let _ = fs::remove_file(&self.log_path);
        let mut cmd = Command::new(cargo_octet_bin());
        cmd.arg("octet")
            .arg("check")
            .args(args)
            .current_dir(&self.root)
            .env("CARGO_TARGET_DIR", target_dir.path())
            .env("OCTET_DRIVER_PATH", &self.driver_path)
            .env("OCTET_LINT_LIB", &self.lint_lib_path)
            .env("OCTET_TOOLCHAIN", &self.toolchain)
            .env("TIGERSTYLE_SKIP_LOCKFILE_CHECK", "1")
            .env("MOCK_DYLINT_LOG", &self.log_path)
            .env("MOCK_EMIT_MODE", emit_mode)
            .env_remove("DYLINT_TOML");
        if let Some(value) = ambient_dylint_toml {
            cmd.env("DYLINT_TOML", value);
        }
        cmd.output().expect("run cargo octet check")
    }
}

fn read_status_json(artifact_dir: &Path) -> serde_json::Value {
    let text = fs::read_to_string(artifact_dir.join("status.json")).expect("read status.json");
    serde_json::from_str(&text).expect("parse status.json")
}

#[test]
fn config_flag_passes_dylint_toml_to_child_rejects_ambient_env_and_missing_file() {
    let fx = WorkspaceFixture::new();

    // 1. Ambient DYLINT_TOML is still rejected fail-closed even when --config is passed.
    let ambient = fx.run_check(&["--config", "dylint-all.toml"], "warn-only", Some("[octet]\n"));
    assert_eq!(ambient.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&ambient.stderr);
    assert!(stderr.contains("`DYLINT_TOML`"), "{stderr}");

    // 2. Missing --config file fails closed before spawning Cargo.
    let missing = fx.run_check(&["--config", "does-not-exist.toml"], "warn-only", None);
    assert_eq!(missing.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("--config"), "{stderr}");

    // 3. Default run without --config leaves DYLINT_TOML unset in child process.
    let default_artifacts = TempDir::new().expect("default artifacts");
    let default_out =
        fx.run_check(&["--artifact-dir", default_artifacts.path().to_str().expect("utf8")], "warn-only", None);
    assert_eq!(
        default_out.status.code(),
        Some(0),
        "default check failed: {}",
        String::from_utf8_lossy(&default_out.stderr)
    );
    let default_log = fs::read_to_string(&fx.log_path).expect("read driver log");
    assert_eq!(default_log.trim(), "UNSET");
    let default_status = read_status_json(default_artifacts.path());

    // 4. --config dylint-all.toml passes exact TOML contents to child via DYLINT_TOML and updates
    //    config_hash.
    let custom_artifacts = TempDir::new().expect("custom artifacts");
    let custom_out = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--artifact-dir",
            custom_artifacts.path().to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(
        custom_out.status.code(),
        Some(0),
        "custom --config check failed: {}",
        String::from_utf8_lossy(&custom_out.stderr)
    );
    let expected_toml = fs::read_to_string(fx.root.join("dylint-all.toml")).expect("read dylint-all.toml");
    let custom_log = fs::read_to_string(&fx.log_path).expect("read custom driver log");
    assert_eq!(custom_log, format!("SET:{expected_toml}\n---END---\n"));
    let custom_status = read_status_json(custom_artifacts.path());
    assert_ne!(
        custom_status["metadata"]["config_hash"], default_status["metadata"]["config_hash"],
        "--config must hash the explicit config instead of workspace dylint.toml"
    );
}

#[test]
fn single_pass_deny_config_and_sharded_baseline_dir_end_to_end() {
    let fx = WorkspaceFixture::new();
    let baseline_file = fx._temp.path().join("octet-baseline.json");
    let baseline_dir = fx._temp.path().join("baseline-dir");

    // 1. Write both monolithic and sharded baselines under --config dylint-all.toml.
    let write_mono = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--write-baseline",
            baseline_file.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(
        write_mono.status.code(),
        Some(0),
        "write monolithic baseline failed: {}",
        String::from_utf8_lossy(&write_mono.stderr)
    );

    let write_dir = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--write-baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(
        write_dir.status.code(),
        Some(0),
        "write sharded baseline failed: {}",
        String::from_utf8_lossy(&write_dir.stderr)
    );

    // Verify per-crate shard layout + index.json.
    assert!(baseline_dir.join("index.json").is_file());
    assert!(baseline_dir.join("alpha.json").is_file());
    assert!(baseline_dir.join("beta.json").is_file());
    assert!(baseline_dir.join("workspace.json").is_file());

    // 2. Clean single-pass check: non-deny findings accepted in sharded baseline -> exit 0, parity with
    //    monolithic.
    let mono_art = TempDir::new().expect("mono art");
    let dir_art = TempDir::new().expect("dir art");
    let pass_mono = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--deny-config",
            "dylint.toml",
            "--baseline",
            baseline_file.to_str().expect("utf8"),
            "--artifact-dir",
            mono_art.path().to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    let pass_dir = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--deny-config",
            "dylint.toml",
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
            "--artifact-dir",
            dir_art.path().to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(pass_mono.status.code(), Some(0), "{}", String::from_utf8_lossy(&pass_mono.stderr));
    assert_eq!(pass_dir.status.code(), Some(0), "{}", String::from_utf8_lossy(&pass_dir.stderr));
    let mono_status = read_status_json(mono_art.path());
    let dir_status = read_status_json(dir_art.path());
    assert_eq!(mono_status["baseline"], dir_status["baseline"]);
    assert_eq!(dir_status["status"], "warning-only");
    assert_eq!(dir_status["error_findings"], 0);

    // 3. New non-deny finding (not in baseline) -> LintFailure (exit 1).
    let new_warn_art = TempDir::new().expect("new warn art");
    let new_warn = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--deny-config",
            "dylint.toml",
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
            "--artifact-dir",
            new_warn_art.path().to_str().expect("utf8"),
        ],
        "with-new-warn",
        None,
    );
    assert_eq!(new_warn.status.code(), Some(1), "{}", String::from_utf8_lossy(&new_warn.stderr));
    let new_warn_status = read_status_json(new_warn_art.path());
    assert_eq!(new_warn_status["status"], "lint-failure");
    assert_eq!(new_warn_status["baseline"]["new_total"], 1);

    // 4. Deny lint present EVEN IF IT IS IN THE BASELINE (both monolithic and sharded) -> hard error
    //    LintFailure (exit 1)!
    let baseline_with_deny = fx._temp.path().join("baseline-with-deny.json");
    let baseline_dir_with_deny = fx._temp.path().join("baseline-dir-with-deny");
    let write_with_deny = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--write-baseline",
            baseline_with_deny.to_str().expect("utf8"),
        ],
        "with-deny",
        None,
    );
    assert_eq!(write_with_deny.status.code(), Some(0));
    let write_dir_with_deny = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--write-baseline-dir",
            baseline_dir_with_deny.to_str().expect("utf8"),
        ],
        "with-deny",
        None,
    );
    assert_eq!(write_dir_with_deny.status.code(), Some(0));

    let deny_art = TempDir::new().expect("deny art");
    let deny_fail = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--deny-config",
            "dylint.toml",
            "--baseline",
            baseline_with_deny.to_str().expect("utf8"),
            "--artifact-dir",
            deny_art.path().to_str().expect("utf8"),
        ],
        "with-deny",
        None,
    );
    assert_eq!(deny_fail.status.code(), Some(1), "deny lint must fail even when in monolithic baseline");
    let deny_status = read_status_json(deny_art.path());
    assert_eq!(deny_status["status"], "lint-failure");
    assert_eq!(deny_status["error_findings"], 1);
    assert_eq!(deny_status["baseline"]["new_total"], 0);

    let deny_dir_art = TempDir::new().expect("deny dir art");
    let deny_dir_fail = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--deny-config",
            "dylint.toml",
            "--baseline-dir",
            baseline_dir_with_deny.to_str().expect("utf8"),
            "--artifact-dir",
            deny_dir_art.path().to_str().expect("utf8"),
        ],
        "with-deny",
        None,
    );
    assert_eq!(deny_dir_fail.status.code(), Some(1), "deny lint must fail even when in sharded baseline");
    let deny_dir_status = read_status_json(deny_dir_art.path());
    assert_eq!(deny_dir_status["status"], "lint-failure");
    assert_eq!(deny_dir_status["error_findings"], 1);
    assert_eq!(deny_dir_status["baseline"]["new_total"], 0);

    // 5. Mutual exclusion between --baseline / --baseline-dir and --write-baseline /
    //    --write-baseline-dir fails closed.
    let conflict = fx.run_check(
        &[
            "--baseline",
            baseline_file.to_str().expect("utf8"),
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(conflict.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("mutually exclusive"));

    let write_conflict = fx.run_check(
        &[
            "--write-baseline",
            baseline_file.to_str().expect("utf8"),
            "--write-baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(write_conflict.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&write_conflict.stderr).contains("mutually exclusive"));

    // 6. Extra, tampered, and missing shards fail closed on --baseline-dir.
    fs::write(baseline_dir.join("extra.json"), "{}\n").expect("inject extra shard");
    let extra_fail = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(extra_fail.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&extra_fail.stderr).contains("unexpected extra shard"));
    fs::remove_file(baseline_dir.join("extra.json")).expect("remove extra shard");

    let alpha_path = baseline_dir.join("alpha.json");
    let original_alpha = fs::read_to_string(&alpha_path).expect("read alpha shard");
    let mut alpha_json: serde_json::Value = serde_json::from_str(&original_alpha).expect("parse alpha shard");
    alpha_json["findings"][0]["stable_id"] = serde_json::json!("b3:tampered00000000");
    fs::write(&alpha_path, serde_json::to_string_pretty(&alpha_json).expect("serialize tampered alpha"))
        .expect("tamper alpha shard");
    let tamper_fail = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(tamper_fail.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&tamper_fail.stderr).contains("hash mismatch"));
    fs::write(&alpha_path, &original_alpha).expect("restore alpha shard");

    fs::remove_file(&alpha_path).expect("remove alpha shard");
    let missing_fail = fx.run_check(
        &[
            "--config",
            "dylint-all.toml",
            "--baseline-dir",
            baseline_dir.to_str().expect("utf8"),
        ],
        "warn-only",
        None,
    );
    assert_eq!(missing_fail.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing_fail.stderr).contains("missing baseline shard"));
}
