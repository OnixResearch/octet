# Benchmark evidence

The optional `benchmark-evidence` rail records performance, resource, and diagnostic-signal observations. It is separate from starter `cargo octet check`.

## Checked profile

Edit `standards/benchmark/profiles.ncl` and regenerate `profiles.json`. Every import or run requires `--profile octet-metadata-benchmark` and its `--config`; missing or unknown profiles fail before writing artifacts.

The profile fixes provider/toolchain, workload/source, command/argv, environment, cache mode, corpus, sample/artifact limits, thresholds, required metrics, and non-claims. `cargo-metadata-no-deps` maps to fixed arguments; free-form `--command` is rejected. Workspace membership or target names grant no additional execution, environment, or network authority.

## Import a complete suite

```bash
cargo octet evidence collect \
  --rail benchmark-evidence \
  --profile octet-metadata-benchmark \
  --config standards/benchmark/profiles.json \
  --input evidence/benchmark-input.json \
  --workspace-root . \
  --artifact-dir artifacts/benchmark-evidence
```

`octet-benchmark-input/v1` contains baseline/candidate run sets, allocation observations, LLVM copy-site observations, an independent signal oracle, observed findings, optional public claims, and one bounded process-log identity. Import rejects separate baseline and external-report arguments to avoid ambiguous parents.

## Run the performance workload

Run mode requires an accepted baseline:

```bash
OCTET_BENCHMARK_CARGO=/nix/store/.../bin/cargo \
OCTET_BENCHMARK_PATH=/nix/store/.../bin \
OCTET_BENCHMARK_LD_LIBRARY_PATH=/nix/store/.../lib \
OCTET_BENCHMARK_KERNEL_IDENTITY=reviewed-kernel-identity \
OCTET_BENCHMARK_CPU_IDENTITY=reviewed-cpu-identity \
OCTET_BENCHMARK_GOVERNOR=performance \
OCTET_BENCHMARK_LOAD_CLASS=isolated \
cargo octet evidence collect \
  --rail benchmark-evidence \
  --profile octet-metadata-benchmark \
  --config standards/benchmark/profiles.json \
  --baseline evidence/benchmark-baseline-run.json \
  --run \
  --workspace-root . \
  --artifact-dir artifacts/benchmark-evidence
```

Bounded Exec clears the child environment and tears down the process group. Execution requires explicit kernel, CPU, governor, load, toolchain, Nix closure, host, and isolation facts. Every sample and outcome is retained, including failures, timeouts, limits, and cancellations.

The shell measures wall duration and output bytes. CPU duration and peak memory are unsupported. It reads profile-owned allocation and LLVM paths after execution; use a complete typed import for signal-oracle inputs.

## Cache and source modes

| Mode | Behavior |
| --- | --- |
| Cold | Reset the dedicated cache before each measured sample. |
| Warm | Run one unmeasured preparation, then the declared samples. |
| No-change | Bind one exact source state without changing it. |
| Incremental | Measure an already prepared source state; Octet does not edit it. |

Different modes are incomparable.

## Performance comparison

The core takes the median of retained successful samples without removing outliers:

| Result | Condition |
| --- | --- |
| `incomparable` | Required workload, command, mode, source, or environment identities differ. |
| `inconclusive` | Samples fail, counts are too small, or spread exceeds the uncertainty policy. |
| `stable` | The difference stays within the practical threshold. |
| `improved` / `regressed` | A comparable difference crosses that threshold. |

## Allocation observations

Each observation binds allocator instrumentation, workload, interval markers, and scope. A zero-allocation claim fails on any allocation event or allocated byte within that interval; it says nothing about other intervals or builds.

## LLVM copy-site census

The scanner reads a bounded capability-relative LLVM artifact and records `call`/`invoke` sites for `llvm.memcpy`, with compiler, target, and optimization identities. Declarations are excluded. Only decimal literal lengths are exact; unresolved operands remain `unknown`. Static sites are not runtime counts.

## Signal oracle

The checked corpus combines synthetic cases and an immutable Bounded Exec selection. Independent oracle rows bind case/source identities, expected lint/location/outcome, and reviewer role/rationale. Duplicate, contradictory, stale, or incomplete rows fail before alignment computes true/false positives, false negatives, expected/unexpected suppressions, and inconclusive cases.

## Cross-tool experiment

`standards/benchmark/experiment-profiles.ncl` and its generated JSON define a separate opt-in architecture, assurance, and adoption comparison. The performance rail still requires equal commands and arguments.

Before reading candidate output, the profile fixes tasks/applicability, corpora, expected outcomes and reviewers, tool/source/configuration pins, adoption/sample plans, dependency differences, unavailable metrics, and negative controls.

The compiling architecture corpus in `standards/benchmark/corpus/` covers dependency boundaries, reexports/aliases, macros, conditional compilation, trait/method references, workspace binaries, and empty scope, with compliant and violating variants. `standards/benchmark/assurance/` covers stale evidence, changed policy, missing execution, invalid proof/source linkage, and a valid control.

Evaluate retained observations:

```bash
cargo octet benchmark experiment \
  --profile octet-cross-tool-architecture-v1 \
  --input standards/benchmark/benchmark-experiment-observations.json \
  --artifact-dir artifacts/benchmark-experiment
```

Probe tools and run declared adoption commands:

```bash
cargo octet benchmark experiment \
  --profile octet-cross-tool-architecture-v1 \
  --execute \
  --workspace-root standards/benchmark/corpus \
  --artifact-dir artifacts/benchmark-experiment
```

Execute mode retains missing tools as `unavailable` or `unsupported`. Case observations remain `unparsed` until a reviewed finding parser exists. Both modes use the same result DTOs.

The shipped outputs are `standards/benchmark/benchmark-experiment.json` and `benchmark-experiment-report.md`, with retained input `benchmark-experiment-observations.json`. Verify without rerunning tools:

```bash
cargo octet benchmark experiment \
  --verify \
  --artifact standards/benchmark/benchmark-experiment.json
```

Verification recomputes comparisons from the bound profile and observations, including adoption, provenance, and every negative control. It rejects stale identities, renamed or stale oracles, noncompiling violations counted as detections, hidden scope/toolchain/cache differences, dropped timeouts, unsupported cases counted as clean, and claims of complete Rust coverage.

Precision and recall use only declared comparable subsets. Unsupported, unavailable, timed-out, failed, unparsed, disputed, incomparable, and empty-scope cases remain visible outside those denominators. Architecture, assurance, and adoption results stay separate.

The ignored `regenerate_experiment_artifacts` test generates the shipped artifact. Architecture and assurance observations are deterministic fixtures. Clean-consumer Clippy adoption rows are bounded local measurements when Clippy is available; otherwise they are marked unavailable. Semgrep, CodeQL, cargo-pup, ArchUnitRust, cargo-vet, and unusable cargo-deny were unavailable in the fixture environment. `bounded-exec@44eb74eb` is the immutable real-consumer selection; it is not checked out here and has no measured timing.

## Artifacts and replay

Collection writes `benchmark-baseline-samples.json`, `benchmark-candidate-samples.json`, `benchmark-allocations.json`, `benchmark-copy-sites.json`, `benchmark-signal-oracle.json`, `benchmark-signal-findings.json`, and `benchmark-projection.json`.

The receipt binds their BLAKE3 identities; provenance links the projection to its six raw parents. `cargo octet artifact verify` remeasures the bytes and reproduces the projection from those parents and the checked profile. Stale links or unreproducible observations fail verification.

## Public claims

A public metric must bind its projection identity, corpus, environment, sample range, and interpretation boundary. Stale projection identities fail validation.

## Evidence boundary

<!-- r[impl octet.benchmark_evidence.boundary] -->
<!-- r[impl octet.benchmark_evidence.public_claims] -->

Receipts are `transcript_assertion` evidence for the selected samples and corpus. They establish neither universal performance nor corpus representativeness, formal proof, whole-program correctness, or release eligibility.
