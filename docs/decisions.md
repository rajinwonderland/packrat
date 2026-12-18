# Decisions

Dated log of choices so far. Each entry is the decision, why, and what backed it.

## 2026-12-17 Closed AABB intervals

**Decision.** Overlap is `a.min_x <= b.max_x && b.min_x <= a.max_x` (same for y). Edge and corner contact count. No epsilon. The brute-force oracle uses the same predicate.

**Reason.** Tile buffers and neighboring features should behave predictably. Open intervals would drop legitimate edge touches.

**Evidence.** Property tests for edge and corner contact, plus unit tests on the predicate.

## 2026-12-17 Interleaved box layout

**Decision.** Store node boxes as `[min_x, min_y, max_x, max_y]` in one `Vec<f64>` instead of four SoA vectors. Carry the node level on `QueryScratch` so child ranges are O(1). Scan children with `chunks_exact(4)`.

**Reason.** The flamegraph for the ~1-hit query path was almost entirely inside `poll_query`. SoA plus a level-bounds scan was part of that cost.

**Evidence.** Criterion node-size matrix: `query_with` improved on both small and medium sets outside the 95% CI noise after the change. Kept.

## 2026-12-17 Default node size deferred

**Decision.** Keep `DEFAULT_NODE_SIZE = 16` for now. Pick the production default in milestone 4.

**Reason.** Uniform random boxes are not the tile workload. I want the choice driven by the OSM extract and tile-shaped queries.

**Evidence.** The 2026-12-18 single-run matrix favors 8. It ties 16 on medium `query_with` (within 1%), is about 29% faster on small `query_with`, and build time is the same. That is still synthetic data, so the default stays 16 until milestone 4 on the real OSM extract.

## 2026-12-17 Toolchain pin

**Decision.** `rust-toolchain.toml` pins `1.100.1`. `Cargo.toml` sets `rust-version = "1.100"`.

**Reason.** Local stable had drifted. Benches and docs should name the exact compiler.

**Evidence.** `rustc --version` and the pin file in the repo.

## 2026-12-17 Tile pipeline uses `query_with`

**Decision.** The planned tile path will call `query_with` with a reused `QueryScratch`, not `query()`.

**Reason.** Allocating a fresh stack per tile showed up clearly when both APIs were benched side by side.

**Evidence.** Criterion `packrat_query` vs `packrat_query_with` at 100k and 1M.
