# Octet 0.1.1-rc.1 launch plan

## Objective

Help a Rust maintainer reach a useful first check without private setup help, then collect feedback from real workspaces. The [RC is published](https://github.com/OnixResearch/octet/releases/tag/v0.1.1-rc.1); human pilot feedback and approved outreach remain outstanding.

## Non-goals

This candidate supports source-only Nix on `x86_64-linux`. Additional distribution formats, platforms, or a hosted service need separate work and qualification.

## Launch thesis

Show one useful policy finding, its fix, and the saved evidence. Let maintainers judge whether that helps their review workflow.

## Message map

| Reader | Show | Next step |
| --- | --- | --- |
| Rust maintainer | Lint catalog, scope configuration, actual findings | Check one owned crate |
| CI owner | Exit codes, JSONL/SARIF, artifact verifier | Save a bundle in CI |
| Formal-methods reviewer | Property, model/source, verifier, assumptions | Inspect a scoped proof receipt |

## Phases

The windows below are planning estimates, not committed dates.

### Phase 0: release readiness (T-7 to T-1)

Complete for RC `0.1.1-rc.1`; see [qualification](../release-candidate.md). Changed source needs fresh qualification.

### Phase 1: soft launch and design partners (T-0 to T+7)

Obtain approval for individual invitations. Ask a maintainer to follow the walkthrough on one owned crate, retain actual findings, and report setup failures. Keep the first independent capture free of baselines or blanket disables that would conceal findings.

### Phase 2: public launch (T+7 to T+14)

After external reproduction and message/channel approval, publish the announcement and selected community drafts. Disclose maintainer status. Obtain permission before naming a participant or using their results.

### Phase 3: sustain (T+14 to T+30)

Fix observed onboarding blockers, triage reproducible issues, and review support load. Keep results bound to the source that produced them.

## Channel plan

The canonical GitHub repository hosts releases, setup, and issues. [Outreach drafts](outreach.md) cover Rust communities, newsletters, social posts, individual invitations, and talks. Use channels selectively and follow their posting rules.

## Content calendar

Order work by dependencies: human walkthrough reproduction → onboarding repairs → approved announcement → selected community posts → feedback review. Preserve the published release body and immutable tag.

## Metrics

Record observed runs and verification results, time to the first finding, repeat usage, setup failures, and maintainer support time. There is no product telemetry or measured adoption baseline in this plan. Stars and impressions do not measure successful use.

## Roles

The release owner controls source qualification/publication; maintainers own triage and corrections; each outgoing message needs a named approver. Record actual assignments in the launch tracker.

## Risks and mitigations

Lead with platform/toolchain/license constraints. Test the pinned install instructions. Inventory findings before promoting policy. Link private reporting instructions and keep proof claims within the declared property scope.

## Go/no-go criteria

Use the [launch checklist](launch-checklist.md). Broad outreach requires a working externally reproduced path and approval of the actual content/channel. New releases require all source-bound gates and owner decisions again.

## Rollback and correction

Stop promotion of a broken install or unsupported claim, correct its original page, and qualify replacement bytes under a new version. Follow [SECURITY.md](../../SECURITY.md) for incidents; keep published tags immutable.

## Post-launch review

Which teams reached a saved bundle and verified it? Where did setup fail? What required support? Which findings helped? Use those observations to choose the next onboarding fix or scoped release change.
