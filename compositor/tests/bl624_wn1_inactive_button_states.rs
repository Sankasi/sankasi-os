//! BL624: WN1 hover and inactive button states — unfocused title-bar buttons
//! render at reduced opacity (muted colours) distinct from hover-brightened state.
//! Two-window pixel comparison test verifies that:
//! - Focused window buttons use active theme tokens (ctl_minimize/maximize/close)
//! - Unfocused window buttons use inactive theme tokens (ctl_*_inactive)
//! - The two sets of button centre pixels differ, proving distinct rendering

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const TOP_BAR_HEIGHT: u32 = 32;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL624-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Sample a single pixel from an RGBA buffer at (x, y).
fn sample_pixel(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let idx = ((y * w + x) * 4) as usize;
    if idx + 2 < pixels.len() {
        [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
    } else {
        [0, 0, 0]
    }
}

/// Check if two RGB colours are within tolerance (per-channel).
fn colour_close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
}

/// BL624: focused and unfocused window buttons must render different colours.
/// This proves the compositor applies distinct inactive vs active button tokens.
#[test]
fn bl624_focused_and_unfocused_buttons_differ() {
    let mut state = headless_state();

    // Create two windows: one focused, one unfocused.
    let wid_focused = WindowId(1);
    let wid_unfocused = WindowId(2);

    windows::add_window(
        &mut state,
        wid_focused,
        "Focused App".into(),
        Rect {
            x: 50,
            y: 50 + TOP_BAR_HEIGHT as i32,
            width: 600,
            height: 400,
        },
        "com.test.focused".into(),
    );
    windows::add_window(
        &mut state,
        wid_unfocused,
        "Unfocused App".into(),
        Rect {
            x: 700,
            y: 50 + TOP_BAR_HEIGHT as i32,
            width: 600,
            height: 400,
        },
        "com.test.unfocused".into(),
    );

    // Focus only the first window.
    windows::set_focus(&mut state, Some(wid_focused));

    let ws_focused = state.windows.get(&wid_focused).unwrap();
    let ws_unfocused = state.windows.get(&wid_unfocused).unwrap();
    assert!(ws_focused.focused, "BL624: first window must be focused");
    assert!(!ws_unfocused.focused, "BL624: second window must be unfocused");
    assert!(ws_focused.chrome, "BL624: focused window must have chrome");
    assert!(ws_unfocused.chrome, "BL624: unfocused window must have chrome");

    let look = SsdLook::for_state(&state);
    let btn_rects_focused = ssd::button_rects(ws_focused);
    let btn_rects_unfocused = ssd::button_rects(ws_unfocused);

    // Render both windows' SSD title bars into separate buffers.
    let (w, h) = (1920u32, 1080u32);
    let mut buf_focused = vec![0u8; (w * h * 4) as usize];
    let mut buf_unfocused = vec![0u8; (w * h * 4) as usize];

    shell::draw_ssd(&mut buf_focused, w, h, ws_focused, wid_focused.0 as u32, &look);
    shell::draw_ssd(&mut buf_unfocused, w, h, ws_unfocused, wid_unfocused.0 as u32, &look);

    // Compare button centre pixels: they must differ between focused and unfocused.
    let names = ["minimise", "maximise", "close"];
    for (i, name) in names.iter().enumerate() {
        let rf = btn_rects_focused[i];
        let ru = btn_rects_unfocused[i];
        assert!(
            rf.width > 0 && rf.height > 0,
            "BL624: focused {} button rect must be non-zero",
            name
        );
        assert!(
            ru.width > 0 && ru.height > 0,
            "BL624: unfocused {} button rect must be non-zero",
            name
        );

        // Sample centre pixel of each button.
        let cx_f = rf.x + (rf.width / 2) as i32;
        let cy_f = rf.y + (rf.height / 2) as i32;
        let cx_u = ru.x + (ru.width / 2) as i32;
        let cy_u = ru.y + (ru.height / 2) as i32;

        let px_focused = sample_pixel(&buf_focused, w, cx_f as u32, cy_f as u32);
        let px_unfocused = sample_pixel(&buf_unfocused, w, cx_u as u32, cy_u as u32);

        // The two pixels must NOT be close — inactive buttons use muted tokens.
        assert!(
            !colour_close(px_focused, px_unfocused, 10),
            "BL624: {} button centre must differ between focused {:?} and unfocused {:?} \
             (inactive buttons must render at reduced opacity / muted colour)",
            name,
            px_focused,
            px_unfocused
        );
    }
}

/// BL624: unfocused buttons must match the ctl_inactive theme tokens.
#[test]
fn bl624_unfocused_buttons_match_inactive_tokens() {
    let mut state = headless_state();

    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Unfocused Only".into(),
        Rect {
            x: 100,
            y: 100 + TOP_BAR_HEIGHT as i32,
            width: 800,
            height: 600,
        },
        "com.test.unfocused".into(),
    );
    // Do NOT set focus — window stays unfocused.
    windows::set_focus(&mut state, None);

    let ws = state.windows.get(&wid).unwrap();
    assert!(!ws.focused, "BL624: window must be unfocused");

    let look = SsdLook::for_state(&state);
    let btn_rects = ssd::button_rects(ws);

    let (w, h) = (1920u32, 1080u32);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    shell::draw_ssd(&mut buf, w, h, ws, wid.0 as u32, &look);

    let names = ["minimise", "maximise", "close"];
    for (i, name) in names.iter().enumerate() {
        let r = btn_rects[i];
        let cx = r.x + (r.width / 2) as i32;
        let cy = r.y + (r.height / 2) as i32;
        let px = sample_pixel(&buf, w, cx as u32, cy as u32);
        // docs/design/gap-list.md item 21: an inactive traffic light is drawn at opacity 0.6 (BL624, ssd_paint), so the pixel
        // is the ctl_inactive token blended 60/40 with the inactive title bar, not the bare token.
        let token = look.ctl_inactive[i];
        let expected: [u8; 3] = [0, 1, 2].map(|c| {
            (token[c] as f32 * 0.6 + look.bar_inactive_top[c] as f32 * 0.4).round() as u8
        });

        assert!(
            colour_close(px, expected, 15),
            "BL624: unfocused {} button centre {:?} must match ctl_inactive token at 60 % over the bar {:?} (tol 15)",
            name,
            px,
            expected
        );
    }
}

/// BL624: focused buttons must match the active ctl theme tokens (not inactive).
#[test]
fn bl624_focused_buttons_match_active_tokens() {
    let mut state = headless_state();

    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Focused Only".into(),
        Rect {
            x: 100,
            y: 100 + TOP_BAR_HEIGHT as i32,
            width: 800,
            height: 600,
        },
        "com.test.focused".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.focused, "BL624: window must be focused");

    let look = SsdLook::for_state(&state);
    let btn_rects = ssd::button_rects(ws);

    let (w, h) = (1920u32, 1080u32);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    shell::draw_ssd(&mut buf, w, h, ws, wid.0 as u32, &look);

    let names = ["minimise", "maximise", "close"];
    for (i, name) in names.iter().enumerate() {
        let r = btn_rects[i];
        let cx = r.x + (r.width / 2) as i32;
        let cy = r.y + (r.height / 2) as i32;
        let px = sample_pixel(&buf, w, cx as u32, cy as u32);
        let expected = look.ctl[i];

        assert!(
            colour_close(px, expected, 15),
            "BL624: focused {} button centre {:?} must match active ctl token {:?} (tol 15)",
            name,
            px,
            expected
        );
    }
}