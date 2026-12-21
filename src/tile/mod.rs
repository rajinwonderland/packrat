//! Tile ids, buffered bounds, clipping, and quantization.
//!
//! Features arrive in EPSG:3857. [`crate::mvt::encode_tile`] clips them to the
//! buffered tile, quantizes, and encodes. This module does not query the index.

mod clip;
mod geom;
mod quantize;

pub(crate) use clip::{clip_geometry, BufferedRect};
pub use geom::{Coord, Feature, Geometry, Layer, Value};
pub(crate) use quantize::{quantize_geometry, QuantizedGeometry, TileCoord};

#[cfg(test)]
mod geo_props;

use crate::index::BBox;

/// Half the EPSG:3857 world width, in meters.
///
/// `ORIGIN * 2` is the full width. Tile bounds are derived from this constant.
pub const ORIGIN: f64 = 20_037_508.342_789_244;

/// Default tile extent in integer units.
pub const DEFAULT_EXTENT: u32 = 4096;

/// Default buffer on each side, in extent units.
pub const DEFAULT_BUFFER: u32 = 64;

/// Largest zoom accepted by [`TileId::validate`].
///
/// `2^z` must fit in the `u32` tile column and row.
pub const MAX_ZOOM: u8 = 30;

/// A Web Mercator tile address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileId {
    /// Zoom level.
    pub z: u8,
    /// Column, `0 .. 2^z`.
    pub x: u32,
    /// Row, `0 .. 2^z`, origin at the top.
    pub y: u32,
}

/// Errors from validating a [`TileId`] or [`TileOptions`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileError {
    /// `z` is greater than [`MAX_ZOOM`].
    ZoomTooHigh {
        /// Rejected zoom.
        z: u8,
    },
    /// `x` or `y` is outside `0 .. 2^z`.
    TileOutOfRange {
        /// Zoom of the rejected tile.
        z: u8,
        /// Rejected column.
        x: u32,
        /// Rejected row.
        y: u32,
    },
    /// Extent was zero.
    ZeroExtent,
}

impl std::fmt::Display for TileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TileError::ZoomTooHigh { z } => write!(f, "zoom {z} is greater than {MAX_ZOOM}"),
            TileError::TileOutOfRange { z, x, y } => {
                write!(f, "tile {z}/{x}/{y} is outside 0..2^{z}")
            }
            TileError::ZeroExtent => write!(f, "extent must be greater than 0"),
        }
    }
}

impl std::error::Error for TileError {}

/// Extent and buffer used when clipping and encoding a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileOptions {
    /// Integer grid size of the unbuffered tile. Default [`DEFAULT_EXTENT`].
    pub extent: u32,
    /// Buffer on each side, in extent units. Default [`DEFAULT_BUFFER`].
    pub buffer: u32,
}

impl Default for TileOptions {
    fn default() -> Self {
        Self {
            extent: DEFAULT_EXTENT,
            buffer: DEFAULT_BUFFER,
        }
    }
}

impl TileOptions {
    /// Reject a zero extent.
    ///
    /// # Errors
    ///
    /// Returns [`TileError::ZeroExtent`] when `extent` is 0.
    pub fn validate(self) -> Result<Self, TileError> {
        if self.extent == 0 {
            Err(TileError::ZeroExtent)
        } else {
            Ok(self)
        }
    }
}

impl TileId {
    /// Create a tile id. Does not validate range.
    pub fn new(z: u8, x: u32, y: u32) -> Self {
        Self { z, x, y }
    }

    /// Check that `z`, `x`, and `y` name a real tile.
    ///
    /// # Errors
    ///
    /// - [`TileError::ZoomTooHigh`] when `z > 30`
    /// - [`TileError::TileOutOfRange`] when `x` or `y` is `>= 2^z`
    pub fn validate(self) -> Result<Self, TileError> {
        if self.z > MAX_ZOOM {
            return Err(TileError::ZoomTooHigh { z: self.z });
        }
        let n = 1u32 << self.z;
        if self.x >= n || self.y >= n {
            return Err(TileError::TileOutOfRange {
                z: self.z,
                x: self.x,
                y: self.y,
            });
        }
        Ok(self)
    }
}

/// Unbuffered EPSG:3857 bounds of `tile`.
///
/// `y` increases north. The returned box is closed.
///
/// # Errors
///
/// Returns [`TileError`] when `tile` is out of range. See [`TileId::validate`].
///
/// # Complexity
///
/// `O(1)`.
pub fn tile_bounds(tile: TileId) -> Result<BBox, TileError> {
    let tile = tile.validate()?;
    let n = f64::from(1u32 << tile.z);
    let size = (ORIGIN * 2.0) / n;
    let min_x = -ORIGIN + f64::from(tile.x) * size;
    let max_y = ORIGIN - f64::from(tile.y) * size;
    Ok(BBox::new(min_x, max_y - size, min_x + size, max_y))
}

/// Tile bounds expanded by the buffer, in EPSG:3857.
///
/// The buffer in meters is `buffer / extent * tile_width`. The edge is part of
/// the buffered tile.
///
/// # Errors
///
/// Returns [`TileError`] for a bad tile id or a zero extent.
///
/// # Complexity
///
/// `O(1)`.
pub fn buffered_bounds(tile: TileId, options: TileOptions) -> Result<BBox, TileError> {
    let options = options.validate()?;
    let bounds = tile_bounds(tile)?;
    let pad = buffer_meters(bounds, options);
    Ok(BBox::new(
        bounds.min_x - pad,
        bounds.min_y - pad,
        bounds.max_x + pad,
        bounds.max_y + pad,
    ))
}

pub(crate) fn buffer_meters(bounds: BBox, options: TileOptions) -> f64 {
    let width = bounds.max_x - bounds.min_x;
    f64::from(options.buffer) / f64::from(options.extent) * width
}
