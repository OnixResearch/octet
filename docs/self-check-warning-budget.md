# Self-check warning budget

Octet ratchets its `--workspace --lib` self-check against a reviewed set of stable finding IDs. The [baseline JSON](../standards/self-check-warning-budget/octet-baseline.json) is the source of accepted identities; the `cargo-octet-self-check` check in [flake.nix](../flake.nix) owns the occurrence expectation.

<!-- r[impl octet.runner_self_check.inventory] -->
<!-- r[impl octet.runner_self_check.warning_budget] -->
<!-- r[impl octet.runner_self_check.warning_budget.reduction] -->
<!-- r[impl octet.runner_self_check.warning_budget.reduction.public_unsafe_abi] -->
<!-- r[impl octet.runner_self_check.warning_budget.reduction.standards_resource] -->
<!-- r[impl octet.runner_self_check.warning_budget.reduction.standards_report] -->
<!-- r[impl octet.runner_self_check.warning_budget.reduction.standards_policy_evaluation] -->
<!-- r[verify octet.runner_self_check.warning_budget.baseline] -->
<!-- r[verify octet.runner_self_check.failure_diagnostics] -->
<!-- r[verify octet.runner_self_check.warning_budget.semantic_refresh] -->

## Stored budget and qualification status

The stored baseline contains **2,992 unique stable identities**, with semantic
`baseline_hash` `b3:6da532d52def70f6ee90ae1d1bf48f33ef4daf90465430a5e0b21253cb710c7c`.
The baseline file's BLAKE3 identity is
`b3:9b51dc69b1557202263b6734477a89864f5ff09ab5570f40bd41eaca3e26be31`.
The flake expects **4,182 warning occurrences**; repeated findings can share
one ID.

These are checked-in expectations, not owner approval of new findings or a
qualification result for PR #46. Qualification requires an actual run against
the exact source, scope, configuration, toolchain, and stored baseline.

## Historical inventory and reductions

Earlier reductions removed redundant imports, improved predicate naming, and split oversized modules. Their counts describe older source revisions; use the matching baseline and receipts when replaying them. Do not compare a historical table with a current run as if the scopes were identical.

<!-- r[verify octet.runner_self_check.warning_budget.reduction.old_baseline] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.refresh] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.public_unsafe_abi.old_baseline] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.public_unsafe_abi.refresh] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_resource.old_baseline] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_resource.refresh] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_report.old_baseline] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_report.refresh] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_policy_evaluation.old_baseline] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_policy_evaluation.refresh] -->

## Gate behavior

The PR #38 [warning-budget refresh](../.cairn/archive/1970-01-01-refresh-self-check-warning-budget-pr38/evidence/baseline-refresh.txt)
recorded 4,230 occurrences and 3,021 stable identities; its
[CLI refresh](../.cairn/archive/1970-01-01-refresh-self-check-budget-pr38-cli/evidence/baseline-refresh.txt)
recorded 4,231 and 3,022. The earlier 4,239/3,030, 4,337/3,160, and 2,665/1,815
pairs are also historical, not the current budget.

The gate compares structured output with the checked-in baseline. It requires
zero new IDs, zero stale IDs, a matching baseline hash, repository-relative
paths, and the expected occurrence count. A writable negative copy adds one
behavior-preserving, intentionally negated predicate binding and must exit `1`
with exactly one new ID. Malformed metadata and Cargo-child failures exit `2`.

<!-- r[verify octet.runner_self_check.warning_budget.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.public_unsafe_abi.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_resource.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_report.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_policy_evaluation.regression] -->
<!-- r[verify octet.runner_self_check.warning_budget.cleanup] -->

Generate a candidate refresh separately:

```bash
nix run .#cargo-octet -- check \
  --output-format json \
  --artifact-dir target/self-check-warning-budget \
  --write-baseline target/octet-baseline.json
```

Review additions, removals, lint/domain counts, paths, and hash before replacing the accepted file. Prune resolved findings; their removal does not authorize unrelated additions.

## Boundaries

<!-- r[impl octet.runner_self_check.warning_budget.boundary] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.boundary] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.public_unsafe_abi.boundary] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_resource.boundary] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_report.boundary] -->
<!-- r[verify octet.runner_self_check.warning_budget.reduction.standards_policy_evaluation.boundary] -->

A successful comparison establishes membership in the reviewed warning set for this library scope. It does not establish that accepted warnings are harmless, cover other Cargo targets, or qualify a release.
