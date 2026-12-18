# packrat

Rust vector tile server with a hand-built Hilbert-packed R-tree and from-scratch MVT encoder, benchmarked against PostGIS ST_AsMVT and Martin.

## Results

<!-- bench:micro:start -->
**Preliminary** microbenchmarks on synthetic boxes. Not the OSM / tile workload.

Times are Criterion means with 95% confidence intervals. Packrat build uses node size 16.
rstar build uses `RTree::bulk_load`. Query rows time a batch of 256 seeded boxes.

| Items | Build packrat | Build rstar bulk_load | Query packrat `query` | Query packrat `query_with` | Query rstar |
| --- | --- | --- | --- | --- | --- |
| 100k | 5.859 ms (95% CI 5.843 ms .. 5.876 ms) | 11.247 ms (95% CI 11.215 ms .. 11.282 ms) | 44.27 µs (95% CI 43.83 µs .. 44.85 µs) | 25.85 µs (95% CI 25.52 µs .. 26.29 µs) | 52.37 µs (95% CI 52.17 µs .. 52.63 µs) |
| 1M | 66.118 ms (95% CI 66.028 ms .. 66.225 ms) | 126.595 ms (95% CI 126.246 ms .. 127.134 ms) | 79.37 µs (95% CI 78.22 µs .. 80.63 µs) | 69.51 µs (95% CI 66.98 µs .. 72.16 µs) | 85.61 µs (95% CI 84.83 µs .. 86.51 µs) |

Host: Apple M1 Pro, 16.0 GiB, 10 logical CPUs, macOS 27.0 (arm64). rustc: rustc 1.100.1 (20ddd0171 2026-11-25). git: `10d13a3f691e`.

Reproduce:

```bash
cargo bench --bench index
python3 scripts/render_bench.py
```
<!-- bench:micro:end -->

System benchmarks against PostGIS and Martin arrive in milestone 4.

## Status

- [x] Milestone 1: Index, property tests, criterion benches
- [ ] Milestone 2: MVT encoder and decoder-oracle tests (planned)
- [ ] Milestone 3: HTTP server and TileJSON (planned)
- [ ] Milestone 4: Benchmark harness against PostGIS and Martin (planned)
- [ ] Milestone 5: Flamegraphs, README system results table, MapLibre demo page (planned)

## How it works

The spatial index packs item bboxes in Hilbert order into flat nodes and answers AABB queries with an explicit stack. The planned tile path is ingest into EPSG:3857, index query, clip, quantize, then hand-rolled MVT, served over HTTP. Details live in [docs/](docs/).

## Quick start

```bash
cargo build
cargo test
cargo bench --bench index
python3 scripts/render_bench.py
```

`render_bench.py` copies Criterion estimates into `bench/results/micro/` and regenerates the tables in this README and in `docs/index.md`.

## Correctness

Property tests compare index hits to a brute-force closed AABB scan on random data, including empty, point, and edge-touching boxes. Planned: decode every encoded tile with a test decoder, and differential checks against `ST_AsMVT` for a fixed tile list.

## Docs

- [Architecture](docs/architecture.md)
- [Index](docs/index.md)
- [Benchmarks](docs/benchmarks.md)
- [Decisions](docs/decisions.md)

## License

TBD
