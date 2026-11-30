# Mutation testing evidence

The optional `mutation-testing` rail's `cargo-mutants-octet-metadata` profile pins cargo-mutants `27.0.0`, Rust `nightly-2026-03-21`, package scope, fixed arguments, limits, retention, and outcome policy. Profile identity: `b3:a40fc0726aea38932f42d6096a84846778e832472767b3c3129de4f7e69d9176`.

## Run

```console
cargo octet evidence collect \
  --rail mutation-testing \
  --profile cargo-mutants-octet-metadata \
  --config standards/mutation/profiles.json \
  --external-report evidence/mutation-source-manifest.json \
  --workspace-root . \
  --run \
  --artifact-dir artifacts/mutation
```

The `octet-source-manifest/v1` manifest records safe relative paths and BLAKE3 identities. The shell rejects `--command`, clears the child environment, and uses the pinned Bounded Exec runtime. `--no-times` makes native output deterministic; Octet reads `outcomes.json` and `mutants.json`, not terminal text.

Exit codes 0 (all caught), 2 (missed), 3 (timeouts), and 4 (failed baseline) produce receipts whose gate status comes from native outcomes. Other exits, process timeouts, and output overflow fail without a receipt.

## Import

```console
cargo octet evidence collect \
  --rail mutation-testing \
  --profile cargo-mutants-octet-metadata \
  --config standards/mutation/profiles.json \
  --input .octet/mutants-output/mutants.out/outcomes.json \
  --external-report evidence/mutation-source-manifest.json \
  --workspace-root . \
  --artifact-dir artifacts/mutation
```

Unprofiled normalized v1 and native `outcomes.json` imports remain lower-authority transcript evidence. `MissedMutant`/`Timeout` summaries or nonzero top-level `missed`/`timeout` counts prevent `passed` and require review.

## Outcomes

Passing requires a successful unmutated baseline and a terminal outcome for every inventory mutant. Classes remain `caught`, `missed`, `timeout`, `unviable`, `not-run`, and `tool-failure`. Missed, not-run, tool-failure, and failed baseline fail; timeout/unviable require review.

Each mutant binds package, safe location, replacement, genre, source identity, outcome, log, and retained diff.

## Artifacts

The bundle retains source manifest, native outcomes/inventory, projection, bounded logs, and diffs. Validation remeasures all bytes; Valence export preserves transcript roles.

## Non-claims

Mutation outcomes sample test sensitivity. They do not establish test completeness, source/whole-program correctness, or release eligibility.
