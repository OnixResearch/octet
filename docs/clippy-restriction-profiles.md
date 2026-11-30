# Clippy restriction profiles

Octet's optional Nickel-authored Clippy profiles complement its semantic lints on a separate `static_lint` rail with checker identity `clippy`. The catalog selects individual restrictions and rejects the blanket `clippy::restriction` group.

## Shipped profiles

| Profile | Posture | Intended scope | Selected restrictions |
| --- | --- | --- | --- |
| `production-safety` | deny | General owned production targets | `dbg_macro`, `mem_forget`, `undocumented_unsafe_blocks`, `multiple_unsafe_ops_per_block` |
| `canonical-determinism` | deny | Canonical artifacts, evidence codecs, protocol/file-format workspaces | production set plus `host_endian_bytes`, `iter_over_hash_type` |
| `shell-boundary-inventory` | warn | Gradual functional-core/imperative-shell cleanup | `exit` |
| `boolean-api-modeling` | warn | Independent boolean-parameter inventory alongside Octet's strict API check | `fn_params_excessive_bools` |

[`standards/clippy-restrictions/profiles.ncl`](../standards/clippy-restrictions/profiles.ncl) generates `standards/clippy-restrictions/generated/profiles.json`. Octet's own flake `clippy` check derives its denied `production-safety` flags from that catalog.

Octet strict profiles separately cover unwrap/expect, panic/TODO, arithmetic/narrowing, platform-dependent casts, deterministic output, and suppression governance. `boolean-api-modeling` deliberately co-reports with [`raw_bool_parameter`](boolean-api-modeling.md): Clippy flags excessive boolean parameters; Octet also checks a single direct `bool` on covered public APIs. Preserve distinct checker/rule/finding identities and messages.

## Run and verify

```bash
cargo octet check \
  --profile robust \
  --artifact-dir artifacts/octet

cargo octet evidence collect \
  --rail clippy-co-reporting \
  --run \
  --profile production-safety \
  --workspace-root . \
  --artifact-dir artifacts/clippy-restrictions

cargo octet artifact verify \
  --artifact-dir artifacts/clippy-restrictions
```

Profiled runs use the embedded catalog unless `--config PATH` supplies another catalog satisfying the same schema and bounded lint allowlist. The runner builds fixed quiet workspace/all-target JSON argv and rejects `--command`. Compatibility modes retain JSON import and unprofiled runs with fixed `cargo clippy --message-format=json`; unprofiled runs also reject non-empty `--command`.

Receipts bind catalog/profile BLAKE3 identities, lint level and IDs, exact argv/workspace scope, findings/source severity, exit code, and non-claims. Denied findings fail the rail. Nonzero Cargo/Clippy exits without a denied finding are integration failures. Stderr is not parsed as Clippy JSON.

## Scope and exceptions

Select `canonical-determinism` where output order and byte order are contractual. Kernel/FFI ABIs may require native-endian encoding; unordered hash iteration may be harmless without ordered output or replicated decisions. Use the narrower profile where appropriate, or a local reasoned exception:

```rust
#[allow(
    clippy::host_endian_bytes,
    reason = "Kernel ABI requires native-endian field encoding at this adapter boundary"
)]
fn encode_kernel_field(value: u64) -> [u8; core::mem::size_of::<u64>()] {
    value.to_ne_bytes()
}
```

Rerun positive/negative fixtures after toolchain changes. Clean results are bounded compiler-lint evidence, not proof of behavioral correctness, panic freedom, memory safety, runtime determinism, compiler correctness, whole-program correctness, or release eligibility.
