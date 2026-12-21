//! Packrat: a vector tile server with a hand-built spatial index.
//!
//! The crate exposes the Hilbert-packed R-tree and the MVT tile encoder.
//! HTTP serving is planned.
//!
//! # Example
//!
//! ```
//! use packrat::{BBox, PackedRTreeBuilder, QueryScratch};
//!
//! let mut builder = PackedRTreeBuilder::new();
//! builder.add(BBox::new(0.0, 0.0, 1.0, 1.0));
//! builder.add(BBox::new(10.0, 10.0, 11.0, 11.0));
//! let tree = builder.finish(None).expect("finite boxes");
//!
//! let hits: Vec<_> = tree.query(BBox::new(0.5, 0.5, 0.5, 0.5)).collect();
//! assert_eq!(hits, vec![0]);
//!
//! let mut scratch = QueryScratch::new();
//! let mut from_with = Vec::new();
//! tree.query_with(BBox::new(0.5, 0.5, 0.5, 0.5), &mut scratch, |id| {
//!     from_with.push(id);
//! });
//! assert_eq!(from_with, hits);
//! ```

#![warn(missing_docs)]

pub mod index;
pub mod mvt;
pub mod tile;

pub use index::{
    hilbert_xy, BBox, BuildError, ItemId, PackedRTree, PackedRTreeBuilder, QueryIter, QueryScratch,
    DEFAULT_NODE_SIZE,
};
pub use mvt::{encode_tile, EncodeError};
pub use tile::{
    buffered_bounds, tile_bounds, Coord, Feature, Geometry, Layer, TileError, TileId, TileOptions,
    Value, DEFAULT_BUFFER, DEFAULT_EXTENT, MAX_ZOOM, ORIGIN,
};
