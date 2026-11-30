# Resilience review guide

Record the failure, its design cause, and the recovery contract. Use the
[five-whys template](../templates/five-whys-architecture.md) for incident reviews.

## Incident, symptom, and immediate workaround

Describe the user-visible symptom or alert, who observed it, and the workaround
that restored service. Keep the workaround separate from the explanation.

## Five whys to the design decision

Trace the symptom to a specific default, coupling, boundary, or ownership gap.
A restart or retry explains recovery, not why the incident recurs.

## Boundary, blast radius, and affected invariants

Name the failed component or dependency, affected tenants/data/peers, and the
ordering, durability, or safety invariants at risk. Identify what stayed healthy.

## Retry, replay, idempotence, and degradation

For each repeatable operation, specify its idempotency key, deduplication rule,
sequence boundary, compensating action, or non-repeatable contract. Define the
minimum service and guarantees retained in degraded mode.

## Fail-open vs fail-closed

Choose whether failure stops the operation, permits reduced assurance, or
switches to a smaller service. State the availability, data, security, and user
consequences of that choice.

## Reviewer prompts and follow-ups

Assign each design fix, test, or observability change an owner and acceptance
evidence. Block vague recovery semantics or implicit degradation. The review
should explain how the design changes, not just how to restart faster.
