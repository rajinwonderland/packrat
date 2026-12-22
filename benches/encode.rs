//! Criterion bench: encode_tile on a synthetic dense z14 tile.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use packrat::{buffered_bounds, encode_tile, Coord, Feature, Geometry, Layer, TileId, TileOptions};

const POLYGONS: usize = 5_000;
const LINES: usize = 2_000;
const POINTS: usize = 1_000;

struct Lcg(u64);

impl Lcg {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn coord(&mut self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Coord {
        Coord::new(
            min_x + self.next_f64() * (max_x - min_x),
            min_y + self.next_f64() * (max_y - min_y),
        )
    }
}

fn dense_tile() -> (TileId, Vec<Feature>, Vec<Feature>, Vec<Feature>) {
    let tile = TileId::new(14, 2620, 6332);
    let bounds = buffered_bounds(tile, TileOptions::default()).expect("valid z14 tile");
    let mut rng = Lcg(0xC0FFEE);
    let span_x = bounds.max_x - bounds.min_x;
    let span_y = bounds.max_y - bounds.min_y;
    let poly_size = span_x * 0.01;

    let mut polygons = Vec::with_capacity(POLYGONS);
    for i in 0..POLYGONS {
        let origin = rng.coord(bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y);
        let ring = vec![
            origin,
            Coord::new(origin.x + poly_size, origin.y),
            Coord::new(origin.x + poly_size, origin.y + poly_size),
            Coord::new(origin.x, origin.y + poly_size),
            origin,
        ];
        polygons.push(Feature {
            id: Some(i as u64),
            geometry: Geometry::Polygon(vec![ring]),
            properties: vec![("kind".into(), packrat::Value::String("building".into()))],
        });
    }

    let mut lines = Vec::with_capacity(LINES);
    for i in 0..LINES {
        let a = rng.coord(bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y);
        let b = Coord::new(
            a.x + (rng.next_f64() - 0.5) * span_x * 0.05,
            a.y + (rng.next_f64() - 0.5) * span_y * 0.05,
        );
        lines.push(Feature {
            id: Some(i as u64),
            geometry: Geometry::LineString(vec![a, b]),
            properties: vec![("kind".into(), packrat::Value::String("road".into()))],
        });
    }

    let mut points = Vec::with_capacity(POINTS);
    for i in 0..POINTS {
        points.push(Feature {
            id: Some(i as u64),
            geometry: Geometry::Point(rng.coord(
                bounds.min_x,
                bounds.min_y,
                bounds.max_x,
                bounds.max_y,
            )),
            properties: vec![("kind".into(), packrat::Value::String("poi".into()))],
        });
    }

    (tile, polygons, lines, points)
}

fn bench_encode_dense_z14(c: &mut Criterion) {
    let (tile, polygons, lines, points) = dense_tile();
    let poly_refs: Vec<&Feature> = polygons.iter().collect();
    let line_refs: Vec<&Feature> = lines.iter().collect();
    let point_refs: Vec<&Feature> = points.iter().collect();
    let layers = [
        Layer::new("buildings", &poly_refs),
        Layer::new("roads", &line_refs),
        Layer::new("pois", &point_refs),
    ];
    let options = TileOptions::default();

    c.bench_function("encode_dense_z14", |b| {
        b.iter(|| {
            black_box(encode_tile(black_box(tile), black_box(&layers), options).expect("encode"))
        });
    });
}

criterion_group!(benches, bench_encode_dense_z14);
criterion_main!(benches);
