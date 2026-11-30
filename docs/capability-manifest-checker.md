# Capability manifest checker

Declare effect authority in `standards/policies/registry.ncl`, validate it with
`standards/policies/contracts.ncl`, and export it for architecture checks:

```sh
octet-standards check --family architecture
```

A capability-api mechanism declares `strict` or `advisory` enforcement, scope
classes, capability families, forbidden core effects, accepted traits/tokens,
shell interpreters, deterministic handlers, artifacts, and replay commands.
The contracts define the accepted scope/family vocabulary.

JSON adds `capability_reports`; Markdown uses `Capability Manifest Reports`.
Observations identify scope, capability, matched source shape, lint IDs, evidence
tier, replay artifact, and acceptance/diagnostic status.

Strict manifests require core scopes and success/failure handler evidence.
Handlers, artifact paths, and replay commands pair by position and must have equal
lengths. Paths match exactly or on whole trailing components:
`fixtures/legacy_tests/fs-handler.txt` cannot satisfy `tests/fs-handler.txt`.
Unknown scopes/families fail Nickel validation.

Coverage markers are ASCII case-insensitive whole words/phrases:

| Path | Accepted markers |
| --- | --- |
| success | `success`, `succeeds`, `ok`, `happy path` |
| failure | `failure`, `fails`, `error`, `sad path` |

Use labelled lines such as `success path: fake clock returns deterministic millis`
and `failure path: fake clock returns configured error`. Substrings such as
`token`/`terror` do not count as `ok`/`error`.

## Boundaries

The checker validates declared policy and observed source shapes. It does not
infer transitive effects, add Rust effect types, or establish whole-program
purity or runtime correctness.
