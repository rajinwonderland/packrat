# packrat

Rust vector tile server with a hand-built Hilbert-packed R-tree and from-scratch MVT encoder, benchmarked against PostGIS ST_AsMVT and Martin.

## Results

<!-- bench:micro:start -->
**Preliminary** microbenchmarks on synthetic boxes. Not the OSM / tile workload.

Times are Criterion means with 95% confidence intervals. Packrat build uses node size 16.
rstar build uses `RTree::bulk_load`. Query rows time a batch of 256 seeded boxes.
`vs rstar` is the rstar mean divided by the packrat mean from this same run. Above 1.00 means packrat is faster.

| Items | Build vs rstar | `query` vs rstar | `query_with` vs rstar | Build packrat | Build rstar bulk_load | Query packrat `query` | Query packrat `query_with` | Query rstar |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100k | 1.92× | 1.18× | 1.99× | 5.872 ms (95% CI 5.848 ms .. 5.902 ms) | 11.278 ms (95% CI 11.255 ms .. 11.301 ms) | 44.12 µs (95% CI 43.94 µs .. 44.40 µs) | 26.09 µs (95% CI 25.50 µs .. 26.85 µs) | 51.85 µs (95% CI 51.63 µs .. 52.11 µs) |
| 1M | 1.90× | 1.04× | 1.40× | 67.850 ms (95% CI 67.681 ms .. 68.029 ms) | 128.738 ms (95% CI 128.622 ms .. 128.870 ms) | 82.68 µs (95% CI 80.80 µs .. 84.72 µs) | 61.12 µs (95% CI 60.09 µs .. 62.29 µs) | 85.85 µs (95% CI 84.73 µs .. 87.10 µs) |

Host: Apple M1 Pro, 16.0 GiB, 10 logical CPUs, macOS 27.0 (arm64). rustc: rustc 1.100.1 (20ddd0171 2026-11-25). git: `f8634020d791`.

Reproduce:

```bash
cargo bench --bench index
python3 scripts/render_bench.py
```
<!-- bench:micro:end -->

System benchmarks against PostGIS and Martin arrive in milestone 4.

## Status

- [x] Milestone 1: Index, property tests, criterion benches
- [x] Milestone 2: MVT encoder and decoder-oracle tests
- [ ] Milestone 3: HTTP server and TileJSON (planned)
- [ ] Milestone 4: Benchmark harness against PostGIS and Martin (planned)
- [ ] Milestone 5: Flamegraphs, README system results table, MapLibre demo page (planned)

## How it works

The spatial index packs item bboxes in Hilbert order into flat nodes and answers AABB queries with an explicit stack. `encode_tile` clips EPSG:3857 features to a buffered tile, quantizes them, and writes MVT v2.1 with a hand-rolled encoder. Index query and HTTP serving come later. Details live in [docs/](docs/).

## Quick start

```bash
cargo build
cargo test
cargo bench --bench index
python3 scripts/render_bench.py
```

`render_bench.py` copies Criterion estimates into `bench/results/micro/` and regenerates the tables in this README and in `docs/index.md`.

## Correctness

Property tests compare index hits to a brute-force closed AABB scan on random data, including empty, point, and edge-touching boxes. Encoded tiles are decoded with a committed prost oracle. Property tests compare clipped polygon area and line length to geo boolean-ops intersection. Differential checks against `ST_AsMVT` for a fixed tile list are still planned.

## Docs

- [Architecture](docs/architecture.md)
- [Index](docs/index.md)
- [Benchmarks](docs/benchmarks.md)
- [Decisions](docs/decisions.md)

## License

TBD
