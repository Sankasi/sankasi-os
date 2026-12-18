//! BL4446 (design apps review 5 Dec, "P1 Controls and focus"; the design team's ruling design-review/bl4443-bl4446-design-0630/spec.md, B): the
//! standard control tokens for the default dark and light looks, on the window material. One place for the buttons (primary, secondary,
//! destructive: rest, hover, pressed, and the 1 px boundary), the search/text field, the switch, and the one neutral DISABLED treatment every
//! control shares: an opaque neutral face and a neutral label whose contrast to that face is held between 2.0:1 and 3.0:1, so a disabled
//! control is visible but can never be mistaken for an enabled one (no accent, no destructive red, no whole-control veil, no hover or focus).

/// The button variants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Destructive,
}

/// The interaction phase of an enabled control.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Rest,
    Hover,
    Pressed,
}

const fn rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// A button's face for `kind` in `phase` (design B2: rest -> hover -> pressed).
pub fn button_face(kind: ButtonKind, phase: Phase, dark: bool) -> [u8; 3] {
    let t: [u32; 3] = match (kind, dark) {
        (ButtonKind::Primary, true) => [0x3569BD, 0x2D5CA8, 0x244C8D],
        (ButtonKind::Primary, false) => [0x2868C7, 0x205BB2, 0x194D99],
        (ButtonKind::Secondary, true) => [0x353639, 0x41454D, 0x292E36],
        (ButtonKind::Secondary, false) => [0xE9EDF2, 0xDEE4EC, 0xCDD5E0],
        (ButtonKind::Destructive, true) => [0xB83A42, 0xA8323A, 0x922B33],
        (ButtonKind::Destructive, false) => [0xB52D38, 0x9E2630, 0x87202A],
    };
    rgb(t[match phase { Phase::Rest => 0, Phase::Hover => 1, Phase::Pressed => 2 }])
}

/// A button's label (design B2): white, but the light secondary's dark ink.
pub fn button_label(kind: ButtonKind, dark: bool) -> [u8; 3] {
    if kind == ButtonKind::Secondary && !dark { rgb(0x1C2028) } else { [255, 255, 255] }
}

/// The 1 px opaque boundary of every enabled button and of fields and switch tracks (design B2): kept through hover and press.
pub fn boundary(dark: bool) -> [u8; 3] {
    if dark { rgb(0xD2D8E2) } else { rgb(0x414B59) }
}

/// The disabled face of every control (design B4), opaque.
pub fn disabled_face(dark: bool) -> [u8; 3] {
    if dark { rgb(0x2B3038) } else { rgb(0xE0E4EA) }
}

/// The disabled foreground (label, placeholder, icon, switch knob) (design B4): light #858D98; dark the neutral between the face and white that
/// is exactly 2.6:1 against the face.
pub fn disabled_fg(dark: bool) -> [u8; 3] {
    if !dark {
        return rgb(0x858D98);
    }
    let face = disabled_face(true);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let t = (lo + hi) / 2.0;
        if contrast(mix(face, [255, 255, 255], t), face) < 2.6 { lo = t } else { hi = t }
    }
    mix(face, [255, 255, 255], hi)
}

/// The search / text field (design B1): fill colour, its alpha at rest and on hover or focus, the boundary, the hover boundary, the entered
/// text and the placeholder (and search icon).
pub struct FieldTokens {
    pub fill: [u8; 3],
    pub fill_alpha_rest: f32,
    pub fill_alpha_active: f32,
    pub border: [u8; 3],
    pub border_hover: [u8; 3],
    pub text: [u8; 3],
    pub placeholder: [u8; 3],
}

pub fn field(dark: bool) -> FieldTokens {
    FieldTokens {
        fill: if dark { rgb(0x1C2028) } else { rgb(0xF4F6FA) },
        fill_alpha_rest: 0.80,
        fill_alpha_active: 0.88,
        border: boundary(dark),
        border_hover: if dark { [255, 255, 255] } else { rgb(0x1C2028) },
        text: if dark { [255, 255, 255] } else { rgb(0x1C2028) },
        placeholder: if dark { rgb(0xABB4C2) } else { rgb(0x56606E) },
    }
}

/// The switch (design B5): 40 x 22 px, radius 11, an 18 px knob centred at x 11 (off) or 29 (on). Track and knob for off, on and disabled.
/// BL4971: the light off track was 0xE9EDF2 — near-identical to the white card it sits on, so only the dark knob showed
/// (review loop13-pc4b proposal 3: "isolated black disks"). The light off track is now the switch_off token's muted tone
/// (look-and-feel §Toggle rows: the off track is the `switch_off` token, the thumb white), the same value the shell's status
/// switches paint, and the enabled knob is white in both themes so the knob reads as one white knob on a visible track.
pub fn switch_track(on: bool, enabled: bool, dark: bool) -> [u8; 3] {
    if !enabled {
        return disabled_face(dark);
    }
    match (on, dark) {
        (true, true) => rgb(0x0A84FF),
        (true, false) => rgb(0x007AFF),
        (false, true) => rgb(0x787880),
        (false, false) => rgb(0xA8A8B0),
    }
}

#[allow(unused_variables)] // BL4845 warnings sweep
pub fn switch_knob(on: bool, enabled: bool, dark: bool) -> [u8; 3] {
    if !enabled {
        disabled_fg(dark)
    } else {
        // BL4971: white in both themes (was 0x1C2028 in the light off state — the black disk the review flagged)
        [255, 255, 255]
    }
}

/// The knob centre's x offset in the track: the inset plus half the knob, then 16 px of travel (BL9882: the 38 px switch —
/// 11 off, 27 on). The same place `controls::switch_knob_x` puts it.
pub fn switch_knob_x(on: bool) -> i32 {
    if on { 27 } else { 11 }
}

/// WCAG relative luminance of an sRGB colour.
pub fn luminance(c: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// design B4: disabled foregrounds sit between 2.0:1 and 3.0:1 on the disabled face (dark at 2.6:1), and the face carries no hue.
    #[test]
    fn bl4446_disabled_is_neutral_and_its_label_contrast_is_between_2_and_3() {
        for dark in [true, false] {
            let (face, fg) = (disabled_face(dark), disabled_fg(dark));
            let c = contrast(fg, face);
            assert!((2.0..=3.0).contains(&c), "dark={dark}: disabled label {fg:?} on {face:?} is {c:.2}:1");
            if dark {
                assert!((c - 2.6).abs() < 0.08, "dark: {c:.3}");
            }
            for col in [face, fg] {
                let spread = col.iter().max().unwrap() - col.iter().min().unwrap();
                // a cool grey (the design team's light #858D98 spans 19 levels), never the accent's blue (#3569BD: 136) or the destructive red
                assert!(spread <= 20, "dark={dark}: {col:?} is not neutral");
            }
            // never as loud as an enabled label on its button
            for kind in [ButtonKind::Primary, ButtonKind::Secondary, ButtonKind::Destructive] {
                let enabled = contrast(button_label(kind, dark), button_face(kind, Phase::Rest, dark));
                assert!(enabled >= 4.5, "dark={dark} {kind:?}: enabled label {enabled:.2}:1");
                assert!(enabled > c + 1.0, "dark={dark} {kind:?}: enabled {enabled:.2} vs disabled {c:.2}");
            }
        }
    }

    /// design B2: the faces, labels and boundary are the ruled numbers; the boundary is >= 3:1 against the dark and light material.
    #[test]
    fn bl4446_button_tokens_are_the_ruled_ones() {
        assert_eq!(button_face(ButtonKind::Primary, Phase::Hover, true), [0x2D, 0x5C, 0xA8]);
        assert_eq!(button_face(ButtonKind::Secondary, Phase::Pressed, false), [0xCD, 0xD5, 0xE0]);
        assert_eq!(button_face(ButtonKind::Destructive, Phase::Rest, true), [0xB8, 0x3A, 0x42]);
        assert_eq!(button_label(ButtonKind::Secondary, false), [0x1C, 0x20, 0x28]);
        // the material is the BL4418 tint with what is behind: dark about (31,34,41), light about (240,242,246)
        assert!(contrast(boundary(true), [31, 34, 41]) >= 3.0);
        assert!(contrast(boundary(false), [240, 242, 246]) >= 3.0);
        let f = field(true);
        assert_eq!((f.fill_alpha_rest, f.fill_alpha_active), (0.80, 0.88));
        assert!(contrast(field(true).placeholder, [31, 34, 41]) >= 4.5 && contrast(field(false).placeholder, [244, 246, 250]) >= 4.5);
    }

    /// design B5: off and on differ in position (18 px) and colour; a disabled switch keeps its position with neutral colours.
    #[test]
    fn bl4446_switch_off_and_on_are_unmistakable() {
        assert_eq!(switch_knob_x(true) - switch_knob_x(false), 16);
        for dark in [true, false] {
            assert_ne!(switch_track(true, true, dark), switch_track(false, true, dark));
            assert!(contrast(switch_knob(false, true, dark), switch_track(false, true, dark)) >= 3.0, "dark={dark}: off knob");
            assert!(contrast(switch_knob(true, true, dark), switch_track(true, true, dark)) >= 3.0, "dark={dark}: on knob");
            let c = contrast(switch_knob(true, false, dark), switch_track(true, false, dark));
            assert!((2.0..=3.0).contains(&c), "dark={dark}: disabled knob {c:.2}:1");
        }
    }

    /// BL4971 (loop13-pc4b proposal 3): in the LIGHT theme the off track was 0xE9EDF2 — near-identical to the white
    /// card it sits on — and the knob 0x1C2028, so every off switch read as an isolated black disk. Both renderers
    /// (controls.rs and controls_skia.rs) take these values, so the fix lands here: the light off track is the
    /// switch_off token's muted tone (a visible track, contrast >= 3:1 against the knob) and the enabled knob is
    /// white in both themes, one white knob in a visible track.
    #[test]
    fn bl4971_light_off_switch_has_a_visible_track_and_a_white_knob() {
        let track = switch_track(false, true, false);
        let knob = switch_knob(false, true, false);
        assert_ne!(track, rgb(0xE9EDF2), "the light off track is not the old invisible tone");
        assert_eq!(knob, [255, 255, 255], "the enabled knob is white in both themes");
        // the track is visible: it sits on a near-white card (0xFBFCFD), so it must not be one itself
        assert!(contrast(track, [0xFB, 0xFC, 0xFD]) >= 1.5, "the light off track reads against the light card");
        // and the white knob still reads on it (the same rule the design B5 test applies to the dark theme)
        assert!(contrast(knob, track) >= 3.0, "the light off knob reads on the track");
        // dark theme keeps the BL4726 values
        assert_eq!(switch_track(false, true, true), rgb(0x787880));
        assert_eq!(switch_knob(false, true, true), [255, 255, 255]);
    }

    #[test]
    fn bl10027_macos_toggle_palette_and_geometry() {
        assert_eq!(crate::controls::SWITCH_W, 38);
        assert_eq!(crate::controls::SWITCH_H, 22);
        assert_eq!(crate::controls::spec::switch_knob(), 18.0);
        assert_eq!(switch_track(false, true, true), rgb(0x787880));
        assert_eq!(switch_track(false, true, false), rgb(0xA8A8B0));
        assert_eq!(switch_track(true, true, true), rgb(0x0A84FF));
        assert_eq!(switch_track(true, true, false), rgb(0x007AFF));
    }
}
