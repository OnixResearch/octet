# Octet

**Check Rust code against explicit engineering rules, and keep the evidence behind the result.**

Octet is a policy checker and evidence toolkit for Rust systems code. Its Cargo
runner applies custom compiler lints to your workspace, reports findings in the
terminal or CI, and saves artifacts that another tool or reviewer can inspect.
Optional workflows add architecture checks, source-change tracking, external
analysis results, and scoped formal proofs.

The rules draw on Tiger Style: handle failures explicitly, bound resource use,
keep domain logic separate from effects, and make APIs and exceptions easy to
review. You choose the crates, configuration, and enforcement level. The same
checks apply to code written by people or coding agents.

## Why use it?

- **Make engineering rules executable.** Catch patterns such as unchecked
  division and narrowing, ignored results, unbounded channels, discarded task
  handles, and ambient clock access in a declared core.
- **Introduce stricter standards gradually.** Start with one crate, review its
  warnings, retain a baseline, and reject new findings as the codebase improves.
- **Keep architecture boundaries enforceable.** Declare the roles of your
  domain, application, adapters, and composition root, then check selected
  dependencies, calls, construction sites, and effects against that policy.
- **Give reviewers and automation usable results.** Retain finding IDs, source
  locations, command arguments, status, and provenance instead of relying only
  on a CI log. Export JSON Lines or SARIF, and verify stored bundles later.
- **Track what supports a requirement.** Advanced workflows connect reviewed
  requirements to specific test, analysis, or proof artifacts and report missing
  or stale evidence.

Octet complements Rust's compiler, Clippy, and your tests. A passing check means
the selected policies passed for the recorded scope; the individual checks and
proof workflows have different guarantees.

## Quick start

The supported packaging path is **Nix with flakes enabled on `x86_64-linux`**.
The runner package supplies the pinned nightly Rust toolchain, Dylint driver,
lint library, and linker tools. Your project's dependencies must build with that
compiler. Stable-only Cargo installation and other platforms are outside the
supported release path.

### 1. Build the runner

```bash
git clone https://github.com/OnixResearch/octet.git
cd octet
export OCTET_CHECKOUT="$PWD"
nix build .#cargo-octet
./result/bin/cargo-octet --help
```

This README describes the current checkout. The examples use
`OCTET_CHECKOUT` to keep that same checkout selected when you move into another
workspace. Use `#cargo-octet` explicitly: the flake's default package is the lint
library.

For a published version, see [releases](https://github.com/OnixResearch/octet/releases)
and the [release record](docs/release-candidate.md). Pin the selected full commit
or a Nix lockfile in CI; a development checkout and a published release can
contain different code.

### 2. Configure a Rust workspace

Move to the **workspace you want to check**:

```bash
cd /path/to/your/rust/workspace
```

Create `dylint.toml` in its root. This example keeps the default checks and makes
unchecked division an error:

```toml
[octet]

[octet.lint_levels]
unchecked_division = "deny"
```

For defaults alone, use just `[octet]`. The commented
[configuration template](templates/dylint.toml) covers thresholds, core scopes,
allowlists, and per-lint levels.

Add or merge this table into the workspace's `Cargo.toml`, replacing
`your-core-crate` with an actual package name:

```toml
[workspace.metadata.octet]
default_scope = ["-p", "your-core-crate"]
cargo_check_args = ["--lib", "--locked"]
```

For a standalone package, the same table establishes its workspace metadata.
To check every workspace library, use `default_scope = ["--workspace"]`.

Prepare and review the consumer's `Cargo.lock` before checking. If it does not
exist, generate it with the matching toolchain:

```bash
nix develop "path:$OCTET_CHECKOUT" -c cargo generate-lockfile
```

Octet detects lockfile changes during a check, restores the previous state, and
reports an integration failure. Dependency updates belong in a separate,
reviewed step.

### 3. Check and retain the result

From the consumer workspace:

```bash
nix run "path:$OCTET_CHECKOUT#cargo-octet" -- \
  check --artifact-dir target/octet
```

Then verify the saved bundle:

```bash
nix run "path:$OCTET_CHECKOUT#cargo-octet" -- \
  artifact verify --artifact-dir target/octet
```

If the runner is installed in your environment, `cargo-octet check` is the same
entry point. With Cargo on `PATH`, you can also use `cargo octet check`; the
remaining examples use that form. You can always substitute the `nix run`
prefix above.

### 4. Understand a finding

With `unchecked_division = "deny"`, this function is rejected because the
divisor may be zero:

```rust
pub fn average_bytes(total_bytes: u64, completed_operations: u64) -> u64 {
    total_bytes / completed_operations
}
```

Make the failure case explicit:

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

The nonzero guard resolves this finding. Other enabled lints still apply. This
is the same bad/fixed pair used by the repository's
[packaged consumer smoke](tools/public-release-smoke.py).

## What gets checked?

Octet ships 77 Dylint lints across six domains. The
[full lint reference](docs/lint-reference.md) lists each rule, its default level,
configuration, and guidance.

| Domain | Count | Examples of what it checks |
| --- | ---: | --- |
| safety | 27 | Failure handling, arithmetic and division, bounds, loops, channels, unsafe APIs, and declared durability boundaries |
| naming | 9 | Boolean predicates, acronyms, units, currency, paths, and import names |
| performance | 2 | Unnecessary clone-then-borrow operations and allocation in loops |
| structure | 21 | Function and module size, nesting, parameters, API shape, conversions, and cohesion |
| purity | 16 | Clock, environment, randomness, state, logging, spawning, allocation, and other effects in declared core code |
| concurrency | 2 | Multiple-lock ordering and ignored task join handles |

Rules have individual defaults; some are opt-in. Consumer configuration controls
thresholds and levels. Lint configuration keys are bare names such as
`unchecked_division`; Rust attributes currently use `tigerstyle::<lint>` and
domain groups use `tigerstyle::<domain>`. See the
[namespace and suppression guidance](docs/consumer-guide.md).

The runner invokes `cargo check` for the configured packages and targets.
With the quick-start settings, it checks selected **libraries**. Tests, binaries,
examples, other targets/features, and dependency implementations do not acquire
coverage from that run. Select additional targets explicitly when you need them.

## Everyday commands

Run these from the consumer workspace after adding its configuration:

```bash
# Use the workspace's configured scope.
cargo octet check

# Override the package selection.
cargo octet check -p your-core-crate

# Select every workspace package and all Cargo targets.
cargo octet check --workspace -- --all-targets --locked

# Emit machine-readable findings and retain their bundle.
cargo octet check --output-format json --artifact-dir target/octet-json
cargo octet check --output-format sarif --artifact-dir target/octet-sarif

# Inspect command-specific options.
cargo octet check --help
```

Package selectors such as `-p`, `--workspace`, and `--exclude` go before `--`.
Cargo options go after it. Explicit package selectors replace `default_scope`;
an explicit `--` tail replaces `cargo_check_args`, so repeat `--locked` or
`--lib` if you still need them. Octet owns Cargo's `--message-format` option.

`--output-format json` emits **JSON Lines**, one finding per line, rather than a
single JSON document. The human summary goes to stderr.

### Results and artifacts

| Check exit code | Meaning |
| --- | --- |
| `0` | Clean or warning-only result |
| `1` | Denied lint/policy findings, or new findings under a baseline gate |
| `2` | Invocation, configuration, integration, or underlying Cargo failure |

A check bundle includes `command.txt`, `status.json`, `summary.txt`, and
`provenance.jsonl`. JSON and SARIF output add `results.jsonl` and `results.sarif`,
respectively; selected profiles and architecture workflows add their own
sidecars.

Read `status.json` and the findings to understand the result.
**`artifact verify` checks the bundle's integrity and linkage, not whether the
code passed.** A failed check can produce a valid bundle. Verification does not
rerun the original checks; invalid evidence returns exit code `1`.

Use a dedicated artifact directory per workflow, and retain it in CI even when
the check fails. See [artifact verification](docs/consumer-guide.md#3-prepare-the-lockfile-and-run-the-check)
for the bundle contract.

## Adopt it gradually

Start with a small package scope and review the findings before making them a
merge gate. A baseline records the existing finding IDs:

```bash
cargo octet check --write-baseline octet-baseline.json
cargo octet check --baseline octet-baseline.json --artifact-dir target/octet
```

The baseline must come from a completed scan; fix denied errors first. It lets reviewed existing warnings
remain while new findings fail the gate. It does **not** turn denied lint errors
into success. Keep the baseline outside the artifact directory and review its
updates as policy changes.

When you want a stronger policy, select a strict profile:

```bash
cargo octet check --profile robust --artifact-dir target/octet-robust
```

| Profile | Focus | Additional setup |
| --- | --- | --- |
| `robust` | Explicit failures, checked conversions/arithmetic, unsafe API review, and justified suppressions | Observes workspace function-source identities |
| `bounded-systems` | Adds bounded-resource and platform-width rules, plus nominal-domain policy | Warns about unreviewed workspace function-source identities |
| `deterministic-core` | Adds effect and output-order rules for a declared core | Requires `core_source_scopes` and reviewed function identities, supplied by markers or a baseline |

Profiles enforce deny-level floors for their required rules. `bounded-systems`
and `deterministic-core` extend `robust` in different directions. They enforce
selected source policies; their names do not establish termination, runtime
determinism, or transitive dependency purity. See
[strict profiles](docs/strict-rust-profiles.md) for setup and
[downstream rollout](docs/downstream-rollout.md) for adoption guidance.

For Nix CI, the flake exports `lib.mkConsumerCheck` to add an Octet check to a
consumer's `nix flake check`. Start with the
[example consumer flake](tests/fixtures/consumer-integration/nix-consumer/flake.nix)
and [consumer guide](docs/consumer-guide.md). The optional `octet-deny-all`
pre-commit hook promotes every registered lint, including normally opt-in rules;
use it once that policy fits your workspace.

## Beyond linting

These workflows are opt-in. A normal `check` does not run every external tool or
proof backend.

| Need | Implemented workflow | Start here |
| --- | --- | --- |
| Enforce domain/application/adapter boundaries | A Nickel architecture policy activates compiler-collected facts and checks role edges, construction sites, ports, capabilities, and selected effects | [Project architecture policy](docs/project-architecture-policy.md) |
| Review changes to selected functions | Fingerprints and function addresses track source-token identities and reviewed baselines | [Function fingerprints](docs/function-fingerprints.md) and [function-address setup](docs/strict-rust-profiles.md#bootstrap-deterministic-core) |
| Restrict effects in a selected deterministic core | `cargo octet admit` evaluates source-token effect closure and reviewed provider summaries | [Effect-closure admission](docs/effect-closure-admission.md) |
| Retain results from other analysis tools | `cargo octet evidence collect` has adapters for dependency checks, Clippy, ast-grep, Wasm, tests, mutation, coverage, benchmarks, and other evidence | [External evidence](docs/consumer-guide.md#3b-optional-external-evidence-rails) |
| Execute a scoped proof and connect it to code review | `cargo octet prove` runs selected Verus or Aeneas/Lean rails and retains identities, assumptions, outcomes, and proof references | [Proof path](docs/trust-boundary-evidence.md#verus-proof-path-lane) and [Aeneas consumer contract](docs/aeneas-consumer-contract.md) |
| Check whether requirements have the right evidence | `cargo octet requirements check`, `verify`, and `freshness` evaluate reviewed contracts and retained evidence | [Requirement contracts](docs/requirements-contracts.md) |

Architecture checks require a declared policy and its matching generated
artifacts. Function addresses describe selected source tokens, not semantic
equivalence. Effect closure is bounded by its selected source graph and provider
summaries. External test/solver reports retain their original evidence category.

Formal proofs concern the named property and model under recorded assumptions;
some shipped examples prove a contract model without establishing refinement to
the ordinary Rust implementation. The
[proof-to-implementation gap guide](docs/proof-implementation-gap.md) explains
that distinction. The [evidence guide](docs/trust-boundary-evidence.md) maps the
different guarantees and trust boundaries.

## Development and source map

Rust builds and tests use the repository's Nix development shell:

```bash
# From the Octet checkout.
nix develop -c cargo test --lib
nix develop -c cargo test -p cargo-octet

# Exercise a packaged failing check, guarded fix, bundle verification,
# and rejection of a tampered copy.
nix build .#checks.x86_64-linux.release-candidate-smoke --no-link -L
```

| Source | Responsibility |
| --- | --- |
| [`src/`](src/) | Lint implementations, registration, and configuration |
| [`crates/octet-lint-metadata/`](crates/octet-lint-metadata/) | Lint names, levels, groups, and diagnostic guidance |
| [`cargo-octet/src/`](cargo-octet/src/) | CLI, Cargo runner, findings, artifacts, evidence adapters, and proof orchestration |
| [`crates/octet-architecture-ir/`](crates/octet-architecture-ir/) | Compiler architecture evidence types |
| [`crates/octet-standards/`](crates/octet-standards/) | Standards, policy validation, architecture gates, and proof/evidence contracts |
| [`standards/`](standards/) | Nickel policies, generated inputs, contracts, and fixtures |
| [`ui_tests/`](ui_tests/) and [`tests/`](tests/) | Lint diagnostics, fixes, and consumer integration tests |
| [`flake.nix`](flake.nix) | Pinned packages, apps, development shells, and checks |

See [CONTRIBUTING.md](CONTRIBUTING.md), the
[contributor guide](docs/contributor-guide.md), and [AGENTS.md](AGENTS.md) for the
repository workflow and focused verification commands.

## Documentation and compatibility

- [Consumer setup and configuration](docs/consumer-guide.md)
- [Lint reference](docs/lint-reference.md)
- [Release record](docs/release-candidate.md) and [changelog](CHANGELOG.md)
- [Security reporting](SECURITY.md)

`OnixResearch/octet` is the canonical repository. The older `octet-public`
repository is not a supported installation route. `cargo slotcar` and
`cargo tigerstyle` remain compatibility aliases; new configuration should use
`[workspace.metadata.octet]` and `[octet]`. The `tigerstyle::` source-attribute
namespace remains current. Legacy config precedence is documented in the
consumer guide.

## License

Octet's original material is licensed under **AGPL-3.0-or-later**. See
[LICENSE](LICENSE) and [NOTICE](NOTICE). Dependencies and imported material retain
their own terms and attribution in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
