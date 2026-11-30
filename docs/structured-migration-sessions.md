# Structured migration sessions

Migration sessions record name/path changes and their content identities for review.
The current apply command writes an operation manifest; it does not rewrite source.

## Session receipt

Schema `octet-structured-migration-session/v1` records:

- `session_id` and `migration_kind` (`namespace`, `lint-policy`, `config`, `command`, `artifact-layout`, or `evidence-schema`).
- `old_pointer` and `new_pointer` as mutable names or locators.
- `identity_evidence` with BLAKE3-backed identities when available.
- `compatibility` entries classified as `canonical`, `compatibility-alias`, `deprecated`, or `removal-target`.
- `affected_surfaces` split by `mutability`: `live`, `generated`, `archive-read-only`, or `mutable-archive`.
- `planned_operations` with `operation_kind` (`record-only`, `rewrite`, or `replace`) and `safety` (`safe` or `manual-review`), plus `verification_commands`, `todos`, `status`, and explicit `non_claims`.

Start from [the session template](../templates/structured-migration-session.json).

## Plan, status, verify

All inspection commands are non-mutating:

```sh
cargo octet migrate session plan --session migration-session.json --output-format json
cargo octet migrate session status --session migration-session.json --output-format json
cargo octet migrate session verify --session migration-session.json --output-format json
```

Verification rejects missing identities, unknown classifications, stale BLAKE3
pairs, missing alias/removal coverage, duplicate surface locators, and read-only
archive rewrites. Every rewrite/replace must target a declared surface; mutable
archives also require `archive_mutation_rationale`.

## Guarded apply

Apply accepts only `safe` + `record-only` operations:

```sh
cargo octet migrate session apply \
  --session migration-session.json \
  --operation-manifest artifacts/migration/operation-manifest.json \
  --output-format json
```

Use `--dry-run` to render the operation set. Repeated apply produces the same
manifest. Unsupported operations report `apply.unsupported_operation`; any
validation or operation diagnostic exits 1 without writing a manifest.

## Boundary

Structured migration sessions prove reviewed name-pointer and artifact linkage only. They do not prove behavioral correctness, semantic equivalence, source compatibility, or release safety without separate evidence.
