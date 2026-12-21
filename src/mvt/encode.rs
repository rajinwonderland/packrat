//! MVT v2.1 layer and feature encoding.

use std::collections::HashMap;

use super::wire::{
    write_bytes_field, write_fixed32_field, write_fixed64_field, write_packed_varints,
    write_varint_field, zigzag32, zigzag64,
};
use crate::tile::{QuantizedGeometry, TileCoord, Value};

const GEOM_POINT: u64 = 1;
const GEOM_LINE: u64 = 2;
const GEOM_POLYGON: u64 = 3;

const CMD_MOVE: u32 = 1;
const CMD_LINE: u32 = 2;
const CMD_CLOSE: u32 = 7;

/// One feature ready to encode.
pub(crate) struct EncodedFeature<'a> {
    /// Optional id.
    pub id: Option<u64>,
    /// Quantized geometry.
    pub geometry: &'a QuantizedGeometry,
    /// Attributes in input order.
    pub properties: &'a [(String, Value)],
}

/// Encode one layer. `features` are already clipped and quantized.
pub(crate) fn encode_layer(name: &str, extent: u32, features: &[EncodedFeature<'_>]) -> Vec<u8> {
    let mut keys: Vec<String> = Vec::new();
    let mut key_index: HashMap<String, u32> = HashMap::new();
    let mut values: Vec<Value> = Vec::new();
    let mut value_index: HashMap<ValueKey, u32> = HashMap::new();

    let mut feature_blobs = Vec::new();
    for feature in features {
        feature_blobs.push(encode_feature(
            feature,
            &mut keys,
            &mut key_index,
            &mut values,
            &mut value_index,
        ));
    }

    let mut layer = Vec::new();
    write_bytes_field(&mut layer, 1, name.as_bytes());
    for blob in &feature_blobs {
        write_bytes_field(&mut layer, 2, blob);
    }
    for key in &keys {
        write_bytes_field(&mut layer, 3, key.as_bytes());
    }
    for value in &values {
        let blob = encode_value(value);
        write_bytes_field(&mut layer, 4, &blob);
    }
    write_varint_field(&mut layer, 5, u64::from(extent));
    write_varint_field(&mut layer, 15, 2);
    layer
}

/// Encode a tile containing `layers` as field 3 of the Tile message.
pub(crate) fn encode_layers(layers: &[Vec<u8>]) -> Vec<u8> {
    let mut tile = Vec::new();
    for layer in layers {
        write_bytes_field(&mut tile, 3, layer);
    }
    tile
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ValueKey {
    String(String),
    Float(u32),
    Double(u64),
    Int(i64),
    Uint(u64),
    Sint(i64),
    Bool(bool),
}

fn value_key(value: &Value) -> ValueKey {
    match value {
        Value::String(s) => ValueKey::String(s.clone()),
        Value::Float(v) => ValueKey::Float(v.to_bits()),
        Value::Double(v) => ValueKey::Double(v.to_bits()),
        Value::Int(v) => ValueKey::Int(*v),
        Value::Uint(v) => ValueKey::Uint(*v),
        Value::Sint(v) => ValueKey::Sint(*v),
        Value::Bool(v) => ValueKey::Bool(*v),
    }
}

fn encode_feature(
    feature: &EncodedFeature<'_>,
    keys: &mut Vec<String>,
    key_index: &mut HashMap<String, u32>,
    values: &mut Vec<Value>,
    value_index: &mut HashMap<ValueKey, u32>,
) -> Vec<u8> {
    let mut tags = Vec::new();
    for (key, value) in feature.properties {
        let ki = *key_index.entry(key.clone()).or_insert_with(|| {
            let i = keys.len() as u32;
            keys.push(key.clone());
            i
        });
        let vk = value_key(value);
        let vi = *value_index.entry(vk).or_insert_with(|| {
            let i = values.len() as u32;
            values.push(value.clone());
            i
        });
        tags.push(ki);
        tags.push(vi);
    }

    let (geom_type, commands) = encode_geometry(feature.geometry);
    let mut out = Vec::new();
    if let Some(id) = feature.id {
        write_varint_field(&mut out, 1, id);
    }
    if !tags.is_empty() {
        write_packed_varints(&mut out, 2, &tags);
    }
    write_varint_field(&mut out, 3, geom_type);
    write_packed_varints(&mut out, 4, &commands);
    out
}

fn encode_value(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    match value {
        Value::String(s) => write_bytes_field(&mut out, 1, s.as_bytes()),
        Value::Float(v) => write_fixed32_field(&mut out, 2, v.to_bits()),
        Value::Double(v) => write_fixed64_field(&mut out, 3, v.to_bits()),
        Value::Int(v) => write_varint_field(&mut out, 4, *v as u64),
        Value::Uint(v) => write_varint_field(&mut out, 5, *v),
        Value::Sint(v) => write_varint_field(&mut out, 6, zigzag64(*v)),
        Value::Bool(v) => write_varint_field(&mut out, 7, u64::from(*v)),
    }
    out
}

fn encode_geometry(geometry: &QuantizedGeometry) -> (u64, Vec<u32>) {
    let mut cmds = Vec::new();
    let mut cursor = TileCoord { x: 0, y: 0 };
    match geometry {
        QuantizedGeometry::Points(points) => {
            emit_points(&mut cmds, &mut cursor, points);
            (GEOM_POINT, cmds)
        }
        QuantizedGeometry::Lines(lines) => {
            for line in lines {
                emit_line(&mut cmds, &mut cursor, line);
            }
            (GEOM_LINE, cmds)
        }
        QuantizedGeometry::Polygons(polys) => {
            for poly in polys {
                for ring in poly {
                    emit_ring(&mut cmds, &mut cursor, ring);
                }
            }
            (GEOM_POLYGON, cmds)
        }
    }
}

fn command(id: u32, count: u32) -> u32 {
    (id & 0x7) | (count << 3)
}

fn emit_delta(cmds: &mut Vec<u32>, cursor: &mut TileCoord, point: TileCoord) {
    let dx = point.x - cursor.x;
    let dy = point.y - cursor.y;
    cmds.push(zigzag32(dx));
    cmds.push(zigzag32(dy));
    *cursor = point;
}

fn emit_points(cmds: &mut Vec<u32>, cursor: &mut TileCoord, points: &[TileCoord]) {
    if points.is_empty() {
        return;
    }
    cmds.push(command(CMD_MOVE, points.len() as u32));
    for &p in points {
        emit_delta(cmds, cursor, p);
    }
}

fn emit_line(cmds: &mut Vec<u32>, cursor: &mut TileCoord, line: &[TileCoord]) {
    cmds.push(command(CMD_MOVE, 1));
    emit_delta(cmds, cursor, line[0]);
    cmds.push(command(CMD_LINE, (line.len() - 1) as u32));
    for &p in &line[1..] {
        emit_delta(cmds, cursor, p);
    }
}

fn emit_ring(cmds: &mut Vec<u32>, cursor: &mut TileCoord, ring: &[TileCoord]) {
    cmds.push(command(CMD_MOVE, 1));
    emit_delta(cmds, cursor, ring[0]);
    if ring.len() > 1 {
        cmds.push(command(CMD_LINE, (ring.len() - 1) as u32));
        for &p in &ring[1..] {
            emit_delta(cmds, cursor, p);
        }
    }
    cmds.push(command(CMD_CLOSE, 1));
}
