# Nickel export helpers

Octet authors policy/configuration in Nickel and generates native runtime artifacts. Ordinary `cargo octet check` does not invoke Nickel. Admission and byte identity come from `nickel-export-core`, pinned to revision `257fafc1c746f1faf156207043a4c826bfb16d49` of `OnixResearch/nickel-export`.

The [Octet facade](../crates/octet-standards/src/nickel_export.rs) retains the spec/manifest format. The [spec contract](../standards/nickel-exports/contracts.ncl) declares a family ID, source, dependencies, optional selector/contract, output path, and format (`json`, `toml`, `yaml`, or `raw`).

After export, `octet-standards nickel-export-manifest` records source, dependency, output, command, byte length, and BLAKE3 identities. This establishes freshness of captured bytes, not successful evaluator execution by itself.

Declared dependencies must exactly match the recursive import closure. The scanner ignores comments and string contents, follows interpolations, resolves quoted imports relative to their source, and keeps bare package names. It scans Nickel imports recursively, including `as 'Nickel`; data imports (`json`, `yaml`, `yml`, `toml`, `txt`, or an explicit other format) count as dependencies without being scanned as Nickel. Missing and unused declarations fail admission.

The core rejects secret-bearing authored material unless the family permits it. Contract labels and structured diagnostics remain Octet-owned. Keep tool-native files native when Nickel adds no validation value.

The [cutover manifest](../standards/nickel-export-cutover/manifest.ncl) binds dependency and source identities. [Migration profiles](../standards/nickel-export-cutover/migration-profiles.ncl) record consumer handoffs and rollback boundaries. Local path overrides are diagnostic; downstream implementation and publication remain each consumer's responsibility.
