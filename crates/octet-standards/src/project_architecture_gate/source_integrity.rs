//! Pure anti-minification and non-gameable source-integrity evaluation over Rust source text.

use std::collections::BTreeMap;

use crate::project_architecture_gate::ArchitectureFindingSeverity;
use crate::project_architecture_gate::ProjectArchitectureFinding;
use crate::project_architecture_gate::new_finding;
use crate::project_architecture_gate::path_in_scope;
use crate::project_architecture_policy::SourceIntegrityPolicy;
use crate::source::SourceFile;

/// Violation code emitted when a non-comment, non-string, non-doc-attribute code line
/// exceeds `max_code_line_chars`.
pub const CODE_LINE_PACKING: &str = "E_OCTET_LINE_PACKING";
/// Violation code emitted when multiple item declarations (`fn`, `struct`, `enum`,
/// `trait`, `impl`, `mod`) are packed onto a single source line.
pub const CODE_MULTI_ITEM_LINE: &str = "E_OCTET_MULTI_ITEM_LINE";
/// Violation code emitted when observed real non-whitespace code bytes exceed
/// `max_non_ws_bytes`.
pub const CODE_NON_WS_BYTES_EXCEEDED: &str = "E_OCTET_NON_WS_BYTES_EXCEEDED";
/// Violation code emitted when unclaimed headroom below `max_non_ws_bytes` exceeds
/// `max_unclaimed_headroom_bytes` while `fail_on_unclaimed_headroom` is enabled.
pub const CODE_NON_WS_HEADROOM_UNCLAIMED: &str = "E_OCTET_NON_WS_HEADROOM_UNCLAIMED";

const CLAIM_SOURCE_INTEGRITY: &str = "source-integrity-anti-minification";
const SOURCE_INTEGRITY_SCOPE_ID_DOMAIN: &str = "octet.project-architecture-gate.source-integrity/v1";

/// Deterministic output of evaluating a [`SourceIntegrityPolicy`] over supplied Rust sources.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceIntegrityReport {
    /// Number of unique governed `.rs` files evaluated.
    pub files_checked: usize,
    /// Total real non-whitespace code bytes across top-level governed `.rs` files.
    pub observed_non_ws_bytes: usize,
    /// Observed real non-whitespace code bytes for each configured `scope_rules` entry.
    pub per_scope_non_ws_bytes: BTreeMap<String, usize>,
    /// Deterministically sorted and deduplicated architecture findings.
    pub findings: Vec<ProjectArchitectureFinding>,
}

/// Count real non-whitespace code bytes in a Rust source file.
///
/// Comments (`//`, `///`, `//!`, nested `/* ... */`) and `#[doc = ...]` / `#![doc = ...]`
/// attributes are excluded so documentation and `compile_fail` doctests never penalize
/// ceilings and comment stripping cannot hide code growth. All non-whitespace bytes of
/// executable code (including code string literals) are counted, making the metric
/// invariant under horizontal minification and whitespace compression.
#[must_use]
pub fn count_non_ws_code_bytes(source: &str) -> usize {
    scan_rust_source(source).non_ws_code_bytes
}

/// Evaluate a [`SourceIntegrityPolicy`] purely over supplied [`SourceFile`] entries.
#[must_use]
pub fn evaluate_source_integrity(
    policy: &SourceIntegrityPolicy,
    production_scopes: &[String],
    waiver_policy_blake3: &str,
    sources: &[SourceFile],
) -> SourceIntegrityReport {
    let mut normalized_sources = sources
        .iter()
        .filter_map(|file| {
            let normalized = normalize_path(&file.path);
            std::path::Path::new(&normalized)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
                .then_some((normalized, file))
        })
        .collect::<Vec<_>>();
    normalized_sources.sort_by(|left, right| left.0.cmp(&right.0));
    normalized_sources.dedup_by(|left, right| left.0 == right.0);

    let mut scan_cache: BTreeMap<String, ScannedFile> = BTreeMap::new();
    let mut findings = Vec::new();
    let mut checked_paths = std::collections::BTreeSet::new();

    let top_scopes = if policy.scopes.is_empty() {
        production_scopes
    } else {
        policy.scopes.as_slice()
    };
    let observed_non_ws_bytes = evaluate_rule_set(
        RuleEvaluationConfig {
            rule_label: None,
            scopes: top_scopes,
            max_code_line_chars: policy.max_code_line_chars,
            forbid_multi_item_lines: policy.forbid_multi_item_lines,
            max_non_ws_bytes: policy.max_non_ws_bytes,
            fail_on_unclaimed_headroom: policy.fail_on_unclaimed_headroom,
            max_unclaimed_headroom_bytes: policy.max_unclaimed_headroom_bytes,
            waiver_policy_blake3,
        },
        &normalized_sources,
        &mut scan_cache,
        &mut checked_paths,
        &mut findings,
    );

    let mut per_scope_non_ws_bytes = BTreeMap::new();
    for rule in &policy.scope_rules {
        let scope_slice = std::slice::from_ref(&rule.scope);
        let bytes = evaluate_rule_set(
            RuleEvaluationConfig {
                rule_label: Some(rule.id.as_str()),
                scopes: scope_slice,
                max_code_line_chars: rule.max_code_line_chars,
                forbid_multi_item_lines: rule.forbid_multi_item_lines,
                max_non_ws_bytes: rule.max_non_ws_bytes,
                fail_on_unclaimed_headroom: rule.fail_on_unclaimed_headroom,
                max_unclaimed_headroom_bytes: rule.max_unclaimed_headroom_bytes,
                waiver_policy_blake3,
            },
            &normalized_sources,
            &mut scan_cache,
            &mut checked_paths,
            &mut findings,
        );
        per_scope_non_ws_bytes.insert(rule.scope.clone(), bytes);
    }

    findings.sort();
    findings.dedup();

    SourceIntegrityReport {
        files_checked: checked_paths.len(),
        observed_non_ws_bytes,
        per_scope_non_ws_bytes,
        findings,
    }
}

#[derive(Clone, Copy)]
struct RuleEvaluationConfig<'a> {
    rule_label: Option<&'a str>,
    scopes: &'a [String],
    max_code_line_chars: Option<usize>,
    forbid_multi_item_lines: bool,
    max_non_ws_bytes: Option<usize>,
    fail_on_unclaimed_headroom: bool,
    max_unclaimed_headroom_bytes: usize,
    waiver_policy_blake3: &'a str,
}

fn evaluate_rule_set(
    config: RuleEvaluationConfig<'_>,
    normalized_sources: &[(String, &SourceFile)],
    scan_cache: &mut BTreeMap<String, ScannedFile>,
    checked_paths: &mut std::collections::BTreeSet<String>,
    findings: &mut Vec<ProjectArchitectureFinding>,
) -> usize {
    let mut total_non_ws_bytes: usize = 0;
    let mut scope_digests: Vec<(&str, String)> = Vec::new();
    let label_prefix = config
        .rule_label
        .map_or_else(String::new, |id| format!("source-integrity rule `{id}`: "));

    for (normalized_path, file) in normalized_sources {
        if !config.scopes.iter().any(|scope| path_in_scope(normalized_path, scope)) {
            continue;
        }
        checked_paths.insert(normalized_path.clone());
        let scanned = scan_cache.entry(normalized_path.clone()).or_insert_with(|| {
            let mut result = scan_rust_source(&file.text);
            result.file_blake3 = blake3::hash(file.text.as_bytes()).to_hex().to_string();
            result
        });
        total_non_ws_bytes = total_non_ws_bytes.saturating_add(scanned.non_ws_code_bytes);
        scope_digests.push((normalized_path.as_str(), scanned.file_blake3.clone()));
        evaluate_file_lines(config, &label_prefix, normalized_path, scanned, findings);
    }

    evaluate_non_ws_ceiling(config, &label_prefix, total_non_ws_bytes, &scope_digests, findings);
    total_non_ws_bytes
}

fn evaluate_file_lines(
    config: RuleEvaluationConfig<'_>,
    label_prefix: &str,
    normalized_path: &str,
    scanned: &ScannedFile,
    findings: &mut Vec<ProjectArchitectureFinding>,
) {
    if let Some(max_chars) = config.max_code_line_chars {
        for line in &scanned.lines {
            if line.code_chars > max_chars {
                findings.push(new_finding(
                    CODE_LINE_PACKING,
                    ArchitectureFindingSeverity::Policy,
                    CLAIM_SOURCE_INTEGRITY,
                    None,
                    None,
                    None,
                    Some(normalized_path.to_owned()),
                    &scanned.file_blake3,
                    &format!(
                        "{label_prefix}{normalized_path}:{}: code line has {} chars exceeding max_code_line_chars {max_chars}",
                        line.line_number, line.code_chars
                    ),
                ));
            }
        }
    }

    if config.forbid_multi_item_lines {
        for line in &scanned.lines {
            if line.item_declarations > 1 {
                findings.push(new_finding(
                    CODE_MULTI_ITEM_LINE,
                    ArchitectureFindingSeverity::Policy,
                    CLAIM_SOURCE_INTEGRITY,
                    None,
                    None,
                    None,
                    Some(normalized_path.to_owned()),
                    &scanned.file_blake3,
                    &format!(
                        "{label_prefix}{normalized_path}:{}: line packs {} item declarations onto one source line",
                        line.line_number, line.item_declarations
                    ),
                ));
            }
        }
    }
}

fn evaluate_non_ws_ceiling(
    config: RuleEvaluationConfig<'_>,
    label_prefix: &str,
    total_non_ws_bytes: usize,
    scope_digests: &[(&str, String)],
    findings: &mut Vec<ProjectArchitectureFinding>,
) {
    let Some(ceiling) = config.max_non_ws_bytes else {
        return;
    };
    let aggregate_blake3 = if scope_digests.is_empty() {
        config.waiver_policy_blake3.to_owned()
    } else {
        octet_architecture_ir::canonical_identity(SOURCE_INTEGRITY_SCOPE_ID_DOMAIN, &scope_digests)
            .expect("source integrity scope digest fields must serialize")
    };
    let scope_path = config.scopes.first().cloned();
    if total_non_ws_bytes > ceiling {
        let excess = total_non_ws_bytes.saturating_sub(ceiling);
        findings.push(new_finding(
            CODE_NON_WS_BYTES_EXCEEDED,
            ArchitectureFindingSeverity::Policy,
            CLAIM_SOURCE_INTEGRITY,
            None,
            None,
            None,
            scope_path,
            &aggregate_blake3,
            &format!(
                "{label_prefix}observed {total_non_ws_bytes} non-whitespace code byte(s) exceeding max_non_ws_bytes ceiling {ceiling} by {excess} byte(s)"
            ),
        ));
    } else if config.fail_on_unclaimed_headroom {
        let headroom = ceiling.saturating_sub(total_non_ws_bytes);
        if headroom > config.max_unclaimed_headroom_bytes {
            findings.push(new_finding(
                CODE_NON_WS_HEADROOM_UNCLAIMED,
                ArchitectureFindingSeverity::Policy,
                CLAIM_SOURCE_INTEGRITY,
                None,
                None,
                None,
                scope_path,
                &aggregate_blake3,
                &format!(
                    "{label_prefix}observed {total_non_ws_bytes} non-whitespace code byte(s) below ceiling {ceiling} (unclaimed headroom {headroom} > allowed {}); tighten max_non_ws_bytes to {total_non_ws_bytes}",
                    config.max_unclaimed_headroom_bytes
                ),
            ));
        }
    }
}

fn normalize_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    normalized.strip_prefix("./").unwrap_or(&normalized).to_owned()
}

struct ScannedLine {
    line_number: usize,
    code_chars: usize,
    item_declarations: usize,
}

struct ScannedFile {
    file_blake3: String,
    non_ws_code_bytes: usize,
    lines: Vec<ScannedLine>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScanState {
    Code,
    LineComment,
    BlockComment { depth: usize },
    String { escaped: bool },
    RawString { hashes: usize },
    DocAttr { bracket_depth: usize, inner: DocAttrInner },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DocAttrInner {
    Normal,
    LineComment,
    BlockComment { depth: usize },
    String { escaped: bool },
    RawString { hashes: usize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum LineToken<'a> {
    Ident(&'a str),
    DoubleColon,
    Arrow,
    Punct(char),
    Other,
}

struct Scanner<'a> {
    source: &'a str,
    bytes: &'a [u8],
    index: usize,
    state: ScanState,
    prev_was_ident_char: bool,
    line_number: usize,
    effective_code_line: String,
    line_tokens: Vec<LineToken<'a>>,
    non_ws_code_bytes: usize,
    lines: Vec<ScannedLine>,
}

fn scan_rust_source(source: &str) -> ScannedFile {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        index: 0,
        state: ScanState::Code,
        prev_was_ident_char: false,
        line_number: 1,
        effective_code_line: String::new(),
        line_tokens: Vec::new(),
        non_ws_code_bytes: 0,
        lines: Vec::new(),
    };
    scanner.run();
    ScannedFile {
        file_blake3: String::new(),
        non_ws_code_bytes: scanner.non_ws_code_bytes,
        lines: scanner.lines,
    }
}

impl Scanner<'_> {
    fn run(&mut self) {
        while self.index < self.bytes.len() {
            match self.state {
                ScanState::Code => self.step_code(),
                ScanState::LineComment => self.step_line_comment(),
                ScanState::BlockComment { depth } => self.step_block_comment(depth),
                ScanState::String { escaped } => self.step_string(escaped),
                ScanState::RawString { hashes } => self.step_raw_string(hashes),
                ScanState::DocAttr { bracket_depth, inner } => self.step_doc_attr(bracket_depth, inner),
            }
        }
        if !self.effective_code_line.is_empty() || !self.line_tokens.is_empty() {
            self.flush_line();
        }
    }

    fn flush_line(&mut self) {
        let code_chars = self.effective_code_line.trim_end().chars().count();
        let item_declarations = count_item_declarations(&self.line_tokens);
        if code_chars > 0 || item_declarations > 0 {
            self.lines.push(ScannedLine {
                line_number: self.line_number,
                code_chars,
                item_declarations,
            });
        }
        self.effective_code_line.clear();
        self.line_tokens.clear();
        self.prev_was_ident_char = false;
        self.line_number = self.line_number.saturating_add(1);
    }

    fn next_char(&self) -> Option<char> {
        self.source[self.index..].chars().next()
    }

    fn step_code(&mut self) {
        let rest = &self.source[self.index..];
        let byte = self.bytes[self.index];
        if byte == b'\n' {
            self.index += 1;
            self.flush_line();
            return;
        }
        if byte == b'\r' {
            self.index += 1;
            return;
        }
        if rest.starts_with("//") {
            self.index += 2;
            self.state = ScanState::LineComment;
            self.prev_was_ident_char = false;
            return;
        }
        if rest.starts_with("/*") {
            self.index += 2;
            self.state = ScanState::BlockComment { depth: 1 };
            self.prev_was_ident_char = false;
            return;
        }
        if byte == b'#'
            && let Some(skip) = match_doc_attr_start(rest)
        {
            self.index += skip;
            self.state = ScanState::DocAttr {
                bracket_depth: 1,
                inner: DocAttrInner::Normal,
            };
            self.prev_was_ident_char = false;
            return;
        }
        if !self.prev_was_ident_char
            && let Some((prefix_len, hashes)) = match_raw_string_start(self.bytes, self.index)
        {
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(prefix_len);
            self.line_tokens.push(LineToken::Other);
            self.index += prefix_len;
            self.state = ScanState::RawString { hashes };
            self.prev_was_ident_char = false;
            return;
        }
        if !self.prev_was_ident_char && (rest.starts_with("b\"") || rest.starts_with("c\"")) {
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(2);
            self.line_tokens.push(LineToken::Other);
            self.index += 2;
            self.state = ScanState::String { escaped: false };
            self.prev_was_ident_char = false;
            return;
        }
        if byte == b'"' {
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(1);
            self.line_tokens.push(LineToken::Other);
            self.index += 1;
            self.state = ScanState::String { escaped: false };
            self.prev_was_ident_char = false;
            return;
        }
        if let Some(char_lit_len) = match_char_literal(rest, !self.prev_was_ident_char) {
            let lit = &rest[..char_lit_len];
            self.effective_code_line.push_str(lit);
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(non_ws_bytes_in_slice(lit));
            self.line_tokens.push(LineToken::Other);
            self.index += char_lit_len;
            self.prev_was_ident_char = false;
            return;
        }
        if !self.prev_was_ident_char
            && let Some(raw_ident_len) = match_raw_ident(rest)
        {
            let ident = &rest[..raw_ident_len];
            self.effective_code_line.push_str(ident);
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(raw_ident_len);
            self.line_tokens.push(LineToken::Ident(ident));
            self.index += raw_ident_len;
            self.prev_was_ident_char = true;
            return;
        }
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let end = scan_ascii_ident_end(self.bytes, self.index);
            let ident = &self.source[self.index..end];
            self.effective_code_line.push_str(ident);
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(ident.len());
            self.line_tokens.push(LineToken::Ident(ident));
            self.index = end;
            self.prev_was_ident_char = true;
            return;
        }
        if byte.is_ascii_digit() {
            let end = scan_ascii_ident_end(self.bytes, self.index);
            let literal = &self.source[self.index..end];
            self.effective_code_line.push_str(literal);
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(literal.len());
            self.line_tokens.push(LineToken::Other);
            self.index = end;
            self.prev_was_ident_char = false;
            return;
        }
        if rest.starts_with("::") {
            self.effective_code_line.push_str("::");
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(2);
            self.line_tokens.push(LineToken::DoubleColon);
            self.index += 2;
            self.prev_was_ident_char = false;
            return;
        }
        if rest.starts_with("->") {
            self.effective_code_line.push_str("->");
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(2);
            self.line_tokens.push(LineToken::Arrow);
            self.index += 2;
            self.prev_was_ident_char = false;
            return;
        }
        let Some(ch) = self.next_char() else {
            self.index = self.bytes.len();
            return;
        };
        self.effective_code_line.push(ch);
        if !ch.is_whitespace() {
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(ch.len_utf8());
            self.line_tokens.push(LineToken::Punct(ch));
        }
        self.prev_was_ident_char = false;
        self.index += ch.len_utf8();
    }

    fn step_line_comment(&mut self) {
        if self.bytes[self.index] == b'\n' {
            self.index += 1;
            self.state = ScanState::Code;
            self.flush_line();
            return;
        }
        if let Some(ch) = self.next_char() {
            self.index += ch.len_utf8();
        } else {
            self.index = self.bytes.len();
        }
    }

    fn step_block_comment(&mut self, depth: usize) {
        let rest = &self.source[self.index..];
        if self.bytes[self.index] == b'\n' {
            self.index += 1;
            self.flush_line();
            return;
        }
        if rest.starts_with("/*") {
            self.index += 2;
            self.state = ScanState::BlockComment {
                depth: depth.saturating_add(1),
            };
            return;
        }
        if rest.starts_with("*/") {
            self.index += 2;
            let next_depth = depth.saturating_sub(1);
            self.state = if next_depth == 0 {
                ScanState::Code
            } else {
                ScanState::BlockComment { depth: next_depth }
            };
            return;
        }
        if let Some(ch) = self.next_char() {
            self.index += ch.len_utf8();
        } else {
            self.index = self.bytes.len();
        }
    }

    fn step_string(&mut self, escaped: bool) {
        let byte = self.bytes[self.index];
        if byte == b'\n' {
            self.index += 1;
            self.state = ScanState::String { escaped: false };
            self.flush_line();
            return;
        }
        let Some(ch) = self.next_char() else {
            self.index = self.bytes.len();
            return;
        };
        if !ch.is_whitespace() {
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(ch.len_utf8());
        }
        self.index += ch.len_utf8();
        if escaped {
            self.state = ScanState::String { escaped: false };
        } else if ch == '\\' {
            self.state = ScanState::String { escaped: true };
        } else if ch == '"' {
            self.state = ScanState::Code;
        }
    }

    fn step_raw_string(&mut self, hashes: usize) {
        let byte = self.bytes[self.index];
        if byte == b'\n' {
            self.index += 1;
            self.flush_line();
            return;
        }
        if byte == b'"' && has_n_hashes(self.bytes, self.index + 1, hashes) {
            let close_len = 1 + hashes;
            self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(close_len);
            self.index += close_len;
            self.state = ScanState::Code;
            return;
        }
        if let Some(ch) = self.next_char() {
            if !ch.is_whitespace() {
                self.non_ws_code_bytes = self.non_ws_code_bytes.saturating_add(ch.len_utf8());
            }
            self.index += ch.len_utf8();
        } else {
            self.index = self.bytes.len();
        }
    }

    fn step_doc_attr(&mut self, bracket_depth: usize, inner: DocAttrInner) {
        let rest = &self.source[self.index..];
        let byte = self.bytes[self.index];
        if byte == b'\n' {
            self.index += 1;
            let next_inner = match inner {
                DocAttrInner::LineComment => DocAttrInner::Normal,
                DocAttrInner::String { .. } => DocAttrInner::String { escaped: false },
                other => other,
            };
            self.state = ScanState::DocAttr {
                bracket_depth,
                inner: next_inner,
            };
            self.flush_line();
            return;
        }
        match inner {
            DocAttrInner::Normal => {
                if rest.starts_with("//") {
                    self.index += 2;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::LineComment,
                    };
                } else if rest.starts_with("/*") {
                    self.index += 2;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::BlockComment { depth: 1 },
                    };
                } else if let Some((prefix_len, hashes)) = match_raw_string_start(self.bytes, self.index) {
                    self.index += prefix_len;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::RawString { hashes },
                    };
                } else if rest.starts_with("b\"") || rest.starts_with("c\"") {
                    self.index += 2;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::String { escaped: false },
                    };
                } else if byte == b'"' {
                    self.index += 1;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::String { escaped: false },
                    };
                } else if let Some(char_lit_len) = match_char_literal(rest, true) {
                    self.index += char_lit_len;
                } else if byte == b'[' {
                    self.index += 1;
                    self.state = ScanState::DocAttr {
                        bracket_depth: bracket_depth.saturating_add(1),
                        inner: DocAttrInner::Normal,
                    };
                } else if byte == b']' {
                    self.index += 1;
                    let next_depth = bracket_depth.saturating_sub(1);
                    self.state = if next_depth == 0 {
                        ScanState::Code
                    } else {
                        ScanState::DocAttr {
                            bracket_depth: next_depth,
                            inner: DocAttrInner::Normal,
                        }
                    };
                } else if let Some(ch) = self.next_char() {
                    self.index += ch.len_utf8();
                } else {
                    self.index = self.bytes.len();
                }
            }
            DocAttrInner::LineComment => {
                if let Some(ch) = self.next_char() {
                    self.index += ch.len_utf8();
                } else {
                    self.index = self.bytes.len();
                }
            }
            DocAttrInner::BlockComment { depth } => {
                if rest.starts_with("/*") {
                    self.index += 2;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::BlockComment {
                            depth: depth.saturating_add(1),
                        },
                    };
                } else if rest.starts_with("*/") {
                    self.index += 2;
                    let next_depth = depth.saturating_sub(1);
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: if next_depth == 0 {
                            DocAttrInner::Normal
                        } else {
                            DocAttrInner::BlockComment { depth: next_depth }
                        },
                    };
                } else if let Some(ch) = self.next_char() {
                    self.index += ch.len_utf8();
                } else {
                    self.index = self.bytes.len();
                }
            }
            DocAttrInner::String { escaped } => {
                let Some(ch) = self.next_char() else {
                    self.index = self.bytes.len();
                    return;
                };
                self.index += ch.len_utf8();
                let next_inner = if escaped {
                    DocAttrInner::String { escaped: false }
                } else if ch == '\\' {
                    DocAttrInner::String { escaped: true }
                } else if ch == '"' {
                    DocAttrInner::Normal
                } else {
                    DocAttrInner::String { escaped: false }
                };
                self.state = ScanState::DocAttr {
                    bracket_depth,
                    inner: next_inner,
                };
            }
            DocAttrInner::RawString { hashes } => {
                if byte == b'"' && has_n_hashes(self.bytes, self.index + 1, hashes) {
                    self.index += 1 + hashes;
                    self.state = ScanState::DocAttr {
                        bracket_depth,
                        inner: DocAttrInner::Normal,
                    };
                } else if let Some(ch) = self.next_char() {
                    self.index += ch.len_utf8();
                } else {
                    self.index = self.bytes.len();
                }
            }
        }
    }
}

fn non_ws_bytes_in_slice(slice: &str) -> usize {
    slice.chars().filter(|ch| !ch.is_whitespace()).map(char::len_utf8).sum()
}

fn scan_ascii_ident_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    end
}

fn match_raw_ident(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'r' || bytes[1] != b'#' {
        return None;
    }
    if !(bytes[2].is_ascii_alphabetic() || bytes[2] == b'_') {
        return None;
    }
    Some(scan_ascii_ident_end(bytes, 2))
}

fn match_raw_string_start(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let prefix_len = if bytes.get(start..start + 2).is_some_and(|pair| pair == b"br" || pair == b"cr") {
        2
    } else if bytes.get(start) == Some(&b'r') {
        1
    } else {
        return None;
    };
    let mut pos = start + prefix_len;
    let mut hashes = 0;
    while bytes.get(pos) == Some(&b'#') {
        hashes += 1;
        pos += 1;
    }
    if bytes.get(pos) == Some(&b'"') {
        Some((prefix_len + hashes + 1, hashes))
    } else {
        None
    }
}

fn has_n_hashes(bytes: &[u8], start: usize, hashes: usize) -> bool {
    bytes
        .get(start..start.saturating_add(hashes))
        .is_some_and(|slice| slice.iter().all(|byte| *byte == b'#'))
}

fn match_char_literal(rest: &str, allow_byte_prefix: bool) -> Option<usize> {
    let (prefix_len, after_prefix) = if allow_byte_prefix && rest.starts_with("b'") {
        (1, &rest[1..])
    } else if rest.starts_with('\'') {
        (0, rest)
    } else {
        return None;
    };
    let inner = after_prefix.strip_prefix('\'')?;
    if let Some(after_slash) = inner.strip_prefix('\\') {
        let mut iter = after_slash.char_indices();
        let (_, first_escaped) = iter.next()?;
        if first_escaped == '\n' || first_escaped == '\r' {
            return None;
        }
        for (offset, ch) in iter {
            if ch == '\'' {
                return Some(prefix_len + 1 + 1 + offset + 1);
            }
            if ch == '\n' || ch == '\r' || offset > 12 {
                return None;
            }
        }
        return None;
    }
    let mut chars = inner.chars();
    let ch = chars.next()?;
    if ch == '\'' || ch == '\n' || ch == '\r' {
        return None;
    }
    if chars.next() == Some('\'') {
        Some(prefix_len + 1 + ch.len_utf8() + 1)
    } else {
        None
    }
}

fn match_doc_attr_start(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.first() != Some(&b'#') {
        return None;
    }
    let mut pos = 1;
    pos = skip_horizontal_ws(bytes, pos);
    if bytes.get(pos) == Some(&b'!') {
        pos += 1;
        pos = skip_horizontal_ws(bytes, pos);
    }
    if bytes.get(pos) != Some(&b'[') {
        return None;
    }
    let after_open = pos + 1;
    let mut check = skip_horizontal_ws(bytes, after_open);
    if bytes.get(check..check + 3).is_none_or(|slice| slice != b"doc") {
        return None;
    }
    check += 3;
    if bytes.get(check).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_') {
        return None;
    }
    check = skip_horizontal_ws(bytes, check);
    if bytes.get(check) == Some(&b'=') {
        Some(after_open)
    } else {
        None
    }
}

fn skip_horizontal_ws(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(|b| *b == b' ' || *b == b'\t') {
        pos += 1;
    }
    pos
}

fn count_item_declarations(tokens: &[LineToken<'_>]) -> usize {
    (0..tokens.len()).filter(|&idx| is_item_declaration_at(tokens, idx)).count()
}

fn is_item_declaration_at(tokens: &[LineToken<'_>], idx: usize) -> bool {
    let LineToken::Ident(keyword) = tokens[idx] else {
        return false;
    };
    if !matches!(keyword, "fn" | "struct" | "enum" | "trait" | "impl" | "mod") {
        return false;
    }

    if keyword == "impl" {
        if matches!(
            tokens.get(idx + 1),
            None | Some(LineToken::Punct(';' | ')' | ','))
        ) {
            return false;
        }
    } else if !matches!(tokens.get(idx + 1), Some(LineToken::Ident(_))) {
        return false;
    }

    let mut cursor = idx;
    while cursor > 0 {
        match &tokens[cursor - 1] {
            LineToken::Ident(prefix) if is_valid_item_prefix(keyword, prefix) => {
                cursor -= 1;
            }
            LineToken::Other
                if keyword == "fn"
                    && cursor >= 2
                    && tokens[cursor - 2] == LineToken::Ident("extern") =>
            {
                cursor -= 2;
            }
            LineToken::Punct(')') if keyword != "impl" => {
                let Some(pub_idx) = match_pub_visibility_before(tokens, cursor - 1) else {
                    break;
                };
                cursor = pub_idx;
            }
            _ => break,
        }
    }

    cursor == 0 || matches!(tokens[cursor - 1], LineToken::Punct(';' | '{' | '}' | ']'))
}

fn is_valid_item_prefix(keyword: &str, prefix: &str) -> bool {
    match keyword {
        "fn" => matches!(prefix, "pub" | "default" | "const" | "async" | "unsafe" | "extern"),
        "impl" => matches!(prefix, "unsafe" | "default" | "const"),
        "trait" => matches!(prefix, "pub" | "unsafe" | "auto" | "default"),
        "struct" | "enum" | "mod" => prefix == "pub",
        _ => false,
    }
}

fn match_pub_visibility_before(tokens: &[LineToken<'_>], close_paren_idx: usize) -> Option<usize> {
    let mut depth: usize = 0;
    let mut pos = close_paren_idx;
    loop {
        match tokens[pos] {
            LineToken::Punct(')') => depth = depth.saturating_add(1),
            LineToken::Punct('(') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (pos > 0 && tokens[pos - 1] == LineToken::Ident("pub")).then_some(pos - 1);
                }
            }
            _ => {}
        }
        if pos == 0 {
            return None;
        }
        pos -= 1;
    }
}
