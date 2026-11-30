# Octet adoption story

Octet checks existing Rust workspaces for explicit failure handling, bounded
resources, deterministic core boundaries, and other project policies. Use it
when those rules need a repeatable CI gate and reviewable artifacts.

## Checked path promise

Check in the consumer's `dylint.toml` and `[workspace.metadata.octet]` scope, run
`cargo octet check`, then verify the saved artifacts before promotion. Start
with a small package set and warning-level inventory; promote lint families
when their findings are understood.

## How it works

| Surface | Use | Review output |
| --- | --- | --- |
| Dylint checks | Detect covered Rust source patterns | Named findings in stderr, JSONL, or SARIF |
| Nickel policies | Check declared project rules | Policy IDs and validation results |
| Artifact bundles | Save the command, result, scope, and provenance | `status.json`, `summary.txt`, findings, and `provenance.jsonl` |
| Optional proof rails | Run a configured verifier for a declared property | Source-bound receipts and proof cards |
| Artifact verification | Check saved identities and bundle consistency | Verification result |

The default check supplies static and policy evidence. Formal proof requires a
separate proof rail and applies only to its declared property and bindings.

## Built with Octet case-study format

A case study needs the source revision, checked scope, command, configuration,
artifact path, outcome, and remaining review boundary. Public metrics also need
the environment and raw measurements.

### Built with Octet: Aspen phase-1 starter rollout

The [phase-1 archive](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/)
records Aspen commit `909e5e9fa` checking `aspen-time`, `aspen-hlc`, and
`aspen-core`. Its [default run](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/evidence/aspen-default-run.txt)
produced six findings, all `ambient_clock`. The
[rollout notes](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/rollout-notes.md)
and [validation counts](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/evidence/validation-counts.txt)
preserve the configuration and result. This is evidence for that archived
starter scope; see [downstream rollout evidence](downstream-rollout-evidence.md)
for later rollout records.

## Before and after examples

See the [first checked Rust patch](examples/first-checked-rust-patch/README.md)
for a complete walkthrough.

### `unchecked_division`: zero guard before division

```rust
fn average(total: u64, count: u64) -> Result<u64, &'static str> {
    if count == 0 {
        return Err("count must be non-zero");
    }
    Ok(total / count)
}
```

A zero guard turns a possible division panic into a recoverable error.

### `unchecked_narrowing`: checked conversion at an API edge

Replace `len as u32` with `u32::try_from(len)` and handle the conversion error.

### `unbounded_channel` and `unbounded_collection_growth`: resource boundary

Replace `tokio::sync::mpsc::unbounded_channel()` with
`tokio::sync::mpsc::channel(config.command_queue_capacity)`. Choose the capacity
and define how callers handle backpressure.

### `ambient_clock`: shell/core split

Pass time into core logic:

```rust
fn expire_at(now: std::time::Instant, ttl: std::time::Duration) -> std::time::Instant {
    now + ttl
}
```

The shell reads the clock; the core receives the value.

### `public_unsafe_api`: safe wrapper or documented exception

Prefer a safe public API with a narrow private unsafe implementation. If the
API must export caller obligations, record its invariant, exception rationale,
and required evidence in an
[unsafe-boundary record](rust-idiom-guidance.md#unsafe-trusted-boundary-records).

### `ignored_result`: explicit error propagation

Replace `let _ = writer.flush();` with `writer.flush()?;`, handle the error
locally, or document why it can be discarded.

## Terminal-first quickstart

Follow the [consumer setup](consumer-guide.md#quick-start) to install the pinned
runner and configure scope, then run:

```bash
cargo octet check --artifact-dir artifacts/octet --output-format sarif
cargo octet artifact verify --artifact-dir artifacts/octet
```

Review the findings and `status.json`. Warnings alone can exit successfully;
choose the deny policy before treating the command as a release gate.

## FAQ

### Why not just Clippy?

Use both. Octet adds project policies, lint families such as ambient clock
boundaries, and artifact/proof receipts. Clippy findings remain independent
compiler evidence.

### What does Octet prove?

A check records which selected checks ran and their results. `cargo octet prove`
can produce `formal_proof` evidence for a configured property, verifier,
source/proof binding, and artifact identity.

### What does Octet not prove?

A clean run does not establish whole-program correctness, certification,
business-domain validity, or performance.

### Why Dylint or nightly?

Several checks use compiler internals. Pin the Octet revision and use its Nix
runner to keep the compiler and Dylint library compatible.

### What data leaves my repository?

Octet runs locally or in consumer CI and writes local artifacts. It requires no
Octet-operated upload service; consumers control CI logs and artifact storage.

### How do we handle starter-profile noise?

Inventory findings, classify exceptions and debt, then promote one lint family
at a time. See the [rollout kit](downstream-rollout.md).

### When should we use `cargo octet prove`?

When a scoped property has a verifier configuration or proof card that needs
validation. See [the proof command](consumer-guide.md#3a-optional-formal-proof-rails).
