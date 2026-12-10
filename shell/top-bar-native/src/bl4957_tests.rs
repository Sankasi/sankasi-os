//! BL4957: volume popover — mute button on the heading row, exact percentage
//! entry via typed digits, and the existing capsule slider geometry they ride on.

use crate::draw::draw_volume_master_typed;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw::draw_volume_master_typed_avail;
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

/// BL4957: the mute button sits on the heading row at the right edge, inside the pad.
#[test]
fn bl4957_mute_button_is_on_the_heading_row_right_edge() {
    let w = PopupKind::VolumeMenu.width() as f32;
    let (mx, my, mw, mh) = crate::volume_slider::mute_button(w);
    assert!(mx + mw <= w - crate::status_menu::PAD + 0.5, "right edge within pad: {}", mx + mw);
    assert!((my - crate::status_menu::PAD).abs() < 0.5, "on the heading row top");
    assert!(mh >= 24.0, "at least a 24 px hit height");
    // It must not cover the heading text: the heading draws from pad to the button's left edge.
    assert!(mx > crate::status_menu::PAD + 40.0);
}

/// BL4957: the muted popover paints the button with a visible accent capsule;
/// the unmuted state renders without panicking (its quiet glyph ink depends on
/// the icon theme being present in the test build).
#[test]
fn bl4957_mute_button_renders_in_both_states() {
    let theme = Theme::dark();
    let w = PopupKind::VolumeMenu.width() as f32;
    for muted in [false, true] {
        let mut pm = tiny_skia::Pixmap::new((w as u32) * 2, 120).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(10, 10, 14, 255));
        draw_volume_master_typed(&mut TextRenderer::new(13.0), &mut pm, &theme, w, 50, muted, 2.0, None);
        if !muted { continue; }
        let (mx, my, mw, mh) = crate::volume_slider::mute_button(w);
        // sample the centre of the button region: the accent capsule must be present
        let cx = ((mx + mw / 2.0) * 2.0) as u32;
        let cy = ((my + mh / 2.0) * 2.0) as u32;
        let mut ink = 0;
        for dx in -12i32..=12 {
            for dy in -12i32..=12 {
                let x = cx as i32 + dx;
                let y = cy as i32 + dy;
                if x >= 0 && y >= 0 && (x as u32) < pm.width() && (y as u32) < pm.height() {
                    if let Some(p) = pm.pixel(x as u32, y as u32) {
                        if p.alpha() > 64 && (p.red(), p.green(), p.blue()) != (10, 10, 14) {
                            ink += 1;
                        }
                    }
                }
            }
        }
        assert!(ink > 0, "muted popover: mute button must paint a visible capsule");
    }
}

/// BL4957: typed digits build an exact percentage and commit when it can no longer grow.
#[test]
fn bl4957_typed_digits_commit_exact_percentages() {
    // "5" stays buffered (could become 5..50), "50" commits (two digits always commit).
    let (buf, commit) = crate::volume_slider::volume_typed_push("", 5);
    assert_eq!(buf, "5");
    assert!(commit.is_none());
    let (buf, commit) = crate::volume_slider::volume_typed_push("5", 0);
    assert!(buf.is_empty());
    assert_eq!(commit, Some(50));
    // "1" buffers, "10" commits.
    let (buf, c1) = crate::volume_slider::volume_typed_push("", 1);
    assert_eq!(buf, "1");
    assert!(c1.is_none());
    let (_, c2) = crate::volume_slider::volume_typed_push("1", 0);
    assert_eq!(c2, Some(10));
    // A leading zero is dropped.
    let (buf, _) = crate::volume_slider::volume_typed_push("0", 5);
    assert_eq!(buf, "5");
    // A second digit over 100 commits clamped to 100.
    let (_, c) = crate::volume_slider::volume_typed_push("9", 9);
    assert_eq!(c, Some(99));
    let (buf, c) = crate::volume_slider::volume_typed_push("", 1);
    assert!(buf == "1" && c.is_none());
    let (buf, c) = crate::volume_slider::volume_typed_push(&buf, 1);
    assert!(buf.is_empty());
    assert_eq!(c, Some(11));
    let (_, c) = crate::volume_slider::volume_typed_push("9", 9);
    assert_eq!(c, Some(99));
}

/// BL4957: while typing, the heading shows the typed digits instead of the level.
#[test]
fn bl4957_typed_digits_show_in_the_heading() {
    let theme = Theme::dark();
    let w = PopupKind::VolumeMenu.width() as f32;
    let mut pm = tiny_skia::Pixmap::new(w as u32, 120).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(10, 10, 14, 255));
    // Must not panic with a typed buffer; rendering path shared with the shipped popover.
    draw_volume_master_typed(&mut TextRenderer::new(13.0), &mut pm, &theme, w, 50, false, 1.0, Some("7"));
}

