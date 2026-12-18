//! Domain-separated canonical identity helpers for the bounded merge rail.

use serde::Serialize;

use crate::model::Expr;
use crate::model::Function;
use crate::model::Program;

pub const BLAKE3_PREFIX: &str = "b3:";
const FRAME_LENGTH_BYTES: usize = std::mem::size_of::<u64>();
const BLAKE3_HEX_LENGTH: usize = 64;
const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

/// Compute a domain-separated BLAKE3 identity over length-framed byte fields.
#[must_use]
pub fn framed_blake3(domain: &str, fields: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    update_frame(&mut hasher, domain.as_bytes());
    for field in fields {
        update_frame(&mut hasher, field);
    }
    format!("{BLAKE3_PREFIX}{}", hasher.finalize().to_hex())
}

/// Serialize a value as canonical JSON bytes.
///
/// # Errors
///
/// Returns an error when the value cannot be serialized as JSON.
pub fn canonical_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|error| format!("serialize canonical merge-rail value: {error}"))
}

/// Compute a domain-separated BLAKE3 identity over a value's canonical JSON bytes.
///
/// # Errors
///
/// Returns an error when the value cannot be serialized as JSON.
pub fn canonical_identity<T: Serialize>(domain: &str, value: &T) -> Result<String, String> {
    let bytes = canonical_json(value)?;
    Ok(framed_blake3(domain, &[&bytes]))
}

pub(crate) fn program_identity(domain: &str, program: &Program) -> String {
    let mut buf = Vec::new();
    buf.push(b'{');
    for (index, (name, function)) in program.iter().enumerate() {
        if index > 0 {
            buf.push(b',');
        }
        write_json_str(&mut buf, name);
        buf.push(b':');
        write_function_json(&mut buf, function);
    }
    buf.push(b'}');
    framed_blake3(domain, &[&buf])
}

pub(crate) fn function_identity(domain: &str, function: &Function) -> String {
    let mut buf = Vec::new();
    write_function_json(&mut buf, function);
    framed_blake3(domain, &[&buf])
}

fn write_function_json(buf: &mut Vec<u8>, function: &Function) {
    let Function { params, body } = function;
    buf.extend_from_slice(b"{\"params\":");
    buf.extend_from_slice(params.to_string().as_bytes());
    buf.extend_from_slice(b",\"body\":");
    write_expr_json(buf, body);
    buf.push(b'}');
}

fn write_expr_json(buf: &mut Vec<u8>, expr: &Expr) {
    match expr {
        Expr::Int(value) => {
            buf.extend_from_slice(b"{\"int\":");
            buf.extend_from_slice(value.to_string().as_bytes());
            buf.push(b'}');
        }
        Expr::Arg(index) => {
            buf.extend_from_slice(b"{\"arg\":");
            buf.extend_from_slice(index.to_string().as_bytes());
            buf.push(b'}');
        }
        Expr::Add(left, right) => write_binary_expr_json(buf, "add", left, right),
        Expr::Sub(left, right) => write_binary_expr_json(buf, "sub", left, right),
        Expr::Mul(left, right) => write_binary_expr_json(buf, "mul", left, right),
        Expr::Div(left, right) => write_binary_expr_json(buf, "div", left, right),
        Expr::Rem(left, right) => write_binary_expr_json(buf, "rem", left, right),
        Expr::Neg(inner) => {
            buf.extend_from_slice(b"{\"neg\":");
            write_expr_json(buf, inner);
            buf.push(b'}');
        }
        Expr::If(test, then_expr, else_expr) => {
            buf.extend_from_slice(b"{\"if\":[");
            write_expr_json(buf, test);
            buf.push(b',');
            write_expr_json(buf, then_expr);
            buf.push(b',');
            write_expr_json(buf, else_expr);
            buf.extend_from_slice(b"]}");
        }
        Expr::Call { item, args } => {
            buf.extend_from_slice(b"{\"call\":{\"item\":");
            write_json_str(buf, item);
            buf.extend_from_slice(b",\"args\":[");
            for (index, arg) in args.iter().enumerate() {
                if index > 0 {
                    buf.push(b',');
                }
                write_expr_json(buf, arg);
            }
            buf.extend_from_slice(b"]}}");
        }
        Expr::Unsupported { construct } => {
            buf.extend_from_slice(b"{\"unsupported\":{\"construct\":");
            write_json_str(buf, construct.as_str());
            buf.extend_from_slice(b"}}");
        }
    }
}

fn write_binary_expr_json(buf: &mut Vec<u8>, tag: &str, left: &Expr, right: &Expr) {
    buf.push(b'{');
    write_json_str(buf, tag);
    buf.extend_from_slice(b":[");
    write_expr_json(buf, left);
    buf.push(b',');
    write_expr_json(buf, right);
    buf.extend_from_slice(b"]}");
}

fn write_json_str(buf: &mut Vec<u8>, value: &str) {
    buf.push(b'"');
    for byte in value.bytes() {
        match byte {
            b'"' => buf.extend_from_slice(b"\\\""),
            b'\\' => buf.extend_from_slice(b"\\\\"),
            0x08 => buf.extend_from_slice(b"\\b"),
            0x0c => buf.extend_from_slice(b"\\f"),
            b'\n' => buf.extend_from_slice(b"\\n"),
            b'\r' => buf.extend_from_slice(b"\\r"),
            b'\t' => buf.extend_from_slice(b"\\t"),
            0x00..=0x1f => {
                buf.extend_from_slice(b"\\u00");
                buf.push(LOWER_HEX[usize::from(byte >> 4)]);
                buf.push(LOWER_HEX[usize::from(byte & 0x0f)]);
            }
            _ => buf.push(byte),
        }
    }
    buf.push(b'"');
}

/// Return whether a value is a canonical `b3:` identity.
#[must_use]
pub fn is_identity(value: &str) -> bool {
    let Some(hex) = value.strip_prefix(BLAKE3_PREFIX) else {
        return false;
    };
    hex.len() == BLAKE3_HEX_LENGTH && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn update_frame(hasher: &mut blake3::Hasher, value: &[u8]) {
    const _: () = assert!(usize::BITS <= u64::BITS);
    let length = value.len() as u64;
    let length_bytes = length.to_le_bytes();
    assert_eq!(length_bytes.len(), FRAME_LENGTH_BYTES);
    hasher.update(&length_bytes);
    hasher.update(value);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::model::UnsupportedConstruct;

    #[test]
    fn program_and_function_identity_match_serde_json_byte_for_byte() {
        let mut program = BTreeMap::new();
        let all_variants = Expr::condition(
            Expr::plus(Expr::Arg(0), Expr::Int(-7)),
            Expr::minus(
                Expr::times(Expr::divide(Expr::Int(9), Expr::Int(3)), Expr::remainder(Expr::Int(5), Expr::Int(2))),
                Expr::negate(Expr::call("helper\"\\\n\t\x01", vec![Expr::Arg(1), Expr::Int(42)])),
            ),
            Expr::Unsupported {
                construct: UnsupportedConstruct::RawPointer,
            },
        );
        let func = Function::new(2, all_variants);
        program.insert("main\"\\".to_owned(), func.clone());
        program.insert("helper".to_owned(), Function::new(1, Expr::Arg(0)));

        assert_eq!(
            function_identity("test.fn", &func),
            canonical_identity("test.fn", &func).expect("serde function identity")
        );
        assert_eq!(
            program_identity("test.prog", &program),
            canonical_identity("test.prog", &program).expect("serde program identity")
        );
    }
}
