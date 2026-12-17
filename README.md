# packrat

Rust vector tile server with a hand-built Hilbert-packed R-tree and Mapbox Vector Tile encoder.

## Milestone 1: Hilbert-packed R-tree

Spatial index only. HTTP serving, MVT encoding, and system benchmarks come later.

```bash
cargo test
cargo bench --bench index
```

## Index notes

- Flatbush-style Hilbert packing, default node size 16
- Query uses an explicit stack (no recursion)
- AABB overlap is closed-interval: edge and corner contact count as hits
