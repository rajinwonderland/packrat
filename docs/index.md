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
`vs rstar` is the rstar mean divided by the packrat mean from this same run. Above 1.00 means packrat is faster.
Build has no rstar baseline in this matrix.

| Node size | `query` small vs rstar | `query_with` small vs rstar | `query` medium vs rstar | `query_with` medium vs rstar | Build | `query` small | `query_with` small | `query` medium | `query_with` medium |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 4 | 1.24× | 1.94× | 0.92× | 1.05× | 67.368 ms (95% CI 67.292 ms .. 67.451 ms) | 59.97 µs (95% CI 59.46 µs .. 60.52 µs) | 38.39 µs (95% CI 37.84 µs .. 38.98 µs) | 485.82 µs (95% CI 484.49 µs .. 487.36 µs) | 426.38 µs (95% CI 424.38 µs .. 428.65 µs) |
| 8 | 1.25× | 1.86× | 0.98× | 1.12× | 66.664 ms (95% CI 66.415 ms .. 67.084 ms) | 59.59 µs (95% CI 58.80 µs .. 60.40 µs) | 40.09 µs (95% CI 39.22 µs .. 40.97 µs) | 453.66 µs (95% CI 451.97 µs .. 455.53 µs) | 397.61 µs (95% CI 394.89 µs .. 401.17 µs) |
| 16 | 1.04× | 1.32× | 0.93× | 1.13× | 65.973 ms (95% CI 65.881 ms .. 66.080 ms) | 71.97 µs (95% CI 71.18 µs .. 72.80 µs) | 56.40 µs (95% CI 55.50 µs .. 57.36 µs) | 479.45 µs (95% CI 478.02 µs .. 480.85 µs) | 393.68 µs (95% CI 393.05 µs .. 394.32 µs) |
| 32 | 0.81× | 0.93× | 0.89× | 1.12× | 66.005 ms (95% CI 65.879 ms .. 66.160 ms) | 92.64 µs (95% CI 92.02 µs .. 93.28 µs) | 79.87 µs (95% CI 79.06 µs .. 80.69 µs) | 502.60 µs (95% CI 499.58 µs .. 506.59 µs) | 399.94 µs (95% CI 398.12 µs .. 401.97 µs) |

| Baseline | Time |
| --- | --- |
| rstar small | 74.60 µs (95% CI 74.33 µs .. 74.91 µs) |
| rstar medium | 445.96 µs (95% CI 444.56 µs .. 447.61 µs) |
<!-- bench:node_size:end -->

Default node size stays 16 until milestone 4, when I will rerun this matrix on the OSM extract with tile-shaped queries.
