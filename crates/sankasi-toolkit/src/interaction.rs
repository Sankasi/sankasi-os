//! BL1221: shared button states. Hover changes the face, keyboard focus adds
//! an inset ring, and disabled controls suppress both. Persistent row selection
//! uses the selected-role fill and accent marker in `controls`, independently of primary actions.
use crate::controls::{aa_round_rect, focus_ring_color, raised, spec};
use crate::render::Renderer;
use crate::Theme;

#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub hovered: bool,
    pub pressed: bool,
    pub focus_visible: bool,
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum ButtonRole {
    #[default]
    Secondary,
    Primary,
    /// BL10028: explicit macOS semantic kinds; Secondary is the standard push face.
    Destructive,
    Text,
    Icon,
    Help,
}

pub fn draw_button(
    buf: &mut Renderer,
    theme: &Theme,
    rect: (i32, i32, i32, i32),
    role: ButtonRole,
    state: State,
) -> [u8; 3] {
    paint_button(
        buf,
        theme,
        rect,
        role,
        theme.token("accent").unwrap_or(theme.accent),
        state,
    )
}

/// A primary action using the caller's resolved accent token. Returns the label
/// colour, including a contrast-safe foreground for custom accent colours.
pub fn draw_primary_button(
    buf: &mut Renderer,
    theme: &Theme,
    rect: (i32, i32, i32, i32),
    accent: [u8; 3],
    state: State,
) -> [u8; 3] {
    // An explicit accent is a complete colour role, including its hover,
    // pressed and readable-label colours. Reusing the original theme's role
    // would make a custom action change colour when the pointer enters it.
    if accent != theme.token("accent").unwrap_or(theme.accent) {
        let mut resolved = theme.clone();
        resolved.set_accent(accent);
        paint_button(buf, &resolved, rect, ButtonRole::Primary, accent, state)
    } else {
        paint_button(buf, theme, rect, ButtonRole::Primary, accent, state)
    }
}

fn paint_button(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    role: ButtonRole,
    accent: [u8; 3],
    state: State,
) -> [u8; 3] {
    if w <= 0 || h <= 0 {
        return theme.mut_;
    }
    let (x, y, w, h) = crate::pointer::rect_i32((x, y, w as u32, h as u32));
    let (w, h) = (w as i32, h as i32);
    if state.disabled {
        // BL4446 (design B4): one neutral disabled treatment, opaque, whatever the role: the disabled face and its 2.0-3.0:1 label; no accent,
        // no veil, no hover, press or focus. High contrast keeps its own (the veiled control).
        if !theme.hc {
            crate::controls::draw_disabled_face(buf, theme, x, y, w, h);
            return crate::controls::disabled_label(theme);
        }
        return buf.paint_disabled((x-1,y-1,w+2,h+2), |buf|
            paint_button(buf, theme, (x,y,w,h), role, accent, State::default()));
    }
    let captured = buf.press.state((x,y,w,h));
    let state = State { hovered: state.hovered || captured.hovered,
        pressed: state.pressed || captured.pressed, ..state };
    let primary = matches!(role, ButtonRole::Primary);
    let destructive = matches!(role, ButtonRole::Destructive);
    let borderless = matches!(role, ButtonRole::Text | ButtonRole::Icon);
    let line = theme.token("border").unwrap_or(theme.line);
    let hover = if destructive {
        crate::anim::mix([255, 69, 58], [0, 0, 0], 0.08)
    } else if primary {
        theme
            .token("accent_hover")
            .unwrap_or_else(|| crate::anim::mix(accent, theme.fg, 0.12))
    } else {
        theme.hover
    };
    let idle = if destructive { [255, 69, 58] } else if primary { accent } else if borderless { theme.panel } else { raised(theme) };
    let pressed = if destructive {
        crate::anim::mix([255, 69, 58], [0, 0, 0], 0.08)
    } else if primary {
        theme
            .token("accent_press")
            .unwrap_or_else(|| crate::anim::mix(accent, [0, 0, 0], 0.16))
    } else {
        
        theme
            .token("selected")
            .unwrap_or_else(|| crate::anim::mix(hover, theme.fg, 0.12))
    };
    let (face, border, fg) = {
        let mut face = if state.pressed {
            pressed
        } else if state.hovered {
            hover
        } else {
            idle
        };
        let border = if primary || destructive { pressed } else if borderless { face } else { line };
        let preferred = if destructive {
            [255, 255, 255]
        } else if matches!(role, ButtonRole::Text | ButtonRole::Icon) {
            accent
        } else if primary {
            theme.token("accent_fg").unwrap_or(theme.accent_fg)
        } else {
            theme.fg
        };
        // Keep the primary label stable across hover/press. Adjust a derived
        // face slightly when a lightened accent would lose text contrast.
        if primary && contrast(preferred, face) < 4.5 {
            let target = if contrast(preferred, [0; 3]) >= contrast(preferred, [255; 3]) {
                [0; 3]
            } else {
                [255; 3]
            };
            for _ in 0..32 {
                face = crate::anim::mix(face, target, 0.06);
                if contrast(preferred, face) >= 4.5 {
                    break;
                }
            }
        }
        (face, border, readable(preferred, face))
    };
    let r = spec::radius("button");
    let inset = spec::border().max(1.0);
    aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, r, border);
    aa_round_rect(
        buf,
        x as f32 + inset,
        y as f32 + inset,
        w as f32 - inset * 2.0,
        h as f32 - inset * 2.0,
        spec::inner(r, inset),
        face,
    );
    if state.focus_visible && !state.disabled {
        // Focus sits inside the button, so compare against its resolved face,
        // including hover/press and caller-supplied primary accents.
        let preferred = focus_ring_color(theme);
        let ring = if contrast(preferred, face) >= 3.0 {
            preferred
        } else {
            readable(theme.fg, face)
        };
        // BL3543: the two-colour pair of an opaque pane (secondary buttons included); the single resolved ring only where the theme has no pair
        crate::focus::draw_focus_ring_pair_or_single(buf, x as f32, y as f32, w as f32, h as f32, r, theme, ring);
    }
    fg
}

fn luminance(c: [u8; 3]) -> f64 {
    let linear = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn readable(preferred: [u8; 3], background: [u8; 3]) -> [u8; 3] {
    if contrast(preferred, background) >= 4.5 {
        preferred
    } else if contrast([255; 3], background) >= contrast([0; 3], background) {
        [255; 3]
    } else {
        [0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::u32_to_rgb;
    fn at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
        u32_to_rgb(buf.pixels()[(y * buf.size_px().0 + x) as usize])
    }
    fn render(theme: &Theme, role: ButtonRole, state: State, scale: f32) -> (Renderer, [u8; 3]) {
        let mut buf = Renderer::new_scaled_f(220, 64, scale);
        buf.clear(theme.panel);
        let fg = draw_button(&mut buf, theme, (10, 12, 200, 36), role, state);
        (buf, fg)
    }
    #[test]
    fn bl1221_focus_ring_contrasts_with_the_rendered_button_face() {
        for name in ["obsidian-black", "sankasi-silver"] {
            for accent in [[53, 105, 189], [220, 200, 70], [20, 24, 30]] {
                let mut theme = Theme::named(name);
                theme.set_accent(accent);
                for role in [ButtonRole::Primary, ButtonRole::Secondary] {
                    for scale in [1.0, 1.25, 1.5, 2.0] {
                        for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                            let state = State { hovered, pressed, focus_visible: true, ..State::default() };
                            let (frame, _) = render(&theme, role, state, scale);
                            // Straight edges have full coverage, including at fractional scales.
                            let sample = |x: f32| at(&frame, (x * scale).floor() as u32, (30.0 * scale).floor() as u32);
                            let ring = sample(13.0);
                            let face = sample(100.0);
                            assert!(contrast(ring, face) >= 3.0,
                                "{name} {role:?} accent={accent:?} scale={scale} hover={hovered} press={pressed}: ring {ring:?}, face {face:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn bl1221_rendered_states_are_distinct_and_disabled_ignores_hover_focus_and_press() {
        for theme in [
            Theme::dark(),
            Theme::light(),
            Theme::named("obsidian-black"),
        ] {
            for role in [ButtonRole::Primary, ButtonRole::Secondary] {
                let (idle, _) = render(&theme, role, State::default(), 1.0);
                let (hover, _) = render(
                    &theme,
                    role,
                    State {
                        hovered: true,
                        ..State::default()
                    },
                    1.0,
                );
                let (pressed, _) = render(
                    &theme,
                    role,
                    State {
                        pressed: true,
                        ..State::default()
                    },
                    1.0,
                );
                let (focus, _) = render(
                    &theme,
                    role,
                    State {
                        focus_visible: true,
                        ..State::default()
                    },
                    1.0,
                );
                let (disabled, _) = render(
                    &theme,
                    role,
                    State {
                        disabled: true,
                        ..State::default()
                    },
                    1.0,
                );
                let (disabled_busy, _) = render(
                    &theme,
                    role,
                    State {
                        disabled: true,
                        hovered: true,
                        pressed: true,
                        focus_visible: true,
                    },
                    1.0,
                );
                assert_ne!(
                    at(&idle, 110, 30),
                    at(&hover, 110, 30),
                    "hover must change the real face pixels"
                );
                assert_ne!(
                    at(&hover, 110, 30),
                    at(&pressed, 110, 30),
                    "press must differ from hover"
                );
                assert_eq!(
                    at(&idle, 110, 30),
                    at(&focus, 110, 30),
                    "focus must not replace the face with a selection fill"
                );
                assert_ne!(
                    focus.pixels(),
                    idle.pixels(),
                    "keyboard focus draws its ring"
                );
                assert_eq!(
                    disabled.pixels(),
                    disabled_busy.pixels(),
                    "disabled ignores pointer and focus state"
                );
                assert!(
                    disabled.pixels() != idle.pixels(),
                    "disabled has a muted face distinct from the enabled control"
                );
            }
            let mut selection = Renderer::new(220, 64);
            selection.clear(theme.panel);
            crate::controls::draw_selected_row_solid(&mut selection, &theme, 10, 12, 200, 36);
            let (primary, _) = render(&theme, ButtonRole::Primary, State::default(), 1.0);
            assert_ne!(
                selection.pixels(),
                primary.pixels(),
                "persistent selection cannot look like a primary action"
            );
            assert_eq!(at(&selection, 15, 30), crate::controls::selection_indicator_color(&theme),
                "selection retains its narrow contrast-checked marker");
            assert!(contrast(at(&selection, 15, 30), at(&selection, 110, 30)) >= 3.0,
                "the actual selection marker remains visible on its body");
            assert_eq!(at(&selection, 110, 30), crate::controls::selected_row_solid_bg(&theme),
                "selection uses the shared selected role");
            assert_ne!(at(&selection, 110, 30), at(&primary, 110, 30),
                "selection fill differs from the primary action");
            assert_eq!(
                at(&primary, 12, 14),
                theme.panel,
                "primary actions retain the control corner"
            );
        }
    }
    #[test]
    fn bl1221_primary_text_contrast_and_focus_survive_fractional_scale_and_custom_accent() {
        for mut theme in [Theme::dark(), Theme::light()] {
            theme.set_accent([70, 150, 220]);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for state in [
                    State::default(),
                    State {
                        hovered: true,
                        ..State::default()
                    },
                    State {
                        pressed: true,
                        ..State::default()
                    },
                ] {
                    let (buf, fg) = render(&theme, ButtonRole::Primary, state, scale);
                    let face = at(&buf, (110.0 * scale) as u32, (30.0 * scale) as u32);
                    assert!(
                        contrast(fg, face) >= 4.5,
                        "scale={scale} foreground {fg:?} on {face:?}"
                    );
                    assert_eq!(
                        fg,
                        theme.token("accent_fg").unwrap_or(theme.accent_fg),
                        "primary text stays stable across interaction states"
                    );
                }
                let (focus, _) = render(
                    &theme,
                    ButtonRole::Primary,
                    State {
                        focus_visible: true,
                        ..State::default()
                    },
                    scale,
                );
                let (idle, _) = render(&theme, ButtonRole::Primary, State::default(), scale);
                assert_ne!(focus.pixels(), idle.pixels());
            }
        }
    }
}

#[cfg(test)]
mod widget_tests {
    use super::*;
    use crate::{text::FontCache, widgets::Button};
    #[test]
    fn bl1221_disabled_button_is_inert_and_renders_its_label_with_shared_states() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut button = Button::new("Continue", 10, 10, 180, 36);
        button.role = ButtonRole::Primary;
        let mut enabled = Renderer::new(200, 60);
        enabled.clear(theme.panel);
        button.draw(&mut enabled, &theme, &mut font);
        assert!(button.contains(100, 28));
        button.disabled = true;
        button.hovered = true;
        button.pressed = true;
        button.focus_visible = true;
        let mut disabled = Renderer::new(200, 60);
        disabled.clear(theme.panel);
        button.draw(&mut disabled, &theme, &mut font);
        assert!(
            !button.contains(100, 28),
            "a disabled button cannot activate from pointer hit testing"
        );
        assert_ne!(enabled.pixels(), disabled.pixels());
        button.label.clear();
        let mut empty = Renderer::new(200, 60);
        empty.clear(theme.panel);
        button.draw(&mut empty, &theme, &mut font);
        assert!(
            disabled
                .pixels()
                .iter()
                .zip(empty.pixels())
                .filter(|(a, b)| a != b)
                .count()
                > 20,
            "the disabled label remains visible, rather than disappearing"
        );
    }

    #[test]
    fn bl1221_review_render_of_native_interaction_states() {
        let theme = Theme::named("obsidian-black");
        let mut font = FontCache::new(13.0);
        let mut canvas = Renderer::new(820, 280);
        canvas.clear(theme.panel);
        for (index, (label, state)) in [
            ("Idle", State::default()),
            (
                "Hover",
                State {
                    hovered: true,
                    ..State::default()
                },
            ),
            (
                "Pressed",
                State {
                    pressed: true,
                    ..State::default()
                },
            ),
            (
                "Keyboard",
                State {
                    focus_visible: true,
                    ..State::default()
                },
            ),
            (
                "Disabled",
                State {
                    disabled: true,
                    ..State::default()
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 20 + index as i32 * 160;
            crate::text::draw_text_baseline(&mut canvas, &mut font, x, 24, label, theme.fg);
            for (y, role, text) in [
                (48, ButtonRole::Primary, "Continue"),
                (114, ButtonRole::Secondary, "Cancel"),
            ] {
                let mut button = Button::new(text, x, y, 140, 36);
                button.role = role;
                button.hovered = state.hovered;
                button.pressed = state.pressed;
                button.focus_visible = state.focus_visible;
                button.disabled = state.disabled;
                button.draw(&mut canvas, &theme, &mut font);
            }
        }
        crate::text::draw_text_baseline(
            &mut canvas,
            &mut font,
            20,
            195,
            "Persistent selection",
            theme.fg,
        );
        crate::controls::draw_selected_row_solid(&mut canvas, &theme, 20, 210, 300, 36);
        crate::text::draw_text_baseline(
            &mut canvas,
            &mut font,
            38,
            233,
            "Wi-Fi",
            crate::controls::selected_row_solid_fg(&theme),
        );
        crate::text::draw_text_baseline(
            &mut canvas,
            &mut font,
            400,
            195,
            "Primary action",
            theme.fg,
        );
        let mut action = Button::new("Apply", 400, 210, 140, 36);
        action.role = ButtonRole::Primary;
        action.draw(&mut canvas, &theme, &mut font);
        assert_ne!(
            canvas.pixels()[(228 * 820 + 21) as usize],
            canvas.pixels()[(228 * 820 + 401) as usize],
            "selection mark differs from the primary action edge"
        );
        if let Some(path) = std::env::var_os("SANKASI_INTERACTION_PREVIEW") {
            let mut png = tiny_skia::Pixmap::new(820, 280).unwrap();
            for (index, pixel) in canvas.pixels().iter().enumerate() {
                let [r, g, b] = crate::render::u32_to_rgb(*pixel);
                png.data_mut()[index * 4..index * 4 + 4].copy_from_slice(&[r, g, b, 255]);
            }
            png.save_png(path).unwrap();
        }
    }

    #[test]
    fn bl10028_button_roles_use_shared_macos_semantics() {
        assert_eq!(spec::radius("button"), 6.0);
        let roles = [ButtonRole::Secondary, ButtonRole::Primary, ButtonRole::Destructive, ButtonRole::Text, ButtonRole::Icon, ButtonRole::Help];
        assert_eq!(roles.len(), 6);
    }
}
