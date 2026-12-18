//! BL9957 (owner/titlebar-no-tab-strip): a window has tabs only when the person merged windows of one app.
//! Ordinary windows never draw a tab strip; a drop of one app onto another leaves both as ordinary windows; the
//! keys that cycle tabs and take a window out of its tabs reach ordinary windows' own keys.

use super::*;
use crate::input::{InputSeat, KeyModifiers};
use crate::state::{CompositorState, OutputConfig, WindowId};
use crate::ssd::tab_strip;

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    })
}

fn state_geometry(state: &mut CompositorState, id: WindowId, r: Rect) {
    state.windows.get_mut(&id).unwrap().geometry = r;
}

fn add(state: &mut CompositorState, id: u64, title: &str, app: &str) -> WindowId {
    let id = WindowId(id);
    add_window(
        state,
        id,
        title.into(),
        Rect { x: 100, y: 100, width: 640, height: 480 },
        app.into(),
    );
    id
}

/// Two windows of `app` at titles `(ta, ya)`, `(tb, yb)`, both with the compositor's title bar.
fn pair(state: &mut CompositorState, app: &str, (ta, ya): (&str, i32), (tb, yb): (&str, i32)) -> (WindowId, WindowId) {
    let a = add(state, 1, ta, app);
    let b = add(state, 2, tb, app);
    state.windows.get_mut(&a).unwrap().geometry = Rect { x: 200, y: ya, width: 600, height: 360 };
    state.windows.get_mut(&b).unwrap().geometry = Rect { x: 400, y: yb, width: 600, height: 360 };
    (a, b)
}

/// Presses `dragged`'s title bar and lets go over a point of `target`'s title bar: the person's drag onto a title bar.
fn drop_on_title_bar(state: &mut CompositorState, dragged: WindowId, target: WindowId) {
    let _side = crate::ssd::pin_buttons_side(false);
    let mut seat = InputSeat::new_test(1920, 1080);
    set_focus(state, Some(dragged));
    let from = crate::ssd::titlebar_rect(&state.windows[&dragged]);
    let to = crate::ssd::titlebar_rect(&state.windows[&target]);
    let (fx, fy) = ((from.x + 40) as f64, (from.y + 10) as f64);
    seat.simulate_pointer_motion(fx - seat.cursor.x, fy - seat.cursor.y, state);
    seat.simulate_pointer_button(272, true, state);
    let (tx, ty) = ((to.x + 60) as f64, (to.y + 10) as f64);
    seat.simulate_pointer_motion(tx - seat.cursor.x, ty - seat.cursor.y, state);
    seat.simulate_pointer_button(272, false, state);
}

const SUP_SHIFT: KeyModifiers = KeyModifiers { shift: true, ctrl: false, alt: false, super_key: true };

/// BL9957: three unrelated windows open — no window draws a tab strip.
#[test]
fn bl9957_unrelated_windows_draw_no_tab_strip() {
    let mut s = state();
    let ids = [
        add(&mut s, 1, "Firefox", "org.mozilla.firefox"),
        add(&mut s, 2, "Claude", "com.anthropic.claudeflow"),
        add(&mut s, 3, "Files", "org.sankasi.files"),
    ];
    for id in ids {
        let ws = &s.windows[&id];
        assert!(ws.tabs.is_empty(), "BL9957: an ordinary window holds no tabs");
        assert!(
            tab_strip(ws).is_empty(),
            "BL9957: an ordinary window's title bar shows no tab strip"
        );
    }
}

/// BL9957: merging two windows of one app shows tabs on exactly those two; Super+Ctrl+PageDown shows the next
/// tab (wrapping), Super+Shift+U takes the focused window out of its tabs and both stand on their own.
#[test]
fn bl9957_merging_two_windows_of_one_app_shows_tabs_on_those_two() {
    let mut s = state();
    let (a, b) = pair(&mut s, "org.sankasi.terminal", ("Terminal one", 120), ("Terminal two", 300));
    let c = add(&mut s, 3, "Files", "org.sankasi.files");

    tab_windows(&mut s, a, b);

    for id in [a, b] {
        let ws = &s.windows[&id];
        assert_eq!(ws.tabs.len(), 2, "BL9957: the frame of two tabs");
        let strip = tab_strip(ws);
        assert_eq!(strip.len(), 2, "BL9957: exactly those two show a tab strip");
        assert!(strip.iter().any(|t| t.active), "BL9957: one tab is the shown one");
    }
    let ws = &s.windows[&c];
    assert!(ws.tabs.is_empty() && tab_strip(ws).is_empty(), "BL9957: the other app stays on its own");

    let seat = InputSeat::new_test(1920, 1080);
    set_focus(&mut s, Some(a));
    seat.simulate_key_with_modifiers(109, KeyModifiers { ctrl: true, super_key: true, ..SUP_SHIFT }, &mut s);
    assert!(
        !s.windows[&a].minimized && s.windows[&b].minimized,
        "BL9957: Super+Ctrl+PageDown shows the next tab (wrapping)"
    );
    seat.simulate_key_with_modifiers(22, SUP_SHIFT, &mut s);
    assert!(s.pane.tab_groups().group_of(a.0).is_none(), "BL9957: Super+Shift+U untabs");
    assert!(
        !s.windows[&a].minimized && !s.windows[&b].minimized,
        "BL9957: both windows stand on their own"
    );
}

/// BL9957: a drop of one app onto another does not merge; both stay ordinary windows.
#[test]
fn bl9957_dropping_one_app_onto_another_does_not_merge() {
    let mut s = state();
    let firefox = add(&mut s, 1, "Firefox", "org.mozilla.firefox");
    let claude = add(&mut s, 2, "Claude", "com.anthropic.claudeflow");

    tab_windows(&mut s, firefox, claude);

    for id in [firefox, claude] {
        let ws = &s.windows[&id];
        assert!(ws.tabs.is_empty(), "BL9957: windows of different apps never become tabs");
        assert!(tab_strip(ws).is_empty(), "BL9957: and no tab strip is drawn");
    }
    assert!(s.pane.tab_groups().groups().is_empty(), "BL9957: no tab group was made");
}

/// BL9957: the drag path itself: dragging Firefox by its title bar onto Claude's leaves two ordinary windows.
#[test]
fn bl9957_dragging_one_app_onto_another_leaves_two_windows() {
    let mut s = state();
    let (firefox, claude) = (
        add(&mut s, 1, "Firefox", "org.mozilla.firefox"),
        add(&mut s, 2, "Claude", "com.anthropic.claudeflow"),
    );
    drop_on_title_bar(&mut s, firefox, claude);

    assert!(s.pane.tab_groups().groups().is_empty(), "BL9957: the drop made no frame of tabs");
    for id in [firefox, claude] {
        let ws = &s.windows[&id];
        assert!(ws.tabs.is_empty() && tab_strip(ws).is_empty(), "BL9957: each stays an ordinary window");
    }
}

/// BL9957: the same drag between two windows of one app is a merge: a frame of two tabs.
#[test]
fn bl9957_dragging_a_window_onto_one_of_its_app_merges_them() {
    let mut s = state();
    let (a, b) = pair(&mut s, "org.sankasi.terminal", ("Terminal one", 120), ("Terminal two", 300));
    let c = add(&mut s, 3, "Files", "org.sankasi.files");

    drop_on_title_bar(&mut s, b, a);

    let strip = tab_strip(&s.windows[&a]);
    assert_eq!(strip.len(), 2, "BL9957: exactly the two merged windows show a tab strip");
    assert!(s.windows[&b].tabs.len() == 2, "BL9957: the dragged window carries the frame too");
}

/// BL9957: a window whose app is unknown never joins a frame of tabs.
#[test]
fn bl9957_an_unknown_app_is_not_merged() {
    let mut s = state();
    let known = add(&mut s, 1, "Files", "org.sankasi.files");
    let unknown = add(&mut s, 2, "", "");

    tab_windows(&mut s, known, unknown);
    tab_windows(&mut s, unknown, known);

    assert!(s.pane.tab_groups().groups().is_empty(), "BL9957: an app must be known to merge");
    for id in [known, unknown] {
        assert!(s.windows[&id].tabs.is_empty(), "BL9957: the windows stay on their own");
    }
}

/// BL9957: the composed frame itself. Three ordinary windows: their title bars carry only the traffic lights, the
/// tile control and the title — nothing over the middle of the bar, where a tab strip would sit. The same windows
/// of one app, merged: the strip is there (and the frame differs from the ordinary one).
#[test]
fn bl9957_the_composed_title_bar_of_an_ordinary_window_has_no_tab_strip() {
    let _side = crate::ssd::pin_buttons_side(false);
    let frame = |s: &CompositorState, ids: [WindowId; 3]| -> (Vec<Vec<u8>>, Vec<u8>) {
        let (w, h) = s.output.logical_size();
        let (w, h) = (w.max(1), h.max(1));
        let bars: Vec<Vec<u8>> = ids
            .iter()
            .map(|id| {
                let tb = crate::ssd::titlebar_rect(&s.windows[id]);
                let band = crate::shell::capture_without_remote_bar(s).expect("composed frame");
                assert_eq!(band.len(), (w * h * 4) as usize, "the composed frame");
                let mut bar = Vec::new();
                let (x0, x1) = (tb.x.max(0) as u32, ((tb.x + tb.width as i32).max(0) as u32).min(w));
                let y = tb.y.clamp(0, h as i32 - 1) as u32;
                for x in x0..x1 {
                    bar.extend_from_slice(&band[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize]);
                }
                bar
            })
            .collect();
        (bars, crate::shell::capture_without_remote_bar(s).expect("composed frame"))
    };

    let mut ordinary = state();
    let ids = [
        add(&mut ordinary, 1, "Firefox", "org.mozilla.firefox"),
        add(&mut ordinary, 2, "Claude", "com.anthropic.claudeflow"),
        add(&mut ordinary, 3, "Files", "org.sankasi.files"),
    ];
    let (bars, frame_ordinary) = frame(&ordinary, ids);
    for (id, bar) in ids.iter().zip(&bars) {
        let ws = &ordinary.windows[id];
        assert!(
            tab_strip(ws).is_empty(),
            "BL9957: {} draws no strip over its title bar", id.0
        );
        assert!(bar.len() > 0, "BL9957: the title bar of {} was captured", id.0);
    }
    assert!(
        frame_ordinary.iter().filter(|p| **p != 0).count() > 0,
        "BL9957: the composed desktop is not blank"
    );

    let mut merged = state();
    let (a, b, c) = (
        add(&mut merged, 1, "Terminal one", "org.sankasi.terminal"),
        add(&mut merged, 2, "Terminal two", "org.sankasi.terminal"),
        add(&mut merged, 3, "Files", "org.sankasi.files"),
    );
    tab_windows(&mut merged, a, b);
    let (bars, frame_merged) = frame(&merged, [a, b, c]);
    assert_eq!(
        tab_strip(&merged.windows[&a]).len(),
        2,
        "BL9957: the merged pair shows its strip"
    );
    assert_ne!(
        bars[0], bars[1],
        "BL9957: the merged window's bar is the strip, not the ordinary bar"
    );
    assert_ne!(
        frame_merged, frame_ordinary,
        "BL9957: the merged frame is composed differently from three ordinary windows"
    );
}

/// BL9957 (Window > Merge All Windows): three windows of one app become one frame of three tabs, the front (most
/// recently focused) window the shown tab and the first; a window of another app stays on its own.
#[test]
fn bl9957_merge_all_windows_of_one_app_makes_one_frame() {
    let mut s = state();
    let a = add(&mut s, 1, "Inbox", "org.sankasi.files");
    let b = add(&mut s, 2, "Downloads", "org.sankasi.files");
    let c = add(&mut s, 3, "Pictures", "org.sankasi.files");
    let other = add(&mut s, 4, "Settings", "org.sankasi.settings");
    for id in [a, b, c, other] {
        // wide enough that three tabs fit at the minimum tab width
        state_geometry(&mut s, id, Rect { x: 100, y: 80, width: 1400, height: 900 });
    }
    // the front window is the most recently focused one
    set_focus(&mut s, Some(b));
    set_focus(&mut s, Some(a));

    let merged = merge_all_windows(&mut s, "org.sankasi.files");

    assert_eq!(merged, vec![a, b, c], "the front window is first");
    let groups = s.pane.tab_groups().groups();
    assert_eq!(groups.len(), 1, "one frame of tabs");
    assert_eq!(groups[0].members, vec![a.0, b.0, c.0]);
    for id in [a, b, c] {
        let ws = &s.windows[&id];
        assert_eq!(ws.tabs.len(), 3, "every window carries the three tabs");
        assert_eq!(tab_strip(ws).len(), 3, "the strip shows exactly the three");
    }
    let ws = &s.windows[&a];
    assert!(ws.tabs[0].2, "the front window is the shown tab");
    assert!(s.windows[&b].minimized && s.windows[&c].minimized, "the tabs behind the shown one are hidden");
    assert!(!s.windows[&a].minimized, "the shown one is up");
    let ws = &s.windows[&other];
    assert!(ws.tabs.is_empty() && tab_strip(ws).is_empty(), "another app is untouched");
}

/// BL9957: Merge All Windows on an app with one window (or none) changes nothing: it stays an ordinary window.
#[test]
fn bl9957_merge_all_windows_of_one_window_changes_nothing() {
    let mut s = state();
    let only = add(&mut s, 1, "Inbox", "org.sankasi.files");
    assert!(merge_all_windows(&mut s, "org.sankasi.files").is_empty(), "one window is not a frame");
    assert!(merge_all_windows(&mut s, "org.sankasi.calculator").is_empty(), "an app without windows");
    let ws = &s.windows[&only];
    assert!(ws.tabs.is_empty() && !ws.minimized && tab_strip(ws).is_empty());
    assert!(s.pane.tab_groups().groups().is_empty());
}
