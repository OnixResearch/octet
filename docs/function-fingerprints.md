# Function fingerprints

Use fingerprints to detect changes to selected reviewed functions. A changed
signature, attribute, or body requires re-review; a matching fingerprint does
not establish correctness.

## Marker forms

Comment markers work in stable Rust:

```rust
// octet-fingerprint: b3:<hash>; review=safety-critical; evidence=path/to/check.txt
fn checked_transition(input: State) -> State { /* ... */ }
```

The scanner also recognizes this single-line attribute form; Rust needs an
appropriate attribute macro to compile it:

```rust
#[fingerprint("b3:<hash>", review = "safety-critical", evidence = "path/to/check.txt")]
fn checked_transition(input: State) -> State { /* ... */ }
```

Place the marker directly above the first outer attribute, or `fn` if there
are no attributes. A contiguous block may contain one fingerprint marker and
one `// octet-object:` marker in either order. Write/update commands append
new markers to that block.

Blank lines, doc comments, duplicate fingerprint markers, markers inside the
body, or markers between attributes and `fn` leave a marker unbound. Put doc
comments above the marker. Check/diff fail on unbound markers; write/update
refuse all source rewrites until they are moved or removed. Empty or
nonhexadecimal hashes such as `b3:TODO` still bind and report `missing`.

Metadata uses exact `key=value` pairs separated by `;` or `,`. Surrounding
spaces and value quotes are ignored; empty/`TODO` values are missing.
`preview=` is not `review=`, and `review=macro=allow` does not grant
`macro=allow`.

Hashes cover canonical signature, visibility, attribute, and body tokens,
excluding the marker. Ordinary whitespace and non-doc comments do not change
identity. Literals are hashed whole; compiler-visible doc comments can change
identity. LF normalization keeps CRLF and LF checkouts equivalent. Macro calls
in attributes, signatures, or bodies warn unless the marker explicitly records
`macro=allow`.

The hash format is version 2. Older markers fail with `mismatch` and require
re-review followed by `--update`.

## Operator workflow

Run from a directory containing all scanned paths. Select at most one mode;
the default is `--check`.

```bash
cargo octet fingerprint --check path/to/file-or-directory
cargo octet fingerprint --diff path/to/file-or-directory
cargo octet fingerprint --update path/to/file-or-directory
cargo octet fingerprint --write path/to/file-or-directory
```

| Mode | Behavior |
| --- | --- |
| `--check` | Check marked functions; fail on stale/missing hashes, missing metadata, unallowed macros, or unbound markers |
| `--diff` | Report the same failures without rewriting |
| `--update` | Rewrite stale or missing hashes on existing markers |
| `--write` | Add markers to unmarked functions **and** rewrite stale or missing existing hashes |

Use check/diff before either writing mode. Updating a hash accepts the current
function as the reviewed body; review and commit the source diff with its
evidence.

## Human output

Records identify the function, status, stored/computed identities, review and
evidence metadata, and macro warnings. The summary reports `total`, `match`,
`mismatch`, `missing`, `written`, `macro_warnings`, and `metadata_missing`.
Unbound markers appear separately as `<path>:<line> unbound-marker` and are not
included in those counts.

| Signal | Action |
| --- | --- |
| `mismatch` | Inspect drift and re-review before updating |
| `missing` | Complete the marker hash |
| `written` | Review the accepted marker change |
| `macro_warnings` | Review macro expansion risk before granting `macro=allow` |
| `metadata_missing` | Add `review=...` and `evidence=...` |

Checked examples cover the
[lifecycle](examples/function-fingerprint-lifecycle/lifecycle-transcript.md),
[human summary](examples/function-fingerprint-human-summary/transcript.md),
[warnings](examples/function-fingerprint-warning-summary/transcript.md),
[JSON](examples/function-fingerprint-json-output/transcript.md),
[source scanner](examples/function-fingerprint-source-scanner/transcript.md),
and [downstream smoke](examples/function-fingerprint-downstream-smoke.md).
Changes to these behaviors or transcripts require the aggregate check:

```bash
nix build .#checks.x86_64-linux.docs-examples --no-link -L
```

It checks transcript stdout, JSON fields, human/JSON diff parity, and exact
repaired fixture bytes. Use individual `fingerprint-*-docs` checks only to
diagnose a failing slice.

## JSON output

```bash
cargo octet fingerprint --check src --output-format=json
```

The report includes the mode and function records with paths, names, stored
and computed hashes, status, metadata, and macro-warning flags.
`unbound_markers` contains `{"path", "line"}` entries only when such markers
exist. Paths are relative to the current directory with `/` separators,
including for absolute input paths. Inputs outside that directory are rejected
before marker reads or writes.

For example, list drift from a saved report:

```bash
jq -r '.records[] | select(.status != "match") | "\(.path) \(.name) \(.status)"' fingerprint.json
```

## Review manifests

```bash
cargo octet fingerprint --check src --review-manifest artifacts/fingerprint-review.json
```

The manifest records tool/version, relative input paths, mode, a BLAKE3
`manifest_hash`, and records sorted by path, function name, and stable ID.
Records include computed/stored identities, metadata, macro warnings, and
`requires_review`.

## Source-scanner boundaries

The scanner reads source, skips `fn` tokens inside `macro_rules!` definitions,
and does not inspect generated functions. Use explicit source wrappers for
reviewed generated-code boundaries.

Comments and literals do not create functions, end bodies, or create macro
calls. Macro detection requires a name/path followed by `!` and a group;
`if !(ready)` is not a macro. Signature scanning respects nested delimiters
and generic arguments, including array semicolons. A top-level `;` marks a
bodiless declaration. Whitespace or comments may separate `fn` and its name;
Unicode and raw identifiers are preserved. This is not complete Rust syntax
coverage. Scanner changes affecting names or identities require re-review.

Each explicit input must exist and be a directory or `.rs` file; invalid paths
fail before scanning. Directories are traversed recursively across Rust files.
Check/diff gate only marked functions. The same input-existence rule applies
to object commands and function-address scopes.

Function-address collection has additional symlink rules:

- Declared `--function-address-path` or `core_source_scopes` reject directory
  and Rust-file links escaping the workspace.
- Whole-workspace scanning skips external directory links but rejects external
  `.rs` links.
- The artifact lists sorted workspace-relative skipped paths in
  `skipped_directory_links`; stderr notes include their targets. Targets are
  omitted from the artifact for reproducibility.
- Skipped sources receive no addresses. The skipped list does not enter
  evidence-chain roots; declare scopes to reject such links instead.

Fingerprint and object input traversal continues to follow these links.
