# Local SARIF intake

Octet imports a bounded SARIF 2.1.0 subset from a local file. Optional execution runs a checked local producer through Bounded Exec, then uses the same importer.

## Import

```console
cargo octet evidence collect \
  --rail sarif-import \
  --profile codeql-local \
  --config standards/sarif/profiles.json \
  --input target/codeql.sarif \
  --artifact-dir artifacts/sarif-codeql
```

Use `semgrep-local` for Semgrep. Import profiles reject `--run` and `--command`; `-exec-local` profiles cannot be imported.

The intake profile binds driver/version, required rules, source-level mapping, path policy, evidence tier, and limits. `standards/sarif/profiles.json` has identity `b3:81a482fe3b807b973898bd7454e73857605f6c5e48e5092d1d6e47b3fe7a9ce7`.

## Bounded local execution

The profiles pin Semgrep `1.180.0`, CodeQL `2.27.2`, and `codeql/rust-queries@0.1.46`. Real runs against `standards/sarif/fixtures/` produced retained clean and violating reports; automated failure-path tests use an explicitly labeled test executable. The importer accepts Semgrep 1.180.0's `Semgrep OSS` driver spelling for the `Semgrep` profile.

```console
cargo octet evidence collect \
  --rail sarif-import \
  --profile semgrep-exec-local \
  --config standards/sarif/producers.json \
  --workspace-root . \
  --run \
  --artifact-dir artifacts/semgrep-exec
```

Use `codeql-exec-local` for CodeQL. Execution rejects `--input`, `--command`, `--baseline`, `--external-report`, `--parent-artifact`, `--debug-companion`, `--function-address-artifact`, and `--requirement-refs`.

`producers.ncl` defines executable/version identities, rule-bundle bytes or query-pack pins, selected paths/extensions/exclusions, unsupported Rust features, fixed step argv, limits, and non-claims. Its deterministic `producers.json` export has identity `b3:bc12c39f5fdb66607f0acd91f00cd72785f75f526a4f5504d4e2e847492b94cd`.

Each step uses a process group, wall-clock deadline, and per-stream caps. `sarif-producer-execution.json` retains:

- producer/intake profile identities, executable path/hash, and declared/observed version;
- rule-bundle or query-pack identities, step argv, exit codes, and outcomes;
- source snapshot hash and sorted path/content identity rows, selected scope, and unsupported features;
- limits, process outcome, raw report hash, and separate CodeQL creation/analysis steps and database binding.

`bounded_log_identity` is this execution artifact's BLAKE3 identity. Provenance lets artifact verification recheck it alongside the raw report and normalized projection.

### CodeQL database binding

Staging uses `<workspace>/.octet/sarif-producer/codeql-exec-local/`. Successful `codeql database create` writes `octet-sarif-database-binding.json` inside the database, binding source snapshot, language, build mode, query packs, and executable. Analysis rejects missing bindings or any mismatch.

### Outcomes

| Outcome | Meaning |
| --- | --- |
| `completed` | Successful process, valid report, all findings within the bound snapshot, and unchanged source. |
| `failed` | Malformed report, out-of-scope findings, or changed source. |
| `unsupported` | Missing executable or no supported source selected. |
| `tool_error` | Version mismatch, nonzero step, or report inconsistent with executed version/query packs. |
| `timeout` | Deadline reached. |
| `incomplete_analysis` | Stream cap reached or successful exit without a report. |

An empty result is clean only for `completed` with an established snapshot and scope.

## Supported subset

Reports contain one local run with a declared driver, `tool.driver.rules`, bounded results, messages, and one physical location per result. `results` must be an array; absent or null results and `invocations` with `executionSuccessful: false` are rejected. Optional `tool.extensions`, `artifacts`, `invocations`, and extension `rules` must be arrays when present.

Rules may come from the driver or `tool.extensions[].rules`, including CodeQL's grouped query packs. IDs must be unique across tables. A result's `ruleIndex` or `rule.index` must address the referenced component's table and match `ruleId`; both indexes must agree when supplied, and `rule.id` must equal `ruleId`. `rule.toolComponent.index` selects an extension; otherwise the driver is used. Name/GUID-only component references are rejected. Index `-1` counts as absent.

Locations accept a safe relative URI, a valid artifact-table index, or both if their paths agree. Percent-decoded UTF-8 paths are stored and checked:

- Reject absolute/remote paths, traversal (including encoded or backslash-separated `..`), malformed escapes, controls, and raw `?`/`#`.
- Reject a colon in the first segment (drive/scheme); later colons are allowed. Thus `src/a%3Ab.rs` becomes `src/a:b.rs`.
- Accept absent `uriBaseId` or `%SRCROOT%` as workspace-relative. Other bases are rejected; `originalUriBaseIds` is not read.
- Require positive start line/column; omitted `startColumn` defaults to 1.

Findings preserve driver, rule ID, source level, message, path, line, and column. Source level remains separate from Octet gate severity. Result defaults and exclusions are:

| Kind | Treatment |
| --- | --- |
| Absent or `fail` | Import; absent level uses the rule's `defaultConfiguration.level`, then `warning`. |
| `pass`, `notApplicable`, `informational` | Skip; level must be absent or `none`. |
| `review`, `open`, unknown | Reject as undecided or unsupported. |

Malformed JSON, unsupported SARIF/driver/level values, missing regions, duplicate normalized findings, and over-limit input also fail.

`cargo-octet/tests/fixtures/evidence-rails/sarif-codeql-cli.json` and `sarif-codeql-cli-grouped.json` are trimmed genuine CodeQL 2.27.2 Rust reports from `codeql database analyze --format=sarif-latest`, without/with `--sarif-group-rules-by-pack`. Octet preserves their reported UTF-16 column numbers unchanged.

## Artifacts and privacy

The bundle retains exact raw report bytes, deterministic projection, receipt, summary, and provenance. Verification remeasures raw/projection BLAKE3 identities and their link.

Review messages and paths for sensitive content before importing. Intake does not redact them or contact a network service.

## Non-claims

Imported findings are external static observations. Executed evidence binds one pinned local scanner's report to one snapshot, ruleset, scope, exclusions, and unsupported-feature list. Neither establishes complete vulnerability detection, semantic equivalence, whole-program correctness, or release eligibility, nor transfers CodeQL pack, Semgrep, GitHub code scanning, or Semgrep Cloud authority.
