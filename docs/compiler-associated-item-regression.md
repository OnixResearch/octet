# Associated-item compiler regression

## Cause and correction

Associated-item callbacks labelled types and constants as functions, causing
`fn_sig` queries to crash rustc. The collector now maps compiler definition kinds:
associated types become `TypeAlias`, constants become `Constant`, and methods
remain `Function`. Only methods carry signatures. Policy and receipt schemas are
unchanged.

## Reproduction and controls

This dependency-free example reproduced the crash:

```rust
#![no_std]

pub trait Visitor {
    type Value;
}

pub struct ValueVisitor;

impl Visitor for ValueVisitor {
    type Value = u32;
}
```

Cargo accepted it; Octet `38b3d281` crashed on `Visitor::Value`. The corrected
collector completed and its bundle verified.

The repository fixture covers associated types, constants, and a default method,
checking kinds/signatures across ten Cargo units. The missing-shard control still
requires incomplete coverage. Run:

```sh
nix build .#checks.x86_64-linux.compiler-architecture-targets .#checks.x86_64-linux.project-architecture-policy .#cargo-octet --no-link -L
```

## Limits

Successful collection does not erase policy findings: the minimal inventory
consumer still reports a missing composition root and required compiler unknown.
Stale exports still reject before compilation. This regression control is not
Workday acceptance and makes no tenant calls.
