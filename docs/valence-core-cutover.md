# Valence core cutover

<!-- r[impl octet.valence_project_extraction.phase5.consumer_migration_docs] -->
<!-- r[verify octet.valence_project_extraction.phase5.hardened_upstream_dependency] -->
<!-- r[verify octet.valence_project_extraction.phase5.exact_source_pin] -->

Octet routes production evidence semantics through [`valence_core_shim.rs`](../cargo-octet/src/valence_core_shim.rs) to this exact standalone dependency:

```toml
valence-core = { git = "ssh://git@github.com/OnixResearch/valence.git", rev = "7546a78b4eeef8686c6837e187aa12420f4f03bb", package = "valence-core" }
```

The [cutover manifest](../standards/valence-core-cutover/manifest.ncl) binds the revision, Cargo identity, source hashes, fixtures, and compatibility scope. Its [generated projection](../standards/valence-core-cutover/generated-manifest.json) is the runtime record.

`crates/valence-core/` remains a non-publishable, non-workspace package `octet-valence-legacy-fixture`. It supplies compatibility fixtures and cannot satisfy a canonical `valence-core` dependency.

The [reviewed object manifest](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/reviewed-source-manifest.json) and [archived owner decision](../.cairn/archive/1970-01-01-resolve-open-assurance-issues/evidence/rc1-import-clean-owner-approval.txt) select the RC source/reference tuple. The unselected candidate and historical `0.1.0` records remain byte-preserved. Admission checks exact source, producer, test, reference, and approval identities; two fresh binaries must reproduce the saved references. Regenerating expected references merely to obtain PASS defeats that check.

Object v2 fixes attribute, visibility, and marker-association ambiguities in the older scanner. Historical v1 receipts remain readable but can fail source replay under v2. A local replay does not replace the source-bound Nix checks or owner review. Because verifier code and expected digests share a repository, compare the candidate with the owner's recorded decision when reviewing changes to both.

## Consumer migration

Replace the Octet-hosted dependency with the standalone pin above. Local path overrides are development diagnostics and must not replace release identities.

```bash
nix develop -c cargo test -p cargo-octet valence_cutover -- --nocapture
nix develop -c cargo test -p cargo-octet evidence_index -- --nocapture
nix develop -c cargo test -p cargo-octet object -- --nocapture
```

These checks cover dependency ownership and declared compatibility fixtures. Future producer or consumer-test changes need review; passing them does not establish arbitrary semantic equivalence or release qualification.
