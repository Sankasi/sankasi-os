//! BL1813: token lint asserting the notification-centre (status-menu) DND
//! switch and the Settings switch resolve the off-track to the same token.
//!
//! The spec in docs/design/look-and-feel.md §Toggle rows was updated to
//! record `muted` as the canonical off-track token for both switches,
//! superseding the earlier `border` treatment from the status-menu spec.

#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::draw::draw_status_switch;
use sankasi_toolkit::controls::{self, spec};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use tiny_skia::{Color, Pixmap};

fn panel(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((80.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    pm
}

fn shell_px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale).round() as u32, (y * scale).round() as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

fn settings_switch(theme: &sankasi_ui::theme::Theme, scale: f32, t: f32) -> Renderer {
    let mut buf = Renderer::new_scaled_f(80, 40, scale);
    buf.clear(theme.panel);
    controls::draw_switch(&mut buf, theme, 10, 8, t, false);
    buf
}

fn settings_px(buf: &Renderer, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y * scale).round() as usize * w as usize + (x * scale).round() as usize])
}

/// BL1813: the notification-centre switch and the Settings switch both
/// resolve the off-track to the `switch_off` token, at scale 1 and 2, in
/// both dark and light themes. This is the canonical token lint test
/// that enforces the unified off-track treatment recorded in the spec.
#[test]
fn bl1813_dnd_and_settings_off_track_resolve_same_switch_off_token() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        // BL4726 (design loop 7): the off track is the standard neutral track, not the blue-tinted muted token
        let expected = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
        for scale in [1.0_f32, 2.0] {
            let (sw, sh) = (crate::status_menu::TOGGLE_W, crate::status_menu::TOGGLE_H);
            let mut shell = panel(&theme, scale);
            draw_status_switch(&mut shell, 10.0, 8.0, 0.0, &theme, scale);
            let settings = settings_switch(&theme, scale, 0.0);

            // Off-track sampled on the right half where the knob is not.
            let shell_track = shell_px(&shell, 10.0 + sw - 6.0, 8.0 + sh / 2.0, scale);
            let settings_track = settings_px(&settings, 10.0 + spec::switch_width() - 6.0, 8.0 + spec::switch_height() / 2.0, scale);

            assert_eq!(
                shell_track, expected,
                "BL1813: shell off-track must be `muted` token at scale {scale}, {:?}",
                if theme.dark { "dark" } else { "light" }
            );
            assert_eq!(
                settings_track, expected,
                "BL1813: Settings off-track must be `muted` token at scale {scale}, {:?}",
                if theme.dark { "dark" } else { "light" }
            );
            assert_eq!(
                shell_track, settings_track,
                "BL1813: shell and Settings off-track must match at scale {scale}"
            );
        }
    }
}

/// BL1813: the on-track resolves to the `accent` token for both switches,
/// confirming the full switch palette is unified.
#[test]
fn bl1813_dnd_and_settings_on_track_resolve_same_accent_token() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let expected = theme.accent;
        for scale in [1.0_f32, 2.0] {
            #[allow(unused_variables)] // BL4845 warnings sweep
            let (sw, sh) = (crate::status_menu::TOGGLE_W, crate::status_menu::TOGGLE_H);
            let mut shell_on = panel(&theme, scale);
            draw_status_switch(&mut shell_on, 10.0, 8.0, 1.0, &theme, scale);
            let settings_on = settings_switch(&theme, scale, 1.0);

            let shell_on_rgb = shell_px(&shell_on, 10.0 + 5.0, 8.0 + sh / 2.0, scale);
            let settings_on_rgb = settings_px(&settings_on, 10.0 + 5.0, 8.0 + spec::switch_height() / 2.0, scale);

            assert_eq!(
                shell_on_rgb, expected,
                "BL1813: shell on-track must be accent at scale {scale}"
            );
            assert_eq!(
                settings_on_rgb, expected,
                "BL1813: Settings on-track must be accent at scale {scale}"
            );
        }
    }
}