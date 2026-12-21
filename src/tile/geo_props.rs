//! Clip area and length against geo boolean-ops intersection.

use geo::{
    Area, BooleanOps, ConvexHull, Euclidean, Length, LineString, MultiLineString, MultiPoint,
    Point, Polygon,
};
use proptest::prelude::*;

use super::clip::{clip_geometry, BufferedRect};
use super::geom::{Coord, Geometry};
use super::{buffered_bounds, tile_bounds, TileId, TileOptions};

fn tile() -> TileId {
    TileId::new(4, 8, 8)
}

fn options() -> TileOptions {
    TileOptions::default()
}

fn rect() -> BufferedRect {
    let b = buffered_bounds(tile(), options()).unwrap();
    BufferedRect {
        min_x: b.min_x,
        min_y: b.min_y,
        max_x: b.max_x,
        max_y: b.max_y,
    }
}

fn rect_area() -> f64 {
    let b = buffered_bounds(tile(), options()).unwrap();
    (b.max_x - b.min_x) * (b.max_y - b.min_y)
}

fn rect_width() -> f64 {
    let b = buffered_bounds(tile(), options()).unwrap();
    b.max_x - b.min_x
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

fn strip_close(ring: &[Coord]) -> &[Coord] {
    if ring.len() >= 2 && ring[0] == ring[ring.len() - 1] {
        &ring[..ring.len() - 1]
    } else {
        ring
    }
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

fn line_length(line: &[Coord]) -> f64 {
    line.windows(2)
        .map(|w| {
            let dx = w[1].x - w[0].x;
            let dy = w[1].y - w[0].y;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

fn to_local(p: Coord) -> Coord {
    let b = tile_bounds(tile()).unwrap();
    Coord::new(p.x - b.min_x, p.y - b.min_y)
}

fn to_geo_polygon(rings: &[Vec<Coord>]) -> Polygon<f64> {
    let mut exterior: Vec<(f64, f64)> = strip_close(&rings[0])
        .iter()
        .map(|p| {
            let local = to_local(*p);
            (local.x, local.y)
        })
        .collect();
    if exterior.first() != exterior.last() {
        exterior.push(exterior[0]);
    }
    Polygon::new(LineString::from(exterior), vec![])
}

fn rect_polygon() -> Polygon<f64> {
    let b = buffered_bounds(tile(), options()).unwrap();
    let min = to_local(Coord::new(b.min_x, b.min_y));
    let max = to_local(Coord::new(b.max_x, b.max_y));
    Polygon::new(
        LineString::from(vec![
            (min.x, min.y),
            (max.x, min.y),
            (max.x, max.y),
            (min.x, max.y),
            (min.x, min.y),
        ]),
        vec![],
    )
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

proptest! {
    #[test]
    fn clipped_polygon_area_matches_geo(rings in simple_polygon()) {
        let geom = Geometry::Polygon(rings.clone());
        let got = match clip_geometry(&geom, rect()) {
            Some(Geometry::Polygon(r)) => polygon_area(&r),
            Some(_) => panic!("polygon clip produced a non-polygon"),
            None => 0.0,
        };
        let expected = to_geo_polygon(&rings)
            .intersection(&rect_polygon())
            .unsigned_area();
        // geo BooleanOps snaps to an integer grid, so a 1e-9 relative check
        // against the clipped feature fails on correct clips. 1e-6 of the
        // buffered rectangle area is larger than that snap and still small
        // next to the tile.
        let tol = 1e-6 * rect_area();
        prop_assert!(
            (got - expected).abs() <= tol,
            "clipped area {got} vs geo {expected}, tol {tol}"
        );
    }

    #[test]
    fn clipped_line_length_matches_geo(line in line()) {
        let geom = Geometry::LineString(line.clone());
        let got = match clip_geometry(&geom, rect()) {
            Some(Geometry::LineString(l)) => line_length(&l),
            Some(Geometry::MultiLineString(lines)) => lines.iter().map(|l| line_length(l)).sum(),
            Some(_) => panic!("line clip produced a non-line"),
            None => 0.0,
        };
        let mls = MultiLineString::new(vec![LineString::from(
            line.iter()
                .map(|p| {
                    let local = to_local(*p);
                    (local.x, local.y)
                })
                .collect::<Vec<_>>(),
        )]);
        let expected: f64 = rect_polygon()
            .clip(&mls, false)
            .iter()
            .map(|part| Euclidean.length(part))
            .sum();
        // Same reason as the polygon check: geo snaps. The length analogue of
        // 1e-6 of rectangle area is 1e-6 of the rectangle width.
        let tol = 1e-6 * rect_width();
        prop_assert!(
            (got - expected).abs() <= tol,
            "clipped length {got} vs geo {expected}, tol {tol}"
        );
    }
}
