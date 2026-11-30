# Octet 0.1.1-rc.1 outreach drafts

**Not approved for sending.** Approve the exact message and recipient/channel first. Disclose maintainer status and follow channel rules. These drafts refer to the published [candidate](https://github.com/OnixResearch/octet/releases/tag/v0.1.1-rc.1).

## Show HN

**Title:** Show HN: Octet — Rust policy checks with saved evidence

```text
I maintain Octet. It runs 77 Dylint lints, applies checked-in policy, and saves
local JSONL/SARIF findings and provenance. A separate verifier checks artifact
integrity; this does not prove the checked program correct.

The RC uses Nix on x86_64-linux, pinned nightly Rust/Dylint, and AGPL-3.0-or-later.
I'd appreciate feedback on the first-check setup and whether the saved results
help code review: https://github.com/OnixResearch/octet
```

## r/rust

**Title:** Octet 0.1.1-rc.1: Rust lint policy and local evidence bundles

```text
I maintain Octet, a Dylint-based tool for repository-owned Rust policy. It adds
77 lints, scope configuration, saved findings/provenance, and artifact verification.
Optional proof integrations retain their own property/model scope.

Try the first checked patch: an unchecked division, a guarded fix, and verified
bundles. The RC requires Nix on x86_64-linux and pinned nightly Rust; the license
is AGPL-3.0-or-later. Setup and feedback: https://github.com/OnixResearch/octet
```

## This Week in Rust / Rust Weekly

```text
Octet 0.1.1-rc.1 provides 77 Dylint lints, repository-owned policy, JSONL/SARIF
findings, and artifact verification. Source-only Nix on x86_64-linux; pinned
nightly Rust; AGPL-3.0-or-later. https://github.com/OnixResearch/octet
```

## Short social post

```text
I maintain Octet: Rust lint/policy checks with local findings and provenance.
Try the first checked patch in the 0.1.1-rc.1 walkthrough. Nix/x86_64-linux,
pinned nightly Rust, AGPL-3.0-or-later: https://github.com/OnixResearch/octet
```

## Professional-network post

```text
I maintain Octet, a Rust policy tool that saves findings and provenance for
code review and CI. I'm looking for feedback from teams evaluating one owned
crate: which findings help, and where does setup get in the way?

The RC uses Nix on x86_64-linux with pinned nightly Rust/Dylint and an AGPL-3.0-or-later
license. Artifact integrity is separate from program correctness.
https://github.com/OnixResearch/octet
```

## Design-partner invitation

**Subject:** Try Octet on one Rust crate?

```text
I maintain Octet and would value your feedback on its Rust policy checks.
The evaluation is one owned crate: run the pinned RC, retain the findings,
verify the bundle, and decide whether the results help review.

It requires Nix on x86_64-linux and pinned nightly Rust/Dylint; the license is
AGPL-3.0-or-later. No migration commitment or public naming without permission.
Would this fit your workflow? Setup: https://github.com/OnixResearch/octet
```

## Meetup / conference abstract

**Title:** Rust policy checks you can inspect after the run

```text
A demonstration of Octet's lint findings, checked-in policy, local artifacts,
and integrity verification, using an unchecked division and its guarded fix.
We'll distinguish static checks from scoped proof results and cover the Nix,
nightly Rust, and AGPL adoption constraints.
```

## GitHub feedback prompt

```text
How did your first Octet check go? Include revision, platform, command, scope,
expected/observed result, and redacted evidence:
https://github.com/OnixResearch/octet/issues

Use SECURITY.md for vulnerabilities; keep private source and exploit details
out of public issues. Support is best-effort.
```
