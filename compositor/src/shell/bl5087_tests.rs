//! BL5087 (loop22/shortcut-guide-keys): the shortcut guide renders non-empty keycaps
//! with one Super glyph everywhere, a labelled Space cap on "Focus Top Bar", the
//! focused app's real vector icon in the header (Terminal, not an "S" tile), a
//! visible dismiss hint, and a panel that keeps its margins from the screen edges.
use super::*;
use crate::shortcut_overlay::universal;

const W: u32 = 1920;
const H: u32 = 1080;

fn luma_at(frame: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * W + x) * 4) as usize;
    0.2126 * frame[i] as f64 + 0.7152 * frame[i + 1] as f64 + 0.0722 * frame[i + 2] as f64
}

fn overlay_state(dark: bool, app_id: &str) -> (CompositorState, std::time::Instant) {
    // BL5087: the app section needs the shipped .desktop index; point XDG_DATA_HOME at a temp
    // applications dir with the Terminal .desktop (installed_app reads this env directly)
    let base = std::env::temp_dir().join("bl5087-xdg");
    let dir = base.join("applications");
    let _ = std::fs::create_dir_all(&dir);
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/terminal/sankasi-terminal.desktop");
    let _ = std::fs::copy(&src, dir.join("sankasi-terminal.desktop"));
    std::env::set_var("XDG_DATA_HOME", &base);
    let t0 = std::time::Instant::now();
    let mut s = CompositorState::new(crate::state::OutputConfig {
        name: "BL5087".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.display_modes.reduced_motion = true;
    s.shortcut_overlay.super_pressed(t0);
    s.shortcut_overlay.tick(t0 + crate::shortcut_overlay::HOLD);
    let wid = crate::state::WindowId(1);
    crate::windows::add_window(&mut s, wid, "Terminal".into(), crate::state::Rect { x: 100, y: 100, width: 800, height: 500 }, app_id.into());
    s.windows.get_mut(&wid).unwrap().bound = true;
    s.focused_window = Some(wid);
    // draw a second past the show instant so the fade-in easing is fully settled
    (s, t0 + crate::shortcut_overlay::HOLD + std::time::Duration::from_secs(1))
}

fn overlay_frame(state: &CompositorState, now: std::time::Instant) -> Vec<u8> {
    let mut px = vec![20u8; (W * H * 4) as usize];
    super::shortcut_overlay::draw(&mut px, W, H, 1, state, now);
    px
}

/// Every shortcut renders non-empty keycaps with one Super glyph (BL5087): no blank
/// cap (the old Focus Top Bar spacebar), no U+2318 command sign and no WIN text tile.
#[test]
fn bl5087_every_shortcut_renders_non_empty_keycaps_with_one_super_glyph() {
    for s in universal() {
        assert!(!s.caps.is_empty(), "{}: no caps at all", s.label);
        for c in &s.caps {
            assert!(!c.glyph.is_empty(), "{}: a blank keycap", s.label);
            assert_ne!(c.glyph, "\u{2318}", "{}: the command sign must not appear", s.label);
            assert_ne!(c.glyph, "WIN", "{}: a WIN text tile must not appear", s.label);
        }
        let supers = s.caps.iter().filter(|c| c.glyph == "\u{229E}").count();
        assert!(supers <= 1, "{}: Super drawn {} times", s.label, supers);
    }
}

/// The Focus Top Bar card's second keycap carries the word Space, painted on the
/// real draw path: ink pixels inside the spacebar cap, not a blank bar.
#[test]
#[serial_test::serial]
fn bl5087_focus_top_bar_space_cap_is_labelled_on_the_draw_path() {
    let (st, now) = overlay_state(true, "sankasi-terminal");
    let frame = overlay_frame(&st, now);
    // the draw path lays the container out from the app's actual card count, so measure the same layout
    let l = super::shortcut_overlay::layout_for_state(&st, W, H, 1);
    // Focus Top Bar is the 4th universal card (row 1, col 4); its space cap is the
    // second keycap of the cluster, 32 x 20, 4 px right of the first cap.
    let r = l.cards[3];
    let (cap_x, cap_y) = (r.0 + (r.2 - (2 * 32 + 4)) / 2 + 36, r.1 + 14 + 6);
    let mut ink = 0;
    for y in cap_y..cap_y + 20 {
        for x in cap_x..cap_x + 32 {
            let i = ((y * W + x) * 4) as usize;
            if luma_at(&frame, x, y) > 120.0 {
                ink += 1;
            }
        }
    }
    assert!(ink >= 20, "the Space cap paints no label: {ink} ink pixels");
}

/// The dismiss hint is painted inside the container, bottom left (BL5087).
#[test]
#[serial_test::serial]
fn bl5087_the_dismiss_hint_is_drawn() {
    let (st, now) = overlay_state(true, "sankasi-terminal");
    let frame = overlay_frame(&st, now);
    let l = super::shortcut_overlay::layout_for_state(&st, W, H, 1);
    let mut ink = 0;
    for y in l.hint.1..l.hint.1 + l.hint.3 {
        for x in l.hint.0..l.hint.0 + l.hint.2 {
            if luma_at(&frame, x, y) > 120.0 {
                ink += 1;
            }
        }
    }
    assert!(ink >= 30, "the dismiss hint paints no text: {ink} ink pixels");
}

/// The panel keeps its margins: at 1x on 1920 x 1080 the container is inset from
/// both screen edges by at least 40 px (BL5087: it nearly touched both edges).
#[test]
fn bl5087_the_panel_keeps_its_screen_margins() {
    let l = super::shortcut_overlay::layout(W, H, 1, 6);
    assert!(l.container.0 >= 40, "left margin {} px", l.container.0);
    assert!(W - (l.container.0 + l.container.2) >= 40, "right margin {} px", W - (l.container.0 + l.container.2));
}

/// The Terminal header shows the real vector appicon, not an "S" monogram: the
/// header icon region carries the terminal palette's accent, not a flat tile of a
/// theme colour with one letter.
#[test]
#[serial_test::serial]
fn bl5087_terminal_header_shows_the_real_appicon_not_a_letter_tile() {
    for dark in [true, false] {
        let (st, now) = overlay_state(dark, "sankasi-terminal");
        let frame = overlay_frame(&st, now);
        let l = super::shortcut_overlay::layout_for_state(&st, W, H, 1);
        let Some(hd) = l.app_header else { panic!("no app header") };
        // icon occupies the first 24 px square of the header row
        let mut colours = std::collections::HashSet::new();
        for y in hd.1..hd.1 + 24 {
            for x in hd.0..hd.0 + 24 {
                let i = ((y * W + x) * 4) as usize;
                colours.insert([frame[i], frame[i + 1], frame[i + 2]]);
            }
        }
        assert!(colours.len() >= 6, "dark={dark}: the header icon is a flat monogram tile: {} colours", colours.len());
    }
}
