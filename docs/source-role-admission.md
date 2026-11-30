# Source-role admission

The architecture evaluator makes package-level decisions. It cannot apply a
different role to part of that package.

A recorded Workday control exposed this: a composition-root package contained a
file declared domain-core with dormant `std::fs::read`. The old gate reported
clean because it applied the package's filesystem permission to the child.
Artifact integrity did not establish the declared boundary.

## Fail-closed rule

Every declared source role with selected item definitions must match its package
role. Mismatch produces integration error `source-role-unit-mismatch` in every
mode, including inventory and advisory. Type uses/implementations do not transfer
source ownership. `test` and `generated` cannot override package roles; an
unselected source establishes no coverage.

Matching roles remain valid. The gate does not infer replacement roles or change
the policy/receipt schema.

## Remaining capability

Keep source and package roles aligned until fact-level ownership supports mixed
packages across effects, ports, constructors, inward types, unknowns, and authority
protocols. Rejecting mismatches does not establish complete source selection or
feature coverage.
