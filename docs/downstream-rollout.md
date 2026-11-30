# Downstream rollout kit

Use the [consumer guide](consumer-guide.md) for setup. This page covers choosing
an initial scope, classifying findings, and promoting checks into CI.
[Archived rollout evidence](downstream-rollout-evidence.md) records the Aspen
examples.

## Active path: first-class consumer integration

### Rust workspaces

Copy `templates/dylint.toml`, choose an owned production crate, and check in
runner metadata:

```toml
[workspace.metadata.octet]
default_scope = ["-p", "your-core-crate"]
cargo_check_args = ["--lib"]
```

Prepare and review `Cargo.lock`, then run
`cargo octet check --artifact-dir artifacts/octet` and
`cargo octet artifact verify --artifact-dir artifacts/octet`. Repository helpers
should delegate to this runner.

### Nix workspaces

Use the pinned `x86_64-linux` runner described in the
[consumer guide](consumer-guide.md#supported-entry-points). Consumer flake checks
call `lib.mkConsumerCheck` with an immutable Octet input and committed lockfile.
Use a reviewed local checkout for development:

```bash
nix run path:/path/to/octet#cargo-octet -- check
```

## Starter rollout profiles

These are rollout recipes, not `--profile` values. The latter select
[strict Rust profiles](strict-rust-profiles.md).

### Smoke profile

Check one owned production crate with `cargo octet check -p your-core-crate -- --lib`.
The runner disables dependency linting. Start with
`ambient_clock`, `compound_assertion`, `contradictory_time`, `explicit_defaults`,
`unbounded_channel`, `usize_in_public_api`, and `negated_predicate`. Finish when
the runner works end to end and an owner has classified every finding.

### Boundary-first profile

Use the same seven families across 2–4 owned production crates. Their initial
promotion came from the archived Aspen samples; measure the signal in your own
scope before making them a gate.

### Inventory-only profile

Check one family in one package slice. Start noisy or newly introduced families
here: `ignored_result`, `no_unwrap`, `no_panic`, `no_todo`,
`unchecked_narrowing`, `unbounded_loop`, and new core-effect checks. Record
actual defects, justified boundaries, precision gaps, and cleanup owners.

For `raw_bool_parameter`, migrate owned APIs to domain types. Only a narrow,
owned compatibility expectation can preserve a fixed external contract;
baselines and warning-only runs do not satisfy strict activation. See
[boolean API modeling](boolean-api-modeling.md).

## Profile-to-config mapping

Set package scope in `default_scope` or explicit `cargo octet check -p ...`
arguments. Set lint selection and severity in consumer-owned `dylint.toml`.

- Missing `disabled_lints` and `lint_levels` mean empty collections.
- Unknown keys/names and invalid levels warn and are ignored.
- `disabled_lints` prevents registration and wins over configured/source levels.
- Explicit levels in `DYLINT_RUSTFLAGS` override `lint_levels`.
- Strict profiles impose their own required-lint floor.

For an exact starter set, disable every other default-warning or default-deny
lint using the current [lint reference](lint-reference.md). Allow-by-default
lints remain off unless raised. Recheck that selection when upgrading Octet;
a copied list becomes stale when new lints ship.

Nominal-domain rollout has an additional control:

```toml
[octet]
nominal_domain_mode = "inventory"
```

`inventory` reports exact findings and suffix candidates, capping configured
denies at `warn` for `primitive_domain_alias`, `raw_domain_value`, and
`newtype_invariant_bypass`. `warn` reports exact findings only. Promote to `deny`
after reviewing positive, negative, compatibility, bypass, compile-fail, and
pilot evidence. Suffix candidates never fail a build; they are skipped when
an explicit command-line deny raises the effective lint level above `warn`.

### breaking-change: migrate `todo!()` escapes from `no_panic` to `no_todo`

`no_todo` owns production `todo!()`. `no_panic` covers `panic!()`,
`unimplemented!()`, and `unreachable!()`. Migrate justified stub expectations
or allows from `no_panic` to `no_todo`, including bare and `tigerstyle::` forms.

### Smoke or boundary-first config example

After selecting the seven starter families with `disabled_lints`, use
`lint_levels` for explicit severity overrides:

```toml
[octet.lint_levels]
ambient_clock = "warn"
compound_assertion = "warn"
```

This fragment changes two levels; it does not disable other lints. Smoke and
boundary-first differ in package scope.

### Inventory-only config example

To inventory `no_unwrap`, remove it from `disabled_lints`, disable the other
warning/deny families for that scoped run, and set:

```toml
[octet.lint_levels]
no_unwrap = "warn"
```

Promote a family by retaining it in the enabled set and raising its level when
the classified residual findings are acceptable.

## Promotion checklist for adding crates or packages

Before widening the default scope, require a reproducible runner command,
classified findings with owners, documented configuration exceptions and cleanup
triggers, and a saved targeted rerun. Broad source suppressions must not hide
the remaining debt.

## Phase-2 widening playbook

Choose one deferred package, inventory its findings, separate shell-boundary
fixes from core changes, and rerun that package. Then widen the default scope
and save both targeted and default-run artifacts. The
[Aspen phase-2 archive](downstream-rollout-evidence.md#current-widened-reference-aspen-phase-2)
records one example.

## Consumer-owned `dylint.toml`

Keep thresholds, allowlists, per-lint controls, and exception rationale in the
consumer's config. Use bare lint names such as `no_unwrap` as config keys;
source attributes use `tigerstyle::no_unwrap` or domain groups such as
`tigerstyle::safety`. Record what cleanup would remove each override.

## Standalone raw-rustc tool attrs

Standalone files and raw-rustc UI fixtures need the supported nightly toolchain
and this prelude for tool-scoped attributes:

```rust
#![feature(register_tool)]
#![register_tool(tigerstyle)]
```

## `ambient_clock` boundary playbook

### Pattern: timeout -> deadline conversion helper

Capture time in the shell and pass it into core logic:

```rust
fn deadline_from(now: Instant, timeout: Duration) -> Instant {
    now + timeout
}

#[allow(tigerstyle::ambient_clock, reason = "RPC boundary owns deadline capture")]
fn rpc_deadline(timeout: Duration) -> Instant {
    deadline_from(Instant::now(), timeout)
}
```

### Pattern: elapsed-time measurement in worker or retry code

Core functions receive `started_at`, `now`, or `elapsed`. A shell worker may
read time under a narrow, justified item-level allowance.

### Pattern: repeated `Instant::now()` checks inside wait loops

Keep clock reads in the function that owns polling, retry, or scheduling. Its
allowance must name that responsibility; do not suppress a whole crate or a
module of unrelated helpers.

### Relationship to `contradictory_time`

If a function already accepts a time value, use it instead of reading the clock
again.

## Advisory lint promotion evidence gate

Before promoting an allow-by-default lint, save the command, raw/accepted/fixed/
residual counts, suppression compatibility evidence, representative remediation,
rollback path, and a `ready`, `deferred`, or `blocked` decision. Zero findings
in a small sample alone are insufficient. See the
[archived advisory review](../.cairn/archive/2026-07-03-promote-advisory-lints-with-evidence/evidence/advisory-candidate-summary.md)
for recorded decisions and the [lint reference](lint-reference.md) for current
levels.

## High-noise lint promotion playbook

For indexable lints, use named `indexable_lint_exceptions` classes. Explain why
each exception preserves searchability and what would remove it. Report raw,
excepted, accepted, fixed, and residual counts before promotion; see the
[indexable signal summary](indexable-lint-signal-summary.md).

### Inventory expectations by family

| Family | Classify before promotion |
| --- | --- |
| `ignored_result` | Propagated errors, explicit best-effort cleanup, precision gaps |
| `no_unwrap` | Production panic paths, bootstrap assumptions, generated/test code |
| `no_panic` | Intentional abort boundaries and states not yet encoded in types |
| `no_todo` | Unfinished work and stale `no_panic` stub exceptions |
| `unchecked_narrowing` | Proven bounds, protocol/FFI contracts, truncation risk |
| `unbounded_loop` | Event loops, cancellable workers, bounded retries, runaway retries |

### Narrow allow rules

An allowance must identify one exceptional boundary or proof obligation, name
its reason, and remain in the inventory for review. Do not hide rollout debt
with crate-wide allowances, environment flags, or undocumented wrappers.

## Evidence and historical replay

See [downstream rollout evidence](downstream-rollout-evidence.md) for archived
Aspen counts, configuration, wrappers, and replay commands.
