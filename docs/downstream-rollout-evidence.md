# Downstream rollout evidence

These are archived results for specific source snapshots. Use the
[consumer guide](consumer-guide.md) and [rollout kit](downstream-rollout.md) for
current setup.

## Reference state: use the Aspen archive, not Aspen HEAD

Phase 1 checked Aspen commit `909e5e9fa` (`octet: add phase-1 rollout path and
follow-up changes`) across `aspen-time`, `aspen-hlc`, and `aspen-core`.

| Record | Archived evidence |
| --- | --- |
| Scope and configuration | [Rollout notes](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/rollout-notes.md) |
| Default run | [Transcript](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/evidence/aspen-default-run.txt) |
| Deferred package | [Coordination spotcheck](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/evidence/aspen-coordination-spotcheck.txt) |
| Counts | [Validation counts](../openspec/changes/archive/2026-04-13-aspen-consumer-rollout/evidence/validation-counts.txt) |
| Wrapper and config | [Snapshot](../openspec/changes/archive/2026-04-13-custom-clippy-lints/evidence/aspen-check-path-and-config.txt) |

## Current widened reference: Aspen phase 2

The [phase-2 archive](../openspec/changes/archive/2026-04-14-aspen-phase2-widening/evidence/)
contains the source snapshot, widened default run, targeted coordination run,
and assertions. Replay it with:

```bash
bash openspec/changes/archive/2026-04-14-aspen-phase2-widening/evidence/replay-aspen-phase2.sh
```

That snapshot added `aspen-coordination` to the three-package scope and used
`ambient_clock`, `compound_assertion`, `contradictory_time`, `ignored_result`,
and `no_unwrap`. The targeted coordination rerun emitted no starter-lint spans.

## Generated policy artifact dogfood

The [saved policy-artifact smoke](examples/aspen-policy-artifact-dogfood.md)
records generation with `octet-policy-artifacts` and an Aspen run of
`octet-standards check --policy-artifacts-dir <out-dir>`. Selected production
roots reported zero `embedded` diagnostics while exposing bounded-queue policy
metadata. Clean and deliberately noncompliant fixtures cover the corresponding
`lib.mkPolicyArtifactConsumerCheck` seam.

## Aspen starter references for boundary-first profile

| Run | Findings |
| --- | --- |
| Phase-1 default | 6 `ambient_clock`: 2 in `aspen-time`, 4 in `aspen-core`, none in `aspen-hlc` |
| [Promoted starter replay](../openspec/changes/archive/2026-04-16-promote-low-noise-starter-lints/evidence/aspen-promoted-starter-default.txt) | 6 `ambient_clock`, 1 `explicit_defaults`, 3 `usize_in_public_api` |

## Aspen classification and promoted starter families

The [classification archive](../openspec/changes/archive/2026-04-16-new-lints-missing-principles/evidence/)
and [promotion archive](../openspec/changes/archive/2026-04-16-promote-low-noise-starter-lints/evidence/)
contain replay scripts, counts, config, and coordination spotchecks. That review
required at most 3 findings on the starter scope and 5 on coordination:

| Family | Starter | Coordination | Decision |
| --- | ---: | ---: | --- |
| `explicit_defaults` | 1 | 2 | promoted |
| `unbounded_channel` | 0 | 0 | promoted |
| `unbounded_collection_growth` | 0 | 8 | inventory-first |
| `usize_in_public_api` | 3 | 0 | promoted |
| `too_many_parameters` | 0 | 15 | inventory-first |
| `negated_predicate` | 0 | 2 | promoted |

## Aspen phase-1 config values

The archived consumer config used `function_length_max = 100`,
`nesting_max_depth = 4`, `assertion_density_min_lines = 30`,
`assertion_density_min_assertions = 2`, and `acronym_allowlist = ["IO"]`.
These were Aspen overrides, not Octet defaults.

## Historical wrapper path

Archive replay scripts retain the old copied shell wrapper. New consumers use
`cargo octet check`; wrapper requirements belong to the archived snapshot.

### Aspen wrapper facts worth preserving

Phase 1 needed a real nightly triple instead of `nix-managed`,
`RUSTUP_TOOLCHAIN` during `dylint-link`, and a patched Dylint driver bootstrapped
in a temporary crate to protect the consumer lockfile. The replay uses
`TIGERSTYLE_DYLINT_REV=0e0a71eefe6f01563d11acc6e1d7af1d505934a9`.

## Second consumer proof

The [second-consumer archive](../openspec/changes/archive/2026-04-14-second-consumer-proof/evidence/)
records a disposable `aspen-verus-metrics` checkout with the historical wrapper,
consumer config, transcript, and assertions:

```bash
bash openspec/changes/archive/2026-04-14-second-consumer-proof/evidence/replay-second-consumer.sh
```

## Aspen phase-1 reconstruction

To reproduce the saved transcript:

```bash
bash openspec/changes/archive/2026-04-14-aspen-feedback-hardening-transcript-capture/evidence/record-reconstruct-aspen-phase1.sh
```

The helper creates and removes a disposable Aspen worktree at `909e5e9fa`,
with sibling `aspen-dns` and `aspen-wasm-plugin` paths required by its
path dependencies. It applies the archived scope/config and driver revision,
then runs the default path and coordination spotcheck.

Expected results are six default warnings and a coordination inventory of
21 `ambient_clock`, 2 `compound_assertion`, and 4 historical `no_panic`
findings. The latter predates the split that moved `todo!()` to `no_todo`.
The transcript is saved beside the capture helper as
`reconstruct-aspen-phase1.txt`.
