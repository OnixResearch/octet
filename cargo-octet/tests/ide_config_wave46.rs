use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_cargo-octet");

fn run_octet(args: &[&str]) -> std::process::Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("cargo-octet binary should execute")
}

#[test]
fn ide_config_human_emits_valid_json_for_json_editors() {
    let cases = [
        ("rust-analyzer", "robust"),
        ("vscode", "bounded-systems"),
        ("zed", "deterministic-core"),
    ];

    for (editor, profile) in cases {
        let output = run_octet(&["octet", "ide-config", "--editor", editor, "--profile", profile]);
        assert!(
            output.status.success(),
            "ide-config failed for {editor}/{profile}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout).unwrap_or_else(|err| panic!("invalid JSON for {editor}: {err}\n{stdout}"));
        let cmd = match editor {
            "rust-analyzer" => &parsed["check"]["overrideCommand"],
            "vscode" => &parsed["rust-analyzer.check.overrideCommand"],
            "zed" => &parsed["lsp"]["rust-analyzer"]["initialization_options"]["check"]["overrideCommand"],
            other => panic!("unexpected editor {other}"),
        };
        assert_eq!(
            cmd,
            &serde_json::json!([
                "cargo",
                "octet",
                "check",
                "--profile",
                profile,
                "--message-format=json-diagnostic-rendered-ansi",
            ]),
            "unexpected overrideCommand for {editor}"
        );
    }
}

#[test]
fn ide_config_human_emits_valid_toml_for_helix() {
    let output = run_octet(&[
        "octet",
        "ide-config",
        "--editor=helix",
        "--profile=deterministic-core",
        "--output-format=human",
    ]);
    assert!(
        output.status.success(),
        "ide-config helix failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let parsed: toml::Value =
        toml::from_str(&stdout).unwrap_or_else(|err| panic!("invalid TOML for helix: {err}\n{stdout}"));
    let cmd = parsed
        .get("language-server")
        .and_then(|v| v.get("rust-analyzer"))
        .and_then(|v| v.get("config"))
        .and_then(|v| v.get("check"))
        .and_then(|v| v.get("overrideCommand"))
        .and_then(toml::Value::as_array)
        .expect("helix overrideCommand array");
    let strings: Vec<&str> = cmd.iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(
        strings,
        vec![
            "cargo",
            "octet",
            "check",
            "--profile",
            "deterministic-core",
            "--message-format=json-diagnostic-rendered-ansi",
        ]
    );
}

#[test]
fn ide_config_json_emits_v1_schema_for_all_four_editors() {
    let expected = [
        ("rust-analyzer", "json", "rust-analyzer.json"),
        ("vscode", "json", ".vscode/settings.json"),
        ("helix", "toml", ".helix/languages.toml"),
        ("zed", "json", ".zed/settings.json"),
    ];

    for (editor, config_format, target_path) in expected {
        let output = run_octet(&["octet", "ide-config", "--editor", editor, "--output-format", "json"]);
        assert!(
            output.status.success(),
            "ide-config json failed for {editor}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout).unwrap_or_else(|err| panic!("invalid envelope JSON for {editor}: {err}"));
        assert_eq!(parsed["schema"], "octet.ide-config.v1");
        assert_eq!(parsed["editor"], editor);
        assert_eq!(parsed["profile"], "robust");
        assert_eq!(parsed["config_format"], config_format);
        assert_eq!(parsed["target_path"], target_path);
        assert_eq!(
            parsed["override_command"],
            serde_json::json!([
                "cargo",
                "octet",
                "check",
                "--profile",
                "robust",
                "--message-format=json-diagnostic-rendered-ansi",
            ])
        );
        let snippet = parsed["snippet"].as_str().expect("snippet string");
        if config_format == "json" {
            let _: serde_json::Value =
                serde_json::from_str(snippet).unwrap_or_else(|err| panic!("invalid snippet JSON for {editor}: {err}"));
        } else {
            let _: toml::Value =
                toml::from_str(snippet).unwrap_or_else(|err| panic!("invalid snippet TOML for {editor}: {err}"));
        }
    }
}

#[test]
fn ide_config_is_deterministic_and_supports_help() {
    let first = run_octet(&["octet", "ide-config", "--editor", "vscode", "--profile", "robust"]);
    let second = run_octet(&["octet", "ide-config", "--editor=vscode", "--profile=robust"]);
    assert!(first.status.success());
    assert!(second.status.success());
    assert_eq!(first.stdout, second.stdout);

    let help = run_octet(&["octet", "ide-config", "--help"]);
    assert!(help.status.success());
    let help_text = String::from_utf8(help.stdout).expect("utf8 help");
    assert!(help_text.contains("cargo octet ide-config"));
    assert!(help_text.contains("--editor"));
}

#[test]
fn ide_config_rejects_missing_or_invalid_flags() {
    let missing_editor = run_octet(&["octet", "ide-config"]);
    assert_eq!(missing_editor.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing_editor.stderr).contains("missing required `--editor`"));

    let bad_editor = run_octet(&["octet", "ide-config", "--editor", "emacs"]);
    assert_eq!(bad_editor.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad_editor.stderr).contains("unsupported `--editor` value `emacs`"));

    let bad_profile = run_octet(&["octet", "ide-config", "--editor", "zed", "--profile", "unknown"]);
    assert_eq!(bad_profile.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad_profile.stderr).contains("unsupported `--profile` value `unknown`"));

    let sarif_rejected = run_octet(&["octet", "ide-config", "--editor", "vscode", "--output-format", "sarif"]);
    assert_eq!(sarif_rejected.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&sarif_rejected.stderr).contains("sarif"));
}

#[test]
fn check_message_format_cli_rejects_invalid_and_missing_values() {
    let bad_eq = run_octet(&["octet", "check", "--message-format=bogus"]);
    assert_eq!(bad_eq.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad_eq.stderr).contains("unsupported `--message-format` value `bogus`"));

    let bad_split = run_octet(&["octet", "check", "--message-format", "bogus"]);
    assert_eq!(bad_split.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad_split.stderr).contains("unsupported `--message-format` value `bogus`"));

    let missing_eq = run_octet(&["octet", "check", "--message-format="]);
    assert_eq!(missing_eq.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing_eq.stderr).contains("missing value after `--message-format`"));

    let missing_split = run_octet(&["octet", "check", "--message-format"]);
    assert_eq!(missing_split.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing_split.stderr).contains("missing value after `--message-format`"));

    let check_help = run_octet(&["octet", "check", "--help"]);
    assert!(check_help.status.success());
    assert!(String::from_utf8_lossy(&check_help.stdout).contains("--message-format"));
}

#[test]
fn check_accepts_message_format_before_separator_and_rejects_passthrough_duplicate() {
    // Passing --message-format after `--` is rejected by prepare_run_context with a clear hint.
    let output = Command::new(BIN)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["octet", "check", "--", "--message-format=json"])
        .output()
        .expect("run cargo-octet");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("must be passed before `--`"),
        "stderr was: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
