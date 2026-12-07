//! BL4446 (design, design-review/bl4443-bl4446-design-0630/spec.md item 1): keyboard focus is a 2 px clear gap outside the control,
//! then a 2 px black stroke, then a 2 px white stroke, never clipped by the control; only after keyboard navigation, never after
//! pointer input; high contrast keeps it. Every control kind of the toolkit is rendered after a Tab and measured on all four sides.
use sankasi_toolkit::controls::{self, CHECKBOX, CONTROL_H, SWITCH_H, SWITCH_W};
use sankasi_toolkit::focus::{self, FocusManager, FOCUS_OUTLINE_INNER, FOCUS_OUTLINE_OUTER, KEY_TAB};
use sankasi_toolkit::interaction::{self, ButtonRole, State};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::theme::{A11yPrefs, Theme};
use sankasi_toolkit::window::Modifiers;
use sankasi_toolkit::Rect;

const KINDS: [&str; 8] = ["checkbox", "switch", "slider", "dropdown", "segmented", "button", "field", "row"];

/// The control's own rectangle (logical px): where its body ends and the outline's gap begins.
fn control_rect(kind: &str, font: &mut FontCache) -> (f32, f32, f32, f32) {
    match kind {
        "checkbox" => (40.0, 40.0, CHECKBOX as f32, CHECKBOX as f32),
        "switch" => (40.0, 40.0, SWITCH_W as f32, SWITCH_H as f32),
        "slider" => {
            let (th, thumb) = (controls::spec::slider_track(), controls::spec::slider_thumb());
            let (cx, cy) = (40.0 + 200.0 * 0.5, 40.0 + th / 2.0);
            (cx - thumb / 2.0, cy - thumb / 2.0, thumb, thumb)
        }
        "dropdown" | "segmented" => (40.0, 40.0, 200.0, CONTROL_H as f32),
        "button" => (40.0, 40.0, 120.0, 32.0),
        "field" => (40.0, 40.0 + (font.line_height() + 4.0).round(), 200.0, 32.0),
        _ => (40.0, 40.0, 200.0, 36.0),
    }
}

fn render(kind: &str, theme: &Theme, scale: f32, fm: &FocusManager) -> Renderer {
    let mut buf = Renderer::new_scaled_f(320, 140, scale);
    buf.clear(controls::raised(theme));
    let focused = fm.focus_visible && fm.focused_id() == Some(0);
    let mut font = FontCache::new(13.0);
    match kind {
        "checkbox" => controls::draw_checkbox(&mut buf, theme, 40, 40, true, focused),
        "switch" => controls::draw_switch(&mut buf, theme, 40, 40, 1.0, focused),
        "slider" => { controls::draw_slider(&mut buf, theme, 40, 40, 200, 0.5, focused); }
        "dropdown" => controls::draw_dropdown(&mut buf, theme, &mut font, 40, 40, 200, "Value", false, focused),
        "segmented" => controls::draw_segmented(&mut buf, theme, &mut font, 40, 40, 200, &["One", "Two"], 0.0, focused),
        "button" => { interaction::draw_button(&mut buf, theme, (40, 40, 120, 32), ButtonRole::Primary, State { focus_visible: focused, ..Default::default() }); }
        "field" => {
            let mut field = sankasi_toolkit::widgets::InputField::new("Name", 40, 40, 200).with_value("Ada");
            field.focused = focused;
            field.draw(&mut buf, theme, &mut font);
        }
        // a plain focus target (a list row): the FocusManager draws the outline itself
        _ => fm.draw_focus_ring(&mut buf, theme),
    }
    buf
}

fn manager(kind: &str) -> FocusManager {
    let mut fm = FocusManager::new();
    let (x, y, w, h) = control_rect(kind, &mut FontCache::new(13.0));
    fm.register(Rect { x, y, w, h });
    fm.register(Rect { x: 0.0, y: 120.0, w: 40.0, h: 10.0 });
    fm.set_default_ring_role("control");
    fm
}

fn no_mods() -> Modifiers {
    Modifiers { ctrl: false, shift: false, alt: false, logo: false }
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 6)
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// Walks out from the middle of each side of the control, one physical pixel at a time, and checks each pixel against the design team's bands.
/// BL4661: inner and outer colours come from the theme's tokens (focus_ring_inner / focus_ring_outer), not hardcoded constants.
fn assert_outline(kind: &str, theme_name: &str, scale: f32, focused: &Renderer, plain: &Renderer, rect: (f32, f32, f32, f32), inner: [u8; 3], outer: [u8; 3]) {
    let (x, y, w, h) = rect;
    let s = |v: f32| (v * scale).round() as i32;
    let (cx, cy) = (s(x + w / 2.0), s(y + h / 2.0));
    let (l, t, r, b) = (s(x), s(y), s(x + w), s(y + h));
    let steps = (8.0 * scale) as i32;
    for side in ["top", "bottom", "left", "right"] {
        for k in 1..=steps {
            // the k-th physical pixel outside the edge; its centre is (k - 0.5) physical px from it
            let (px, py) = match side {
                "top" => (cx, t - k),
                "bottom" => (cx, b + k - 1),
                "left" => (l - k, cy),
                _ => (r + k - 1, cy),
            };
            let d = (k as f32 - 0.5) / scale;
            let got = at(focused, px, py);
            let what = format!("{kind} {theme_name} x{scale} {side}: {d} px outside the control");
            // where the side is a curve (a pill's end, a round thumb) the bands' edges are anti-aliased by a step or two
            let want = if d < 2.0 || d >= 6.0 { at(plain, px, py) } else if d < 4.0 { inner } else { outer };
            let band = if d < 2.0 { "the 2 px gap stays clear" } else if d < 4.0 { "the 2 px inner stroke" } else if d < 6.0 { "the 2 px outer stroke" } else { "nothing beyond the outline" };
            assert!(near(got, want), "{what}: {band}: got {got:?}, want {want:?}");
        }
    }
}

fn themes() -> Vec<(&'static str, Theme)> {
    let hc = |t: Theme| t.with_a11y(A11yPrefs { increased_contrast: true, ..Default::default() });
    vec![("dark", Theme::dark()), ("light", Theme::light()), ("hc-dark", hc(Theme::dark())), ("hc-light", hc(Theme::light()))]
}

#[test]
fn bl4446_every_control_kind_gets_the_unclipped_gap_black_white_outline_after_a_tab() {
    for (name, theme) in themes() {
        for scale in [1.0, 2.0] {
            for kind in KINDS {
                let mut fm = manager(kind);
                let plain = render(kind, &theme, scale, &fm);
                assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), focus::FocusAction::Moved(0));
                let focused = render(kind, &theme, scale, &fm);
                let (outer, inner) = focus::focus_outline_colors(&theme);
                assert_outline(kind, name, scale, &focused, &plain, control_rect(kind, &mut FontCache::new(13.0)), inner, outer);
            }
        }
    }
}

#[test]
fn bl4446_the_outline_never_follows_pointer_input() {
    for (name, theme) in themes() {
        for kind in KINDS {
            let mut fm = manager(kind);
            let plain = render(kind, &theme, 1.0, &fm);
            // a click focuses the control without the outline
            fm.focus(0);
            fm.pointer();
            assert!(render(kind, &theme, 1.0, &fm).pixels() == plain.pixels(), "{kind} {name}: no outline after a click");
            // Tab shows it; the next pointer input hides it again
            fm.handle_key(KEY_TAB, &no_mods());
            fm.handle_key(KEY_TAB, &no_mods());
            assert_eq!(fm.focused_id(), Some(0));
            assert!(render(kind, &theme, 1.0, &fm).pixels() != plain.pixels(), "{kind} {name}: the outline after Tab");
            fm.pointer();
            assert!(render(kind, &theme, 1.0, &fm).pixels() == plain.pixels(), "{kind} {name}: pointer input hides the outline");
        }
    }
}

#[test]
fn bl4446_the_outline_is_independent_of_selection_and_strong_against_any_surface() {
    // a selected (checked, on) control and an unselected one get the same outline
    let theme = Theme::dark();
    let ring = |checked: bool| {
        let mut b = Renderer::new(120, 120);
        b.clear(controls::raised(&theme));
        controls::draw_checkbox(&mut b, &theme, 40, 40, checked, true);
        (1..=8).map(|k| at(&b, 50, 40 - k)).collect::<Vec<_>>()
    };
    assert_eq!(ring(true), ring(false), "selection does not change the focus outline");
    // one of the two strokes reaches 3:1 against any surface the control sits on (spec: a >= 3:1 visible stroke)
    for v in (0..=255).step_by(15) {
        let surface = [v as u8; 3];
        let best = sankasi_toolkit::theme::contrast(FOCUS_OUTLINE_INNER, surface).max(sankasi_toolkit::theme::contrast(FOCUS_OUTLINE_OUTER, surface));
        assert!(best >= 3.0, "surface {surface:?}: {best}");
    }
    assert!(sankasi_toolkit::theme::contrast(FOCUS_OUTLINE_INNER, FOCUS_OUTLINE_OUTER) >= 3.0);
    // BL4661: the stock themes' pair comes from tokens.json (focus_ring_outer / focus_ring_inner),
    // which may differ from the BL4446 spec constants; verify the function returns a valid pair.
    for t in [Theme::dark(), Theme::light()] {
        let (outer, inner) = focus::focus_outline_colors(&t);
        let pair = focus::focus_ring_pair(&t);
        assert!(pair.is_some(), "stock theme must have a focus ring pair");
        assert_eq!(pair.unwrap(), (outer, inner));
        // inner and outer must be distinct for the two-stroke outline to be visible
        assert_ne!(inner, outer, "inner and outer strokes must differ");
    }
}
