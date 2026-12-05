//! Caller-resolved primary accents retain their identity across interaction states.
use sankasi_toolkit::{interaction::{self, State}, render::{Renderer, u32_to_rgb}, Theme};

fn paint(theme: &Theme, accent: [u8; 3], scale: f32, state: State) -> (Renderer, [u8; 3], [u8; 3]) {
    let mut pixels = Renderer::new_scaled_f(160, 60, scale);
    pixels.clear(theme.panel);
    let label = interaction::draw_primary_button(&mut pixels, theme,
        (10, 10, 140, 36), accent, state);
    let (w, _) = pixels.size_px();
    let face = u32_to_rgb(pixels.pixels()[((28.0 * scale) as u32 * w
        + (80.0 * scale) as u32) as usize]);
    (pixels, label, face)
}

#[test]
fn bl1221_explicit_primary_accent_keeps_its_states_and_readable_label() {
    for theme in [Theme::dark(), Theme::light(), Theme::named("obsidian-black")] {
        for accent in [[100, 200, 90], [190, 110, 220], [212, 224, 230], [35, 65, 125]] {
            let expected_label = if sankasi_toolkit::theme::contrast([255; 3], accent) >= 4.5 {
                [255; 3]
            } else { [0; 3] };
            for scale in [1.0, 1.25, 2.0] {
                let (idle, _, idle_face) = paint(&theme, accent, scale, State::default());
                let mut faces = Vec::new();
                for state in [State::default(), State { hovered: true, ..State::default() },
                    State { pressed: true, ..State::default() }] {
                    let (_, label, face) = paint(&theme, accent, scale, state);
                    assert_eq!(label, expected_label,
                        "label follows the supplied accent, not the original theme: {accent:?}, {state:?}");
                    assert!(sankasi_toolkit::theme::contrast(label, face) >= 4.5,
                        "primary label {label:?} on {face:?}");
                    assert!((0..3).all(|c| face[c].abs_diff(accent[c]) <= 50),
                        "hover/press changed the action colour: {accent:?} -> {face:?}, {state:?}");
                    faces.push(face);
                }
                assert_ne!(faces[0], faces[1], "hover changes the face");
                assert_ne!(faces[1], faces[2], "pressed differs from hover");
                let (focused, _, focused_face) = paint(&theme, accent, scale,
                    State { focus_visible: true, ..State::default() });
                assert_eq!(focused_face, idle_face, "focus adds a ring without replacing the face");
                assert!(focused.pixels() != idle.pixels(), "keyboard focus must be visible");
                let (disabled, label, _) = paint(&theme, accent, scale,
                    State { disabled: true, ..State::default() });
                let (busy_disabled, busy_label, _) = paint(&theme, accent, scale,
                    State { disabled: true, hovered: true, pressed: true, focus_visible: true });
                assert!(disabled.pixels() == busy_disabled.pixels(), "disabled ignores hover, press and focus");
                assert_eq!(label, busy_label);
            }
        }
    }
}
