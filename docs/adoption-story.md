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

These Rust 2021+ pairs address the named warning-level lints. Other enabled rules still
apply; lint levels can be promoted to `deny`. See the
[first checked Rust patch](examples/first-checked-rust-patch/README.md) for an
end-to-end capture with a denied finding and verified artifacts.

### `unchecked_division`: zero guard before division

**Before:** returning `Result` does not prevent division by zero.

```rust
pub fn average(total: u64, count: u64) -> Result<u64, &'static str> {
    Ok(total / count)
}
```

**After:** reject zero before evaluating the division.

```rust
pub fn average(total: u64, count: u64) -> Result<u64, &'static str> {
    if count == 0 {
        return Err("count must be non-zero");
    }
    Ok(total / count)
}
```

Zero now returns an error. Nonzero inputs retain the same integer-division
result. See the [division fixtures](../ui_tests/unchecked_division.rs).

### `unchecked_narrowing`: checked conversion at an API edge

**Before:** the cast can discard high bits.

```rust
pub fn encode_count(count: u64) -> Result<u32, std::num::TryFromIntError> {
    Ok(count as u32)
}
```

**After:** reject values that cannot fit.

```rust
pub fn encode_count(count: u64) -> Result<u32, std::num::TryFromIntError> {
    u32::try_from(count)
}
```

The signature stays the same; oversized inputs now return `Err`. See the
[narrowing fixtures](../ui_tests/unchecked_narrowing.rs).

<a id="unbounded_channel-and-unbounded_collection_growth-resource-boundary"></a>

### `unbounded_channel`: bounded queue

**Before:** queue setup imposes no capacity limit.

```rust
pub fn message_queue() -> (
    std::sync::mpsc::Sender<u8>,
    std::sync::mpsc::Receiver<u8>,
) {
    std::sync::mpsc::channel()
}
```

**After:** give the queue an explicit capacity.

```rust
pub fn message_queue() -> (
    std::sync::mpsc::SyncSender<u8>,
    std::sync::mpsc::Receiver<u8>,
) {
    const MESSAGE_QUEUE_CAPACITY: usize = 64;
    std::sync::mpsc::sync_channel(MESSAGE_QUEUE_CAPACITY)
}
```

Choose capacity for the workload. The sender type changes to `SyncSender`;
its `send` waits when full;
`try_send` lets callers handle backpressure explicitly. This addresses
`unbounded_channel`; other collections need their own bounds. Reserving a
`Vec` with `with_capacity` does not impose a maximum length. See the
[channel fixtures](../ui_tests/unbounded_channel/unbounded_channel.rs).

### `ambient_clock`: shell/core split

**Before:** the decision depends on when it runs.

```rust
pub fn is_expired(deadline: std::time::Instant) -> bool {
    std::time::Instant::now() >= deadline
}
```

**After:** the same inputs produce the same decision.

```rust
pub fn is_expired(
    deadline: std::time::Instant,
    now: std::time::Instant,
) -> bool {
    now >= deadline
}
```

Callers must now supply `now`. Capture it at a reviewed application boundary;
that clock read still triggers `ambient_clock` and may need a narrow justified
exception. Replacing `now()` with `elapsed()` would still read the clock.
See the [clock fixtures](../ui_tests/ambient_clock.rs).

### `public_unsafe_api`: safe wrapper or documented exception

**Before:** callers must uphold a raw pointer's validity.

```rust
pub unsafe fn first_byte(data: *const u8) -> u8 {
    // SAFETY: the caller must provide a valid, readable byte.
    unsafe { *data }
}
```

**After:** a borrowed slice carries validity and length information.

```rust
pub fn first_byte(data: &[u8]) -> Option<u8> {
    data.first().copied()
}
```

Empty input returns `None`; migrate callers to the new signature. If an
external ABI requires the unsafe API, document its obligations in an
[unsafe-boundary record](rust-idiom-guidance.md#unsafe-trusted-boundary-records).
See the [public unsafe API fixtures](../ui_tests/public_unsafe_api.rs).

### `ignored_result`: explicit error propagation

**Before:** the function reports success even if the write fails.

```rust
pub fn write_message(
    writer: &mut impl std::io::Write,
    bytes: &[u8],
) -> std::io::Result<()> {
    let _ = writer.write_all(bytes);
    Ok(())
}
```

**After:** propagate the write error to the caller.

```rust
pub fn write_message(
    writer: &mut impl std::io::Write,
    bytes: &[u8],
) -> std::io::Result<()> {
    writer.write_all(bytes)?;
    Ok(())
}
```

The signature stays the same; failed writes now return `Err`. This handles
write errors without making a persistence claim. See the
[result-handling fixtures](../ui_tests/ignored_result.rs).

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

Several checks use compiler internals (`rustc_private`). Octet probes compiler
capabilities at build time (`build.rs` + `src/rustc_compat.rs`) so the lint
library and driver build on both current stable Rust (`1.100.1+` via `rustc-dev`
and `RUSTC_BOOTSTRAP=1` at build time only) and `nightly-2026-12-18`. Use
`nix run .#cargo-octet -- check` (default nightly) or
`nix run .#cargo-octet-stable -- check` (stable) to keep the compiler and Dylint
library matched.

### What data leaves my repository?

Octet runs locally or in consumer CI and writes local artifacts. It requires no
Octet-operated upload service; consumers control CI logs and artifact storage.

### How do we handle starter-profile noise?

Inventory findings, classify exceptions and debt, then promote one lint family
at a time. See the [rollout kit](downstream-rollout.md).

### When should we use `cargo octet prove`?

When a scoped property has a verifier configuration or proof card that needs
validation. See [the proof command](consumer-guide.md#3a-optional-formal-proof-rails).
