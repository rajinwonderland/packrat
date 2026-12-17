# Index

Hilbert-packed R-tree used for tile feature lookup.

## Hilbert key

`hilbert_xy(x, y, extent)` scales each axis of a point into a 16-bit grid over `extent`, then runs the classic 2D Hilbert `xy2d` map to a 32-bit order key. Points outside the extent clamp to the grid edge. A zero-width or zero-height extent maps that axis to `0`.

Packing sorts items by the Hilbert key of each bbox center.

## Packing and level layout

Flatbush-style layout:

1. Sort items by Hilbert of center.
2. Write one leaf slot per item in that order.
3. Pack parents bottom-up. Each parent unions up to `node_size` children (default 16).
4. `level_bounds[i]` is the exclusive end node index of level `i` (0 = leaves).

## Interleaved box storage

Each node stores `[min_x, min_y, max_x, max_y]` contiguously in one `Vec<f64>`.

Per leaf item on a 64-bit host:

- 32 bytes box (`4 × f64`)
- 8 bytes leaf index (`ItemId` / first-child slot in `indices`)
- plus a share of internal nodes (about `1 / (node_size - 1)` parents per item)

So roughly **40 bytes** of leaf storage per item before counting upper levels.

## O(1) child range

`QueryScratch` keeps a node index and its level in lockstep. For an internal node at level `L`:

- `first = indices[node]`
- `child_level_end = level_bounds[L - 1]`
- `last = min(first + node_size, child_level_end)`

No scan over `level_bounds` on each pop.

## Query traversal

Explicit stack, no recursion. `query` and `query_with` share `start_query` / `poll_query`.

On each pop: test the node box, emit a leaf hit, or scan children with `chunks_exact(4)` and push only intersecting kids. The tile pipeline will call `query_with` with a reused scratch.

## Closed-interval contract

Two boxes hit when

`a.min_x <= b.max_x && b.min_x <= a.max_x` (and the same for `y`).

Edge and corner contact count. Comparisons are exact `f64` with no epsilon. I want tile buffers and touching neighbors to stay predictable, and the brute-force oracle uses the same predicate.

## NaN and infinity

`finish` rejects non-finite coordinates with `BuildError::NonFiniteCoordinates`. `node_size == 0` is `BuildError::InvalidNodeSize`.

## Complexity

- Build: `O(n log n)` Hilbert sort, then `O(n)` packing.
- Query: typical R-tree `O(log n + k)` with fanout `node_size`. Worst case still `O(n)` if every box overlaps the query.

## Node-size matrix

<!-- bench:node_size:start -->
Rendered from Criterion. 1M items. 256 seeded queries per set.
Small set targets about 1 hit. Medium set targets about 100 hits.
Measured means are printed by the bench harness at run time.

| Node size | Build | `query` small | `query_with` small | `query` medium | `query_with` medium |
| --- | --- | --- | --- | --- | --- |
| 4 | 68.075 ms (95% CI 67.456 ms .. 68.856 ms) | 66.80 µs (95% CI 64.73 µs .. 69.06 µs) | 42.20 µs (95% CI 40.68 µs .. 43.82 µs) | 511.54 µs (95% CI 502.38 µs .. 522.29 µs) | 489.44 µs (95% CI 469.61 µs .. 512.25 µs) |
| 8 | 66.291 ms (95% CI 66.036 ms .. 66.674 ms) | 83.11 µs (95% CI 81.23 µs .. 85.20 µs) | 70.05 µs (95% CI 66.26 µs .. 74.81 µs) | 487.22 µs (95% CI 475.73 µs .. 500.77 µs) | 403.84 µs (95% CI 401.55 µs .. 406.41 µs) |
| 16 | 66.392 ms (95% CI 65.839 ms .. 67.306 ms) | 126.81 µs (95% CI 110.92 µs .. 150.14 µs) | 100.42 µs (95% CI 89.67 µs .. 114.51 µs) | 487.40 µs (95% CI 479.15 µs .. 498.67 µs) | 442.22 µs (95% CI 423.13 µs .. 464.79 µs) |
| 32 | 65.744 ms (95% CI 65.472 ms .. 66.070 ms) | 110.07 µs (95% CI 106.04 µs .. 115.52 µs) | 93.44 µs (95% CI 91.60 µs .. 95.67 µs) | 512.53 µs (95% CI 499.76 µs .. 529.07 µs) | 415.74 µs (95% CI 409.28 µs .. 424.21 µs) |

| Baseline | Time |
| --- | --- |
| rstar small | 81.62 µs (95% CI 80.02 µs .. 83.80 µs) |
| rstar medium | 464.46 µs (95% CI 456.16 µs .. 475.51 µs) |
<!-- bench:node_size:end -->

Default node size stays 16 until milestone 4, when I will rerun this matrix on the OSM extract with tile-shaped queries.
