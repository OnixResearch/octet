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

The stored baseline contains **3,030 unique identities**, with semantic hash `b3:97c195b6f296e9eb6b7ef38b237c8a45fb9738f2e657740d02b5d283b146c4cf`. The flake expects **4,239 warning occurrences**. Repeated findings can share one stable ID.

These are checked-in expectations. Candidate qualification requires an actual run against the selected source, scope, configuration, and toolchain.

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

The gate requires zero new IDs, zero stale IDs, the matching baseline hash, repository-relative paths, and the expected occurrence count. Its negative copy adds a negated predicate and must exit `1` with exactly one new ID. Malformed metadata and Cargo failures exit `2`.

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
