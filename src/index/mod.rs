//! Hilbert-packed R-tree (Flatbush-style) for axis-aligned bounding boxes.
//!
//! [`hilbert`] provides 16-bit-per-axis Hilbert order keys.
//! [`PackedRTreeBuilder`], [`PackedRTree::query`], and
//! [`PackedRTree::query_with`] are the packing and query surface.
//!
//! # Closed intervals
//!
//! Query overlap is closed on every edge. Sharing only a corner counts as a
//! hit. See [`BBox::intersects`] and the docs on [`PackedRTree::query`].

pub mod hilbert;
mod packed;

pub use hilbert::hilbert_xy;
pub use packed::{
    BBox, BuildError, ItemId, PackedRTree, PackedRTreeBuilder, QueryIter, QueryScratch,
    DEFAULT_NODE_SIZE,
};
