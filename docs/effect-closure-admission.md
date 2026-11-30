# Effect closure admission

`cargo octet admit --profile deterministic-core --closure` checks transitive
effects over selected source-token functions. It first runs the strict profile
with the workspace's reviewed function-address baseline; closure analysis runs
only if that check succeeds.

<!-- r[impl octet.effect_closure.cli] -->
<!-- r[impl octet.effect_closure.boundaries] -->
<!-- r[verify octet.effect_closure.boundaries.non_claims] -->

The rail resolves supported local calls, applies exact reviewed summaries to
other supported calls, and propagates effects to a finite fixed point. It does
not provide complete Rust name resolution, macro expansion, dependency
implementation verification, runtime reachability, semantic determinism, or
release eligibility.

## Effect policy

<!-- r[impl octet.effect_closure.catalog] -->
<!-- r[impl octet.effect_closure.inference] -->

The source of truth is `standards/effect-closure/catalog.ncl`; runtime Rust embeds
`standards/effect-closure/generated/effect-closure-catalog.json`.

| Effect | `deterministic-core` closure |
| --- | --- |
| `alloc` | allowed |
| `panic`, `unsafe`, `clock`, `random`, `fs`, `net`, `spawn`, `lock`, `ffi`, `unknown` | denied |

A summary cannot erase direct effects. Every macro invocation remains `unknown`;
known allocation and panic macros also retain their obvious effects. Conditional
compilation, async/await, ambiguous calls, and unsupported syntax deny admission.

Attributes on a function, parameter, body, or enclosing item also make the
function `unknown`, except these inert built-ins: `allow`, `warn`, `deny`,
`forbid`, `expect`, `deprecated`, `doc`, `inline`, `cold`, `must_use`,
`track_caller`, `repr`, `non_exhaustive`, `feature`, `no_std`, `recursion_limit`,
and `register_tool`. This includes `cfg`, `cfg_attr`, `test`, `bench`, `derive`,
procedural attributes, and tool attributes such as `#[rustfmt::skip]` among the
unknown cases. Tool paths inside lint attributes, such as
`#[allow(clippy::pedantic)]`, stay inert.

## Workspace policy

Set `[octet].core_source_scopes` in `dylint.toml` and collect/review the
function-address baseline as described in [Bootstrap deterministic core](strict-rust-profiles.md#bootstrap-deterministic-core).
These scopes select the source files; the closure policy's `module_roles`
classifies them.

Copy `templates/effect-closure-policy.ncl` to the consumer workspace root and
`standards/effect-closure/contracts.ncl` to `effect-closure.contracts.ncl` there.
Update the policy's import to `import "./effect-closure.contracts.ncl"`, replace
its example paths, and export:

```bash
nickel typecheck effect-closure-policy.ncl
nickel export --format json effect-closure-policy.ncl > octet-effect-closure.json
```

Runtime reads JSON without executing Nickel. The JSON requires:

- schema `octet-effect-closure-workspace-policy/v2`, profile `deterministic-core`,
  and `binding_profile` set to `implementation-bound-v1`;
- a workspace-relative reviewed function-address baseline;
- exactly one explicit `core`, `shell`, `adapter`, `ffi`, or `proof` role per selected path;
- sorted exact call-site summaries and explicit non-claims. Workspace and Cargo
  dependency summaries require an `implementation_binding` with `profile`,
  `package_envelope_blake3`, `closure_blake3`, `build_context_blake3`,
  `justification = "reviewed-assumption"`, and any `generated_inputs`.

Historical `octet-effect-closure-workspace-policy/v1` policies are identifiable
as `lockfile-only-v1`, but cannot satisfy `implementation-bound-v1`.

Every selected `deterministic-core` path must have role `core`. The catalog
admits `core -> core`; no path-name convention or missing-role default applies.
Admission requires an explicit Cargo `--target TARGET` after `--`, so the direct
check and recorded dependency graph use the same target.

## Source-envelope policy and implementation binding

The Nickel source of truth is `standards/effect-closure/envelope-policy.ncl`;
its export is `standards/effect-closure/generated/envelope-policy.json`.
Under `implementation-bound-v1`:

- Workspace and local path dependencies bind `Cargo.toml`, sorted `.rs` bodies, static package-local `include!`/`include_str!`/`include_bytes!` literals, selected transitive dependency closures (`resolve.nodes[].deps`), target/features/`cfg`/`rustc_version`/`toolchain`, and workspace build inputs (`Cargo.lock`, `.cargo/config.toml`/`.cargo/config`, `rust-toolchain*`).
- **Relocation invariance**: `relocation_preserving = true` — package-relative paths enter the digest, while absolute checkout paths and file mtimes are excluded. Relocating a workspace and its external path dependencies with identical relative layout preserves `package_envelope_blake3` and `implementation_closure_blake3`.
- **Fail-closed completeness**: missing/unreadable files, symlinks, non-regular files, non-UTF-8 paths, resolve cycles, escaping `..` includes, or unadmitted `build.rs` / `OUT_DIR` / `env!` / `option_env!` / non-literal `include*!` fail closed as `incomplete` or `unsupported-generated-input` rather than falling back to path-string hashing.
- **Obligation separation**: binding freshness (`implementation_binding` matches the recomputed envelope on disk) is kept distinct from semantic justification (`reviewed-assumption` vs `checked-proof` vs `unresolved-obligation`). Policy-check summaries remain reviewed assumptions and cannot promote themselves to `formal_proof`.
- **Distinct failure outcomes**: old/legacy lockfile-only schemas (`legacy_lockfile_summary_unsupported` / `unsupported effect-closure receipt schema`), wrong provider (`dependency_provider_mismatch`), changed implementation (`summary_implementation_stale`), altered summary (`call_summary_stale` / `closure_effect_denied` / policy mismatch), edited embedded digest (`summary_evidence_digest_mismatch`), and incomplete/unsupported inputs (`dependency_envelope_incomplete` / `dependency_unsupported_generated_input`) emit distinct diagnostics.

## Review unknown calls

<!-- r[impl octet.effect_closure.dependency_summaries] -->

Start without summaries. A denied `effect-closure.json` reports each unknown
call's caller path/address, normalized shape, resolution scope, occurrence, and
BLAKE3 call-site ID. Apparent prelude calls such as `Ok`, `Some`, and `Vec::new`
still need exact provider summaries: source tokens cannot rule out shadowing.
Macros cannot be summarized.

Review the source and `dependency-graph.json`, then add one entry per accepted
call. For a Cargo dependency:

```nickel
{
  call_site_id = "b3:<ID from the denied receipt>",
  review_label = "what source/API was reviewed",
  callee = "reviewed callee label",
  provider = {
    kind = "cargo-package",
    name = "exact package name",
    version = "exact resolved version",
    source = "exact resolved provider source",
    target = "exact target triple",
    features = ["sorted", "resolved", "features"],
  },
  effects = ["alloc"],
  evidence = {
    kind = "reviewed-implementation-summary-v1",
    locator = "reviewed implementation locator",
    blake3 = "b3:<implementation_closure_blake3>",
  },
  implementation_binding = {
    profile = "implementation-bound-v1",
    package_envelope_blake3 = "b3:<package_envelope_blake3>",
    closure_blake3 = "b3:<implementation_closure_blake3>",
    build_context_blake3 = "b3:<build_context_blake3>",
    justification = "reviewed-assumption",
    generated_inputs = [], # Copy measured entries if the envelope has any.
  },
}
```

Cargo/workspace summaries must match `cargo metadata --locked` and the measured
provider envelope and build context. Historical `cargo-lock-review-v1` and
`reviewed-source-summary-v1` evidence cannot satisfy this binding. Toolchain
summaries may instead use `toolchain-api-review-v1` with the exact rustc/target
provider identity digest. Missing, duplicate, unused, broad, stale,
unknown-effect, or identity-mismatched summaries deny admission. A summary is a
reviewed assertion, not verification of the implementation's behavior.

Call-site domain `octet-effect-closure-call-site/v2` binds caller address, path,
resolution scope, call shape, and syntax-order occurrence. Scope includes the
local declarations, imports, re-exports, and wildcard sources that can determine
the target. Method-call scope also includes potential trait imports and the
enclosing impl/trait header. Moving a function or changing a relevant import
invalidates its summaries; review the new IDs from a denied receipt.

The resolver follows local modules only when their crate position is proven from
selected conventional Cargo roots through declarations without `path`, `cfg`,
or macro attributes. Unselected/unproven modules and lookups exceeding 1,024
steps or 32 hops remain unknown and cannot be summarized. Select the module and
its crate root to establish that path. Full scope and shadowing rules live in
[`effect_closure.rs`](../cargo-octet/src/effect_closure.rs).

## Fixed-point closure

<!-- r[impl octet.effect_closure.transitive] -->
<!-- r[verify octet.effect_closure.transitive.cycle] -->

A local edge requires a unique source-proven selected function: a free function,
an inherent method, or a target reached through proven local modules/imports.
Qualified-self paths, leading-`::` paths, trait dispatch, and ambiguous targets
need an exact summary or remain unknown. Names bound inside the caller can shadow
module items; a body-level glob import disables local resolution for that
function.

Value paths also create edges: `run(helper)` propagates `helper`'s effects.
Lexically local values, `self`, and paths in compile-time positions do not create
value edges; calls in those positions are still recorded. Nodes correspond to
outermost `fn` items. Nested item tokens are scanned with their enclosing
function and do not become independent local nodes.

Octet repeatedly unions callee effects into callers until no set changes.
Recursive cycles converge over the finite effect vocabulary; this says nothing
about runtime termination. Admission requires zero policy, address, role, edge,
provider, inference, or denied-effect diagnostics.

## Artifacts and verification

<!-- r[impl octet.effect_closure.evidence] -->

```bash
cargo octet admit --profile deterministic-core --closure \
  --artifact-dir target/octet-admission \
  -- --target x86_64-unknown-linux-gnu
cargo octet admit verify --artifact-dir target/octet-admission --output-format json
```

The default artifact directory is `target/octet-admission`. Both `admit` and
`admit verify` resolve relative artifact paths from the workspace root. The
destination must be missing, empty, or an earlier admission bundle; Octet
refuses any other non-empty directory before deleting anything. A completed
attempt writes:

| Artifact | Contents |
| --- | --- |
| `check/` | strict-profile parent bundle |
| `command.txt` | normalized admission invocation |
| `workspace-policy.json` | exact consumed policy bytes |
| `dependency-graph.json` | `octet-effect-closure-dependency-graph/v2`: resolved providers, `build_context_blake3`, per-provider `provider_envelopes`, target/toolchain, and lock identity |
| `effect-closure.json` | `octet-effect-closure-receipt/v3`: canonical nodes and calls with resolution scope, `implementation_binding`, and `justification`; `binding_profile`, `provider_envelopes`, `justification_summary`, direct/closure effects, diagnostics, input identities, non-claims, and BLAKE3 receipt identity |
| `status.json`, `summary.txt`, `provenance.jsonl` | phase status, deterministic operator summary, and artifact hashes and parent links |

The receipt contract is
[`effect-closure-receipt.generated.ncl`](../standards/effect-closure/contracts/effect-closure-receipt.generated.ncl).

Verification checks the complete parent bundle, recomputes artifact identities,
and validates source, address, policy, provider, and role linkage. Admitted nodes
must equal the parent's function records; every summary must match a recorded
edge and be used. Relabelling a denied receipt as admitted fails validation.
Architecture admission receives the same checks through `cargo octet artifact
verify`.

Both verifiers read `schema_version` before decoding the receipt. Any schema
other than `octet-effect-closure-receipt/v3`, including
`octet-effect-closure-receipt/v1` and `octet-effect-closure-receipt/v2`, produces
an `unsupported effect-closure receipt schema` diagnostic. Rerun admission to
produce a v3 receipt.

Verification checks stored consistency without rerunning Cargo. Unkeyed hashes
provide no signer authentication or protection against coherent replacement of
all artifacts and trust roots.

## Kamacite effect handoff

<!-- r[impl octet.effect_closure.kamacite_mapping] -->
<!-- r[impl octet.effect_closure.kamacite_dispositions] -->
<!-- r[impl octet.effect_closure.kamacite_comparison] -->
<!-- r[impl octet.effect_closure.kamacite_cli] -->
<!-- r[impl octet.effect_closure.kamacite_handoff] -->
<!-- r[impl octet.effect_closure.kamacite_boundary] -->
<!-- r[verify octet.effect_closure.kamacite_fixtures] -->

Add `--kamacite-effect-profile PATH` to admission to compare admitted closure
against a frozen Kamacite effect-summary projection. The source and contracts
are `standards/effect-closure/kamacite-profile.ncl` and
`kamacite-contracts.ncl`; export with:

```bash
nickel typecheck standards/effect-closure/kamacite-profile.ncl
nickel export --format json standards/effect-closure/kamacite-profile.ncl \
  > standards/effect-closure/generated/kamacite-effect-profile.json
```

The profile binds the projection's exact identity and file hash. The checked-in
`fixtures/kamacite/effect-summary.json` is a local fixture, not a live cohort.
Octet neither invokes Kamacite nor implements its Preserves canonicalization.

Each emission rule binds an exact function address, optional reviewed call site,
provider, Kamacite operation, evidence reference, and non-claims. Duplicate,
stale, broad, or unreviewed mappings fail. Only `alloc` may be `profile-local`;
semantic emissions cannot discharge denied ambient effects.

| Comparison class | Admitted |
| --- | --- |
| `emitted-and-declared`, `profile-local` | yes |
| `declared-not-emitted` | yes; no coverage or dead-code claim |
| `emitted-not-declared`, `stale-identity`, `ambiguous-emission`, `unknown` | no |

Success writes `kamacite-effect-profile.json`, `kamacite-effect-summary.json`,
`kamacite-effect-comparison.json`, and `kamacite-effect-handoff.json`. Verification
re-derives each from stored parents. Updating the frozen cohort requires reviewed
identities, `projection_blake3`, and positive/negative fixtures.

The comparison records agreement with the supplied projection. It does not prove
complete Rust effects, runtime reachability, handler correctness, replay truth,
or release eligibility, and grants no runtime or publication authority.

## Valence dogfood

<!-- r[verify octet.effect_closure.dogfood] -->
<!-- r[verify octet.effect_closure.dogfood.initial] -->
<!-- r[verify octet.effect_closure.dogfood.final] -->

The recorded initial run found 78 unknown calls across 16 functions after a
successful direct check. Reviewed `core`, `alloc`, `std`, `blake3`, and
`serde_json` summaries reduced closure diagnostics to zero, allowing only
`alloc`; saved verification, repeatability, and tamper-negative evidence cover
those exact inputs. The claim covers two selected Valence production files,
not all of Valence or its dependencies.
