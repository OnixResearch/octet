# AeneasVerif integration roadmap

Current integration and ownership; proposed translators remain future work.

## Current state

Octet provides pinned Aeneas/Charon/Lean proof execution, a selected external
consumer contract, and recorded Charon semantic analysis. It has no Eurydice or
Scylla execution rail.

## Ownership

| Surface | Owner |
| --- | --- |
| Provider execution, admission, receipts | Octet |
| Source selection, theorem intent, requirement mapping | Consumer repository |
| Evidence identity and linkage | Valence |
| Build inputs, outputs, and observations | Mantle |
| Lifecycle gates and readiness | Repo-local Cairn |
| Exact artifact transport | Kamacite |
| Bounded differential observations | ChaosControl |

## Stage one: reusable Aeneas consumer contract

The [consumer contract](aeneas-consumer-contract.md) is implemented for a reviewed
external fixture. It binds exact consumer source and maintained theorem files
to Octet's provider policy. Consumers, including the Trellis `abs_diff` pilot,
must pin an immutable Octet revision and retain their own supported or blocked
result. Shared provider pins do not establish downstream compatibility.

## Stage two: Eurydice Rust-to-C export

A proposed optional rail would bind source selection, Eurydice-specific Charon
options, LLBC/KaRaMeL inputs, generated C, diagnostics, panic/termination
assumptions, tool/target/resource identities, and positive/negative fixtures.
It must independently validate extraction compatibility.

A shared source identity can link Aeneas theorem evidence with a separate C
export receipt. It does not transfer the theorem to generated C. Mantle may
build that output; ChaosControl may compare bounded Rust/C behavior. Start this
stage only after stable Trellis consumer evidence exists.

## Stage three: Scylla C-to-Rust migration

A proposed experimental rail would select one C corpus and bind source bytes,
translation units, Clang/Scylla/KaRaMeL identities, annotations/manual rewrites,
generated Rust, diagnostics, unsupported constructs, and positive/negative
fixtures.

Generated Rust may enter ordinary Octet checks and proof rails. Equivalence to
the original C needs separate evidence. Valence lineage requires a concrete
producer schema; Cairn gates the migration campaign. A real corpus and bounded
acceptance policy are prerequisites.

## Stable boundaries

Raw LLBC is provider-versioned, not a stable stack API. Build, transport, linkage,
and lifecycle owners do not acquire theorem or translator authority. An Aeneas
receipt supports its named theorem over exact generated code under recorded
assumptions; differential tests do not prove semantic equivalence.

## Upstream references

- [Charon](https://github.com/AeneasVerif/charon): Rust extraction to LLBC.
- [Aeneas](https://github.com/AeneasVerif/aeneas): supported Rust models to proof assistants.
- [Eurydice](https://github.com/AeneasVerif/eurydice): Rust through Charon/KaRaMeL to C.
- [Scylla](https://github.com/AeneasVerif/scylla): experimental C-to-Rust translation.
