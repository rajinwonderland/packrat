//! Decode every encoded tile with the committed prost oracle.

use packrat::{encode_tile, Coord, Feature, Geometry, Layer, TileId, TileOptions, Value};
use prost::Message;

#[path = "oracle/vector_tile.rs"]
mod vector_tile;

use vector_tile::tile::GeomType;
use vector_tile::Tile;

fn decode(bytes: &[u8]) -> Tile {
    Tile::decode(bytes).expect("prost decode")
}

fn zigzag_decode(n: u32) -> i32 {
    ((n >> 1) as i32) ^ (-((n & 1) as i32))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pt {
    x: i32,
    y: i32,
}

#[derive(Debug)]
enum DecodedGeom {
    Points(Vec<Pt>),
    Lines(Vec<Vec<Pt>>),
    Polygons(Vec<Vec<Vec<Pt>>>),
}

fn decode_geometry(geom_type: GeomType, cmds: &[u32]) -> DecodedGeom {
    let mut i = 0;
    let mut cursor = Pt { x: 0, y: 0 };
    let mut points = Vec::new();
    let mut lines = Vec::new();
    let mut rings: Vec<Vec<Pt>> = Vec::new();
    let mut current_ring: Vec<Pt> = Vec::new();

    while i < cmds.len() {
        let cmd = cmds[i];
        i += 1;
        let id = cmd & 0x7;
        let count = cmd >> 3;
        match id {
            1 => {
                if geom_type == GeomType::Polygon && !current_ring.is_empty() {
                    rings.push(std::mem::take(&mut current_ring));
                }
                if geom_type == GeomType::Linestring {
                    lines.push(Vec::new());
                }
                for _ in 0..count {
                    let dx = zigzag_decode(cmds[i]);
                    let dy = zigzag_decode(cmds[i + 1]);
                    i += 2;
                    cursor = Pt {
                        x: cursor.x + dx,
                        y: cursor.y + dy,
                    };
                    match geom_type {
                        GeomType::Point => points.push(cursor),
                        GeomType::Linestring => lines.last_mut().unwrap().push(cursor),
                        GeomType::Polygon => current_ring.push(cursor),
                        GeomType::Unknown => panic!("unknown geometry type"),
                    }
                }
            }
            2 => {
                for _ in 0..count {
                    let dx = zigzag_decode(cmds[i]);
                    let dy = zigzag_decode(cmds[i + 1]);
                    i += 2;
                    cursor = Pt {
                        x: cursor.x + dx,
                        y: cursor.y + dy,
                    };
                    match geom_type {
                        GeomType::Linestring => lines.last_mut().unwrap().push(cursor),
                        GeomType::Polygon => current_ring.push(cursor),
                        _ => panic!("LineTo on {:?}", geom_type),
                    }
                }
            }
            7 => {
                assert_eq!(count, 1, "ClosePath count");
                assert!(
                    current_ring.len() >= 3,
                    "ring must have at least 3 vertices before ClosePath"
                );
                assert_ne!(
                    current_ring.first(),
                    current_ring.last(),
                    "encoder must not emit the closing vertex"
                );
                rings.push(std::mem::take(&mut current_ring));
            }
            other => panic!("unknown command {other}"),
        }
    }

    match geom_type {
        GeomType::Point => DecodedGeom::Points(points),
        GeomType::Linestring => DecodedGeom::Lines(lines),
        GeomType::Polygon => {
            assert!(current_ring.is_empty(), "polygon ring missing ClosePath");
            DecodedGeom::Polygons(group_rings(rings))
        }
        GeomType::Unknown => panic!("unknown geometry type"),
    }
}

fn shoelace(ring: &[Pt]) -> i64 {
    let mut sum = 0i64;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        sum += i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y);
    }
    sum
}

fn group_rings(rings: Vec<Vec<Pt>>) -> Vec<Vec<Vec<Pt>>> {
    let mut polys = Vec::new();
    let mut current = Vec::new();
    for ring in rings {
        let area = shoelace(&ring);
        if area > 0 {
            if !current.is_empty() {
                polys.push(std::mem::take(&mut current));
            }
            current.push(ring);
        } else {
            assert!(area < 0, "decoded ring area must be nonzero");
            assert!(!current.is_empty(), "hole before exterior");
            current.push(ring);
        }
    }
    if !current.is_empty() {
        polys.push(current);
    }
    polys
}

fn encode_one(feature: &Feature) -> Tile {
    let features = [feature];
    let layer = Layer::new("layer", &features);
    let bytes = encode_tile(TileId::new(0, 0, 0), &[layer], TileOptions::default()).unwrap();
    decode(&bytes)
}

fn tile_center() -> Coord {
    Coord::new(0.0, 0.0)
}

#[test]
fn point_round_trip_preserves_id_and_quantized_coords() {
    let feature = Feature {
        id: Some(42),
        geometry: Geometry::Point(tile_center()),
        properties: vec![("name".into(), Value::String("origin".into()))],
    };
    let tile = encode_one(&feature);
    assert_eq!(tile.layers.len(), 1);
    let layer = &tile.layers[0];
    assert_eq!(layer.version, 2);
    assert_eq!(layer.name, "layer");
    assert_eq!(layer.extent, Some(4096));
    assert_eq!(layer.features.len(), 1);
    let decoded = &layer.features[0];
    assert_eq!(decoded.id, Some(42));
    assert_eq!(decoded.r#type, Some(GeomType::Point as i32));
    match decode_geometry(GeomType::Point, &decoded.geometry) {
        DecodedGeom::Points(pts) => assert_eq!(pts, vec![Pt { x: 2048, y: 2048 }]),
        other => panic!("expected points, got {other:?}"),
    }
    assert_eq!(layer.keys, vec!["name"]);
    assert_eq!(layer.values[0].string_value.as_deref(), Some("origin"));
    assert_eq!(decoded.tags, vec![0, 0]);
}

#[test]
fn value_types_stay_distinct_and_dedup_by_bits() {
    let a = Feature {
        id: Some(1),
        geometry: Geometry::Point(tile_center()),
        properties: vec![
            ("i".into(), Value::Int(1)),
            ("u".into(), Value::Uint(1)),
            ("d".into(), Value::Double(1.0)),
            ("s".into(), Value::Sint(-3)),
            ("f".into(), Value::Float(1.5)),
            ("b".into(), Value::Bool(true)),
        ],
    };
    let b = Feature {
        id: Some(2),
        geometry: Geometry::Point(Coord::new(1.0, 1.0)),
        properties: vec![
            ("i".into(), Value::Int(1)),
            ("d".into(), Value::Double(1.0)),
        ],
    };
    let features = [&a, &b];
    let layer = Layer::new("vals", &features);
    let bytes = encode_tile(TileId::new(0, 0, 0), &[layer], TileOptions::default()).unwrap();
    let tile = decode(&bytes);
    let layer = &tile.layers[0];
    assert_eq!(layer.version, 2);
    assert_eq!(layer.values.len(), 6);
    assert_eq!(layer.values[0].int_value, Some(1));
    assert_eq!(layer.values[1].uint_value, Some(1));
    assert_eq!(layer.values[2].double_value, Some(1.0));
    assert_eq!(layer.values[3].sint_value, Some(-3));
    assert_eq!(layer.values[4].float_value, Some(1.5));
    assert_eq!(layer.values[5].bool_value, Some(true));
    assert_eq!(layer.features[1].tags, vec![0, 0, 2, 2]);
}

#[test]
fn rejects_non_finite_property_and_duplicate_key() {
    let nan = Feature {
        id: None,
        geometry: Geometry::Point(tile_center()),
        properties: vec![("x".into(), Value::Double(f64::NAN))],
    };
    let features = [&nan];
    let layer = Layer::new("bad", &features);
    let err = encode_tile(TileId::new(0, 0, 0), &[layer], TileOptions::default()).unwrap_err();
    assert!(matches!(
        err,
        packrat::EncodeError::NonFiniteProperty { .. }
    ));

    let dup = Feature {
        id: None,
        geometry: Geometry::Point(tile_center()),
        properties: vec![("k".into(), Value::Int(1)), ("k".into(), Value::Int(2))],
    };
    let features = [&dup];
    let layer = Layer::new("bad", &features);
    let err = encode_tile(TileId::new(0, 0, 0), &[layer], TileOptions::default()).unwrap_err();
    assert!(matches!(
        err,
        packrat::EncodeError::DuplicatePropertyKey { .. }
    ));
}

#[test]
fn rejects_byte_identical_layer_names() {
    let feature = Feature {
        id: Some(1),
        geometry: Geometry::Point(tile_center()),
        properties: Vec::new(),
    };
    let features = [&feature];
    let layers = [
        Layer::new("roads", &features),
        Layer::new("roads", &features),
    ];
    let err = encode_tile(TileId::new(0, 0, 0), &layers, TileOptions::default()).unwrap_err();
    assert_eq!(
        err,
        packrat::EncodeError::DuplicateLayerName {
            name: "roads".into()
        }
    );

    let distinct = [
        Layer::new("roads", &features),
        Layer::new("Roads", &features),
    ];
    let bytes = encode_tile(TileId::new(0, 0, 0), &distinct, TileOptions::default()).unwrap();
    let tile = decode(&bytes);
    assert_eq!(tile.layers.len(), 2);
}

#[test]
fn empty_layers_are_omitted_and_all_empty_returns_empty_vec() {
    let outside = Feature {
        id: Some(1),
        geometry: Geometry::Point(Coord::new(1.0e9, 1.0e9)),
        properties: Vec::new(),
    };
    let kept = Feature {
        id: Some(2),
        geometry: Geometry::Point(tile_center()),
        properties: Vec::new(),
    };
    let outside_refs = [&outside];
    let kept_refs = [&kept];
    let layers = [
        Layer::new("gone", &outside_refs),
        Layer::new("kept", &kept_refs),
    ];
    let bytes = encode_tile(TileId::new(0, 0, 0), &layers, TileOptions::default()).unwrap();
    let tile = decode(&bytes);
    assert_eq!(tile.layers.len(), 1);
    assert_eq!(tile.layers[0].name, "kept");

    let empty = encode_tile(
        TileId::new(0, 0, 0),
        &[Layer::new("gone", &outside_refs)],
        TileOptions::default(),
    )
    .unwrap();
    assert!(empty.is_empty());
}

#[test]
fn polygon_with_hole_has_mvt_winding_and_no_closing_vertex() {
    // Clockwise exterior and counter-clockwise hole in y-down tile space,
    // expressed in 3857 by placing the ring around the world origin.
    let o = packrat::ORIGIN;
    let s = o / 8.0;
    let exterior = vec![
        Coord::new(-s, s),
        Coord::new(s, s),
        Coord::new(s, -s),
        Coord::new(-s, -s),
        Coord::new(-s, s),
    ];
    let hole = vec![
        Coord::new(-s / 2.0, s / 2.0),
        Coord::new(-s / 2.0, -s / 2.0),
        Coord::new(s / 2.0, -s / 2.0),
        Coord::new(s / 2.0, s / 2.0),
        Coord::new(-s / 2.0, s / 2.0),
    ];
    let feature = Feature {
        id: Some(7),
        geometry: Geometry::Polygon(vec![exterior, hole]),
        properties: Vec::new(),
    };
    let tile = encode_one(&feature);
    let geom = decode_geometry(GeomType::Polygon, &tile.layers[0].features[0].geometry);
    match geom {
        DecodedGeom::Polygons(polys) => {
            assert_eq!(polys.len(), 1);
            assert_eq!(polys[0].len(), 2);
            assert!(shoelace(&polys[0][0]) > 0);
            assert!(shoelace(&polys[0][1]) < 0);
            assert_eq!(polys[0][0].len(), 4);
            assert_eq!(polys[0][1].len(), 4);
        }
        other => panic!("expected polygons, got {other:?}"),
    }
}

#[test]
fn line_that_leaves_and_reenters_becomes_two_parts() {
    let bounds = packrat::buffered_bounds(TileId::new(0, 0, 0), TileOptions::default()).unwrap();
    let y = 0.0;
    let feature = Feature {
        id: None,
        geometry: Geometry::LineString(vec![
            Coord::new(0.0, y),
            Coord::new(bounds.max_x + 1_000.0, y),
            Coord::new(bounds.max_x + 1_000.0, y + 1_000.0),
            Coord::new(0.0, y + 1_000.0),
        ]),
        properties: Vec::new(),
    };
    let tile = encode_one(&feature);
    match decode_geometry(GeomType::Linestring, &tile.layers[0].features[0].geometry) {
        DecodedGeom::Lines(lines) => {
            assert_eq!(lines.len(), 2);
            assert!(lines.iter().all(|line| line.len() >= 2));
        }
        other => panic!("expected lines, got {other:?}"),
    }
}

#[test]
fn encode_decode_round_trip_matches_quantized_multipoint() {
    let feature = Feature {
        id: Some(9),
        geometry: Geometry::MultiPoint(vec![
            Coord::new(-1000.0, 2000.0),
            Coord::new(3000.0, -4000.0),
        ]),
        properties: Vec::new(),
    };
    let tile = encode_one(&feature);
    let bounds = packrat::tile_bounds(TileId::new(0, 0, 0)).unwrap();
    let width = bounds.max_x - bounds.min_x;
    let height = bounds.max_y - bounds.min_y;
    let extent = 4096.0;
    let expected: Vec<Pt> = match &feature.geometry {
        Geometry::MultiPoint(pts) => pts
            .iter()
            .map(|p| Pt {
                x: ((p.x - bounds.min_x) / width * extent).round() as i32,
                y: ((bounds.max_y - p.y) / height * extent).round() as i32,
            })
            .collect(),
        _ => unreachable!(),
    };
    match decode_geometry(GeomType::Point, &tile.layers[0].features[0].geometry) {
        DecodedGeom::Points(pts) => assert_eq!(pts, expected),
        other => panic!("expected points, got {other:?}"),
    }
}
