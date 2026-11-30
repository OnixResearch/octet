# Kani panic-freedom pilots

Use Kani for small Rust surfaces where symbolic coverage adds value beyond sampled tests.

## Selection criteria

Prefer deterministic cores, arithmetic/normalization/bounds/codecs, unsafe or FFI-adjacent wrappers with explicit preconditions, compact symbolic state transitions, and sparse boundaries fuzzing may miss.

Defer or explicitly model async scheduling, thread interleavings, and FFI assumptions. Reject harnesses whose `kani::assume` clauses admit no inputs.

## Harness convention

Record the [property class](kani-property-checklist.md), admitted inputs and every assumption, Kani mode/solver/unwind or contract status, counterexample/replay path, and `kani-model-check` artifact directory.

## Positive and negative evidence

Pair each passing harness with a negative fixture or replay showing rejection of invalid input, malformed state, vacuous assumptions, or a failing assertion. Store the summary:

```bash
cargo octet evidence collect --rail kani-model-check --input target/kani-summary.json --artifact-dir artifacts/kani-model-check
```

Require `"assumptions_reviewed": true` and `"assumption_status": "reviewed"`. Missing or different values fail receipts claiming `claims.property_evidence: true`; otherwise they produce an `assumption-review-incomplete` manual-review finding. `"assumption_status": "vacuous"` always fails.

## Graduation path

Panic-freedom is the entry point. Claims of unbounded coverage or functional correctness need passing unwind coverage or Kani contracts. Use Verus/Octet proof rails for obligations requiring ghost state or reusable theorems.
