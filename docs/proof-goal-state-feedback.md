# Proof goal-state feedback

`octet-proof-goal-state/v1` is a deterministic obligation view in proof summaries: claim, assumptions, satisfied evidence, missing obligations, blockers, remediation commands, and non-claims.

For each `cargo octet prove` rail it uses policy ID, checked scope, selected rail, verifier outcome, receipt validation, written receipt BLAKE3 identity, formal-proof provenance digest/locator, and generated proof-card diagnostics. Blockers include missing receipts/provenance, digest mismatches, stale source/proof bindings, verifier failures, card diagnostics such as `manual_review_required`, unsupported tiers, and overbroad claims.

A blocked goal emits no `formal_proof` provenance. Its receipt and Aeneas stage artifacts remain BLAKE3-bound in `provenance.jsonl` as `manual_review_required`, with blockers in `human_action`. The rail status and card tier become `manual_review_required`; run diagnostics make the run `failed`. `cargo octet artifact verify` can still accept the bundle's integrity.

Proof-ref and artifact-verification diagnostics are separate: run `cargo octet proof-ref validate` and `cargo octet artifact verify` for those checks.

Remediation includes a runnable `cargo octet prove --explain` command preserving `--registry` or `--policy-artifacts-dir`, `--source`, and `--family`. It selects `--rail <policy-id>#rail-<N>` and writes to sibling `<artifact-dir>-explain`, preserving the reviewed bundle.

This is operator feedback: not Lean execution; not solver completeness; not whole-program correctness; not certification; not verified runtime proof. Starter `cargo octet check` needs no Lean. Proof rails remain opt-in and scoped to validated receipts/artifacts.
