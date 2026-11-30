# Evidence codebase index

`cargo octet evidence-index codebase` builds a local Octet-owned review index linking findings, policy IDs, fingerprints, provenance, proof cards, and replay records to their artifact files.

The pure indexing core is consumed from the exact standalone `valence-core::evidence_codebase_index` dependency. Octet owns the CLI, file discovery, outputs, and release integration.

## Build

```sh
cargo octet check --output-format json --artifact-dir artifacts/octet
cargo octet evidence-index codebase build \
  --artifact artifacts/octet/results.jsonl \
  --artifact artifacts/octet/provenance.jsonl \
  --output target/octet-evidence-index/evidence-codebase-index.json
```

This example requires lint-only JSONL output. When `architecture_policy` is configured, `check --output-format json` writes an integrated JSON object that this index does not ingest. Index `provenance.jsonl` alone for those runs, or supply separately produced supported finding records.

Repeat `--artifact PATH` for files or `--artifact-dir DIR` for directory scans. Scans consider `.json`, `.jsonl`, and `.md` files, skipping `.git`, `.jj`, and `target`.

Keep generated indexes and HTML outside scanned directories and artifact bundles: the bundle verifier rejects unexpected files. A whole check bundle cannot be indexed in strict mode because runner files such as `status.json` are unsupported. Select results and provenance explicitly, as above. If results are empty, index only provenance; its references to omitted runner files appear as `provenance.referenced_artifact_missing` caveats.

Strict mode exits nonzero for missing identities, malformed JSON, stale hashes, or unsupported families. `--advisory` records these as caveats. Each action accepts only its own flags.

## Query

```sh
cargo octet evidence-index codebase query \
  --index target/octet-evidence-index/evidence-codebase-index.json \
  --identity octet.runner.artifact-bundle
```

Search by record ID, artifact path or hash, requirement, lint, policy, fingerprint, provenance source, or replay identity. Results include direct matches and linked records. Output goes to stdout; no match exits nonzero.

## Typed multi-hop experiment (opt-in)

The [`evidence_multihop`](../cargo-octet/src/evidence_multihop.rs) library experiment traverses a finite index snapshot. It has no CLI action and does not change `check` or the query above.

Typed traversal is the implementation baseline; a fixed-rule Datalog evaluator provides a comparison. Parent and provenance links, shared labels, and content identities retain distinct meanings. The index supplies no `asserted_support` facts. Missing or ambiguous identities remain explicit issues.

Depth, fact, tuple, work, and memory limits produce a truncated result. Incomplete snapshots are reported separately. An explanation-output limit can truncate the witness without making an otherwise complete analysis incomplete.

## Static HTML

```sh
cargo octet evidence-index codebase html \
  --index target/octet-evidence-index/evidence-codebase-index.json \
  --output target/octet-evidence-index/evidence-codebase-index.html
```

The page uses the same normalized index as queries and can be browsed locally.

## Supported artifact families

- Check findings in JSON/JSONL and provenance JSONL.
- Proof-card decks and fingerprint review manifests.
- Replay capsules, transcript assertions, and Markdown transcripts.
- Evidence-log manifests and evidence-rail receipts/findings.

## Boundary

The index checks artifact identity and linkage. Shared labels do not establish causal support; linked proof receipts retain their own property and verifier scope.
