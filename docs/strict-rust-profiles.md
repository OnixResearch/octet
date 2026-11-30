# Strict Rust profiles

Strict profiles select a versioned deny-level lint floor, a minimum
function-address mode, and a policy identity bound into the run artifacts.
A passing run covers the recorded source checks, scope, and toolchain.

## Profiles

| Profile | Checks added | Core scopes required | Address floor | Default address scope |
| --- | --- | --- | --- | --- |
| `robust` | Explicit failure, checked conversion/arithmetic, public unsafe APIs, TODOs, suppression governance | no | `observe` | workspace |
| `bounded-systems` | `robust` plus bounded resources, platform width, exact nominal domains | no | `warn` | workspace |
| `deterministic-core` | `robust` plus declared core effects, deterministic output, exact nominal domains | yes | `deny` | `core_source_scopes` |

`bounded-systems` and `deterministic-core` independently extend `robust`.
The policy source is [profiles.ncl](../standards/strict-profiles/profiles.ncl);
runtime Rust reads its generated JSON and rejects unknown required lints.

All three require `raw_bool_parameter` and enforce its
[compatibility-exception policy](boolean-api-modeling.md). Consumer warning
budgets cannot replace that policy. Bounded/deterministic profiles set
nominal-domain mode to `deny`, overriding consumer inventory mode. Only exact
findings are denied; suffix-discovery candidates are never denied.

## Run a profile

```bash
cargo octet check --profile robust --artifact-dir artifacts/octet
cargo octet artifact verify --artifact-dir artifacts/octet
```

Required lints are enabled at `deny` even when consumer config disables or
lowers them. Profile denies also override `-A`/`-W` in `DYLINT_RUSTFLAGS`.
Compilation rejects `--cap-lints` below `deny` and `--force-warn` reaching a
required lint directly, by alias, or through a group. Other thresholds,
allowlists, and levels remain consumer-owned.

### Source suppressions

- `allow`/`expect` of Clippy or Octet lints/groups require a non-doc `//`
  comment on or directly above the attribute, or a nonempty `reason`.
  Under a profile, `warn` lowering a required lint needs the same justification.
  A `warn` that only raises other lints is unaffected.
- `unjustified_allow` and `unjustified_no_todo_allow` cannot themselves be
  lowered with `allow`, `expect`, or `warn`, including through their groups.
  This is a compiler error that a justification or lint level cannot silence.
- Checks evaluate the whole attribute list: a later `deny`/`forbid` restoring
  the lint prevents a lowering; an earlier one does not.
- Literal `macro_rules!` attributes, including literal `cfg_attr` contents,
  are checked at definition even if unused. Fragment-built or repetition-
  dependent attributes are checked at expansion. Foreign macro output is
  excluded; a local macro attribute is reported once.

### Core scope and construction rules

Core scopes are workspace-relative component prefixes or single files.
`crates/core` covers `crates/core/src/lib.rs`, not `crates/core-shell`.
Leading `./`, trailing `/`, and surrounding whitespace are normalized.
In-root symlinks cover both the compiled path and canonical target.

The lint library warns about missing, root-wide, or escaping scopes. Missing
and root-wide scopes match nothing; escaping targets cover only files compiled
through the in-root path. The same matching applies to
`state_machine_core_scopes` and `state_machine_generated_adapter_scopes`.
Strict deterministic-core admission rejects invalid scopes before compilation.

`concrete_construction_in_core` checks direct `Type::new()` and
`Type::default()` calls using the associated `Self` type, including fallible
constructors. Local and `core`/`alloc`/`std` types are excluded. Other factory
names and dependency behavior are outside this heuristic.

`core_value_provider_types` defaults to empty. It permits reviewed value ADTs
by exact compiler definition path, such as `reviewed_values::Value`.
Import aliases resolve to that identity; prefixes and sibling types do not.
A path covers all resolved versions of that crate, so review every matching
locked dependency and renew review after upgrades. This exception affects only
construction classification; it does not establish provider purity.

## Bootstrap deterministic core

Declare core paths in the workspace's `dylint.toml`:

```toml
[octet]
core_source_scopes = ["crates/domain-core/src/"]
```

Admission rejects missing, empty, absolute, `..`-containing, or symlink-escaping
scopes before Cargo runs. If no explicit function-address path is given, these
scopes define the address universe. `check` and `admit` also reject a set
`DYLINT_TOML` to prevent configuration/evidence disagreement.

First collect and review a baseline:

```bash
cargo octet check \
  --function-addresses observe \
  --function-address-path crates/domain-core/src/ \
  --artifact-dir artifacts/octet-observe
```

Then use it for strict admission:

```bash
cargo octet check \
  --profile deterministic-core \
  --function-address-baseline artifacts/octet-observe/function-addresses.json \
  --artifact-dir artifacts/octet
cargo octet artifact verify --artifact-dir artifacts/octet
```

Explicit stronger modes, paths, and baselines are preserved.
`--function-address-path` and `--function-address-baseline` require an explicit
`observe|warn|deny` address mode or a strict profile, including an architecture
admission binding.

Effective address paths must resolve inside the workspace; invalid paths
exit 2 before Cargo. Collection rejects escaping directory and Rust-file
symlinks within declared scopes. Whole-workspace collection skips external
directory links but still rejects external `.rs` links. Skipped paths appear
in `function-addresses.json` under `skipped_directory_links`, with target notes
on stderr. See [scanner boundaries](function-fingerprints.md#source-scanner-boundaries).

Function addresses identify source tokens; they do not establish semantic
equivalence or dependency-implementation behavior.

## Evidence binding

| Artifact | Profile data |
| --- | --- |
| `command.txt` | Normalized `--profile` invocation |
| `summary.txt` | `Profile`, `Config hash`, `Profile hash` |
| `status.json` | `metadata.profile_name`, `metadata.config_hash`, `metadata.profile_hash` |
| `provenance.jsonl` | `checked_scope = "profile:<PROFILE>"` and artifact hashes |
| `function-addresses.json` | Address evidence enabled by the profile floor |

Changing the profile or generated policy changes its BLAKE3 identity.
Artifact verification recomputes hashes and checks profile-scoped provenance;
it validates saved evidence integrity.

## Compatibility

Without `--profile`, checks retain the `workspace-metadata` behavior,
consumer configuration, and address default. The runner clears ambient
`OCTET_STRICT_PROFILE` from unprofiled children.

The Nix runner includes Cargo, the pinned compiler, Dylint, and its linker
closure; consumers do not need a separate dev shell just to link dependencies.

## Current boundary and next layers

Profiles combine direct source/HIR checks. The separate
`cargo octet admit --profile deterministic-core --closure` command adds
conservative source-token effect propagation with address-bound call summaries;
see [effect-closure admission](effect-closure-admission.md) for its receipt and
limits. Compiler-backed closure, dependency implementation evidence, and
required proof rails are not implicit profile claims.
