# Spec-trace parity rail

`octet_standards::spec_trace_parity` replays pinned, seed-bound model traces through
a target crate's injected adapter. Octet checks identities, freshness, replay
bounds, and receipts. Model production and adapter behavior belong to their
respective owners. The core performs no filesystem, process, clock, or adapter
discovery operations.

## Check surface

| Bound identity | Meaning |
| --- | --- |
| `model_identity` | exact model bytes |
| `checker_identity`, `checker_version` | checker build and declared version |
| `seed` | explicit replay seed |
| `trace_set_identity` | canonical trace set |
| `adapter_identity` | adapter declaration, or absent |

Trace format must be `octet.spec-trace/v1`. Kamacite maps foreign formats before
admission; unknown formats are rejected.

## Freshness

`admit` checks every pin, format, and adapter declaration before replay. Denial
receipts retain declared/observed values and the denied layer.

## Adapter contract

An injected `TraceAdapter` declares its identifier, trace format, state projection
with both vocabularies, and loss bound (`Exact` or `Bounded { bound }`). Missing
projection or loss bound rejects admission. Lossy parity carries its projection
and non-claim: distinctions erased by the projection are outside the result.

## Replay

`plan` binds admitted identities, projection/loss bound, and budgets. `run` replays
traces in declared order using the admitted seed:

- `max_steps` rejects an oversized trace set before execution.
- `max_millis` stops after the first observation whose shell-reported cumulative
  time exceeds the budget.

Identical inputs, adapter behavior, seeds, and reported timings produce identical
steps and receipt identities. Receipts bind bounds rather than raw clock readings.

## Verdicts and receipts

Verdicts are `parity`, `divergence`, and `unsupported-verifier`. Freshness or budget
failures produce denial receipts instead of verdicts.

Receipts bind identities, bounds, verdict/denial, step count, bounded divergence
samples, and non-claims. `validate_receipt` recomputes identity, replay prefix,
samples, and classification from the observed replay record; disagreements fail.

## Integration boundary

There is no CLI subcommand or adapter-loading ABI. The target's shell loads the
model, traces, pins, and adapter; supplies cumulative time in `StepObservation`;
calls `spec_trace_parity::run`; and persists receipt plus replay record.

## Fixtures

`spec_trace_parity::tests` covers fresh/repeated parity, seed/projection binding,
stale pins, trace tampering, unsupported formats/verifiers, divergence, adapter
loss, missing declarations, exceeded budgets, malformed requests, and receipt
identity/class tampering.

## Non-claims

Parity covers only admitted traces under the pinned model/checker/seed and
adapter projection. It does not establish model validity, checker soundness,
untraced behavior, or release eligibility. Divergence records an observed mismatch.
