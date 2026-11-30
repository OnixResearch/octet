# Trust-boundary and evidence path

This guide explains what Octet evidence records, how to verify it, and which
claims each result supports.

## Source-to-gate flow

Run `cargo octet check` or the selected standards/proof command against explicit
source and policy. Retain its artifacts, verify the bundle, and apply the
consumer's CI or release policy to the recorded result.

## Evidence stack

| Layer | Purpose |
| --- | --- |
| Review guidance | Names engineering obligations and review questions |
| Static checks | Reports known source patterns through Dylint, JSON Lines, and SARIF |
| Policy checks | Evaluates declared Nickel policies and source constraints |
| Evidence records | Retains commands, scope, identities, outcomes, and parent links |

A receipt preserves a result; it does not increase that result's authority.

## Evidence tiers

| Tier | Meaning |
| --- | --- |
| `static_lint` | A compiler or external static-analysis finding |
| `policy_check` | A standards or registry-policy evaluation |
| `ui_fixture` | A diagnostic fixture or snapshot check |
| `autofix_verified` | A fix replay followed by a clean recheck |
| `transcript_assertion` | A recorded test, tool, or transcript observation |
| `formal_proof` | A validated, scoped verifier result with source, proof, toolchain, and receipt identities |
| `manual_review_required` | An unresolved obligation requiring human review |

For external rails, the rail kind determines the tier in both `--run` and
`--input` modes. `transcript_assertion` therefore does not establish that Octet
executed the tool. `cargo octet transcript` checks transcript structure and
records its BLAKE3 identity; it executes no commands.

## Checked-contract ladder

A checked contract names a requirement, invariant, or review obligation and its
evidence. It adds no Rust syntax.

| Check | Result |
| --- | --- |
| Advisory, warning, or deny lint policy | Findings and an operational gate decision |
| Standards or external analysis | A policy, static-analysis, or transcript receipt |
| Selected proof rail | A scoped formal-proof receipt if every admission check passes |
| Artifact verification and release review | Verified evidence bytes plus the consumer's release decision |

Record the requirement/policy ID, source scope, failure shape or invariant,
evidence tier, exact command, artifact location, remaining reviewer action, and
claim boundary. Diagnostic examples should identify the actual missing guard,
invalid state, or resource boundary. They are not solver counterexamples unless
a verifier receipt establishes that.

`ProofEvidenceRef` links a proof card to exact consumer source bytes and anchor
text. [Bounded transforms](bounded-evidence-transforms.md) normalize evidence
under named rules and budgets. Neither operation reruns a proof or establishes
semantic equivalence.

## Verus proof-path lane

Select a requirement or policy ID, its proof rail, source and proof targets, and
pinned verifier. Inspect the resulting receipt and proof card, then verify the
bundle.

| Command | Behavior |
| --- | --- |
| `cargo octet prove --list` | Lists matching rails without writing artifacts |
| `cargo octet prove --rail <policy-id[#rail-N]>` | Selects exact rails after family/source matching; unmatched selectors fail |
| `cargo octet prove --explain` | Executes selected rails with remediation for failures |
| `cargo octet prove` | Runs the configured verifier with bounded logs and writes receipts |
| `cargo octet proof-ref scaffold` / `validate` | Creates or checks source-to-proof linkage |
| `cargo octet artifact verify` | Recomputes saved identities and checks receipts and provenance |

A receipt earns `formal_proof` only when its selected goal has no blockers.
Blocked receipts and Aeneas stage artifacts use `manual_review_required`.
Exceeded log limits fail the rail. [Goal-state feedback](proof-goal-state-feedback.md)
lists assumptions, satisfied evidence, missing obligations, and remediation.

Proof references require exactly one matching card. Scaffold refuses to
overwrite its proof-card or source input. Claim wording is checked per clause:
negating one occurrence does not excuse an affirmative claim elsewhere. These
commands neither rerun Verus nor emit new formal-proof provenance.

Bundle verification requires provenance scope to match the receipt's scope
(or the card's source scope when the receipt has none). A fixture proof cannot
be relabelled as production evidence. `evidence-log-manifest.json` is accepted
only in prove bundles, for raw logs under `proofs/`.

`--emit-valence-provenance <path>` exports only after verification succeeds and
refuses a destination inside the verified bundle. The export retains receipt
envelopes, artifact identities, typed edges, source scope, tiers, parent links,
and claim boundaries.
r[impl octet.evidence_provenance.valence_export.boundary]
r[impl octet.evidence_provenance.valence_export.boundary_hardened]

Hegel receipts retain their property IDs, requirements, source hashes, and
bounded generated-testing scope.
r[verify octet.evidence_provenance.valence_export.hegel_receipts.boundary]
The adapter does not establish release eligibility, Mantle inclusion, semantic
equivalence, verifier soundness, or requirement satisfaction, and cannot promote
lint, policy, imported, or manual-review evidence to formal proof.
r[verify octet.evidence_provenance.valence_export.not_release_claim]
r[verify octet.evidence_provenance.valence_export.boundary.dependency_direction]

`standards/proof-claims/catalog.ncl` registers claim IDs, scope, tier, allowed
cards, required artifacts, owners, and explicit aliases. Several aliases may
name one claim; alias IDs must not collide. Catalog validation checks references,
not proof success.

Proof package locks bind the rail manifest, source/proof bytes, argv,
environment allowlist, pass signal, trust boundary, toolchain, and available
closure graph. Validation is offline. Receipts must name both the producer and
its registered deterministic checker, plus the lock identity. Missing or stale
bindings, an unregistered checker, or overbroad claims block formal admission.

Imported Trellis bundles are declared in `standards/proof-imports/trellis.ncl`
and exported to `standards/proof-imports/generated/trellis-proof-imports.json`.
Their revision, source, proof, log, and receipt hashes identify exact bytes.
They remain external/manual-review evidence until Octet reruns the selected
proof with pinned tools and validates its own receipt.

ChaosControl input contracts bind the consumer, Octet profile, crate scope,
registry/optional Trellis manifest, revision, and expected command. Validating
that binding does not execute ChaosControl or prove its runtime behavior.

## Trust-boundary source prefixes

`cargo octet prove --candidates` prioritizes unproven allowances whose source
path equals or starts with a prefix in this machine-read block:

```text trust-boundary-prefixes
src/verified/
cargo-octet/src/proof_ref.rs
cargo-octet/src/prove.rs
crates/octet-standards/src/formal_proof.rs
crates/octet-standards/src/proof.rs
```

Prefixes select review priority, not correctness. Keep them narrow.

## Provenance chain

Each record binds a source ID, checker ID, evidence tier, artifact locator,
BLAKE3 hash, and checked scope. Parent links connect derived evidence to its
inputs; missing parents and cycles are rejected. IDs stay within their registered
producer families.

Before promotion, compare the claimed scope, checker, and tier with the retained
receipt and run `cargo octet artifact verify`. A valid bundle can record a failed
check. Verification checks stored evidence, not a fresh execution or the truth
of the analyzed program.

## What Octet does not claim

Static and policy checks cover selected patterns and declarations. Proofs cover
their named property, model, bindings, tools, and assumptions. Neither a clean
lint run nor intact artifact hashes establish whole-program correctness,
business-domain validity, certification, or release eligibility. See the
[proof-to-implementation gap](proof-implementation-gap.md).

## Controlled deployment posture

Octet runs locally or in consumer CI and writes to the selected artifact
directory. It requires no Octet-hosted upload service. Consumers control their
CI logs, storage, and downstream integrations.

Use the supported source-only Nix package on `x86_64-linux`. Pin the selected
revision and toolchain. Tag `v0.1.1-rc.1` selects qualified source
`4aba4019f77f95cb9c3e25ff27964898d708cef0` in `OnixResearch/octet`.
Historical receipts retain their original identities; see
[release-candidate.md](release-candidate.md) for qualification evidence.

### Regulated-consumer checklist

- Pin Octet and check in `dylint.toml` plus workspace scope.
- Retain commands, status, findings, and provenance in a dedicated artifact directory.
- Verify each selected check/proof/external-evidence bundle separately.
- Record the smoke run and reviewer decision used to promote the gate.

## Trust-boundary and evidence-path index

- [Consumer setup](consumer-guide.md) and [rollout](downstream-rollout.md)
- [Evidence tiers](#evidence-tiers), [checked contracts](#checked-contract-ladder), and [provenance](#provenance-chain)
- [Proof feedback](proof-goal-state-feedback.md) and [proof-to-implementation gaps](proof-implementation-gap.md)
- [Domain modeling](type-driven-domain-modeling.md) and [effect ports](effect-capability-ports.md)
- [Bounded transforms](bounded-evidence-transforms.md)

## Binary debug-map evidence references

r[impl octet.evidence_provenance.binary_debug_map_profile]
r[impl octet.evidence_provenance.binary_debug_map_linkage]
r[impl octet.evidence_provenance.binary_debug_map_failure_boundary]
r[impl octet.evidence_provenance.binary_debug_map_handoff]

## Artifact bundle and architecture gate traceability

Requirement links for artifact verification and architecture gates; these annotations add no behavioral evidence.

r[impl octet.artifact_bundle_verification.command]
r[impl octet.artifact_bundle_verification.command.local]
r[impl octet.artifact_bundle_verification.command.deterministic_output]
r[impl octet.artifact_bundle_verification.complete_bundle]
r[impl octet.artifact_bundle_verification.complete_bundle.passes]
r[impl octet.artifact_bundle_verification.complete_bundle.exact]
r[impl octet.artifact_bundle_verification.fail_closed]
r[impl octet.artifact_bundle_verification.fail_closed.file_set]
r[impl octet.artifact_bundle_verification.fail_closed.provenance]
r[impl octet.artifact_bundle_verification.cap_std_boundary.root_wrappers]
r[impl octet.artifact_bundle_verification.cap_std_boundary.tests.positive]
r[impl octet.artifact_bundle_verification.cap_std_boundary.tests.negative]
r[impl octet.artifact_bundle_verification.cap_std_boundary.dependency]
r[impl octet.artifact_bundle_verification.cap_std_boundary.conversion]
r[impl octet.artifact_bundle_verification.cap_std_boundary.docs]
r[impl octet.artifact_bundle_verification.cap_std_boundary.validation]
r[impl octet.project_architecture_gate.orchestration]
r[impl octet.project_architecture_gate.input_integrity]
r[impl octet.project_architecture_gate.role_graph]
r[impl octet.project_architecture_gate.fcis]
r[impl octet.project_architecture_gate.modes]
r[impl octet.project_architecture_gate.admission]
r[impl octet.project_architecture_gate.waivers]
r[impl octet.project_architecture_gate.evidence]
r[impl octet.project_architecture_gate.compatibility]
r[impl octet.project_architecture_gate.verification]
r[impl octet.project_architecture_gate.authority_scoped_receipt_ids]
r[impl octet.project_architecture_gate.test_ownership]
