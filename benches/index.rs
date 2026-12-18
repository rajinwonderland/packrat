//! Criterion benches: packrat packed R-tree vs rstar at 100k and 1M items.
//!
//! Also sweeps node sizes at 1M for small (~1 hit) and medium (~100 hit) queries.

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use packrat::{BBox, ItemId, PackedRTree, PackedRTreeBuilder, QueryScratch};
use rstar::{RTree, RTreeObject, AABB};
use std::collections::BTreeSet;
use std::time::Duration;

#[derive(Clone)]
struct RstarItem {
    id: ItemId,
    envelope: AABB<[f64; 2]>,
}

impl RTreeObject for RstarItem {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

fn make_boxes(n: usize, seed: u64) -> Vec<BBox> {
    let mut items = Vec::with_capacity(n);
    let mut state = seed;
    for i in 0..n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(i as u64);
        let x = (state % 100_000) as f64;
        let y = ((state / 100_000) % 100_000) as f64;
        let w = ((state >> 8) % 50 + 1) as f64;
        let h = ((state >> 16) % 50 + 1) as f64;
        items.push(BBox::new(x, y, x + w, y + h));
    }
    items
}

/// Seeded query boxes with approximate side length `side` (world is 0..100_000).
fn make_queries_side(n: usize, seed: u64, side: f64) -> Vec<BBox> {
    let mut qs = Vec::with_capacity(n);
    let mut state = seed;
    let side = side.max(1.0);
    for i in 0..n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(i as u64);
        let x = (state % 100_000) as f64;
        let y = ((state / 100_000) % 100_000) as f64;
        qs.push(BBox::new(x, y, x + side, y + side));
    }
    qs
}

fn build_packrat(items: &[BBox], node_size: usize) -> PackedRTree {
    let mut b = PackedRTreeBuilder::with_capacity(items.len());
    for bbox in items {
        b.add(*bbox);
    }
    b.finish(Some(node_size)).unwrap()
}

fn build_rstar(items: &[BBox]) -> RTree<RstarItem> {
    let objs: Vec<RstarItem> = items
        .iter()
        .enumerate()
        .map(|(id, b)| RstarItem {
            id,
            envelope: AABB::from_corners([b.min_x, b.min_y], [b.max_x, b.max_y]),
        })
        .collect();
    // Fair bulk construction (not repeated insert).
    RTree::bulk_load(objs)
}

fn packrat_hits_query(tree: &PackedRTree, q: BBox) -> BTreeSet<ItemId> {
    tree.query(q).collect()
}

fn packrat_hits_with(tree: &PackedRTree, q: BBox, scratch: &mut QueryScratch) -> BTreeSet<ItemId> {
    let mut set = BTreeSet::new();
    tree.query_with(q, scratch, |id| {
        set.insert(id);
    });
    set
}

fn rstar_hits(tree: &RTree<RstarItem>, q: BBox) -> BTreeSet<ItemId> {
    let env = AABB::from_corners([q.min_x, q.min_y], [q.max_x, q.max_y]);
    tree.locate_in_envelope_intersecting(&env)
        .map(|item| item.id)
        .collect()
}

/// Assert packrat (both APIs) and rstar return identical sorted hit sets.
fn assert_identical_hit_sets(packrat: &PackedRTree, rstar: &RTree<RstarItem>, queries: &[BBox]) {
    let mut scratch = QueryScratch::with_capacity(64);
    for (i, &q) in queries.iter().enumerate() {
        let a = packrat_hits_query(packrat, q);
        let b = packrat_hits_with(packrat, q, &mut scratch);
        let c = rstar_hits(rstar, q);
        assert_eq!(a, b, "query vs query_with diverge at query {i}");
        assert_eq!(a, c, "packrat vs rstar diverge at query {i}: q={q:?}");
    }
}

fn mean_hits(packrat: &PackedRTree, queries: &[BBox]) -> f64 {
    if queries.is_empty() {
        return 0.0;
    }
    let total: usize = queries.iter().map(|&q| packrat.query(q).count()).sum();
    total as f64 / queries.len() as f64
}

fn query_packrat_iter(tree: &PackedRTree, queries: &[BBox]) -> usize {
    let mut hits = 0usize;
    for &q in queries {
        hits += black_box(tree).query(black_box(q)).count();
    }
    hits
}

fn query_packrat_with(tree: &PackedRTree, queries: &[BBox], scratch: &mut QueryScratch) -> usize {
    let mut hits = 0usize;
    for &q in queries {
        black_box(tree).query_with(black_box(q), scratch, |_| {
            hits += 1;
        });
    }
    hits
}

fn query_rstar(tree: &RTree<RstarItem>, queries: &[BBox]) -> usize {
    let mut hits = 0usize;
    for &q in queries {
        let env = AABB::from_corners([q.min_x, q.min_y], [q.max_x, q.max_y]);
        hits += black_box(tree)
            .locate_in_envelope_intersecting(&black_box(env))
            .count();
    }
    hits
}

fn bench_build(c: &mut Criterion) {
    let mut group = c.benchmark_group("index_build");
    for &n in &[100_000usize, 1_000_000] {
        let items = make_boxes(n, 42);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("packrat_ns16", n), &items, |b, items| {
            b.iter(|| black_box(build_packrat(black_box(items), 16)));
        });
        group.bench_with_input(
            BenchmarkId::new("rstar_bulk_load", n),
            &items,
            |b, items| {
                b.iter(|| black_box(build_rstar(black_box(items))));
            },
        );
    }
    group.finish();
}

fn bench_query_vs_rstar(c: &mut Criterion) {
    let mut group = c.benchmark_group("index_query");
    // Medium-ish legacy query set (side ~100..200 from prior harness).
    let queries = make_queries_side(256, 7, 100.0);
    for &n in &[100_000usize, 1_000_000] {
        let items = make_boxes(n, 42);
        let packrat = build_packrat(&items, 16);
        let rstar = build_rstar(&items);
        assert_identical_hit_sets(&packrat, &rstar, &queries);
        let mean = mean_hits(&packrat, &queries);
        eprintln!("index_query n={n}: mean hits/query = {mean:.3} (256 queries, side=100)");

        group.throughput(Throughput::Elements(queries.len() as u64));
        group.bench_with_input(BenchmarkId::new("packrat_query", n), &packrat, |b, tree| {
            b.iter(|| black_box(query_packrat_iter(tree, black_box(&queries))));
        });
        group.bench_with_input(
            BenchmarkId::new("packrat_query_with", n),
            &packrat,
            |b, tree| {
                let mut scratch = QueryScratch::with_capacity(64);
                b.iter(|| black_box(query_packrat_with(tree, black_box(&queries), &mut scratch)));
            },
        );
        group.bench_with_input(BenchmarkId::new("rstar", n), &rstar, |b, tree| {
            b.iter(|| black_box(query_rstar(tree, black_box(&queries))));
        });
    }
    group.finish();
}

/// Calibrated deterministic query sets for the 1M node-size matrix.
///
/// Sides chosen so mean hits are near the targets on `make_boxes(1_000_000, 42)`:
/// seed 11 / side 80 → ~1 hit; seed 13 / side 1000 → ~100 hits.
/// Means are measured at bench start and printed.
fn matrix_query_sets(packrat: &PackedRTree) -> (Vec<BBox>, Vec<BBox>, f64, f64) {
    let small = make_queries_side(256, 11, 80.0);
    let medium = make_queries_side(256, 13, 1000.0);
    let mean_small = mean_hits(packrat, &small);
    let mean_medium = mean_hits(packrat, &medium);
    (small, medium, mean_small, mean_medium)
}

fn bench_node_size_matrix(c: &mut Criterion) {
    const N: usize = 1_000_000;
    let items = make_boxes(N, 42);
    let node_sizes = [4usize, 8, 16, 32];

    // Calibrate and fair-check against a reference tree (ns=16) + rstar.
    let ref_tree = build_packrat(&items, 16);
    let rstar = build_rstar(&items);
    let (small, medium, mean_small, mean_medium) = matrix_query_sets(&ref_tree);
    assert_identical_hit_sets(&ref_tree, &rstar, &small);
    assert_identical_hit_sets(&ref_tree, &rstar, &medium);
    eprintln!(
        "node_size_matrix n={N}: small mean hits={mean_small:.3} (target ~1); \
         medium mean hits={mean_medium:.3} (target ~100)"
    );

    let mut build_group = c.benchmark_group("index_build_node_size");
    build_group.throughput(Throughput::Elements(N as u64));
    for &ns in &node_sizes {
        build_group.bench_with_input(BenchmarkId::from_parameter(ns), &ns, |b, &ns| {
            b.iter(|| black_box(build_packrat(black_box(&items), ns)));
        });
    }
    build_group.finish();

    let mut query_group = c.benchmark_group("index_query_node_size");
    for &ns in &node_sizes {
        let tree = build_packrat(&items, ns);
        // Same hit sets as ns=16 reference (Hilbert order differs by packing, but
        // results must still match rstar / closed oracle).
        assert_identical_hit_sets(&tree, &rstar, &small);
        assert_identical_hit_sets(&tree, &rstar, &medium);

        for (label, queries) in [("small", &small[..]), ("medium", &medium[..])] {
            // Small queries are short. The default 5s window left their CI wider
            // than 3%, and the noise is between samples, so these benches take
            // 200 samples over 240s.
            if label == "small" {
                query_group.measurement_time(Duration::from_secs(240));
                query_group.sample_size(200);
            } else {
                query_group.measurement_time(Duration::from_secs(5));
                query_group.sample_size(100);
            }
            query_group.throughput(Throughput::Elements(queries.len() as u64));
            query_group.bench_with_input(
                BenchmarkId::new(format!("query_{label}"), ns),
                &tree,
                |b, tree| {
                    b.iter(|| black_box(query_packrat_iter(tree, black_box(queries))));
                },
            );
            query_group.bench_with_input(
                BenchmarkId::new(format!("query_with_{label}"), ns),
                &tree,
                |b, tree| {
                    let mut scratch = QueryScratch::with_capacity(64);
                    b.iter(|| {
                        black_box(query_packrat_with(tree, black_box(queries), &mut scratch))
                    });
                },
            );
        }
    }

    // rstar baselines for the same query sets (not node-size dependent).
    query_group.bench_function("rstar_small", |b| {
        b.iter(|| black_box(query_rstar(&rstar, black_box(&small))));
    });
    query_group.bench_function("rstar_medium", |b| {
        b.iter(|| black_box(query_rstar(&rstar, black_box(&medium))));
    });
    query_group.finish();
}

criterion_group!(
    benches,
    bench_build,
    bench_query_vs_rstar,
    bench_node_size_matrix
);
criterion_main!(benches);
