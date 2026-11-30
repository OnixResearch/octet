# Boolean API migration inventory

Historical inventory for `raw_bool_parameter` and its suppression guard.
The recorded run covers those two rules on compiled workspace targets.

## Octet workspace

The `origin/review/harden-boolean-api-modeling-unverified-20261002` review
identified these migrations:

| Site | Initial shape | Migration |
| --- | --- | --- |
| `crates/octet-standards/src/project_architecture_gate.rs` — `classify_status` | Two private positional flags | Derive integration and policy status from the post-waiver finding slice at the classification boundary. |
| `tests/support/consumer_fixture.rs` — `run_internal` | Two private positional flags | Use `LockfileMutation` for the mutually exclusive check/build mutation modes. |
| `src/safety/no_todo.rs` — `NoTodo::new` | Two public direct-`bool` parameters | Pass a named `NoTodoLintSelection` record; migrate its library registration caller. |
| `cargo-octet/src/evidence_rails.rs` — `validate_kani_claims` | Three private positional flags | Pass the named `KaniClaimEvidence` record. |
| `cargo-octet/src/evidence_rails.rs` — `advisory_database_update` | Two private positional flags | Read the existing `EvaluationInput` at the receipt boundary. |
| `cargo-octet/src/architecture_ir/cargo_fixture_tests.rs` — `run_body_owner_compiler_fixture` | Two private positional flags | Remove the redundant wrapper and route callers through `BodyFixture`. |

The first compiled inventory added:

| Site | Finding | Migration |
| --- | --- | --- |
| `cargo-octet/src/evidence_rails.rs` — `disables_advisory_fetch` | Two private positional flags | Pass the named `AdvisoryFetchEvidence` record. |

The second compiled inventory reported:

| Site | Finding | Migration |
| --- | --- | --- |
| `src/purity/effect_lints.rs` — `pure_contract_violation` | Three private positional flags | Pass the named `PureContractSignals` record. |

All listed sites were migrated without suppressions, baselines, or warning budgets.

The recorded final inventory denied both rules:

```sh
RUSTC_WORKSPACE_WRAPPER=<ui-driver> \
DYLINT_LIBS='["<octet-lint-library>"]' \
DYLINT_NO_DEPS=1 \
DYLINT_RUSTFLAGS='-D raw_bool_parameter -D raw_bool_parameter_suppression' \
cargo check --workspace --all-targets --message-format=short
```

That run exited **0** with no findings from either rule. Unrelated warnings
remained; this was not a catalog-wide deny-all result.

## Selected external consumer

No external consumer migration or selected-target receipt is recorded here.

## Same-callable Clippy co-report

`cargo-octet/tests/clippy_restriction_profiles.rs` compiles a disposable
four-`bool` public function under both rails. The Octet lint reports each
direct parameter, and the independent warning-level
`boolean-api-modeling` Clippy profile reports `fn_params_excessive_bools` in
its own receipt with checker `clippy`, profile `boolean-api-modeling`, and its
own finding family. The tools preserve separate identities and do not replace
one another.

## Upstream style boundary

See the [Radiance style reference](boolean-api-modeling.md#upstream-style-boundary)
for the revision, license, and selected guidance. It is not compiled evidence.
