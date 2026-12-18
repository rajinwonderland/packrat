//! Flatbush-style Hilbert-packed R-tree over axis-aligned boxes.
//!
//! Build with [`PackedRTreeBuilder`], query with [`PackedRTree::query`] (lazy
//! iterator) or [`PackedRTree::query_with`] (reused [`QueryScratch`]). The
//! planned tile pipeline will use `query_with`.

use std::fmt;

use crate::index::hilbert::hilbert_xy;

/// Default number of children (or leaf items) per node.
///
/// Kept at 16 until milestone 4 retunes on OSM tile-shaped queries.
pub const DEFAULT_NODE_SIZE: usize = 16;

/// Stable identifier returned by [`PackedRTreeBuilder::add`] and from queries.
///
/// Values are assigned in insertion order starting at `0`.
pub type ItemId = usize;

/// Axis-aligned bounding box in 2D.
///
/// Coordinates are stored as `f64`. If a future representation uses lower
/// precision, minima must be rounded down and maxima rounded up so every
/// stored box still contains the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    /// Minimum x (inclusive).
    pub min_x: f64,
    /// Minimum y (inclusive).
    pub min_y: f64,
    /// Maximum x (inclusive).
    pub max_x: f64,
    /// Maximum y (inclusive).
    pub max_y: f64,
}

impl BBox {
    /// Create a box. Does not validate finiteness or ordering.
    ///
    /// Prefer validating through [`PackedRTreeBuilder::finish`], which rejects
    /// NaN and infinities.
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// Closed-interval AABB overlap.
    ///
    /// Returns true when the boxes share any point, including an edge or a
    /// single corner. Uses exact `f64` comparisons (no epsilon).
    ///
    /// Predicate:
    /// `a.min_x <= b.max_x && b.min_x <= a.max_x` (and the same for `y`).
    #[inline]
    pub fn intersects(&self, other: &BBox) -> bool {
        self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }

    /// True when every coordinate is finite.
    #[inline]
    pub fn is_finite(&self) -> bool {
        self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
    }

    #[inline]
    fn center_x(&self) -> f64 {
        self.min_x * 0.5 + self.max_x * 0.5
    }

    #[inline]
    fn center_y(&self) -> f64 {
        self.min_y * 0.5 + self.max_y * 0.5
    }

    #[inline]
    fn expand(&mut self, other: &BBox) {
        self.min_x = self.min_x.min(other.min_x);
        self.min_y = self.min_y.min(other.min_y);
        self.max_x = self.max_x.max(other.max_x);
        self.max_y = self.max_y.max(other.max_y);
    }
}

/// Errors from validating items during [`PackedRTreeBuilder::finish`].
#[derive(Clone, Debug, PartialEq)]
pub enum BuildError {
    /// An item bbox contained NaN or infinite coordinates.
    NonFiniteCoordinates {
        /// Insertion index of the bad item.
        index: ItemId,
    },
    /// `node_size` was zero.
    InvalidNodeSize {
        /// The rejected node size.
        node_size: usize,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::NonFiniteCoordinates { index } => {
                write!(f, "item {index} has non-finite bbox coordinates")
            }
            BuildError::InvalidNodeSize { node_size } => {
                write!(f, "node_size must be >= 1, got {node_size}")
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// Accumulates bboxes and builds a [`PackedRTree`].
#[derive(Clone, Debug, Default)]
pub struct PackedRTreeBuilder {
    items: Vec<BBox>,
}

impl PackedRTreeBuilder {
    /// Create an empty builder.
    ///
    /// # Example
    ///
    /// ```
    /// use packrat::{BBox, PackedRTreeBuilder};
    ///
    /// let mut b = PackedRTreeBuilder::new();
    /// let id = b.add(BBox::new(0.0, 0.0, 1.0, 1.0));
    /// assert_eq!(id, 0);
    /// let tree = b.finish(None).unwrap();
    /// assert_eq!(tree.len(), 1);
    /// ```
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Create a builder with room for `capacity` items.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
        }
    }

    /// Append a bbox and return its [`ItemId`] (insertion order).
    ///
    /// Coordinates are not validated here. [`Self::finish`] rejects NaN and
    /// infinities.
    ///
    /// # Complexity
    ///
    /// Amortized `O(1)`.
    pub fn add(&mut self, bbox: BBox) -> ItemId {
        let id = self.items.len();
        self.items.push(bbox);
        id
    }

    /// Number of items added so far.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True when no items have been added.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Build a packed R-tree.
    ///
    /// `node_size` defaults to [`DEFAULT_NODE_SIZE`] when `None`. Must be `>= 1`.
    ///
    /// # Errors
    ///
    /// - [`BuildError::InvalidNodeSize`] if `node_size` is `Some(0)`
    /// - [`BuildError::NonFiniteCoordinates`] if any item has NaN or infinite
    ///   coordinates (index is the insertion id)
    ///
    /// # Complexity
    ///
    /// `O(n log n)` for the Hilbert sort, then `O(n)` to pack leaves and
    /// parents.
    pub fn finish(self, node_size: Option<usize>) -> Result<PackedRTree, BuildError> {
        let node_size = node_size.unwrap_or(DEFAULT_NODE_SIZE);
        if node_size == 0 {
            return Err(BuildError::InvalidNodeSize { node_size });
        }

        for (index, bbox) in self.items.iter().enumerate() {
            if !bbox.is_finite() {
                return Err(BuildError::NonFiniteCoordinates { index });
            }
        }

        Ok(PackedRTree::build(self.items, node_size))
    }
}

/// Flat-array Hilbert-packed R-tree.
///
/// Nodes are stored level-by-level starting at the leaves. Each node holds up
/// to `node_size` children (or leaf items). Upper levels are built bottom-up
/// from Hilbert-sorted leaves.
///
/// Box coordinates are interleaved in [`Self`]'s `boxes` buffer as
/// `[min_x, min_y, max_x, max_y]` per node.
#[derive(Clone, Debug)]
pub struct PackedRTree {
    node_size: usize,
    num_items: usize,
    /// Exclusive end index (node index, not float index) for each level, leaf → root.
    level_bounds: Vec<usize>,
    /// Interleaved node boxes: 4 floats per node.
    boxes: Vec<f64>,
    /// Leaf nodes: item id. Internal nodes: index of first child node.
    indices: Vec<usize>,
}

impl PackedRTree {
    fn build(items: Vec<BBox>, node_size: usize) -> Self {
        let num_items = items.len();
        if num_items == 0 {
            return Self {
                node_size,
                num_items: 0,
                level_bounds: vec![0],
                boxes: Vec::new(),
                indices: Vec::new(),
            };
        }

        let mut extent = items[0];
        for bbox in &items[1..] {
            extent.expand(bbox);
        }

        let mut order: Vec<usize> = (0..num_items).collect();
        order.sort_by_cached_key(|&i| {
            let b = &items[i];
            hilbert_xy(b.center_x(), b.center_y(), &extent)
        });

        // Flatbush layout: one node slot per item at the leaf level, then
        // packed parent nodes above. level_bounds[i] is the exclusive end
        // index of level i (0 = leaves).
        let (num_nodes, level_bounds) = compute_levels(num_items, node_size);

        let mut boxes = vec![0.0; num_nodes * 4];
        let mut indices = vec![0usize; num_nodes];

        // Fill leaf slots in Hilbert order.
        for (pos, &item_id) in order.iter().enumerate() {
            let b = items[item_id];
            let o = pos * 4;
            boxes[o] = b.min_x;
            boxes[o + 1] = b.min_y;
            boxes[o + 2] = b.max_x;
            boxes[o + 3] = b.max_y;
            indices[pos] = item_id;
        }

        // Bottom-up: each parent unions up to node_size children.
        let mut level_start = 0usize;
        for &level_end in &level_bounds[..level_bounds.len().saturating_sub(1)] {
            let mut parent = level_end;
            let mut i = level_start;
            while i < level_end {
                let chunk_end = (i + node_size).min(level_end);
                let base = i * 4;
                let mut node = BBox {
                    min_x: boxes[base],
                    min_y: boxes[base + 1],
                    max_x: boxes[base + 2],
                    max_y: boxes[base + 3],
                };
                for j in (i + 1)..chunk_end {
                    let o = j * 4;
                    node.expand(&BBox {
                        min_x: boxes[o],
                        min_y: boxes[o + 1],
                        max_x: boxes[o + 2],
                        max_y: boxes[o + 3],
                    });
                }
                let po = parent * 4;
                boxes[po] = node.min_x;
                boxes[po + 1] = node.min_y;
                boxes[po + 2] = node.max_x;
                boxes[po + 3] = node.max_y;
                indices[parent] = i; // first child
                parent += 1;
                i = chunk_end;
            }
            level_start = level_end;
        }

        Self {
            node_size,
            num_items,
            level_bounds,
            boxes,
            indices,
        }
    }

    /// Number of indexed items.
    pub fn len(&self) -> usize {
        self.num_items
    }

    /// True when the tree has no items.
    pub fn is_empty(&self) -> bool {
        self.num_items == 0
    }

    /// Node size used when packing.
    pub fn node_size(&self) -> usize {
        self.node_size
    }

    /// Query items whose bboxes intersect `bbox`.
    ///
    /// Overlap uses **closed intervals**: a hit occurs when
    /// `query.min_x <= item.max_x && item.min_x <= query.max_x` (and the same
    /// for `y`). Sharing only an edge or a corner counts. Comparisons are
    /// exact `f64` equality/order checks with no epsilon.
    ///
    /// Degenerate query boxes (points, zero-width or zero-height segments) are
    /// valid. Inverted query boxes (`min > max` on an axis) yield no hits
    /// against finite, ordered item boxes.
    ///
    /// Results are not ordered. The scan uses an explicit stack; it does not
    /// recurse. Prefer [`Self::query_with`] when issuing many queries to reuse
    /// the traversal stack.
    ///
    /// # Errors
    ///
    /// This method does not fail. Invalid (non-finite) items are rejected at
    /// [`PackedRTreeBuilder::finish`].
    ///
    /// # Complexity
    ///
    /// Typical `O(log n + k)` for fanout [`DEFAULT_NODE_SIZE`]. Worst case
    /// `O(n)` when every item overlaps the query. Each call allocates a fresh
    /// [`QueryScratch`].
    ///
    /// # Example
    ///
    /// ```
    /// use packrat::{BBox, PackedRTreeBuilder};
    ///
    /// let mut b = PackedRTreeBuilder::new();
    /// b.add(BBox::new(0.0, 0.0, 1.0, 1.0));
    /// let tree = b.finish(None).unwrap();
    /// // Shared edge counts as a hit.
    /// assert_eq!(tree.query(BBox::new(1.0, 0.0, 2.0, 1.0)).count(), 1);
    /// ```
    pub fn query(&self, bbox: BBox) -> QueryIter<'_> {
        QueryIter::new(self, bbox)
    }

    /// Query intersecting items, invoking `f` for each hit.
    ///
    /// Same closed-interval contract as [`Self::query`]. Reuses `scratch` for
    /// the traversal stack so callers can avoid per-query allocation.
    ///
    /// # Errors
    ///
    /// This method does not fail.
    ///
    /// # Complexity
    ///
    /// Same as [`Self::query`], without per-call stack allocation when
    /// `scratch` is reused across queries.
    ///
    /// # Example
    ///
    /// ```
    /// use packrat::{BBox, PackedRTreeBuilder, QueryScratch};
    ///
    /// let mut b = PackedRTreeBuilder::new();
    /// b.add(BBox::new(0.0, 0.0, 1.0, 1.0));
    /// let tree = b.finish(None).unwrap();
    /// let mut scratch = QueryScratch::with_capacity(16);
    /// let mut hits = Vec::new();
    /// tree.query_with(BBox::new(0.5, 0.5, 0.5, 0.5), &mut scratch, |id| {
    ///     hits.push(id);
    /// });
    /// assert_eq!(hits, vec![0]);
    /// ```
    pub fn query_with(&self, bbox: BBox, scratch: &mut QueryScratch, mut f: impl FnMut(ItemId)) {
        self.start_query(scratch);
        while let Some(id) = self.poll_query(scratch, bbox) {
            f(id);
        }
    }

    fn start_query(&self, scratch: &mut QueryScratch) {
        scratch.stack.clear();
        scratch.levels.clear();
        if self.num_items > 0 {
            let root = self.boxes.len() / 4 - 1;
            scratch.stack.push(root);
            scratch.levels.push((self.level_bounds.len() - 1) as u8);
        }
    }

    /// Advance the shared stack machine by one hit (or exhaustion).
    fn poll_query(&self, scratch: &mut QueryScratch, bbox: BBox) -> Option<ItemId> {
        let leaf_end = self.level_bounds.first().copied().unwrap_or(0);
        while let Some(node) = scratch.stack.pop() {
            let level = scratch.levels.pop().expect("stack/levels stay paired");

            let o = node * 4;
            let node_chunk = &self.boxes[o..o + 4];
            // Closed AABB vs interleaved [min_x, min_y, max_x, max_y].
            if !(bbox.min_x <= node_chunk[2]
                && node_chunk[0] <= bbox.max_x
                && bbox.min_y <= node_chunk[3]
                && node_chunk[1] <= bbox.max_y)
            {
                continue;
            }

            if node < leaf_end {
                return Some(self.indices[node]);
            }

            let first = self.indices[node];
            let child_level = level - 1;
            // O(1): child level end from the level pushed with this node.
            let child_level_end = self.level_bounds[child_level as usize];
            let last = (first + self.node_size).min(child_level_end);
            let child_slice = &self.boxes[first * 4..last * 4];
            // Boxes are always stored as 4 f64s, so the tail must be empty.
            let (chunks, rest) = child_slice.as_chunks::<4>();
            debug_assert!(rest.is_empty());

            let mark = scratch.stack.len();
            for (i, chunk) in chunks.iter().enumerate() {
                if bbox.min_x <= chunk[2]
                    && chunk[0] <= bbox.max_x
                    && bbox.min_y <= chunk[3]
                    && chunk[1] <= bbox.max_y
                {
                    scratch.stack.push(first + i);
                    scratch.levels.push(child_level);
                }
            }
            scratch.stack[mark..].reverse();
            scratch.levels[mark..].reverse();
        }
        None
    }
}

fn compute_levels(num_items: usize, node_size: usize) -> (usize, Vec<usize>) {
    let mut level_bounds = Vec::new();
    let mut n = num_items;
    let mut total = 0usize;
    loop {
        total += n;
        level_bounds.push(total);
        if n <= 1 {
            break;
        }
        n = n.div_ceil(node_size);
    }
    (total, level_bounds)
}

/// Reusable traversal stack for [`PackedRTree::query_with`].
///
/// Opaque: holds pending node indices and their levels. Clear and refill on
/// each query. Prefer [`QueryScratch::with_capacity`] when the tree depth or
/// fanout is known roughly.
///
/// # Example
///
/// ```
/// use packrat::QueryScratch;
///
/// let scratch = QueryScratch::with_capacity(64);
/// let _ = scratch;
/// ```
#[derive(Clone, Debug, Default)]
pub struct QueryScratch {
    stack: Vec<usize>,
    /// Level index for each stacked node (0 = leaf). Kept in lockstep with `stack`.
    levels: Vec<u8>,
}

impl QueryScratch {
    /// Empty scratch with no preallocated capacity.
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            levels: Vec::new(),
        }
    }

    /// Scratch with room for `capacity` pending node indices.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            stack: Vec::with_capacity(capacity),
            levels: Vec::with_capacity(capacity),
        }
    }
}

/// Lazy iterator over item ids from [`PackedRTree::query`].
///
/// Shares the same stack-machine core as [`PackedRTree::query_with`].
/// Yields [`ItemId`] values. Not ordered.
pub struct QueryIter<'a> {
    tree: &'a PackedRTree,
    bbox: BBox,
    scratch: QueryScratch,
}

impl<'a> QueryIter<'a> {
    fn new(tree: &'a PackedRTree, bbox: BBox) -> Self {
        let mut scratch = QueryScratch::new();
        tree.start_query(&mut scratch);
        Self {
            tree,
            bbox,
            scratch,
        }
    }
}

impl Iterator for QueryIter<'_> {
    type Item = ItemId;

    fn next(&mut self) -> Option<Self::Item> {
        self.tree.poll_query(&mut self.scratch, self.bbox)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tree_queries_empty() {
        let tree = PackedRTreeBuilder::new().finish(None).unwrap();
        assert!(tree.is_empty());
        assert_eq!(tree.query(BBox::new(0.0, 0.0, 1.0, 1.0)).count(), 0);
    }

    #[test]
    fn single_item_hit_and_miss() {
        let mut b = PackedRTreeBuilder::new();
        let id = b.add(BBox::new(0.0, 0.0, 1.0, 1.0));
        let tree = b.finish(Some(16)).unwrap();
        assert_eq!(
            tree.query(BBox::new(0.5, 0.5, 0.5, 0.5))
                .collect::<Vec<_>>(),
            vec![id]
        );
        assert_eq!(tree.query(BBox::new(2.0, 2.0, 3.0, 3.0)).count(), 0);
    }

    #[test]
    fn edge_and_corner_contact_count() {
        let mut b = PackedRTreeBuilder::new();
        b.add(BBox::new(0.0, 0.0, 1.0, 1.0));
        let tree = b.finish(None).unwrap();
        // Shared edge
        assert_eq!(tree.query(BBox::new(1.0, 0.25, 2.0, 0.75)).count(), 1);
        // Shared corner
        assert_eq!(tree.query(BBox::new(1.0, 1.0, 2.0, 2.0)).count(), 1);
    }

    #[test]
    fn rejects_nan() {
        let mut b = PackedRTreeBuilder::new();
        b.add(BBox::new(f64::NAN, 0.0, 1.0, 1.0));
        assert!(matches!(
            b.finish(None),
            Err(BuildError::NonFiniteCoordinates { index: 0 })
        ));
    }

    #[test]
    fn rejects_zero_node_size() {
        let err = PackedRTreeBuilder::new().finish(Some(0)).unwrap_err();
        assert_eq!(err, BuildError::InvalidNodeSize { node_size: 0 });
    }

    #[test]
    fn intersects_predicate_closed() {
        let a = BBox::new(0.0, 0.0, 1.0, 1.0);
        let edge = BBox::new(1.0, 0.0, 2.0, 1.0);
        let corner = BBox::new(1.0, 1.0, 2.0, 2.0);
        let miss = BBox::new(1.0 + f64::EPSILON, 0.0, 2.0, 1.0);
        assert!(a.intersects(&edge));
        assert!(a.intersects(&corner));
        assert!(!a.intersects(&miss));
    }

    #[test]
    fn query_and_query_with_same_hits() {
        let mut b = PackedRTreeBuilder::new();
        for i in 0..64 {
            let x = f64::from(i);
            b.add(BBox::new(x, x, x + 1.0, x + 1.0));
        }
        let tree = b.finish(Some(8)).unwrap();
        let q = BBox::new(10.0, 10.0, 20.0, 20.0);

        let mut from_iter: Vec<_> = tree.query(q).collect();
        from_iter.sort_unstable();

        let mut from_with = Vec::new();
        let mut scratch = QueryScratch::with_capacity(64);
        tree.query_with(q, &mut scratch, |id| from_with.push(id));
        from_with.sort_unstable();

        assert_eq!(from_iter, from_with);
    }
}
