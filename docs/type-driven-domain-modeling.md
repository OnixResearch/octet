# Type-driven domain modeling

Use newtypes for domain identities, enums for exclusive states, and checked
constructors for canonical paths, nonempty values, sorted sets, and counts.
Wire DTOs remain Rust-owned; adapters validate them before typed core logic.

The finding-rendering adapter checks lint/group names, IDs, artifact locators,
severity, and one-based positions before JSONL/SARIF output. Valid wire fields
stay unchanged; malformed identities, paths, severities, and zero positions fail
before rendering.

## Nominal-domain policy

`standards/nominal-domains/catalog.ncl` defines domain symbols, raw representations,
core/compatibility scopes, wrappers, and constructor contracts. Its JSON export
feeds three lints:

| Lint | Checks |
| --- | --- |
| `primitive_domain_alias` | raw type aliases |
| `raw_domain_value` | registered fields/API values through references, `Vec`, `Option`, `Result`, and map keys |
| `newtype_invariant_bypass` | refined-wrapper escape paths |

Use checked adapters between wire DTOs and typed cores. Wire, FFI, protocol,
generated, and vendored scopes may stay structural through explicit exceptions.

## Rollout modes

| `nominal_domain_mode` | Behavior |
| --- | --- |
| omitted | default lint levels |
| `inventory` | non-blocking exact and suffix findings |
| `warn` | exact warnings only |
| `deny` | exact errors only |

Passing checks establish configured source-shape conformance, not authority,
secrecy, runtime correctness, or release eligibility.
