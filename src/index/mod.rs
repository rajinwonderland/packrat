//! Hilbert-packed R-tree (Flatbush-style) for axis-aligned bounding boxes.

mod hilbert;
mod packed;

pub use hilbert::hilbert_xy;
pub use packed::{
    BBox, BuildError, ItemId, PackedRTree, PackedRTreeBuilder, QueryIter, QueryScratch,
    DEFAULT_NODE_SIZE,
};
