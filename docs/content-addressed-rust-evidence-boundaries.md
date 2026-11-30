# Content-addressed Rust evidence boundaries

Source-backed `object emit` uses `octet-source-token-v2` at the reviewed immutable
Valence pin. Saved v1 receipts remain readable, but replay against v2 source can
fail with an `object_set_hash` mismatch. Existing receipts, markers, pointers,
and approvals are never automatically rebound.

V2 preserves Rust token distinctions: punctuation spacing inside macros,
literals, doc-comment attributes, outer attributes, visibility, and split
modifiers affect identity when they change tokens. Ordinary trivia does not.
Review markers inside non-code cannot authorize an object. A comment-only change
may preserve token identity while invalidating a source-byte manifest.

The saved corpus is in
[`source-token-v2`](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/).
Its `candidate-source-manifest.json` is historical `PENDING` material; the
separate H2 `reviewed-source-manifest.json` binds audited source/reference bytes
and the upstream revision. Selected rails require those bindings and independent
saved-reference comparisons. Construction or self-replay alone is insufficient.

## Canonical v1 identity

`octet.function-object.v1` remains the v1 review/provenance identity: BLAKE3 over
canonical source-token object content. HIR, THIR, and MIR records may supplement
it but cannot replace it. The hash identifies evidence; it does not establish
behavioral correctness, semantic equivalence, or build correctness.

## HIR supplemental evidence boundary

Supplemental records must bind the object hash, exact toolchain, extractor and
schema versions, dependency summaries, and unresolved/macro/generated/cfg caveats.
They carry no cross-toolchain stability claim.

The source-token HIR pilot accepts source paths:

```bash
cargo octet object supplement emit --family hir --function checked src/lib.rs --output-format json
cargo octet object supplement check --family hir --receipt hir-supplement.json --function checked src/lib.rs --output-format json
```

Its `pilot-supported` status covers this emit/check contract, not general HIR
extraction. The rustc-backed spike instead accepts only selected fixtures:

```bash
cargo octet object supplement fixtures --family hir --spike rustc-hir-fixture --output-format json
cargo octet object supplement emit --family hir --spike rustc-hir-fixture --fixture-shape checked-arithmetic --output-format json
cargo octet object supplement check --family hir --spike rustc-hir-fixture --fixture-shape checked-arithmetic --receipt hir-spike.json --output-format json
```

Supported shapes are `checked-arithmetic` (default) and `branch-control-flow`.
The `octet-rustc-hir-fixture-spike` extractor binds exact `rustc -vV`/host identity,
fixture path/function/shape, observation hash, and extraction caveats. Arbitrary
rustc HIR extraction remains unsupported.

## MIR supplemental evidence boundary

MIR records must bind the same identities and explicitly mark absent or
incomplete call, panic, drop, async, unsafe, allocation, and effect summaries.
They cannot assume stability across compiler, target, optimization, feature, or
dependency changes.

The selected fixture contracts are:

| Family | Spike | Supported shapes | Extractor |
| --- | --- | --- | --- |
| MIR | `rustc-mir-fixture` | `checked-arithmetic`, `call-return`, `branch-control-flow` | `octet-rustc-mir-fixture-contract` |
| THIR | `rustc-thir-fixture` | `checked-arithmetic`, `call-return` | `octet-rustc-thir-fixture-contract` |

List selectors before choosing a fixture, then emit and check its receipt:

```bash
cargo octet object supplement fixtures --family mir --spike rustc-mir-fixture --output-format json
cargo octet object supplement emit --family mir --spike rustc-mir-fixture --fixture-shape call-return --output-format json
cargo octet object supplement check --family mir --spike rustc-mir-fixture --fixture-shape call-return --receipt mir-spike.json --output-format json
```

For THIR, use `--family thir --spike rustc-thir-fixture`. Both contracts bind
exact compiler/host identity, fixture context, object linkage, observations, and
caveats. Only selected shapes may report `pilot-supported`.

Default arbitrary-path MIR/THIR and unimplemented selectors remain
`unsupported-planned`. Replaying such a receipt checks its recorded fields; it
does not establish extractor support, semantic equivalence, or cache eligibility.

## Downstream ownership boundary

| Owner | Responsibility |
| --- | --- |
| Octet | Rust scanning, function objects, hashes, markers, pointers, diffs, bundles, and extraction receipts |
| Trellis | abstract admission models for definitions, dependencies, names, recursion, and effects |
| Cairn | lifecycle policy, gate execution, and validation around Octet bundles |
| Crunch/Mantle, Aspen | consume evidence identities under their own build, proof, CI, or runtime policies |

Consumers cannot infer build reproducibility or distributed runtime correctness
from an Octet hash.

## Pilot boundary

A consumer pilot should name selected source paths, Octet version/command,
object/bundle schema, checker/config/source/executor hashes, blocking caveats,
and replay command/receipt. Stronger correctness claims require separate
verification evidence.

## Required negative language

Describe this layer as content-addressed review/provenance identity or
toolchain-scoped supplemental evidence. Do not describe function hashes as
correctness proofs, assume compiler-independent MIR identity, or assign
consumer lifecycle and execution guarantees to Octet.
