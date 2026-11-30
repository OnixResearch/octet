# Law-tested deterministic cores

Octet's law tests check pure-core invariants with bounded, checked-in case matrices. Replay failures by focused test name.

## Replay commands

From the Octet checkout:

```bash
nix develop -c cargo test --lib config_law -- --nocapture
```

From the standalone Valence checkout at `7546a78b4eeef8686c6837e187aa12420f4f03bb`:

```bash
nix develop -c cargo test -p valence-core evidence_index_law -- --nocapture
```

Valence owns the evidence-index laws; Octet's local `crates/valence-core` is an excluded legacy fixture. See [the cutover](valence-core-cutover.md).

## Law catalog

| Core | Law | Generated domain | Budget | Negative coverage |
| --- | --- | --- | ---: | --- |
| `src/config.rs` lint-level parser/validator | Valid per-lint levels normalize deterministically. | `no_unwrap` and `no_panic` crossed with `allow`, `warn`, and `deny`. | 6 cases | Invalid levels (`fatal`, `Deny`, ` warn `) return typed `InvalidLintLevel` diagnostics and no accepted override. |
| `src/config.rs` config precedence | `disabled_lints` wins over `lint_levels`. | `no_unwrap` and `no_panic` crossed with every valid level. | 6 cases | Conflicting disabled/level entries return stable `ConflictingDisabledLintLevel` diagnostics and keep the lint disabled. |
| Standalone `valence-core` evidence codebase index | Equivalent inputs have byte-stable identity. | Reversed input order and two absolute-root locator variants. | 3 cases | Conflicting duplicate locators with malformed JSON fail closed with strict-mode errors and stable ordering. |
| Standalone `valence-core` evidence codebase index | Records and diagnostics remain deterministically ordered. | Every generated evidence-index law case. | shared | Ordering assertions run on positive and negative generated cases. |

Concrete examples, UI fixtures, golden outputs, transcripts, and Nix rails still define user-visible behavior. Law tests check invariants expected to survive refactors.

## Boundary of the law doctrine

Pure-core tests and verified models do not establish deployed correctness. Scheduling, failure, and extension behavior require scoped system-level interleaving, fault-injection, and conformance tests; see [the proof-to-implementation gap](proof-implementation-gap.md).
