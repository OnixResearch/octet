# Octet release candidate checklist

## Candidate and publication authority

**0.1.1-rc.1 is published**, source-only through Nix on **x86_64-linux**. The immutable [tag](https://github.com/OnixResearch/octet/releases/tag/v0.1.1-rc.1) selects `4aba4019f77f95cb9c3e25ff27964898d708cef0` in the canonical repository, `OnixResearch/octet`.

The five primary outputs are `cargo-octet`, `octet`, `dylint-driver`, `octet-standards`, and `octet-policy-artifacts`. Existing Slotcar/Tiger Style names remain compatibility outputs. Stable `0.1.1`, crates.io, binaries, and other platforms need separate qualification. The old `octet-public` repository is unsupported.

The maintainer owns source selection, release gates, distribution rights, and publication. See the [launch kit](gtm/README.md) for draft announcements and the [published release body](gtm/release-notes-0.1.1-rc.1.md) for the retained RC record.

## Current evidence boundary

The qualified source above has source NAR `sha256-vII/3vYmz19lbQ2ZSwj9c3d5tc9moLXrYp74uOAyYWQ=` and cohort identity `b3:eb490acfd4404d2894630505250c54f1ce43f1ab5aa0dd6b13df06201289de4b`.

| Recorded check | Result |
| --- | --- |
| Anonymous acquisition from a new store | Five outputs built; all 32 locked inputs archived using public substitutes |
| Fresh consumer | Denied division, guarded fix, original-bundle verification, and copied-bundle tamper rejection |
| Public Valence `e250f498a86ac1e62266b8df749ade021a4b4043` | `valence-shared-identity-pilot --lib --locked`: 44 warnings, zero errors; artifacts verified |
| Local release checks | Cold Mantle producer, complete Aeneas/Lean compatibility matrix, then full flake check passed |
| [GitHub run 43665436695](https://github.com/OnixResearch/octet/actions/runs/43665436695) | `core` and `verify` passed on the frozen source |
| Native Cairn lifecycle | Selected gates passed; authorized sync/archive completed after GitHub success |

The [evidence archive](https://github.com/OnixResearch/octet/releases/download/v0.1.1-rc.1/octet-0.1.1-rc.1-evidence.tar.gz) retains the original preapproval manifest. The separate [final cohort](https://github.com/OnixResearch/octet/releases/download/v0.1.1-rc.1/octet-0.1.1-rc.1-cohort.json) and [owner decision](../standards/release/rc1-owner-decision.txt) record qualification and publication authority. [Asset checksums](https://github.com/OnixResearch/octet/releases/download/v0.1.1-rc.1/octet-0.1.1-rc.1-assets.b3) bind the public files.

Later documentation and lifecycle commits were not rebuilt as that package source. Historical staging receipts do not qualify a different revision. A human external pilot remains outstanding.

## Verified hosting settings

Dated API observations recorded private vulnerability reporting, secret scanning/push protection, dependency alerts, and security-update PRs. The RC was published as an immutable prerelease on 2026-11-17. Its tag/assets cannot be replaced; titles and release notes remain editable.

The approved `main` policy requires up-to-date `core` and `verify`, one approving review, stale-approval dismissal, administrator enforcement, and no force push or deletion. Read back live settings before relying on them. [SECURITY.md](../SECURITY.md) owns vulnerability-reporting instructions.

## Freeze source before acceptance

1. Finish dependency intake, implementation, and native Cairn change inputs. Preserve upstream revisions, licenses, notices, and checksums.
2. Select an immutable commit. Record repository, full revision, NAR, lockfiles, toolchain, package/policy identities, and actual capability inventory.
3. Run acceptance against that source. Keep later qualification metadata distinct from tested package bytes.
4. Retain the owner's decision for the exact tag, source, body, and assets. Never move or reuse published tags, including `v0.1.0`.

## Anonymous acquisition

Use isolated home, XDG, Cargo, and target directories with no credentials, SSH agent, private builders/cache, Git rewrites, or sibling checkouts. Record permitted substitutes. Reusing private store objects does not establish anonymous acquisition.

[`vendor/dependencies.ncl`](../vendor/dependencies.ncl) owns admitted inputs; [`tools/import-public-dependencies.py`](../tools/import-public-dependencies.py) projects their archives/checksums. Build all five primary outputs from the full public pin and retain commands, versions, exits, logs, and source identity. Acquisition failure blocks acceptance.

## Real consumer proof

Use matching source-bound runner/Cargo executables and a fresh capture directory:

```bash
python3 tools/public-release-smoke.py \
  --runner "$OCTET_RUNNER" --cargo "$OCTET_CARGO" \
  --output "$CAPTURE_DIR" --downstream valence
```

The helper also accepts `--flake` with a full immutable canonical revision and `#cargo-octet`.

Capture consumer-owned configuration and committed lockfile; denied `unchecked_division`; a guarded fix under the same scope/configuration; original Rust bundles and verification; and rejection of a tampered copy. Include the real downstream inventory and residual warnings. See the [walkthrough](examples/first-checked-rust-patch/README.md). A version string or warning-only exit alone is insufficient evidence.

## Reviewed gates that cannot be mechanically waived

- **Object corpus:** preserve the [reviewed source/reference tuple](../cargo-octet/tests/fixtures/object-corpus/source-token-v2/reviewed-source-manifest.json) and [owner decision](../.cairn/archive/1970-01-01-resolve-open-assurance-issues/evidence/rc1-import-clean-owner-approval.txt). Future producer/test changes need review; do not regenerate expected bytes to force a pass.
- **Fingerprint examples:** use real producer output; preserve deliberate missing-review and warning cases.
- **Self-check:** rerun the accepted [warning budget](self-check-warning-budget.md) and tamper controls without expanding it or suppressing findings.
- **Cairn:** retain complete signed [pilot](../fixtures/cairn-cob-pilot/README.md) and [conflict](../fixtures/cairn-cob-conflict-pilot/README.md) drills with the selected provider/policy.
- **Valence page:** its historical payload remains historical; changing its render date does not execute its claims.

## Required verification

Run changed-surface checks and every required repository gate from the Nix devshell. The release checks include:

```bash
nix build .#checks.x86_64-linux.release-candidate-smoke --no-link -L
nix flake check -L
nix develop -c cargo test -p octet-standards --lib release_cohort
```

The smoke check exercises a fresh consumer with an empty Rustup home and retains bundles under `consumer-onboarding/`. Anonymous public acquisition and the downstream inventory remain separate requirements.

The [CI workflow](../.github/workflows/nix-flake-check.yml) owns Bubblewrap admission, producer scheduling, deadlines, and cache permissions. Required gates include formatting, Clippy, policy freshness, source/reference parity, signed fixtures, and native Cairn validation/review/traceability. Cached identical derivations are prior results; claims of fresh execution need corresponding build logs.

Refresh the cohort's inventory/toolchain/lock projections and evidence identity from the selected source. Keep source, notice, dependency, receipt, digest, and unsupported-profile negative controls. A valid blocked manifest is not release-ready.

### Observed native Cairn gates and closure

For frozen RC source `4aba4019`, strict validation, selected `octet-default` traceability, and proposal/design/tasks gates passed. Authorized sync/archive moved the change into [its archive](../.cairn/archive/1970-01-01-resolve-open-assurance-issues/). The `1970-01-01` directory label is provider output, not execution time.

This did not establish the separate composite Onix `release-readiness` check, whose agent-completion fixtures were absent.

## Legal, history, and distribution limits

Preserve `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, `LICENSES/`, and upstream notices. Do not reintroduce removed Adam Murray standards prose without redistribution permission or merge old prohibited history back in.

Review reachable history and nested archives as well as the working tree. Secret scanning does not establish privacy or distribution rights. Canonical cleanup cannot erase forks, caches, old clones, or prior disclosure.

Binary/registry distribution needs its own corresponding-source, dependency/native closure, packaging, and license review.

## Publication and adoption acceptance

Publish only the approved immutable source after its complete gates, consumer captures, independent review, and owner decisions are recorded. Link qualification evidence and actual support limits in the release body.

Outreach needs its own approved message and recipient/channel. Collect real human installation and first-patch feedback before claiming pilot acceptance. Stable `0.1.1` needs its own frozen source, qualification, and pilot; renaming this RC does not provide them.
