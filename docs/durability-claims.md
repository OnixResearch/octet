# Durability claims

Octet detects selected durability mistakes in Rust source and validates linkage
to saved storage-fault evidence. It does not execute a fault producer or prove
filesystem/device durability.

## Declared boundaries

Copy `templates/durability-claims-profile.ncl` and
`standards/durability-claims/contracts.ncl`, export JSON, and configure:

```toml
[octet]
durability_profile_path = "durability-claims.json"
```

Each boundary declares a workspace-relative `source_scope`, `boundary_functions`,
`required_observation` (`synchronization` or `adapter-observation`),
`uncertain_outcome_types`, and optional `commit_surfaces`/`adapter_observations`.
Function selectors match `::`-separated trailing definition-path components,
ignoring a leading `crate::`.

No declaration means no durability findings. An invalid/unreadable profile reports
an error and leaves these lints inert.

## Findings

| Lint | Reports |
| --- | --- |
| `discarded_sync_result` | discarded, empty-handled, or unconditionally success-mapped `sync_all`, `sync_data`, or configured commit results |
| `flush_only_durability` | a declared boundary observed only through `Write::flush()` |
| `retry_sync_after_error` | retry on the same visible receiver without an intervening write, reopen, replacement, quarantine, or reconciliation |

Handle uncertain outcomes explicitly; no single repair establishes durability.

## Storage-fault assurance

Profiles under `standards/policies/assurance-profiles/storage-fault/` declare
required cases, including a negative case, and exact producer/Cairn receipt
identities. Validate saved evidence with:

```bash
octet-standards storage-fault-assurance \
  --profile storage-fault.json \
  --producer-receipt producer.json \
  --cairn-receipt cairn.json \
  --output json
```

Validation reads supplied files only. It rejects stale identities, missing/failed
cases, broken linkage, missing non-claims, and overclaims.

## Claim boundary

Source checks cover selected shapes in declared scopes; assurance checks cover
saved evidence linkage. Neither establishes that a synchronization, commit,
adapter observation, or fault campaign succeeded.
