# MIRAI semantic pilot

The pilot records a `blocked` decision; it adds no production evidence rail.

## Pinned provider facts

| Fact | Value |
|---|---|
| Repository | `https://github.com/endorlabs/MIRAI` |
| Revision | `aae0a56f91d9a0a62073bb86e7b2c9793cefc24b` |
| Version | `1.1.12` |
| License | `MIT` |
| Rust toolchain | `nightly-2025-01-10` |
| Target | `x86_64-unknown-linux-gnu` |
| Feature | `bundled` |
| Nix package | `.#mirai-source-provider` |

`fetchFromGitHub` uses the recorded SHA-256 source hash; Octet policy, corpus, receipt, and fixture identities use BLAKE3. The Nix package contains source and provider facts for review, with no execution authority.

## Selected corpus

| Fixture | Expected property |
|---|---|
| `safe.rs` | Checked addition has no reachable overflow panic. |
| `panic_path.rs` | Zero reaches the selected assertion. |
| `precondition.rs` | A zero denominator is rejected before division. |
| `call_edge.rs` | The selected root calls the selected helper. |
| `effect.rs` | The selected function calls a filesystem read operation. |
| `unsupported.rs` | Macro expansion stays outside the pilot normalization contract. |

`standards/mirai/pilot.json` binds each file's path, length, and BLAKE3 identity. `standards/mirai/corpus.json` is its deterministic projection.

## Blocked output contract

The reviewed command and MIRAI setting are fixed:

```text
cargo mirai --manifest-path cargo-octet/tests/fixtures/mirai-pilot/Cargo.toml --lib
MIRAI_FLAGS=--diag=verify
```

The pinned CLI has human diagnostics but no stable machine schema for these facts. The shell returns `stable-machine-output-unavailable` before spawning, clears ambient environment authority, and grants no network authority.

## Comparison and decision

The core supports `agree`, `disagree`, `mirai-only`, `charon-only`, `source-token-only`, and `unknown`, preserving Charon profile and source-token catalog identities. No MIRAI observation is admitted, so the receipt reports `unknown` without rewriting parents.

Promotion measurements remain unavailable; the stable-output criterion is zero. Repeated evaluation produces identical `blocked` receipt bytes and identity in `standards/mirai/decision.json`.

## Validation

```bash
nix develop -c cargo test -p cargo-octet --lib mirai_pilot::
nix build .#checks.x86_64-linux.mirai-semantic-pilot -L
nix build .#mirai-source-provider -L
```

Checks cover policy, corpus identity, fixed planning, blocked execution, malformed output, drift, bounds, missing parents, disagreements, and overclaims.

## Non-claims

The pilot establishes no MIRAI semantic evidence, provider build success, diagnostic stability, compiler/whole-program correctness, verifier soundness, or equivalence with Charon/source-token analysis. It does not change starter, strict-profile, Charon, Aeneas, Kani, Verus, or release paths.
