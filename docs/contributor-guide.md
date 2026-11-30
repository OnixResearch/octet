# Contributor guide

Use [AGENTS.md](../AGENTS.md) for repository rules and
[CONTRIBUTING.md](../CONTRIBUTING.md) for contribution and licensing guidance.
Consumer setup is in the [consumer guide](consumer-guide.md).

## Source-of-truth map

| Area | Source |
| --- | --- |
| Lint registration | `src/lib.rs` |
| Diagnostic metadata and groups | `src/diagnostics.rs`, `crates/octet-lint-metadata/` |
| Lint configuration | `src/config.rs`, `templates/dylint.toml` |
| CLI and runner | `cargo-octet/src/cli.rs`, `config.rs`, `engine.rs` |
| Standards and architecture | `standards/policies/`, `crates/octet-standards/src/` |
| Evidence DTOs and generated contracts | `cargo-octet/src/evidence_contracts.rs`, `standards/evidence/` |
| Packaging and checks | `flake.nix` |
| UI diagnostics and consumer behavior | `ui_tests/`, `tests/ui.rs`, `tests/consumer_integration.rs` |

## If you add or change a lint

Update the implementation, inventory, diagnostic metadata, and relevant config.
Keep these surfaces in sync:

- [Lint reference](lint-reference.md): name, default level, domain, summary.
- README count/domain table when the inventory changes.
- `templates/dylint.toml` and consumer/rollout guidance when behavior changes.
- `tests/fixtures/ui_fixture_set.json`, `lint_emitting_fixtures.json`, and affected
  UI snapshots. Structured fixes also need `.fixed` coverage.
- The applicable repository specification.

## If you add or change a config key

Update the parser and consuming lint, template, lint-reference table, and any
affected consumer instructions. Config keys stay bare (`no_unwrap`); Rust
attributes and groups use `tigerstyle::no_unwrap` and `tigerstyle::safety`.

## If you add or change standards policy

Update the registry/contracts, checker, fixtures, and generated artifacts.
Human-authored policies use Nickel; emitted receipts use Rust-owned fields and
generated Nickel contracts. Keep positive and negative fixtures registered.
See [policy contract](standards/policy-contract.md).

## If you add or change a published entry point

Check the CLI, engine, and flake together. Update README/consumer instructions,
consumer fixtures, integration tests, and affected specifications. Keep runtime
variable precedence documented in the
[consumer guide](consumer-guide.md#runtime-environment-contract).

## Operational gotchas

### Nix devshell is mandatory

```bash
nix develop -c cargo check
```

It supplies the pinned compiler, rustc-private libraries, and native dependencies.

### Refreshing UI snapshots

```bash
nix develop -c bash -c 'BLESS=1 cargo test --test ui ui -- --ignored --nocapture'
```

Regenerate from actual output; review changed diagnostics and suggestions.

### Target directory lock contention

Use a temporary `CARGO_TARGET_DIR` when another build holds the shared directory:

```bash
tmp_target="$(mktemp -d /tmp/octet-target.XXXXXX)"
trap 'rm -rf "$tmp_target"' EXIT
CARGO_TARGET_DIR="$tmp_target" nix develop -c cargo test --lib
```

### Tool-scoped attrs in standalone fixtures

```rust
#![feature(register_tool)]
#![register_tool(tigerstyle)]
```

Standalone fixtures need this prelude for tool-scoped attributes. Bare lint
aliases do not.

### Staging new files before Nix checks

Git-backed flakes omit untracked files. Stage new sources and fixtures first.

### Lockfile regeneration after dependency changes

```bash
nix develop -c cargo generate-lockfile
```

Review the lockfile before `--locked` builds.

## Verification rails

Choose focused checks for the changed area, then run the required aggregate:

```bash
nix develop -c cargo test --lib
nix develop -c cargo test -p cargo-octet
nix develop -c cargo test -p octet-standards
nix develop -c cargo test --test ui ui -- --ignored --nocapture
nix run .#octet-policy-validate
nix build .#checks.x86_64-linux.core --no-link -L
```

`core` covers the expected-green checks, including formatting, Clippy, nextest,
UI, policy, architecture, and release smokes. The CI workflow also runs the full
`nix flake check`; review the failing rail rather than treating every failure as
the same condition. Focused commands do not replace required gates.

| Change | Additional check |
| --- | --- |
| Warning policy or production code | `warning-clean`, `warning-clean-regression`, `clippy` |
| Machine-applicable fixes | `nix develop -c cargo test --test ui autofix_machine_applicable -- --ignored --nocapture` |
| Packaged consumer onboarding | `release-candidate-smoke` |
| Fingerprint behavior or example transcripts | `docs-examples` |
| Function Object source, fixtures, or references | `valence-object-evidence`, `object-corpus-fixture-freshness` |
| Fresh-build object determinism | `fresh-build-object-corpus-determinism` |

Named Nix checks use this form:

```bash
nix build .#checks.x86_64-linux.docs-examples --no-link -L
```

`docs-examples` replays the documented fingerprint flows in scratch consumers,
compares actual output to transcripts, and compares repaired sources to fixtures.
Regenerate transcripts and markers from real execution; do not edit hashes by hand.

Object-evidence checks bind selected source bytes, producer/test identities,
review approval, and saved references. Intentional reference changes need fresh
independent review. Do not regenerate expected receipts to manufacture a pass.
The fresh-build check compares two binaries against each other **and** the saved
references. Historical receipts retain their original source and scope.
See [content-addressed evidence boundaries](content-addressed-rust-evidence-boundaries.md)
and the [current evidence page](current-head-valence-evidence.md).

```bash
nix build .#checks.x86_64-linux.valence-object-evidence --no-link -L
```

The reviewed Valence pin constructs source-backed `octet-source-token-v2`
Function Objects. Historical v1 receipts remain readable, but replaying their
source under v2 reports an `object_set_hash` mismatch. The boundary-tamper
fixture instead reports a boundary mismatch.

The [original RC owner decision](../.cairn/archive/1970-01-01-resolve-open-assurance-issues/evidence/rc1-import-clean-owner-approval.txt)
covered 40 selected source paths, 18-path internal and 39-path expanded
selections, three producer modules, the captured consumer-test snapshot, the
exact Valence revision/module, and four references with counts 1, 1,155, 1,764,
and 1,764. The original producer binding covers 42 unique source/module/test
paths and the compiled Valence module for that preflight only.

The separate [PR #38 owner decision](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/pr38-object-refresh-owner-approval.txt)
approved an exact refresh: only `cargo-octet/src/cli.rs` changed among the
selected source paths. The one-object fixed reference still uses fixture-relative
`src/lib.rs`; the recaptured internal and expanded receipts have 1,157 and 1,766
objects, respectively, and the caveat taxonomy covers the same 1,766. The
manifest mapping relates old and new hashes; it is not a new audit. The
[PR #38 local test matrix](../.cairn/archive/1970-01-01-refresh-reviewed-object-corpus-for-pr38/evidence/object-rail-matrix.txt)
is not a Nix child or aggregate result. PR #46 changed `cli.rs` beyond the
approved bytes; neither owner decision approves or qualifies that integration.
See [Valence core cutover](valence-core-cutover.md) for the admission inputs.

The named rails check source bytes, saved references, producer and test
identities, both exact owner records, the audit and original producer binding,
and the Cargo/Nix Valence pin before running source-backed tests. The
`object-corpus-fixture-freshness` rail checks the 40-source manifest and compares
against all four independently reviewed references. Fresh-build determinism
requires two independent binaries to reproduce the saved internal and expanded
receipts, not just each other. Neither the old `0.1.0` tuple nor self-produced
receipts serve as a fallback. Report PASS only after the actual child and
aggregate derivations build for the selected source. Do not regenerate old v1
receipts or expected v2 references to obtain a pass.

The aggregate includes corpus replay, compatibility, caveat taxonomy, fixture
freshness, supplement checks, and fresh-build determinism. Its child signals
include `valence_object_evidence.object_corpus_fixture_freshness_gate: PASS`
and `valence_object_evidence.mir_supplement_inventory_gate: PASS`. These signals
report bounded replay, not correctness, semantic equivalence, exhaustive Rust
coverage, or cross-machine/toolchain determinism.

HIR/THIR/MIR supplements are selected-fixture pilots. THIR and MIR each cover
`checked-arithmetic`, `call-return`, and `branch-control-flow`. Keep the explicit
spike flag on both emit and replay. List supported selectors first:

```bash
cargo octet object supplement fixtures --family hir --spike rustc-hir-fixture --output-format json
cargo octet object supplement fixtures --family thir --spike rustc-thir-fixture --output-format json
cargo octet object supplement fixtures --family mir --spike rustc-mir-fixture --output-format json
```

MIR requires an explicit selected shape. Default/non-fixture MIR and THIR remain
`unsupported-planned`; a matching pilot receipt does not establish general
extractor support. Retain the toolchain, source, function, extractor, observation,
and boundary identities when replaying.

## OpenSpec touchpoints

Native changes follow the Cairn layout and gates in [AGENTS.md](../AGENTS.md).
For a repository-approved legacy OpenSpec change, use its proposal, spec, design,
and task templates; sync completed specifications and archive the change.

## Review guides

- [Assertions](assertion-review.md), [bounds](bounds-and-pacing-review.md),
  [resilience](resilience-review.md), [performance](performance-review.md), and
  [concurrency](concurrency-state-review.md).
- [Rust idioms](rust-idiom-guidance.md), [functional APIs](functional-api-boundaries.md),
  and [function fingerprints](function-fingerprints.md).
- [Safety claims](safety-critical.md) and the
  [proof-to-implementation gap](proof-implementation-gap.md).
