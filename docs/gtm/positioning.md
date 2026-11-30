# Positioning and messaging

## Category

Octet checks Rust against repository-owned lint and architecture policy and saves findings with verifiable artifact identities. The supported RC uses source-only Nix on `x86_64-linux`, pinned nightly Rust/Dylint, and `AGPL-3.0-or-later`.

## One-liners

**Short:** Rust policy checks with reviewable evidence.

**Expanded:** Octet runs 77 Dylint lints, applies checked-in policy, and saves local findings and provenance for code review and CI. Optional proof integrations cover explicitly selected properties.

## Audience

Rust systems teams that want consistent policy across human and agent-written patches, useful CI artifacts, or a place to connect scoped proof results to source.

## Problems

Policy is difficult to enforce when it lives only in review comments. Console logs are difficult to reuse when they omit source, configuration, or artifact identity.

## Value pillars

- **Policy in source:** review lint levels, scope, and architecture rules with code changes.
- **Local evidence:** retain JSONL/SARIF findings and provenance in consumer-controlled storage.
- **Incremental adoption:** select one owned crate, inspect findings, then promote chosen lint families.
- **Scoped proofs:** retain the property, verifier, source/model, and assumptions with proof receipts.

## Proof points

Use the [lint catalog](../lint-reference.md), [consumer commands](../consumer-guide.md), [artifact contract](../trust-boundary-evidence.md), and [release qualification record](../release-candidate.md). Historical downstream findings are examples for their recorded scope, not noise estimates for another workspace.

## Differentiation

Clippy provides broad Rust lints. Octet adds its own policy catalog, consumer configuration, artifact bundles, and optional architecture/proof workflows. It uses Dylint and can sit alongside Clippy, dependency checks, Miri, and verifiers.

## Objection handling

### "We already use Clippy. Why add Octet?"

Add it when the Octet catalog or saved policy evidence addresses a review need you have. Keep Clippy.

### "Dylint and nightly Rust are a hard sell."

The supported Nix path pins the compiler/plugin combination. Stable-only tooling requirements are incompatible with this cohort.

### "The AGPL is a problem for us."

State `AGPL-3.0-or-later` plainly and point to [LICENSE](../../LICENSE) and [notices](../../THIRD_PARTY_NOTICES.md).

### "Will this flood us with findings?"

Evaluate one owned crate and retain actual findings before choosing enforcement levels. Do not promise a warning count.

### "Does this prove our program is correct?"

No. Static findings and artifact integrity have narrower scope. Formal receipts cover their declared property/model and assumptions.

### "Why not just use Verus or Kani?"

Use a verifier for its supported properties. Octet can connect that evidence to the surrounding policy and review workflow.

### "Why is there no crates.io package?"

The qualified release path is source-only Nix. Registry and binary distribution need separate packaging and qualification.

## Message rules

Name the actual check and evidence it produces. Avoid correctness guarantees, certification claims, security scores, performance comparisons without measurements, or claims that every evidence integration performs formal proof.

## Naming

| Surface | Name |
| --- | --- |
| Product | Octet |
| Runner | `cargo-octet` / `cargo octet check` |
| Philosophy and lint namespace | Tiger Style / `tigerstyle::<lint>` |
| Repository | `OnixResearch/octet` |
| Compatibility names | `slotcar`, `tigerstyle`, `cargo-slotcar`, `cargo-tigerstyle` |

## Landing-page outline

The repository README should explain the tool, show installation and a first check, state support constraints, and link detailed guides. Keep release history and full command catalogs in their dedicated references.
