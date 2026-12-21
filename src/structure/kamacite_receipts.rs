//! Pure loader and registry for `kamacite.domain-types-codegen.v1` receipts.
//!
//! Kamacite generates validated Rust domain newtypes (for example `Blake3Hex`,
//! `B3Digest`, `StableId`, `StoreId`) from Nickel contracts and emits a
//! `kamacite.domain-types-codegen.v1` JSON receipt. This module parses those
//! receipts fail-closed and indexes them by both canonical `snake_case` field
//! name (for `raw_domain_value`) and Rust type name (for
//! `newtype_invariant_bypass`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use octet_lint_metadata::nominal_domain::RawRepresentation;
use serde_json::Map;
use serde_json::Value;

pub const KAMACITE_DOMAIN_TYPES_SCHEMA_V1: &str = "kamacite.domain-types-codegen.v1";
pub const OCTET_KAMACITE_RECEIPT_ENV: &str = "OCTET_KAMACITE_RECEIPT";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KamaciteDomainContract {
    pub field_name: String,
    pub type_name: String,
    pub pattern: Option<String>,
    pub source_path: Option<String>,
    pub raw_representation: RawRepresentation,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct KamaciteDomainRegistry {
    by_field_name: BTreeMap<String, KamaciteDomainContract>,
    by_type_name: BTreeMap<String, KamaciteDomainContract>,
}

impl KamaciteDomainRegistry {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_type_name.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_type_name.len()
    }

    pub fn register(&mut self, contract: KamaciteDomainContract) {
        if contract.type_name.is_empty() || contract.field_name.is_empty() {
            return;
        }
        self.by_field_name.insert(contract.field_name.clone(), contract.clone());
        self.by_type_name.insert(contract.type_name.clone(), contract);
    }

    /// Parses one `kamacite.domain-types-codegen.v1` JSON receipt and registers
    /// all of its contracts atomically.
    ///
    /// Fails closed on malformed JSON, `passed: false`, unknown schema version,
    /// or malformed contract entries without mutating `self`.
    pub fn extend_from_json(&mut self, text: &str) -> Result<usize, String> {
        let contracts = parse_kamacite_receipt_json(text)?;
        let count = contracts.len();
        for contract in contracts {
            self.register(contract);
        }
        Ok(count)
    }

    /// Loads zero or more receipt files from disk in deterministic order.
    ///
    /// Any unreadable or invalid receipt is rejected fail-closed and reported
    /// in the returned error list without panicking.
    #[must_use]
    pub fn load_from_paths(paths: &[PathBuf]) -> (Self, Vec<String>) {
        let mut registry = Self::default();
        let mut errors = Vec::new();
        for path in paths {
            let text = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(error) => {
                    errors.push(format!("cannot read Kamacite receipt `{}`: {error}", path.display()));
                    continue;
                }
            };
            if let Err(error) = registry.extend_from_json(&text) {
                errors.push(format!("rejected Kamacite receipt `{}`: {error}", path.display()));
            }
        }
        (registry, errors)
    }

    #[must_use]
    pub fn contract_for_field(&self, field_name: &str) -> Option<&KamaciteDomainContract> {
        self.by_field_name.get(field_name)
    }

    #[must_use]
    pub fn contract_for_type(&self, type_name: &str) -> Option<&KamaciteDomainContract> {
        let leaf = leaf_segment(type_name);
        self.by_type_name.get(leaf)
    }

    #[must_use]
    pub fn match_symbols<'a>(
        &self,
        symbols: &'a [String],
        representation: RawRepresentation,
    ) -> Option<(&'a str, &KamaciteDomainContract)> {
        for symbol in symbols {
            let leaf = leaf_segment(symbol);
            if let Some(contract) = self.by_field_name.get(leaf)
                && contract.raw_representation == representation
            {
                return Some((symbol.as_str(), contract));
            }
        }
        None
    }

    pub fn type_names(&self) -> impl Iterator<Item = &str> {
        self.by_type_name.keys().map(String::as_str)
    }

    pub fn field_names(&self) -> impl Iterator<Item = &str> {
        self.by_field_name.keys().map(String::as_str)
    }
}

fn leaf_segment(path: &str) -> &str {
    path.trim().rsplit("::").next().unwrap_or("").trim()
}

/// Derives the canonical `snake_case` domain field/parameter name from a
/// Kamacite PascalCase Rust type name.
///
/// Examples:
/// - `Blake3Hex` -> `blake3_hex`
/// - `B3Digest` -> `b3_digest`
/// - `StableId` -> `stable_id`
/// - `ChangeSlug` -> `change_slug`
/// - `RepoSlug` -> `repo_slug`
/// - `StoreId` -> `store_id`
/// - `HTTPUrl` -> `http_url`
#[must_use]
pub fn derive_snake_case_field_name(type_name: &str) -> String {
    let leaf = leaf_segment(type_name);
    let chars = leaf.chars().collect::<Vec<_>>();
    let mut out = String::with_capacity(chars.len() + 4);

    for (index, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        if ch.is_ascii_uppercase() {
            let prev = index.checked_sub(1).and_then(|i| chars.get(i).copied());
            let next = chars.get(index + 1).copied();
            let needs_separator = !out.is_empty()
                && !out.ends_with('_')
                && prev.is_some_and(|p| {
                    p.is_ascii_lowercase()
                        || p.is_ascii_digit()
                        || (p.is_ascii_uppercase() && next.is_some_and(|n| n.is_ascii_lowercase()))
                });
            if needs_separator {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch.to_ascii_lowercase());
        }
    }

    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn first_non_empty_str<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn parse_raw_representation(inner_type: Option<&str>) -> RawRepresentation {
    match inner_type.map(str::trim) {
        Some("u64") => RawRepresentation::U64,
        Some("usize") => RawRepresentation::Usize,
        Some("PathBuf" | "std::path::PathBuf" | "Path" | "std::path::Path" | "path") => RawRepresentation::Path,
        _ => RawRepresentation::String,
    }
}

/// Parses a `kamacite.domain-types-codegen.v1` receipt JSON string.
///
/// Supports both wrapped CLI output (`{ "passed": true, "receipt": { ... } }`)
/// and direct receipt objects (`{ "schema_version": ..., "contracts": [...] }`).
pub fn parse_kamacite_receipt_json(text: &str) -> Result<Vec<KamaciteDomainContract>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("malformed JSON: {error}"))?;
    let Some(root_obj) = root.as_object() else {
        return Err("receipt root must be a JSON object".to_owned());
    };

    if root_obj.get("passed").and_then(Value::as_bool) == Some(false) {
        return Err("receipt reports `passed: false`".to_owned());
    }

    let receipt_obj = match root_obj.get("receipt") {
        Some(Value::Object(inner)) => inner,
        Some(_) => return Err("wrapped `receipt` field must be a JSON object".to_owned()),
        None => root_obj,
    };

    if receipt_obj.get("passed").and_then(Value::as_bool) == Some(false) {
        return Err("receipt reports `passed: false`".to_owned());
    }

    let Some(schema_version) = first_non_empty_str(receipt_obj, &["schema_version", "schema"]) else {
        return Err(format!("missing `schema_version` (expected `{KAMACITE_DOMAIN_TYPES_SCHEMA_V1}`)"));
    };
    if schema_version != KAMACITE_DOMAIN_TYPES_SCHEMA_V1 {
        return Err(format!(
            "unsupported schema_version `{schema_version}` (expected `{KAMACITE_DOMAIN_TYPES_SCHEMA_V1}`)"
        ));
    }

    let Some(entries) = ["contracts", "newtypes", "types", "domain_types", "generated_types"]
        .iter()
        .find_map(|key| receipt_obj.get(*key).and_then(Value::as_array))
    else {
        return Err("receipt missing `contracts` array".to_owned());
    };

    let mut contracts = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let Some(entry_obj) = entry.as_object() else {
            return Err(format!("contract entry #{index} must be a JSON object"));
        };
        let Some(raw_type_name) = first_non_empty_str(entry_obj, &["type_name", "name", "rust_type"]) else {
            return Err(format!("contract entry #{index} missing non-empty `type_name`"));
        };
        let type_name = leaf_segment(raw_type_name).to_owned();
        if type_name.is_empty() {
            return Err(format!("contract entry #{index} resolved to empty `type_name`"));
        }
        let field_name = first_non_empty_str(entry_obj, &["field_name"])
            .map(str::to_owned)
            .unwrap_or_else(|| derive_snake_case_field_name(&type_name));
        if field_name.is_empty() {
            return Err(format!("contract entry #{index} (`{type_name}`) derived empty `field_name`"));
        }
        let pattern = first_non_empty_str(entry_obj, &["pattern", "validator", "contract", "predicate", "invariant"])
            .map(str::to_owned);
        let source_path = first_non_empty_str(entry_obj, &["source_path", "generated_path", "file"]).map(str::to_owned);
        let raw_representation =
            parse_raw_representation(first_non_empty_str(entry_obj, &["inner_type", "underlying_type", "repr"]));

        contracts.push(KamaciteDomainContract {
            field_name,
            type_name,
            pattern,
            source_path,
            raw_representation,
        });
    }

    contracts.sort_by(|left, right| (&left.type_name, &left.field_name).cmp(&(&right.type_name, &right.field_name)));
    Ok(contracts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_canonical_snake_case_field_names() {
        let cases = [
            ("Blake3Hex", "blake3_hex"),
            ("B3Digest", "b3_digest"),
            ("StableId", "stable_id"),
            ("ChangeSlug", "change_slug"),
            ("RepoSlug", "repo_slug"),
            ("StoreId", "store_id"),
            ("OptionalBlake3Hex", "optional_blake3_hex"),
            ("HTTPUrl", "http_url"),
            ("crate::domain::Blake3Hex", "blake3_hex"),
        ];
        for (input, expected) in cases {
            assert_eq!(derive_snake_case_field_name(input), expected, "for `{input}`");
        }
    }

    #[test]
    fn parses_wrapped_kamacite_cli_receipt() {
        let raw = r#"{
            "passed": true,
            "receipt": {
                "schema_version": "kamacite.domain-types-codegen.v1",
                "contracts": [
                    {
                        "type_name": "Blake3Hex",
                        "binding_name": "Blake3Hex",
                        "source_path": "contracts.ncl",
                        "pattern": "^[0-9a-f]{64}$"
                    },
                    {
                        "type_name": "B3Digest",
                        "pattern": "^b3:[0-9a-f]{64}$"
                    }
                ]
            }
        }"#;

        let mut registry = KamaciteDomainRegistry::default();
        let loaded = registry.extend_from_json(raw).expect("wrapped receipt parses");
        assert_eq!(loaded, 2);
        assert_eq!(registry.len(), 2);

        let blake3 = registry.contract_for_field("blake3_hex").expect("blake3_hex registered");
        assert_eq!(blake3.type_name, "Blake3Hex");
        assert_eq!(blake3.pattern.as_deref(), Some("^[0-9a-f]{64}$"));
        assert_eq!(blake3.raw_representation, RawRepresentation::String);

        let digest = registry.contract_for_type("B3Digest").expect("B3Digest registered");
        assert_eq!(digest.field_name, "b3_digest");
        assert_eq!(digest.pattern.as_deref(), Some("^b3:[0-9a-f]{64}$"));
    }

    #[test]
    fn parses_bare_kamacite_receipt_and_newtypes_alias() {
        let raw = r#"{
            "schema_version": "kamacite.domain-types-codegen.v1",
            "newtypes": [
                {
                    "name": "StableId",
                    "inner_type": "String",
                    "validator": "^[a-z0-9-]+$"
                },
                {
                    "name": "StoreId",
                    "inner_type": "u64"
                }
            ]
        }"#;

        let contracts = parse_kamacite_receipt_json(raw).expect("bare receipt parses");
        assert_eq!(contracts.len(), 2);
        assert_eq!(contracts[0].type_name, "StableId");
        assert_eq!(contracts[0].field_name, "stable_id");
        assert_eq!(contracts[0].raw_representation, RawRepresentation::String);
        assert_eq!(contracts[1].type_name, "StoreId");
        assert_eq!(contracts[1].field_name, "store_id");
        assert_eq!(contracts[1].raw_representation, RawRepresentation::U64);
    }

    #[test]
    fn fails_closed_on_passed_false_and_malformed_json() {
        let failed = r#"{
            "passed": false,
            "receipt": {
                "schema_version": "kamacite.domain-types-codegen.v1",
                "contracts": [{ "type_name": "Blake3Hex", "pattern": "^[0-9a-f]{64}$" }]
            }
        }"#;
        let mut registry = KamaciteDomainRegistry::default();
        let err = registry.extend_from_json(failed).expect_err("passed=false must fail closed");
        assert!(err.contains("passed: false"), "unexpected error: {err}");
        assert!(registry.is_empty());

        let malformed = "{ not valid json";
        assert!(registry.extend_from_json(malformed).is_err());
        assert!(registry.is_empty());

        let wrong_schema = r#"{
            "schema_version": "kamacite.other.v99",
            "contracts": []
        }"#;
        assert!(registry.extend_from_json(wrong_schema).is_err());
        assert!(registry.is_empty());
    }

    #[test]
    fn match_symbols_respects_raw_representation_and_qualified_names() {
        let raw = r#"{
            "schema_version": "kamacite.domain-types-codegen.v1",
            "contracts": [
                { "type_name": "ChangeSlug", "pattern": "^[a-z0-9-]+$" }
            ]
        }"#;
        let mut registry = KamaciteDomainRegistry::default();
        registry.extend_from_json(raw).expect("parse receipt");

        let symbols = vec!["Plan::change_slug".to_owned(), "change_slug".to_owned()];
        let matched = registry.match_symbols(&symbols, RawRepresentation::String);
        assert_eq!(matched.map(|(sym, c)| (sym, c.type_name.as_str())), Some(("Plan::change_slug", "ChangeSlug")));
        assert!(registry.match_symbols(&symbols, RawRepresentation::U64).is_none());
    }
}
