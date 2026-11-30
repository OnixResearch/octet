# Octet 0.1.1-rc.1 launch checklist

The RC is published. Checked items below summarize its [source-bound release record](../release-candidate.md); they do not qualify future revisions. Announcement and outreach remain separate approvals.

## 1. Source identity and legal review

- [x] Freeze source `4aba4019f77f95cb9c3e25ff27964898d708cef0`, NAR, inventory, locked inputs, and cohort.
- [x] Retain history/archive, privacy, notice, and distribution-rights reviews with the [owner decision](../../standards/release/rc1-owner-decision.txt).
- [x] Preserve `v0.1.0`; publish the new immutable `v0.1.1-rc.1`. The old `octet-public` channel remains unsupported.

## 2. Candidate acquisition and required gates

- [x] Build all five primary outputs and archive all 32 locked inputs anonymously from a new public-only store.
- [x] Record actual packaged version output and complete local release gates, including producer/compatibility checks and negative controls.
- [x] Retain exact-source GitHub run `43665436695`, with successful `core` and `verify`.

Qualification covers source-only Nix on `x86_64-linux`. Later documentation edits are not relabeled as tested package bytes.

## 3. Real consumer evidence

- [x] Capture committed consumer lockfile, denied division, guarded fix, original bundles, verification, and tamper rejection under unchanged scope/configuration.
- [x] Capture public Valence's selected library scope: 44 warnings, zero errors, verified artifacts, unchanged tracked inputs.
- [ ] Obtain a human reproduction of the first checked patch. Automated downstream capture does not fulfill this pilot step.

## 4. GitHub hosting and support

- [x] Retain API observations for private vulnerability reporting, secret scanning/push protection, dependency alerts, and security-update PRs.
- [x] Publish issue templates, private reporting instructions, and best-effort support expectations.

Before another release, read back current branch protections and hosting settings. The required protection policy is recorded in the [release checklist](../release-candidate.md#verified-hosting-settings).

## 5. Content, privacy, and owner approval

- [x] Publish the approved body and four byte-verified data assets.
- [x] Retain source-bound independent reviews, owner authorization, and completed native lifecycle records.
- [ ] Approve each announcement/outreach message and recipient/channel before sending; disclose maintainer status.

## 6. Owner-only publication sequence

Completed for this RC. For a new candidate:

1. Freeze source and matching receipts; complete every required gate.
2. Obtain the publication decision for the exact source, tag, body, and assets.
3. Publish the new immutable prerelease once.
4. Verify anonymous acquisition, resolved full revision, version output, and asset bytes.
5. Update status from observed results; conduct only approved outreach.

## 7. Correction and retirement

Stop promotion when acquisition, evidence, or claims fail. Correct notes with a dated explanation and qualify a new version when bytes change. Never move published tags or reuse receipts for changed source. Follow [SECURITY.md](../../SECURITY.md) for vulnerabilities; retirement cannot erase existing clones or caches.
