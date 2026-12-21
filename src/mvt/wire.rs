//! Protobuf wire encoding for MVT. No protobuf crate.

/// Append a base-128 varint.
pub fn write_varint(buf: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        buf.push((value as u8) | 0x80);
        value >>= 7;
    }
    buf.push(value as u8);
}

/// Zigzag-encode a signed 32-bit delta.
pub fn zigzag32(value: i32) -> u32 {
    ((value << 1) ^ (value >> 31)) as u32
}

/// Zigzag-encode a signed 64-bit integer.
pub fn zigzag64(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

/// Write a field key.
pub fn write_key(buf: &mut Vec<u8>, field: u32, wire: u32) {
    write_varint(buf, u64::from((field << 3) | wire));
}

/// Write a varint field.
pub fn write_varint_field(buf: &mut Vec<u8>, field: u32, value: u64) {
    write_key(buf, field, 0);
    write_varint(buf, value);
}

/// Write a length-delimited field.
pub fn write_bytes_field(buf: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    write_key(buf, field, 2);
    write_varint(buf, bytes.len() as u64);
    buf.extend_from_slice(bytes);
}

/// Write a 32-bit little-endian field (protobuf float).
pub fn write_fixed32_field(buf: &mut Vec<u8>, field: u32, value: u32) {
    write_key(buf, field, 5);
    buf.extend_from_slice(&value.to_le_bytes());
}

/// Write a 64-bit little-endian field (protobuf double).
pub fn write_fixed64_field(buf: &mut Vec<u8>, field: u32, value: u64) {
    write_key(buf, field, 1);
    buf.extend_from_slice(&value.to_le_bytes());
}

/// Write a packed repeated varint field.
pub fn write_packed_varints(buf: &mut Vec<u8>, field: u32, values: &[u32]) {
    let mut packed = Vec::new();
    for &v in values {
        write_varint(&mut packed, u64::from(v));
    }
    write_bytes_field(buf, field, &packed);
}
