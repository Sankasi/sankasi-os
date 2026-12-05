//! BL2105 (sheaf/overflow, P2): Real overflow card per docs/design/desktop-sheaf.md §4.4.
//!
//! A 172-item folder unfurls 11 cards plus an overflow card reading "+161", its
//! accessibility label says "161 more items", the arc length stays within the cap
//! geometry, and clicking the overflow card opens the folder in a Files window.
//!
//! Test: a session test with a 172-file folder asserts 12 cards, the overflow text
//! and label, that every card fits within the desktop bounds, and that a click on
//! the overflow card produces OpenFolderInBrowser.

use std::path::PathBuf;

use sankasi_desktop_actions::sheaf::a11y::{self, Role};
use sankasi_desktop_actions::sheaf::arc::{Point, Rect, CARD_H, CARD_W};
use sankasi_desktop_actions::sheaf::cap::{plan, CardKind, MAX_CARDS, OVERFLOW_ITEM_CARDS};
use sankasi_desktop_actions::sheaf::input::{Action, Pointer, SheafSet};
use sankasi_desktop_actions::sheaf::state::SheafState;

const DESKTOP_W: f64 = 1920.0;
const DESKTOP_H: f64 = 1080.0;
const TILE_SIZE: f64 = 64.0;
const PITCH: f64 = 64.0;
const ITEM_COUNT: usize = 172;
const EXPECTED_HIDDEN: usize = ITEM_COUNT - OVERFLOW_ITEM_CARDS; // 161

/// Helper: click at a point to trigger an action (Down + Up).
fn click(s: &mut SheafSet, x: f64, y: f64, t: u64) -> Vec<Action> {
    let p = Point { x, y };
    let mut out = s.pointer(Pointer::Down(p), t);
    out.extend(s.pointer(Pointer::Up(p), t));
    out
}

/// Create a SheafSet with one sheaf containing 172 items, gathered.
fn setup_gathered_172() -> SheafSet {
    let mut s = SheafSet::new();
    let tile = Rect {
        x: DESKTOP_W / 2.0 - TILE_SIZE / 2.0,
        y: DESKTOP_H / 2.0 - TILE_SIZE / 2.0,
        w: TILE_SIZE,
        h: TILE_SIZE,
    };
    let desktop = Rect {
        x: 0.0,
        y: 0.0,
        w: DESKTOP_W,
        h: DESKTOP_H,
    };
    let items: Vec<PathBuf> = (0..ITEM_COUNT)
        .map(|i| PathBuf::from(format!("/home/user/projects/file_{i:03}.txt")))
        .collect();
    s.add(1, tile, desktop, PITCH, items);
    assert_eq!(
        s.state(1),
        Some(SheafState::Gathered),
        "setup: sheaf must start gathered"
    );
    s
}

/// Unfurl the sheaf by clicking its centre and ticking past the animation.
fn unfurl(s: &mut SheafSet) {
    let cx = DESKTOP_W / 2.0;
    let cy = DESKTOP_H / 2.0;
    let actions = click(s, cx, cy, 0);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Unfurl { .. })),
        "click must produce Unfurl action, got {:?}",
        actions
    );
    // Tick past UNFURL_MS (260) + margin to reach Unfurled state.
    s.tick(330);
    assert_eq!(
        s.state(1),
        Some(SheafState::Unfurled),
        "sheaf must be unfurled after tick"
    );
}

// ── Cap model tests ───────────────────────────────────────────────────────────

#[test]
fn bl2105_plan_172_items_gives_12_cards_with_overflow() {
    let p = plan(ITEM_COUNT).unwrap();
    assert_eq!(p.card_count(), MAX_CARDS, "172 items must produce exactly 12 cards");
    assert_eq!(
        p.visible_items(),
        OVERFLOW_ITEM_CARDS,
        "11 item cards when overflowing"
    );
    assert_eq!(
        p.overflow_hidden(),
        Some(EXPECTED_HIDDEN),
        "overflow must report 161 hidden items"
    );
    assert_eq!(
        p.overflow_text().as_deref(),
        Some("+161"),
        "overflow card text must read +161"
    );
    assert_eq!(
        p.overflow_label().as_deref(),
        Some("161 more items"),
        "overflow accessibility label must say 161 more items"
    );
    assert_eq!(
        p.container_label(),
        "expanded, 11 of 172 items",
        "container label must show visible and total counts"
    );
}

// ── Session tests ─────────────────────────────────────────────────────────────

#[test]
fn bl2105_unfurled_172_item_sheaf_has_12_cards_and_overflow_a11y_label() {
    let mut s = setup_gathered_172();
    unfurl(&mut s);

    // The hit machine must have exactly 12 card frames.
    let hit = s.hit_model(1).expect("sheaf 1 must exist");
    let frames = hit.arc_frames();
    assert_eq!(
        frames.len(),
        MAX_CARDS,
        "unfurled 172-item sheaf must render exactly 12 cards"
    );

    // Accessibility tree: the last child must be the overflow card with the correct label.
    let names: Vec<String> = s
        .items(1)
        .map(|items| {
            items
                .iter()
                .take(OVERFLOW_ITEM_CARDS)
                .map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let p = plan(ITEM_COUNT).unwrap();
    let tree = a11y::unfurled("Projects", &p, &names);

    assert_eq!(tree.role, Role::Group);
    assert_eq!(tree.label, "expanded, 11 of 172 items");
    assert_eq!(tree.children.len(), MAX_CARDS, "a11y tree must have 12 children");

    let overflow_node = tree.children.last().unwrap();
    assert_eq!(overflow_node.role, Role::Button);
    assert_eq!(
        overflow_node.label, "161 more items",
        "overflow card a11y label must say 161 more items"
    );
    assert_eq!(
        overflow_node.actions,
        vec!["Open folder"],
        "overflow card must expose Open folder action"
    );
}

#[test]
fn bl2105_arc_cards_stay_within_desktop_bounds() {
    let mut s = setup_gathered_172();
    unfurl(&mut s);

    let hit = s.hit_model(1).expect("sheaf 1 must exist");
    let frames = hit.arc_frames();
    let desktop = Rect {
        x: 0.0,
        y: 0.0,
        w: DESKTOP_W,
        h: DESKTOP_H,
    };

    for (i, frame) in frames.iter().enumerate() {
        let bounds = frame.bounds();
        assert!(
            bounds.x >= desktop.x - 1.0
                && bounds.y >= desktop.y - 1.0
                && bounds.right() <= desktop.right() + 1.0
                && bounds.bottom() <= desktop.bottom() + 1.0,
            "card {i} at ({:.1},{:.1}) size {:.1}x{:.1} exceeds desktop bounds \
             (desktop {}x{}, card bounds x={:.1} y={:.1} r={:.1} b={:.1})",
            frame.centre.x,
            frame.centre.y,
            CARD_W * frame.scale,
            CARD_H * frame.scale,
            DESKTOP_W,
            DESKTOP_H,
            bounds.x,
            bounds.y,
            bounds.right(),
            bounds.bottom(),
        );
    }
}

#[test]
fn bl2105_clicking_overflow_card_opens_folder_in_browser() {
    let mut s = setup_gathered_172();
    unfurl(&mut s);

    let hit = s.hit_model(1).expect("sheaf 1 must exist");
    let frames = hit.arc_frames();
    assert_eq!(frames.len(), MAX_CARDS);

    // The overflow card is the last one (index 11). Click its centre.
    let overflow_centre = frames[MAX_CARDS - 1].centre;
    let actions = click(&mut s, overflow_centre.x, overflow_centre.y, 1000);

    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::OpenFolderInBrowser { sheaf: 1 })),
        "clicking the overflow card must produce OpenFolderInBrowser, got {:?}",
        actions
    );
    // Must NOT produce an OpenItem action for the overflow card.
    assert!(
        !actions.iter().any(|a| matches!(a, Action::OpenItem { index, .. } if *index >= OVERFLOW_ITEM_CARDS)),
        "overflow card click must not produce an OpenItem action"
    );
}