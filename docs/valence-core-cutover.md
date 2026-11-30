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

The selected upstream `function_object.rs` remains at BLAKE3
`11f0f4233aaf3153966f6aa37de570c2dcd0e75335591934461ae2b25ab3ecb1`.
The original audited `0.1.1-rc.1` candidate had BLAKE3
`be3647f9c72a598defa192f4ff0cda440fef22eeb5e2bc7dd6c162abce43d862`,
and its original reviewed manifest had BLAKE3
`63a4cc8c1e5dbdda1e74182ebb13f830d33772dc97636143b82cc400dcf94961`.
The [archived RC owner decision](../.cairn/archive/1970-01-01-resolve-open-assurance-issues/evidence/rc1-import-clean-owner-approval.txt)
approved that exact tuple and audit envelope
`5892eae1dfa1658381e95684243a252bc8757dad6e21ef14d3950bfadd0d49fc`:
40 source-byte hashes, 18/39-path selections, three producer modules, the
captured consumer-test snapshot, the immutable Valence identity, and four
references with object counts 1/1,155/1,764/1,764.

The unchanged original producer/source binding (BLAKE3
`a3ab4aa9674aecd8ec9648dc436b285ebfff1288a78c94414d561c97acb8d2f4`)
binds the preflight producer to 42 unique source/module/test paths and the
compiled Valence module. It does not bind a later build or establish final
H3/release-source qualification. The historical approval retains its
pre-archive `evidence_path`; admission reads the record at its fixed archive
location and checks its unchanged digest.

The [reviewed object manifest](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/reviewed-source-manifest.json)
records the exact [PR #38 refresh](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/pr38-object-refresh-owner-approval.txt).
The candidate's `PENDING`, unselected, and null-approval fields remain as
recorded at preparation. Admission requires the separate decision and exact
manifest digests. The mapping relates the one changed selected source
(`cargo-octet/src/cli.rs`) and recaptured references to the historical audit
and binding; no independent audit was repeated and the Valence pin did not
move. The one-object fixed reference still uses fixture-relative `src/lib.rs`;
the recaptured references contain 1,157/1,766/1,766 objects. PR #46 changed
`cli.rs` beyond that tuple. It has no approval or release qualification from
these records. The unselected `0.1.0` records under
`source-token-v2/historical-0.1.0/` remain byte-preserved, with no fallback to
their historical OpenSpec approval.

Admission requires exact source, producer, test, reference, approval, audit,
source-binding, and Valence identities. Two independent fresh binaries must
each reproduce the saved internal and expanded receipts. A local replay does
not replace the source-bound Nix checks or owner review; report PASS only
after the actual derivation builds. Do not regenerate expected references to
obtain PASS. Because verifier code and expected digests share a repository,
compare the identities with their respective owner decisions outside the change
under review. The decisions do not cover future edits or consumer-test code,
warning-budget acceptance, correctness, semantic equivalence, or release
eligibility.

Object v2 accounts for multiline outer attributes and split visibility or
modifiers. Marker-like text inside comments or other non-code does not count
as review. Historical v1 receipts stay readable but report an
`object_set_hash` mismatch on replay of their source under v2.

## Consumer migration

Replace the Octet-hosted dependency with the standalone pin above. Local path overrides are development diagnostics and must not replace release identities.

```bash
nix develop -c cargo test -p cargo-octet valence_cutover -- --nocapture
nix develop -c cargo test -p cargo-octet evidence_index -- --nocapture
nix develop -c cargo test -p cargo-octet object -- --nocapture
```

These checks cover dependency ownership and declared compatibility fixtures. Future producer or consumer-test changes need review; passing them does not establish arbitrary semantic equivalence or release qualification.
