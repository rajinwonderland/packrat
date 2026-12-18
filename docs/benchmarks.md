# Benchmarks

## What exists today

Microbenchmarks in `benches/index.rs` (Criterion):

- Build packrat vs rstar `bulk_load` at 100k and 1M items
- Query packrat `query`, packrat `query_with`, and rstar at those sizes
- Node-size sweep 4 / 8 / 16 / 32 at 1M for small (~1 hit) and medium (~100 hit) query sets

System benchmarks against PostGIS `ST_AsMVT` and Martin are **planned** for milestone 4.

## Fairness rules

- rstar builds with `RTree::bulk_load`, not repeated insert
- Timed loops `black_box` inputs and outputs
- Outside the timed loop, assert identical sorted hit sets for `query`, `query_with`, and rstar
- Query sets are seeded and deterministic. The harness prints measured mean hits per set
- Packrat query benches exercise both the allocating iterator and `query_with` so stack allocation cost stays visible

## Reproduce

```bash
cargo bench --bench index
python3 scripts/render_bench.py
```

`render_bench.py` copies `target/criterion/**/new/estimates.json` into `bench/results/micro/`, writes `meta.json` (CPU, OS, rustc, git SHA), and fills the tables in `README.md` and `docs/index.md`. Do not type numbers into those tables by hand.

## Why final numbers need Linux

These micro numbers come from a laptop. Absolute times on the laptop drift 10 to 30% between sessions, so only same-run comparisons are meaningful. Final numbers will come from a pinned Linux host in milestone 4, with the same Docker CPU and memory limits for packrat, Martin (cache off), and direct `ST_AsMVT`, and with the load generator on separate cores.
