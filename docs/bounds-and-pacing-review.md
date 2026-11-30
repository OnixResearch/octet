# Bounds and pacing review guide

For each resource, record its owner, limit, release condition, and overload
behavior. Use the [checklist](../templates/bounds-and-pacing-checklist.md) in a review.

## Allocation lifetime and ownership

Name who allocates and retains each buffer, cache, or batch. State what frees
or resets it: scope exit, acknowledgement, flush, timeout, or restart.

## Startup sizing and post-init bounds

Separate startup allocation from steady-state growth. Give each size a number
or formula, and bound every resource that can still grow after initialization.

## Queues, buffers, and backpressure

Each queue needs an item or byte limit, a batch/drain rule, and an overflow
response. State whether a full queue blocks, sheds work, retries later, or fails.

## External-event pacing

Name the intake owner and buffering point for packets, timers, callbacks, and
other external events. Define the polling, credit, or dequeue rule, including
ordering, fairness, and maximum lag under bursts or stalls.

## Batch and work budgeting

Bound each pass in items, bytes, time, or CPU steps. State when it yields to
other work. “Drain until empty” needs a stronger bound when producers can
continue adding work.

## Overload and failure behavior

Record the trigger, response, operator signal, and recovery path. Identify
which invariants remain mandatory and what latency, data loss, or reduced
service is acceptable.

## Reviewer prompts and escape hatches

An exception names its owner, scope, rationale, monitoring signal, and next
review date. Reject missing ownership, implicit limits, or unreviewed direct
reaction to external event rates.
