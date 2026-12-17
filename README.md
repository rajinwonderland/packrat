# packrat

Rust vector tile server with a hand-built Hilbert-packed R-tree and from-scratch MVT encoder, benchmarked against PostGIS ST_AsMVT and Martin.

## Results

<!-- bench:micro:start -->
**Preliminary** microbenchmarks on synthetic boxes. Not the OSM / tile workload.

Times are Criterion means with 95% confidence intervals. Packrat build uses node size 16.
rstar build uses `RTree::bulk_load`. Query rows time a batch of 256 seeded boxes.

| Items | Build packrat | Build rstar bulk_load | Query packrat `query` | Query packrat `query_with` | Query rstar |
| --- | --- | --- | --- | --- | --- |
| 100k | 5.977 ms (95% CI 5.952 ms .. 6.002 ms) | 11.991 ms (95% CI 11.761 ms .. 12.317 ms) | 60.26 µs (95% CI 59.08 µs .. 61.49 µs) | 35.07 µs (95% CI 34.39 µs .. 35.83 µs) | 51.95 µs (95% CI 51.84 µs .. 52.07 µs) |
| 1M | 70.011 ms (95% CI 68.259 ms .. 72.061 ms) | 130.262 ms (95% CI 129.138 ms .. 132.141 ms) | 97.16 µs (95% CI 96.19 µs .. 98.29 µs) | 77.05 µs (95% CI 76.28 µs .. 77.93 µs) | 87.64 µs (95% CI 86.33 µs .. 89.05 µs) |

Host: Apple M1 Pro, 16.0 GiB, 10 logical CPUs, macOS 27.0 (arm64). rustc: rustc 1.100.1 (20ddd0171 2026-11-25). git: `9179476a9abf`.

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
