use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde::Serialize;

const FRAME_LENGTH_BYTES: usize = std::mem::size_of::<u64>();
const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

#[must_use]
pub fn framed_blake3(domain: &str, fields: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    update_frame(&mut hasher, domain.as_bytes());
    for field in fields {
        update_frame(&mut hasher, field);
    }
    hasher.finalize().to_hex().to_string()
}

/// Serialize a value as the canonical JSON bytes used by architecture identities.
///
/// # Errors
///
/// Returns an error when the value cannot be serialized as JSON.
pub fn canonical_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|error| format!("serialize canonical architecture value: {error}"))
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

/// Infallible compact JSON writer matching `serde_json::to_vec` byte-for-byte.
#[derive(Default)]
pub struct CanonicalJsonWriter {
    buf: Vec<u8>,
}

impl CanonicalJsonWriter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn write_null(&mut self) {
        self.buf.extend_from_slice(b"null");
    }

    fn write_bool(&mut self, value: bool) {
        self.buf.extend_from_slice(if value { b"true" } else { b"false" });
    }

    pub fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(value.to_string().as_bytes());
    }

    pub fn write_i64(&mut self, value: i64) {
        self.buf.extend_from_slice(value.to_string().as_bytes());
    }

    pub fn write_str(&mut self, value: &str) {
        self.buf.push(b'"');
        for byte in value.bytes() {
            match byte {
                b'"' => self.buf.extend_from_slice(b"\\\""),
                b'\\' => self.buf.extend_from_slice(b"\\\\"),
                0x08 => self.buf.extend_from_slice(b"\\b"),
                0x0c => self.buf.extend_from_slice(b"\\f"),
                b'\n' => self.buf.extend_from_slice(b"\\n"),
                b'\r' => self.buf.extend_from_slice(b"\\r"),
                b'\t' => self.buf.extend_from_slice(b"\\t"),
                0x00..=0x1f => {
                    self.buf.extend_from_slice(b"\\u00");
                    self.buf.push(LOWER_HEX[usize::from(byte >> 4)]);
                    self.buf.push(LOWER_HEX[usize::from(byte & 0x0f)]);
                }
                _ => self.buf.push(byte),
            }
        }
        self.buf.push(b'"');
    }

    pub fn write_array(&mut self, write_items: impl FnOnce(&mut CanonicalJsonArray<'_>)) {
        self.buf.push(b'[');
        let mut array = CanonicalJsonArray {
            writer: self,
            first: true,
        };
        write_items(&mut array);
        self.buf.push(b']');
    }

    pub fn write_object(&mut self, write_fields: impl FnOnce(&mut CanonicalJsonObject<'_>)) {
        self.buf.push(b'{');
        let mut object = CanonicalJsonObject {
            writer: self,
            first: true,
        };
        write_fields(&mut object);
        self.buf.push(b'}');
    }
}

/// Array builder for [`CanonicalJsonWriter`].
pub struct CanonicalJsonArray<'a> {
    writer: &'a mut CanonicalJsonWriter,
    first: bool,
}

impl CanonicalJsonArray<'_> {
    pub fn element<T: CanonicalJson + ?Sized>(&mut self, value: &T) {
        if !self.first {
            self.writer.buf.push(b',');
        }
        self.first = false;
        value.write_canonical_json(self.writer);
    }
}

/// Object builder for [`CanonicalJsonWriter`], preserving exact field declaration order.
pub struct CanonicalJsonObject<'a> {
    writer: &'a mut CanonicalJsonWriter,
    first: bool,
}

impl CanonicalJsonObject<'_> {
    pub fn field<T: CanonicalJson + ?Sized>(&mut self, key: &str, value: &T) {
        if !self.first {
            self.writer.buf.push(b',');
        }
        self.first = false;
        self.writer.write_str(key);
        self.writer.buf.push(b':');
        value.write_canonical_json(self.writer);
    }
}

/// Total, deterministic compact JSON encoding matching `serde_json::to_vec`.
pub trait CanonicalJson {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter);
}

/// Encode a value as compact canonical JSON bytes without fallibility.
#[must_use]
pub fn canonical_json_bytes<T: CanonicalJson + ?Sized>(value: &T) -> Vec<u8> {
    let mut writer = CanonicalJsonWriter::new();
    value.write_canonical_json(&mut writer);
    writer.into_bytes()
}

/// Compute a domain-separated BLAKE3 identity over an infallibly encoded canonical JSON value.
#[must_use]
pub fn canonical_json_identity<T: CanonicalJson + ?Sized>(domain: &str, value: &T) -> String {
    let bytes = canonical_json_bytes(value);
    framed_blake3(domain, &[&bytes])
}

impl<T: CanonicalJson + ?Sized> CanonicalJson for &T {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        (*self).write_canonical_json(writer);
    }
}

impl CanonicalJson for str {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_str(self);
    }
}

impl CanonicalJson for String {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_str(self);
    }
}

impl CanonicalJson for bool {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_bool(*self);
    }
}

impl CanonicalJson for u32 {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_u64(u64::from(*self));
    }
}

impl CanonicalJson for u64 {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_u64(*self);
    }
}

impl CanonicalJson for usize {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        const {
            assert!(usize::BITS <= u64::BITS);
        };
        writer.write_u64(*self as u64);
    }
}

impl CanonicalJson for i64 {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_i64(*self);
    }
}

impl<T: CanonicalJson> CanonicalJson for Option<T> {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        match self {
            Some(value) => value.write_canonical_json(writer),
            None => writer.write_null(),
        }
    }
}

impl<T: CanonicalJson> CanonicalJson for [T] {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_array(|array| {
            for item in self {
                array.element(item);
            }
        });
    }
}

impl<T: CanonicalJson> CanonicalJson for Vec<T> {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        self.as_slice().write_canonical_json(writer);
    }
}

impl<T: CanonicalJson> CanonicalJson for BTreeSet<T> {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_array(|array| {
            for item in self {
                array.element(item);
            }
        });
    }
}

impl<V: CanonicalJson> CanonicalJson for BTreeMap<String, V> {
    fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
        writer.write_object(|object| {
            for (key, value) in self {
                object.field(key, value);
            }
        });
    }
}

macro_rules! impl_canonical_json_tuple {
    ($($index:tt : $ty:ident),+ $(,)?) => {
        impl<$($ty: CanonicalJson),+> CanonicalJson for ($($ty,)+) {
            fn write_canonical_json(&self, writer: &mut CanonicalJsonWriter) {
                writer.write_array(|array| {
                    $(array.element(&self.$index);)+
                });
            }
        }
    };
}

impl_canonical_json_tuple!(0: T0, 1: T1);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4, 5: T5);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4, 5: T5, 6: T6);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4, 5: T5, 6: T6, 7: T7);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4, 5: T5, 6: T6, 7: T7, 8: T8, 9: T9, 10: T10, 11: T11);
impl_canonical_json_tuple!(0: T0, 1: T1, 2: T2, 3: T3, 4: T4, 5: T5, 6: T6, 7: T7, 8: T8, 9: T9, 10: T10, 11: T11, 12: T12, 13: T13, 14: T14);

fn update_frame(hasher: &mut blake3::Hasher, value: &[u8]) {
    const _: () = assert!(usize::BITS <= u64::BITS);
    let length = value.len() as u64;
    let length_bytes = length.to_le_bytes();
    assert_eq!(length_bytes.len(), FRAME_LENGTH_BYTES);
    hasher.update(&length_bytes);
    hasher.update(value);
}
