//! Matching of configured marker attributes such as `octet::state_machine_enum`.

use rustc_attr_ir as attr_ir;

/// Whether `attrs` carry the configured marker attribute `marker`.
///
/// An attribute matches when its path ends in the marker's last segment, so a legacy
/// `tigerstyle::` or `slotcar::` spelling of the same marker keeps working. Doc comments,
/// attribute arguments, and the file paths in attribute spans never count.
pub(crate) fn attrs_carry_marker(attrs: &[attr_ir::Attribute], marker: &str) -> bool {
    let marker_tail = marker.rsplit("::").next().unwrap_or(marker);
    !marker_tail.is_empty() && attrs.iter().any(|attr| attr_matches_marker_tail(attr, marker_tail))
}

#[cfg(octet_has_attr_ir_tool)]
fn attr_matches_marker_tail(attr: &attr_ir::Attribute, marker_tail: &str) -> bool {
    match attr {
        attr_ir::Attribute::Tool { item, .. } | attr_ir::Attribute::DeriveHelper(item) => {
            item.path.segments.last().is_some_and(|segment| segment.as_str() == marker_tail)
        }
        attr_ir::Attribute::Parsed(_) => false,
    }
}

#[cfg(not(octet_has_attr_ir_tool))]
fn attr_matches_marker_tail(attr: &attr_ir::Attribute, marker_tail: &str) -> bool {
    match attr {
        attr_ir::Attribute::Unparsed(item) => {
            item.path.segments.last().is_some_and(|segment| segment.as_str() == marker_tail)
        }
        attr_ir::Attribute::Parsed(_) => false,
    }
}
