# Aeneas consumer contract

<!-- r[impl octet.aeneas_consumer_contract.boundaries] -->

Use this contract to check selected external Rust source with Octet's pinned
Aeneas provider. The profile is authored in
`standards/proof-rails/aeneas-lean/consumer-profile.ncl`, exported to
`standards/proof-rails/aeneas-lean/generated/consumer-profile.json`, and identified
by `b3:62bb3c01a2037eef1410e35d3902d73fb5e7439e8856d721d0823e14c0af4879`.

## Scope

The binding covers the provider/compatibility matrix; exact source, selected
item and span; LLBC, translation manifest and generated Lean; maintained theorem
and requirement; resource policy and trust closure. Charon's transient `def_id`
is an observation, not durable identity.

A passing receipt proves the named theorem over its generated model. It does
not prove translation/verifier soundness, whole-program correctness, semantic
equivalence outside that theorem, or release eligibility.

## Use the checked profile

Pin an immutable Octet revision and export its policy artifacts:

```console
nix run .#octet-policy-artifacts -- artifacts/policy
```

The checked fixture at
`standards/proof-rails/aeneas-lean/fixtures/external-consumer/` contains
`Cargo.toml`, `src/lib.rs`, and `Theorem.lean` in one project root. Run its rail
with the pinned provider closure:

```console
cargo octet prove \
  --policy-artifacts-dir artifacts/policy \
  --source src/lib.rs \
  --rail octet.aeneas_consumer_contract.external-fixture#rail-0 \
  --artifact-dir artifacts/aeneas-consumer
cargo octet artifact verify --artifact-dir artifacts/aeneas-consumer
```

The receipt's typed `consumer` field binds all selected inputs, stages, outcome,
and receipt identity.

## Outcomes

| Outcome | Meaning |
| --- | --- |
| `supported` | Exact bindings match and the named theorem passes |
| `blocked` | A required capability or compatibility condition is absent; the blocker is complete |
| `failed` | Execution or contract checking failed |

A blocker is neither a successful proof nor a substitute label for failure.

## Reject drift

Validation rejects substituted profiles, sources, items, spans, or theorems;
path escapes and symlinks; ambiguous selection; missing or tampered stage
bindings; resource/environment drift; empty trust/non-claim fields; unknown
fields; and receipt tampering. Upgrade the full reviewed cohort, rerun its
compatibility matrix, and regenerate profiles together.

## Ownership and deferred translators

Octet owns execution and receipts. Consumers own theorem intent and requirement
mapping. Trellis proofs require an Octet rerun for Octet consumer-proof authority.
Valence owns evidence linkage, Mantle build evidence, and Cairn lifecycle gates.
Eurydice and Scylla are deferred; this contract does not execute them.

## Downstream profiles

A consumer may supply a closed Nickel profile declaring its own source, item,
theorem, requirement, resource limits, and trust boundaries. Load the exact
export with `aeneas_consumer::load_profile`; pass its measured identity to
`build_binding` and `validate_receipt_against`. Workspace membership grants no
additional authority.

## Mantle producer handoff

`standards/proof-rails/aeneas-lean/mantle-job.ncl`
(`octet-mantle-producer-job/v1`) selects the existing external fixture, provider,
commands, bounds, denied-network execution, and output contract. This Lean rail
uses no SMT solver.

- `checks.x86_64-linux.mantle-producer-export` validates and exports the job;
  it does not execute proof work.
- `checks.x86_64-linux.aeneas-consumer-contract` checks profile freshness.
- `packages.x86_64-linux.octet-mantle-aeneas-consumer-job` executes `prove` and
  artifact verification, requires successful owner verification, and preserves
  original reports, envelope, and payload. Cached results retain their original
  acceptance; they are not fresh proof runs.

The job caps CPU affinity at 32 CPUs, further limited by positive
`NIX_BUILD_CORES` and inherited affinity. Zero means all available CPUs, still
subject to the cap. `taskset` preserves sparse CPU lists. Aeneas's OCaml runtime
uses affinity to size workers; this caps the CPU recommendation, not total
threads. The restricted `PATH` includes pinned `stdenv.cc` for Lean native
compilation. These are explicit closure inputs, not host-tool fallbacks.

The job runs `cargo-octet prove --raw-log-retention build-log`. Provider
progress lines, timings, and Cargo completion text stay in the Nix build log,
so differences in that text alone do not change the bundle bytes. The bundle
contains no `proofs/*.stdout` or `proofs/*.stderr` files and no
`evidence-log-manifest.json`. `status.json` and `summary.txt` record
`raw_log_retention: build-log` and state that the raw logs are in the build log
and are not bound by the bundle identity. The `lake build` `sorry` scan and
Lean axiom check still consume the in-memory capture and can fail the stage.
`cargo-octet artifact verify` rejects a bundle that declares `build-log` but
contains raw logs or a manifest.

The producer fails closed at each stage. On failure it prints the stage,
original exit status, emitted reports, and original proof receipts to the Nix
build log; raw stage stdout/stderr already reached that log. It copies original
reports and the artifact tree to `$TMPDIR/producer-diagnostics` before cleanup.
Use `nix build --keep-failed -L` to retain that directory. Failure diagnostics
are not admitted output, reconstructed receipts, or evidence of successful
proof. The consumer-profile byte comparison and both owner verification
predicates remain mandatory.

Acquisition through `tools/mantle-producer/export.py` requires exact committed
`--revision`, immutable `--flake`, and explicit `--graph-format`. It verifies
its own bytes and reads the job/imports from the locked source; no mutable
`--root` override is accepted.

| Graph format | Required Nix wire shape |
| --- | --- |
| `nix-derivation-show-legacy` | Flat absolute `.drv` map with absolute `inputDrvs` / `inputSrcs` |
| `nix-derivation-show-v4` | Integer `version: 4`; basename-keyed `derivations`, per-node version 4, `inputs.drvs` / `inputs.srcs`, explicit outputs and empty `dynamicOutputs` |

The exporter preserves original graph bytes. It rejects format/version
mismatches, incomplete edges, missing root/source bindings, and dynamic outputs
before creating the destination. Wire versions are independent of executable
and Octet schema versions.

Retained outputs are `job.json`, `tool-closure.derivation-json.json`,
`flake-metadata.json`, `flake.lock`, `root-derivation`, `source-revision`, and
`source-payloads/`. Graph and source sizes are bounded. `/nix/store/` is added to
v4 basenames only to locate copied source objects. Acquisition records
`proof_executed: false`; it neither builds tools nor proves source-only or
seed-free bootstrap. Mantle must preserve Octet's acceptance report and identify
whether execution used built or imported closures.

## Final immutable-source verification

The integration owner supplies an accessible committed `OCTET_REVISION`, its
`OCTET_FLAKE`, absolute `NIX` and reviewed `NICKEL` executable paths, and a new
`EXPORT` destination. Run the exporter from that exact checked-out revision:

```bash
python3 -B tools/mantle-producer/export.py \
  --nix "$NIX" --nickel "$NICKEL" \
  --flake "$OCTET_FLAKE" --revision "$OCTET_REVISION" \
  --graph-format nix-derivation-show-v4 --out "$EXPORT"
"$NIX" build --no-link --no-write-lock-file -L \
  "$OCTET_FLAKE#checks.x86_64-linux.mantle-producer-export" \
  "$OCTET_FLAKE#checks.x86_64-linux.aeneas-consumer-contract" \
  "$OCTET_FLAKE#checks.x86_64-linux.policy-registry"
out=$("$NIX" build --no-link --print-out-paths --no-write-lock-file -L \
  "$OCTET_FLAKE#packages.x86_64-linux.octet-mantle-aeneas-consumer-job")
runner=$("$NIX" build --no-link --print-out-paths --no-write-lock-file \
  "$OCTET_FLAKE#cargo-octet")
test "$(cat "$out/source-revision")" = "$OCTET_REVISION"
cmp "$EXPORT/job.json" "$out/job.json"
cmp "$out/consumer-profile.json" "$out/external-profile.json"
cmp "$out/external-receipt.json" \
  "$out/artifacts/proofs/octet.aeneas_consumer_contract.external-fixture-rail-0.receipt"
jq -e '.schema_version == 1 and .status == "valid" and .diagnostics == []' \
  "$out/producer-artifact-verification.json"
jq -e '.schema_version == "octet-formal-proof-envelope/v1" and .status == "passed" and .consumer.outcome == "supported" and .consumer.verification_role == "property"' \
  "$out/external-receipt.json"
"$runner/bin/cargo-octet" artifact verify --artifact-dir "$out/artifacts" --format json
```

For a fail-closed negative on the actual emitted payload, use a throwaway copy,
not a canned expected fixture or a store mutation:

```bash
negative=$(mktemp -d)
cp -R "$out/artifacts" "$negative/artifacts"
chmod -R u+w "$negative/artifacts"
printf '\n-- tampered after producer execution\n' >> "$negative/artifacts/proofs/octet.aeneas_consumer_contract.external-fixture-rail-0.aeneas/Llbc.lean"
rc=0
"$runner/bin/cargo-octet" artifact verify \
  --artifact-dir "$negative/artifacts" --format json > "$negative/report.json" || rc=$?
test "$rc" -eq 1
jq -e '.schema_version == 1 and .status == "invalid" and (.diagnostics | length > 0)' \
  "$negative/report.json"
rm -rf "$negative"
```

On the same actual Nix v4 producer, the incompatible legacy request must fail
before creating its unused destination:

```bash
incompatible="$EXPORT.incompatible-wire"
test ! -e "$incompatible"
rc=0
python3 -B tools/mantle-producer/export.py \
  --nix "$NIX" --nickel "$NICKEL" \
  --flake "$OCTET_FLAKE" --revision "$OCTET_REVISION" \
  --graph-format nix-derivation-show-legacy --out "$incompatible" \
  > "$EXPORT/incompatible-wire.stdout" 2> "$EXPORT/incompatible-wire.stderr" || rc=$?
test "$rc" -ne 0
grep -F 'exported graph format differs from explicit consumer contract' \
  "$EXPORT/incompatible-wire.stderr"
test ! -e "$incompatible"
```

Record real commands, the immutable revision, original reports and artifact
identities. A dry run, successful source export, passing graph fixtures, or
reused closure alone is not fresh proof execution, Mantle acceptance,
publication, or release approval.
