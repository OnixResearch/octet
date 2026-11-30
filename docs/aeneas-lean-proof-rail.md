# Aeneas-to-Lean proof rail

Select `aeneas-lean` through reviewed proof-policy artifacts and `cargo octet
prove`. Ordinary `cargo octet check` does not run it.

## Provider selection

`standards/proof-rails/aeneas-lean/profile.ncl` and its generated `profile.json`
bind Aeneas, Charon, OCaml, Lean, the Lean library, argv, limits, environment,
extraction policy, assumptions, and semantic references.

The shell requires absolute paths in `OCTET_AENEAS_CHARON`,
`OCTET_AENEAS_AENEAS`, `OCTET_AENEAS_LEAN`, `OCTET_AENEAS_LEAN_LIBRARY`, and
`OCTET_AENEAS_NETWORK_SANDBOX`. The package supplies Charon's exact Rust runtime;
there is no host-rustc fallback.

Execution rules:

- Clear the child environment and rebuild it from the profile allowlist; reject
  a rail with a different allowlist.
- Use rail timeout/stdout/stderr limits, falling back to profile defaults only
  for zero values; record the enforced limits.
- Isolate each stage with denied network, private PID namespace, read-only Nix
  store, bounded output, and a process group killed on exit or timeout.
- Copy Rust inputs without `.git`, `target`, `.lake`, or local `.lean` files.
  Refuse a source-owned `aeneas-lean-library` entry. The Lake package contains
  only generated `Llbc`, approved `Theorem`, and the pinned library.
- Freeze root and nested Lake manifests to path-only, fixed-output dependencies.
  Missing code cannot be fetched.
- Atomically create a fresh work root identified by source root, backend, and
  argv, then remove it on success or failure. An existing root is refused;
  confirm no run is active before removing a leftover directory.

The first `proof_paths` entry supplies the preflighted bytes written to
`Theorem.lean`, regardless of its original filename. Any incomplete stage stops
execution.

## Stage gates

1. **Charon:** observe `has_errors`, serialized options, and target information
   from LLBC. Compare the observed extraction policy with the profile and record
   it in `charon-options.json`. The accepted mappings are `mir = null` →
   `borrowck`, no precise/desugared drops → `include-drops`, no `start_from*`
   selection → `crate`, spans on all declarations → `preserve-spans`, and
   structured JSON LLBC → `llbc-json-v1`. Other values fail.
2. **Include-rule limitation:** the profile records `include_rules` that the
   executed Charon argv does not apply. The receipt records observed rules;
   profile equality is not enforced until that mismatch is resolved.
3. **Aeneas:** bind `translation.json` to LLBC and measured `Llbc.lean`. Every
   local function must match its declaration, Rust name, and source lines;
   every named Lean file must be measured.
4. **Early trust scan:** scan maintained and generated Lean tokens. Undeclared
   `axiom`, `opaque`, external/native definitions, and `sorry`, `admit`, or
   `sorryAx` fail before Lean runs. Comments, plain strings, characters, and
   quoted names are excluded; interpolation holes are scanned only for the
   pinned Lean 4.31 interpolation forms. This filter cannot detect every trust
   input introduced by elaboration.
5. **Lean build:** reject `sorry` warnings from `Theorem.lean` or `Llbc.lean`,
   even when `lake build` exits successfully. Library trust is checked by the
   axiom report.
6. **Axiom inspection:** run `lake env lean --run OctetAxiomCheck.lean <theorem>`
   under the same isolation and limits. The approved name is the first source
   line beginning `theorem ` and must be declared at that name by `Theorem`;
   private, attributed, or namespaced declarations do not satisfy selection.
   The separate program inspects the built modules without modifying the
   theorem or rerunning its commands. Its `octet-aeneas-lean-axioms/v1` report
   unions `Lean.collectAxioms` over **every constant** declared by `Theorem`,
   catching admitted helper lemmas as well as the selected theorem.

`lean-axioms.json` accepts `propext`, `Classical.choice`, and `Quot.sound`.
`sorryAx` is always rejected. Native-code trust (`Lean.ofReduceBool`,
`Lean.ofReduceNat`, `Lean.trustCompiler`, and `native_decide`'s `_native`
axioms) must be explicitly allowed by the profile. Other axioms require a
profile `axioms` or `external_models` entry. Missing, malformed, foreign,
undeclared, or admitted entries fail the rail. See
[`aeneas_execution.rs`](../cargo-octet/src/aeneas_execution.rs) for the exact
pinned scanner and sandbox contract.

## Supported subset

The rail covers the reviewed safe, sequential Charon subset. Unsafe/concurrent
Rust, unsupported nested-loop transfers or extraction features, unresolved
external definitions, and translation/checker failures never become
`formal_proof` evidence.

The initial executable canary imports only `Aeneas.Data`, `Aeneas.Do`, and
`Aeneas.Std.Scalar`. Translation alone remains a stage observation until the
whole chain and named theorem pass admission.

## Assumption and model review

Declare and bind every external model, axiom, assumption, and opaque definition.
The initial profile's empty assumption inventory is explicit. Missing, stale,
or undeclared inputs fail. Its `mechanized-llbc` revision is recorded semantic
metadata, not certification of the pinned translators.

## Theorem requirements

Formal admission requires a named, non-vacuous theorem over the generated
model; independently reviewed theorem-statement BLAKE3; requirement ID and
claim class; explicit generated/maintained boundary; complete declared trust
closure without admissions; and a passing check of that exact theorem.

False, vacuous, stale, unbound, or approval-hash-mismatched theorems receive no
`formal_proof` provenance.

## Rollout order

1. Run positive fixtures and false/vacuous theorem controls.
2. Review extraction, translation, generated-source, and theorem identities.
3. Verify the complete receipt and bundle before exporting to Valence.
4. Rerun the compatibility matrix for provider upgrades.

Intermediate stages remain observations. The final named-theorem receipt is
the property candidate.

## Consumer contract status

The shipped rails include the Octet fixture and a selected external-consumer
fixture. The [consumer contract](aeneas-consumer-contract.md) defines exact
source/theorem selection and supported, blocked, or failed outcomes. Arbitrary
downstream adoption still requires its own reviewed profile.

The [integration roadmap](aeneasverif-integration-roadmap.md) covers ownership
and the deferred Eurydice and Scylla stages.

## Explicit non-claims

An accepted receipt covers its named theorem, source, generated model,
assumptions, package, toolchain, and stage identities. It does not prove
translator/verifier/compiler soundness, external-model soundness, semantic
equivalence, whole-program correctness, unsafe/concurrent Rust correctness, or
release eligibility. BLAKE3 establishes byte identity and linkage.

## Review commands

The provider evidence archive is
`.cairn/archive/2026-07-17-add-aeneas-lean-proof-rail/evidence/`.
Run the upgrade gate, then inspect its receipts:

```bash
nix build --option builders '' --option secret-key-files '' \
  .#checks.x86_64-linux.aeneas-lean-compatibility-matrix --no-link -L
```

It runs two live fixtures serially and the pure admission/rejection matrix.
Empty builder/signing-key options disable host configuration, not repository gates.
