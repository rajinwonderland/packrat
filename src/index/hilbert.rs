//! 2D Hilbert curve order keys for packing.
//!
//! Scales a point into a 16-bit grid per axis over an extent, then maps that
//! grid cell to a 32-bit Hilbert index used to sort leaves before packing.

use crate::index::BBox;

/// Grid resolution per axis: values map into `[0, 2^16)`.
const GRID: u32 = 1 << 16;
const GRID_MAX: u32 = GRID - 1;

/// Compute a 32-bit Hilbert order key for a point inside `extent`.
///
/// Each axis is scaled into a 16-bit grid over `extent`, then encoded with the
/// classic 2D Hilbert `xy2d` mapping. Points outside `extent` are clamped to
/// the grid edges. Degenerate extents (zero width and/or height) map that axis
/// to `0`.
///
/// # Errors
///
/// This function does not return a [`Result`]. Coordinates must be finite.
/// Callers that feed item centers from bboxes validated by
/// [`crate::PackedRTreeBuilder::finish`] already satisfy that.
///
/// # Complexity
///
/// `O(1)` (fixed 16 iterations of the Hilbert rotate step).
///
/// # Example
///
/// ```
/// use packrat::{hilbert_xy, BBox};
///
/// let extent = BBox::new(0.0, 0.0, 1.0, 1.0);
/// let a = hilbert_xy(0.0, 0.0, &extent);
/// let b = hilbert_xy(1.0, 1.0, &extent);
/// assert_ne!(a, b);
/// ```
pub fn hilbert_xy(x: f64, y: f64, extent: &BBox) -> u32 {
    debug_assert!(x.is_finite() && y.is_finite());
    debug_assert!(extent.is_finite());

    let gx = scale_axis(x, extent.min_x, extent.max_x);
    let gy = scale_axis(y, extent.min_y, extent.max_y);
    xy2d(gx, gy)
}

fn scale_axis(v: f64, min: f64, max: f64) -> u32 {
    let span = max - min;
    if span == 0.0 {
        return 0;
    }
    let t = ((v - min) / span).clamp(0.0, 1.0);
    (t * f64::from(GRID_MAX)) as u32
}

/// Hilbert index for coordinates in `[0, 2^16)`.
fn xy2d(mut x: u32, mut y: u32) -> u32 {
    let mut d = 0u32;
    let mut s = GRID / 2;
    while s > 0 {
        let rx = u32::from((x & s) != 0);
        let ry = u32::from((y & s) != 0);
        d += s * s * ((3 * rx) ^ ry);
        rot(s, &mut x, &mut y, rx, ry);
        s /= 2;
    }
    d
}

fn rot(n: u32, x: &mut u32, y: &mut u32, rx: u32, ry: u32) {
    if ry == 0 {
        if rx == 1 {
            *x = n.wrapping_sub(1).wrapping_sub(*x);
            *y = n.wrapping_sub(1).wrapping_sub(*y);
        }
        std::mem::swap(x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_extent() -> BBox {
        BBox {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 1.0,
            max_y: 1.0,
        }
    }

    #[test]
    fn corners_are_distinct() {
        let e = unit_extent();
        let keys: Vec<u32> = [
            (0.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (1.0, 1.0),
        ]
        .into_iter()
        .map(|(x, y)| hilbert_xy(x, y, &e))
        .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 4, "corner keys should be unique: {keys:?}");
    }

    #[test]
    fn bottom_edge_is_locally_monotonic_in_hilbert_sense() {
        // Along the Hilbert-friendly bottom edge, consecutive samples should
        // not jump by more than a small number of grid cells in order space
        // relative to the full range. We only check that adjacent samples are
        // closer than opposite corners.
        let e = unit_extent();
        let a = hilbert_xy(0.0, 0.0, &e);
        let b = hilbert_xy(0.01, 0.0, &e);
        let far = hilbert_xy(1.0, 1.0, &e);
        let near = a.abs_diff(b);
        let distant = a.abs_diff(far);
        assert!(near < distant);
    }

    #[test]
    fn degenerate_extent_maps_to_zero() {
        let e = BBox {
            min_x: 3.0,
            min_y: 5.0,
            max_x: 3.0,
            max_y: 5.0,
        };
        assert_eq!(hilbert_xy(3.0, 5.0, &e), 0);
    }

    #[test]
    fn clamps_outside_extent() {
        let e = unit_extent();
        assert_eq!(hilbert_xy(-10.0, 0.5, &e), hilbert_xy(0.0, 0.5, &e));
        assert_eq!(hilbert_xy(10.0, 0.5, &e), hilbert_xy(1.0, 0.5, &e));
    }
}
