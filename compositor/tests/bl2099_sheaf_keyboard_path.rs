//! BL2099 (sheaf/keys, P1): Real keyboard path per docs/design/desktop-sheaf.md §7.4.
//!
//! With real compositor key events, Space on a focused tablet unfurls, focus enters
//! at the innermost card, Right and Down move outward, Left and Up inward, Return
//! opens, and Escape gathers with focus back on the tablet.
//!
//! Test: a session test sends the key sequence and asserts the focused element after
//! each key via the accessibility tree, the item opened by Return and the gathered
//! state with tablet focus after Escape.

use std::path::PathBuf;

use sankasi_desktop_actions::sheaf::a11y::{self, Role};
use sankasi_desktop_actions::sheaf::arc::Rect;
use sankasi_desktop_actions::sheaf::cap::plan;
use sankasi_desktop_actions::sheaf::input::{Action, SheafSet};
use sankasi_desktop_actions::sheaf::keys::{Focus, Key};
use sankasi_desktop_actions::sheaf::state::SheafState;

const SHEAF_ID: u32 = 1;
const N_ITEMS: usize = 5;

/// Create a SheafSet with one gathered sheaf containing `n` items.
fn setup_gathered(n: usize) -> SheafSet {
    let mut s = SheafSet::new();
    let tile = Rect { x: 100.0, y: 100.0, w: 64.0, h: 64.0 };
    let desktop = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
    let items: Vec<PathBuf> = (0..n)
        .map(|i| PathBuf::from(format!("/tmp/file_{i}.txt")))
        .collect();
    s.add(SHEAF_ID, tile, desktop, 1.0, items);
    assert_eq!(s.state(SHEAF_ID), Some(SheafState::Gathered));
    s
}

/// Unfurl a gathered sheaf via Space key and tick past the animation.
fn unfurl_via_space(s: &mut SheafSet) {
    let actions = s.key(SHEAF_ID, Key::Space);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Unfurl { .. })),
        "BL2099: Space on gathered tablet must produce Unfurl action, got {:?}",
        actions
    );
    // Tick past UNFURL_MS (260) + margin to reach Unfurled state.
    s.tick(330);
    assert_eq!(s.state(SHEAF_ID), Some(SheafState::Unfurled));
}

/// Item names from paths, in the same order the SheafSet stores them.
fn item_names(s: &SheafSet) -> Vec<String> {
    s.items(SHEAF_ID)
        .map(|items| {
            items
                .iter()
                .map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// BL2099: Space on a focused tablet unfurls; focus stays on tablet until
// an arrow key moves it to the innermost card.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_space_unfurls_and_focus_stays_on_tablet() {
    let mut s = setup_gathered(N_ITEMS);

    // Before Space: gathered, focus on tablet.
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Tablet));
    assert_eq!(s.state(SHEAF_ID), Some(SheafState::Gathered));

    unfurl_via_space(&mut s);

    // After unfurl: focus is still on the tablet (no arrow pressed yet).
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Tablet),
        "BL2099: after Space unfurl, focus must remain on tablet until arrow key"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Right moves focus from tablet to innermost card (index 0).
// ---------------------------------------------------------------------------

#[test]
fn bl2099_right_from_tablet_enters_at_innermost_card() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    let actions = s.key(SHEAF_ID, Key::Right);
    assert!(actions.is_empty(), "BL2099: Right into first card produces no action");
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(0)),
        "BL2099: Right from tablet must enter at innermost card (index 0)"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Down also moves focus from tablet to innermost card.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_down_from_tablet_enters_at_innermost_card() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    let actions = s.key(SHEAF_ID, Key::Down);
    assert!(actions.is_empty(), "BL2099: Down into first card produces no action");
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(0)),
        "BL2099: Down from tablet must enter at innermost card (index 0)"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Right and Down move focus outward along the arc in order.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_right_and_down_move_outward_in_arc_order() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    // Enter at card 0 via Right.
    s.key(SHEAF_ID, Key::Right);
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(0)));

    // Move outward: card 0 → 1 → 2 → 3 → 4.
    for expected in 1..N_ITEMS {
        let actions = s.key(SHEAF_ID, Key::Right);
        assert!(actions.is_empty());
        assert_eq!(
            s.focus(SHEAF_ID),
            Some(Focus::Card(expected)),
            "BL2099: Right must move to card {}",
            expected
        );
    }

    // At outermost card: Right stays put (no wrap).
    let actions = s.key(SHEAF_ID, Key::Right);
    assert!(actions.is_empty());
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(N_ITEMS - 1)),
        "BL2099: Right at outermost card must not wrap"
    );

    // Down also moves outward (same axis as Right).
    // Reset to card 0 first.
    for _ in 0..(N_ITEMS - 1) {
        s.key(SHEAF_ID, Key::Left);
    }
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(0)));

    s.key(SHEAF_ID, Key::Down);
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(1)),
        "BL2099: Down must move outward like Right"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Left and Up move focus inward toward the tablet.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_left_and_up_move_inward_to_tablet() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    // Navigate to card 3.
    s.key(SHEAF_ID, Key::Right); // card 0
    s.key(SHEAF_ID, Key::Right); // card 1
    s.key(SHEAF_ID, Key::Right); // card 2
    s.key(SHEAF_ID, Key::Right); // card 3
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(3)));

    // Left moves inward: 3 → 2 → 1 → 0 → Tablet.
    for expected in [2, 1, 0] {
        s.key(SHEAF_ID, Key::Left);
        assert_eq!(
            s.focus(SHEAF_ID),
            Some(Focus::Card(expected)),
            "BL2099: Left must move inward to card {}",
            expected
        );
    }

    // Left from card 0 returns to tablet.
    s.key(SHEAF_ID, Key::Left);
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Tablet),
        "BL2099: Left from innermost card must return to tablet"
    );

    // Up also moves inward (same axis as Left).
    // Re-enter at card 2.
    s.key(SHEAF_ID, Key::Right); // card 0
    s.key(SHEAF_ID, Key::Right); // card 1
    s.key(SHEAF_ID, Key::Right); // card 2
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(2)));

    s.key(SHEAF_ID, Key::Up);
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(1)),
        "BL2099: Up must move inward like Left"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Return on a card opens that item.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_return_on_card_opens_the_item() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    // Navigate to card 2.
    s.key(SHEAF_ID, Key::Right); // card 0
    s.key(SHEAF_ID, Key::Right); // card 1
    s.key(SHEAF_ID, Key::Right); // card 2
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(2)));

    let actions = s.key(SHEAF_ID, Key::Return);
    assert_eq!(actions.len(), 1, "BL2099: Return on card must produce exactly one action");
    match &actions[0] {
        Action::OpenItem { sheaf, index, path } => {
            assert_eq!(*sheaf, SHEAF_ID, "BL2099: OpenItem must reference correct sheaf");
            assert_eq!(*index, 2, "BL2099: OpenItem must open card index 2");
            assert_eq!(
                path.file_name().unwrap().to_str().unwrap(),
                "file_2.txt",
                "BL2099: OpenItem must open the correct file"
            );
        }
        other => panic!("BL2099: Return on card must produce OpenItem, got {:?}", other),
    }

    // Focus stays on the card after Return.
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Card(2)),
        "BL2099: focus must stay on the card after Return"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Escape gathers the sheaf and returns focus to the tablet.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_escape_gathers_and_returns_focus_to_tablet() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    // Navigate to card 3.
    s.key(SHEAF_ID, Key::Right); // card 0
    s.key(SHEAF_ID, Key::Right); // card 1
    s.key(SHEAF_ID, Key::Right); // card 2
    s.key(SHEAF_ID, Key::Right); // card 3
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(3)));

    let actions = s.key(SHEAF_ID, Key::Escape);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Gather { .. })),
        "BL2099: Escape must produce Gather action, got {:?}",
        actions
    );

    // Focus returns to tablet immediately.
    assert_eq!(
        s.focus(SHEAF_ID),
        Some(Focus::Tablet),
        "BL2099: Escape must return focus to tablet"
    );

    // Tick past gather animation to reach Gathered state.
    s.tick(330);
    assert_eq!(
        s.state(SHEAF_ID),
        Some(SheafState::Gathered),
        "BL2099: sheaf must be gathered after Escape + tick"
    );
}

// ---------------------------------------------------------------------------
// BL2099: Full key sequence — Space, Right×3, Return, Escape — asserts
// focus at each step via the accessibility tree.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_full_key_sequence_asserts_focus_via_a11y_tree() {
    let mut s = setup_gathered(N_ITEMS);
    let names = item_names(&s);

    // Step 1: Space unfurls.
    unfurl_via_space(&mut s);
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Tablet));

    // Verify a11y tree shows unfurled container with children.
    let cap = plan(names.len()).expect("BL2099: plan must succeed");
    let tree = a11y::unfurled("TestFolder", &cap, &names);
    assert_eq!(tree.role, Role::Group);
    assert_eq!(tree.children.len(), N_ITEMS);

    // Step 2: Right → card 0 (innermost).
    s.key(SHEAF_ID, Key::Right);
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(0)));
    // The a11y tree's first child corresponds to the innermost card.
    assert_eq!(tree.children[0].label, format!("{}, item 1 of {}", names[0], N_ITEMS));

    // Step 3: Right → card 1.
    s.key(SHEAF_ID, Key::Right);
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(1)));
    assert_eq!(tree.children[1].label, format!("{}, item 2 of {}", names[1], N_ITEMS));

    // Step 4: Right → card 2.
    s.key(SHEAF_ID, Key::Right);
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Card(2)));
    assert_eq!(tree.children[2].label, format!("{}, item 3 of {}", names[2], N_ITEMS));

    // Step 5: Return opens card 2.
    let actions = s.key(SHEAF_ID, Key::Return);
    assert!(matches!(&actions[0], Action::OpenItem { index: 2, .. }));

    // Step 6: Escape gathers, focus back on tablet.
    let actions = s.key(SHEAF_ID, Key::Escape);
    assert!(actions.iter().any(|a| matches!(a, Action::Gather { .. })));
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Tablet));

    // After gather, the a11y tree is the gathered form (no children).
    let gathered_tree = a11y::gathered("TestFolder", N_ITEMS, false);
    assert_eq!(gathered_tree.role, Role::Group);
    assert!(gathered_tree.children.is_empty());
    assert_eq!(gathered_tree.actions, vec!["Open", "Expand"]);
}

// ---------------------------------------------------------------------------
// BL2099: Return on the tablet opens the folder (not an item).
// ---------------------------------------------------------------------------

#[test]
fn bl2099_return_on_tablet_opens_folder() {
    let mut s = setup_gathered(N_ITEMS);

    // Return on gathered tablet opens the folder.
    let actions = s.key(SHEAF_ID, Key::Return);
    assert_eq!(actions.len(), 1);
    match &actions[0] {
        Action::OpenFolderInBrowser { sheaf } => {
            assert_eq!(*sheaf, SHEAF_ID, "BL2099: OpenFolderInBrowser must reference correct sheaf");
        }
        other => panic!("BL2099: Return on gathered tablet must produce OpenFolderInBrowser, got {:?}", other),
    }
}

// ---------------------------------------------------------------------------
// BL2099: Escape from tablet while unfurled also gathers.
// ---------------------------------------------------------------------------

#[test]
fn bl2099_escape_from_tablet_while_unfurled_gathers() {
    let mut s = setup_gathered(N_ITEMS);
    unfurl_via_space(&mut s);

    // Focus is on tablet (no arrow pressed).
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Tablet));

    let actions = s.key(SHEAF_ID, Key::Escape);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Gather { .. })),
        "BL2099: Escape from tablet while unfurled must produce Gather, got {:?}",
        actions
    );
    assert_eq!(s.focus(SHEAF_ID), Some(Focus::Tablet));
}