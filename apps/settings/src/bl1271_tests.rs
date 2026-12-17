//! Real keyboard-pane frames, real capture input/configuration, and deterministic frame times.
use super::*;
use crate::{desktop_config as dc, state::SettingsState};
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};
use std::time::{Duration, Instant};
fn setup() -> SettingsState {
    hits::stop_recording();
    hits::set_note(None);
    keyboard_motion::reset();
    dc::save(&dc::DesktopConfig::default()).unwrap();
    let mut state = SettingsState::new();
    state.set_active_panel(SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    // BL9899: the shortcut table is the Keyboard Shortcuts sheet; the state opens it.
    state.set_keyboard_sheet(1);
    state
}
fn frame(theme: &Theme, now: Instant) -> Renderer {
    keyboard_motion::begin_frame(now);
    let mut image = Renderer::new(1000, 2600);
    image.clear(theme.bg);
    hits::clear();
    // BL9899: the frame draws the Keyboard Shortcuts sheet the setup asked the state for.
    keyboard::draw(&mut image, theme, &mut FontCache::new(13.0), 260, 20, 700);
    image
}
#[allow(dead_code)]
fn chip(code: &str) -> (i32, i32, u32, u32) {
    KEYBOARD_CHIPS.with(|c| {
        c.borrow()
            .iter()
            .find(|c| c.4 == code)
            .map(|c| (c.0, c.1, c.2, c.3))
            .unwrap()
    })
}
fn click(state: &mut SettingsState, act: &Act) {
    let hit = hits::all()
        .into_iter()
        .find(|h| h.act == *act)
        .expect("real painted control");
    state.handle_click(hit.x + hit.w / 2, hit.y + hit.h / 2);
}
fn save(image: &Renderer, name: &str) {
    let root = std::env::temp_dir().join("bl1271-keyboard");
    std::fs::create_dir_all(&root).unwrap();
    let (w, h) = image.size_px();
    let mut enc = png::Encoder::new(
        std::fs::File::create(root.join(format!("{name}.png"))).unwrap(),
        w,
        h,
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(
            &image
                .pixels()
                .iter()
                .flat_map(|&p| u32_to_rgb(p))
                .collect::<Vec<_>>(),
        )
        .unwrap();
}
fn duration() -> u64 {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../design/tokens.json")).unwrap();
    data["motion"]["sankasi"]["events"]["tabs.internal"]["ms"]
        .as_u64()
        .unwrap()
}

#[test]
fn bl1271_actual_capture_feedback_cancel_and_success_preserve_transaction_semantics() {
    for dark in [true, false] {
        let mut state = setup();
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let t = Instant::now();
        let idle = frame(&theme, t);
        let bindings = dc::load().shortcuts;
        click(&mut state, &Act::RecordShortcut("terminal".into()));
        assert_eq!(hits::recording().as_deref(), Some("terminal"));
        let listening = frame(&theme, t);
        let cancel = hits::all()
            .into_iter()
            .find(|h| h.act == Act::CancelShortcut)
            .expect("visible cancellation control");
        let banner_y = cancel.y - 4;
        let accent = rgb_to_u32(theme.accent);
        assert_eq!(
            listening.pixels()[(banner_y as u32 + 10) as usize * 1000 + 260],
            accent,
            "conspicuous accent stripe in the real listening banner"
        );
        assert_ne!(listening.pixels(), idle.pixels());
        assert!(keyboard_motion::animating(t));
        save(&listening, &format!("listening-{dark}"));
        let other = bindings.iter().find(|s| s.action == "files").unwrap();
        assert!(hits::record_key(
            other.key,
            other.ctrl,
            other.shift,
            other.alt,
            other.super_key
        ));
        assert_eq!(
            hits::recording().as_deref(),
            Some("terminal"),
            "conflicts keep listening"
        );
        assert_eq!(
            dc::load().shortcuts,
            bindings,
            "rejected chord never changes configuration"
        );
        let reason = hits::note().unwrap();
        assert!(reason.starts_with("Not that one:"));
        let conflict = frame(&theme, t + Duration::from_millis(duration()));
        assert!(
            !keyboard_motion::animating(t + Duration::from_millis(duration())),
            "listening settles instead of running a perpetual pulse"
        );
        let warning = rgb_to_u32(theme.token("warning").unwrap_or(theme.fg));
        let note_pixels = (banner_y + 44..banner_y + 104)
            .flat_map(|y| (272..948).map(move |x| (x, y)))
            .filter(|&(x, y)| conflict.pixels()[y as usize * 1000 + x as usize] == warning)
            .count();
        assert!(
            note_pixels > 20,
            "actual conflict reason glyphs visible: {note_pixels}"
        );
        save(&conflict, &format!("conflict-{dark}"));
        click(&mut state, &Act::CancelShortcut);
        assert!(hits::recording().is_none());
        assert_eq!(dc::load().shortcuts, bindings);
        let cancelled = frame(&theme, t + Duration::from_millis(2 * duration()));
        save(&cancelled, &format!("cancelled-{dark}"));
        hits::start_recording("terminal");
        assert!(hits::record_key(1, false, false, false, false));
        assert!(hits::recording().is_none());
        assert_eq!(
            dc::load().shortcuts,
            bindings,
            "Escape also cancels without mutation"
        );
        hits::start_recording("terminal");
        let _ = frame(&theme, t + Duration::from_millis(2 * duration() + 1));
        state.set_active_panel(SettingsState::panel_from_env(Some("Display")).unwrap());
        assert!(
            !keyboard_motion::animating(t + Duration::from_millis(2 * duration() + 1)),
            "leaving the pane clears hidden animation state"
        );
        assert!(
            hits::recording().is_none(),
            "leaving the pane cannot leave a hidden global key capture"
        );
        state.set_active_panel(SettingsState::panel_from_env(Some("Keyboard")).unwrap());
        hits::start_recording("terminal");
        assert!(hits::record_key(21, true, false, true, false));
        assert!(hits::recording().is_none());
        assert!(dc::load()
            .shortcuts
            .iter()
            .any(|s| s.action == "terminal" && s.key == 21 && s.ctrl && s.alt));
        let saved = frame(&theme, t + Duration::from_millis(3 * duration()));
        assert!(!hits::all().iter().any(|h| h.act == Act::CancelShortcut));
        save(&saved, &format!("saved-{dark}"));
    }
}

#[test]
fn bl1271_reduced_capture_feedback_is_immediate_and_does_not_animate_at_idle() {
    let mut state = setup();
    let t = Instant::now();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let _ = frame(&theme, t);
    click(&mut state, &Act::RecordShortcut("terminal".into()));
    let listening = frame(&theme, t);
    assert!(hits::all().iter().any(|h| h.act == Act::CancelShortcut));
    assert!(!keyboard_motion::animating(t));
    let unchanged = frame(&theme, t + Duration::from_millis(500));
    assert!(
        listening.pixels() == unchanged.pixels(),
        "reduced-motion listening state is stable while waiting"
    );
    save(&listening, "listening-reduced");
    click(&mut state, &Act::CancelShortcut);
    let _ = frame(&theme, t + Duration::from_millis(501));
    assert!(
        hits::recording().is_none() && !keyboard_motion::animating(t + Duration::from_millis(501))
    );
}
