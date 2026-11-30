# Replay capsules

Capsules bind normalized `cargo octet check` and fingerprint evidence so a run
can be inspected, compared, or reproduced.

## Capture

```sh
cargo octet roadmap capsule capture --input check-capsule-input.json --capsule check-capsule.json
```

Use the same command for fingerprint manifests. Required input fields are
`command_argv`, `run_kind`, `octet_binary_identity`, `config_hash`, `input_hashes`,
`output_hashes`, and integer `expected_exit_code`.

Capture drops local-only and secret-like fields using normalized field names.
Examples include `timestamp`, `username`, `dbPassword`, `GITHUB_TOKEN`, and
`PRIVATE_KEY`. Metadata such as `secret_count` and usage counts such as
`input_tokens` remain. Exact matching rules and exceptions live in
[`roadmap.rs`](../cargo-octet/src/roadmap.rs).

Run capture from the workspace root. String values beginning with the workspace,
home, or temporary-directory root become `<workspace>`, `<home>`, or `<temp>`
paths. The longest matching root wins; resolved and supported symlink spellings
are included. Identity fields and paths outside these roots remain unchanged.

Normalization does not detect secrets or paths embedded inside longer strings,
such as `--manifest-path=/home/alice/repo/Cargo.toml`. Review the input before
sharing it. Artifact storage uses the same normalization; both report
`secret-like-and-local-fields-dropped-local-roots-normalized`.

## Inspect and replay

```sh
cargo octet roadmap capsule inspect --capsule check-capsule.json
cargo octet roadmap capsule replay --capsule check-capsule.json --observed observed-check.json
```

`--observed` compares supplied metadata without launching a job and reports
`evidence_mode: "supplied_observation"`. Command, input, config, binary, output,
or exit-code differences—including missing fields—produce `drifted` and exit 1.
An expected nonzero exit is accepted when it matches. Malformed capsule fields
or a mismatched capsule hash produce exit 2.

## Executed replay

```sh
cargo octet roadmap capsule replay --capsule check-capsule.json --execute \
  --inputs check-capsule.inputs.json --receipt check-capsule.receipt.json
```

Execution accepts only reviewed profiles: `check-v1` and
`fingerprint-production-v1`. The profile constructs the executable/argv; capsule
command text cannot authorize arbitrary execution. Unsupported profiles,
undeclared environment entries, shell fragments, and path escapes are rejected.

The inputs JSON contains `schema_version`, `profile`, `inputs` (`name -> path`),
`config_hash`, optional `nix_closure_identity`, allowlisted `environment`, and,
for `check-v1`, the workspace `executable`. Canonical argv uses `<output>` for
isolated output and `<workspace>/...` for inputs. Capsule limits can only tighten
profile limits.

The execution receipt binds capsule/profile/executable, inputs, config,
toolchain/Nix identity, environment, limits, expected outputs/failure contract,
and actual process/output observations. Status is `replayed`,
`expected-failure-replayed`, `drifted`, or `failed-closed`. Expected failure needs
both the reviewed contract name and its marker in executed output; a nonzero
exit alone is insufficient. A supplied observation file cannot substitute for
executed replay.

## Limits

Capsules establish evidence identity and reproduction of a named observation.
They do not authenticate producers, establish verifier soundness or finding
correctness, or grant release authority.
