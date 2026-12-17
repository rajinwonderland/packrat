//! Property tests: packed R-tree query ≡ brute-force closed AABB scan.

use packrat::{BBox, PackedRTree, PackedRTreeBuilder};
use proptest::prelude::*;
use proptest::test_runner::Config;
use std::collections::BTreeSet;

fn closed_intersects(a: &BBox, b: &BBox) -> bool {
    a.min_x <= b.max_x
        && b.min_x <= a.max_x
        && a.min_y <= b.max_y
        && b.min_y <= a.max_y
}

fn brute_force(items: &[BBox], query: BBox) -> BTreeSet<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(id, b)| closed_intersects(b, &query).then_some(id))
        .collect()
}

fn query_set(tree: &PackedRTree, query: BBox) -> BTreeSet<usize> {
    tree.query(query).collect()
}

/// Finite coordinate in a modest world extent.
fn coord() -> impl Strategy<Value = f64> {
    prop_oneof![
        -1_000.0..1_000.0_f64,
        Just(0.0),
        -1.0..1.0_f64,
    ]
}

fn ordered_pair() -> impl Strategy<Value = (f64, f64)> {
    (coord(), coord()).prop_map(|(a, b)| if a <= b { (a, b) } else { (b, a) })
}

/// Ordinary axis-aligned box with min <= max on both axes.
fn finite_box() -> impl Strategy<Value = BBox> {
    (ordered_pair(), ordered_pair()).prop_map(|((min_x, max_x), (min_y, max_y))| BBox {
        min_x,
        min_y,
        max_x,
        max_y,
    })
}

/// Zero-area point box.
fn point_box() -> impl Strategy<Value = BBox> {
    (coord(), coord()).prop_map(|(x, y)| BBox {
        min_x: x,
        min_y: y,
        max_x: x,
        max_y: y,
    })
}

/// Zero-width vertical segment.
fn zero_width_box() -> impl Strategy<Value = BBox> {
    (coord(), ordered_pair()).prop_map(|(x, (min_y, max_y))| BBox {
        min_x: x,
        min_y,
        max_x: x,
        max_y,
    })
}

/// Zero-height horizontal segment.
fn zero_height_box() -> impl Strategy<Value = BBox> {
    (ordered_pair(), coord()).prop_map(|((min_x, max_x), y)| BBox {
        min_x,
        min_y: y,
        max_x,
        max_y: y,
    })
}

/// Possibly inverted (empty) query box: min/max independently chosen.
fn query_box() -> impl Strategy<Value = BBox> {
    (coord(), coord(), coord(), coord()).prop_map(|(a, b, c, d)| BBox {
        min_x: a,
        min_y: b,
        max_x: c,
        max_y: d,
    })
}

fn item_box() -> impl Strategy<Value = BBox> {
    prop_oneof![
        6 => finite_box(),
        2 => point_box(),
        1 => zero_width_box(),
        1 => zero_height_box(),
    ]
}

fn build_tree(items: &[BBox], node_size: usize) -> PackedRTree {
    let mut builder = PackedRTreeBuilder::with_capacity(items.len());
    for b in items {
        builder.add(*b);
    }
    builder.finish(Some(node_size)).expect("finite items")
}

proptest! {
    #![proptest_config(Config::with_cases(64))]

    /// Random datasets (including empty) vs random queries, including
    /// inverted/empty query boxes.
    #[test]
    fn query_matches_brute_force(
        items in prop::collection::vec(item_box(), 0..2_500),
        queries in prop::collection::vec(query_box(), 1..40),
        node_size in 2usize..32,
    ) {
        let tree = build_tree(&items, node_size);
        for q in queries {
            let expected = brute_force(&items, q);
            let got = query_set(&tree, q);
            prop_assert_eq!(got, expected, "query {:?}", q);
        }
    }

    /// Larger datasets, fewer cases (still within 0..=100k).
    #[test]
    fn query_matches_brute_force_large(
        items in prop::collection::vec(item_box(), 0..25_000),
        queries in prop::collection::vec(query_box(), 1..12),
        node_size in prop_oneof![Just(4usize), Just(16), Just(64)],
    ) {
        let tree = build_tree(&items, node_size);
        for q in queries {
            prop_assert_eq!(query_set(&tree, q), brute_force(&items, q));
        }
    }
}

proptest! {
    /// Point items and point queries.
    #[test]
    fn point_boxes_match_oracle(
        items in prop::collection::vec(point_box(), 0..500),
        queries in prop::collection::vec(point_box(), 1..50),
    ) {
        let tree = build_tree(&items, 16);
        for q in queries {
            prop_assert_eq!(query_set(&tree, q), brute_force(&items, q));
        }
    }

    /// Axis-aligned line segments as items and queries.
    #[test]
    fn zero_width_and_height_match_oracle(
        vertical in prop::collection::vec(zero_width_box(), 0..200),
        horizontal in prop::collection::vec(zero_height_box(), 0..200),
        queries in prop::collection::vec(
            prop_oneof![zero_width_box(), zero_height_box(), finite_box()],
            1..40,
        ),
    ) {
        let mut items = vertical;
        items.extend(horizontal);
        let tree = build_tree(&items, 16);
        for q in queries {
            prop_assert_eq!(query_set(&tree, q), brute_force(&items, q));
        }
    }

    /// Boxes that share only an edge or a corner with the query.
    #[test]
    fn edge_and_corner_contact(
        base in finite_box(),
        dx in 0.0..100.0_f64,
        dy in 0.0..100.0_f64,
    ) {
        let w = (base.max_x - base.min_x).max(1.0);
        let h = (base.max_y - base.min_y).max(1.0);

        // Same y-range as `base`, abutting on the right edge (or the point itself).
        let edge_touch = BBox {
            min_x: base.max_x,
            min_y: base.min_y,
            max_x: base.max_x + w + dx,
            max_y: base.max_y,
        };
        // Touches only the top-right corner of `base`.
        let corner_touch = BBox {
            min_x: base.max_x,
            min_y: base.max_y,
            max_x: base.max_x + w + dx,
            max_y: base.max_y + h + dy,
        };
        // Strictly to the right with a unit gap.
        let separated = BBox {
            min_x: base.max_x + 1.0,
            min_y: base.min_y,
            max_x: base.max_x + 1.0 + w,
            max_y: base.max_y,
        };

        prop_assert!(closed_intersects(&base, &edge_touch));
        prop_assert!(closed_intersects(&base, &corner_touch));
        prop_assert!(!closed_intersects(&base, &separated));

        let items = vec![base];
        let tree = build_tree(&items, 16);
        prop_assert_eq!(query_set(&tree, edge_touch), BTreeSet::from([0usize]));
        prop_assert_eq!(query_set(&tree, corner_touch), BTreeSet::from([0usize]));
        prop_assert_eq!(query_set(&tree, separated), BTreeSet::new());
    }
}

/// Explicit 100k smoke: one fixed seed dataset vs several queries.
#[test]
fn smoke_100k_matches_brute_force() {
    let mut items = Vec::with_capacity(100_000);
    for i in 0..100_000 {
        let x = ((i as u64).wrapping_mul(2_654_435_761) % 10_000) as f64;
        let y = ((i as u64).wrapping_mul(40_503) % 10_000) as f64;
        let s = ((i % 7) + 1) as f64;
        items.push(BBox::new(x, y, x + s, y + s));
    }
    let tree = build_tree(&items, 16);
    let queries = [
        BBox::new(100.0, 100.0, 200.0, 200.0),
        BBox::new(0.0, 0.0, 0.0, 0.0),
        BBox::new(5000.0, 0.0, 5000.0, 10_000.0),
        BBox::new(1.0, 1.0, 0.0, 0.0), // inverted
        BBox::new(-1.0, -1.0, 20_000.0, 20_000.0),
    ];
    for q in queries {
        assert_eq!(query_set(&tree, q), brute_force(&items, q), "query {q:?}");
    }
}
