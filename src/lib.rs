//! Packrat: a vector tile server with a hand-built spatial index.
//!
//! Milestone 1 exposes the Hilbert-packed R-tree used for tile feature
//! lookup. Later milestones add MVT encoding and HTTP serving (planned).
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

pub use index::{
    hilbert_xy, BBox, BuildError, ItemId, PackedRTree, PackedRTreeBuilder, QueryIter,
    QueryScratch, DEFAULT_NODE_SIZE,
};
