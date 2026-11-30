# Evidence codebase index example

Build a local Octet-owned index from a lint-only `cargo octet check` bundle. The index goes under `target/`, outside the bundle that `cargo octet artifact verify` checks and outside any directory a later `--artifact-dir` scan reads:

```sh
cargo octet check --output-format json --artifact-dir artifacts/octet
cargo octet evidence-index codebase build --artifact artifacts/octet/results.jsonl --artifact artifacts/octet/provenance.jsonl --output target/octet-evidence-index/evidence-codebase-index.json
```

Drop the `results.jsonl` input when it is empty or comes from an architecture-enabled run: the index does not ingest empty files or the integrated architecture JSON object. Provenance can be indexed alone, with caveats for references to omitted files.

Query by a stable identity:

```sh
cargo octet evidence-index codebase query --index target/octet-evidence-index/evidence-codebase-index.json --identity octet.runner.artifact-bundle
```

Render a static review page from the same model:

```sh
cargo octet evidence-index codebase html --index target/octet-evidence-index/evidence-codebase-index.json --output target/octet-evidence-index/evidence-codebase-index.html
```

The index checks artifact identity and linkage. See the [guide](../../evidence-codebase-index.md) for supported families and strict/advisory behavior.
