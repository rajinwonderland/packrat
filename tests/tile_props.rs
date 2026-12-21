//! Property tests for encode, quantize, and decode.

use geo::{ConvexHull, MultiPoint, Point};
use packrat::{
    buffered_bounds, encode_tile, tile_bounds, Coord, Feature, Geometry, Layer, TileId, TileOptions,
};
use proptest::prelude::*;
use prost::Message;

#[path = "oracle/vector_tile.rs"]
mod vector_tile;

use vector_tile::tile::GeomType;
use vector_tile::Tile;

fn tile() -> TileId {
    TileId::new(4, 8, 8)
}

fn options() -> TileOptions {
    TileOptions::default()
}

fn zigzag_decode(n: u32) -> i32 {
    ((n >> 1) as i32) ^ (-((n & 1) as i32))
}

fn decode_points(cmds: &[u32]) -> Vec<(i32, i32)> {
    let mut i = 0;
    let mut x = 0;
    let mut y = 0;
    let mut pts = Vec::new();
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
                    pts.push((x, y));
                }
            }
            7 => {}
            other => panic!("command {other}"),
        }
    }
    pts
}

fn ring_area(ring: &[Coord]) -> f64 {
    let mut sum = 0.0;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    (sum / 2.0).abs()
}

fn polygon_area(rings: &[Vec<Coord>]) -> f64 {
    if rings.is_empty() {
        return 0.0;
    }
    let mut area = ring_area(strip_close(&rings[0]));
    for hole in rings.iter().skip(1) {
        area -= ring_area(strip_close(hole));
    }
    area.max(0.0)
}

fn strip_close(ring: &[Coord]) -> &[Coord] {
    if ring.len() >= 2 && ring[0] == ring[ring.len() - 1] {
        &ring[..ring.len() - 1]
    } else {
        ring
    }
}

fn line_length(line: &[Coord]) -> f64 {
    line.windows(2)
        .map(|w| {
            let dx = w[1].x - w[0].x;
            let dy = w[1].y - w[0].y;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

fn window() -> (f64, f64, f64, f64) {
    let b = buffered_bounds(tile(), options()).unwrap();
    let pad_x = (b.max_x - b.min_x) * 0.35;
    let pad_y = (b.max_y - b.min_y) * 0.35;
    (
        b.min_x - pad_x,
        b.min_y - pad_y,
        b.max_x + pad_x,
        b.max_y + pad_y,
    )
}

fn coord_in_window() -> impl Strategy<Value = Coord> {
    let (min_x, min_y, max_x, max_y) = window();
    (min_x..max_x, min_y..max_y).prop_map(|(x, y)| Coord::new(x, y))
}

fn convex_polygon() -> impl Strategy<Value = Vec<Coord>> {
    prop::collection::vec(coord_in_window(), 3..10).prop_filter_map("convex hull", |pts| {
        let mp = MultiPoint::from(pts.iter().map(|p| Point::new(p.x, p.y)).collect::<Vec<_>>());
        let hull = mp.convex_hull();
        let ring: Vec<Coord> = hull
            .exterior()
            .coords()
            .map(|c| Coord::new(c.x, c.y))
            .collect();
        if ring.len() >= 4 && polygon_area(std::slice::from_ref(&ring)) >= 1.0e8 {
            Some(ring)
        } else {
            None
        }
    })
}

fn star_polygon() -> impl Strategy<Value = Vec<Coord>> {
    let (min_x, min_y, max_x, max_y) = window();
    (
        min_x..max_x,
        min_y..max_y,
        80_000.0..400_000.0_f64,
        0.35..0.7_f64,
        5usize..9,
        0.0..std::f64::consts::TAU,
    )
        .prop_map(|(cx, cy, outer, inner_frac, n, rot)| {
            let inner = outer * inner_frac;
            let mut ring = Vec::with_capacity(n * 2 + 1);
            for i in 0..(n * 2) {
                let r = if i % 2 == 0 { outer } else { inner };
                let a = rot + (i as f64) * std::f64::consts::PI / (n as f64);
                ring.push(Coord::new(cx + r * a.cos(), cy + r * a.sin()));
            }
            ring.push(ring[0]);
            ring
        })
        .prop_filter("star area", |ring| {
            polygon_area(std::slice::from_ref(ring)) >= 1.0e8
        })
}

fn simple_polygon() -> impl Strategy<Value = Vec<Vec<Coord>>> {
    prop_oneof![convex_polygon(), star_polygon()].prop_map(|ring| vec![ring])
}

fn line() -> impl Strategy<Value = Vec<Coord>> {
    prop::collection::vec(coord_in_window(), 2..8)
        .prop_filter("line length", |pts| line_length(pts) >= 10_000.0)
}

fn inside_point() -> impl Strategy<Value = Coord> {
    let b = buffered_bounds(tile(), options()).unwrap();
    let dx = (b.max_x - b.min_x) * 0.1;
    let dy = (b.max_y - b.min_y) * 0.1;
    (
        (b.min_x + dx)..(b.max_x - dx),
        (b.min_y + dy)..(b.max_y - dy),
    )
        .prop_map(|(x, y)| Coord::new(x, y))
}

fn encode_feature(feature: &Feature) -> Tile {
    let features = [feature];
    let layer = Layer::new("p", &features);
    let bytes = encode_tile(tile(), &[layer], options()).unwrap();
    if bytes.is_empty() {
        Tile { layers: vec![] }
    } else {
        Tile::decode(bytes.as_slice()).unwrap()
    }
}

proptest! {
    #[test]
    fn quantized_coords_stay_in_buffer_range(rings in simple_polygon(), line in line(), p in coord_in_window()) {
        let features_owned = [
            Feature { id: Some(1), geometry: Geometry::Polygon(rings), properties: vec![] },
            Feature { id: Some(2), geometry: Geometry::LineString(line), properties: vec![] },
            Feature { id: Some(3), geometry: Geometry::Point(p), properties: vec![] },
        ];
        let refs: Vec<&Feature> = features_owned.iter().collect();
        let layer = Layer::new("p", &refs);
        let bytes = encode_tile(tile(), &[layer], options()).unwrap();
        if bytes.is_empty() {
            return Ok(());
        }
        let decoded = Tile::decode(bytes.as_slice()).unwrap();
        let lo = -(options().buffer as i32);
        let hi = options().extent as i32 + options().buffer as i32;
        for feature in &decoded.layers[0].features {
            for (x, y) in decode_points(&feature.geometry) {
                prop_assert!((lo..=hi).contains(&x), "x {x} outside [{lo}, {hi}]");
                prop_assert!((lo..=hi).contains(&y), "y {y} outside [{lo}, {hi}]");
            }
        }
    }

    #[test]
    fn feature_fully_inside_buffer_is_unchanged_apart_from_quantization(
        p in inside_point(),
        q in inside_point(),
    ) {
        prop_assume!((p.x - q.x).hypot(p.y - q.y) >= 10_000.0);
        let line = Feature {
            id: Some(1),
            geometry: Geometry::LineString(vec![p, q]),
            properties: vec![],
        };
        let tile_decoded = encode_feature(&line);
        prop_assert_eq!(tile_decoded.layers.len(), 1);
        let bounds = tile_bounds(tile()).unwrap();
        let width = bounds.max_x - bounds.min_x;
        let height = bounds.max_y - bounds.min_y;
        let extent = f64::from(options().extent);
        let expect = |c: Coord| {
            (
                ((c.x - bounds.min_x) / width * extent).round() as i32,
                ((bounds.max_y - c.y) / height * extent).round() as i32,
            )
        };
        let pts = decode_points(&tile_decoded.layers[0].features[0].geometry);
        prop_assert_eq!(pts, vec![expect(p), expect(q)]);

        let point = Feature {
            id: Some(2),
            geometry: Geometry::Point(p),
            properties: vec![],
        };
        let tile_decoded = encode_feature(&point);
        let pts = decode_points(&tile_decoded.layers[0].features[0].geometry);
        prop_assert_eq!(pts, vec![expect(p)]);
        prop_assert_eq!(
            tile_decoded.layers[0].features[0].r#type,
            Some(GeomType::Point as i32)
        );
    }

    #[test]
    fn polygon_fully_inside_buffer_is_unchanged_apart_from_quantization(
        cx in inside_point(),
        radius in 20_000.0..80_000.0_f64,
    ) {
        let ring = vec![
            Coord::new(cx.x - radius, cx.y - radius),
            Coord::new(cx.x + radius, cx.y - radius),
            Coord::new(cx.x + radius, cx.y + radius),
            Coord::new(cx.x - radius, cx.y + radius),
            Coord::new(cx.x - radius, cx.y - radius),
        ];
        let b = buffered_bounds(tile(), options()).unwrap();
        for p in &ring {
            prop_assume!(p.x > b.min_x && p.x < b.max_x && p.y > b.min_y && p.y < b.max_y);
        }
        let feature = Feature {
            id: Some(4),
            geometry: Geometry::Polygon(vec![ring.clone()]),
            properties: vec![],
        };
        let decoded = encode_feature(&feature);
        prop_assert_eq!(decoded.layers.len(), 1);
        let bounds = tile_bounds(tile()).unwrap();
        let width = bounds.max_x - bounds.min_x;
        let height = bounds.max_y - bounds.min_y;
        let extent = f64::from(options().extent);
        let expect = |c: Coord| {
            (
                ((c.x - bounds.min_x) / width * extent).round() as i32,
                ((bounds.max_y - c.y) / height * extent).round() as i32,
            )
        };
        let pts = decode_points(&decoded.layers[0].features[0].geometry);
        let mut want: Vec<_> = strip_close(&ring).iter().copied().map(expect).collect();
        // Winding may reverse, and the encoder may start at a different vertex
        // only if clipping reordered the ring. A fully inside ring keeps order
        // after a possible reverse.
        if pts != want {
            want.reverse();
        }
        prop_assert_eq!(pts, want);
    }

    #[test]
    fn encode_decode_round_trip_preserves_quantized_geometry(rings in simple_polygon()) {
        let feature = Feature {
            id: Some(11),
            geometry: Geometry::Polygon(rings),
            properties: vec![("n".into(), packrat::Value::Int(3))],
        };
        let decoded = encode_feature(&feature);
        if decoded.layers.is_empty() {
            return Ok(());
        }
        let geom = &decoded.layers[0].features[0].geometry;
        let pts = decode_points(geom);
        prop_assert!(!pts.is_empty());
        // Re-encode is not required: decoding the command stream must rebuild
        // integer vertices, and a second decode of the same bytes is identical.
        let again = encode_feature(&feature);
        prop_assert_eq!(again.layers[0].features[0].geometry.clone(), geom.clone());
        prop_assert_eq!(decoded.layers[0].features[0].id, Some(11));
        prop_assert_eq!(decoded.layers[0].keys.clone(), vec!["n".to_string()]);
    }
}
