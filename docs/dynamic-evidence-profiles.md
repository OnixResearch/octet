# Dynamic evidence profiles

Use runtime or profiling evidence for the risk changed by a patch. Static Octet and standards checks remain the local default; an accepted requirement must explicitly select a required dynamic rail.

## Profile selection

| Profile | Run when | Acceptance signal and evidence |
| --- | --- | --- |
| Memory and allocation | Unsafe/FFI ownership, allocator-sensitive code, suspected leaks | No invalid-access/leak findings, or accepted third-party suppressions. Save command, target, version, suppressions, and finding count. |
| Heap growth | Queues, caches, batching, retention | Peak/retained bytes meet the review budget or have an explained delta. Save the profile and byte/item bound. |
| Cache or hot path | Loops, parsers, encoders, schedulers, performance changes | Profile supports the claimed hot path without unexplained branch/cache/allocation costs. Save workload, command, top functions/lines, and comparison to the performance sketch. |
| Race and concurrency | Locks, atomics, channels, task topology, replay/idempotence | Scoped Loom/Miri/sanitizer/model run passes, or remaining risk goes to human review. Save scenario, bounds, seed, and result. |
| Unsafe or FFI boundary | Raw pointers, C ABI, lifetime erasure, external ownership | Boundary fixture passes a selected dynamic tool, or the [unsafe/trusted-boundary record](rust-idiom-guidance.md#unsafe-trusted-boundary-records) explains non-applicability. Save the record, invariant checklist, command, and transcript. |
| Release readiness | Tagging or enabling a hard gate for a high-risk crate | Static checks and one selected profile for the highest-risk path pass. Save revision and both transcripts. |

## Run timing

Select a profile after a substantial change, for a suspected bug, or before release. Longer CI/nightly runs need an owning OpenSpec that names the tool, workload, and acceptance signal.

## Evidence rules

Save the exact command and working directory, tool version or Nix/app derivation, workload/fixture, predeclared acceptance signal, observed result, suppressions, and link to the OpenSpec scenario or checklist row. Unsafe/FFI evidence must also link its `UNSAFE-TRUST-BOUNDARY:` record, fixture, and transcript/artifact.

## Miri and Loom profiles

`cargo octet evidence collect --rail dynamic-evidence` supports these built-ins in `--run` and `--input` modes:

| Profile | Alias | Allowed command | Expected signal |
| --- | --- | --- | --- |
| `miri-unsafe-boundary` | `miri` | `cargo miri test` | `passed` |
| `loom-concurrency` | `loom` | `cargo test` | `passed` |

Loom sets both `RUSTFLAGS=--cfg loom` and the `0x1f`-separated equivalent in `CARGO_ENCODED_RUSTFLAGS`, replacing inherited values so Cargo's encoded-flags precedence cannot omit the model cfg. Imported `known_profiles`, `allowed_commands`, and `expected_signal` are ignored.

Run mode requires `--profile` and its allowed `--command`. Exit 0 means `passed`; any other status records one `dynamic-finding` error. Octet does not parse test output. `bounded_log_identity` binds combined stdout/stderr.

Import requires `profile`, `command`, non-negative integer `finding_count`, and observed signal `passed`. Optional CLI profile/command must match the input; aliases count as the same profile. Missing, unknown, mistyped, or mismatched values fail the receipt.

## Cargo-fuzz libFuzzer profile

Export the reviewed registry before importing `cargo-fuzz-libfuzzer` evidence:

```console
nickel export --format json templates/dynamic-evidence-profiles.ncl > dynamic-evidence-profiles.json
cargo octet evidence collect \
  --rail dynamic-evidence \
  --profile cargo-fuzz-libfuzzer \
  --config dynamic-evidence-profiles.json \
  --input cargo-fuzz-run.json \
  --artifact-dir artifacts/cargo-fuzz
```

Its fixed command is:

```console
cargo fuzz run octet-profile-intake -- -max_total_time=60 -runs=100000 -seed=1
```

`--command` is rejected. The profile binds target, libFuzzer engine, nightly toolchain, observed compiler, address sanitizer, budgets, corpus roots, dictionary, crash input, minimized reproducer, replay command, and bounded log.

Run mode uses Bounded Exec in a fresh process group and clears the environment. Only set values of `PATH`, `HOME`, `CARGO_HOME`, `RUSTUP_HOME`, `LD_LIBRARY_PATH`, `TMPDIR`, `CC`, `CXX`, `SSL_CERT_FILE`, and `NIX_SSL_CERT_FILE` pass through. Ambient `RUSTUP_TOOLCHAIN` and `RUSTC` are withheld; cargo/rustc resolve from absolute PATH entries.

Octet probes `rustc -vV` in that environment and working directory, requiring the profile's `rustc_commit_hash` for `nightly-2026-03-21`. `compiler_identity` hashes the entire report. The fuzz child gets the probed absolute `RUSTC` and empty `RUSTC_WRAPPER`/`RUSTC_WORKSPACE_WRAPPER`, overriding Cargo config compiler/wrapper settings.

The deadline is 60 seconds of fuzzing plus 14 minutes of build allowance. Each stream retains half of the 1 MiB log limit. Timeout or overflow terminates the process group and fails without a receipt.

Before running, move any existing files out of `fuzz/artifacts/octet-profile-intake`; the directory must be empty or absent. Reused content-hash filenames would otherwise let old artifacts determine the outcome.

Corpus rows contain safe relative paths, lengths, and BLAKE3 identities. The sorted canonical root uses `octet-cargo-fuzz-corpus-v1` framing. Hash-only rows can still disclose known inputs; exclude credentials, production records, and personal data.

`crash-*`, `leak-*`, `oom-*`, and `timeout-*` files are findings. A failed run leaving one gets a failed `crash` receipt binding the original crash and minimized reproducer identities. Reproduce it with the recorded replay argv before using it in a decision.

Unsupported profiles, arbitrary commands, unsafe paths, duplicate artifacts, stale roots, missing crash roles, excessive counts/bytes, malformed receipts, and non-transcript tiers are rejected.

## Non-goals

Ordinary consumer lint runs do not require these tools. Dynamic evidence needs a declared workload, budget, acceptance signal, and finding summary. A clean fuzz receipt means one target found no crash under one seed and budget; it does not establish exhaustive coverage, memory safety, panic freedom, whole-program correctness, or release eligibility.
