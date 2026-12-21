use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use cargo_octet::init::DiscoveredDriverEnv;
use cargo_octet::init::INIT_SCHEMA;
use cargo_octet::init::MAX_WRAPPER_SCRIPT_BYTES;
use cargo_octet::init::discover_driver_env_from_paths;
use cargo_octet::init::filter_existing_paths;
use cargo_octet::init::parse_driver_env_text;
use cargo_octet::init::parse_nix_wrapper_text;
use cargo_octet::init::resolve_driver_env_with_precedence;
use tempfile::TempDir;

fn cargo_octet_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-octet"))
}

fn create_temp_package_repo() -> TempDir {
    let dir = TempDir::new().expect("create temp repo");
    fs::create_dir_all(dir.path().join("src")).expect("create src dir");
    fs::write(dir.path().join("src/lib.rs"), "pub fn answer() -> u32 { 42 }\n").expect("write lib.rs");
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"demo-crate\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .expect("write Cargo.toml");
    dir
}

fn create_temp_workspace_repo() -> TempDir {
    let dir = TempDir::new().expect("create temp workspace");
    fs::create_dir_all(dir.path().join("crates/core/src")).expect("create member src");
    fs::write(dir.path().join("crates/core/src/lib.rs"), "pub fn ok() -> bool { true }\n").expect("write member lib.rs");
    fs::write(
        dir.path().join("crates/core/Cargo.toml"),
        "[package]\nname = \"core-member\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .expect("write member Cargo.toml");
    fs::write(
        dir.path().join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/core\"]\n",
    )
    .expect("write workspace Cargo.toml");
    dir
}

#[test]
fn init_e2e_dry_run_create_idempotent_and_force_overwrite() {
    let repo = create_temp_package_repo();
    let repo_path = repo.path();
    let initial_cargo_toml = fs::read_to_string(repo_path.join("Cargo.toml")).expect("read initial Cargo.toml");

    // 1. --dry-run must not write any files and must report planned changes.
    let dry_run = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            repo_path.to_str().expect("utf8 path"),
            "--profile",
            "bounded-systems",
            "--dry-run",
            "--output-format",
            "json",
        ])
        .output()
        .expect("run cargo octet init --dry-run");
    assert!(
        dry_run.status.success(),
        "dry-run failed: {}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    let dry_json: serde_json::Value = serde_json::from_slice(&dry_run.stdout).expect("parse dry-run json");
    assert_eq!(dry_json["schema"], INIT_SCHEMA);
    assert_eq!(dry_json["profile"], "bounded-systems");
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["dylint_toml_status"], "would_create");
    assert_eq!(dry_json["cargo_toml_updated"], false);
    assert!(dry_json["next_steps"].as_array().is_some_and(|steps| !steps.is_empty()));
    assert!(!repo_path.join("dylint.toml").exists(), "dry-run must not create dylint.toml");
    assert_eq!(
        fs::read_to_string(repo_path.join("Cargo.toml")).expect("read Cargo.toml"),
        initial_cargo_toml,
        "dry-run must not modify Cargo.toml"
    );

    // 2. Real write creates valid dylint.toml and appends [workspace] + [workspace.metadata.octet]
    // so `cargo octet check` works out of the box on standalone single-crate repositories.
    let create = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            repo_path.to_str().expect("utf8 path"),
            "--profile",
            "bounded-systems",
            "--output-format",
            "json",
        ])
        .output()
        .expect("run cargo octet init");
    assert!(
        create.status.success(),
        "create failed: {}",
        String::from_utf8_lossy(&create.stderr)
    );
    let create_json: serde_json::Value = serde_json::from_slice(&create.stdout).expect("parse create json");
    assert_eq!(create_json["schema"], INIT_SCHEMA);
    assert_eq!(create_json["dry_run"], false);
    assert_eq!(create_json["dylint_toml_status"], "created");
    assert_eq!(create_json["cargo_toml_updated"], true);

    let dylint_text = fs::read_to_string(repo_path.join("dylint.toml")).expect("read dylint.toml");
    let dylint_table = dylint_text.parse::<toml::Table>().expect("valid dylint.toml");
    assert_eq!(
        dylint_table["octet"]["function_length_max"].as_integer(),
        Some(80)
    );

    let updated_cargo_toml = fs::read_to_string(repo_path.join("Cargo.toml")).expect("read updated Cargo.toml");
    let cargo_table = updated_cargo_toml.parse::<toml::Table>().expect("valid updated Cargo.toml");
    assert!(
        cargo_table["workspace"]["metadata"]["octet"].is_table(),
        "expected [workspace.metadata.octet] in:\n{updated_cargo_toml}"
    );

    // 3. Customize dylint.toml and re-run without --force: must be idempotent and preserve user edits.
    let custom_dylint = "[octet]\nfunction_length_max = 123\n";
    fs::write(repo_path.join("dylint.toml"), custom_dylint).expect("write custom dylint.toml");

    let rerun = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            repo_path.to_str().expect("utf8 path"),
            "--profile",
            "deterministic-core",
            "--output-format",
            "json",
        ])
        .output()
        .expect("run idempotent cargo octet init");
    assert!(
        rerun.status.success(),
        "idempotent rerun failed: {}",
        String::from_utf8_lossy(&rerun.stderr)
    );
    let rerun_json: serde_json::Value = serde_json::from_slice(&rerun.stdout).expect("parse rerun json");
    assert_eq!(rerun_json["dylint_toml_status"], "unchanged");
    assert_eq!(rerun_json["cargo_toml_updated"], false);
    assert_eq!(
        fs::read_to_string(repo_path.join("dylint.toml")).expect("read preserved dylint.toml"),
        custom_dylint
    );

    // 4. Re-run with --force overwrites dylint.toml with deterministic-core profile.
    let force_run = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            repo_path.to_str().expect("utf8 path"),
            "--profile",
            "deterministic-core",
            "--force",
            "--output-format",
            "json",
        ])
        .output()
        .expect("run cargo octet init --force");
    assert!(
        force_run.status.success(),
        "force run failed: {}",
        String::from_utf8_lossy(&force_run.stderr)
    );
    let force_json: serde_json::Value = serde_json::from_slice(&force_run.stdout).expect("parse force json");
    assert_eq!(force_json["dylint_toml_status"], "overwritten");
    assert_eq!(force_json["cargo_toml_updated"], false);

    let forced_dylint = fs::read_to_string(repo_path.join("dylint.toml")).expect("read forced dylint.toml");
    let forced_table = forced_dylint.parse::<toml::Table>().expect("valid forced dylint.toml");
    assert_eq!(
        forced_table["octet"]["function_length_max"].as_integer(),
        Some(70)
    );
    assert_eq!(
        forced_table["octet"]["core_source_scopes"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(toml::Value::as_str),
        Some("src")
    );
}

#[test]
fn init_e2e_workspace_adds_workspace_metadata_and_supports_human_output() {
    let repo = create_temp_workspace_repo();
    let output = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            repo.path().to_str().expect("utf8 path"),
            "--profile",
            "deterministic-core",
            "--output-format",
            "human",
        ])
        .output()
        .expect("run cargo octet init on workspace");
    assert!(
        output.status.success(),
        "workspace init failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Octet init"), "{stdout}");
    assert!(stdout.contains("deterministic-core"), "{stdout}");
    assert!(stdout.contains("Cargo.toml updated: yes"), "{stdout}");

    let cargo_toml = fs::read_to_string(repo.path().join("Cargo.toml")).expect("read workspace Cargo.toml");
    let table = cargo_toml.parse::<toml::Table>().expect("valid workspace Cargo.toml");
    assert!(table["workspace"]["metadata"]["octet"].is_table());

    let dylint = fs::read_to_string(repo.path().join("dylint.toml")).expect("read workspace dylint.toml");
    let dylint_table = dylint.parse::<toml::Table>().expect("valid workspace dylint.toml");
    assert_eq!(
        dylint_table["octet"]["core_source_scopes"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(toml::Value::as_str),
        Some("crates/core/src")
    );
}

#[test]
fn init_e2e_fails_cleanly_when_cargo_toml_is_missing() {
    let empty_dir = TempDir::new().expect("create empty dir");
    let output = Command::new(cargo_octet_bin())
        .args([
            "octet",
            "init",
            "--repo",
            empty_dir.path().to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run cargo octet init on empty dir");
    assert!(!output.status.success(), "expected failure when Cargo.toml is missing");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Cargo.toml"), "{stderr}");
}

#[test]
fn driver_env_and_nix_wrapper_parsers_validate_paths_and_respect_order() {
    let dir = TempDir::new().expect("create temp discovery dir");
    let driver_a = dir.path().join("dylint-driver-a");
    let driver_b = dir.path().join("dylint-driver-b");
    let lint_lib_b = dir.path().join("liboctet-b.so");
    let rust_lib_dir = dir.path().join("rust-nightly-lib");
    let runtime_bin_dir = dir.path().join("runtime-bin");
    fs::write(&driver_a, b"fake-driver-a").expect("write driver a");
    fs::write(&driver_b, b"fake-driver-b").expect("write driver b");
    fs::write(&lint_lib_b, b"fake-lint-lib-b").expect("write lint lib b");
    fs::create_dir_all(&rust_lib_dir).expect("create rust lib dir");
    fs::create_dir_all(&runtime_bin_dir).expect("create runtime bin dir");

    // driver.env has a valid driver_path, a NON-EXISTENT lint_lib, and no LD_LIBRARY_PATH.
    let driver_env_file = dir.path().join("driver.env");
    fs::write(
        &driver_env_file,
        format!(
            "# user override\n\
             OCTET_DRIVER_PATH={}\n\
             export OCTET_LINT_LIB='/does/not/exist/liboctet.so'\n",
            driver_a.display()
        ),
    )
    .expect("write driver.env");

    // Nix wrapper has driver_b, valid lint_lib_b, toolchain, runtime_bin_dir, and valid rust_lib_dir.
    let nix_wrapper = dir.path().join("cargo-octet-wrapper");
    fs::write(
        &nix_wrapper,
        format!(
            "#! /nix/store/bash/bin/bash -e\n\
             PATH=${{PATH:+':'$PATH':'}}\n\
             PATH='{}'$PATH\n\
             export PATH\n\
             LD_LIBRARY_PATH=${{LD_LIBRARY_PATH:+':'$LD_LIBRARY_PATH':'}}\n\
             LD_LIBRARY_PATH='{}'$LD_LIBRARY_PATH\n\
             export LD_LIBRARY_PATH\n\
             export OCTET_TOOLCHAIN='nightly-2026-03-21-x86_64-unknown-linux-gnu'\n\
             export OCTET_DRIVER_PATH='{}'\n\
             export OCTET_LINT_LIB='{}'\n",
            runtime_bin_dir.display(),
            rust_lib_dir.display(),
            driver_b.display(),
            lint_lib_b.display(),
        ),
    )
    .expect("write nix wrapper");

    let discovered = discover_driver_env_from_paths(Some(&driver_env_file), &[nix_wrapper]);
    // driver_a from driver.env wins over driver_b from nix wrapper;
    // non-existent lint_lib in driver.env is ignored and filled by lint_lib_b from nix wrapper!
    assert_eq!(discovered.driver_path.as_deref(), driver_a.to_str());
    assert_eq!(discovered.lint_lib.as_deref(), lint_lib_b.to_str());
    assert_eq!(
        discovered.toolchain.as_deref(),
        Some("nightly-2026-03-21-x86_64-unknown-linux-gnu")
    );
    assert_eq!(discovered.ld_library_path.as_deref(), rust_lib_dir.to_str());
    assert_eq!(discovered.runtime_path.as_deref(), runtime_bin_dir.to_str());
}

#[test]
fn nix_wrapper_parser_ignores_oversized_or_binary_inputs_and_missing_paths() {
    let oversized = "a".repeat(MAX_WRAPPER_SCRIPT_BYTES + 1);
    assert_eq!(parse_nix_wrapper_text(&oversized), DiscoveredDriverEnv::default());

    let binary = "\x7fELF\x00export OCTET_DRIVER_PATH='/tmp/driver'\n";
    assert_eq!(parse_nix_wrapper_text(binary), DiscoveredDriverEnv::default());

    let parsed = parse_driver_env_text(
        "export OCTET_DRIVER_PATH='/missing/driver'\n\
         export OCTET_LINT_LIB='/missing/liboctet.so'\n\
         export LD_LIBRARY_PATH='/missing/lib'\n",
    );
    let filtered = filter_existing_paths(parsed, &|_| false, &|_| false);
    assert_eq!(filtered.driver_path, None);
    assert_eq!(filtered.lint_lib, None);
    assert_eq!(filtered.ld_library_path, None);
}

#[test]
fn explicit_env_variables_always_take_precedence_over_discovered_values() {
    let discovered = DiscoveredDriverEnv {
        driver_path: Some("/discovered/driver".to_owned()),
        lint_lib: Some("/discovered/liboctet.so".to_owned()),
        toolchain: Some("nightly-discovered".to_owned()),
        ld_library_path: Some("/discovered/lib".to_owned()),
        runtime_path: Some("/discovered/bin".to_owned()),
    };

    let lookup = |name: &str| match name {
        "OCTET_DRIVER_PATH" => Some(OsString::from("/explicit/driver")),
        "OCTET_LINT_LIB" => Some(OsString::from("/explicit/liboctet.so")),
        "OCTET_TOOLCHAIN" => Some(OsString::from("nightly-explicit")),
        "LD_LIBRARY_PATH" => Some(OsString::from("/explicit/lib")),
        "OCTET_RUNTIME_PATH" => Some(OsString::from("/explicit/bin")),
        _ => None,
    };

    let resolved = resolve_driver_env_with_precedence(&lookup, &discovered);
    assert_eq!(resolved.driver_path.as_deref(), Some("/explicit/driver"));
    assert_eq!(resolved.lint_lib.as_deref(), Some("/explicit/liboctet.so"));
    assert_eq!(resolved.toolchain.as_deref(), Some("nightly-explicit"));
    assert_eq!(resolved.ld_library_path.as_deref(), Some("/discovered/lib:/explicit/lib"));
    assert_eq!(resolved.runtime_path.as_deref(), Some("/explicit/bin"));

    let empty_lookup = |_: &str| None;
    let fallback = resolve_driver_env_with_precedence(&empty_lookup, &discovered);
    assert_eq!(fallback, discovered);
}
