# Proof-to-implementation gap

A **specification assumption** is a condition a verified model treats as true but the running implementation may violate. The model's proof can still pass: it does not observe deployment, scheduling, storage, or unmodeled extensions. This guide names that defect class for review; it is not an Octet check or a verdict about a particular proof.

## The four specification assumptions

1. Synchronous process assumption
2. Request-to-response correlation assumption
3. Atomic persistence of related protocol state
4. Formal coverage of the entire protocol, including extensions

Review whether the implementation guarantees each assumption carried by its model.

## The three layers

| Layer | Assumptions at risk | Required implementation evidence |
| --- | --- | --- |
| Interleaving | Synchronous process; request-to-response correlation | Schedule-controlled execution histories checked for ordering and correlation. |
| Fault handling | Atomic persistence of related protocol state | Fault-injection and recovery runs at persistence/I/O boundaries. |
| Unverified extensions | Formal coverage of the entire protocol | Extension conformance and differential tests against the base contract. |

### Interleaving

Concurrency, background work, retries, and connection reuse can change modeled event order or deliver, cancel, or attribute a reply to the wrong caller. Exercise the running system under controlled schedules and check its recorded histories. A model-checking run alone does not observe the implementation's scheduler.

### Fault handling

A process can stop between related writes, lose a write, or expose partial state despite a model's atomic transition. Terminate, restart, and truncate the implementation at persistence/I/O boundaries; check that readers do not observe half-updated related state and that recovery reaches an accepted protocol state.

### Unverified extensions

Optional extensions, negotiated features, and versioned variants may exceed the formalized protocol. Run each extension against the base protocol contract and compare observable behavior, retaining executable evidence for the unmodeled behavior.

## What closes the layers, and what does not

[Law tests](law-tested-cores.md) and [Hegel properties](hegel-property-evidence.md) check pure-core invariants. Static checks describe source shape and declared policy. Scoped `cargo octet prove` receipts support properties under recorded models, verifiers, and assumptions. These do not substitute for the system-level interleaving, fault-injection, and extension tests above.

## Reporting the class

Record the exact assumption name, layer, observed behavior, differing modeled behavior, model-level property that still holds, and reproducing system-level test. If no reproducer exists, record the open obligation. This identifies an implementation-boundary defect without asserting that the proof is wrong.

## Claim boundary

Octet currently runs source-shape, policy, fixture, transcript, law, and optional verifier-backed rails; this repository has no system-level fault campaign covering these three layers. The classification neither extends a proof to deployment nor establishes proof unsoundness, coverage, certification, or an Antithesis capability. Any test evidence remains limited to its recorded scope.

See [trust-boundary and evidence paths](trust-boundary-evidence.md) for evidence tiers and receipt review requirements.
