//! Packrat: a vector tile server with a hand-built spatial index.
//!
//! Milestone 1 exposes the Hilbert-packed R-tree used for tile feature
//! lookup. Later milestones add MVT encoding and HTTP serving.

#![deny(missing_docs)]

pub mod index;

pub use index::{
    hilbert_xy, BBox, BuildError, ItemId, PackedRTree, PackedRTreeBuilder, QueryIter,
    QueryScratch, DEFAULT_NODE_SIZE,
};
