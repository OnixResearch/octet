# DevTools Rail Audit

Enforcement commands for the DevTools policies in the [registry](../../standards/policies/registry.ncl).

| Policy ID | Rail | Current enforcement |
|---|---|---|
| `tigerstyle.devtools.single-command-verification` | flake / local commands | `nix flake check`, README quick-start commands, and `docs/standards/policy-contract.md` |
| `tigerstyle.devtools.deny-warnings` | rustc / Clippy | crate-level `#![deny(clippy::all)]`, `#![deny(clippy::pedantic)]`, and `cargo clippy --workspace --all-targets -- -D warnings` |
| `tigerstyle.devtools.formatting` | rustfmt | `rustfmt.toml`, `cargo fmt --all --check`, and flake `fmt` check |
| `tigerstyle.devtools.documentation-gates` | rustc | `#![deny(missing_docs)]` in the `octet-standards` crate root |
| `tigerstyle.devtools.lint-suppressions` | `octet-standards` | suppression parser validates policy ID, source section, owner, rationale, review trigger, safer default, and narrow scope; valid suppressions move only the covered policy/path/line diagnostic into `suppressed_diagnostics`; flake `standards-fixtures` proves compliant, noncompliant, and hard-rule suppression fixture behavior |
| `tigerstyle.architecture.fcis-crate-boundary` | `octet-standards` | architecture fixtures prove the FCIS source-shape checker without coupling it to the Dylint crate |
| `tigerstyle.idioms.thin-forwarder-verifier` | Tiger Style lints | `.#cargo-octet` wrapper supplies `clang`, `mold`, `pkg-config`, and the pinned Rust toolchain |

## Local commands

```bash
nix develop path:. -c cargo fmt --all --check
nix develop path:. -c cargo clippy --workspace --all-targets -- -D warnings
nix develop path:. -c cargo test -p octet-standards
nix run .#cargo-octet -- check
nix build .#checks.x86_64-linux.policy-registry --no-link
nix build .#checks.x86_64-linux.standards-fixtures --no-link
nix run .#octet-policy-validate
nix run .#octet-standards -- --help
```
