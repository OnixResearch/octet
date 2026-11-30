# Effect capability ports

Pure cores receive typed data and return plans, diagnostics, decisions, or events.
Shells own filesystem access, processes, environment, clocks, randomness, network,
logging, metrics, async state, and output.

`ProcessCommandPlan` binds argv, timeout, and environment allowlist before spawning.
The shell executes it; core helpers classify captured success, failure, malformed,
missing, and timed-out results. Tests can exercise those decisions without
spawning processes.

Filesystem access uses typed workspace, source, artifact, proof, and cache roots.
Locators must be relative. Traversal, absolute paths, symlinks, and non-regular
files are rejected. Reads open without blocking and inspect the handle, so FIFOs,
devices, and directories cannot stall the shell or masquerade as file content.

Keep capabilities narrow: `ProcessCapabilityToken` grants process authority only.
Prefer concrete values when the core needs data rather than access.

These boundaries and their lints/manifests make effects reviewable; they do not
constitute a Rust effect system or establish that every core and dependency is
effect-free.
