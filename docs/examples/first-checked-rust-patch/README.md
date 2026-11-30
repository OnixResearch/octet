# First checked Rust patch

Run the packaged Octet RC against a fresh Rust crate, fix a denied division, verify its saved evidence, and test tamper detection. The supported setup is Nix on `x86_64-linux`.

The [published RC](../../release-candidate.md) selects `4aba4019f77f95cb9c3e25ff27964898d708cef0`. This page describes the capture procedure; the release record holds the observed results.

## Run the complete capture

Run [`tools/public-release-smoke.py`](../../../tools/public-release-smoke.py) from the Octet checkout. Prerequisites: Python 3.9+, Git, `b3sum`, Nix with flakes, and the matching release devshell's Nix-store Cargo executable.

Set `OCTET_CARGO` to that Cargo path and use the full source pin:

```bash
: "${OCTET_CARGO:?set the matching Nix-store cargo path}"
OCTET_PUBLIC_FLAKE=github:OnixResearch/octet/4aba4019f77f95cb9c3e25ff27964898d708cef0#cargo-octet
capture_parent=$(mktemp -d /tmp/octet-public-smoke.XXXXXXXX)
python3 tools/public-release-smoke.py \
  --flake "$OCTET_PUBLIC_FLAKE" --cargo "$OCTET_CARGO" \
  --output "$capture_parent/capture" --downstream valence
```

The helper rejects tags, branches, short revisions, mutable paths, and other repositories. To use an already-built package, replace `--flake` with `--runner "$OCTET_RUNNER"`, where the runner is the matching `/nix/store/.../bin/cargo-octet`. Retain its source/build receipt; the store path and version alone do not bind it to public source.

Each invocation needs a new output directory. The helper isolates home, Cargo/Rustup/XDG roots, temporary files, and targets; clears ambient tool flags and credentials; and rejects inherited ancestor `.cargo/config` files. It requires Nix-store executable paths and retains captures on failure. Omitting `--cargo` selects the Nix-store Cargo on `PATH`.

## What the fresh consumer actually checks

The helper creates a standalone crate, generates its lockfile offline, and commits source, manifest, policy, and lockfile before checking with `--locked`. Octet restores and rejects lockfile creation or mutation, so prepare a consumer's lockfile before running checks.

The consumer policy promotes just this lint; other defaults remain active:

```toml
[octet]

[octet.lint_levels]
unchecked_division = "deny"
```

The first function divides without guarding zero:

```rust
pub fn average_bytes(total_bytes: u64, completed_operations: u64) -> u64 {
    total_bytes / completed_operations
}
```

That check must exit **1** with an error-level `unchecked_division` and no other error-level finding. The helper then commits this fix under unchanged scope/configuration:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AverageBytesError {
    NoCompletedOperations,
}

pub fn average_bytes(
    total_bytes: u64,
    completed_operations: u64,
) -> Result<u64, AverageBytesError> {
    if completed_operations > 0 {
        Ok(total_bytes / completed_operations)
    } else {
        Err(AverageBytesError::NoCompletedOperations)
    }
}
```

The fixed check must exit **0** with zero selected division findings. Other warnings remain visible; no baseline or suppression makes the fix pass.

## Real independent downstream inventory

`--downstream valence` clones public [Valence revision `e250f498a86ac1e62266b8df749ade021a4b4043`](https://github.com/OnixResearch/valence/tree/e250f498a86ac1e62266b8df749ade021a4b4043) and uses its owned scope:

```text
-p valence-shared-identity-pilot -- --lib --locked
```

The helper preserves tracked source, manifest, lockfile, and policy. Anonymous `cargo fetch --locked` must acquire the complete committed graph, including its Radicle-hosted schema dependency. Acquisition failure, or an Octet exit of **1** or **2**, fails this warning-only inventory. Findings are retained rather than hidden.

Omitting `--downstream valence` leaves downstream use untested. Use the complete command for release capture.

## Inspect and independently verify the evidence

Rust-emitted bundles live under `capture/bundles/fresh-bad`, `fresh-fixed`, and `valence-warning-inventory`. They contain `command.txt`, `status.json`, `summary.txt`, `results.jsonl`, and `provenance.jsonl`. The helper compares process/status counts with findings and captured stdout.

`capture/commands/` retains argv, working directory, exits, stdout, and stderr. `environment.txt` records launch inputs; `operator.log` records identities, counts, and passed assertions. These logs accompany the native bundles.

The helper verifies every original bundle. To repeat one verification:

```bash
: "${OCTET_RUNNER:?use the packaged runner recorded in operator.log}"
BUNDLE="$capture_parent/capture/bundles/fresh-fixed"
"$OCTET_RUNNER" artifact verify --artifact-dir "$BUNDLE" --output-format json
```

An original must exit **0**, report `valid`, and remain unchanged. The helper adds JSON whitespace to a separate copy of `results.jsonl`; verification must exit **1** with that file's hash mismatch. A parser failure alone does not satisfy the tamper test.

Check exits are **0** for clean/warning-only, **1** for denied findings, and **2** for setup/configuration/Cargo failures. The capture helper succeeds only when all requested assertions—including expected failing commands—pass. Do not mask its exit with `|| true`.

## Claim boundaries

The capture demonstrates selected lint behavior and artifact integrity for its recorded source/scope. It does not authenticate a signer, prove program correctness, or replace release qualification. Continue with the [consumer guide](../../consumer-guide.md) for normal configuration and CI use.
