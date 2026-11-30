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

`spec_trace_parity::tests` covers fresh parity, deterministic replay, seed
binding, and projection/loss-bound recording. Negative fixtures cover stale
model and checker pins (including version), seed drift, trace tampering,
unsupported formats and verifiers, divergence, adapter loss, missing projection
or loss bound, step and time budget denials, malformed requests, and receipt
identity or class tampering.

Dive fixtures cover opt-in schema-4 pin/report admission, schema and commit pin
drift, incomplete reports stopping as `Unsupported`, and `DiveReport`
unknown-field rejection.

## Non-claims

Parity covers only admitted traces under the pinned model, checker, seed, trace
set, and adapter projection. It does not establish model validity, checker
soundness, untraced behavior, or release eligibility. Divergence records an
observed mismatch, not a claim about every execution.

## Optional Dive `validate-trace` pin (`trace-lab#6`)

Octet does not vendor `Chelis-Lang/dive`, does not package Dive, and does not
run `validate-trace`. For the live-Raft trace-validation tracker
(`OnixResearch/trace-lab#6`), Octet records an opt-in, default-off pin in
`octet_standards::spec_trace_parity::external`:

| Field | Pinned value |
| --- | --- |
| Upstream repository | `https://github.com/Chelis-Lang/dive` |
| Tracker | `OnixResearch/trace-lab#6` |
| Pinned `main` commit | `0fc00914b7cd93d88e97e5d7d66aac805c06228b` (observed 2026-11-20) |
| Trace report schema | `4` (`docs/user/traces.md` at pinned commit) |

This pin supersedes Dive `0.1.0` (`94cbbed9ae02ad3d30bbe2191bd2619a839b8795`)
for `OnixResearch/trace-lab#6` only. `aspen#62` retains its own separate
third-checker parity campaign and `0.1.0` pin. If a future Dive release tag
ships schema 4, a follow-up may move the pin to that tag's commit SHA.

Recorded local handoff context (`OnixResearch/trace-lab@e983e6bde13e9afcf24c9b0820ca3bd7ae689509`):
exercised `0fc00914b7cd93d88e97e5d7d66aac805c06228b` with Rust 1.99.0 (local
executable BLAKE3 `2a39fc7ca7c05679c7521c1f390183dc8182c5f9e2e4b7eca2ce50bfe8e7f09c`),
producing schema-4 reports. That observation is an exact local build and report
handoff, not a reusable Octet package or admission of either trace into
`spec-trace-parity`.

### Opt-in admission boundary

`spec_trace_parity::external::admit_dive_report` is selected only by explicit
caller request and does not change default `cargo octet check`, policy, or
existing evidence profiles. It reuses `spec_trace_parity::admit` rather than
inventing a new rail:

- A report whose `schema_version != 4` or `dive_commit_sha != 0fc00914b7cd93d88e97e5d7d66aac805c06228b`
  is denied fail-closed.
- A schema-4 report that lacks any required binding (`model_bytes`, `seed`, or
  mapped `octet.spec-trace/v1` trace set) returns `DiveAdmission::Unsupported`
  with explicit non-claims and stops; that is a complete result.
- A complete schema-4 report with all four identities (`model`, `checker`,
  `seed`, `trace_set`) is checked through `spec_trace_parity::admit` against
  the caller's `ParityPins` (`pins.adapter_identity` must be `None`, because
  `admit_dive_report` passes no `AdapterDeclaration` to `admit`).

This pin does not take over `octet#27` (ChaosControl evidence/replay),
`octet#30` (Cairn/Buoy structural linkage), `aspen#62`, or `compiler-lab#264`.
