# Project architecture policy

Use project policy to check functional-core/imperative-shell and Hexagonal
boundaries against compiler observations. Activation is optional; active policies
require complete, current inputs.

## Activate the policy

Copy `templates/octet-architecture.ncl`,
`templates/octet-architecture.contracts.ncl`, and
`templates/octet-architecture-export-spec.ncl` to the workspace root. Add:

```toml
[workspace.metadata.octet]
default_scope = ["--workspace"]
cargo_check_args = ["--lib"]
architecture_policy = "octet-architecture.ncl"
```

The pointer must name a workspace-relative `.ncl` file. Its stem determines the
`.json` export, `.contracts.ncl` contract, and `.manifest.json` freshness manifest.
The source must import exactly its contract companion; neither may import other
files.

Generate the export with the reviewed evaluator. `nickel --version` must report
`nickel-lang-cli nickel 1.17.0 (rev 1320a98)`:

```bash
nickel export --format json octet-architecture.ncl > octet-architecture.json
nickel export --format json octet-architecture-export-spec.ncl > /tmp/octet-architecture-export-spec.json
octet-standards nickel-export-manifest \
  --spec /tmp/octet-architecture-export-spec.json \
  --output octet-architecture.json \
  --nickel-identity "$(nickel --version)" \
  --manifest-out octet-architecture.manifest.json
```

Commit source, contract, export, and manifest together. Runtime code reads JSON
and verifies these identities; it does not invoke Nickel.

## No-policy behavior

Without `architecture_policy`, ordinary lints and strict profiles still run, but
there is no architecture collection, receipt, or architecture-clean claim.
Selecting `deterministic-core` alone does not activate this policy.

## Compiler Architecture IR

The planner obtains a bounded, locked Cargo unit graph without executing a build;
actual compilation uses `cargo check`. `--all-targets` includes libraries,
binaries, tests, examples, benches, proc macros, and supporting build scripts.

The policy must cover every declared production package and selected source root,
including build scripts outside `src`. Each root needs a role. The invocation's
target, resolved features, and default-feature choice must match exactly one
policy row. `--all-features` is accepted only when its resolved unit graph equals
the explicit feature row. Mixing it with `--features`, using `-F`, or repeating
feature/target selectors is rejected. Set positive limits for units, shards,
facts, unknowns, spans, artifacts, and selected MIR traversal.

Each unit produces a shard of resolved items, types, signatures, calls,
constructors, effects, expansions, and active configuration. Identities bind the
policy, Cargo graph, invocation, target, features, toolchain, collector, source
root, and test configuration. The source envelope includes the package manifest
and `.rs` files, excluding build/evidence directories under manifest roots;
non-Rust inputs such as `include_str!` data are outside it.

Collection follows Cargo freshness. Context changes and missing/stale shards
trigger recompilation through dep-info and unit stamps. Duplicate cached shards
are discarded. Unknown sessions or missing, malformed, mismatched, or over-limit
shards make collection incomplete; Octet retains the incomplete receipt.

Key interpretation rules:

- Constants and static initializers retain their own item identities. Runtime
  bodies of `const fn` and closures still have effects.
- Library items are package-scoped; other targets also bind target kind/name.
  Test configuration does not turn a production item into test-only evidence.
- Clock/RNG, filesystem/network, standard streams, and synchronization operations
  have explicit classifications. Plain value operations, path manipulation,
  synchronization constructors, and exclusive-access operations are excluded.
- Function values and overloaded operators record their resolved calls. Trait
  object dispatch, FFI, missing bodies, unsupported expansions, and ambiguous
  value provenance remain typed unknowns.
- Selected MIR provenance follows tracked protocol types. Mutable borrows, raw
  pointers, indirect calls, or incomplete caller coverage prevent exact origins.

The exact classifications live in the
[collector](../src/architecture_collector.rs) and its
[runner](../cargo-octet/src/architecture_ir.rs).

With `--artifact-dir`, collection writes `compiler-architecture-ir.json`,
`compiler-architecture-coverage.json`, `compiler-architecture-issues.json`, and
`compiler-architecture-receipt.json`. IR/shard schema v2 requires `source_path`
and canonical `unit_memberships`; orphan or missing memberships reject.

## Modes

Start with `inventory`, then promote after reviewing scope and role coverage.

| Mode | Behavior |
| --- | --- |
| `inventory` | Records declarations and observations without blocking on policy findings. |
| `advisory` | Reports policy findings without blocking. |
| `gate` | Blocks policy violations and required unknowns. |
| `admission` | Also requires strict lint and effect-closure evidence. |

Every active mode rejects invalid policy, stale exports, escaping paths,
ambiguous roles, and missing required inputs.

## Architecture gate output

The gate checks production coverage and dependency direction, external provider
classifications, core effects, ports and adapters, construction sites, inward
contract types, capability roles, optional `no_std`, and protected effect
protocols.

It adds `project-architecture-policy-source.ncl`,
`project-architecture-policy.json`, `project-architecture-cargo-graph.json`, and
`project-architecture-receipt.json`. Receipt v3 binds the inputs and outcomes,
including `waiver_policy_blake3` and required `test_only` projection. A null
`test_only` means integrity errors prevented projection. Test-only facts cannot
satisfy production obligations; shared observations stay in production scope.

Lint and architecture results stay separate in human, JSON, and SARIF output.
Architecture findings use `policy-check` evidence. SARIF marks waived findings as
`note`, integration failures as `error`, and open policy findings as `warning`
in inventory/advisory or `error` in gate/admission.

Verify stored identities and linkage with:

```bash
cargo octet artifact verify --artifact-dir PATH
```

## Admission mode

Admission runs `deterministic-core` linting, the architecture gate, then
[effect closure](effect-closure-admission.md). The architecture gate can report
findings after failed linting if compiler facts are complete; closure requires
both earlier phases to pass.

Bind the closure policy explicitly:

```nickel
admission = {
  strict_profile = "deterministic-core",
  effect_closure_policy = "octet-effect-closure.json",
}
```

The path must stay in the workspace. An explicit `--profile` must match. Any
`--function-address-baseline` or `admit --policy` baseline must be the same file
named by this closure policy; disagreement exits 2.

Admission adds `effect-closure.json`, `effect-closure-policy.json`,
`effect-closure-dependency-graph.json`, and `effect-closure-parent-status.json`.
Verification rechecks parent phases, sources, function addresses, nodes, roles,
and reviewed summaries. Relabelling a denied receipt as admitted fails even if
its hashes are recomputed.

## Roles

| Role | Responsibility |
| --- | --- |
| `domain-core` | Domain decisions, invariants, and state transitions. |
| `application-shell` | Orchestration and application-owned ports. |
| `inbound-adapter` | External requests to application inputs. |
| `outbound-adapter` | Port implementations. |
| `composition-root` | Adapter construction and application startup. |

Declare roles explicitly and keep selected package/source roles aligned; see
[source-role admission](source-role-admission.md). Whole-package `test` or
`generated` labels grant no exemption. Only explicitly scoped integration tests
with compiler-bound `test+test` targets receive test roles. Libraries and
binaries keep production roles in test configurations; examples and benches are
not test exemptions. Source symlinks and production imports of test-labelled
source reject.

## Functional core and imperative shell

The core takes explicit facts, policy, state, and prior observations, then returns
decisions and effect plans. The application shell invokes ports; adapters
implement them. A composition root may construct concrete adapters, and an
adapter package may construct its own types.

Construction follows declared return types through `Result`, `Option`, `Box`,
`Arc`, `Rc`, tuples, arrays, and async outputs. Passing through an existing generic
value is not construction; a newly produced generic value is. References, trait
objects, guards, iterators, collections, and compiler desugaring add no adapter
construction. Violations report `adapter-construction-outside-root`.

## Application-owned ports

Each port names its compiler-qualified trait, `application_owner_scope`, allowed
adapter scopes, forbidden infrastructure origins, and reserved status. The owner
must be `application-shell`; legacy `core_owner_scope` is invalid.

## Authorized outbound effects

Classify each effectful adapter family as `unprotected` with a reviewable reason,
or `protected` with an exact protocol. Protected effects require nonempty
authorization fact/type identities and an outbound-adapter executor scope.

The protocol names authority inputs, decision, authorized output, witness,
constructors, executor, plan, attempt, observation, receipt, scopes, and
cardinality:

- Witness fields belong to the witness owner module. `Copy`, `Clone`, `Default`,
  `Deserialize`, and broad conversions are forbidden. A narrow conversion must
  name the exact authorized output type.
- A `consume` constructor takes authorized output by value, and its executor
  takes the witness by value. Borrowing either is blocking. A reusable `borrow`
  witness requires an explicit scope and reason.
- The compiler-resolved executor signature must contain the witness. Selected
  MIR tracks its origin; ambiguous or over-limit provenance blocks strict modes.
- Success/failure receipts require approved observations of the matching outcome.
  A plan, attempt, or witness cannot stand in for an observation.

Test denial separately: no witness and zero protected executor calls. Static
protocol checks do not establish credentials, revocation, external success, or
receipt authenticity.

## Optional `no_std`

`core_no_std` checks active compiler attributes independently of domain roles and
purity. A package obligation covers its library and library test configuration;
other roots require source-scope obligations. Packages without libraries cannot
satisfy package-scoped obligations. Every required production unit needs its own
fact; inactive `cfg_attr` or integration-test evidence cannot supply it.

## Waivers

A waiver binds one finding ID, policy identity, source BLAKE3, owner, reason,
review condition, and affected claim. Copy finding fields from the architecture
receipt and use its `waiver_policy_blake3` as the waiver's `policy_blake3`.

The waiver identity hashes canonical typed policy with `waivers` emptied, so
editing waivers does not invalidate their own binding. The receipt's separate
`policy_blake3` still identifies exact export bytes. Other policy changes,
changed source, or changed findings make waivers stale.

Source bindings cover the observing unit for a single-fact finding, all owning
production units for missing/ambiguous scope facts, or only policy identity for
policy-only findings. A source edit invalidates every dependent waiver.

Waived findings remain visible, with IDs and counts in receipts/status/summary.
If every policy finding is waived, the architecture phase can be `clean`.
Integrity failures cannot be waived: targeting one adds
`unwaivable-integration-finding`. Rust `#[allow]` does not suppress architecture
findings.

## Claim boundary

Policy validation checks typed inputs; architecture evaluation checks selected
compiler observations. Neither establishes complete architectural conformance,
runtime correctness, observation authenticity, or release eligibility.
