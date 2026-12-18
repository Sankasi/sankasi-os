//! BL10023 (owner/topbar-black-always): the top bar is ALWAYS one solid near-black bar, whatever the
//! look — design review 16 Dec 9:33 PM MST: "or let us keep black bar always irrespective of dark/light theme?"
//!
//! - Surface: near-black `#1C1C1E`, fully opaque, in BOTH the Light and the Dark look.
//! - A 1 px bottom hairline `rgba(255,255,255,0.08)` separates the bar from the content beneath it.
//! - Ink: white `#FFFFFF` text, glyphs at 0.85–1.0 alpha.
//!
//! The bar's colours live here and nowhere else: [`BarPalette`] takes no theme argument, so the bar's
//! pixels cannot depend on the system look by construction. That is the point of the row — BL10007's
//! Light variant (`#F5F5F7` at 95 %) is retired, and the bar is *not* painted by swapping
//! `state.theme` to dark for a frame (BL10023 asks for a palette of its own).
//!
//! The module also owns the demo/test switch `SANKASI_TOPBAR_FORCE_OVERFLOW=1`, which makes the layout collapse
//! the app row and the third-party tray icons into their overflow chevrons even when everything would fit, and
//! the two overflow chevrons themselves: `»` with a count badge at the end of the app row, and `‹` left of the
//! system icons for the hidden tray icons.

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

/// The bar's surface in both looks: near-black `#1C1C1E`.
pub const BAR_BG: [u8; 3] = [0x1C, 0x1C, 0x1E];
/// The bar is fully opaque — no wallpaper or frost reaches it (BL10002's floor).
pub const BAR_ALPHA: f32 = 1.0;
/// The bottom hairline: white.
pub const HAIRLINE: [u8; 3] = [255, 255, 255];
/// The hairline is `rgba(255,255,255,0.08)` — a separator, not a rule.
pub const HAIRLINE_ALPHA: f32 = 0.08;
/// The bar's text ink: white `#FFFFFF`.
pub const BAR_INK: [u8; 3] = [255, 255, 255];
/// Glyphs sit at full alpha on the black bar.
pub const BAR_ICON_ALPHA: f32 = 1.0;
/// An inactive monitor's bar keeps its black surface and white ink, only dimmed to the row's floor.
pub const BAR_ICON_ALPHA_MUTED: f32 = 0.85;
/// The bar's status red. The bar is always a DARK surface whatever the system look, so its status
/// colours are the dark-surface ones — the look's own `danger`/`warn` differ between light and dark
/// and would make the bar's pixels follow the look, which is exactly what the row forbids.
pub const BAR_DANGER: [u8; 3] = [0xFF, 0x74, 0x79];
/// The bar's status amber (the dark surface's).
pub const BAR_WARN: [u8; 3] = [0xE7, 0xB5, 0x5E];
/// The bar's status green — `ok` is the one role the two looks already share.
pub const BAR_OK: [u8; 3] = [0x55, 0xC6, 0x98];

/// The bar's whole palette: its surface, its hairline and its ink.
///
/// [`BarPalette::new`] takes **no** theme, so there is no light-look bar to render: the same values come
/// out under `Theme::light()` and `Theme::dark()`. Bar painters read their colours from here rather than
/// from `state.theme`, which is what makes the bar's pixels identical in both looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarPalette {
    /// The body colour and opacity: `#1C1C1E` at 1.0.
    pub body: ([u8; 3], f32),
    /// The bottom hairline: `rgba(255,255,255,0.08)`.
    pub hairline: ([u8; 3], f32),
    /// The text ink: white. Every glyph and label on the bar takes this — including the open/active
    /// state, which BL10007 already carries with the subtle rounded highlight rather than a colour.
    pub ink: [u8; 3],
    /// The bar's status colours, fixed so the bar cannot follow the look.
    pub danger: [u8; 3],
    pub warn: [u8; 3],
    pub ok: [u8; 3],
    /// Glyph alpha at rest.
    pub icon_alpha: f32,
    /// Glyph alpha on an inactive monitor.
    pub icon_alpha_muted: f32,
    /// BL10015: the pressed tone of a bar button — the bar's white ink at [`PRESS_INK_ALPHA`] over its body, a solid
    /// grey that reads as pressed on the always-black bar. It replaces the white active disk of BL5179, which painted
    /// over the menu button's three lines and, when a press outlived its button, stayed on the bar as a white disc.
    pub press: [u8; 3],
    /// BL10072 (design review 17 Dec): the hover tone of every bar item (logo, app menu, app row, status and tray): the bar's
    /// white ink at [`HOVER_INK_ALPHA`] over its body, `rgba(255,255,255,0.12)` on `#1C1C1E`, never a white or light pill.
    pub hover: [u8; 3],
}

impl Default for BarPalette {
    fn default() -> Self {
        Self::new()
    }
}

impl BarPalette {
    /// The one bar palette. Deliberately argument-less: the bar has no look to follow.
    pub fn new() -> Self {
        Self {
            body: (BAR_BG, BAR_ALPHA),
            hairline: (HAIRLINE, HAIRLINE_ALPHA),
            ink: BAR_INK,
            danger: BAR_DANGER,
            warn: BAR_WARN,
            ok: BAR_OK,
            icon_alpha: BAR_ICON_ALPHA,
            icon_alpha_muted: BAR_ICON_ALPHA_MUTED,
            press: press_tone(),
            hover: hover_tone(),
        }
    }

    /// The glyph alpha for an inactive monitor. BL1308 muted an inactive monitor's glyphs with the theme's
    /// muted token; on an always-black bar there is no muted token to borrow, so the dimming is the row's
    /// own 0.85 floor on the same white ink.
    pub fn icon_alpha_for(&self, inactive: bool) -> f32 {
        if inactive { self.icon_alpha_muted } else { self.icon_alpha }
    }
}

/// BL10015 (topbar/menu-button-white-disc, P1): how much of the bar's ink the pressed tone carries.
/// BL10072: the owner's pressed/open tone is `rgba(255,255,255,0.18)` on the bar (it was 0.16).
pub const PRESS_INK_ALPHA: f32 = 0.18;
/// BL10072: the hover tone's share of the bar's white ink: `rgba(255,255,255,0.12)`.
pub const HOVER_INK_ALPHA: f32 = 0.12;
/// BL10072: the radius of a bar item's hover/pressed tone.
pub const TONE_RADIUS: f32 = 6.0;

/// BL10072: the hover tone, the bar's white ink at [`HOVER_INK_ALPHA`] over its `#1C1C1E` body, solid.
pub fn hover_tone() -> [u8; 3] {
    std::array::from_fn(|i| (BAR_BG[i] as f32 * (1.0 - HOVER_INK_ALPHA) + BAR_INK[i] as f32 * HOVER_INK_ALPHA).round() as u8)
}

/// BL10015: the pressed tone of a bar button: the bar's white ink at [`PRESS_INK_ALPHA`] over its `#1C1C1E` body. One
/// tone for both looks, because the bar itself is one surface in both (BL10023) and takes no theme.
pub fn press_tone() -> [u8; 3] {
    let (body, _) = (BAR_BG, BAR_ALPHA);
    std::array::from_fn(|i| {
        (body[i] as f32 * (1.0 - PRESS_INK_ALPHA) + BAR_INK[i] as f32 * PRESS_INK_ALPHA).round() as u8
    })
}

/// The demo/test switch: `SANKASI_TOPBAR_FORCE_OVERFLOW=1` (exactly "1") forces the app row and the tray to
/// overflow into their chevrons even when everything would fit; anything else (unset, "0", other text) is off.
pub fn parse_force_overflow(value: Option<&str>) -> bool {
    matches!(value, Some("1"))
}

/// The switch as the running bar reads it from its environment.
pub fn force_overflow() -> bool {
    parse_force_overflow(std::env::var("SANKASI_TOPBAR_FORCE_OVERFLOW").ok().as_deref())
}

fn skia(c: [u8; 3], a: f32) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn fill(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: [u8; 3], a: f32, scale: f32) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x * scale, y * scale, w * scale, h * scale) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    let Some(path) = pb.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color(skia(c, a));
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// Paints the one full-width solid bar: the body over the whole surface, then the 1 px hairline along its
/// bottom edge. `alpha` scales the body's opacity for the login intro/outro fade (1 when at rest); the
/// hairline follows the same fade so the bar never keeps a line while it is invisible.
///
/// There is no `dark` parameter: BL10023 retires the light-look bar, so the painter cannot be told to
/// follow the system look even if a caller wanted to.
pub fn paint_solid_bar(pm: &mut Pixmap, pw: f32, ph: f32, scale: f32, alpha: f32) {
    let p = BarPalette::new();
    let (body, body_a) = p.body;
    let a = alpha.clamp(0.0, 1.0);
    fill(pm, 0.0, 0.0, pw, ph, body, body_a * a, scale);
    let (hair, hair_a) = p.hairline;
    fill(pm, 0.0, ph - 1.0, pw, 1.0, hair, hair_a * a, scale);
}

/// How many app icons the demo/test switch keeps in the row: everything past the fourth collapses into the
/// `»` overflow chevron, so a bar with five or more apps shows the chevron and its popover.
pub const FORCE_OVERFLOW_APP_CAP: usize = 4;

/// The app row's overflow trigger is a `»` — the `chevron-right` glyph drawn twice, this far apart from the
/// slot's centre (the centre itself sits [`APP_OVERFLOW_CHEVRON_SHIFT`] px left so the badge has room).
pub const APP_OVERFLOW_CHEVRON_SPACING: f32 = 6.0;
/// The » group shifts this far left of the slot centre (logical px).
pub const APP_OVERFLOW_CHEVRON_SHIFT: f32 = 3.0;
/// The hidden app count badge: a small number (10 px ink) whose baseline box top sits this far below the
/// slot's top edge, right-aligned inside the slot (logical px).
pub const APP_OVERFLOW_BADGE_TOP: f32 = 2.0;
pub const APP_OVERFLOW_BADGE_INK_PX: f32 = 10.0;

#[cfg(test)]
mod bl10023_solid_bar_tests {
    use super::*;

    #[test]
    fn bl10023_the_bar_is_the_owner_s_near_black_in_both_appearances() {
        let p = BarPalette::new();
        assert_eq!(p.body, (BAR_BG, BAR_ALPHA));
        assert_eq!(BAR_BG, [0x1C, 0x1C, 0x1E], "#1C1C1E");
        assert_eq!(BAR_ALPHA, 1.0, "the black bar is fully opaque");
        // the hairline is rgba(255,255,255,0.08)
        assert_eq!(p.hairline, (HAIRLINE, HAIRLINE_ALPHA));
        assert_eq!(HAIRLINE, [255, 255, 255]);
        assert!((HAIRLINE_ALPHA - 0.08).abs() < f32::EPSILON, "0.08, got {HAIRLINE_ALPHA}");
        // white ink
        assert_eq!(p.ink, BAR_INK);
        assert_eq!(BAR_INK, [255, 255, 255], "#FFFFFF");
        // icons at 0.85-1.0
        assert!(BAR_ICON_ALPHA_MUTED >= 0.85 && BAR_ICON_ALPHA <= 1.0,
            "glyph alpha {}..{} sits in the owner's 0.85-1.0 band", BAR_ICON_ALPHA_MUTED, BAR_ICON_ALPHA);
    }

    /// The palette takes no theme, so there is nothing for a look to change: the same palette comes out
    /// under either look. (The pixel-level version of this — the whole bar rendered under a Light and a
    /// Dark theme — is `bl10023_tests` in the bin target, where the real draw path is reachable.)
    #[test]
    fn bl10023_the_palette_has_no_look_to_follow() {
        let a = BarPalette::new();
        let b = BarPalette::new();
        assert_eq!(a, b, "the palette is a constant, not a function of the look");
        assert_eq!(a.icon_alpha_for(false), 1.0);
        assert_eq!(a.icon_alpha_for(true), 0.85, "an inactive monitor dims to the row's floor");
        assert_eq!(a.icon_alpha_for(true), 0.85);
    }

    #[test]
    fn bl10007_only_the_exact_switch_forces_overflow() {
        assert!(parse_force_overflow(Some("1")));
        assert!(!parse_force_overflow(None));
        assert!(!parse_force_overflow(Some("0")));
        assert!(!parse_force_overflow(Some("true")));
        assert!(!parse_force_overflow(Some("1 ")));
        assert!(!parse_force_overflow(Some("")));
    }

    #[test]
    fn bl10023_the_black_bar_covers_the_whole_surface_edge_to_edge() {
        // the old islands left 8 px of clear wallpaper at the screen edges and a gap in the middle
        let (pw, ph, scale) = (640.0_f32, 28.0_f32, 1.0);
        let mut pm = Pixmap::new(640, 28).unwrap();
        pm.fill(Color::TRANSPARENT);
        paint_solid_bar(&mut pm, pw, ph, scale, 1.0);
        for x in [0u32, 8, 320, 632, 639] {
            let p = pm.pixel(x, 4).unwrap();
            assert_eq!(p.alpha(), 255, "x={x}: the bar is fully opaque");
            assert!(p.red() <= 40 && p.green() <= 40 && p.blue() <= 40, "x={x}: near-black body, got {:?}{:?}{:?}", p.red(), p.green(), p.blue());
        }
        // the bottom row is the hairline: lighter than the body above it
        let body = pm.pixel(320, 20).unwrap();
        let edge = pm.pixel(320, 27).unwrap();
        assert!(edge.red() > body.red(), "the 1 px hairline sits at the bottom");
    }

    /// The row's headline test at the painter level: the bar painted for the Light look and the bar
    /// painted for the Dark look are the same bytes. There is no look argument to differ on, so this
    /// asserts the painter's output is a function of its geometry alone.
    #[test]
    fn bl10023_the_painted_bar_does_not_depend_on_the_look() {
        let (w, h) = (320u32, 28u32);
        let mut a = Pixmap::new(w, h).unwrap();
        let mut b = Pixmap::new(w, h).unwrap();
        a.fill(Color::TRANSPARENT);
        b.fill(Color::TRANSPARENT);
        paint_solid_bar(&mut a, w as f32, h as f32, 1.0, 1.0);
        paint_solid_bar(&mut b, w as f32, h as f32, 1.0, 1.0);
        assert_eq!(a.data(), b.data(), "the bar's pixels are identical");
    }

    #[test]
    fn bl10023_the_intro_fade_fades_the_whole_bar_together() {
        let mut pm = Pixmap::new(64, 28).unwrap();
        pm.fill(Color::TRANSPARENT);
        paint_solid_bar(&mut pm, 64.0, 28.0, 1.0, 0.5);
        // half opacity: 1.0 * 0.5 * 255 = 128 (the body is fully opaque at rest)
        let p = pm.pixel(32, 4).unwrap();
        assert!((123..=133).contains(&p.alpha()), "alpha {} ≈ 1.0*0.5*255", p.alpha());
    }

    #[test]
    fn bl10023_the_scaled_bar_is_the_same_bar_at_a_different_scale() {
        let mut pm = Pixmap::new(640, 56).unwrap();
        pm.fill(Color::TRANSPARENT);
        paint_solid_bar(&mut pm, 640.0, 28.0, 2.0, 1.0);
        let p = pm.pixel(320, 8).unwrap();
        assert_eq!(p.alpha(), 255, "scale 2 keeps the opaque body");
        // the hairline is 1 logical px = 2 device px at scale 2: the bottom two rows
        assert!(pm.pixel(320, 54).unwrap().red() > p.red(), "both hairline rows carry the line");
        assert!(pm.pixel(320, 55).unwrap().red() > p.red());
        assert_eq!(pm.pixel(320, 52).unwrap().red(), p.red(), "the body above is untouched");
    }
}
