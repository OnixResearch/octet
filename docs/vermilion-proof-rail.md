# Vermilion proof rail evaluation

**Status:** typed contracts and fixtures, a measured u64 pilot, and a
recorded-only canary rail exist. Refinement to the plain Rust executable and
cross-provider proof agreement remain open.

## Implemented surface

All provider files live under `standards/proof-rails/vermilion-lean/`:

| Surface | Path |
| --- | --- |
| Provider and export | `profile.ncl`, `generated/profile.json` |
| Contracts and compatibility | `contracts.ncl`, `compatibility-matrix.ncl` |
| Pilot contract and source | `pilot-contract.ncl`, `pilot/src/lib.rs` |
| Statement bytes | `pilot/semantic-spec.txt` |
| Receipt and negative fixtures | `fixtures/valid/complete-receipt.json`, `fixtures/negative-matrix.json` |

Typed validators/comparison live in `crates/octet-standards/src/vermilion/`.
They do not execute a provider. The separate canary rail imports measured
observations through `cargo octet prove`; starter lint checks are unchanged.

## Pilot contract

```rust
pub fn increment_checked(value: u64) -> Option<u64> {
    if value < u64::MAX { Some(value + 1) } else { None }
}
```

The hashed statement declares a 64-bit unsigned input, precondition
`value < u64::MAX`, result `Some(value + 1)`, `None` on overflow, and a single
terminating call. An unrestricted `nat` lemma does not establish this contract.

## Provider pins

Observed from the [Vermilion repository](https://github.com/ilyasergey/vermilion) at
`7c83bbca96940538eb282a67ca923893e5aa0e06`:

| Component | Pin |
| --- | --- |
| Vermilion | `7c83bbca96940538eb282a67ca923893e5aa0e06` |
| Verus front/middle end | `ilyasergey/verus` branch `dev` at `48600836424a79420589c56d86e720236a029811` |
| vstd | `48600836424a79420589c56d86e720236a029811` |
| Lean | `leanprover/lean4:v4.33.0` |
| Mathlib | `db584cd6d46c92f209a44c0f1c829460d327499d` |
| `lake-manifest.json` | `b3:a18fdfb10b7b53cc0368b088cd5d505ef811293ce639112a57db3f9b93a79479` |
| cvc5 (via lean-cvc5) | `7e3365990661b697ccb30e92d6912f4cc6589322` |
| Checker | `vrml_check`, twin check required, `--skip-identical` |

Profile identity:
`b3:a95f705436b12445d3d3cb6b7f794cf37f1e610349c1cb24725e5fd0abf65fab`.
Compatibility-matrix identity:
`b3:285ca956a570428c2b748003c145868a20ccf33df645c66ab02200ccd942a9b7`.
Pilot contract identity:
`b3:0da2a0d4a04c259384a86b91bef1565aad103b6beb315e4a6377f396f0ce3839`.

Changing any pin requires a fresh compatibility run and regenerated receipts;
updating one identity alone is rejected by construction.

## Receipt contract

The typed receipt binds provider/profile/matrix/contract identities; statement,
width and overflow semantics; source item/span/hash; all compiler, translator,
backend, solver and audit identities; argv, environment and limits; generated
artifacts and twins; obligations, assumptions, axioms, refinement bridges;
checker completeness/status/counts; and outcome/evidence role.

Validation rejects drift, substitution, missing/unexpected obligations,
undeclared trust, proof holes, incomplete/empty checking, absent audits,
tampering, and overclaims. Synthetic positive fixtures remain `recorded_only`.
Only a complete `provider_run` receipt may request a `property` role, scoped to
its exact obligations.

## Outcome vocabulary

| Outcome | Meaning |
| --- | --- |
| `supported` | Required obligations checked and bindings matched |
| `blocked` | A complete reviewed language/toolchain blocker, including absent pinned closure |
| `failed` | Execution/validation failure, timeout, exhaustion, or tool error |

These map to the same-named Aeneas consumer outcomes.

## Comparison vocabulary

`compare` produces one closed category and never merges authority:

| Category | Condition | Aeneas mapping | Vermilion mapping |
| --- | --- | --- | --- |
| `comparable_agreement` | All routes checked the same property, semantics, and bridges. | none | none |
| `semantic_mismatch` | Same property identity, different width/overflow/precondition/result. | `failed` | `failed` |
| `incomparable_claims` | Different property identities or an open refinement bridge. | none | none |
| `proof_failure` | An executed provider rejected an obligation. | `failed` | `failed` |
| `unsupported_or_blocked` | A provider was unsupported or its closure was unavailable. | `blocked` | `blocked` |
| `timeout_or_exhaustion` | A provider exhausted its budget. | `failed` | `failed` |
| `tool_error` | A provider or surrounding tool failed to execute. | `failed` | `failed` |

`comparable_agreement` sets `evidence_merge = false`. Verus and Vermilion share
a front end, and Vermilion and Aeneas share a Lean kernel, so agreement is not
independent soundness, majority-vote success, or release eligibility.

## Claim and trust matrix

| Route | Checked property | Trusted boundary |
| --- | --- | --- |
| Verus/Z3 | Named Verus property | Verus elaboration/VC placement, Z3, vstd |
| Vermilion/Lean | Named theorem for generated obligations | Verus front end, lowering/generator, prelude, Lean/axioms, complete fresh reporting |
| Aeneas/Lean | Named theorem over generated functional model | Charon, Aeneas, model conventions, maintained theorem, Lean |

None establishes translator/verifier soundness, executable refinement, or
whole-program correctness. Hashes establish byte identity. The Aeneas maintained
theorem `aeneas.consumer.increment-matches-model` concerns a `u32` fixture;
its bridge to this u64 contract is open. Vermilion's executable bridge is also
open.

## Negative controls

`fixtures/negative-matrix.json` covers source/spec/provider substitution,
weakened preconditions, width/overflow confusion, stale outputs/twins,
missing/unexpected obligations and axioms, holes, interrupted/empty checking,
missing checker/audit, tampering, overclaim, and absent closure. Route comparison
also rejects a `nat` lemma used as a u64 proof without refinement.

## Open obligations

- `pilot.increment.refinement-to-spec`: relate the Vermilion obligations to
  the ordinary Rust executable.
- `pilot.verus.plain-rust-refinement`: relate ordinary Rust to the production
  Verus u64 model in `verus/proofs/checked_increment_bound.rs`.
- `pilot.aeneas.u32-to-u64-checked`: bridge the shipped Aeneas u32 fixture.
- Formal integration of typed Vermilion receipts requires separate admission;
  the recorded canary path below is not that integration.

## Measurement basis

The 2026-11-09 records report built Vermilion `7c83bbc`, Verus `4860083`, Lean
4.33.0, Mathlib, cvc5, Aeneas `bc2eb6f9`, and Charon `cb50ff16` closures. The
Aeneas/Charon closure passed four live compatibility tests. See
`standards/proof-rails/vermilion-lean/evidence/2026-11-09-aeneas-charon-closure.md`.

The recorded `m1-pipeline` canary passed 3/3 obligations; the
`2026-11-09-u64-pilot/` run passed 2/2 with zero `sorry` and a kernel-checked
proof twin. These are dated observations, not fresh execution by this guide.
The original local executable probe was:

```console
for t in vermilion lean lake aeneas charon cvc5; do
  printf '%-10s ' "$t"; command -v "$t" 2>/dev/null || echo MISSING
done
```

## Recorded-only measured canary rail

`cargo octet prove --rail octet.vermilion_canary_rail.recorded` validates the
retained u64 receipt against reviewed tool pins, source hash, obligation counts,
outcome, and boundaries. It executes no provider. Its card is
`manual_review_required`, has no `formal_proof_envelope`, and retains
recorded-only provenance through artifact verification and Valence export.

The measured canary is separate from the synthetic
`octet-vermilion-proof-receipt/v1` fixture. Neither receives formal-proof
promotion from this path.

## Go/no-go recommendation

Use the contracts, comparison vocabulary, negative fixtures, and measured
canary as recorded evidence. Keep cross-provider agreement and executable
refinement blocked until the three named bridges are checked. The next step is
to establish those bridges and rerun comparison, not to relabel the canary.

## Reproduce the pure checks

```console
cargo test -p octet-standards --test vermilion_canary
cargo test -p cargo-octet --lib canary_rail_validates_measured_receipt
cargo test -p octet-standards vermilion --lib
cargo fmt --check
cargo clippy -p octet -p cargo-octet --all-targets -- -D warnings
nickel typecheck standards/proof-rails/vermilion-lean/contracts.ncl
nickel export --format json standards/proof-rails/vermilion-lean/profile.ncl \
  | cmp - standards/proof-rails/vermilion-lean/generated/profile.json
```

Run inside `nix develop`. These commands check contracts and fixtures; they do not execute Vermilion.
