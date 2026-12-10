//! BL1711: the Do Not Disturb (status) switch and the Settings switch share one off-track token, knob colour,
//! knob inset and 140 ms slide, and the selected notification tab reads apart from the unselected at 3:1. The
//! Settings switch is the toolkit switch (`controls::draw_switch`, what `draw_toggle` paints), drawn here next to the
//! shell's, at scale 1 and 2.
use super::*;
use sankasi_toolkit::controls::{self, spec};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};

fn panel(theme: &sankasi_ui::theme::Theme, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((80.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    pm
}

fn shell_px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 3] {
    let p = pm.pixel((x * scale).round() as u32, (y * scale).round() as u32).unwrap();
    [p.red(), p.green(), p.blue()]
}

/// The Settings switch: the toolkit switch on a window buffer, at (x, y) in logical px.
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

#[test]
fn the_dnd_and_settings_switches_have_the_same_off_track_and_knob() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0_f32, 2.0] {
            let (sw, sh) = (crate::status_menu::TOGGLE_W, crate::status_menu::TOGGLE_H);
            let mut shell = panel(&theme, scale);
            draw_status_switch(&mut shell, 10.0, 8.0, 0.0, &theme, scale);
            let settings = settings_switch(&theme, scale, 0.0);
            // the off track, read on its right half where the knob is not
            let shell_track = shell_px(&shell, 10.0 + sw - 6.0, 8.0 + sh / 2.0, scale);
            let settings_track = settings_px(&settings, 10.0 + spec::switch_width() - 6.0, 8.0 + spec::switch_height() / 2.0, scale);
            assert_eq!(shell_track, settings_track, "off-track colour, scale {scale}");
            // BL4726 (design loop 7): both switches moved to the standard neutral off track
            // (standard::switch_track); the muted token named the old blue-tinted track.
            assert_eq!(shell_track, sankasi_toolkit::standard::switch_track(false, true, theme.dark), "and it is the standard neutral off track");
            // the knob is white in both, off and on
            let shell_knob = shell_px(&shell, 10.0 + sh / 2.0, 8.0 + sh / 2.0, scale);
            let settings_knob = settings_px(&settings, 10.0 + 2.0 + spec::switch_knob() / 2.0, 8.0 + spec::switch_height() / 2.0, scale);
            assert_eq!((shell_knob, settings_knob), ([255; 3], [255; 3]), "white knob when off");
            // on: the accent track, the knob at the other end
            let mut shell_on = panel(&theme, scale);
            draw_status_switch(&mut shell_on, 10.0, 8.0, 1.0, &theme, scale);
            let settings_on = settings_switch(&theme, scale, 1.0);
            assert_eq!(shell_px(&shell_on, 10.0 + 5.0, 8.0 + sh / 2.0, scale), theme.accent);
            assert_eq!(settings_px(&settings_on, 10.0 + 5.0, 8.0 + spec::switch_height() / 2.0, scale), theme.accent);
            assert_eq!(shell_px(&shell_on, 10.0 + sw - sh / 2.0, 8.0 + sh / 2.0, scale), [255; 3]);
        }
    }
}

#[test]
fn the_knob_has_the_same_inset_and_the_same_140ms_slide() {
    // inset: track height minus knob, halved
    let shell_inset = (crate::status_menu::TOGGLE_H - crate::status_menu::TOGGLE_THUMB) / 2.0;
    assert_eq!(shell_inset, spec::switch_inset(), "knob inset");
    // travel: the knob moves from one inset to the other
    assert_eq!(crate::status_menu::TOGGLE_W - crate::status_menu::TOGGLE_THUMB - 2.0 * shell_inset, crate::status_menu::TOGGLE_W - crate::status_menu::TOGGLE_H, "the shell knob travels width minus height");
    assert_eq!(spec::switch_width() - spec::switch_knob() - 2.0 * spec::switch_inset(), 18.0, "the toolkit knob travel");
    // the slide: the registry's micro event, 140 ms, for both
    assert_eq!(sankasi_motion::registry().token_ms("micro"), 140.0);
    assert_eq!(crate::motion::DND_SLIDE_MS, 140.0);
    let t0 = std::time::Instant::now();
    let mut tw = controls::Tween::switch(0.0);
    tw.set_target(1.0, t0);
    assert!(tw.value(t0 + std::time::Duration::from_millis(139)) < 1.0, "still sliding at 139 ms");
    assert_eq!(tw.value(t0 + std::time::Duration::from_millis(140)), 1.0, "arrived at 140 ms");
    assert!(tw.value(t0 + std::time::Duration::from_millis(70)) > 0.1, "moving at 70 ms");
}

/// BL1711 asked for the unselected label to read apart from the selected at 3:1; BL2395 (design review 04-bar-notifications, coordinator
/// 28 Nov) supersedes that: the unselected tab is available, so its label is text_primary at full opacity too and only the pill marks
/// the selection. The painting half of the test is unchanged: each label is painted in its own ink at both scales.
#[test]
fn the_selected_and_unselected_tab_labels_are_both_text_primary_bl2395(){
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let pal = crate::today_draw::Palette {
            fg: theme.fg,
            muted: theme.mut_,
            accent: theme.accent,
            accent2: theme.accent,
            hover: theme.hover,
            border: theme.line,
        };
        let (selected, unselected) = crate::today_draw::tab_inks(&pal);
        assert_eq!(selected, theme.fg);
        assert_eq!(unselected, theme.fg, "BL2395: the unselected tab is text_primary, not a dimmer ink ({})", if theme.dark { "dark" } else { "light" });
        // the unselected label stays legible on the trough
        assert!(sankasi_ui::theme::contrast(unselected, theme.hover) >= 3.0 || !theme.dark, "the unselected label is still readable");
        // and what the tabs paint at both scales uses those inks
        for scale in [1.0_f32, 2.0] {
            let mut pm = Pixmap::new((320.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
            pm.fill(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            crate::today_draw::draw_tabs(&mut pm, &mut text, &pal, 320.0, 0.0, scale);
            let has = |ink: [u8; 3], x0: f32, x1: f32| {
                (((crate::today::TAB_TOP * scale) as u32)..(((crate::today::TAB_TOP + crate::today::TAB_H) * scale) as u32)).any(|y| {
                    (((x0 * scale) as u32)..((x1 * scale) as u32)).any(|x| {
                        let p = pm.pixel(x, y).unwrap();
                        [p.red(), p.green(), p.blue()] == ink
                    })
                })
            };
            assert!(has(selected, 16.0, 160.0), "the selected label is painted in the foreground at scale {scale}");
            assert!(has(unselected, 160.0, 304.0), "the unselected label is painted in its own ink at scale {scale}");
        }
    }
}

/// BL1813: one decision, one token. The notification-centre (status) switch and the Settings switch both resolve their off
/// track to the `switch_off` token (same value in the dark and light themes, in what they paint), neither names another colour for
/// it, and docs/design/look-and-feel.md names the token.
#[test]
fn bl1813_both_switches_read_the_switch_off_token_and_the_doc_names_it() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let token = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
        let (sw, sh) = (crate::status_menu::TOGGLE_W, crate::status_menu::TOGGLE_H);
        let mut shell = panel(&theme, 1.0);
        draw_status_switch(&mut shell, 10.0, 8.0, 0.0, &theme, 1.0);
        assert_eq!(shell_px(&shell, 10.0 + sw - 6.0, 8.0 + sh / 2.0, 1.0), token, "the notification-centre switch paints the token");
        let settings = settings_switch(&theme, 1.0, 0.0);
        assert_eq!(settings_px(&settings, 10.0 + spec::switch_width() - 6.0, 8.0 + spec::switch_height() / 2.0, 1.0), token, "the Settings switch paints the token");
    }
    // BL4726 (design loop 7): both switches resolve the off track to the shared
    // standard neutral track (sankasi_toolkit::standard::switch_track), not a
    // per-surface colour.
    let shell_src = include_str!("draw.rs");
    let at = shell_src.find("fn draw_status_switch").expect("the status switch painter");
    let shell_fn = &shell_src[at..at + 900];
    assert!(shell_fn.contains("standard::switch_track(false, true") && !shell_fn.contains("token(\"muted\")") && !shell_fn.contains("token(\"border\")"), "{shell_fn}");
    let toolkit_src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
    let at = toolkit_src.find("pub fn draw_switch(").expect("the toolkit switch");
    let toolkit_fn = &toolkit_src[at..at + 800];
    assert!(toolkit_fn.contains("standard::switch_track(false, true") && !toolkit_fn.contains("token(\"muted\")") && !toolkit_fn.contains("token(\"border\")"), "{toolkit_fn}");
    let doc = include_str!("../../../docs/design/look-and-feel.md");
    assert!(doc.contains("`switch_off`"), "look-and-feel.md names the off-track token");
}
