//! Criterion benches: packrat packed R-tree vs rstar at 100k and 1M items.

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use packrat::{BBox, PackedRTree, PackedRTreeBuilder};
use rstar::{RTree, RTreeObject, AABB};

#[derive(Clone)]
struct RstarItem {
    #[allow(dead_code)]
    id: usize,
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

fn make_queries(n: usize, seed: u64) -> Vec<BBox> {
    let mut qs = Vec::with_capacity(n);
    let mut state = seed ^ 0x9e3779b97f4a7c15;
    for i in 0..n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(i as u64);
        let x = (state % 100_000) as f64;
        let y = ((state / 100_000) % 100_000) as f64;
        let w = ((state >> 4) % 200 + 1) as f64;
        let h = ((state >> 12) % 200 + 1) as f64;
        qs.push(BBox::new(x, y, x + w, y + h));
    }
    qs
}

fn build_packrat(items: &[BBox]) -> PackedRTree {
    let mut b = PackedRTreeBuilder::with_capacity(items.len());
    for bbox in items {
        b.add(*bbox);
    }
    b.finish(None).unwrap()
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
    RTree::bulk_load(objs)
}

fn query_packrat(tree: &PackedRTree, queries: &[BBox]) -> usize {
    let mut hits = 0usize;
    for q in queries {
        hits += tree.query(*q).count();
    }
    hits
}

fn query_rstar(tree: &RTree<RstarItem>, queries: &[BBox]) -> usize {
    let mut hits = 0usize;
    for q in queries {
        let env = AABB::from_corners([q.min_x, q.min_y], [q.max_x, q.max_y]);
        hits += tree.locate_in_envelope_intersecting(&env).count();
    }
    hits
}

fn bench_build(c: &mut Criterion) {
    let mut group = c.benchmark_group("index_build");
    for &n in &[100_000usize, 1_000_000] {
        let items = make_boxes(n, 42);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("packrat", n), &items, |b, items| {
            b.iter(|| black_box(build_packrat(items)));
        });
        group.bench_with_input(BenchmarkId::new("rstar", n), &items, |b, items| {
            b.iter(|| black_box(build_rstar(items)));
        });
    }
    group.finish();
}

fn bench_query(c: &mut Criterion) {
    let mut group = c.benchmark_group("index_query");
    let queries = make_queries(256, 7);
    for &n in &[100_000usize, 1_000_000] {
        let items = make_boxes(n, 42);
        let packrat = build_packrat(&items);
        let rstar = build_rstar(&items);
        group.throughput(Throughput::Elements(queries.len() as u64));
        group.bench_with_input(BenchmarkId::new("packrat", n), &packrat, |b, tree| {
            b.iter(|| black_box(query_packrat(tree, &queries)));
        });
        group.bench_with_input(BenchmarkId::new("rstar", n), &rstar, |b, tree| {
            b.iter(|| black_box(query_rstar(tree, &queries)));
        });
    }
    group.finish();
}

criterion_group!(benches, bench_build, bench_query);
criterion_main!(benches);
