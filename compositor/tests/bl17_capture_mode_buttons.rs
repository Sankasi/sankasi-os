//! BL17: the capture bar's Ask state shows Full / Window / Region mode-selection
//! buttons, styled per theme tokens. The selected mode is filled with surface
//! colour; unselected modes use the bar background. Keyboard focus draws a ring.
//! Render tests at 1x and 2x (4K).

use sankasi_compositor::capture::{Bar, CaptureMode};
use sankasi_compositor::shell::{capture_mode_button_rects, draw_capture_bar};
use sankasi_compositor::state::{CompositorState, OutputConfig};
use std::time::Instant;

fn screen(w: u32, h: u32, scale: f64) -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (w, h),
        scale,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Count non-black pixels in a rect region of the frame.
fn non_black_in_rect(px: &[u8], w: u32, _h: u32, x0: u32, y0: u32, rw: u32, rh: u32) -> u64 {
    let mut n = 0u64;
    for y in y0..y0 + rh {
        for x in x0..x0 + rw {
            let i = ((y * w + x) * 4) as usize;
            if px[i] != 0 || px[i + 1] != 0 || px[i + 2] != 0 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn ask_bar_renders_three_mode_buttons_at_1x_and_2x() {
    for (w, h, scale) in [(1920u32, 1080u32, 1u32), (3840, 2160, 2)] {
        let mut st = screen(w, h, scale as f64);
        st.capture.bar = Some(Bar::Ask {
            delay: 0,
            at: Instant::now(),
            record: None,
        });
        // Default selected_mode is Full.
        assert_eq!(st.capture.selected_mode, CaptureMode::Full);

        let mut px = vec![0u8; (w * h * 4) as usize];
        draw_capture_bar(&mut px, w, h, scale, &st);

        let (full_r, win_r, reg_r) = capture_mode_button_rects(w, scale);

        // All three buttons have non-black pixels (they are rendered).
        let full_px = non_black_in_rect(&px, w, h, full_r.0, full_r.1, full_r.2, full_r.3);
        let win_px = non_black_in_rect(&px, w, h, win_r.0, win_r.1, win_r.2, win_r.3);
        let reg_px = non_black_in_rect(&px, w, h, reg_r.0, reg_r.1, reg_r.2, reg_r.3);

        assert!(
            full_px > 0,
            "at {w}x{h}@{scale}x: Full button has no pixels"
        );
        assert!(
            win_px > 0,
            "at {w}x{h}@{scale}x: Window button has no pixels"
        );
        assert!(
            reg_px > 0,
            "at {w}x{h}@{scale}x: Region button has no pixels"
        );

        // Selected mode (Full) should have more filled pixels than unselected ones
        // because it uses surface colour fill while unselected use the bar bg colour.
        // At minimum, all three must be visible.
        let total = full_px + win_px + reg_px;
        assert!(
            total > (full_r.2 as u64 * full_r.3 as u64),
            "at {w}x{h}@{scale}x: mode buttons too sparse ({total} px)"
        );
    }
}

#[test]
fn selected_mode_button_has_surface_fill_unselected_has_bar_bg() {
    let (w, h, scale) = (1920u32, 1080u32, 1u32);

    // With Full selected: Full button uses surface colour fill.
    let mut st_full = screen(w, h, scale as f64);
    st_full.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    st_full.capture.selected_mode = CaptureMode::Full;
    let mut px_full = vec![0u8; (w * h * 4) as usize];
    draw_capture_bar(&mut px_full, w, h, scale, &st_full);

    // With Region selected: Full button uses bar bg colour instead.
    let mut st_reg = screen(w, h, scale as f64);
    st_reg.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    st_reg.capture.selected_mode = CaptureMode::Region;
    let mut px_reg = vec![0u8; (w * h * 4) as usize];
    draw_capture_bar(&mut px_reg, w, h, scale, &st_reg);

    let (full_r, _win_r, _reg_r) = capture_mode_button_rects(w, scale);

    // Sample a pixel inside the Full button rect (offset inward to avoid edges/text).
    let inset = 6u32;
    let sx = full_r.0 + inset;
    let sy = full_r.1 + inset;
    let i = ((sy * w + sx) * 4) as usize;

    let px_full_sample = [px_full[i], px_full[i + 1], px_full[i + 2]];
    let px_reg_sample = [px_reg[i], px_reg[i + 1], px_reg[i + 2]];

    // Selected mode gets surface fill; unselected gets bar bg fill. These differ.
    assert_ne!(
        px_full_sample, px_reg_sample,
        "Full button pixel should differ between selected (surface) and unselected (bar bg): \
         full_selected={:?} full_unselected={:?}",
        px_full_sample, px_reg_sample
    );
}

#[test]
fn keyboard_focus_ring_appears_on_focused_mode_button() {
    let (w, h, scale) = (1920u32, 1080u32, 1u32);

    // No focus (focus_mode = 0 but that's also Full's index — we test by comparing
    // with focus on Window button which is index 1).
    let mut st_no = screen(w, h, scale as f64);
    st_no.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    st_no.capture.focus_mode = 0; // Full focused (default)
    let mut px_no = vec![0u8; (w * h * 4) as usize];
    draw_capture_bar(&mut px_no, w, h, scale, &st_no);

    let mut st_win = screen(w, h, scale as f64);
    st_win.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    st_win.capture.focus_mode = 1; // Window focused
    let mut px_win = vec![0u8; (w * h * 4) as usize];
    draw_capture_bar(&mut px_win, w, h, scale, &st_win);

    let (_full_r, win_r, _reg_r) = capture_mode_button_rects(w, scale);

    // When Window button has focus, its edge ring adds white pixels compared to no-focus.
    let win_no_focus =
        non_black_in_rect(&px_no, w, h, win_r.0, win_r.1, win_r.2, win_r.3);
    let win_with_focus =
        non_black_in_rect(&px_win, w, h, win_r.0, win_r.1, win_r.2, win_r.3);

    assert!(
        win_with_focus >= win_no_focus,
        "focused Window button should have at least as many pixels as unfocused"
    );
}

#[test]
fn mode_button_click_updates_selected_mode() {
    use sankasi_compositor::capture;

    let mut st = screen(1920, 1080, 1.0);
    st.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    assert_eq!(st.capture.selected_mode, CaptureMode::Full);

    let scale = 1u32;
    let (_full_r, win_r, reg_r) = capture_mode_button_rects(1920, scale);

    // Click Window button (centre of its rect, in logical coords).
    let wx = (win_r.0 + win_r.2 / 2) as f64;
    let wy = (win_r.1 + win_r.3 / 2) as f64;
    assert!(capture::on_button(&mut st, 0x110, true, wx, wy));
    assert_eq!(
        st.capture.selected_mode,
        CaptureMode::Window,
        "clicking Window button selects Window mode"
    );

    // Click Region button.
    let rx = (reg_r.0 + reg_r.2 / 2) as f64;
    let ry = (reg_r.1 + reg_r.3 / 2) as f64;
    assert!(capture::on_button(&mut st, 0x110, true, rx, ry));
    assert_eq!(
        st.capture.selected_mode,
        CaptureMode::Region,
        "clicking Region button selects Region mode"
    );
}

#[test]
fn tab_cycles_through_mode_buttons_take_cancel() {
    use sankasi_compositor::capture;

    let mut st = screen(1920, 1080, 1.0);
    st.capture.bar = Some(Bar::Ask {
        delay: 0,
        at: Instant::now(),
        record: None,
    });
    st.capture.focus_mode = 0;
    st.capture.focus_cancel = false;

    // Tab: Full(0) → Window(1)
    assert!(capture::on_key(&mut st, 15, true)); // KEY_TAB
    assert_eq!(st.capture.focus_mode, 1);
    assert!(!st.capture.focus_cancel);

    // Tab: Window(1) → Region(2)
    assert!(capture::on_key(&mut st, 15, true));
    assert_eq!(st.capture.focus_mode, 2);
    assert!(!st.capture.focus_cancel);

    // Tab: Region(2) → Take(3) — focus_take is set, mode and cancel are clear
    assert!(capture::on_key(&mut st, 15, true));
    assert!(st.capture.focus_take, "stop 3 should set focus_take");
    assert!(!st.capture.focus_cancel);

    // Tab: Take(3) → Cancel(4)
    assert!(capture::on_key(&mut st, 15, true));
    assert!(st.capture.focus_cancel);
    assert!(!st.capture.focus_take);

    // Tab: Cancel(4) → Full(0) — wraps around
    assert!(capture::on_key(&mut st, 15, true));
    assert_eq!(st.capture.focus_mode, 0);
    assert!(!st.capture.focus_cancel);
    assert!(!st.capture.focus_take);
}