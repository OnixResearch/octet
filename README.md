# Octet

Octet adds 77 Dylint lints to Rust's `cargo check`, with configurable policies,
architecture checks, and JSON Lines or SARIF output for CI.

Use it to catch unchecked failures, unbounded resources, and effects leaking
into core logic. Start with one crate, baseline existing warnings, and tighten
rules as you fix them. Saved results let reviewers inspect findings and verify
that the artifacts are intact.

## Before and after

These examples use Rust 2021 or later. Each fix addresses the named lint;
other enabled rules still apply.

### Handle division by zero — `unchecked_division`

**Before:** a zero count panics.

```rust
pub fn average_bytes(total_bytes: u64, count: u64) -> Option<u64> {
    Some(total_bytes / count)
}
```

**After:** a zero count returns `None`.

```rust
pub fn average_bytes(total_bytes: u64, count: u64) -> Option<u64> {
    total_bytes.checked_div(count)
}
```

### Reject oversized values — `unchecked_narrowing`

**Before:** the cast silently truncates values above `u32::MAX`.

```rust
pub fn encode_count(count: u64) -> Result<u32, std::num::TryFromIntError> {
    Ok(count as u32)
}
```

**After:** the caller receives a conversion error.

```rust
pub fn encode_count(count: u64) -> Result<u32, std::num::TryFromIntError> {
    u32::try_from(count)
}
```

### Make time an input — `ambient_clock`

**Before:** the decision reads the clock itself.

```rust
pub fn is_expired(deadline: std::time::Instant) -> bool {
    std::time::Instant::now() >= deadline
}
```

**After:** callers supply time, so tests can repeat the same decision.

```rust
pub fn is_expired(
    deadline: std::time::Instant,
    now: std::time::Instant,
) -> bool {
    now >= deadline
}
```

Review the remaining clock read at the application boundary; `ambient_clock`
still checks it. See [more before-and-after examples](docs/adoption-story.md#before-and-after-examples)
for bounded queues, safe APIs, and error propagation.

<a id="quick-start"></a>

## Get started

Requires **Nix with flakes on `x86_64-linux`**. The package includes the pinned
Rust compiler and lint tooling.

```bash
git clone https://github.com/OnixResearch/octet.git
cd octet
export OCTET_CHECKOUT="$PWD"
nix build .#cargo-octet
export PATH="$PWD/result/bin:$PATH"
```

In the **Rust workspace you want to check**, create `dylint.toml`:

```toml
[octet]

[octet.lint_levels]
unchecked_division = "deny"
```

Add or merge this into its `Cargo.toml`, replacing `your-crate` with a package name:

```toml
[workspace.metadata.octet]
default_scope = ["-p", "your-crate"]
cargo_check_args = ["--lib", "--locked"]
```

Use `default_scope = ["--workspace"]` to check every workspace library.
Prepare `Cargo.lock` before checking. If it is missing, generate it from the
consumer workspace:

```bash
nix develop "path:$OCTET_CHECKOUT" -c cargo generate-lockfile
```

Run:

```bash
cargo-octet check
```

`cargo-octet` is also available as `cargo octet` when Cargo is on `PATH`.
The [configuration template](templates/dylint.toml) covers thresholds, core
scopes, and per-lint settings.

## Common commands

```bash
# Check another package, or every workspace target.
cargo-octet check -p your-crate
cargo-octet check --workspace -- --all-targets --locked

# Save findings as JSON Lines and verify the saved bundle.
cargo-octet check --output-format json --artifact-dir target/octet
cargo-octet artifact verify --artifact-dir target/octet

# Reject new findings while retaining reviewed existing warnings.
cargo-octet check --write-baseline octet-baseline.json
cargo-octet check --baseline octet-baseline.json

# Apply a stricter policy.
cargo-octet check --profile robust
```

Arguments after `--` replace the configured Cargo arguments, so include
`--locked` and the targets you need. Fix denied errors before capturing a
baseline; baselines do not suppress errors. Use `--output-format sarif` for SARIF.

Check exits: **0** clean or warnings, **1** lint/policy failure, **2** setup or
Cargo failure. `artifact verify` checks saved evidence; it does not rerun the
analysis or mean the code passed.

## Checks

| Domain | Lints |
| --- | ---: |
| safety | 27 |
| naming | 9 |
| performance | 2 |
| structure | 21 |
| purity | 16 |
| concurrency | 2 |

Some rules are opt-in. Configuration uses bare lint names; Rust attributes use
`tigerstyle::<lint>` and groups use `tigerstyle::<domain>`.
See the [lint reference](docs/lint-reference.md) for individual rules.

## Documentation

- [Consumer guide](docs/consumer-guide.md): configuration, baselines, CI, and external analysis tools.
- [Strict profiles](docs/strict-rust-profiles.md): `robust`, `bounded-systems`, and `deterministic-core`.
- [Architecture policy](docs/project-architecture-policy.md): enforce domain, application, and adapter boundaries.
- [Requirements contracts](docs/requirements-contracts.md): verify retained evidence, including proof decks located relative to a producer output via `--artifact-base`.
- [Proof workflows](docs/trust-boundary-evidence.md#verus-proof-path-lane) and [proof scope](docs/proof-implementation-gap.md): connect selected properties to evidence.
- [Contributing](CONTRIBUTING.md) and [source guide](docs/contributor-guide.md).

<!--
r[verify octet.evidence_provenance.evidence_chain_handoff.projection]
r[verify octet.evidence_provenance.evidence_chain_handoff.positive]
r[verify octet.evidence_provenance.evidence_chain_handoff.validation]
r[verify octet.evidence_provenance.valence_export.boundary_hardened.visible]
-->

## References

Octet draws on [Tiger Style](https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md),
TigerBeetle's engineering guide, particularly explicit control flow, bounded
resources, and deliberate error handling. See also [Evermeta](https://evermeta.io/).
The [lint reference](docs/lint-reference.md) defines which Rust patterns Octet checks.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option (`MIT OR Apache-2.0`). See [NOTICE](NOTICE) and
[third-party notices](THIRD_PARTY_NOTICES.md) for attribution.
