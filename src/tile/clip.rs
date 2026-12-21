//! Clip geometries to the buffered tile rectangle.

use super::geom::{Coord, Geometry};

/// Axis-aligned clip rectangle in EPSG:3857. Edges are inclusive.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BufferedRect {
    /// Minimum x.
    pub min_x: f64,
    /// Minimum y.
    pub min_y: f64,
    /// Maximum x.
    pub max_x: f64,
    /// Maximum y.
    pub max_y: f64,
}

impl BufferedRect {
    /// True when `p` is inside or on the edge.
    pub(crate) fn contains(self, p: Coord) -> bool {
        p.x >= self.min_x && p.x <= self.max_x && p.y >= self.min_y && p.y <= self.max_y
    }
}

/// Clip `geometry` to `rect`.
///
/// Polygons use Sutherland-Hodgman, lines use Liang-Barsky, and points are
/// kept when they lie inside or on the edge. A geometry that misses the
/// rectangle becomes `None`.
///
/// Sutherland-Hodgman returns one ring. A concave polygon cut into several
/// pieces is joined by edges that lie on the clip boundary.
pub(crate) fn clip_geometry(geometry: &Geometry, rect: BufferedRect) -> Option<Geometry> {
    match geometry {
        Geometry::Point(p) => rect.contains(*p).then_some(Geometry::Point(*p)),
        Geometry::MultiPoint(points) => {
            let kept: Vec<Coord> = points
                .iter()
                .copied()
                .filter(|p| rect.contains(*p))
                .collect();
            (!kept.is_empty()).then_some(Geometry::MultiPoint(kept))
        }
        Geometry::LineString(line) => {
            let parts = clip_line(line, rect);
            lines_to_geometry(parts)
        }
        Geometry::MultiLineString(lines) => {
            let mut parts = Vec::new();
            for line in lines {
                parts.extend(clip_line(line, rect));
            }
            lines_to_geometry(parts)
        }
        Geometry::Polygon(rings) => clip_polygon(rings, rect).map(Geometry::Polygon),
        Geometry::MultiPolygon(polys) => {
            let kept: Vec<Vec<Vec<Coord>>> = polys
                .iter()
                .filter_map(|rings| clip_polygon(rings, rect))
                .collect();
            (!kept.is_empty()).then_some(Geometry::MultiPolygon(kept))
        }
    }
}

fn lines_to_geometry(mut parts: Vec<Vec<Coord>>) -> Option<Geometry> {
    match parts.len() {
        0 => None,
        1 => Some(Geometry::LineString(parts.swap_remove(0))),
        _ => Some(Geometry::MultiLineString(parts)),
    }
}

fn strip_close(ring: &[Coord]) -> &[Coord] {
    if ring.len() >= 2 && ring[0] == ring[ring.len() - 1] {
        &ring[..ring.len() - 1]
    } else {
        ring
    }
}

fn clip_polygon(rings: &[Vec<Coord>], rect: BufferedRect) -> Option<Vec<Vec<Coord>>> {
    let exterior = rings.first()?;
    let clipped_ext = clip_ring(strip_close(exterior), rect);
    if clipped_ext.len() < 3 {
        return None;
    }
    let mut out = vec![clipped_ext];
    for hole in rings.iter().skip(1) {
        let clipped = clip_ring(strip_close(hole), rect);
        if clipped.len() >= 3 {
            out.push(clipped);
        }
    }
    Some(out)
}

/// Sutherland-Hodgman clip of one ring against `rect`.
fn clip_ring(ring: &[Coord], rect: BufferedRect) -> Vec<Coord> {
    if ring.is_empty() {
        return Vec::new();
    }
    let mut current = ring.to_vec();
    current = clip_edge(
        &current,
        |p| p.x >= rect.min_x,
        |a, b| intersect_vertical(a, b, rect.min_x),
    );
    current = clip_edge(
        &current,
        |p| p.x <= rect.max_x,
        |a, b| intersect_vertical(a, b, rect.max_x),
    );
    current = clip_edge(
        &current,
        |p| p.y >= rect.min_y,
        |a, b| intersect_horizontal(a, b, rect.min_y),
    );
    current = clip_edge(
        &current,
        |p| p.y <= rect.max_y,
        |a, b| intersect_horizontal(a, b, rect.max_y),
    );
    current
}

fn clip_edge(
    input: &[Coord],
    inside: impl Fn(Coord) -> bool,
    intersect: impl Fn(Coord, Coord) -> Coord,
) -> Vec<Coord> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut prev = input[input.len() - 1];
    let mut prev_in = inside(prev);
    for &cur in input {
        let cur_in = inside(cur);
        if cur_in {
            if !prev_in {
                out.push(intersect(prev, cur));
            }
            out.push(cur);
        } else if prev_in {
            out.push(intersect(prev, cur));
        }
        prev = cur;
        prev_in = cur_in;
    }
    out
}

fn intersect_vertical(a: Coord, b: Coord, x: f64) -> Coord {
    let dx = b.x - a.x;
    if dx == 0.0 {
        return Coord::new(x, a.y);
    }
    let t = (x - a.x) / dx;
    Coord::new(x, a.y + t * (b.y - a.y))
}

fn intersect_horizontal(a: Coord, b: Coord, y: f64) -> Coord {
    let dy = b.y - a.y;
    if dy == 0.0 {
        return Coord::new(a.x, y);
    }
    let t = (y - a.y) / dy;
    Coord::new(a.x + t * (b.x - a.x), y)
}

fn clip_line(line: &[Coord], rect: BufferedRect) -> Vec<Vec<Coord>> {
    let mut parts = Vec::new();
    let mut current: Vec<Coord> = Vec::new();
    for pair in line.windows(2) {
        let Some((a, b)) = clip_segment(pair[0], pair[1], rect) else {
            if current.len() >= 2 {
                parts.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
            continue;
        };
        if current.is_empty() {
            current.push(a);
            current.push(b);
        } else if current.last() == Some(&a) {
            current.push(b);
        } else {
            if current.len() >= 2 {
                parts.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
            current.push(a);
            current.push(b);
        }
    }
    if current.len() >= 2 {
        parts.push(current);
    }
    parts
}

/// Liang-Barsky clip of one segment. `None` when the segment misses `rect`.
fn clip_segment(a: Coord, b: Coord, rect: BufferedRect) -> Option<(Coord, Coord)> {
    let mut t0 = 0.0;
    let mut t1 = 1.0;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let checks = [
        (-dx, a.x - rect.min_x),
        (dx, rect.max_x - a.x),
        (-dy, a.y - rect.min_y),
        (dy, rect.max_y - a.y),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return None;
                }
                if t > t0 {
                    t0 = t;
                }
            } else {
                if t < t0 {
                    return None;
                }
                if t < t1 {
                    t1 = t;
                }
            }
        }
    }
    Some((
        Coord::new(a.x + t0 * dx, a.y + t0 * dy),
        Coord::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}
