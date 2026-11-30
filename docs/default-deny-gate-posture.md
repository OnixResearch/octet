# Default-Deny Gate Posture

Consumers opt into Octet checks through a wrapper, pre-commit hook, or CI. Make
the checked command the normal path wherever findings should block a build.

## What this provides

### 1. Checked-build wrapper template

Copy `templates/octet-check.sh` into your workspace and make it executable:

```sh
#!/bin/sh
set -eu

cargo octet check
exec cargo check "$@"
```

The gate runs first; nonzero status stops the build. Arguments go to `cargo check`
only. A Cargo alias cannot run both commands with this sequencing.

### 2. Posture documentation

CI must run the gate and fail on nonzero status: `0` means the check passed,
`1` means blocking findings, and `2` means integration failure. Warning-only
findings can still exit 0. Running plain Cargo bypasses this wrapper; Octet does
not intercept Cargo commands.

### 3. CI integration template

Copy the step from `templates/ci-gate.yml`:

```yaml
- name: Octet checked path
  run: |
    cargo octet check --output-format sarif --artifact-dir artifacts/octet
    cargo octet artifact verify --artifact-dir artifacts/octet
```

This writes SARIF/sidecars and verifies artifact integrity before later build
steps.

## What this does not provide

Octet installs no automatic `build.rs` hook or gate-bypass flag. Consumers own
adoption and CI enforcement. A passing gate is bounded lint/policy evidence;
see [evidence tiers](trust-boundary-evidence.md).
