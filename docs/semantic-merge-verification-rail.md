# Bounded semantic merge verification rail

This opt-in prototype checks a supplied four-version candidate over a finite
input domain. It is separate from `cargo octet check` and never applies or
constructs a merge.

## Question and boundary

For base `O`, variants `A` and `B`, and candidate `M`, each observable/input must
satisfy:

- If `A` changes `O`, `M` matches `A`.
- If `B` changes `O`, `M` matches `B`.
- If neither changes `O`, `M` preserves `O`.
- Incompatible changes by both variants make the relation unsatisfiable.

This sufficient preservation criterion can reject intentional integrations.
`verified` covers the declared finite domain, not developer intent or all inputs.

## Admitted subset

The model supports pure `i64` scalar functions: literals, positional arguments,
add/subtract/multiply/divide/remainder/negation, conditionals, and direct mapped
calls. Zero is false; other integers are true. Arithmetic is explicitly checked
or wrapping; division/remainder by zero abort in both profiles, and checked
overflow produces an abort observation.

Preconditions are conjunctions of per-argument comparisons. Empty admitted
domains produce `unknown`. Reachable callees must have identical semantic
identities in all variants unless they are themselves declared observables.

Memory, aliasing, external effects, dispatch, unsafe/FFI, concurrency, floats,
opaque macros, panics, nontermination, and exceptional control flow are outside
the profile. Unsupported constructs are not semantic conflicts.

## Item matching and source-to-IR correspondence

Every logical item needs an explicit role-tagged mapping. Renames, signature or
dependency changes, and missing items require reviewed mappings. Each variant
binds source-text and role-local subject identities; disagreements or swapped
roles are rejected.

The `syn` frontend emits a correspondence report binding source, program,
function inventory, obligation, and non-claims. This is syntactic correspondence,
not a proof of Rust semantics. Hand-authored IR remains supported.

## Rust frontend

`octet_merge_rail::frontend::parse_source` accepts plain functions with `i64`
parameters/returns, unsuffixed or `i64` literals, parameter references, arithmetic,
`if` expressions with both branches, and direct calls to admitted functions.

Local bindings, statement semicolons, mutable/destructuring parameters, generics,
methods, fields, indexing, macros, references, closures, async, floats, and other
types return `FrontendError`; no partial program is returned. `into_variant`,
`binding`, and `correspondence` expose the result for explicit role binding.

## Backend choice and trusted base

The default deterministic evaluator trusts the Rust scalar implementation,
arithmetic profile, relation checker, and canonical serialization. It uses no
solver.

Optional `LeanBackend` checks concrete observations against a fixed generated
encoding using pinned Lean. It supports checked arithmetic only. Its trusted
base includes the Lean kernel, encoding, and executable; it does not prove the
encoding's correspondence to Rust or quantify over other inputs. Rejection,
timeout, spawn failure, and nonzero exit are tool errors.

## Deterministic outcomes and receipts

Outcomes are `verified`, `counterexample`, `unknown`, `unsupported`, `timeout`,
and `tool-error`. Exhaustion and backend failure never become conflicts.

Receipts bind profile/frontend/model/verifier/backend, assumptions, role-tagged
sources and subjects, mappings, observables, dependencies, budgets, admission,
command, work counts, outcome, and non-claims. Validation recomputes identity.
Work counts are deterministic, not wall-clock measurements. Optional Pijul change
IDs record provenance only; clean application is not behavioral evidence.

## Executed experiment

The independently authored expectations are in
[`corpus.rs`](../crates/octet-merge-rail/src/corpus.rs). Run:

```sh
nix develop -c cargo run -p octet-merge-rail --bin octet-merge-rail-experiment
```

The recorded six-case experiment matched all expectations in 80 deterministic
work units:

| Cases | Recorded outcome |
| --- | --- |
| identical, independent-changes, equivalent-edits | `verified` |
| incompatible-changes | counterexample `incompatible@f` |
| lost-changes | counterexample `lost-a-change@f` |
| text-clean-semantic-interference | counterexample `interference@f` |

These are corpus results, not a general precision estimate.
[`negative_controls.rs`](../crates/octet-merge-rail/tests/negative_controls.rs)
covers invalid domains, mappings, bindings, dependencies, receipts, budgets,
and backend failure.

## Go/no-go decision

The prototype, bounded frontend, per-input Lean backend, and fixture experiment
are admitted for their stated scope. Production merge/release gating remains
**NO-GO** pending separately reviewed frontend correspondence, trusted base, and
proof obligations. Tests, hashes, lints, and Charon comparisons cannot be
relabelled merge proofs.

## Consumer non-claims

Preserve receipt scope and non-claims. A verdict supplies no automatic merge
admission, source mutation, whole-program correctness, semantic equivalence,
developer-intent recovery, release authority, or provider trust.

## Implementation

See [`model.rs`](../crates/octet-merge-rail/src/model.rs),
[`checker.rs`](../crates/octet-merge-rail/src/checker.rs),
[`frontend.rs`](../crates/octet-merge-rail/src/frontend.rs),
[`receipt.rs`](../crates/octet-merge-rail/src/receipt.rs), and
[`external_lean.rs`](../crates/octet-merge-rail/src/external_lean.rs).
