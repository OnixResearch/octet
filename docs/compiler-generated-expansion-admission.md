# Compiler-generated expansion admission

## Cause

The collector previously required macro definitions for compiler-generated
imports and test harnesses, rejecting workspaces accepted by Cargo. These are
compiler AST passes, not macros.

## Boundary

The collector accepts exactly `AstPass(StdImports)`, `AstPass(TestHarness)`, and
`AstPass(ProcMacroHarness)` without a macro definition. Expansion facts, generated
spans, call sites, bodies, and effects remain recorded; `macro_definition` stays
`None`. Other definition-less expansions still emit `UnsupportedExpansion`.

The receipt schema is unchanged, but the producer identity changed. Consumers
must bind the corrected collector and regenerate observations.

## Evidence

The recorded ten-unit Cargo fixture changed from rejection to complete coverage
without unsupported expansions; effect observations and missing-shard rejection
remained intact. A pure `no_std` library plus host package produced a clean gate
and valid artifacts. Adding dormant `std::fs::read` produced `domain-core-effect`;
a stale policy export failed before compilation.

The forged-question control has a procedural macro stamp an authored `?` span
onto a different filesystem-reading expression. The actual forged function,
filesystem effect, and unsupported `Try::branch` expansion remain linked to the
same production unit. Gate mode retains `required-compiler-unknown` and
`domain-core-effect`. This checks that lowering case, not arbitrary source-token
authenticity.

Reproduce the owner fixture with:

```sh
nix build .#checks.x86_64-linux.compiler-architecture-targets .#cargo-octet --no-link -L
```

Scoped Rust suites use the pinned Nix shell, empty compiler wrappers, and disabled
incremental compilation.

## Non-claims

This correction does not admit arbitrary generated code or complete Workday H7
acceptance. Source roles, lint coverage, feature rows, and production entry points
still need separate checks. The fixtures make no tenant calls.
