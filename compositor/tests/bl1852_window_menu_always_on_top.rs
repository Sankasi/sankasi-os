//! BL1852: Title bar menu — Alt+Space opens the window menu, choosing Always on
//! top keeps the window above later-raised siblings, and the menu shows the tick.
//!
//! Creates two fixture windows, opens the menu on the first via Alt+Space,
//! navigates to "Always on top" and activates it with Enter. Asserts:
//! 1. The window is added to `always_on_top` and sits at the top of the
//!    stacking order even after the sibling is focused (raised).
//! 2. Re-opening the menu shows "checked" on the Always on top item.

use sankasi_compositor::input::{InputSeat, KeyModifiers};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::window_menu::Item;
use sankasi_compositor::windows;

const ALT: KeyModifiers = KeyModifiers { shift: false, ctrl: false, alt: true, super_key: false };
const NONE: KeyModifiers = KeyModifiers { shift: false, ctrl: false, alt: false, super_key: false };
const SPACE: u32 = 57;
const DOWN: u32 = 108;
const ENTER: u32 = 28;

/// BL3564: find the menu index of an Item by identity instead of a fixed count,
/// so adding or reordering items (e.g. BL2747 MoveToDisplay) does not break navigation.
fn item_index(item: Item) -> usize {
    Item::ALL.iter().position(|i| *i == item).unwrap()
}

fn desk() -> (CompositorState, InputSeat) {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1852".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    });
    s.display_modes.reduced_motion = true;
    // Two fixture windows: Window 1 (focused initially) and Window 2.
    windows::add_window(
        &mut s, WindowId(1), "Window 1".into(),
        Rect { x: 100, y: 100, width: 600, height: 400 },
        "com.test.app".into(),
    );
    windows::add_window(
        &mut s, WindowId(2), "Window 2".into(),
        Rect { x: 200, y: 200, width: 600, height: 400 },
        "com.test.app".into(),
    );
    s.motion.active.clear();
    windows::activate(&mut s, WindowId(1));
    let seat = InputSeat::new_test(1920, 1080);
    (s, seat)
}

/// BL3564: Navigate the open menu to the Always on top item by identity
/// instead of a fixed index. Presses Down until the menu's current item
/// matches AlwaysOnTop, correctly handling any combination of disabled items
/// that the arrow navigation skips. Adding items (e.g. BL2747 MoveToDisplay)
/// or changing enabled state never breaks this test.
fn select_always_on_top(s: &mut CompositorState, seat: &InputSeat) {
    let target = item_index(Item::AlwaysOnTop);
    // Press Down until we land on AlwaysOnTop; the menu skips disabled items
    // internally, so we cannot pre-compute the press count from array indices.
    for _ in 0..Item::ALL.len() {
        if s.window_menu.as_ref().unwrap().index == target {
            break;
        }
        seat.simulate_key_with_modifiers(DOWN, NONE, s);
    }
    assert_eq!(
        s.window_menu.as_ref().unwrap().index, target,
        "BL1852: must be on Always on top item (index {})", target
    );
    seat.simulate_key_with_modifiers(ENTER, NONE, s);
}

/// BL1852: opening the menu by Alt+Space, choosing Always on top, keeps the
/// window above a later-raised sibling and the menu shows the tick.
#[test]
fn bl1852_alt_space_always_on_top_keeps_window_above_and_shows_tick() {
    let (mut s, seat) = desk();

    // Open the window menu on Window 1 via Alt+Space.
    seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
    assert!(s.window_menu.is_some(), "BL1852: Alt+Space must open the window menu");
    assert_eq!(s.window_menu.as_ref().unwrap().window, WindowId(1));

    // Choose Always on top.
    select_always_on_top(&mut s, &seat);
    // BL3374/BL3564: close() starts an 80 ms animation; advance past it so
    // finish_close drops the menu before we assert it is gone.
    if let Some(m) = s.window_menu.as_mut() {
        m.closing = Some(std::time::Instant::now() - std::time::Duration::from_millis(200));
    }
    sankasi_compositor::window_menu::finish_close(&mut s);
    assert!(s.window_menu.is_none(), "BL1852: menu closes after selecting Always on top");
    assert!(
        s.always_on_top.contains(&WindowId(1)),
        "BL1852: Window 1 must be in always_on_top set"
    );

    // Window 1 must be at the top of the stacking order.
    assert_eq!(
        *windows::stacking_order(&s).last().unwrap(),
        WindowId(1),
        "BL1852: always-on-top window must be above all others"
    );

    // Focus (raise) Window 2 — the always-on-top Window 1 must stay above.
    windows::activate(&mut s, WindowId(2));
    assert_eq!(
        *windows::stacking_order(&s).last().unwrap(),
        WindowId(1),
        "BL1852: always-on-top window stays above a later-raised sibling"
    );

    // Re-open the menu on Window 1 and verify the tick.
    windows::activate(&mut s, WindowId(1));
    seat.simulate_key_with_modifiers(SPACE, ALT, &mut s);
    let menu = sankasi_compositor::window_menu::a11y(&s)
        .expect("BL1852: menu must be open for tick assertion");
    // BL3564: find AlwaysOnTop by identity instead of fixed index.
    let aot_idx = item_index(Item::AlwaysOnTop);
    let always_item = &menu["children"][aot_idx];
    assert_eq!(
        always_item["name"].as_str().unwrap(),
        "Always on Top",
        "BL1852: item at AlwaysOnTop index must be Always on Top"
    );
    let states: Vec<&str> = always_item["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        states.contains(&"checked"),
        "BL1852: Always on top must show checked tick, got states: {:?}",
        states
    );
}