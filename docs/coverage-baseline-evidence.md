# Coverage baseline evidence

The optional cargo-llvm-cov rail compares instrumented execution counts. Starter `cargo octet check` does not run it.

## Profile

`cargo-llvm-cov-octet-lib` pins cargo-llvm-cov `0.8.3` from nixpkgs, Rust `nightly-2026-03-21` with `llvm-tools-preview`, and the all-features `cargo-octet` library. Fixed offline arguments measure line, branch, function, and region counts, with process bounds, basis-point thresholds, equal denominators, and no regression.

Profile identity: `b3:67ed0ffcd6a2d5a5561bb014fc99fa58a5234ed56b5a8a5cce52db722bca932c`. The arguments include `--branch`; a zero branch total fails with a diagnostic naming that flag.

## Import

Supply native current/baseline reports and a bounded source manifest:

```console
cargo octet evidence collect \
  --rail coverage-baseline \
  --profile cargo-llvm-cov-octet-lib \
  --config standards/coverage/profiles.json \
  --input target/coverage-current.json \
  --baseline evidence/coverage-baseline.json \
  --external-report evidence/coverage-source-manifest.json \
  --workspace-root . \
  --artifact-dir artifacts/coverage
```

The first baseline may be a native report; Octet wraps it with profile and source-manifest identities. For later comparisons, retain `coverage-current-envelope.json`, which includes raw report text and collection identities.

## Run

Replace `--input` with `--run`:

```console
cargo octet evidence collect \
  --rail coverage-baseline \
  --profile cargo-llvm-cov-octet-lib \
  --config standards/coverage/profiles.json \
  --baseline evidence/coverage-baseline-envelope.json \
  --external-report evidence/coverage-source-manifest.json \
  --workspace-root . \
  --run \
  --artifact-dir artifacts/coverage
```

The shell uses Bounded Exec at `44eb74eb639194665ee820562d5b2ce2c3ff6a94`, solely for bounded process execution. It clears the environment; Nix supplies exact Cargo/provider paths, vendor configuration, and runtime libraries. The profile owns argv; `--command` is rejected.

## Comparison

Accepted `llvm.coverage.json.export` versions are `2.0.1` and `3.1.0`; the pinned provider emits `3.1.0`. Decisions use native counts, ignoring producer percentages. Display percentages floor integer basis points; threshold/regression decisions use exact cross multiplication.

Baseline/current must match profile, provider closure, Rust toolchain, LLVM component, source scope, path policy, and source identity. Changed denominators fail and remain visible.

## Artifacts

The bundle adds `coverage-source-manifest.txt`, `coverage-current-native.json`, `coverage-current-envelope.json`, `coverage-baseline-envelope.json`, and `coverage-comparison.json`. Receipts/provenance bind their BLAKE3 identities; validation remeasures bytes and recalculates the comparison.

## Non-claims

Counts establish instrumented execution, not behavioral/path correctness, test completeness, formal proof, whole-program correctness, or release eligibility. The source-manifest hash binds supplied bytes without establishing that every source file is included.
