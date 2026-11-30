# API contract rail

This rail checks machine-contract evidence. Rust DTOs own runtime receipts and
command JSON; Nickel owns human-authored policy/config. External schemas and
other projects' tooling remain reference inputs.

## Reference inventory

| Reference | Pattern used |
| --- | --- |
| Dropshot | typed API surfaces and generated OpenAPI |
| Progenitor | generated-client fixtures |
| Typify | schema/Rust interoperability |
| Drift | compatibility diffs |
| openapi-lint | contract linting |
| dropshot-api-manager | managed promotion workflows |

These references grant no source-of-truth or promotion authority. Octet/Cairn gates
retain their own decisions.

## Compatibility classes

| Class | Meaning |
| --- | --- |
| `additive` | policy-accepted optional fields or other supported additions |
| `deprecated` | retained fields/aliases with a retirement path |
| `breaking` | removed required fields or tightened requirements; needs an explicit change record |
| `malformed` | hidden source authority or missing claim/non-claim boundary |
| `unsupported` | generator, dialect, or fixture outside the declared profile |

Generated-client fixtures must state: generated client success proves contract
consumption only, not API behavior correctness. Rail success does not establish
service behavior, evidence truth, exhaustive coverage, or release eligibility.
