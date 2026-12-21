mod admit;
mod aeneas_execution;
#[cfg(test)]
mod api_contract_rail;
mod architecture_ir;
mod artifact;
mod ast_grep_rail;
mod baseline;
mod benchmark;
mod binary_debug_map;
mod cap_fs;
mod cargo {
    pub(crate) mod fuzz;
    pub(crate) mod lints;
}
mod charon_semantic;
mod cli;
mod clippy_restrictions;
mod config;
mod coverage;
pub mod daemon;
mod determinism;
mod domain_types;
pub mod driver_abi;
mod dynamic;
mod effect_closure;
mod effect_ports;
mod engine;
mod envelope;
pub mod evidence;
mod evidence_chain;
#[cfg(test)]
mod evidence_contracts;
mod evidence_index;
mod evidence_log;
pub mod evidence_multihop;
mod evidence_rails;
mod external {
    pub(crate) mod sarif;
}
#[cfg(test)]
mod evidence_transform;
#[cfg(test)]
mod external_schema_contracts;
mod fingerprint;
mod fix;
#[cfg(test)]
mod formal_proof_valence_export_fixture;
mod function_address;
pub mod guard;
mod hegel;
mod ide_config;
mod imported_proof;
pub mod init;
mod kamacite_effect_closure;
mod kani;
#[cfg(test)]
mod legacy_alias_contracts;
mod mcp;
mod migrate;
mod migration_sessions;
pub mod mirai_pilot;
mod mutation;
mod object;
mod object_core;
mod output;
#[cfg(test)]
mod preserves_receipt_export;
mod project_architecture;
mod proof_candidates;
#[cfg(test)]
mod proof_claim_catalog;
mod proof_goal_state;
mod proof_ref;
mod prove;
mod prove_core;
mod provider_manifest;
mod requirements;
mod roadmap;
pub(crate) mod semantic_effect;
#[cfg(test)]
mod source_acquisition_receipts;
#[cfg(test)]
mod source_boundary_core;
mod spacewasm;
#[cfg(test)]
mod state_machine_exhaustiveness;
mod strict_profile;
mod structural_linkage;
#[cfg(test)]
mod test_support;
mod transcript;
mod valence_core_shim;
#[cfg(test)]
mod valence_cutover;
mod vein_seams;
mod wasm_artifact;

// r[impl octet.runner_self_check.warning_budget.reduction.cli_exit]

const CLI_ERROR_EXIT: u8 = 2;

#[must_use]
pub fn run_cli_from_env() -> std::process::ExitCode {
    match try_main() {
        Ok(code) => std::process::ExitCode::from(u8::try_from(code).unwrap_or(CLI_ERROR_EXIT)),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::from(CLI_ERROR_EXIT)
        }
    }
}

fn try_main() -> Result<i32, String> {
    let process_env: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().collect();
    match cli::parse(std::env::args_os())? {
        cli::CommandArgs::Admit(args) => admit::run(&args),
        cli::CommandArgs::Artifact(args) => artifact::run(&args),
        cli::CommandArgs::Benchmark(args) => {
            let runtime = if args.experiment.execute && !args.experiment.verify {
                let mut environment = Vec::with_capacity(benchmark::experiment::PRESERVED_ENVIRONMENT.len());
                for name in benchmark::experiment::PRESERVED_ENVIRONMENT {
                    if let Some((_, value)) = process_env.iter().find(|(key, _)| *key == *name) {
                        environment.push((std::ffi::OsString::from(name), value.clone()));
                    }
                }
                Some(benchmark::experiment::Runtime {
                    environment,
                    scratch_root: std::env::temp_dir(),
                    clock: cap_std::time::MonotonicClock::new(cap_std::ambient_authority()),
                })
            } else {
                None
            };
            benchmark::experiment::run_cli(&args.experiment, runtime.as_ref())
        }
        cli::CommandArgs::BenchmarkSelfProfile(args) => benchmark::self_profile::run_cli(&args),
        cli::CommandArgs::Check(check) => engine::run(&check),
        cli::CommandArgs::Daemon(args) => daemon::run_daemon(&args),
        cli::CommandArgs::DriverAbi(args) => driver_abi::run(&args),
        cli::CommandArgs::EvidenceIndex(args) => evidence_index::run(args),
        cli::CommandArgs::EvidenceRail(args) => evidence_rails::run_with_environment(&args, &process_env),
        cli::CommandArgs::Fingerprint(args) => fingerprint::run(&args),
        cli::CommandArgs::Fix(args) => fix::run(&args),
        cli::CommandArgs::Guard(args) => guard::run(&args),
        cli::CommandArgs::Lsp(args) => daemon::run_lsp(&args),
        cli::CommandArgs::Mcp => mcp::run_mcp_stdio().map(|()| 0),
        cli::CommandArgs::IdeConfig(args) => ide_config::run(&args),
        cli::CommandArgs::Init(args) => init::run(&args),
        cli::CommandArgs::Migrate(args) => migrate::run(args),
        cli::CommandArgs::Object(args) => object::run(&args),
        cli::CommandArgs::ProviderManifest(args) => provider_manifest::run(args),
        cli::CommandArgs::Prove(args) => prove::run(&args),
        cli::CommandArgs::ProofRef(args) => proof_ref::run(&args),
        cli::CommandArgs::Requirements(args) => requirements::run(&args),
        cli::CommandArgs::Roadmap(args) => roadmap::run(args),
        cli::CommandArgs::Seams(args) => vein_seams::run(&args),
        cli::CommandArgs::Transcript(args) => transcript::run(&args),
        cli::CommandArgs::Help(topic) => {
            println!("{}", cli::help_text(topic));
            Ok(0)
        }
        cli::CommandArgs::Version => {
            println!("cargo-octet {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
    }
}
