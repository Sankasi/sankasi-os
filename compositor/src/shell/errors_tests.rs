//! BL2568 and BL2570 (docs/design/system-errors.md sections 1, 2 and 6) on the rendered CPU frame: the banner's height, fill, text, icon, button and
//! motion, the dialog's size, material, placeholder art, spacing and buttons, and what a press, a key and a background launch do.
use super::errors::{self, Target, BANNER_H, BAR_H, DIALOG_H, DIALOG_W};
use super::switcher::hex;
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId};
use sankasi_system_errors::{disk_full, missing_app, Action};
use std::time::{Duration, Instant};

const W: u32 = 1920;

fn px(f: &[u8], x: i32, y: i32) -> [u8; 3] {
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn scene() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "ERRORS".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = true;
    s.active_theme.variant = "dark".into();
    let plate = vec![120u8, 124, 130, 255].repeat(1920 * 1080);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: 1920, height: 1080 }, 1, 0, None, "spec-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: 1920, height: 1080, scale: 1, pixels: plate });
    s
}

fn frame(s: &CompositorState) -> Vec<u8> {
    glass::clear_glass_cache();
    capture_screenshot(s).unwrap()
}

fn count_near(f: &[u8], r: Rect, c: [u8; 3], tol: i32) -> usize {
    let mut n = 0;
    for y in r.y..r.y + r.height as i32 {
        for x in r.x..r.x + r.width as i32 {
            if near(px(f, x, y), c, tol) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2568_the_banner_is_32_px_of_danger_flush_below_the_28_px_bar_with_white_text_and_the_button() {
    let mut s = scene();
    s.errors.observe_disk(0, 0);
    assert_eq!(s.errors.banner.as_ref().unwrap().text, "Disk full \u{2014} 0 B free on /. Some apps may not work.");
    let f = frame(&s);
    let danger = hex(&s.active_theme.colours.error, [0; 3]);
    assert_eq!((BANNER_H, BAR_H), (32, 28));
    // the fill spans the output: the whole 32 px height at both ends and the middle, and not a pixel above or below it
    for x in [2, 960, 1917] {
        assert!(near(px(&f, x, BAR_H as i32 + 2), danger, 3), "x {x}: {:?} against danger {danger:?}", px(&f, x, BAR_H as i32 + 2));
        assert!(near(px(&f, x, BAR_H as i32 + 28), danger, 6));
        assert!(!near(px(&f, x, BAR_H as i32 - 2), danger, 12), "above the banner is the top bar's, not danger");
        assert!(!near(px(&f, x, (BAR_H + BANNER_H) as i32 + 2), danger, 12), "below the banner is the desktop");
    }
    // the 1 px hairline closes it at the bottom edge
    assert!(!near(px(&f, 960, (BAR_H + BANNER_H) as i32 - 1), danger, 2), "the bottom hairline is the border token over the fill");
    // white text and the warning icon: light pixels in the icon cell and in the text run
    let on = hex("#F1F3F4", [0; 3]);
    let icon = Rect { x: 12, y: BAR_H as i32 + 8, width: 16, height: 16 };
    assert!(count_near(&f, icon, on, 60) >= 12, "the warning triangle is drawn in text_primary");
    let text = Rect { x: 36, y: BAR_H as i32 + 6, width: 520, height: 20 };
    assert!(count_near(&f, text, on, 50) >= 150, "the headline is drawn in text_primary");
    // the button: the elevated surface with an accent label, 8 px from the right edge, 24 px tall, centred in the banner
    let (_, button) = errors::banner_rects(1920, 13.0);
    assert_eq!((button.height, button.y), (24, BAR_H as i32 + 4));
    assert_eq!(button.x + button.width as i32, 1920 - 8);
    let fill = hex(&s.active_theme.colours.surface_alt, [0; 3]);
    assert!(near(px(&f, button.x + 4, button.y + 12), fill, 3), "button fill {:?} against {fill:?}", px(&f, button.x + 4, button.y + 12));
    assert!(count_near(&f, button, hex(&s.active_theme.colours.accent, [0; 3]), 40) >= 60, "the label is the accent");
}

#[test]
fn bl2568_the_banner_spans_every_output_and_the_button_hovers_and_presses() {
    // a wider output: the banner and the button follow its width
    let (b, button) = errors::banner_rects(2560, 13.0);
    assert_eq!((b.x, b.width, b.height), (0, 2560, 32));
    assert_eq!(button.x + button.width as i32, 2560 - 8);
    let mut s = scene();
    s.errors.observe_disk(0, 0);
    let (_, button) = errors::banner_rects(1920, 13.0);
    let plain = frame(&s);
    s.cursor_position = ((button.x + 10) as f64, (button.y + 10) as f64);
    let hovered = frame(&s);
    assert_ne!(px(&plain, button.x + 4, button.y + 12), px(&hovered, button.x + 4, button.y + 12), "the hover fill shifts the button");
    s.cursor_position = (-50.0, -50.0);
    s.errors.pressed = Some((Target::BannerButton, Instant::now()));
    let pressed = frame(&s);
    assert_ne!(px(&plain, button.x + 4, button.y + 12), px(&pressed, button.x + 4, button.y + 12), "the pressed fill shows");
    assert_ne!(px(&hovered, button.x + 4, button.y + 12), px(&pressed, button.x + 4, button.y + 12));
    s.errors.pressed = None;
    s.errors.banner_focus = true;
    let focused = frame(&s);
    assert_ne!(px(&plain, button.x, button.y + 12), px(&focused, button.x, button.y + 12), "the two-stroke ring on the focused button");
}

#[test]
fn bl2568_the_button_opens_storage_settings_and_a_press_elsewhere_on_the_banner_does_nothing() {
    let mut s = scene();
    s.errors.observe_disk(0, 0);
    let (banner, button) = errors::banner_rects(1920, 13.0);
    assert_eq!(errors::hit(&s, button.x + 5, button.y + 5), Some(Some(Target::BannerButton)));
    assert_eq!(errors::hit(&s, 400, banner.y + 10), Some(None), "the banner eats a press that is not on its button");
    assert_eq!(errors::hit(&s, 400, 600), None);
    s.errors.press(Target::BannerButton);
    assert_eq!(s.errors.actions, vec![Action::OpenStorageSettings { highlight_cleanup: true }]);
    assert_eq!(errors::argv(&s.errors.actions[0]).unwrap(), ["sankasi-settings", "--panel", "storage", "--highlight", "cleanup"]);
}

#[test]
fn bl2568_the_banner_motion_is_140_ms_in_and_80_ms_out_and_instant_under_reduce_motion() {
    let mut s = scene();
    s.display_modes.reduced_motion = false;
    s.errors.observe_disk(0, 0);
    let now = Instant::now();
    let mut b = s.errors.banner.clone().unwrap();
    b.since = now;
    let (a0, dy0, _) = errors::banner_pose(&s, &b, now);
    assert!(a0 < 0.05 && dy0 <= -7.5, "starts transparent and 8 px up: {a0} {dy0}");
    let (a1, dy1, _) = errors::banner_pose(&s, &b, now + Duration::from_millis(150));
    assert_eq!((a1, dy1), (1.0, 0.0));
    b.leaving = Some(now);
    let (a2, _, done2) = errors::banner_pose(&s, &b, now + Duration::from_millis(40));
    assert!(a2 > 0.3 && a2 < 0.7 && !done2, "half gone at 40 ms: {a2}");
    let (_, _, done3) = errors::banner_pose(&s, &b, now + Duration::from_millis(90));
    assert!(done3);
    // Reduce motion: in and out at once
    s.display_modes.reduced_motion = true;
    b.leaving = None;
    assert_eq!(errors::banner_pose(&s, &b, now), (1.0, 0.0, false));
    b.leaving = Some(now);
    assert!(errors::banner_pose(&s, &b, now).2);
}

#[test]
fn bl2568_the_banner_follows_the_disk_and_has_no_manual_dismiss() {
    let mut s = scene();
    s.errors.observe_disk(0, 50_000_000_000);
    assert!(s.errors.banner.is_none());
    s.errors.observe_disk(2, 0);
    assert!(s.errors.banner.is_some());
    // no key and no press on the banner takes it away
    assert!(!errors::key(&mut s, 1), "Escape does not dismiss it");
    s.errors.press(Target::BannerButton);
    assert!(s.errors.banner.as_ref().unwrap().leaving.is_none());
    s.errors.observe_disk(4, 2_000_000_000);
    assert!(s.errors.banner.as_ref().unwrap().leaving.is_some(), "more than 1 GB free: it leaves");
    s.errors.settle(true);
    assert!(s.errors.banner.is_none());
    assert_eq!(disk_full::CLEAR_ABOVE, 1_000_000_000);
}

#[test]
fn bl2570_the_dialog_is_400_by_200_centred_with_the_spec_spacing() {
    let mut s = scene();
    s.errors.show_missing_app("Sound Recorder", true);
    let lay = errors::dialog_layout(&s, "Sound Recorder");
    assert_eq!((lay.panel.width, lay.panel.height), (DIALOG_W, DIALOG_H));
    assert_eq!((lay.panel.x, lay.panel.y), ((1920 - 400) / 2, (1080 - 200) / 2));
    assert_eq!((lay.icon.width, lay.icon.height, lay.icon.y - lay.panel.y), (48, 48, 24));
    assert_eq!(lay.icon.x + 24, lay.panel.x + 200, "the icon is centred");
    assert_eq!((lay.title_y - lay.panel.y, lay.body_y - lay.panel.y), (84, 116));
    assert!(lay.body_lines.len() <= 2 && lay.body_lines.concat().replace(' ', "").starts_with("'SoundRecorder'"));
    assert_eq!((lay.primary.height, lay.secondary.height, lay.primary.y - lay.panel.y), (32, 32, 156));
    assert_eq!(lay.secondary.x - (lay.primary.x + lay.primary.width as i32), 8, "8 px between the buttons");
    assert!(lay.primary.width >= 100 && lay.secondary.width >= 100);
    // the pair is centred
    let (l, r) = (lay.primary.x - lay.panel.x, lay.panel.x + 400 - (lay.secondary.x + lay.secondary.width as i32));
    assert!((l - r).abs() <= 1, "the button pair is centred: {l} and {r}");
}

#[test]
fn bl2570_the_dialog_renders_material_art_title_body_and_both_buttons() {
    let mut s = scene();
    s.errors.show_missing_app("Sound Recorder", true);
    let f = frame(&s);
    let lay = errors::dialog_layout(&s, "Sound Recorder");
    let plate = [120u8, 124, 130];
    // the panel: tinted over the desktop inside, the desktop at its rounded corner
    assert!(near(px(&f, lay.panel.x + 1, lay.panel.y + 1), plate, 6), "the 20 px radius cuts the corner");
    assert!(!near(px(&f, lay.panel.x + 200, lay.panel.y + 100), plate, 10), "the popover tint covers the inside");
    let on = hex(&s.active_theme.colours.on_surface, [241, 243, 244]);
    let title = Rect { x: lay.panel.x + 100, y: lay.title_y, width: 200, height: 24 };
    assert!(count_near(&f, title, on, 40) >= 60, "the title is drawn in text_primary");
    let body = Rect { x: lay.panel.x + 30, y: lay.body_y, width: 340, height: 36 };
    assert!(count_near(&f, body, [168, 173, 181], 40) >= 80, "the body is drawn in text_secondary");
    // the placeholder art: strokes in text_muted inside the 48 x 48 cell
    assert!(count_near(&f, lay.icon, [139, 145, 155], 45) >= 40, "the slashed app outline is drawn in text_muted");
    // the buttons: accent fill with the white label, and the ghost with its border and the action-coloured label
    let accent = hex(&s.active_theme.colours.accent, [0; 3]);
    assert!(near(px(&f, lay.primary.x + 4, lay.primary.y + 4), accent, 3), "the primary is the accent");
    assert!(count_near(&f, lay.primary, [255, 255, 255], 30) >= 40, "its label is accent_fg");
    assert!(!near(px(&f, lay.secondary.x + 4, lay.secondary.y + 16), accent, 10), "the ghost has no fill");
    assert!(count_near(&f, lay.secondary, [90, 159, 212], 40) >= 30, "its label is text_action");
    // hover washes the ghost; the focused one wears the ring
    s.cursor_position = ((lay.secondary.x + 20) as f64, (lay.secondary.y + 6) as f64);
    let hov = frame(&s);
    assert_ne!(px(&f, lay.secondary.x + 6, lay.secondary.y + 4), px(&hov, lay.secondary.x + 6, lay.secondary.y + 4));
    s.cursor_position = (-50.0, -50.0);
    s.errors.dialog.as_mut().unwrap().key_target = Target::Secondary;
    let ring = frame(&s);
    assert_ne!(px(&f, lay.secondary.x, lay.secondary.y + 16), px(&ring, lay.secondary.x, lay.secondary.y + 16), "the focus ring on the chosen button");
}

#[test]
fn bl2570_find_in_software_opens_the_store_on_the_name_and_dismiss_closes() {
    let mut s = scene();
    s.errors.show_missing_app("Sound Recorder", true);
    let lay = errors::dialog_layout(&s, "Sound Recorder");
    assert_eq!(errors::hit(&s, lay.primary.x + 5, lay.primary.y + 5), Some(Some(Target::Primary)));
    assert_eq!(errors::hit(&s, lay.panel.x + 5, lay.panel.y + 5), Some(None), "the dialog eats presses on itself");
    assert_eq!(errors::hit(&s, 50, 600), None, "and lets the rest through");
    s.errors.press(Target::Primary);
    assert_eq!(s.errors.actions, vec![Action::FindInSoftware { query: "Sound Recorder".into() }]);
    assert_eq!(errors::argv(&s.errors.actions[0]).unwrap(), ["sankasi-store", "--search", "Sound Recorder"]);
    assert!(s.errors.dialog.as_ref().unwrap().leaving.is_some());
    s.errors.settle(true);
    assert!(s.errors.dialog.is_none());
    s.errors.show_missing_app("Sound Recorder", true);
    s.errors.press(Target::Secondary);
    assert_eq!(s.errors.actions.last(), Some(&Action::Dismiss));
    assert_eq!(errors::argv(&Action::Dismiss), None);
}

#[test]
fn bl2570_a_background_launch_never_takes_the_keys_and_a_foreground_one_has_tab_enter_and_escape() {
    let mut s = scene();
    s.errors.show_missing_app("Sound Recorder", false);
    for k in [15, 28, 57, 1] {
        assert!(!errors::key(&mut s, k), "key {k}: the previously focused window keeps the keyboard");
    }
    assert!(s.errors.actions.is_empty());
    s.errors.show_missing_app("Sound Recorder", true);
    assert!(errors::key(&mut s, 15));
    assert_eq!(s.errors.dialog.as_ref().unwrap().key_target, Target::Secondary);
    assert!(errors::key(&mut s, 15));
    assert_eq!(s.errors.dialog.as_ref().unwrap().key_target, Target::Primary);
    assert!(errors::key(&mut s, 28));
    assert_eq!(s.errors.actions, vec![Action::FindInSoftware { query: "Sound Recorder".into() }]);
    s.errors.show_missing_app("Sound Recorder", true);
    assert!(errors::key(&mut s, 1), "Escape dismisses");
    assert_eq!(s.errors.actions.last(), Some(&Action::Dismiss));
}

#[test]
fn bl2570_the_dialog_enters_over_360_ms_scaling_from_96_percent_and_leaves_over_80_ms() {
    let mut s = scene();
    s.display_modes.reduced_motion = false;
    s.errors.show_missing_app("X", true);
    let now = Instant::now();
    let mut d = s.errors.dialog.clone().unwrap();
    d.since = now;
    let (a, k, _) = errors::dialog_pose(&s, &d, now);
    assert!(a < 0.05 && (k - 0.96).abs() < 0.005, "{a} {k}");
    let (a, k, _) = errors::dialog_pose(&s, &d, now + Duration::from_millis(370));
    assert_eq!((a, k), (1.0, 1.0));
    d.leaving = Some(now);
    assert!(errors::dialog_pose(&s, &d, now + Duration::from_millis(90)).2);
    s.display_modes.reduced_motion = true;
    d.leaving = None;
    assert_eq!(errors::dialog_pose(&s, &d, now), (1.0, 1.0, false));
    assert_eq!(missing_app::TITLE, "App Not Found");
}

/// BL2602: the banner button is reachable from the keyboard. Super+Shift+N gives it the keyboard (the two-stroke focus ring is on the
/// rendered frame), Enter runs it (Storage Settings), Escape gives the keyboard back, and a second Super+Shift+N goes on to the toast.
#[test]
fn bl2602_super_shift_n_focuses_the_banner_button_with_its_ring_and_enter_runs_it() {
    use crate::input::{InputSeat, KeyAction, KeyModifiers};
    use crate::state::WindowId;
    let mut s = scene();
    s.errors.observe_disk(0, 0);
    let seat = InputSeat::new_test(1920, 1080);
    let chord = KeyModifiers { super_key: true, shift: true, ..Default::default() };
    let none = KeyModifiers::default();
    let (_, button) = errors::banner_rects(1920, 13.0);
    let plain = frame(&s);
    assert!(!s.errors.banner_focus);
    // Super+Shift+N: the button has the keyboard, the ring is drawn: outer stroke on the button's edge, inner stroke one pixel in
    assert_eq!(seat.simulate_key_with_modifiers(49, chord, &mut s), KeyAction::Dispatched(WindowId(0)));
    assert!(s.errors.banner_focus, "the chord focuses the banner");
    assert!(!s.pending_toast_focus, "the banner took the chord, not the toast");
    let roles = &sankasi_ui::theme::tokens()["text_roles"]["dark"];
    let (outer, inner) = (hex(roles["focus_ring_opaque_outer"].as_str().unwrap(), [0; 3]), hex(roles["focus_ring_opaque_inner"].as_str().unwrap(), [0; 3]));
    let focused = frame(&s);
    let mid_y = button.y + button.height as i32 / 2;
    assert!(near(px(&focused, button.x + button.width as i32 / 2, button.y), outer, 12), "outer ring stroke on the top edge: {:?} against {outer:?}", px(&focused, button.x + button.width as i32 / 2, button.y));
    assert!(near(px(&focused, button.x + button.width as i32 / 2, button.y + 1), inner, 12), "inner ring stroke inside it: {:?} against {inner:?}", px(&focused, button.x + button.width as i32 / 2, button.y + 1));
    assert_ne!(px(&plain, button.x, mid_y), px(&focused, button.x, mid_y), "the ring is new on the frame");
    // Escape gives the keyboard back (the ring goes), the chord focuses it again
    assert!(errors::key(&mut s, 1));
    assert!(!s.errors.banner_focus && px(&frame(&s), button.x + button.width as i32 / 2, button.y) == px(&plain, button.x + button.width as i32 / 2, button.y));
    seat.simulate_key_with_modifiers(49, chord, &mut s);
    assert!(s.errors.banner_focus);
    // Enter runs the button: Storage Settings with the cleanup highlight, and the banner lets go of the keyboard
    assert!(errors::key(&mut s, 28));
    assert_eq!(s.errors.actions, vec![Action::OpenStorageSettings { highlight_cleanup: true }]);
    assert!(!s.errors.banner_focus);
    // with the banner focused a second chord gives the keyboard back and hands the chord to the toast
    s.errors.actions.clear();
    seat.simulate_key_with_modifiers(49, chord, &mut s);
    assert!(s.errors.banner_focus);
    seat.simulate_key_with_modifiers(49, chord, &mut s);
    assert!(!s.errors.banner_focus && s.pending_toast_focus, "the second chord is the toast's");
    // keys that are not the button's pass through while it is focused
    s.errors.banner_focus = true;
    assert!(!errors::key(&mut s, 30), "an ordinary key is not taken");
    // no banner: the chord is the toast's alone
    let mut idle = scene();
    seat.simulate_key_with_modifiers(49, chord, &mut idle);
    assert!(!idle.errors.banner_focus && idle.pending_toast_focus);
    let _ = none;
}

