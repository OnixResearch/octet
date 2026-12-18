# Consumer guide

Configure Octet in the Rust workspace you want to check. For individual rules,
see the [lint reference](lint-reference.md); for gradual adoption, see
[downstream rollout](downstream-rollout.md).

## Supported entry points

The supported release path is Nix with flakes on `x86_64-linux`. Run from the
consumer workspace:

```bash
nix run github:OnixResearch/octet/v0.1.1-rc.1#cargo-octet -- check
```

That release resolves to `4aba4019f77f95cb9c3e25ff27964898d708cef0`.
Pin the full revision or your flake lockfile in CI. See the
[release record](release-candidate.md) for qualification evidence.

For a development checkout:

```bash
nix run path:/path/to/octet#cargo-octet -- check
```

To lint with **stable Rust (`1.100.1`)** instead of the default nightly toolchain:

```bash
nix run path:/path/to/octet#cargo-octet-stable -- check
```

Consumer flakes can select the stable runner with `lib.mkConsumerCheck { toolchainChannel = "stable"; ... }`.
`RUSTC_BOOTSTRAP=1` is used only when building Octet's `octet` lint library and `dylint-driver`; consumer crates are compiled and checked as plain stable Rust.

The Nix wrapper supplies Cargo, the compiler, Dylint driver, and lint library.
If the runner is already installed, use `cargo-octet check`, or
`cargo octet check` with Cargo on `PATH`. Direct Cargo builds use `build.rs`
capability probes against `rustc_private` and support both current stable Rust
(`1.100.1+` with `rustc-dev` and `RUSTC_BOOTSTRAP=1` during lint-library builds)
and `nightly-2026-12-18`; use the [contributor guide](contributor-guide.md).

## Quick start

### 1. Copy the consumer-owned lint config

Create `dylint.toml` in the workspace root:

```toml
[octet]
```

Use the [template](../templates/dylint.toml) for thresholds, allowlists,
`disabled_lints`, and `[octet.lint_levels]`. Any `[octet]` table replaces legacy
`[slotcar]` and `[tigerstyle]` sections entirely, rather than merging their keys.
Shadowed sections are ignored with a warning.

Unset `DYLINT_TOML`: `check` and `admit` reject it, even when empty, because the
workspace file is the configuration recorded in evidence.

### 2. Add runner policy to the workspace `Cargo.toml`

Add or merge:

```toml
[workspace.metadata.octet]
default_scope = ["-p", "your-core-crate"]
cargo_check_args = ["--lib", "--locked"]
```

| Key | Purpose |
| --- | --- |
| `default_scope` | Package selection when no `-p` or `--workspace` flags are supplied |
| `cargo_check_args` | Cargo arguments after package selection |
| `architecture_policy` | Optional workspace-relative Nickel policy and matching generated artifacts |

Replace `your-core-crate` with a package name, or use `["--workspace"]`.
Lint settings belong in `dylint.toml`; runner settings belong in `Cargo.toml`.
Octet workspace metadata takes precedence over legacy aliases.

Activate [architecture policy](project-architecture-policy.md) only after its
roles, targets, exports, and freshness data are complete. An `admission` binding
runs strict lint, architecture, and the bound effect closure in that order.

### 3. Prepare the lockfile and run the check

Generate and review the consumer's `Cargo.lock` before checking. Octet restores
lockfile creation, deletion, or modification during a check and returns exit 2.
The [first checked patch walkthrough](examples/first-checked-rust-patch/README.md)
exercises a denied division, guarded repair, bundle verification, and tamper
rejection with the packaged runner.

```bash
cargo octet check
cargo octet check -p crate-a
cargo octet check -p crate-a -- --all-targets --locked
cargo octet check --output-format json --artifact-dir artifacts/octet
cargo octet artifact verify --artifact-dir artifacts/octet --output-format json
```

Explicit package selectors replace `default_scope`; arguments after `--`
replace `cargo_check_args`. Repeat `--lib`, `--locked`, or other required options
in that tail. Octet manages Cargo's `--message-format`.

`json` emits JSON Lines for lint-only checks. With architecture policy it emits
a JSON object containing `phases`, `lint_findings`, and `architecture_findings`.
`sarif` emits SARIF. Exact duplicate findings from multiple target compilations
are counted once. JSON paths stay raw; SARIF uses percent-encoded
workspace-relative paths and Unicode-code-point columns.

| Exit | Meaning |
| --- | --- |
| `0` | Clean or warning-only result |
| `1` | Denied Octet findings or new baseline findings |
| `2` | Configuration, integration, or underlying Cargo failure |

A failed Cargo invocation is exit 1 only when every compiler error is an Octet
finding. Other compiler errors, ICEs, and signal termination are exit 2. SARIF
`executionSuccessful` is false only for exit 2.

#### Baselines

```bash
cargo octet check --write-baseline octet-baseline.json
cargo octet check --baseline octet-baseline.json
```

Writing a baseline requires a completed Cargo scan. Fix denied errors first;
a baseline never converts denied errors into success. Existing accepted warnings
keep exit 0, while any new finding returns exit 1. Stale accepted IDs are reported
only after a complete scan; otherwise their counts are `null`.

Finding IDs bind the lint, crate, normalized diagnostic and source snippet,
first suggestion, configuration hash, and runner version. The configuration hash
covers `dylint.toml`, canonical runner metadata, effective scope/Cargo arguments,
and strict-profile identity. File locations are display metadata. Dependency or
unrelated manifest edits do not re-key findings; older whole-manifest baselines
need a one-time refresh.

Use the same policy, scope, arguments, profile, and runner version when comparing
baselines. Changing them re-keys findings. If lowering a denied lint to inventory
warnings, use command-line lint options rather than editing `dylint.toml` between
capture and comparison. Keep baseline files outside the artifact directory.

#### Artifacts and cache

A check bundle contains `command.txt`, `status.json`, `summary.txt`, and
`provenance.jsonl`, plus `results.jsonl` or `results.sarif` for structured output.
Selected workflows add function-address, architecture, or effect-closure records.
Findings carry IDs, severity, location, effect family, evidence tier, and cache
status; provenance binds saved files to hashes, checkers, and scopes.

Use a new/empty directory or an existing bundle of the same command. Octet prunes
only its own prior outputs. Foreign entries remain and make verification fail;
other nonempty directories are refused. The artifact directory cannot enclose
the workspace, a baseline, or `.octet/cache`, including through symlinks.

`artifact verify` is read-only. It rejects missing, malformed, stale, or
hash-mismatched records and inconsistent provenance or phase links. A declared
architecture/effect phase requires its corresponding artifacts. Verification
checks the saved evidence, not whether the source passed.

`--cache` labels repeated findings; it never skips analysis. It retains the
latest complete results for eight keys covering toolchain, runner, configuration,
and crate-graph identity. Incomplete scans do not update it. Concurrent writers
use atomic replacement; the last completed write wins. Invalid cache data is
treated as empty. See [determinism.rs](../cargo-octet/src/determinism.rs) for the
identity format.

### 3a. Optional formal proof rails

```bash
cargo octet prove --list --policy-artifacts-dir artifacts/policy --source src/verified
cargo octet prove --policy-artifacts-dir artifacts/policy --source src/verified \
  --artifact-dir artifacts/octet-proofs
cargo octet artifact verify --artifact-dir artifacts/octet-proofs
```

`--source` is required in every mode. `--list` needs no verifier; `--explain`
**executes** the selected rails and adds remediation context. Production rails
validate pinned verifier identities before execution. Failed or blocked goals
retain receipts without gaining formal-proof provenance.

Use a separate proof bundle directory. See the
[proof path](trust-boundary-evidence.md#verus-proof-path-lane) and
[Aeneas consumer contract](aeneas-consumer-contract.md) for scope, pins, and
required artifacts. Ordinary `check` needs no Verus installation.

### 3b. Optional external evidence rails

Import saved results or run a selected producer:

```bash
cargo octet evidence collect --rail dependency-audit --input target/deny.json \
  --config deny.toml --locked --artifact-dir artifacts/dependency-audit
cargo octet evidence collect --rail clippy-co-reporting --run \
  --profile production-safety --workspace-root . --artifact-dir artifacts/clippy
cargo octet artifact verify --artifact-dir artifacts/dependency-audit
```

Each rail writes `evidence-rail-receipt.json`, `summary.txt`, and
`provenance.jsonl`, with its producer payloads. Use a dedicated new/empty directory
or an existing evidence bundle; the same workspace-containment and foreign-file
rules apply as for check bundles.

General run mode uses Bounded Exec, the ambient environment, a four-hour deadline,
and a 16 MiB limit on each output stream. Overflow, timeout, or signal termination
returns exit 2 without parsing partial output. Profiled producers use their own
limits.

| Rail | Input and behavior |
| --- | --- |
| `dependency-audit` | Imports `cargo-deny-diagnostics/v1`; run mode collects cargo-deny's JSON diagnostics and reconciles counts. `--locked` adds `--offline` unless advisory updating is requested. Refresh separately with `cargo deny fetch`. |
| `dependency-trust` | Imports cargo-vet JSON and binds the configured store's `config.toml`, imports, and `imports.lock`. Fully vetted packages pass; exemptions require review; missing audits fail. |
| `api-stability` | Passes the baseline directory to cargo-semver-checks and hashes its tree, excluding build/VCS output. |
| `clippy-co-reporting` | Uses selected reviewed lint profiles, not the whole restriction group; see [profiles](clippy-restriction-profiles.md). |

Relative config/baseline paths normally resolve under `--workspace-root`
(default `.`). `ast-grep`, `wasm-artifact`, `charon-semantic`, and profiled Clippy
config paths resolve from the current directory. Malformed or unreconciled
producer output is an error; imported reports retain their evidence category.

Guides: [SARIF](sarif-intake.md), [dynamic runs](dynamic-evidence-profiles.md),
[mutation](mutation-testing-evidence.md), [coverage](coverage-baseline-evidence.md),
[benchmarks](benchmark-evidence.md), and [Hegel](hegel-property-evidence.md).
The [MIRAI pilot](mirai-semantic-pilot.md) remains blocked, not a production rail.

### 3c. Controlled deployment quick check

Octet runs locally or in consumer CI and requires no hosted upload service.
Consumers own log/artifact storage and retention. Pin the runner, commit policy
and scope, and retain the check bundle.

Report issues with revision, platform, command, scope, expected/observed behavior,
and redacted evidence at [GitHub](https://github.com/OnixResearch/octet/issues).
Use [SECURITY.md](../SECURITY.md) for vulnerabilities.

### 3d. Add the deny-all pre-commit hook

```yaml
repos:
  - repo: https://github.com/OnixResearch/octet
    rev: v0.1.1-rc.1
    hooks:
      - id: octet-deny-all
```

```bash
pre-commit install
pre-commit run octet-deny-all --all-files
```

The hook runs once at the workspace root using its pinned Nix checkout and your
scope defaults. It denies every registered Octet lint, including opt-in rules,
and unknown lint names. `disabled_lints` therefore fails; use narrow justified
source exceptions. Exact nominal-domain findings are denied; suffix-only
discovery candidates are skipped. Consumer lint levels cannot weaken the hook.

`OCTET_PRECOMMIT_USE_INSTALLED=true` selects an already-installed runner. Hook
`args` can override scope/Cargo arguments, for example
`["--workspace", "--", "--all-targets", "--locked"]`.

### 3e. Plan structured migrations

```bash
cargo octet migrate start --profile starter --manifest .octet/migrations/starter.json
cargo octet migrate status --manifest .octet/migrations/starter.json
cargo octet migrate apply-safe --manifest .octet/migrations/starter.json
```

These commands track config/crate-graph identities and migration dispositions.
`apply-safe` updates bookkeeping, not Rust source. Each subcommand accepts only
its own flags and rejects SARIF; invalid invocations exit 2 before writing.
See [structured migration sessions](structured-migration-sessions.md).

### 3f. Check documentation transcript structure

```bash
cargo octet transcript docs/examples/my-transcript.md --format json
```

The checker requires closed fences using `octet-transcript`, `slotcar-transcript`,
`console`, or `sh` for `$ ` command lines, plus at least one command and one `=> `
expected-output line. It records the document hash; it does not run commands or
compare their output.

### 3g. Find duplicated code seams

```bash
cargo octet seams                                   # same-repo pairs in `.`
cargo octet seams ../repo-a ../repo-b --output-format sarif --fail-on-seams
```

`seams` runs vein-core over the `.rs` files of each path and reports exact
normalized-AST clones, literal-parameterized clones, near clones, and
struct/enum/trait declarations with identical shapes. One path compares code
within it; several paths compare only across them (`--include-same-repo` and
`--cross-repo-only` override). The walk skips hidden entries, symlinks, `target`,
`vendor`, `result`, and test directories (unless `--include-tests`), and fails
closed past its file-count and depth bounds. `--fail-on-seams` exits 1 when any
seam is found. Findings are review evidence, not proof of semantic equivalence.

### 4. Tune rollout controls in `dylint.toml`

```toml
[octet]
disabled_lints = ["no_unwrap"]

[octet.lint_levels]
numeric_units = "warn"
```

Keep config names bare. Rust attributes use `tigerstyle::<lint>` and groups use
`tigerstyle::<domain>`. Explicit `DYLINT_RUSTFLAGS` levels override consumer
levels; strict profiles enforce their required deny floor over both.

## Nix integration

Use `lib.mkConsumerCheck` to add Octet to downstream flake checks; see the
[example](../tests/fixtures/consumer-integration/nix-consumer/flake.nix).
For generated policy bundles:

```nix
checks.${system}.octet-standards = octet.lib.mkPolicyArtifactConsumerCheck {
  inherit system;
  src = self;
  family = "embedded";
  sourceSubdirs = [ "crates/my-core" "crates/my-shell" ];
  expectedDiagnostics = 0;
  requiredPolicyIds = [ "tigerstyle.embedded.bounded-queues" ];
};
```

The helper exports the bundle, checks selected consumer sources, and verifies
expected counts and required policy IDs. Zero expected diagnostics requires a
successful check; nonzero expectations must match actual blocking findings,
not setup failures. The embedded bounded-queues policy requires explicit
capacity/backpressure witnesses for approved bounded APIs or wrappers.

## Runtime environment contract

Nix wrappers supply `OCTET_DRIVER_PATH`, `OCTET_LINT_LIB`, and `OCTET_TOOLCHAIN`.
Bootstrap/replay helpers also use `OCTET_DYLINT_REV`. Each canonical name takes
precedence over its `TIGERSTYLE_*` alias. Empty or non-UTF-8 selected values are
errors, not a reason to fall back. `TIGERSTYLE_PATH` is historical wrapper wiring.

## Migration note: `todo!()` escapes moved to `no_todo`

Move justified `todo!()` allowances from `no_panic` to `no_todo` (bare or
`tigerstyle::` form). `no_panic` covers `panic!()`, `unimplemented!()`, and
`unreachable!()`. `unjustified_no_todo_allow` checks stub justifications.

## Next docs

- [Lint reference](lint-reference.md)
- [Strict profiles](strict-rust-profiles.md)
- [Rollout profiles](downstream-rollout.md) and [historical evidence](downstream-rollout-evidence.md)
- [Contributor guide](contributor-guide.md)
