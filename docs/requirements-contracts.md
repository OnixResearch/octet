# Reviewed requirement contracts and freshness

Octet evaluates requirement-to-evidence contracts authored in Nickel and exported to deterministic JSON. Its Rust-owned decision can be recomputed from retained contract, evidence, and source bytes.

## Commands

```bash
cargo octet requirements check \
  --contract standards/requirements/example-contract.json \
  --evidence standards/requirements/fixtures/example/evidence.json \
  --source-root . \
  --output artifacts/requirements/decision.json \
  --output-format json

cargo octet requirements verify \
  --contract standards/requirements/example-contract.json \
  --evidence standards/requirements/fixtures/example/evidence.json \
  --decision artifacts/requirements/decision.json \
  --source-root .

cargo octet requirements freshness \
  --contract standards/requirements/example-contract.json \
  --index artifacts/evidence-index.json \
  --output-format human
```

Build the freshness index with `cargo octet evidence-index codebase build`. Freshness is read-only and never executes a provider.

## Contract shape

Contracts declare a stable `contract_id`, reviewed specification path/BLAKE3 identity, and:

- clauses with IDs, required/optional status, disposition, scope, tier, allowed evidence IDs/classes, negative controls, source bindings, and freshness bindings;
- accepted assumptions with identities, trusted-boundary identities, affected clauses, and required empirical evidence;
- reasoned exclusions bound to the reviewed specification, and non-claims.

Dispositions are `formal_proof`, `empirical_check`, `accepted_assumption`, `unresolved`, and `excluded`. Matching an ID alone is insufficient.

## Evaluation rules

Required clauses need an allowed disposition and retained artifacts matching the evidence bundle's BLAKE3 identities. Formal-proof cards need passing status, `formal_proof` tier, allowed requirement/scope, matching source/specification, explicit non-claims, artifact identities, and any required provider evidence. Empirical evidence cannot substitute.

Required negative controls need attributable v2 rejection records with expected obligations and retained verifier evidence; failed status alone is insufficient. Changed assumptions or widened trusted boundaries change the decision identity and cannot inherit prior acceptance.

Missing execution, duplicate clause IDs, empty required inventories, unresolved required clauses, and unsupported dispositions fail closed. Human/JSON output retains exclusions, accepted assumptions, evidence modes, and limitations.

## Freshness rules

The same contract defines expected obligations. Each required clause reports:

| State | Meaning |
| --- | --- |
| `current` | Source, policy, tool, artifact, scope, and tier bindings all match. |
| `stale_binding` | Related records differ in direct bindings; expected/actual identities are shown. |
| `missing` | No related record; the index declares complete coverage. |
| `failed` | A directly bound record failed, was rejected, or is invalid. |
| `unsupported` | Matching record family or tier is unsupported. |
| `incomplete` | Index, snapshot, or bounded traversal cannot establish complete coverage. |

Bounded typed traversal uses shared labels/content identity only to establish relatedness, not causal dependency, proof invalidation, or proof support.

## Recomputation boundary

`requirements verify` compares recomputed identity, clause/assumption decisions, exclusions, aggregate result, and specification identity. It calls no AI, hosted provider, or signing service.

Contracts do not authenticate reviewers/producers or establish verifier soundness, whole-program correctness, semantic equivalence, or release eligibility. External producer authenticity belongs to opt-in artifact-authentication admission.
