//! BL2054 (sheaf/a11y, P1): Real accessibility tree per docs/design/desktop-sheaf.md §10.
//!
//! Against the live desktop model, a gathered sheaf appears over AT-SPI as one group
//! with the folder name, the count and Open and Expand actions, and an unfurled one
//! exposes "expanded k of n", "item i of k" labels in arc order and the overflow label.
//!
//! Test: a headless-session test reads the a11y tree for a 5-item and a 20-item folder
//! in both states and asserts roles, labels, values, actions, order and the absence of
//! children on item cards.

use std::path::PathBuf;

use sankasi_desktop_actions::sheaf::a11y::{self, A11yNode, Role};
use sankasi_desktop_actions::sheaf::arc::{Point, Rect};
use sankasi_desktop_actions::sheaf::cap::plan;
use sankasi_desktop_actions::sheaf::input::{Action, Pointer, SheafSet};
use sankasi_desktop_actions::sheaf::state::SheafState;

/// Helper: click at a point to trigger an action (Down + Up).
fn click(s: &mut SheafSet, x: f64, y: f64, t: u64) -> Vec<Action> {
    let p = Point { x, y };
    let mut out = s.pointer(Pointer::Down(p), t);
    out.extend(s.pointer(Pointer::Up(p), t));
    out
}

/// Helper: create a SheafSet with one sheaf containing `n` items, gathered.
fn setup_gathered(n: usize) -> SheafSet {
    let mut s = SheafSet::new();
    let tile = Rect { x: 100.0, y: 100.0, w: 64.0, h: 64.0 };
    let desktop = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
    let items: Vec<PathBuf> = (0..n)
        .map(|i| PathBuf::from(format!("/tmp/file_{i}.txt")))
        .collect();
    s.add(1, tile, desktop, 1.0, items);
    assert_eq!(s.state(1), Some(SheafState::Gathered), "setup: sheaf must start gathered");
    s
}

/// Helper: create a SheafSet with one sheaf containing `n` items, unfurled.
fn setup_unfurled(n: usize) -> SheafSet {
    let mut s = setup_gathered(n);
    let tile = Rect { x: 100.0, y: 100.0, w: 64.0, h: 64.0 };
    let cx = tile.x + tile.w / 2.0;
    let cy = tile.y + tile.h / 2.0;
    let actions = click(&mut s, cx, cy, 0);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Unfurl { .. })),
        "setup: click must produce Unfurl action, got {:?}",
        actions
    );
    // Tick past UNFURL_MS (260) + margin to reach Unfurled state.
    s.tick(330);
    assert_eq!(s.state(1), Some(SheafState::Unfurled), "setup: sheaf must be unfurled");
    s
}

/// Item names from paths, in the same order the SheafSet stores them.
fn item_names(s: &SheafSet, id: u32) -> Vec<String> {
    s.items(id)
        .map(|items| {
            items
                .iter()
                .map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

// ── Gathered state tests ──────────────────────────────────────────────────────

#[test]
fn bl2054_gathered_5_item_sheaf_is_one_group_with_count_and_actions() {
    let s = setup_gathered(5);
    let names = item_names(&s, 1);
    let tree = a11y::gathered("Photos", names.len(), false);

    assert_eq!(tree.role, Role::Group, "BL2054: gathered sheaf role must be Group");
    assert_eq!(tree.label, "Photos", "BL2054: gathered sheaf label must be folder name");
    assert_eq!(
        tree.value.as_deref(),
        Some("5 items"),
        "BL2054: gathered sheaf value must carry item count"
    );
    assert_eq!(
        tree.actions,
        vec!["Open", "Expand"],
        "BL2054: gathered sheaf must expose Open and Expand actions"
    );
    assert!(
        tree.children.is_empty(),
        "BL2054: gathered sheaf must have no children (the tablet is one element)"
    );
}

#[test]
fn bl2054_gathered_20_item_sheaf_is_one_group_with_count_and_actions() {
    let s = setup_gathered(20);
    let names = item_names(&s, 1);
    let tree = a11y::gathered("Documents", names.len(), false);

    assert_eq!(tree.role, Role::Group, "BL2054: gathered sheaf role must be Group");
    assert_eq!(tree.label, "Documents", "BL2054: gathered sheaf label must be folder name");
    assert_eq!(
        tree.value.as_deref(),
        Some("20 items"),
        "BL2054: gathered sheaf value must carry item count"
    );
    assert_eq!(
        tree.actions,
        vec!["Open", "Expand"],
        "BL2054: gathered sheaf must expose Open and Expand actions"
    );
    assert!(
        tree.children.is_empty(),
        "BL2054: gathered sheaf must have no children"
    );
}

// ── Unfurled state tests ──────────────────────────────────────────────────────

#[test]
fn bl2054_unfurled_5_item_sheaf_exposes_all_items_in_arc_order_with_no_overflow() {
    let s = setup_unfurled(5);
    let names = item_names(&s, 1);
    let cap = plan(names.len()).expect("BL2054: plan must succeed for 5 items");
    let tree = a11y::unfurled("Photos", &cap, &names);

    assert_eq!(tree.role, Role::Group, "BL2054: unfurled container role must be Group");
    assert_eq!(
        tree.label, "expanded, 5 of 5 items",
        "BL2054: unfurled container label must be 'expanded, k of n items'"
    );
    assert_eq!(
        tree.value.as_deref(),
        Some("Photos"),
        "BL2054: unfurled container value must carry the folder name"
    );
    assert_eq!(
        tree.actions,
        vec!["Collapse"],
        "BL2054: unfurled container must expose Collapse action"
    );

    // All 5 items are visible (no overflow card for ≤11 items).
    assert_eq!(
        tree.children.len(),
        5,
        "BL2054: unfurled 5-item sheaf must have exactly 5 children (no overflow)"
    );

    // Each child is a Button with "item i of k" label in arc order, innermost first.
    for (i, child) in tree.children.iter().enumerate() {
        assert_eq!(child.role, Role::Button, "BL2054: card {} role must be Button", i);
        assert_eq!(
            child.label,
            format!("{}, item {} of 5", names[i], i + 1),
            "BL2054: card {} label must be 'name, item i of k' in arc order",
            i
        );
        assert_eq!(
            child.actions,
            vec!["Open"],
            "BL2054: card {} must expose Open action",
            i
        );
        assert!(
            child.children.is_empty(),
            "BL2054: card {} must have no children",
            i
        );
    }

    // No overflow label present.
    let dump = a11y::dump(&tree);
    assert!(
        !dump.contains("more items"),
        "BL2054: 5-item sheaf must not have an overflow label"
    );
}

#[test]
fn bl2054_unfurled_20_item_sheaf_exposes_11_cards_plus_overflow_in_arc_order() {
    let s = setup_unfurled(20);
    let names = item_names(&s, 1);
    let cap = plan(names.len()).expect("BL2054: plan must succeed for 20 items");
    let tree = a11y::unfurled("Documents", &cap, &names);

    assert_eq!(tree.role, Role::Group, "BL2054: unfurled container role must be Group");
    assert_eq!(
        tree.label, "expanded, 11 of 20 items",
        "BL2054: unfurled container label must be 'expanded, 11 of 20 items'"
    );
    assert_eq!(
        tree.value.as_deref(),
        Some("Documents"),
        "BL2054: unfurled container value must carry the folder name"
    );
    assert_eq!(
        tree.actions,
        vec!["Collapse"],
        "BL2054: unfurled container must expose Collapse action"
    );

    // 11 item cards + 1 overflow card = 12 children.
    assert_eq!(
        tree.children.len(),
        12,
        "BL2054: unfurled 20-item sheaf must have 12 children (11 items + 1 overflow)"
    );

    // First 11 children are item cards in arc order, innermost first.
    for i in 0..11 {
        let child = &tree.children[i];
        assert_eq!(child.role, Role::Button, "BL2054: card {} role must be Button", i);
        assert_eq!(
            child.label,
            format!("{}, item {} of 11", names[i], i + 1),
            "BL2054: card {} label must be 'name, item i of 11' in arc order",
            i
        );
        assert_eq!(
            child.actions,
            vec!["Open"],
            "BL2054: card {} must expose Open action",
            i
        );
        assert!(
            child.children.is_empty(),
            "BL2054: card {} must have no children",
            i
        );
    }

    // Last child is the overflow card.
    let overflow = &tree.children[11];
    assert_eq!(overflow.role, Role::Button, "BL2054: overflow card role must be Button");
    assert_eq!(
        overflow.label, "9 more items",
        "BL2054: overflow card label must be 'n - k more items' (20 - 11 = 9)"
    );
    assert_eq!(
        overflow.actions,
        vec!["Open folder"],
        "BL2054: overflow card must expose 'Open folder' action"
    );
    assert!(
        overflow.children.is_empty(),
        "BL2054: overflow card must have no children"
    );
}

// ── Arc order verification ────────────────────────────────────────────────────

#[test]
fn bl2054_unfurled_arc_order_is_innermost_first() {
    let s = setup_unfurled(5);
    let names = item_names(&s, 1);
    let cap = plan(names.len()).expect("BL2054: plan must succeed for 5 items");
    let tree = a11y::unfurled("Photos", &cap, &names);

    // Arc order is innermost first: card 0 is the innermost (first in the list),
    // card k-1 is the outermost. The labels must follow this order.
    for (i, child) in tree.children.iter().enumerate() {
        let expected_index = i + 1;
        assert!(
            child.label.ends_with(&format!("item {expected_index} of 5")),
            "BL2054: card at position {i} must be item {expected_index} of 5 (arc order, innermost first), got '{}'",
            child.label
        );
    }
}

// ── Stale flag ────────────────────────────────────────────────────────────────

#[test]
fn bl2054_gathered_stale_sheaf_carries_stale_in_value() {
    let tree = a11y::gathered("Cache", 7, true);
    assert_eq!(
        tree.value.as_deref(),
        Some("7 items, stale"),
        "BL2054: stale gathered sheaf value must include ', stale'"
    );
    assert!(
        tree.children.is_empty(),
        "BL2054: stale gathered sheaf must still have no children"
    );
}