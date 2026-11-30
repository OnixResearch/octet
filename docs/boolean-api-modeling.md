# Boolean API modeling

`raw_bool_parameter` reports direct `bool` parameters on crate-owned public
free functions, inherent methods, and public trait declarations. It also
reports private functions, methods, and closures with at least two direct
boolean parameters. One private predicate flag is permitted; the private
minimum is a lint constant.

`deploy(true, false)` hides the arguments' meaning and valid combinations. The
lint identifies the callable and parameters; the API owner chooses the domain
type. There is no automatic type rewrite.

## Upstream style boundary

The [Radiance STYLE guide](https://code.radiant.computer/radiance/tree/8c7552bb010a226d2686724e93e8e5d064ec01cdf46523185eebb9937588f7e4/STYLE)
at revision `8c7552bb010a226d2686724e93e8e5d064ec01cdf46523185eebb9937588f7e4`,
under its [MIT license](https://code.radiant.computer/radiance/tree/8c7552bb010a226d2686724e93e8e5d064ec01cdf46523185eebb9937588f7e4/LICENSE),
is the style reference for named modes, readable call sites, option records,
and types that encode valid states. Octet adapts those BOOLEANS, CALLSITES,
and TYPES ideas into this bounded Rust rule. Radiance's helper-size and
panic/error guidance is excluded; its compiler is not an Octet dependency.

## Choose the smallest meaningful type

| Shape | Use | Example |
| --- | --- | --- |
| Enum | Mutually exclusive modes or actions | `publish(PublishMode::Preview)` |
| Options record | Independent choices for one operation | `deploy(DeployOptions { force, verify })` |
| Typestate | Operations valid only in a particular phase | A connected state exposes send operations |
| Nominal wrapper | A stable domain meaning that must not mix with other flags | Convert wire/FFI booleans at an adapter boundary |

Check that all options-record combinations are valid. Migrate every call site
and verify behavior for each old value or combination; document public API
changes in release notes. Externally owned trait implementations must retain
the owner's signature.

## Exact lint boundary

The closed Nickel `boolean_api_policy` in
`standards/strict-profiles/profiles.ncl` defines covered shapes, the private
minimum, and exceptions. Strict-profile validation binds it to the profile
identity; consumer warning budgets do not replace it.

Only direct `bool` parameters count. Return values, fields, ordinary predicates,
locals, `Option<bool>`, generic aliases, and wrapped booleans are outside the
rule. Generated expansions and externally owned trait implementation signatures
are excluded. A clean result does not establish valid state modeling or
behavioral compatibility.

Related checks have separate purposes:

- `bool_naming` checks local `let` names, not parameters.
- `too_many_parameters` defaults to five counted parameters.
- The warning-level `boolean-api-modeling` Clippy profile selects
  `clippy::fn_params_excessive_bools`. It does not cover one public boolean.
  Clippy and Octet retain independent checker and finding identities.

## Compatibility exceptions

Prefer migration. For a fixed published contract, place one expectation on the
exact API, with this reason format:

```text
external compatibility contract: <specific contract>; owner: <named-owner>
```

The owner is one stable team or person identifier. For example:

```rust
pub enum PluginAction { Enable, Disable }

#[expect(
    tigerstyle::raw_bool_parameter,
    reason = "external compatibility contract: plugin ABI v2 fixes this exported signature; owner: plugin-abi"
)]
pub fn legacy_plugin_entry(is_enabled: bool) -> PluginAction {
    if is_enabled { PluginAction::Enable } else { PluginAction::Disable }
}
```

`raw_bool_parameter_suppression` rejects `allow`, broad expectations, and
expectations without the exact contract reason and owner. Crate, module, or
workspace suppressions, disabled lint settings, baselines, and warning budgets
cannot satisfy the strict migration. Generated code and external trait
signatures use their explicit exclusions.

Strict admission also checks `match`-arm attributes: direct or structure-group
allowances, including active `cfg_attr`, can hide a nested closure finding and
produce a guard error. Unrelated arm attributes remain permitted.

See the [lint reference](lint-reference.md),
[Clippy profiles](clippy-restriction-profiles.md), and
[recorded migration inventory](boolean-api-migration-inventory.md).
