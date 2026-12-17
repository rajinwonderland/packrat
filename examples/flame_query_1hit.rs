//! Hot loop for flamegraphing packrat query_with at node size 16, ~1-hit queries.
//!
//! Preferred (Linux / macOS with full Xcode + root dtrace):
//! ```text
//! CARGO_PROFILE_RELEASE_DEBUG=true cargo flamegraph --release \
//!   --example flame_query_1hit -o bench/flamegraphs/query_ns16_1hit.svg
//! ```
//!
//! On macOS without `xctrace`/sudo, build with debuginfo, `sample` the process,
//! then `inferno-collapse-sample | rustfilt | inferno-flamegraph`.
//!
use packrat::{BBox, PackedRTreeBuilder, QueryScratch};
use std::hint::black_box;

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

fn make_queries_side(n: usize, seed: u64, side: f64) -> Vec<BBox> {
    let mut qs = Vec::with_capacity(n);
    let mut state = seed;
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

fn main() {
    let items = make_boxes(1_000_000, 42);
    let mut b = PackedRTreeBuilder::with_capacity(items.len());
    for bbox in &items {
        b.add(*bbox);
    }
    let tree = b.finish(Some(16)).unwrap();
    let queries = make_queries_side(256, 11, 80.0);
    let mut scratch = QueryScratch::with_capacity(64);

    // Long enough for a useful flamegraph sample.
    let iters = std::env::var("PACKRAT_FLAME_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(50_000usize);

    let mut hits = 0usize;
    for _ in 0..iters {
        for &q in &queries {
            black_box(&tree).query_with(black_box(q), &mut scratch, |_| {
                hits += 1;
            });
        }
    }
    black_box(hits);
}
