//! Quantize clipped geometry onto the tile grid and enforce ring rules.

use super::geom::Coord;
use super::TileOptions;
use crate::index::BBox;

/// Integer tile coordinate. Origin is the top-left of the unbuffered tile.
///
/// Buffer coordinates may be negative or greater than the extent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TileCoord {
    /// Column, y down.
    pub x: i32,
    /// Row, y down.
    pub y: i32,
}

/// Geometry after clip, quantization, dedup, and winding repair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum QuantizedGeometry {
    /// One or more points. A single point is a one-element multipoint.
    Points(Vec<TileCoord>),
    /// One or more lines, each with at least two distinct points.
    Lines(Vec<Vec<TileCoord>>),
    /// Polygons. Each polygon is rings, exterior first. Rings omit the closing vertex.
    Polygons(Vec<Vec<Vec<TileCoord>>>),
}

/// Quantize a clipped geometry.
///
/// Rounding is `f64::round` of `(x - min_x) / width * extent` and
/// `(max_y - y) / height * extent`, measured from the unbuffered tile origin.
/// Consecutive duplicate points are dropped. A ring is dropped when it has
/// fewer than 3 distinct points or its shoelace sum in `i64` is zero.
/// Exteriors are reversed to positive area and holes to negative area, in
/// tile coordinates with y down.
///
/// Returns `None` when nothing encodable remains.
pub(crate) fn quantize_geometry(
    geometry: &super::Geometry,
    tile_bounds: BBox,
    options: TileOptions,
) -> Option<QuantizedGeometry> {
    match geometry {
        super::Geometry::Point(p) => Some(QuantizedGeometry::Points(vec![quantize_point(
            *p,
            tile_bounds,
            options,
        )])),
        super::Geometry::MultiPoint(points) => {
            let pts: Vec<TileCoord> = points
                .iter()
                .map(|p| quantize_point(*p, tile_bounds, options))
                .collect();
            (!pts.is_empty()).then_some(QuantizedGeometry::Points(pts))
        }
        super::Geometry::LineString(line) => {
            let lines = quantize_lines(std::slice::from_ref(line), tile_bounds, options);
            (!lines.is_empty()).then_some(QuantizedGeometry::Lines(lines))
        }
        super::Geometry::MultiLineString(lines) => {
            let lines = quantize_lines(lines, tile_bounds, options);
            (!lines.is_empty()).then_some(QuantizedGeometry::Lines(lines))
        }
        super::Geometry::Polygon(rings) => {
            let poly = quantize_polygon(rings, tile_bounds, options)?;
            Some(QuantizedGeometry::Polygons(vec![poly]))
        }
        super::Geometry::MultiPolygon(polys) => {
            let kept: Vec<Vec<Vec<TileCoord>>> = polys
                .iter()
                .filter_map(|rings| quantize_polygon(rings, tile_bounds, options))
                .collect();
            (!kept.is_empty()).then_some(QuantizedGeometry::Polygons(kept))
        }
    }
}

fn quantize_point(p: Coord, bounds: BBox, options: TileOptions) -> TileCoord {
    let width = bounds.max_x - bounds.min_x;
    let height = bounds.max_y - bounds.min_y;
    let extent = f64::from(options.extent);
    let x = ((p.x - bounds.min_x) / width * extent).round() as i32;
    let y = ((bounds.max_y - p.y) / height * extent).round() as i32;
    TileCoord { x, y }
}

fn dedup(points: &[TileCoord]) -> Vec<TileCoord> {
    let mut out = Vec::with_capacity(points.len());
    for &p in points {
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    if out.len() >= 2 && out.first() == out.last() {
        out.pop();
    }
    out
}

fn distinct_count(points: &[TileCoord]) -> usize {
    let mut n = 0;
    for (i, p) in points.iter().enumerate() {
        if !points[..i].contains(p) {
            n += 1;
        }
    }
    n
}

fn quantize_lines(lines: &[Vec<Coord>], bounds: BBox, options: TileOptions) -> Vec<Vec<TileCoord>> {
    let mut out = Vec::new();
    for line in lines {
        let pts: Vec<TileCoord> = line
            .iter()
            .map(|p| quantize_point(*p, bounds, options))
            .collect();
        let pts = dedup(&pts);
        if pts.len() >= 2 {
            out.push(pts);
        }
    }
    out
}

fn quantize_polygon(
    rings: &[Vec<Coord>],
    bounds: BBox,
    options: TileOptions,
) -> Option<Vec<Vec<TileCoord>>> {
    let mut out = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        let pts: Vec<TileCoord> = ring
            .iter()
            .map(|p| quantize_point(*p, bounds, options))
            .collect();
        let mut pts = dedup(&pts);
        if distinct_count(&pts) < 3 {
            if i == 0 {
                return None;
            }
            continue;
        }
        let area = shoelace(&pts);
        if area == 0 {
            if i == 0 {
                return None;
            }
            continue;
        }
        let want_positive = i == 0;
        if (area > 0) != want_positive {
            pts.reverse();
        }
        out.push(pts);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Shoelace sum in tile coordinates. Positive means clockwise when y points down.
///
/// The closing edge from the last vertex back to the first is included. The
/// stored ring does not repeat the first vertex.
pub(crate) fn shoelace(ring: &[TileCoord]) -> i64 {
    let mut sum = 0i64;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        sum += i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::BBox;
    use crate::tile::{Coord, Geometry, TileOptions};

    #[test]
    fn shoelace_is_positive_for_clockwise_y_down_ring() {
        let ring = [
            TileCoord { x: 0, y: 0 },
            TileCoord { x: 4, y: 0 },
            TileCoord { x: 4, y: 4 },
            TileCoord { x: 0, y: 4 },
        ];
        assert!(shoelace(&ring) > 0);
    }

    #[test]
    fn zero_area_ring_is_dropped() {
        let geometry = Geometry::Polygon(vec![vec![
            Coord::new(0.0, 0.0),
            Coord::new(1.0, 0.0),
            Coord::new(2.0, 0.0),
            Coord::new(0.0, 0.0),
        ]]);
        let bounds = BBox::new(0.0, 0.0, 16.0, 16.0);
        let options = TileOptions {
            extent: 16,
            buffer: 0,
        };
        assert!(quantize_geometry(&geometry, bounds, options).is_none());
    }
}
