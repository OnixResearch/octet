# Assurance profiles

An assurance profile declares required mechanisms and evidence for a component or candidate: owners, properties, assumptions, trusted base, scopes, commands, and non-claims. It is a declaration, not a passing receipt or release decision.

## Difference from strict Rust profiles

`cargo octet check --profile deterministic-core` selects Rust source/HIR policy. An assurance profile can require that policy alongside proofs, model checks, canonical identities, evidence links, and lifecycle gates. Ordinary `cargo octet check` does not evaluate assurance-profile Nickel source.

## Source and generated identity

The first profile uses these files under `standards/policies/assurance-profiles/`:

| File | Role |
| --- | --- |
| `onixos-lifecycle-proof.ncl` | Authored profile |
| `contracts.ncl` | Closed contract |
| `export-spec.ncl` | Export request |
| `generated/onixos-lifecycle-proof.json` | Generated profile |
| `generated/onixos-lifecycle-proof.manifest.json` | BLAKE3 manifest |

Octet's Nickel Export compatibility command and pinned `nickel-export-core` bind authored source, contract dependency, evaluator, command, output bytes/lengths, and digests. The output digest is the profile identity, also packaged as `generated/profile.blake3`.

## Profile fields

| Field | Meaning |
| --- | --- |
| `scope` | Repository, component, exact source paths. |
| `assumptions` | Named statements, owners, review methods. |
| `trusted_computing_base` | Required components and failure impact. |
| `mechanisms` | Owners, assurance planes, properties, linked IDs, non-claims. |
| `required_evidence` | Producer, artifact path/kind, verification role/scope, command, non-claims. |
| `non_claims` | Limits consumers must retain. |

Duplicate IDs, unresolved references, unused declarations, unsupported planes, empty required arrays, and unknown fields are rejected.

## OnixOS lifecycle pilot

`onixos-lifecycle-proof-v1` declares five planes:

| Plane | Pilot mechanism |
| --- | --- |
| construction | Strict Rust finite-core boundaries and Octet policy. |
| semantic design | Pure transitions bound to a canonical Kamacite FSM identity. |
| verification | Named Verus obligations and Kani physical-switch harnesses. |
| effect control | Packaged tools, explicit argv/source, no host fallback. |
| provenance and readiness | Kamacite identity, Valence linkage, Cairn gates, OnixOS candidate policy. |

Required Octet, Kamacite, Rust conformance, Verus, Kani, Valence, and Cairn artifacts are declarations, not observations of successful runs. The active OnixOS change owns completion status.

## Build and validate

```bash
nix build .#octet-assurance-profile-onixos-lifecycle --no-link --print-out-paths
```

```bash
nix build .#checks.x86_64-linux.assurance-profile-onixos-lifecycle --no-link -L
nix run .#octet-policy-validate
```

The package installs under `share/octet/assurance-profiles/onixos-lifecycle-proof-v1/`. Consumers must pin an immutable published Octet revision and own adoption, profile identity, evidence mapping, and rollback.

## Claim boundary

A passing profile check establishes typed declaration conformance and generated identity only. It does not establish evidence success, model completeness, verifier/compiler correctness, complete dependency safety, whole-program correctness, hardware isolation, zero trust, physical behavior, deployment success, or release eligibility.
