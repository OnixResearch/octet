# Charon semantic analysis rail

The optional `charon-semantic` rail records evidence for one exact Rust item. It shares the Aeneas/Lean provider's pinned Charon, compatibility identity, Bubblewrap sandbox, and bounded executor, and is separate from starter `cargo octet check`.

## Run the reviewed profile

```sh
cargo octet evidence collect \
  --rail charon-semantic \
  --run \
  --workspace-root . \
  --config standards/charon-semantic/generated/profile.json \
  --profile octet-charon-semantic-safe-add-v1 \
  --external-report standards/charon-semantic/generated/comparison-parent.json \
  --artifact-dir artifacts/charon-semantic

cargo octet artifact verify \
  --artifact-dir artifacts/charon-semantic \
  --format json
```

`OCTET_AENEAS_CHARON` and `OCTET_AENEAS_NETWORK_SANDBOX` must be absolute executable paths from the packaged closure; the Nix check sets them. `--command` is rejected. For offline replay, replace `--run` with `--input PATH` to recorded LLBC JSON; imports record no executed command.

## Closed extraction contract

`standards/charon-semantic/profile.ncl` binds Charon `cb50ff16b9f1066b8a97dc06da704de2da2fa41c`, existing Aeneas provider/compatibility identities, and `real_fixture::safe_add` in the `real_fixture` crate's `src/lib.rs`. Its fixed invocation is `charon cargo --preset aeneas --dest-file snapshot.llbc --start-from real_fixture::safe_add`.

The contract requires borrow checking, x86_64 target metadata, allowed environment/fact/effect vocabularies, timeout/log/snapshot/item/edge bounds, `recorded_only` roles, and non-claims. The shell copies the selected fixture into a fresh work root, denies network, bounds execution/logs, reads the snapshot, and removes the root.

The core rejects partial/errorful extraction, skipped borrow checking, source/target drift, duplicate paths, broad/duplicate selection, missing call endpoints, unsupported vocabularies, and malformed parents. Only direct `Fun.Regular` calls produce `local-call`/`item-dependency` edges. Function pointers (`Dynamic`), trait methods, builtins, and unrecognized callees produce `unknown-call` candidates and `local-call` unknown facts, making analysis `unknown`. Unresolved trait-method def_ids stay outside method rows and produce `trait-resolution` unknown facts.

## Artifact roles

| Artifact | Role | Authority |
|---|---|---|
| `charon-snapshot.llbc` | Raw pinned-provider output | Recorded transcript input |
| `charon-semantic-projection.json` | Stable IDs, source spans, target, calls, traits, control flow | Recorded static projection |
| `charon-semantic-analysis.json` | Conservative effect candidates, unknowns, and call cycles | Recorded manual-review evidence |
| `charon-semantic-comparison.json` | Agreement/disagreement with independent parent evidence | Recorded comparison without authority merge |
| `evidence-rail-receipt.json` | Profile, provider, role, limits, findings, and artifact identities | Transcript-assertion receipt |
| `provenance.jsonl` | Exact parent and artifact links | Replayable provenance |

Verification recomputes hashes, checks exact provenance coverage and transcript tiers, and binds receipt roles to bytes.

`standards/charon-semantic/generated/valence-handoff.json` projects the retained fixture under the current verifier. It is not a new Charon execution. After an Octet producer-version change, regenerate with the matching packaged runner:

```sh
cargo octet artifact verify \
  --artifact-dir standards/charon-semantic/fixtures/valid/artifacts \
  --format json \
  --emit-valence-provenance standards/charon-semantic/generated/valence-handoff.json
```

The `charon-semantic-analysis` Nix check requires byte equality while retaining tiers and `recorded_only` roles.

## Source/token comparison

`standards/charon-semantic/comparison/legacy-source-token-receipt.ncl` models the independent parent. Its generated identity is configured in `comparison-parent.ncl` and recomputed by the Nix check. Comparison requires identical source identity and records `agree`, `disagree`, `charon-only`, `source-token-only`, or `unknown`. Neither parent is overwritten; `authority_merged` remains `false`.

Multi-valued facts compare sorted, deduplicated values joined by `, `. Parents represent them as repeated item/fact rows with distinct values; exact duplicate rows fail. A parent containing only some values yields `disagree`.

## Downstream boundary

Valence may ingest the receipt/artifacts; Kamacite may transport exact identities. Consumers must preserve transcript tiers and non-claims. These artifacts grant no compiler/analysis authority, formal proof, property evidence, complete closure, semantic equivalence, or release readiness.

## Recorded references

The profile records two references without vendoring or calling them:

- [`mechanized-llbc`](https://github.com/AeneasVerif/mechanized-llbc) at `8a9b8bb3823ceceb47026837d23baea0934dfb27`, Apache-2.0, as a semantic-foundation review corpus.
- [`charon-rudra`](https://github.com/AeneasVerif/charon-rudra) at `0923bf7f21d4eb234d14bce86afc9690d0a4d00e`, Apache-2.0, as historical analysis-over-Charon design evidence.

These references transfer no proof, implementation, or analysis authority.
