# Octet documentation

## Start here

- [Consumer guide](consumer-guide.md): install, configure a workspace, run checks, and save CI artifacts.
- [Before and after](adoption-story.md#before-and-after-examples): concrete fixes for division, casts, queues, clock reads, unsafe APIs, and ignored errors.
- [First checked patch](examples/first-checked-rust-patch/README.md): capture a failing check, fix it, and verify the evidence.
- [Lint reference](lint-reference.md): all 77 lints, default levels, configuration, and scope details.
- [Rollout guide](downstream-rollout.md): introduce policy incrementally in an existing codebase.

## Configure policy

- [Strict Rust profiles](strict-rust-profiles.md): `robust`, `bounded-systems`, and `deterministic-core`.
- [Architecture policy](project-architecture-policy.md): crate boundaries, capabilities, and generated policy artifacts.
- [Effect closure](effect-closure-admission.md): admit a selected source region and inspect unresolved effects.
- [Rust idioms](rust-idiom-guidance.md) and [boolean APIs](boolean-api-modeling.md): interpret findings and choose repairs.
- [Function fingerprints](function-fingerprints.md): track reviewed source and detect drift.

## Work with evidence

- [Trust boundary](trust-boundary-evidence.md): what checks, artifact verification, and proof receipts establish.
- [Evidence index](evidence-codebase-index.md): query artifacts and render a local review page.
- [Proof implementation gaps](proof-implementation-gap.md): current coverage and limits.
- [Aeneas/Lean](aeneas-lean-proof-rail.md), [Kani](kani-panic-freedom-pilots.md), and [dynamic evidence](dynamic-evidence-profiles.md): optional integrations.
- [SARIF intake](sarif-intake.md) and [benchmark evidence](benchmark-evidence.md): import external results with their scope and provenance.

## Develop and release

- [Contributor guide](contributor-guide.md): repository layout and verification commands.
- [Policy contract](standards/policy-contract.md): registry ownership and enforcement requirements.
- [Release checklist](release-candidate.md): frozen source, required gates, and publication records.
- [Launch kit](gtm/README.md): positioning and draft announcements.

## References

See the [README references](../README.md#references) for Tiger Style and Evermeta.
