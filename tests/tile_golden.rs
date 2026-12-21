//! Golden command sequences derived by hand, not from encoder output.
//!
//! Tile 0/0/0 with extent 16 and buffer 2 keeps the arithmetic small.
//! Tile coordinate `(tx, ty)` maps to EPSG:3857 by inverting the documented
//! quantization formulas.

use packrat::{
    buffered_bounds, encode_tile, tile_bounds, Coord, Feature, Geometry, Layer, TileId, TileOptions,
};
use prost::Message;

#[path = "oracle/vector_tile.rs"]
mod vector_tile;

use vector_tile::Tile;

const EXTENT: u32 = 16;
const BUFFER: u32 = 2;

fn options() -> TileOptions {
    TileOptions {
        extent: EXTENT,
        buffer: BUFFER,
    }
}

fn tile() -> TileId {
    TileId::new(0, 0, 0)
}

fn map(tx: f64, ty: f64) -> Coord {
    let bounds = tile_bounds(tile()).unwrap();
    let width = bounds.max_x - bounds.min_x;
    let height = bounds.max_y - bounds.min_y;
    Coord::new(
        bounds.min_x + tx / f64::from(EXTENT) * width,
        bounds.max_y - ty / f64::from(EXTENT) * height,
    )
}

fn ring(coords: &[(f64, f64)]) -> Vec<Coord> {
    let mut out: Vec<Coord> = coords.iter().map(|&(x, y)| map(x, y)).collect();
    if out.first() != out.last() {
        out.push(out[0]);
    }
    out
}

fn encode_feature(feature: &Feature) -> Vec<u32> {
    let features = [feature];
    let layer = Layer::new("g", &features);
    let bytes = encode_tile(tile(), &[layer], options()).unwrap();
    let decoded = Tile::decode(bytes.as_slice()).unwrap();
    assert_eq!(decoded.layers[0].version, 2);
    decoded.layers[0].features[0].geometry.clone()
}

fn zigzag_decode(n: u32) -> i32 {
    ((n >> 1) as i32) ^ (-((n & 1) as i32))
}

fn decode_ring(cmds: &[u32]) -> Vec<(i32, i32)> {
    let mut i = 0;
    let mut x = 0i32;
    let mut y = 0i32;
    let mut ring = Vec::new();
    while i < cmds.len() {
        let cmd = cmds[i];
        i += 1;
        let id = cmd & 0x7;
        let count = cmd >> 3;
        match id {
            1 | 2 => {
                for _ in 0..count {
                    x += zigzag_decode(cmds[i]);
                    y += zigzag_decode(cmds[i + 1]);
                    i += 2;
                    ring.push((x, y));
                }
            }
            7 => break,
            other => panic!("unexpected command {other}"),
        }
    }
    ring
}

#[test]
fn golden_polygon_with_hole() {
    // Exterior clockwise in y-down tile coords: (4,4)->(12,4)->(12,12)->(4,12).
    // Hole counter-clockwise: (6,6)->(6,10)->(10,10)->(10,6).
    // MoveTo=9, LineTo count 3=26, ClosePath=15.
    // Cursor starts at (0,0).
    let feature = Feature {
        id: None,
        geometry: Geometry::Polygon(vec![
            ring(&[(4.0, 4.0), (12.0, 4.0), (12.0, 12.0), (4.0, 12.0)]),
            ring(&[(6.0, 6.0), (6.0, 10.0), (10.0, 10.0), (10.0, 6.0)]),
        ]),
        properties: Vec::new(),
    };
    let expected = vec![
        9, 8, 8, 26, 16, 0, 0, 16, 15, 0, 15, // exterior
        9, 4, 11, 26, 0, 8, 8, 0, 0, 7, 15, // hole
    ];
    assert_eq!(encode_feature(&feature), expected);
}

#[test]
fn golden_polygon_crossing_two_tile_edges() {
    // Input square from (-4,-4) to (8,8) crosses the left and top edges.
    // Buffer is 2, so the clip rectangle is [-2, 18] on both axes.
    // Sutherland-Hodgman starts from the last vertex, so the clipped ring is
    // (-2,-2), (8,-2), (8,8), (-2,8).
    let feature = Feature {
        id: None,
        geometry: Geometry::Polygon(vec![ring(&[
            (-4.0, -4.0),
            (8.0, -4.0),
            (8.0, 8.0),
            (-4.0, 8.0),
        ])]),
        properties: Vec::new(),
    };
    let expected = vec![9, 3, 3, 26, 20, 0, 0, 20, 19, 0, 15];
    assert_eq!(encode_feature(&feature), expected);
}

#[test]
fn golden_line_leaving_and_reentering() {
    // (4,8)->(20,8)->(20,4)->(4,4) leaves past the right buffer edge at 18
    // and comes back. Two parts: (4,8)-(18,8) and (18,4)-(4,4).
    // LineTo count 1 = 10.
    let feature = Feature {
        id: None,
        geometry: Geometry::LineString(vec![
            map(4.0, 8.0),
            map(20.0, 8.0),
            map(20.0, 4.0),
            map(4.0, 4.0),
        ]),
        properties: Vec::new(),
    };
    let expected = vec![9, 8, 16, 10, 28, 0, 9, 0, 7, 10, 27, 0];
    assert_eq!(encode_feature(&feature), expected);
}

#[test]
fn golden_multipoint_on_buffer_edge() {
    // Buffer edges are tile coords -2 and 18. The point at 19 is dropped.
    let feature = Feature {
        id: None,
        geometry: Geometry::MultiPoint(vec![
            map(-2.0, 8.0),
            map(8.0, -2.0),
            map(18.0, 8.0),
            map(8.0, 18.0),
            map(19.0, 8.0),
        ]),
        properties: Vec::new(),
    };
    // MoveTo count 4 = 33.
    let expected = vec![33, 3, 16, 20, 19, 20, 20, 19, 20];
    assert_eq!(encode_feature(&feature), expected);
}

#[test]
fn golden_concave_u_clipped_into_two_pieces() {
    // U opening to the right, arms past the right buffer edge at x=18.
    // Sutherland-Hodgman returns one ring. The connecting edges run along
    // that buffer boundary: (18,4)-(18,7) and (18,10)-(18,13).
    let feature = Feature {
        id: None,
        geometry: Geometry::Polygon(vec![ring(&[
            (4.0, 4.0),
            (20.0, 4.0),
            (20.0, 7.0),
            (10.0, 7.0),
            (10.0, 10.0),
            (20.0, 10.0),
            (20.0, 13.0),
            (4.0, 13.0),
        ])]),
        properties: Vec::new(),
    };
    // Ring: (4,4), (18,4), (18,7), (10,7), (10,10), (18,10), (18,13), (4,13).
    // LineTo count 7 = 58. Zigzag(-8) = 15, zigzag(-14) = 27.
    let expected = vec![
        9, 8, 8, 58, 28, 0, 0, 6, 15, 0, 0, 6, 16, 0, 0, 6, 27, 0, 15,
    ];
    let cmds = encode_feature(&feature);
    assert_eq!(cmds, expected);

    let decoded = decode_ring(&cmds);
    let bounds = buffered_bounds(tile(), options()).unwrap();
    let right = map(18.0, 0.0).x;
    assert!((right - bounds.max_x).abs() < 1e-6);

    let closing = [decoded[decoded.len() - 1], decoded[0]];
    let connecting: Vec<_> = decoded
        .windows(2)
        .chain(std::iter::once(&closing[..]))
        .filter(|edge| edge[0].0 == 18 && edge[1].0 == 18)
        .collect();
    assert_eq!(connecting.len(), 2);
    for edge in connecting {
        assert_eq!(edge[0].0, 18);
        assert_eq!(edge[1].0, 18);
    }
}
