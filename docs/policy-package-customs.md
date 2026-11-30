# Policy package customs gate

`octet-standards customs-gate` checks local policy packages before promotion. The [manifest contract](../standards/policy-packages/contracts.ncl) accepts `policy`, `profile`, `template`, `proof-rail`, `generated-contract`, and `contract` packages.

Declare ownership, source/generated paths, registry families, generation/validation commands, fixtures, provenance, license notes, claim limits, and manual review actions. The gate checks:

- Registry coverage: `promotable` and `existing` packages need at least one family.
- Positive and negative fixtures, plus checked-in source inventory.
- Generated-artifact freshness. Promotable/existing packages other than `proof-rail` need a generated artifact or deterministic `nickel export` / `nickel-export-manifest` command.
- Declared generation/validation commands are screened for remote-fetch patterns when `remote_fetches_allowed = false`. The gate does not execute or sandbox them.
- No raw secrets in sources, fixtures, or generated artifacts.

The case-insensitive, line-based secret scan flags PEM private-key headers and credential keys followed by `=` or `:`. For example, `password="x"`, `client_secret = x`, and `{"api_key": "x"}` fail; `tokenizer` and `secretary` do not. A `secret_exclusion_rationale` can excuse secret-shaped text only for `non-candidate` packages.

The deterministic report checks these declared obligations. Package review still needs to assess source trust, security, and licensing; the secret scan is not exhaustive.
