# Profiled Hegel property evidence

The optional Hegel rail runs selected laws for pure deterministic cores. It produces transcript evidence and is separate from `cargo octet check`.

## Run the checked producer

```bash
cargo octet evidence collect \
  --rail hegel-property \
  --profile octet-pure-core-laws-v1 \
  --config standards/hegel/profiles.json \
  --workspace-root . \
  --run \
  --locked \
  --artifact-dir artifacts/hegel-property

cargo octet artifact verify \
  --artifact-dir artifacts/hegel-property
```

Octet constructs fixed Cargo arguments; `--command` is rejected. The child environment is cleared; Nix supplies reviewed Cargo, vendor configuration, PATH, and library path.

The profile pins `cargo-octet` `0.1.1-rc.1`, Hegel `0.14.27`, and the native backend. Producer package version must match the running Octet binary. After a version change, regenerate `standards/hegel/profiles.json` from `profiles.ncl`, update its checked BLAKE3 identity, and rerun against the final source. Retained receipts describe their original measured inputs and must not be relabeled.

`standards/evidence/fixtures/valid/hegel_hardened_details_v1.ncl` uses placeholder identities to test shape contracts. It, legacy imports, and byte-substitution counterexamples are not current-profile execution evidence.

## Producer output

The producer writes `octet-hegel-producer-summary/v2` to a fixed path; stdout/stderr are not parsed as evidence. Octet retains:

- `hegel-producer-summary.json`
- `hegel-bounded-log.txt`
- `hegel-source-manifest.json`
- `hegel-generator-manifest.json`
- `hegel-counterexample.json`, when present
- `hegel-projection.json`

The receipt remeasures profile, Cargo lock, package manifest, selected source, generator catalog, summary, logs, and counterexample. Stale values, unsafe paths, symlink substitutions, missing output, and over-limit data fail.

## Law catalog

`standards/hegel/laws.ncl` and its generated JSON define each core/law ID, bounded generator, positive/negative properties, generated-input benefit, case budget, replay method, concrete fixture, and effect-free boundary. The first law checks issue-code normalization using duplicates, whitespace, orderings, and Unicode beyond the concrete fixtures.

## Counterexamples and replay

On property failure, the adapter writes the profile's `counterexample_path` and a `counterexample` summary, then exits successfully so Octet can retain a failed receipt with `hegel-counterexample`. The artifact records property, Hegel message, and at most 16 shrunk draws; text values are bounded to 512 bytes. The summary's issue code names the property; `cases_completed` counts passing cases before failure.

Summary and counterexample identities must match retained bytes. Keep counterexamples replayable through the artifact or a checked regression fixture. Bounded issue codes/values grant no arbitrary path or environment authority.

## Import compatibility

Legacy `hegel-property-summary/v1` imports omit the hardened profile:

```bash
cargo octet evidence collect \
  --rail hegel-property \
  --input target/hegel-property-v1.json \
  --artifact-dir artifacts/hegel-property-import
```

Legacy imports gain no invented profile, package, source, log, or counterexample measurements. Hardened imports require the checked profile and complete, consistent measured fields.

## Claim boundary

Hegel checks bounded generated inputs. It does not establish correctness, semantic equivalence, verifier soundness, requirement satisfaction, release eligibility, or whole-program safety, and does not replace concrete/negative tests, cargo-fuzz, Kani, Miri, Loom, or formal verification.
