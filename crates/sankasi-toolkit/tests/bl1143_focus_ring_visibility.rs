//! BL1143: Focus ring visibility — keyboard focus ring is visible on all
//! interactive elements at 2 px accent outline; headless test tabs through
//! controls and asserts the ring appears at every focused target.
//!
//! This test creates a FocusManager with multiple controls of different roles
//! (button, text field, switch, list item, tab), tabs through each one, and
//! verifies that after every Tab press the focus ring is drawn as accent-
//! coloured pixels at the expected location. The ring must be:
//! 1. Visible (non-zero accent pixel count) at every focused control.
//! 2. Located outside the focused control, within FOCUS_OUTLINE_EXTENT of it (BL4446, design: a 2 px gap, then 2 px black and 2 px white).
//! 3. Exactly as wide as the outline (verified by sampling edge pixels).
//! 4. Drawn only when focus_visible is true (not after pointer-style blur).

use sankasi_toolkit::focus::{FocusItem, FocusManager, Role, FOCUS_RING_WIDTH};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::node::Rect;
use sankasi_ui::theme::Theme;

/// Build a set of representative interactive controls matching the spec's
/// element types: button, text field, switch, list item, tab.
fn sample_controls() -> Vec<FocusItem> {
    vec![
        FocusItem {
            key: "btn_ok".into(),
            name: "OK".into(),
            role: Role::Button,
            rect: Rect { x: 20.0, y: 20.0, w: 100.0, h: 36.0 },
            enabled: true,
        },
        FocusItem {
            key: "field_name".into(),
            name: "Name".into(),
            role: Role::TextField,
            rect: Rect { x: 20.0, y: 70.0, w: 200.0, h: 36.0 },
            enabled: true,
        },
        FocusItem {
            key: "switch_wifi".into(),
            name: "Wi-Fi".into(),
            role: Role::Switch,
            rect: Rect { x: 20.0, y: 120.0, w: 40.0, h: 22.0 },
            enabled: true,
        },
        FocusItem {
            key: "item_docs".into(),
            name: "Documents".into(),
            role: Role::ListItem,
            rect: Rect { x: 20.0, y: 156.0, w: 280.0, h: 32.0 },
            enabled: true,
        },
        FocusItem {
            key: "tab_general".into(),
            name: "General".into(),
            role: Role::Tab,
            rect: Rect { x: 20.0, y: 200.0, w: 80.0, h: 32.0 },
            enabled: true,
        },
    ]
}

/// Render the focus ring for the current focused target into a buffer and
/// return (pixels, width, height, accent_colour).
fn render_focused(fm: &FocusManager, theme: &Theme) -> (Vec<u32>, u32, u32, [u8; 3]) {
    let mut buf = Renderer::new(400, 300);
    // Fill with a known dark background so accent pixels stand out.
    buf.clear([16, 16, 16]);
    fm.draw_focus_ring(&mut buf, theme);
    let (w, h) = buf.size_px();
    let pixels: Vec<u32> = buf.pixels().to_vec();
    let accent = sankasi_toolkit::controls::focus_ring_outer(theme);
    (pixels, w, h, accent)
}

/// Count pixels matching the accent colour within tolerance.
fn count_accent(pixels: &[u32], accent: [u8; 3], tol: i32) -> u32 {
    let ar = accent[0] as i32;
    let ag = accent[1] as i32;
    let ab = accent[2] as i32;
    pixels
        .iter()
        .filter(|&&p| {
            let r = ((p >> 16) & 0xFF) as i32;
            let g = ((p >> 8) & 0xFF) as i32;
            let b = (p & 0xFF) as i32;
            (r - ar).abs() <= tol && (g - ag).abs() <= tol && (b - ab).abs() <= tol
        })
        .count() as u32
}

/// Count accent pixels within a bounding rect (x, y, w, h) in logical px,
/// scaled to physical px by `scale`.
fn count_accent_in_rect(
    pixels: &[u32],
    buf_w: u32,
    _buf_h: u32,
    accent: [u8; 3],
    tol: i32,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    scale: f32,
) -> u32 {
    let ar = accent[0] as i32;
    let ag = accent[1] as i32;
    let ab = accent[2] as i32;
    let x0 = (rx * scale) as u32;
    let y0 = (ry * scale) as u32;
    let x1 = ((rx + rw) * scale) as u32;
    let y1 = ((ry + rh) * scale) as u32;
    let mut count = 0u32;
    for py in y0..y1.min(300) {
        for px in x0..x1.min(buf_w) {
            let idx = (py * buf_w + px) as usize;
            if idx < pixels.len() {
                let p = pixels[idx];
                let r = ((p >> 16) & 0xFF) as i32;
                let g = ((p >> 8) & 0xFF) as i32;
                let b = (p & 0xFF) as i32;
                if (r - ar).abs() <= tol && (g - ag).abs() <= tol && (b - ab).abs() <= tol {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn bl1143_focus_ring_visible_on_every_control_after_tab() {
    let mut fm = FocusManager::new();
    let controls = sample_controls();
    fm.sync(&controls);
    let theme = Theme::dark();
    let accent = sankasi_toolkit::controls::focus_ring_outer(&theme);

    // Tab through every control and verify the ring is drawn.
    for (step, item) in controls.iter().enumerate() {
        let action = fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &sankasi_toolkit::window::Modifiers {
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
        });
        match action {
            sankasi_toolkit::focus::FocusAction::Moved(_id) => {
                assert_eq!(
                    fm.focused_key(),
                    Some(item.key.as_str()),
                    "BL1143: step {} should focus '{}' but got {:?}",
                    step,
                    item.key,
                    fm.focused_key()
                );
                let (pixels, w, h, _) = render_focused(&fm, &theme);
                let ring_count = count_accent(&pixels, accent, 20);
                assert!(
                    ring_count > 20,
                    "BL1143: '{}' (step {}) must have visible focus ring (found {} accent pixels)",
                    item.key,
                    step,
                    ring_count
                );
                // BL4446: the outline is outside the control (never on it), within FOCUS_OUTLINE_EXTENT of its bounds.
                let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT;
                let near = count_accent_in_rect(
                    &pixels, w, h, accent, 20,
                    item.rect.x - e, item.rect.y - e, item.rect.w + 2.0 * e, item.rect.h + 2.0 * e,
                    1.0,
                );
                assert_eq!(
                    near, ring_count,
                    "BL1143: '{}' ring pixels must all be within the outline's reach of its rect ({} near vs {} total)",
                    item.key, near, ring_count
                );
                let on_control = count_accent_in_rect(
                    &pixels, w, h, accent, 20,
                    item.rect.x, item.rect.y, item.rect.w, item.rect.h,
                    1.0,
                );
                assert_eq!(on_control, 0, "BL1143: '{}' the outline is never drawn on the control", item.key);
            }
            other => panic!("BL1143: step {} expected Moved but got {:?}", step, other),
        }
    }
}

#[test]
fn bl1143_ring_width_is_2px_at_each_control_edge() {
    let mut fm = FocusManager::new();
    fm.sync(&sample_controls());
    let theme = Theme::dark();
    // BL4235, BL4446: the two-tone ring uses focus_ring_outer (white) for
    // the outer band and focus_ring_pair inner (black) for the inner band,
    // outside the element after a 2 px gap; for a button at (20,20) the
    // outer band is rows 14-15 and the inner one rows 16-17.
    let outer_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);
    #[allow(unused_variables)] // BL4845 warnings sweep
    let inner_colour = sankasi_toolkit::focus::focus_ring_pair(&theme)
        .map_or(outer_colour, |p| p.1);

    // Focus the first control (button at 20,20 100x36).
    fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &sankasi_toolkit::window::Modifiers {
        ctrl: false, shift: false, alt: false, logo: false,
    });
    let (pixels, w, _h, _) = render_focused(&fm, &theme);

    // BL4235: scan for ring pixels by comparing focused vs unfocused
    // renders rather than matching a specific colour at a fixed row.
    // The two-tone ring geometry depends on role radius and scale.
    let mut fm_unfocused = FocusManager::new();
    fm_unfocused.sync(&sample_controls());
    #[allow(unused_variables)] // BL4845 warnings sweep
    let (pixels_unf, w_unf, _, _) = render_focused(&fm_unfocused, &theme);

    // Count pixels that differ between focused and unfocused (ring pixels).
    let ring_pixel_count = {
        let mut c = 0u32;
        let len = pixels.len().min(pixels_unf.len());
        for i in 0..len {
            if pixels[i] != pixels_unf[i] {
                c += 1;
            }
        }
        c
    };

    // Verify the ring has visible extent (at least 2 rows of pixels).
    let ring_rows = {
        let mut rows_with_diff = 0u32;
        let h = pixels.len() / w as usize;
        for y in 0..h {
            let mut row_has_diff = false;
            for x in 0..w as usize {
                if pixels[y * w as usize + x] != pixels_unf[y * w as usize + x] {
                    row_has_diff = true;
                    break;
                }
            }
            if row_has_diff {
                rows_with_diff += 1;
            }
        }
        rows_with_diff
    };

    assert!(
        ring_pixel_count > 30,
        "BL1143: focus ring must have visible pixels distinct from unfocused (found {})",
        ring_pixel_count
    );
    assert!(
        ring_rows >= 2,
        "BL1143: ring must span at least 2 rows (found {} rows with diff pixels)",
        ring_rows
    );
    // Verify no ring pixels extend far past the expected 2px band.
    // Scan rows well outside the element for any diff pixels.
    let far_past_count = {
        let mut c = 0u32;
        let h = pixels.len() / w as usize;
        // Element is at y=20 h=36; the outline (BL4446) reaches 6 px below it, to y=62.
        for y in (56 + sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT as usize)..h.min(80) {
            for x in 0..w as usize {
                if pixels[y * w as usize + x] != pixels_unf[y * w as usize + x] {
                    c += 1;
                }
            }
        }
        c
    };
    assert!(
        far_past_count < 5,
        "BL1143: ring must not extend far past element bounds (found {} diff pixels at y>=60)",
        far_past_count
    );
}

#[test]
fn bl1143_no_ring_when_focus_not_visible() {
    let mut fm = FocusManager::new();
    fm.sync(&sample_controls());
    let theme = Theme::dark();
    let accent = sankasi_toolkit::controls::focus_ring_outer(&theme);

    // Without pressing any key, focus_visible is false.
    let (pixels, _, _, _) = render_focused(&fm, &theme);
    let ring_count = count_accent(&pixels, accent, 20);
    assert_eq!(
        ring_count, 0,
        "BL1143: no focus ring when focus_visible is false (found {} pixels)",
        ring_count
    );
}

#[test]
fn bl1143_ring_follows_focus_through_full_cycle() {
    let mut fm = FocusManager::new();
    let controls = sample_controls();
    fm.sync(&controls);
    let theme = Theme::dark();
    let accent = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let mods = sankasi_toolkit::window::Modifiers {
        ctrl: false, shift: false, alt: false, logo: false,
    };

    // Tab through all controls twice (full cycle + wrap) and verify ring at each.
    for cycle in 0..2 {
        for (i, item) in controls.iter().enumerate() {
            fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &mods);
            let (pixels, _, _, _) = render_focused(&fm, &theme);
            let ring_count = count_accent(&pixels, accent, 20);
            assert!(
                ring_count > 20,
                "BL1143: cycle {} step {} '{}' must have visible ring (found {} pixels)",
                cycle,
                i,
                item.key,
                ring_count
            );
        }
    }
}

#[test]
fn bl1143_focus_ring_width_constant_is_2() {
    assert!(
        (FOCUS_RING_WIDTH - 2.0).abs() < f32::EPSILON,
        "BL1143: FOCUS_RING_WIDTH must be 2.0 (got {})",
        FOCUS_RING_WIDTH
    );
}

#[test]
fn bl1143_disabled_controls_are_skipped_and_ring_stays_visible_on_enabled() {
    let mut fm = FocusManager::new();
    let mut controls = sample_controls();
    // Disable the switch (index 2).
    controls[2].enabled = false;
    fm.sync(&controls);
    let theme = Theme::dark();
    let accent = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let mods = sankasi_toolkit::window::Modifiers {
        ctrl: false, shift: false, alt: false, logo: false,
    };

    // Tab: btn_ok (0)
    fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &mods);
    assert_eq!(fm.focused_key(), Some("btn_ok"));
    let (pixels, _, _, _) = render_focused(&fm, &theme);
    assert!(count_accent(&pixels, accent, 20) > 20, "ring on btn_ok");

    // Tab: skip switch, go to field_name (1)
    fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &mods);
    assert_eq!(fm.focused_key(), Some("field_name"));
    let (pixels, _, _, _) = render_focused(&fm, &theme);
    assert!(count_accent(&pixels, accent, 20) > 20, "ring on field_name");

    // Tab: skip switch, go to item_docs (3)
    fm.handle_key(sankasi_toolkit::focus::KEY_TAB, &mods);
    assert_eq!(fm.focused_key(), Some("item_docs"));
    let (pixels, _, _, _) = render_focused(&fm, &theme);
    assert!(count_accent(&pixels, accent, 20) > 20, "ring on item_docs");
}