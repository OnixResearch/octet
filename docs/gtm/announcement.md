# Octet 0.1.1-rc.1: announcement draft

**Draft; not approved for publication.**

Octet checks Rust against repository-owned policy and saves findings for code review and CI. The [0.1.1-rc.1 candidate](https://github.com/OnixResearch/octet/releases/tag/v0.1.1-rc.1) is available through Nix on `x86_64-linux`.

## The checked path

Select an owned crate, configure its lint policy, run `cargo octet check`, and inspect the findings.

## What is in the box

77 Dylint lints across six domains, configurable policy, JSONL/SARIF findings, provenance, an artifact verifier, and optional architecture/proof workflows.

## Why evidence instead of another lint dashboard

Saved artifacts let a reviewer inspect a run after the terminal session ends. The verifier checks their integrity and linkage; the run's status still determines whether its checks passed.

## A first checked patch

The [walkthrough](../examples/first-checked-rust-patch/README.md) captures an unchecked division, a guarded fix, verified bundles, and rejection of a tampered copy.

## What Octet is not

Lint cleanliness is not whole-program proof. Optional proof results retain their declared property/model and assumptions. The supported path requires pinned nightly Rust/Dylint; Octet is licensed `AGPL-3.0-or-later`.

## Install

```bash
nix run github:OnixResearch/octet/v0.1.1-rc.1#cargo-octet -- --version
```

Follow the [consumer guide](../consumer-guide.md) to configure scope and prepare the lockfile before checking.

## Who should try it

Rust teams that want consistent policy across patches and saved evidence for review. Start with one crate and inventory its findings before expanding enforcement.

## What comes next

Try the first check and report setup friction with the revision, platform, command, scope, and expected/observed result in [GitHub issues](https://github.com/OnixResearch/octet/issues). Use [SECURITY.md](../../SECURITY.md) for vulnerabilities. Support is best-effort.
