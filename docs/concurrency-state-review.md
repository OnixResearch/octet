# Concurrency and distributed-state review guide

Review ownership, ordering, transitions, and recovery before tuning throughput.
Use the [checklist](../templates/concurrency-state-checklist.md) to record decisions.

## Shared-state inventory and ownership

List mutable cells, queues, caches, leases, timers, and replica tables. Name
one owner per resource, who may mutate it, and where authority crosses tasks,
threads, or peers.

## Lock ordering and peer ordering

Document the acquisition and release order for simultaneously held locks or
guards. Define deterministic traversal order where peer/resource order affects
retry or replay behavior.

## State-machine transitions and invariants

Name allowed transitions and their pre/postconditions. Prefer typed states and
one transition function over unrelated mutable flags.

For Octet's source-shape check:

- Mark pure `match (state, event)` transition cores with `#[octet::state_machine_core]`.
- Mark closed state/event enums with `#[octet::state_machine_enum]`.
- Give every pair an explicit arm, including invalid-transition results.
- Set `state_machine_core_scopes` and keep generated adapters in
  `state_machine_generated_adapter_scopes`.

`state_machine_exhaustiveness` rejects wildcard fallbacks, missing enum markers,
and mutation-coupled decisions. Its supported source shapes do not establish
protocol liveness or behavior outside the declared state/event domain.

## Message ordering, retries, and idempotence

State delivery assumptions: at-most-once, at-least-once, or deduplicated.
Identify the replay boundary and what makes repeated work safe after timeout,
crash, or leader change.

## Unsafe quarantine and escape hatches

Keep unsafe synchronization behind narrow safe wrappers. For unsafe, raw-pointer,
FFI, or lifetime-erasing seams, use an
[`UNSAFE-TRUST-BOUNDARY:` record](rust-idiom-guidance.md#unsafe-trusted-boundary-records).
Name caller obligations, invariants, bypasses, and selected dynamic checks.

## Reviewer prompts and failure handling

Block undocumented lock order, unowned mutation, ambiguous retries, and invalid
states repaired only by convention. Record an owner for accepted follow-ups;
escalate unresolved protocol or failure semantics to design review.
