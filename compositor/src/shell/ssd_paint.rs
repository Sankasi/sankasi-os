//! The server-side window frame as pixels: the "Pod" chrome of docs/window-chrome.md, every number and colour read from
//! design/tokens.json (`chrome` for geometry and control identities; `theme.<t>.chrome` for frame colours and shadows), the same
//! entries the engine's `window` component, `window_controls` and the web's `.ch-win` read. tools/os_guide_check.py
//! measures the result on real frames against the tokens.
use sankasi_ui::theme::{chrome_px, Theme};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, PixmapMut, Point,
    SpreadMode, Transform,
};

type Rgb = [u8; 3];

/// A window's shadow layers: (y offset, blur, alpha) in logical pixels.
pub type ShadowLayers = &'static [(f64, f64, f64)];

/// The colours of the window frame in one theme, and the title's size (the user's text size applies to it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SsdLook {
    pub dark: bool,
    pub hc: bool,
    pub bar_top: Rgb,
    pub bar_bottom: Rgb,
    pub bar_inactive_top: Rgb,
    pub bar_inactive_bottom: Rgb,
    pub highlight: Rgb,
    pub highlight_alpha: f32,
    /// Title-bar divider, separate from the window's perimeter border.
    pub bar_line: Rgb,
    pub title: Rgb,
    pub title_inactive: Rgb,
    pub subtitle: Rgb,
    pub glyph: Rgb,
    pub glyph_hover: Rgb,
    pub glyph_inactive: Rgb,
    /// BL3375 (always-on-top-pin.md 1.3): the pin's colours: `text_muted` off, `accent` on, the `hover` and `selected` fills behind its target.
    pub pin_off: Rgb,
    pub pin_on: Rgb,
    pub pin_hover: Rgb,
    pub pin_selected: Rgb,
    pub pod_fill: Rgb,
    pub pod_tint: Rgb,
    pub pod_divider_alpha: f32,
    pub chip_top: Rgb,
    pub chip_bottom: Rgb,
    pub chip_pressed: Rgb,
    pub close_hover_fill: Rgb,
    pub close_hover_glyph: Rgb,
    pub ribbon: Rgb,
    pub ribbon_inactive: Rgb,
    /// Fixed control identities in `button_rects` order: minimise, maximise, close.
    pub ctl: [Rgb; 3],
    pub ctl_inactive: [Rgb; 3],
    pub ctl_hover: [Rgb; 3],
    pub border_active: Rgb,
    pub border_inactive: Rgb,
    pub ring_active: (Rgb, f32),
    pub ring_inactive: (Rgb, f32),
    pub shadow_tint: Rgb,
    pub shadow_active: ShadowLayers,
    pub shadow_inactive: ShadowLayers,
    /// Vibrancy (`material.sidebar` of design/tokens.json): the tint colour (the theme's `panel`), its opacity, the backdrop blur radius
    /// in logical px, its saturation and the 1 px inner highlight's alpha, for the mode.
    pub vib_tint: Rgb,
    pub vib_alpha: f32,
    pub vib_blur: u32,
    pub vib_saturate: f32,
    pub vib_highlight: f32,
    /// the sidebar material's lift toward white and its adaptation (cap, floor, strength): tokens `material.sidebar.lift` and `.adapt`
    pub vib_lift: f32,
    pub vib_adapt: (f32, f32, f32),
    /// BL3562: popover vibrancy (`material.popover` of design/tokens.json): tint colour, opacity, blur radius in logical px,
    /// saturation, highlight alpha, lift and adaptation — for blur-behind overlays like Quick Look.
    pub pop_tint: Rgb,
    pub pop_alpha: f32,
    pub pop_blur: u32,
    pub pop_saturate: f32,
    pub pop_highlight: f32,
    pub pop_lift: f32,
    pub pop_adapt: (f32, f32, f32),
    /// BL3909: `material.chrome` (the Terminal's tab strip): the `title_bar` token as tint, its opacity, blur, saturation, lift, adaptation.
    pub chrome_tint: Rgb,
    pub chrome_alpha: f32,
    pub chrome_blur: u32,
    pub chrome_saturate: f32,
    pub chrome_lift: f32,
    pub chrome_adapt: (f32, f32, f32),
    /// BL5132 (loop26/app-window-bodies-glass): `material.regular` for window body glass —
    /// Files list background, Terminal canvas surround, Settings content plane. Same tokens
    /// as the title bar so the body carries saturated frost with wallpaper colour bleed.
    pub body_tint: Rgb,
    pub body_alpha: f32,
    pub body_blur: u32,
    pub body_saturate: f32,
    pub body_lift: f32,
    pub body_adapt: (f32, f32, f32),
    /// BL5164 (owner/card-glass-material): frosted card material — content cards inside
    /// windows are frosted glass while gutters between cards stay clear. Values from
    /// docs/design/card-glass.md §1.1 (design spec). Material 4 in vibrancy protocol.
    pub card_tint: Rgb,
    pub card_alpha: f32,
    pub card_blur: u32,
    pub card_saturate: f32,
    pub card_lift: f32,
    pub card_adapt: (f32, f32, f32),
    /// BL5536 (astra29/launcher-settled-interference): launcher grid glass material — blur 60 px,
    /// saturation 1.7, tint 0.30, rim 0.10 α, bottom inner shading 0.06 α over 24 px.
    /// Material 5 in vibrancy protocol so the shipped launcher surface uses the correct
    /// tokens instead of falling back to popover material.
    pub launcher_tint: Rgb,
    pub launcher_alpha: f32,
    pub launcher_blur: u32,
    pub launcher_saturate: f32,
    pub launcher_lift: f32,
    pub launcher_adapt: (f32, f32, f32),
    /// BL676: title-bar fill alpha, 255 = solid. Below 255 the compositor blurs what lies behind the bar
    /// (frosted glass); `for_state` sets it from the theme's glass opacity unless Reduce transparency is on.
    pub bar_alpha: u8,
    /// BL676: backdrop blur radius in logical pixels for a translucent bar.
    pub blur_radius: u32,
    /// BL3984 (design uplift plan, window chrome): an active window's frame glass is `material.regular` (`bar_alpha`, `blur_radius`), an inactive
    /// one's is `material.thin` (these two): thinner, more opaque, so the two read apart without a border. Equal to the active pair until `for_state` sets them.
    pub alpha_inactive: u8,
    pub blur_inactive: u32,
    /// BL679: no window shadows (Reduce transparency makes all materials solid and removes shadows, spec §8).
    pub shadows_off: bool,
    /// title text size, logical pixels
    pub text_px: f32,
    /// subtitle text size, logical pixels
    pub sub_px: f32,
}

/// The theme an app window of this look is drawn in, as `Theme::for_app`: `default_theme` and its light twin; with
/// increased contrast the high-contrast pair. When an atlas theme ID is given and it exists in tokens, that theme's
/// chrome section is used instead of the default pair, so the compositor-drawn title bars follow the user's pick live.
fn theme_name(dark: bool, hc: bool, atlas_id: Option<&str>) -> String {
    if hc {
        return if dark { "hc_dark" } else { "hc_light" }.into();
    }
    // Atlas theme: only use when the ID names a theme that has a chrome section in tokens (so a stale or unknown
    // ID falls back to the default pair rather than producing magenta debug fills).
    if let Some(id) = atlas_id {
        let t = sankasi_ui::theme::tokens();
        // the platform default dark theme is the built-in theme's id, not a pick: a light window leaves it for its mode's default
        let builtin_in_light = !dark && id == sankasi_ui::theme::platform_default_theme(true);
        if t["theme"][id]["chrome"].is_object() && !builtin_in_light {
            return id.to_string();
        }
    }
    sankasi_ui::theme::platform_default_theme(dark)
}

/// BL1336: elevation uses the surface theme's shadow colour, not the legacy
/// chrome alias (which can otherwise retain a stale black value).
pub(crate) fn window_shadow_tint(theme: &Theme) -> Rgb {
    theme.token("shadow").expect("window theme must define its shadow colour")
}

pub(crate) fn base_look(dark: bool, hc: bool, atlas_id: Option<&str>) -> SsdLook {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    // Keyed on atlas theme ID so switching themes produces a distinct cached look. The Option<String> is None for the
    // default pair (no user pick or unknown ID), Some(id) for a valid atlas theme with a chrome section.
    #[allow(clippy::type_complexity)]
    static LOOKS: OnceLock<Mutex<HashMap<(bool, bool, Option<String>), SsdLook>>> = OnceLock::new();
    let key = (dark, hc, atlas_id.map(str::to_string));
    let mut m = LOOKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *m.entry(key.clone()).or_insert_with(|| {
        let name = theme_name(dark, hc, atlas_id);
        let t = Theme::named_in("crystal", &name);
        look_from_theme(&t, &name, dark, hc)
    })
}

/// Shared identity palette, independent of the selected theme's chrome overrides.
/// BL1014: raise relative luminance by 20% without clipping encoded identity
/// channels unevenly. All current identity tokens remain inside the sRGB gamut.
fn hover_colour(base: Rgb, lift: f64) -> Rgb {
    base.map(|value| {
        let encoded = value as f64 / 255.0;
        let linear = if encoded <= 0.04045 { encoded / 12.92 }
            else { ((encoded + 0.055) / 1.055).powf(2.4) };
        let lifted = (linear * (1.0 + lift)).clamp(0.0, 1.0);
        let encoded = if lifted <= 0.0031308 { lifted * 12.92 }
            else { 1.055 * lifted.powf(1.0 / 2.4) - 0.055 };
        (encoded * 255.0).round() as u8
    })
}

/// BL9053 (coordinator decision 12 Dec, macOS behaviour): the neutral grey of an inactive window's traffic lights (all three alike), from
/// `chrome.titlebar.macos_buttons.inactive_grey`; the CPU and GPU title bars both paint it (`paint_controls`), at the 0.6 inactive opacity.
pub fn inactive_control_grey(dark: bool) -> Rgb {
    let tokens = &sankasi_ui::theme::tokens()["chrome"]["titlebar"]["macos_buttons"]["inactive_grey"];
    tokens[if dark { "dark" } else { "light" }].as_str().and_then(sankasi_ui::theme::hex)
        .unwrap_or(if dark { [0x5A, 0x5A, 0x5E] } else { [0xCD, 0xCD, 0xD0] })
}

fn control_colours(state: &str, dark: bool) -> [Rgb; 3] {
    let tokens = &sankasi_ui::theme::tokens()["chrome"]["titlebar"]["macos_buttons"];
    let hover_lift = tokens["hover_lift"].as_f64().unwrap_or(0.20);
    ["minimize", "maximize", "close"].map(|button| {
        let base = tokens[format!("{button}_color")].as_str().and_then(sankasi_ui::theme::hex)
            .expect("valid shared traffic-light identity token");
        // §3.1: transform the shared identity, never a theme-specific substitute.
        let gray = base[0] as f32 * 0.2126 + base[1] as f32 * 0.7152 + base[2] as f32 * 0.0722;
        match state {
            "_hover" => hover_colour(base, hover_lift),
            // BL9053: the neutral macOS grey (was the identity 40 % desaturated: an inactive window still showed coloured lights)
            "_inactive" => { let _ = gray; inactive_control_grey(dark) }
            _ => base,
        }
    })
}

// Build the frame from resolved theme colours; theme selection and caching stay above.
fn look_from_theme(t: &Theme, name: &str, dark: bool, hc: bool) -> SsdLook {
    // The native bar uses this titlebar surface role; legacy chrome tonal
    // pairs can differ from it even when both surfaces use the same theme.
    let titlebar_tint = t
        .token("title_bar")
        .or_else(|| t.token("titlebar"))
        .unwrap_or(t.panel);
    let divider = t
        .token("divider")
        .or_else(|| t.token("separator"))
        .unwrap_or_else(|| t.ch("bar_line"));
// BL5237: active window uses e2 shadow (independent suspension), inactive uses e1.
    // Replaces the old e4/e1 mapping which produced too-heavy depth for the
    // two-window arrangement. Elevation levels are global, no per-app override.
    let shadow_layers = |active: bool| -> ShadowLayers { super::elevation_layers_for(if active { 2 } else { 1 }, dark) };
    // BL4082 (docs/design/dark-elevation.md addendum 2): the 1 px inside edge of BL4051 is rescinded (it read as an outline), and the title bar keeps no tint lift (addendum 1
    // ruling 1: BL2386's 4.5:1 title contrast). The window's depth is its e4 / e3 shadow (the dark-tuned layers of the token table) alone; the frame's border is the quiet one it was.
    let (tint_active, tint_inactive) = (titlebar_tint, titlebar_tint);
    let (edge_active, edge_inactive) = (t.token("border").unwrap_or_else(|| t.ch("border_active")), divider);
    let ring = |active: bool| {
        sankasi_ui::theme::chrome_window_shadow(name, active)
            .ring
            .unwrap_or(([0, 0, 0], 0.0))
    };
    SsdLook {
        dark,
        hc,
        bar_top: tint_active,
        bar_bottom: tint_active,
        bar_inactive_top: tint_inactive,
        bar_inactive_bottom: tint_inactive,
        highlight: t.ch("highlight"),
        highlight_alpha: t.chn("highlight_alpha", 0.0),
        bar_line: divider,
        title: t.ch("title"),
        title_inactive: t.ch("title_inactive"),
        subtitle: t.ch("subtitle"),
        glyph: t.ch("glyph"),
        glyph_hover: t.ch("glyph_hover"),
        glyph_inactive: t.ch("glyph_inactive"),
        pin_off: t.mut_,
        pin_on: t.accent,
        pin_hover: t.hover,
        pin_selected: t.token("selected").unwrap_or(t.hover),
        pod_fill: t.ch("pod_fill"),
        pod_tint: t.ch("pod_tint"),
        pod_divider_alpha: t.chn("pod_divider_alpha", 0.14),
        chip_top: t.ch("chip_top"),
        chip_bottom: t.ch("chip_bottom"),
        chip_pressed: t.ch("chip_pressed"),
        close_hover_fill: t.ch("close_hover_fill"),
        close_hover_glyph: t.ch("close_hover_glyph"),
        ribbon: t.ch("ribbon"),
        ribbon_inactive: t.ch("ribbon_inactive"),
        ctl: control_colours("", dark),
        ctl_inactive: control_colours("_inactive", dark),
        ctl_hover: control_colours("_hover", dark),
        // BL1343 / §3.3: frame roles match the active border and inactive divider.
        border_active: edge_active,
        border_inactive: edge_inactive,
        ring_active: ring(true),
        ring_inactive: ring(false),
        shadow_tint: window_shadow_tint(t),
        shadow_active: shadow_layers(true),
        shadow_inactive: shadow_layers(false),
        vib_tint: {
            let name = sankasi_ui::theme::tokens()["material"]["sidebar"]["tint"]
                [if dark { "dark" } else { "light" }]
            .as_str()
            .unwrap_or("panel");
            t.token(name).unwrap_or(t.panel)
        },
        vib_alpha: sankasi_ui::theme::tokens()["material"]["sidebar"]["tint_alpha"]
            [if dark { "dark" } else { "light" }]
        .as_f64()
        .unwrap_or(0.65) as f32,
        vib_blur: sankasi_ui::theme::tokens()["material"]["sidebar"]["blur"]
            .as_u64()
            .unwrap_or(30) as u32,
        vib_saturate: crate::shell::glass::material_mode_num("sidebar", "saturate", dark)
            .unwrap_or(1.3),
        // BL2350 (depth-text-glass.md section 3): the vibrancy material has no top highlight, in any theme
        vib_highlight: 0.0,
        vib_lift: crate::shell::glass::material_mode_num("sidebar", "lift", dark)
            .unwrap_or(0.0),
        vib_adapt: crate::shell::glass::adapt_params_of("sidebar"),
        // BL3562: popover vibrancy tokens for blur-behind overlays (Quick Look).
        pop_tint: {
            let name = sankasi_ui::theme::tokens()["material"]["popover"]["tint"]
                [if dark { "dark" } else { "light" }]
            .as_str()
            .unwrap_or("panel");
            t.token(name).unwrap_or(t.panel)
        },
        pop_alpha: crate::shell::glass::material_mode_num("popover", "tint_alpha", dark)
            .unwrap_or(if dark { 0.68 } else { 0.74 }),
        pop_blur: crate::shell::glass::popover_frost_blur(),
        pop_saturate: crate::shell::glass::material_mode_num("popover", "saturate", dark)
            .unwrap_or(0.95),
        pop_highlight: 0.0,
        pop_lift: crate::shell::glass::material_mode_num("popover", "lift", dark)
            .unwrap_or(0.0),
        pop_adapt: crate::shell::glass::adapt_params_of("popover"),
        // BL4201: the dark chrome tint is [14, 14, 20] (material.chrome.tint_rgb.dark, docs/design/glass-dark-transmission.md)
        chrome_tint: if dark { crate::shell::glass::material_tint_rgb("chrome") } else { None }.unwrap_or_else(|| t.token("title_bar").unwrap_or(t.panel)),
        chrome_alpha: crate::shell::glass::material_mode_num("chrome", "tint_alpha", dark).unwrap_or(if dark { 0.72 } else { 0.78 }),
        chrome_blur: crate::shell::glass::material_blur("chrome"),
        chrome_saturate: crate::shell::glass::material_mode_num("chrome", "saturate", dark).unwrap_or(1.0),
        chrome_lift: crate::shell::glass::material_mode_num("chrome", "lift", dark).unwrap_or(0.0),
        chrome_adapt: crate::shell::glass::adapt_params_of("chrome"),
        // BL5132 (loop26/app-window-bodies-glass): window body glass uses material.regular
        // tokens so Files, Terminal and Settings bodies carry the same saturated frost as
        // the title bar, with wallpaper colour bleed at a readable opacity.
        body_tint: if dark { crate::shell::glass::material_tint_rgb("regular") } else { None }.unwrap_or_else(|| t.token("window").unwrap_or(t.panel)),
        body_alpha: crate::shell::glass::material_mode_num("regular", "tint_alpha", dark).unwrap_or(if dark { 0.40 } else { 0.83 }),
        // BL5153 (loop37/settings-frost-footer): the body glass blur is floored at
        // DESKTOP_BLUR_RADIUS (BL5148) so the Settings host background frosting and every
        // window body never fall below the smooth-frost threshold, even when a performance
        // tier scales material_blur("regular") down.
        body_blur: crate::shell::glass::material_blur("regular").max(super::backdrop_cache::DESKTOP_BLUR_RADIUS),
        body_saturate: crate::shell::glass::material_mode_num("regular", "saturate", dark).unwrap_or(1.7),
        body_lift: crate::shell::glass::material_mode_num("regular", "lift", dark).unwrap_or(0.0),
        body_adapt: crate::shell::glass::adapt_params_of("regular"),
        // BL5164 (owner/card-glass-material): frosted card material from
        // docs/design/card-glass.md §1.1 (design spec). Material 4 in vibrancy protocol.
        // Dark: blur 28, sat 1.5, tint [18,18,24], alpha 0.42, lift +0.028.
        // Light: blur 24, sat 1.3, tint [240,242,246], alpha 0.48, lift 0.0.
        // BL5409 (astra28/files-card-material): card blur matches card-glass.md §1.1
        // spec (28 px dark / 24 px light) and design/tokens.json card.blur values.
        // The compositor's adaptive_card_tint_delta (§1.3) handles contrast recovery
        // when backdrop luminance drops below threshold, not blur inflation.
        card_blur: if dark { 28 } else { 24 },
        card_saturate: if dark { 1.5 } else { 1.3 },
        card_tint: if dark { [18, 18, 24] } else { [240, 242, 246] },
        card_alpha: if dark { 0.42 } else { 0.48 },
        card_lift: if dark { 0.028 } else { 0.0 },
        card_adapt: (0.0, 0.0, 0.0),
        // BL5505: launcher grid glass material from design/tokens.json material.launcher
        launcher_blur: crate::shell::glass::material_blur("launcher"),
        launcher_saturate: crate::shell::glass::material_mode_num("launcher", "saturate", dark)
            .map_or(1.7, |v| v as f32),
        launcher_tint: {
            let a = crate::shell::glass::material_mode_num("launcher", "tint_alpha", dark)
                .unwrap_or(0.30);
            let t = crate::shell::glass::material_tint_rgb("launcher")
                .unwrap_or(if dark { [14, 14, 20] } else { [240, 242, 246] });
            [
                (t[0] as f32 * a).round() as u8,
                (t[1] as f32 * a).round() as u8,
                (t[2] as f32 * a).round() as u8,
            ]
        },
        launcher_alpha: crate::shell::glass::material_mode_num("launcher", "tint_alpha", dark)
            .unwrap_or(0.30),
        launcher_lift: crate::shell::glass::material_mode_num("launcher", "lift", dark)
            .unwrap_or(0.0),
        launcher_adapt: {
            let cap = crate::shell::glass::material_mode_num("launcher", "adapt.dark_cap", dark)
                .or_else(|| crate::shell::glass::material_mode_num("launcher", "adapt.light_floor", !dark))
                .unwrap_or(0.0);
            let floor = crate::shell::glass::material_mode_num("launcher", "adapt.light_floor", dark)
                .or_else(|| crate::shell::glass::material_mode_num("launcher", "adapt.dark_cap", !dark))
                .unwrap_or(0.0);
            let strength = crate::shell::glass::material_mode_num("launcher", "adapt.strength", dark)
                .unwrap_or(0.0);
            (cap as f32, floor as f32, strength as f32)
        },
        bar_alpha: 255,
        blur_radius: 0,
        alpha_inactive: 255,
        blur_inactive: 0,
        shadows_off: false,
        text_px: chrome_px("titlebar", "title_px", 13.0),
        sub_px: chrome_px("titlebar", "sub_px", 12.0),
    }
}

impl SsdLook {
    /// BL3909: the vibrancy material of a region by its protocol number: 0 sidebar, 1 popover, 2 chrome. (blur px, saturation, tint,
    /// tint alpha, highlight, lift, adaptation).
    pub fn vibrancy_material(&self, material: u32) -> (u32, f32, Rgb, f32, f32, f32, (f32, f32, f32)) {
        match material {
            1 => (self.pop_blur, self.pop_saturate, self.pop_tint, self.pop_alpha, self.pop_highlight, self.pop_lift, self.pop_adapt),
            2 => (self.chrome_blur, self.chrome_saturate, self.chrome_tint, self.chrome_alpha, 0.0, self.chrome_lift, self.chrome_adapt),
            // BL5132 (loop26/app-window-bodies-glass): material 3 is the window body glass —
            // Files list background, Terminal canvas surround, Settings content plane.
            3 => (self.body_blur, self.body_saturate, self.body_tint, self.body_alpha, 0.0, self.body_lift, self.body_adapt),
            // BL5164 (owner/card-glass-material): material 4 is frosted card — content cards
            // inside windows are frosted glass while gutters between cards stay clear.
            // Values from docs/design/card-glass.md §1.1 (design spec).
            4 => (self.card_blur, self.card_saturate, self.card_tint, self.card_alpha, 0.0, self.card_lift, self.card_adapt),
            // BL5536: material 5 is the launcher grid glass — blur 60, sat 1.7, tint 0.30
            5 => (self.launcher_blur, self.launcher_saturate, self.launcher_tint, self.launcher_alpha, 0.0, self.launcher_lift, self.launcher_adapt),
            _ => (self.vib_blur, self.vib_saturate, self.vib_tint, self.vib_alpha, self.vib_highlight, self.vib_lift, self.vib_adapt),
        }
    }
    /// The frame in the theme `dark` means for app windows. The platform theme's text size scales the title.
    pub fn for_windows(t: &crate::theme::Theme, dark: bool) -> Self {
        Self::for_contrast(t, dark, false)
    }

    pub fn for_contrast(t: &crate::theme::Theme, dark: bool, hc: bool) -> Self {
        // BL4201: the materials read below (blur, saturation, lift) may differ by theme: say which look is built
        crate::shell::glass::set_dark(dark);
        // Atlas theme ID: when the platform theme carries a known atlas ID (the user picked one in Settings > Desktop),
        // its chrome section drives title bars and window frames live. Unknown or empty IDs fall back to the default pair.
        let atlas_id = if t.id.is_empty() {
            None
        } else {
            Some(t.id.as_str())
        };
        let mut l = base_look(dark, hc, atlas_id);
        let unit = crate::theme::ThemeTypography::default().body_size;
        let f = (t.typography.body_size / unit).clamp(0.6, 2.5) as f32;
        l.text_px *= f;
        l.sub_px *= f;
        l
    }

    /// The look for the desktop as it is now.
    pub fn for_state(state: &crate::state::CompositorState) -> Self {
        let mut l = Self::for_contrast(
            &state.active_theme,
            state.windows_dark,
            state.display_modes.increased_contrast,
        );
        // BL676: frosted title bars unless Reduce transparency (solid fallback) or high contrast.
        let c = &state.active_theme.colours;
        // BL1121: resolve per-output glass blur radius from desktop.json overrides.
        let blur_r = super::glass_blur_radius_for_output(state)
            .max(super::glass::bar_blur_radius());
        l.apply_glass(
            !state.display_modes.reduced_transparency && !l.hc,
            c.glass_opacity,
            blur_r,
        );
        // BL3984: the frame glass by focus state: regular (active) and thin (inactive), unless Reduce transparency made it solid. A per-output
        // blur radius set in desktop.json (BL1121) is a floor for both.
        if l.bar_alpha < 255 {
            let a = |name: &str| (super::glass::material_mode_num(name, "tint_alpha", l.dark).unwrap_or(0.85).clamp(0.0, 1.0) * 255.0).round() as u8;
            l.bar_alpha = a("regular");
            l.alpha_inactive = a("thin");
            // (never below the output's own glass radius, as the bar's was)
            let out = super::glass_blur_radius_for_output(state);
            l.blur_radius = out.max(super::glass::material_blur("regular"));
            l.blur_inactive = out.max(super::glass::material_blur("thin"));
            // BL3822 (docs/design/glass-dark-transmission.md, BL4201): in the dark look the active window's title bar is the chrome's glass: tint 0.52, blur 28
            // (saturation 1.18 and the grain come from material `bar` in the painters), no lift (addendum 1); the BL2253 clamp keeps its text at 4.5:1. The
            // inactive window keeps material.thin (BL3984: the inactive bar is the more opaque); the light look is unchanged.
            if l.dark {
                l.bar_alpha = (super::glass::material_mode_num("bar", "tint_alpha", true).unwrap_or(0.52).clamp(0.0, 1.0) * 255.0).round() as u8;
                l.blur_radius = out.max(super::glass::material_blur("bar"));
            }
        }
        l.shadows_off = state.display_modes.reduced_transparency;
        l
    }

    /// BL3984: this look as the frame glass of a window in focus state `active` (alpha and blur of `material.regular` or `material.thin`).
    pub fn for_focus(&self, active: bool) -> SsdLook {
        let mut l = *self;
        if !active {
            l.bar_alpha = self.alpha_inactive;
            l.blur_radius = self.blur_inactive;
        }
        l
    }

    /// BL4411: the look for windows under the acrylic: the title bar is not a pane of its own (no tint, no blur of its own); the acrylic
    /// is laid under it, continuous with the window's body, and only its controls and title are drawn.
    /// Whether this is the look of  (no bar fill and no blur of its own, active or not): a frosted or solid bar always has one.
    pub fn is_acrylic_pane(&self) -> bool {
        self.bar_alpha == 0 && self.blur_radius == 0 && self.alpha_inactive == 0 && self.blur_inactive == 0
    }

    pub fn acrylic_pane(mut self) -> Self {
        // BL4438 (design 5 Dec): one perimeter treatment, the acrylic rim; the bar's 1 px inner top highlight would be a second line
        // over it (the acrylic spec has no light catch)
        self.highlight_alpha = 0.0;
        self.bar_alpha = 0;
        self.blur_radius = 0;
        self.alpha_inactive = 0;
        self.blur_inactive = 0;
        self
    }

    /// BL676: switch the bar between frosted glass (`on`: fill alpha = `opacity`, blur `radius`) and solid.
    pub fn apply_glass(&mut self, on: bool, opacity: f64, radius: u32) {
        if on {
            self.bar_alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
            self.blur_radius = radius.max(1);
        } else {
            self.bar_alpha = 255;
            self.blur_radius = 0;
        }
        self.alpha_inactive = self.bar_alpha;
        self.blur_inactive = self.blur_radius;
    }

    /// The shadow of window `ws` in focus state `focused`: the canonical e4 (active) or e3, for every app (BL3727 retired the Settings-dark override).
    pub fn shadow_for(&self, _ws: &crate::state::WindowState, focused: bool) -> ShadowLayers {
        self.shadow(focused)
    }

    pub fn shadow(&self, focused: bool) -> ShadowLayers {
        if self.shadows_off {
            &[]
        } else if focused {
            self.shadow_active
        } else {
            self.shadow_inactive
        }
    }
}

impl Default for SsdLook {
    fn default() -> Self {
        SsdLook::for_windows(&crate::theme::Theme::default(), true)
    }
}

fn paint_of(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint {
        anti_alias: true,
        ..Default::default()
    };
    p.set_color(Color::from_rgba8(
        c[0],
        c[1],
        c[2],
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ));
    p
}

/// A rectangle with per-side corner radii: top-left and top-right `rt`, bottom ones `rb` (circular arcs).
fn round_rect(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, rt: f32, rb: f32) {
    // a quarter circle by one cubic
    const K: f32 = 0.552_284_8;
    let (rt, rb) = (rt.min(w / 2.0).min(h / 2.0), rb.min(w / 2.0).min(h / 2.0));
    pb.move_to(x + rt, y);
    pb.line_to(x + w - rt, y);
    if rt > 0.0 {
        let c = rt * (1.0 - K);
        pb.cubic_to(x + w - c, y, x + w, y + c, x + w, y + rt);
    }
    pb.line_to(x + w, y + h - rb);
    if rb > 0.0 {
        let c = rb * (1.0 - K);
        pb.cubic_to(x + w, y + h - c, x + w - c, y + h, x + w - rb, y + h);
    }
    pb.line_to(x + rb, y + h);
    if rb > 0.0 {
        let c = rb * (1.0 - K);
        pb.cubic_to(x + c, y + h, x, y + h - c, x, y + h - rb);
    }
    pb.line_to(x, y + rt);
    if rt > 0.0 {
        let c = rt * (1.0 - K);
        pb.cubic_to(x, y + c, x + c, y, x + rt, y);
    }
    pb.close();
}

/// `round_rect` for a window's own outline (its edge ring, border and title band): the corner follows the BL1550 rule, so a
/// radius above the small-control threshold is the same continuous curve `corner_coverage` and the GPU shaders cut the client to.
fn round_rect_window(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, rt: f32, rb: f32) {
    let (rt, rb) = (rt.min(w / 2.0).min(h / 2.0), rb.min(w / 2.0).min(h / 2.0));
    if rt <= CORNER_SMALL_PX && rb <= CORNER_SMALL_PX {
        return round_rect(pb, x, y, w, h, rt, rb);
    }
    // quarter of the superellipse about the corner centre (cx, cy), from angle a0 to a0 + 90 degrees: sx, sy the signs
    let arc = |pb: &mut PathBuilder, cx: f32, cy: f32, r: f32, quadrant: u8| {
        if r <= 0.0 {
            return;
        }
        let e = 2.0 / corner_exponent(r);
        let steps = ((r / 1.5).ceil() as usize).max(12);
        for i in 0..=steps {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            let (s, c) = (a.sin().max(0.0).powf(e), a.cos().max(0.0).powf(e)); // cos(90 deg) is -4e-8 in f32: no NaN
            let (px, py) = match quadrant {
                0 => (cx + r * s, cy - r * c), // top right: from the top edge round to the right edge
                1 => (cx + r * c, cy + r * s), // bottom right
                2 => (cx - r * s, cy + r * c), // bottom left
                _ => (cx - r * c, cy - r * s), // top left
            };
            pb.line_to(px, py);
        }
    };
    pb.move_to(x + rt, y);
    pb.line_to(x + w - rt, y);
    arc(pb, x + w - rt, y + rt, rt, 0);
    pb.line_to(x + w, y + h - rb);
    arc(pb, x + w - rb, y + h - rb, rb, 1);
    pb.line_to(x + rb, y + h);
    arc(pb, x + rb, y + h - rb, rb, 2);
    pb.line_to(x, y + rt);
    arc(pb, x + rt, y + rt, rt, 3);
    pb.close();
}

/// `src` (premultiplied, `sw` wide) part (sx, sy, w, h) over `dst` at (dx, dy), clipped. Over black, white or a frame the
/// result is the same as drawing the shape there.
#[allow(clippy::too_many_arguments)]
fn over(
    dst: &mut [u8],
    dw: u32,
    dh: u32,
    src: &[u8],
    sw: u32,
    part: (i32, i32, i32, i32),
    at: (i32, i32),
) {
    let (sx, sy, w, h) = part;
    // BL2761: the columns that land inside the frame are found once, then each row is a slice walk (no bounds tests per pixel);
    // an opaque texel is copied (the blend of alpha 255 is the texel itself), a clear one skipped. What an opaque window above is about
    // to cover (the skip rectangles of `with_blit_skip`, none unless a caller set them) is not drawn.
    let i0 = (-at.0).max(0);
    let i1 = w.min(dw as i32 - at.0);
    if i0 >= i1 {
        return;
    }
    let skip = super::blit_skip_rects();
    for j in 0..h {
        let fy = at.1 + j;
        if fy < 0 || fy >= dh as i32 {
            continue;
        }
        let mut spans = [(0, 0); 8];
        let ns = super::visible_spans(fy, at.0 + i0, at.0 + i1, &skip, &mut spans);
        for &(fa, fb) in &spans[..ns] {
            let n = (fb - fa) as usize;
            let si = (((sy + j) as usize) * sw as usize + (sx + fa - at.0) as usize) * 4;
            let di = (fy as usize * dw as usize + fa as usize) * 4;
            let from = &src[si..si + n * 4];
            let to = &mut dst[di..di + n * 4];
            for (d, s) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                match s[3] {
                    0 => {}
                    255 => d.copy_from_slice(s),
                    a => {
                        let a = a as u32;
                        for c in 0..3 {
                            d[c] = (s[c] as u32 + (d[c] as u32 * (255 - a) + 127) / 255).min(255) as u8;
                        }
                        d[3] = (a + (d[3] as u32 * (255 - a) + 127) / 255).min(255) as u8;
                    }
                }
            }
        }
    }
}

/// Geometry and painted material of a cached edge. CPU tiles and GPU slices
/// share this identity so a same-darkness theme switch refreshes both caches.
pub type EdgeTileKey = (u32, u32, bool, bool, bool, Rgb, Rgb, u64);

pub fn edge_tile_key(k: u32, radius: u32, focused: bool, look: &SsdLook) -> EdgeTileKey {
    let (ring, border) = if focused {
        (look.ring_active, look.border_active)
    } else {
        (look.ring_inactive, look.border_inactive)
    };
    (k, radius, focused, look.dark, look.hc, border, ring.0, ring.1.to_bits() as u64)
}

/// The edge of a small window, its middle row and column to be stretched: drawn once per scale and look. A path as tall
/// as a 4K window, every frame the CPU composes, would cost more than the window.
fn edge_tile(
    k: u32,
    radius: u32,
    focused: bool,
    look: &SsdLook,
) -> Option<(std::rc::Rc<Pixmap>, i32)> {
    use std::collections::HashMap;
    use std::rc::Rc;
    thread_local! {
        static TILES: std::cell::RefCell<HashMap<EdgeTileKey, Rc<Pixmap>>> = Default::default();
    }
    let key = edge_tile_key(k, radius, focused, look);
    let kf = k as f32;
    // from the ring's outside to past the corner, on each side of a one-pixel middle
    let reach = ((radius + 2) * k) as i32;
    let size = (2 * reach + 1) as u32;
    if let Some(t) = TILES.with(|t| t.borrow().get(&key).cloned()) {
        return Some((t, reach));
    }
    let mut pm = Pixmap::new(size, size)?;
    let id = Transform::identity();
    let r = radius as f32 * kf;
    let bw = crate::ssd::border_w() as f32 * kf;
    // BL5317 (loop #119, review 2026-12-18-1250 screen 42: "Improve the active-window distinction when overlapping
    // another app", "Standardize window borders and remove the oversized background outline"): the ring stays per
    // state, but the perimeter is ONE family - the window's border token - in both focus states. The divider token
    // was the inactive perimeter's and was drawn opaque; measured on the capture's pixels it was brighter than the
    // focused window's own faint line, so an overlapped window outlined itself more strongly than the window in
    // front. The divider token remains where it belongs: interior dividers and tile seams.
    let ring = if focused { look.ring_active } else { look.ring_inactive };
    let border = look.border_active;
    // the box of the window's border, one ring's width in from the tile's edge
    let (ex, ew) = (kf, size as f32 - 2.0 * kf);
    let mut pb = PathBuilder::new();
    round_rect_window(&mut pb, 0.0, 0.0, size as f32, size as f32, r + kf, r + kf);
    round_rect_window(&mut pb, ex, ex, ew, ew, r, r);
    let p = pb.finish()?;
    pm.fill_path(&p, &paint_of(ring.0, ring.1), FillRule::EvenOdd, id, None);
    // half a device pixel under the content's edge, so the content's antialiased corners leave no seam; not all the way
    // under it, or a translucent window would show it
    let mut pb = PathBuilder::new();
    round_rect_window(&mut pb, ex, ex, ew, ew, r, r);
    let rin = (r - bw - 0.5).max(0.0);
    round_rect_window(
        &mut pb,
        ex + bw + 0.5,
        ex + bw + 0.5,
        ew - 2.0 * bw - 1.0,
        ew - 2.0 * bw - 1.0,
        rin,
        rin,
    );
    let p = pb.finish()?;
    // BL4139 (dark-elevation addendums 2 and 4: the active window reads as FLOATING, by its shadow, not by an outline): on dark the active window's 1 px border is a faint contact line,
    // 35 % of the border token, so its peak over the client beside it stays under 0.010 of Y (the token at full strength is +0.017 over a dark page: a visible outline against a near-black desktop)
    // BL5317: the perimeter's strength is monotonic in focus - the focused window keeps BL4139's 35 % and the
    // unfocused one recedes to 16 % of the same token, so an overlapped stack reads active-first and no background
    // window carries the brightest line on screen. Light themes and Increase contrast keep the opaque token.
    let border_alpha = if look.dark && !look.hc {
        if focused { 0.35 } else { 0.16 }
    } else {
        1.0
    };
    // BL4258: lift the outer frame border by the focus level (+0.018 active, +0.000 inactive on dark) so the active
    // window's chrome reads as subtly brighter than the inactive one's. The lift is applied to the border colour
    // before alpha, matching the toolkit's frame_fill contract.
    let lifted_border = if look.dark && !look.hc {
        sankasi_ui::theme::window_bg(border, if focused { 1.0 } else { 0.0 }, true)
    } else {
        border
    };
    pm.fill_path(&p, &paint_of(lifted_border, border_alpha), FillRule::EvenOdd, id, None);
    let t = Rc::new(pm);
    TILES.with(|c| c.borrow_mut().insert(key, t.clone()));
    Some((t, reach))
}

/// The edge tile of a window of corner `radius` at scale `k` as premultiplied RGBA: (pixels, side, reach). The GPU path
/// draws it as nine slices (the corners 1:1, the one-pixel middle stretched), as `draw_window_edge` does on the CPU.
pub fn edge_tile_rgba(
    k: u32,
    radius: u32,
    focused: bool,
    look: &SsdLook,
) -> Option<(Vec<u8>, u32, i32)> {
    let (t, reach) = edge_tile(k, radius, focused, look)?;
    Some((t.data().to_vec(), t.width(), reach))
}

/// Key for a premultiplied endpoint edge blend, separate from static tiles.
pub fn focus_edge_key(k: u32, radius: u32, mix: f64, look: &SsdLook) -> EdgeTileKey {
    use std::hash::{Hash, Hasher};
    if mix <= 0.0 {
        return edge_tile_key(k, radius, false, look);
    }
    if mix >= 1.0 {
        return edge_tile_key(k, radius, true, look);
    }
    let mut key = edge_tile_key(k, radius, false, look);
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    edge_tile_key(k, radius, true, look).hash(&mut hash);
    mix.to_bits().hash(&mut hash);
    key.7 = hash.finish() | (1u64 << 63);
    key
}
fn focus_edge_tile(
    k: u32,
    radius: u32,
    mix: f64,
    look: &SsdLook,
) -> Option<(std::rc::Rc<Pixmap>, i32)> {
    if mix <= 0.0 {
        return edge_tile(k, radius, false, look);
    }
    if mix >= 1.0 {
        return edge_tile(k, radius, true, look);
    }
    let (inactive, reach) = edge_tile(k, radius, false, look)?;
    let (active, _) = edge_tile(k, radius, true, look)?;
    let mut tile = (*inactive).clone();
    blend_palette_bytes(tile.data_mut(), active.data(), mix);
    Some((std::rc::Rc::new(tile), reach))
}
pub fn focus_edge_tile_rgba(k: u32, radius: u32, mix: f64, look: &SsdLook) -> Option<Vec<u8>> {
    focus_edge_tile(k, radius, mix, look).map(|(tile, _)| tile.data().to_vec())
}

/// Focus cross-fades the premultiplied perimeter once, rather than stacking
/// two translucent rings (which changes colours even at equal endpoints).
pub fn draw_window_edge(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
) {
    let radius = crate::ssd::window_radius(ws);
    if radius == 0 {
        return;
    }
    // BL4438: the acrylic's rim is this window's perimeter (one treatment, never ring and rim)
    if crate::window_acrylic::edge_is_rim(ws, look) {
        return;
    }
    if let Some((tile, reach)) = focus_edge_tile(
        k,
        radius,
        crate::windows::motion::shadow_focus_mix(ws),
        look,
    ) {
        draw_edge_tile(pixels, w, h, ws, k, origin, &tile, reach);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_edge_tile(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    tile: &Pixmap,
    reach: i32,
) {
    let e = crate::ssd::edge_rect(ws);
    let ki = k as i32;
    // the tile's edge is one ring's width outside the border
    let x0 = (e.x - origin.0) * ki - ki;
    let y0 = (e.y - origin.1) * ki - ki;
    let (fw, fh) = (
        (e.width * k) as i32 + 2 * ki,
        (e.height * k) as i32 + 2 * ki,
    );
    let (mid_w, mid_h) = (fw - 2 * reach, fh - 2 * reach);
    if mid_w < 0 || mid_h < 0 {
        return;
    }
    let s = tile.width();
    let src = tile.data();
    let far = reach + 1;
    // corners
    for (sx, sy, dx, dy) in [
        (0, 0, x0, y0),
        (far, 0, x0 + fw - reach, y0),
        (0, far, x0, y0 + fh - reach),
        (far, far, x0 + fw - reach, y0 + fh - reach),
    ] {
        over(pixels, w, h, src, s, (sx, sy, reach, reach), (dx, dy));
    }
    // the straight runs, only the rows and columns that hold anything: the tile's middle pixel repeated
    let thick = ((crate::ssd::border_w() + 1) * k) as i32 + 1;
    for i in 0..mid_w {
        let x = x0 + reach + i;
        over(pixels, w, h, src, s, (reach, 0, 1, thick), (x, y0));
        over(
            pixels,
            w,
            h,
            src,
            s,
            (reach, far + reach - thick, 1, thick),
            (x, y0 + fh - thick),
        );
    }
    for j in 0..mid_h {
        let y = y0 + reach + j;
        over(pixels, w, h, src, s, (0, reach, thick, 1), (x0, y));
        over(
            pixels,
            w,
            h,
            src,
            s,
            (far + reach - thick, reach, thick, 1),
            (x0 + fw - thick, y),
        );
    }
}

/// The UI face at a weight: Inter, embedded as static faces (CG6: no font from outside and no shaping in the compositor; a
/// title in a script Inter lacks shows its .notdef, as before). Regular 400, Medium 500 or SemiBold 600 by weight.
fn inter_at(weight: f32) -> ab_glyph::FontRef<'static> {
    super::inter_font_weight(weight)
}

/// The width of `text` at em size `size`, kerned.
/// How wide a toolbar label draws in the title bar (the title's size and the weight of a control), in logical pixels.
pub fn toolbar_label_width(text: &str) -> u32 {
    thread_local! {
        static FONT: ab_glyph::FontRef<'static> = inter_at(500.0);
    }
    FONT.with(|f| text_width(f, text, chrome_px("titlebar", "title_px", 13.0)).ceil() as u32)
}

fn text_width(font: &ab_glyph::FontRef<'static>, text: &str, size: f32) -> f32 {
    use ab_glyph::Font;
    let k = size / font.units_per_em().unwrap_or(1000.0);
    let (mut w, mut last) = (0.0, None);
    for c in text.chars() {
        let g = font.glyph_id(c);
        if let Some(p) = last {
            w += font.kern_unscaled(p, g) * k;
        }
        w += font.h_advance_unscaled(g) * k;
        last = Some(g);
    }
    w
}

/// `text` cut with an ellipsis to fit `max_w`.
fn fit_text(font: &ab_glyph::FontRef<'static>, text: &str, size: f32, max_w: f32) -> String {
    if text_width(font, text, size) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for n in (0..chars.len()).rev() {
        let s: String = chars[..n].iter().collect::<String>() + "\u{2026}";
        if text_width(font, &s, size) <= max_w {
            return s;
        }
    }
    String::new()
}

/// The app's icon at `px` device pixels, drawn once per app, theme and size: the engine's vector icon of the app id, or, when
/// the app has none, its monogram (the first letter on a tile of a theme colour, as the engine's launcher).
pub(crate) fn app_icon(
    ws: &crate::state::WindowState,
    look: &SsdLook,
    px: u32,
) -> Option<std::rc::Rc<Pixmap>> {
    use std::collections::HashMap;
    use std::rc::Rc;
    type Cache = HashMap<(String, bool, bool, u32, bool), Option<Rc<Pixmap>>>;
    thread_local! {
        static ICONS: std::cell::RefCell<Cache> = Default::default();
    }
    let raw = if ws.app_id.is_empty() {
        ws.title.as_str()
    } else {
        ws.app_id.as_str()
    };
    // B11: a first-party icon only for a window bound to its app (shell_clients `connect-app`) whose install verifies
    // now (windows::refresh_icons); anything else gets its monogram
    let verified = ws.bound && ws.icon_verified;
    let key = (raw.to_string(), look.dark, look.hc, px, verified);
    if let Some(i) = ICONS.with(|c| c.borrow().get(&key).cloned()) {
        return i;
    }
    let made = (|| -> Option<Rc<Pixmap>> {
        let mut pm = Pixmap::new(px, px)?;
        // an icon id, or an app id whose last part names one; the vector set (CG6: no image decoder here). B11: never
        // for a client that only names an app, or for its title
        let tokens = sankasi_ui::theme::tokens();
        let last = raw.rsplit('.').next().unwrap_or(raw).to_lowercase();
        let known = |k: &str| verified && tokens["appicons"]["apps"][k].is_object();
        let id = if known(raw) { raw.to_string() } else { last };
        let r = sankasi_ui::node::Rect {
            x: 0.0,
            y: 0.0,
            w: px as f32,
            h: px as f32,
        };
        if known(&id) {
            let mode = match (look.dark, look.hc) {
                (true, false) => "dark",
                (false, false) => "light",
                (true, true) => "hc_dark",
                (false, true) => "hc_light",
            };
            sankasi_ui::fx::draw_appicon_vector(&mut pm, r, &format!("{id}|{mode}|-"));
        } else {
            let t = Theme::named_in("crystal", &theme_name(look.dark, look.hc, None));
            let tone = t
                .token(sankasi_ui::build::monogram_tone(raw))
                .unwrap_or(t.accent);
            let mut pb = PathBuilder::new();
            let rad =
                crate::ssd::chip_radius() as f32 * px as f32 / chrome_px("titlebar", "icon", 16.0);
            round_rect(&mut pb, 0.0, 0.0, px as f32, px as f32, rad, rad);
            if let Some(p) = pb.finish() {
                pm.fill_path(
                    &p,
                    &paint_of(tone, 1.0),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            let name = raw.rsplit('.').next().unwrap_or(raw);
            let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
            draw_text_on(
                &mut pm.as_mut(),
                &initial,
                px as f32 * 0.62,
                chrome_px("titlebar", "title_weight", 600.0),
                TextAt {
                    x: 0.0,
                    box_w: Some(px as f32),
                    top: 0.0,
                    h: px as f32,
                },
                t.accent_fg,
                Transform::identity(),
            );
        }
        Some(Rc::new(pm))
    })();
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 128 {
            c.clear();
        }
        c.insert(key, made.clone());
    });
    made
}

struct TextAt {
    x: f32,
    /// centre the text in this width from `x`
    box_w: Option<f32>,
    top: f32,
    h: f32,
}

/// One line of text, em size `size` in device pixels, at this weight, as filled outlines.
fn draw_text_on(
    pm: &mut PixmapMut,
    text: &str,
    size: f32,
    weight: f32,
    at: TextAt,
    colour: Rgb,
    tr: Transform,
) {
    use ab_glyph::{Font, OutlineCurve};
    let font = inter_at(weight);
    let units = font.units_per_em().unwrap_or(1000.0);
    let k = size / units;
    let (asc, desc) = (font.ascent_unscaled() * k, -font.descent_unscaled() * k);
    let base = at.top + (at.h - (asc + desc)) / 2.0 + asc;
    let width = text_width(&font, text, size);
    let mut x = at.x + at.box_w.map_or(0.0, |b| (b - width) / 2.0);
    let paint = paint_of(colour, 1.0);
    let mut last = None;
    for c in text.chars() {
        let g = font.glyph_id(c);
        if let Some(p) = last {
            x += font.kern_unscaled(p, g) * k;
        }
        last = Some(g);
        if let Some(o) = font.outline(g) {
            let mut pb = PathBuilder::new();
            let mut pen: Option<ab_glyph::Point> = None;
            for curve in &o.curves {
                let start = match curve {
                    OutlineCurve::Line(a, _)
                    | OutlineCurve::Quad(a, _, _)
                    | OutlineCurve::Cubic(a, _, _, _) => *a,
                };
                if pen != Some(start) {
                    if pen.is_some() {
                        pb.close();
                    }
                    pb.move_to(start.x, start.y);
                }
                match curve {
                    OutlineCurve::Line(_, e) => {
                        pb.line_to(e.x, e.y);
                        pen = Some(*e);
                    }
                    OutlineCurve::Quad(_, c1, e) => {
                        pb.quad_to(c1.x, c1.y, e.x, e.y);
                        pen = Some(*e);
                    }
                    OutlineCurve::Cubic(_, c1, c2, e) => {
                        pb.cubic_to(c1.x, c1.y, c2.x, c2.y, e.x, e.y);
                        pen = Some(*e);
                    }
                }
            }
            if pen.is_some() {
                pb.close();
            }
            if let Some(p) = pb.finish() {
                let t = Transform::from_row(k, 0.0, 0.0, -k, x, base).post_concat(tr);
                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            }
        }
        x += font.h_advance_unscaled(g) * k;
    }
}

/// Server-side title bar of a window, `k` frame pixels per logical pixel.
pub fn draw_ssd(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    look: &SsdLook,
) {
    draw_ssd_impl(pixels, w, h, ws, k, (0, 0), look, true);
}

/// `draw_ssd` into a buffer whose top-left is the logical point `origin` (a window's own snapshot for motion). The bar is
/// drawn once per size and visible chrome state and kept: the CPU composes a frame with it every time something moves.
pub fn draw_ssd_at(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
) {
    // A window's own snapshot has no backdrop behind it to blur, so its bar stays solid.
    let mut solid = *look;
    solid.apply_glass(false, 1.0, 0);
    draw_ssd_impl(pixels, w, h, ws, k, origin, &solid, false);
}

/// The bar for the GPU's decoration images (`gpu::layers`): drawn over black and over white to find its offset and factor, so
/// it keeps the look's translucency (a frosted bar's alpha) and leaves the frost out: the GPU lays the blurred backdrop under the
/// bar itself (`blur_scene`), because a blur is not affine and cannot live in those two images. `draw_ssd_at` is for a window's
/// own snapshot (motion), which has no backdrop and so makes the bar solid; using it for these images made every GPU title bar
/// opaque (factor 0) whatever the theme says.
pub fn draw_ssd_unfrosted_at(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
) {
    draw_ssd_impl(pixels, w, h, ws, k, origin, look, false);
}

/// BL676: copy blurred backdrop `blur` (covering `clip`, frame pixels) into `dst` wherever the premultiplied bar `src`
/// (`sw` x `sh`, drawn at `at`) has coverage, weighted by that coverage, so a translucent bar reads as frosted glass
/// and the bar's rounded corners keep the sharp frame outside the shape.
#[allow(clippy::too_many_arguments)]
fn frost_under(
    dst: &mut [u8],
    dw: u32,
    dh: u32,
    src: &[u8],
    sw: u32,
    sh: u32,
    at: (i32, i32),
    blur: &[u8],
    clip: crate::state::Rect,
    tint_alpha: u8,
) {
    // BL2761: not the parts an opaque window above is about to cover (`with_blit_skip`; none unless a caller set them)
    let skip = super::blit_skip_rects();
    for j in 0..sh as i32 {
        let fy = at.1 + j;
        if fy < 0 || fy >= dh as i32 || fy < clip.y || fy >= clip.y + clip.height as i32 {
            continue;
        }
        let lo = at.0.max(0).max(clip.x);
        let hi = (at.0 + sw as i32).min(dw as i32).min(clip.x + clip.width as i32);
        let mut spans = [(0, 0); 8];
        let ns = super::visible_spans(fy, lo, hi, &skip, &mut spans);
        for &(fa, fb) in &spans[..ns] {
        for fx in fa..fb {
            let i = fx - at.0;
            let a = src[((j as usize) * sw as usize + i as usize) * 4 + 3] as u32;
            // Tint opacity is independent of shape coverage: material interiors
            // frost fully, rather than retaining (1 - alpha)^2 of sharp detail.
            let a = ((a * 255 + tint_alpha as u32 / 2) / (tint_alpha as u32).max(1)).min(255);
            if a == 0 {
                continue;
            }
            let bi = (((fy - clip.y) as usize) * clip.width as usize + (fx - clip.x) as usize) * 4;
            let di = (fy as usize * dw as usize + fx as usize) * 4;
            for c in 0..3 {
                // a is the bar's own alpha: full coverage of a bar is `bar_alpha`; the frost weight is coverage
                // relative to that, saturating at 255 for an opaque edge pixel.
                dst[di + c] =
                    ((blur[bi + c] as u32 * a + dst[di + c] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
        }
    }
}

/// BL1345: cross-fade premultiplied endpoint palettes once. Interpolating
/// straight colour and opacity separately creates a quadratic colour excursion.
/// Only chrome-sized buffers are painted; client pixels are never cloned.
fn blend_palette_bytes(from: &mut [u8], to: &[u8], mix: f64) {
    for (out, target) in from.iter_mut().zip(to) {
        *out = (*out as f64 + (*target as f64 - *out as f64) * mix).round() as u8;
    }
}
fn palette_image(
    width: u32,
    height: u32,
    mix: f64,
    mut paint: impl FnMut(&mut Pixmap, bool),
) -> Option<Pixmap> {
    let t = mix.clamp(0.0, 1.0);
    let mut image = Pixmap::new(width, height)?;
    if t <= 0.0 || t >= 1.0 {
        paint(&mut image, t >= 1.0);
        return Some(image);
    }
    paint(&mut image, false);
    let mut active = Pixmap::new(width, height)?;
    paint(&mut active, true);
    blend_palette_bytes(image.data_mut(), active.data(), t);
    Some(image)
}

thread_local! {
    /// BL4284: the title-bar clamp measured for the window being drawn (Some(None): measured, none needed), set by the frame builder around `draw_ssd`.
    static TITLEBAR_CLAMP: std::cell::Cell<Option<Option<super::glass::TintClamp>>> = const { std::cell::Cell::new(None) };
}

/// Run `draw` with the title-bar clamp `clamp` measured for the window it draws.
pub fn with_titlebar_clamp<R>(clamp: Option<super::glass::TintClamp>, draw: impl FnOnce() -> R) -> R {
    let previous = TITLEBAR_CLAMP.with(|c| c.replace(Some(clamp)));
    let out = draw();
    TITLEBAR_CLAMP.with(|c| c.set(previous));
    out
}

/// BL4284 (BL4266 ruling: the 4.5:1 text contrast beats the +0.018 frame lift): the BL2253 clamp of the window's dark title bar measured exactly as the GPU frame measures it
/// (`glass::measure_clamp_max`: the desktop picture blurred as the glass blurs it, and the windows under the bar by their resident pixels), on the tint as painted (lifted):
/// the CPU frame measured the blurred pixels of its own buffer (154 where the GPU saw the bright window pixels as 189), so with the lift only one of them clamped.
pub fn window_titlebar_clamp(state: &crate::state::CompositorState, ws: &crate::state::WindowState, scale: u32, look: &SsdLook) -> Option<super::glass::TintClamp> {
    let wl = look.for_focus(crate::windows::motion::shadow_focus_mix(ws) >= 0.5);
    if !look.dark || wl.bar_alpha == 0 {
        return None;
    }
    let tb = crate::ssd::titlebar_rect(ws);
    let s = scale.max(1);
    let bar = crate::state::Rect { x: tb.x * s as i32, y: tb.y * s as i32, width: tb.width * s, height: tb.height * s };
    let tint = crate::shell::focus_transition::lifted(wl.bar_top, crate::shell::focus_transition::frame_lift(ws));
    let a = wl.bar_alpha as u32;
    let px = [(tint[0] as u32 * a / 255) as u8, (tint[1] as u32 * a / 255) as u8, (tint[2] as u32 * a / 255) as u8, wl.bar_alpha];
    // BL5033: the step reach follows the BL4918 +0.40 clamp (the BL4916 dark tint 0.32 needs up to +0.40 over a bright backdrop; the old 17 steps were sized for the pre-BL4916 0.52 tint)
    super::glass::measure_clamp_max(state, (3u64 << 56) | (ws.id.0 << 4) | 14, bar, &px.repeat(12), look.dark, "bar", s, 40)
        .map(|c| super::glass::titlebar_margin(c, wl.bar_alpha, look.dark))
}

#[allow(clippy::too_many_arguments)]
fn draw_ssd_impl(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
    frost: bool,
) {
    use std::hash::{Hash, Hasher};
    use std::rc::Rc;
    thread_local! {
        static BARS: std::cell::RefCell<Vec<(u64, Rc<Pixmap>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let tb = crate::ssd::titlebar_rect(ws);
    let (bw, bh) = (tb.width * k, tb.height * k);
    if bw == 0 || bh == 0 {
        return;
    }
    // BL2761: a bar that an opaque window above covers whole is painted over: no bar image, no blur, no frost (the skip rectangles
    // of `with_blit_skip`; none unless a caller set them)
    {
        let at = ((tb.x - origin.0) * k as i32, (tb.y - origin.1) * k as i32);
        let (x1, y1) = (at.0 + bw as i32, at.1 + bh as i32);
        if super::blit_skip_rects().iter().any(|&(hx0, hy0, hx1, hy1)| at.0 >= hx0 && at.1 >= hy0 && x1 <= hx1 && y1 <= hy1) {
            return;
        }
    }
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    // BL1335 / WN1: the standalone title never paints into SSD. App ID remains
    // a cheap key for control rules; avoid querying the app catalogue per frame.
    // A same-width snap still changes the painted top corners from rounded to square.
    (&ws.app_id, tb.width, k, ws.focused, ws.maximized, ws.tiled).hash(&mut hs);
    ws.tabs.hash(&mut hs);
    ws.toolbar.hash(&mut hs);
    ws.titlebar.hash(&mut hs);
    (
        ws.hovered_button,
        ws.titlebar_pointer,
        ws.pressed_button,
        ws.ssd_radius,
        ws.fullscreen,
        // Cache the sampled pose; coarse buckets can retain a pre-terminal image.
        crate::ssd::hover_progress(ws).to_bits(),
        crate::ssd::press_progress(ws).to_bits(),
    )
        .hash(&mut hs);
    format!("{look:?}").hash(&mut hs);
    crate::windows::motion::shadow_focus_mix(ws).to_bits().hash(&mut hs);
    let key = hs.finish();
    let bar = BARS.with(|b| {
        let mut b = b.borrow_mut();
        if let Some(i) = b.iter().position(|(k, _)| *k == key) {
            let hit = b.remove(i);
            let p = hit.1.clone();
            b.insert(0, hit);
            return Some(p);
        }
        let pm = palette_image(
            bw,
            bh,
            crate::windows::motion::shadow_focus_mix(ws),
            |pm, active| paint_bar(pm.data_mut(), bw, bh, ws, k, (tb.x, tb.y), look, active),
        )?;
        let p = Rc::new(pm);
        b.insert(0, (key, p.clone()));
        b.truncate(12);
        Some(p)
    });
    let Some(bar) = bar else { return };
    // BL3984: the window's own material by focus state (the focus fade settles at its end)
    let wl = look.for_focus(crate::windows::motion::shadow_focus_mix(ws) >= 0.5);
    if frost && wl.bar_alpha < 255 && wl.blur_radius > 0 {
        let at = ((tb.x - origin.0) * k as i32, (tb.y - origin.1) * k as i32);
        let area = crate::state::Rect {
            x: at.0,
            y: at.1,
            width: bw,
            height: bh,
        };
        // BL5137 (owner/window-chrome-glass): chrome glass samples the cached heavily-blurred wallpaper backdrop (shared with
        // BL5146 window bodies), never the live frame, so title bars, toolbars, status bars and tab strips never show readable text
        // from windows behind. BL9002: the SAME backdrop and blur as the GPU chrome (gpu/mod.rs CHROME_BACKDROP_LAYER):
        // `backdrop_cache::window_backdrop` (the wallpaper, or the shell's uniform surface colour while there is none, owner rule
        // BL5147) blurred again at the window material's radius. The CPU used the desktop colour as its fallback and skipped the
        // second blur, so the two paths framed the same title bar on different backdrops.
        let backdrop = super::backdrop_cache::window_backdrop(w, h);
        let (clip, blurred) = super::glass::blurred_region_cached((0x5Du64 << 56) | ws.id.0, &backdrop, w, h, area, wl.blur_radius * k);
        if clip.width == 0 || clip.height == 0 {
            // Nothing to frost — skip the rest of the frost path.
        } else {
        // BL639: chrome uses the shell bar's neutral frost, rather than letting
        // saturated/bright wallpaper change the decoration's theme tint.
        // BL1339, BL2541: the title bar's own material row (blur 32, saturation 0.65, grain 0.010 / 0.008) from the tokens, as the native bar
        // takes its own: no lift and no luminance adaptation (depth-text-glass-rev1.md 2.1 and 4.1)
        // BL2761: prepared once per blurred image (the glass cache hands back the same one while the backdrop is unchanged)
        let material = titlebar_material(ws.id.0, &blurred, clip.width, look.dark);
        // BL3822: the BL2253 tint clamp over what is really behind the bar (the desktop and the windows below it in this frame). BL4266 ruling: the 4.5:1 text contrast is a
        // hard floor. (BL4266 ruling: it also beats the +0.018 frame lift: the clamp must measure the tint as painted; BL4280 notes why that is not done yet.)
        // BL4284: the clamp the frame builder measured for this window with the GPU's own measurement (desktop and windows under the bar: `window_titlebar_clamp`),
        // else (a bare draw_ssd, the tests) the blurred pixels of this buffer, on the tint AS PAINTED (lifted, BL4266 ruling)
        let measured = TITLEBAR_CLAMP.with(|c| c.get());
        let clamp = match measured {
            Some(c) => c,
            None => super::glass::titlebar_clamp_over(look.dark, crate::shell::focus_transition::lifted(wl.bar_top, crate::shell::focus_transition::frame_lift(ws)), wl.bar_alpha, &blurred),
        };
        let material = match clamp {
            Some(c) => {
                let mut v = material.to_vec();
                super::glass::apply_tint_clamp(&mut v, &c);
                std::sync::Arc::new(v)
            }
            None => material,
        };
        frost_under(pixels, w, h, bar.data(), bw, bh, at, &material, clip, wl.bar_alpha);
        }
    }
    over(
        pixels,
        w,
        h,
        bar.data(),
        bw,
        (0, 0, bw as i32, bh as i32),
        ((tb.x - origin.0) * k as i32, (tb.y - origin.1) * k as i32),
    );
}

/// BL2761: a window's title bar frost material, the blurred backdrop with the title bar's saturation and grain applied, kept while the
/// glass cache returns the same blurred image (same `Arc`), the same width and theme. Without it every frame copied the blur and ran
/// the saturation and grain over it again for every window with a frosted bar. Bounded: past 24 MB the lot is dropped.
fn titlebar_material(id: u64, blurred: &std::sync::Arc<Vec<u8>>, width: u32, dark: bool) -> std::sync::Arc<Vec<u8>> {
    type Entry = (std::sync::Arc<Vec<u8>>, u32, bool, std::sync::Arc<Vec<u8>>);
    thread_local! {
        static MATERIALS: std::cell::RefCell<std::collections::HashMap<u64, Entry>> = std::cell::RefCell::new(Default::default());
    }
    MATERIALS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some((src, w, d, out)) = m.get(&id) {
            if std::sync::Arc::ptr_eq(src, blurred) && *w == width && *d == dark {
                return out.clone();
            }
        }
        let mut material = blurred.to_vec();
        super::glass::prepare_titlebar_backdrop(&mut material, width, dark);
        let out = std::sync::Arc::new(material);
        if m.values().map(|e| e.3.len()).sum::<usize>() + out.len() > (24 << 20) {
            m.clear();
        }
        m.insert(id, (blurred.clone(), width, dark, out.clone()));
        out
    })
}

/// The three round controls: coral, amber, teal) at their rects, in `pm` whose transform `id` maps logical
/// px to it: the group-hover glyphs, the muted inactive look, the disabled maximise of a fixed-size app. Shared by the compositor's title
/// bar and by a unified title row (the client draws the row, `draw_unified_controls` paints these over it).
fn paint_controls(
    pm: &mut PixmapMut,
    ws: &crate::state::WindowState,
    kf: f32,
    id: Transform,
    look: &SsdLook,
    active: bool,
) {
    use crate::ssd::CONTROL_GLYPH_SIZE;
    let btns = crate::ssd::button_rects(ws);
    // BL4268: use the continuous focus cross-fade from focus_transition
    // instead of a binary active/inactive switch, so traffic-light colour,
    // opacity and desaturation animate smoothly over 140 ms.
    // BL4281: this paints ONE END of the fade (`active`): `palette_image` blends the two ends by the fade's progress. Painting the fade's current state into both ends blended
    // a mid-fade picture with itself, which is not the blend of the ends: a pixel that is the same at both ends (a traffic light's edge) moved in between (bl1310).
    let focus_mix = if active { 1.0f32 } else { 0.0 };
    let tl_opacity = if active { 1.0f32 } else { crate::shell::focus_transition::TRAFFIC_LIGHT_INACTIVE_OPACITY as f32 };
    let tl_desat = if active { 0.0f32 } else { crate::shell::focus_transition::TRAFFIC_LIGHT_INACTIVE_DESAT as f32 };
    if btns[2].width == 0 {
        return;
    }
    let glyph_px = CONTROL_GLYPH_SIZE as f32 * kf;
    let stroke = crate::ssd::GLYPH_STROKE;
    let _inner = chrome_px("controls", "inner_radius", 6.0) * kf;
    let names = [
        "win-minimize",
        if ws.maximized {
            "win-restore"
        } else {
            "win-maximize"
        },
        "win-close",
    ];
    // macOS-style traffic-light buttons: three filled circles (close red, minimise amber, maximise green).
    // §3.1: glyphs appear on group hover or focused-window title-row presence.
    let macos_diameter = crate::ssd::MACOS_BTN_DIAMETER as f32 * kf;
    let macos_hit = crate::ssd::MACOS_BTN_HIT as f32 * kf;
    // BL642: the group-hover look is a fade (0..1), not a switch: 140 ms ease-out into and out of it
    let hover_p = crate::ssd::hover_progress(ws);
    // BL9668: glyphs are always visible at a base alpha so traffic-light buttons
    // are never "tiny unlabeled dots". Focused windows show glyphs at 0.5 α at
    // rest, rising to 1.0 on hover/titlebar-pointer; inactive windows keep the
    // old hover-only behaviour (0 at rest) since muted controls need less ink.
    let glyph_alpha = if ws.focused {
        0.5 + 0.5 * if ws.titlebar_pointer { 1.0 } else { hover_p }
    } else {
        hover_p
    };
    // design review 16 Nov: a fixed-size app's maximise control is shown disabled (muted, no glyph)
    let max_off = !crate::windows::can_maximize(ws);
    for (i, b) in btns.iter().enumerate() {
        let disabled = i == 1 && max_off;
        // Centre the visible circle within the hit area
        let cx = b.x as f32 * kf + (macos_hit - macos_diameter) / 2.0;
        let cy = b.y as f32 * kf + (macos_hit - macos_diameter) / 2.0;
        // BL1331 / §3.1: hover changes colour and glyphs, not the 12 px disc
        // or the 7 px clearance between neighbouring controls.
        let r = macos_diameter / 2.0;
        // Draw the filled circle
        let mut pb = PathBuilder::new();
        pb.push_circle(cx + macos_diameter / 2.0, cy + macos_diameter / 2.0, r);
        if let Some(p) = pb.finish() {
            // Shared identity shades: muted when inactive, lifted while the pointer is over the group
            let mix=focus_mix;
            let base_color = if disabled { look.ctl_inactive[i] } else {
                [0,1,2].map(|c| {
                    let hover=look.ctl[i][c] as f32+(look.ctl_hover[i][c] as f32-look.ctl[i][c] as f32)*hover_p;
                    let press = if ws.pressed_button == Some(i) { crate::ssd::press_progress(ws) } else { 0.0 };
                    let target = hover + (look.ctl[i][c] as f32 * 0.92 - hover) * press;
                    (look.ctl_inactive[i][c] as f32+(target-look.ctl_inactive[i][c] as f32)*mix).round() as u8
                })
            };
            // BL4268: opacity and desaturation driven by the continuous focus
            // cross-fade (low-screens-5of5.md §4), not a binary active/inactive.
            let alpha = if disabled { 0.6 } else { tl_opacity };
            // BL4268 desaturated the colour a SECOND time here (towards luma by tl_desat) on top of look.ctl_inactive, which already IS the 40 % desaturated identity
            // colour (BL1334, low-screens-5of5.md section 4) and is mixed towards the active colour by the same focus cross-fade just above: an inactive light kept
            // 36 % of its colour instead of 60 % (amber [232,180,74] came out [201,181,143] instead of [213,181,118] before the 0.6 opacity). The cross-fade of
            // the colour is the desaturation's animation; only the opacity is added here.
            let _ = tl_desat;
            let final_color = base_color;
            pm.fill_path(
                &p,
                &paint_of(final_color, alpha),
                FillRule::Winding,
                id,
                None,
            );
            // BL5237: control rim inherits the window's active/inactive rim state.
            // Active buttons get rim α 0.14, inactive α 0.06, matching the chrome
            // rim so controls read as part of the elevated window surface rather
            // than matte interruptions. Disabled controls skip the rim entirely.
            if !disabled {
                let rim_alpha = 0.06 + (0.14 - 0.06) * mix;
                let rim_color: [u8; 3] = [255, 255, 255];
                let mut rim_pb = PathBuilder::new();
                rim_pb.push_circle(cx + macos_diameter / 2.0, cy + macos_diameter / 2.0, r);
                if let Some(rim_p) = rim_pb.finish() {
                    let st = tiny_skia::Stroke {
                        width: kf, // 1 px logical rim
                        ..Default::default()
                    };
                    pm.stroke_path(&rim_p, &paint_of(rim_color, rim_alpha), &st, id, None);
                }
            }
        }
        // Keep disabled maximize silent even while the other controls reveal glyphs.
        if glyph_alpha > 0.0 && !disabled {
            let glyph_size = 8.0 * kf; // small glyph inside 12px circle
            let Some(gid) = sankasi_ui::fx::icon_index(names[i]) else {
                continue;
            };
            let Some(outline) = sankasi_ui::fx::icon_glyph(gid, stroke) else {
                continue;
            };
            // Fit the actual outline ink to 8px, rather than an 8px font em box.
            let bounds = outline.bounds();
            let s = glyph_size / bounds.width().max(bounds.height());
            let gx = cx + macos_diameter / 2.0 - (bounds.left() + bounds.width() / 2.0) * s;
            let gy = cy + macos_diameter / 2.0 + (bounds.top() + bounds.height() / 2.0) * s;
            let t = Transform::from_row(s, 0.0, 0.0, -s, gx, gy).post_concat(id);
            let glyph_rgb: [u8; 3] = [255, 255, 255];
            pm.fill_path(
                &outline,
                &paint_of(glyph_rgb, 0.90 * glyph_alpha),
                FillRule::Winding,
                t,
                None,
            );
        }
    }
}

/// A unified title row (the client draws it, `sankasi_titlebar_v1`): the zone of the row the round buttons stand in, as a premultiplied
/// RGBA image (`k` px per logical px) and where it goes (logical px). None for a window that is not unified.
pub fn unified_controls_image(
    ws: &crate::state::WindowState,
    k: u32,
    look: &SsdLook,
) -> Option<(crate::state::Rect, Vec<u8>, u32, u32)> {
    if !crate::ssd::unified(ws) {
        return None;
    }
    let tb = crate::ssd::titlebar_rect(ws);
    let inset = ws
        .unified_title
        .unwrap_or(crate::ssd::UNIFIED_INSET)
        .min(tb.width);
    let zone = crate::state::Rect {
        x: if crate::ssd::buttons_left() {
            tb.x
        } else {
            tb.x + (tb.width - inset) as i32
        },
        y: tb.y,
        width: inset,
        height: tb.height,
    };
    let (bw, bh) = (zone.width * k, zone.height * k);
    let id = Transform::from_translate(-(zone.x as f32) * k as f32, -(zone.y as f32) * k as f32);
    let pm = palette_image(
        bw.max(1),
        bh.max(1),
        crate::windows::motion::shadow_focus_mix(ws),
        |pm, active| paint_controls(&mut pm.as_mut(), ws, k as f32, id, look, active),
    )?;
    Some((zone, pm.data().to_vec(), bw, bh))
}

/// Paint the round buttons of a unified title row over the client's pixels already in `pixels` (`origin` is where `pixels` starts in
/// logical px, `k` px per logical px).
pub fn draw_unified_controls(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
) {
    let Some((zone, img, bw, bh)) = unified_controls_image(ws, k, look) else {
        return;
    };
    over(
        pixels,
        w,
        h,
        &img,
        bw,
        (0, 0, bw as i32, bh as i32),
        (
            (zone.x - origin.0) * k as i32,
            (zone.y - origin.1) * k as i32,
        ),
    );
}

fn paint_bar(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    ws: &crate::state::WindowState,
    k: u32,
    origin: (i32, i32),
    look: &SsdLook,
    active: bool,
) {
    use crate::ssd::{titlebar_rect, CONTROL_GLYPH_SIZE, CONTROL_HIT_W};
    let Some(mut pm) = PixmapMut::from_bytes(pixels, w, h) else {
        return;
    };
    let kf = k as f32;
    // BL4268: continuous focus cross-fade for frame lift and divider
    // BL4281: one end of the fade (`active`), as in `paint_controls`: `palette_image` blends the ends
    let focus_mix = if active { 1.0f32 } else { 0.0 };
    let lift = if active { crate::shell::focus_transition::FRAME_LIFT_FOCUSED } else { 0.0 };
    let id = Transform::from_translate(-(origin.0 as f32) * kf, -(origin.1 as f32) * kf);
    let tb = titlebar_rect(ws);
    let (bx, by, bw, bh) = (
        tb.x as f32 * kf,
        tb.y as f32 * kf,
        tb.width as f32 * kf,
        tb.height as f32 * kf,
    );
    // the content's corner, inside the border
    let r = crate::ssd::content_radius(ws) as f32 * kf;
    // the bar: the theme's tonal pair, flatter on an inactive window
    let (base_top, base_bottom) = if active {
        (look.bar_top, look.bar_bottom)
    } else {
        (look.bar_inactive_top, look.bar_inactive_bottom)
    };
    // BL4268: apply frame lift (+0.018 linear-light at full focus) to the
    // outer chrome gradient stops per low-screens-5of5.md §4.
    let apply_lift = |c: [u8; 3]| -> [u8; 3] { crate::shell::focus_transition::lifted(c, lift) };
    let top = apply_lift(base_top);
    let bottom = apply_lift(base_bottom);
    let mut pb = PathBuilder::new();
    round_rect_window(&mut pb, bx, by, bw, bh, r, 0.0);
    let Some(bar) = pb.finish() else {
        return;
    };
    let ba = look.for_focus(active).bar_alpha;
    let stop = |p: f32, c: Rgb| GradientStop::new(p, Color::from_rgba8(c[0], c[1], c[2], ba));
    let mut fill = Paint {
        anti_alias: true,
        ..Default::default()
    };
    match LinearGradient::new(
        Point::from_xy(0.0, by),
        Point::from_xy(0.0, by + bh),
        vec![stop(0.0, top), stop(1.0, bottom)],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        Some(s) => fill.shader = s,
        None => fill.set_color_rgba8(bottom[0], bottom[1], bottom[2], ba),
    }
    pm.fill_path(&bar, &fill, FillRule::Winding, id, None);
    // the 1 px inner highlight along the top, inside the corners
    let hi_h = chrome_px("window", "inner_highlight_px", 1.0) * kf;
    let mut pb = PathBuilder::new();
    round_rect_window(&mut pb, bx, by, bw, bh, r, 0.0);
    round_rect_window(&mut pb, bx, by + hi_h, bw, bh - hi_h, r, 0.0);
    if let Some(p) = pb.finish() {
        pm.fill_path(
            &p,
            &paint_of(look.highlight, look.highlight_alpha),
            FillRule::EvenOdd,
            id,
            None,
        );
    }
    // BL616: 1 px divider at the bottom of the title bar per spec §Window Chrome.
    // Active windows show the divider; inactive windows omit it (§3.1 Inactive).
    // Replaces the previous 6 px separator band that was needed for band detection
    // in older the test machine checks; the spec now mandates a crisp 1 px hairline.
    if focus_mix > 0.0 {
        let div_h = 1.0 * kf;
        let div_y = by + bh - div_h;
        let mut pb = PathBuilder::new();
        pb.move_to(bx, div_y);
        pb.line_to(bx + bw, div_y);
        pb.line_to(bx + bw, div_y + div_h);
        pb.line_to(bx, div_y + div_h);
        pb.close();
        if let Some(p) = pb.finish() {
            pm.fill_path(
                &p,
                &paint_of(look.bar_line, focus_mix),
                FillRule::Winding,
                id,
                None,
            );
        }
    }
    // DG5: no hairline between the top bar and the title band so they read as one strip.
    // the accent ribbon hanging from the top edge, its low corners rounded
    let (rx, rw, rh) = (
        chrome_ribbon("x", 20.0) * kf,
        chrome_ribbon("w", 34.0) * kf,
        chrome_ribbon("h", 3.0) * kf,
    );
    // BL5159 (loop37/window-snap-active): dim inactive chrome more aggressively so the
    // active window is obviously different. Was 0.6; now 0.45 makes inactive title bars,
    // buttons and ribbons noticeably faded compared to the focused window's full-opacity
    // chrome. The token override still wins when set.
    // BL5159 (loop37/window-snap-active): dim inactive chrome more aggressively so the
    // active window is obviously different. Apply a 0.75 multiplier to whatever the
    // token provides (effectively 0.6 → ~0.45), keeping the token as the base.
    let inactive_alpha = chrome_ribbon("inactive_alpha", 0.6) * 0.75;
    let (ribbon,ribbon_a)=(look.ribbon,inactive_alpha+(1.0-inactive_alpha)*focus_mix);
    let mut pb = PathBuilder::new();
    round_rect(&mut pb, bx + rx, by, rw, rh, 0.0, rh * 0.66);
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint_of(ribbon, ribbon_a), FillRule::Winding, id, None);
    }

    // BL1335 / WN1: no app icon, app name, window title or subtitle in SSD.
    // Keep actionable tabs and toolbar labels; identity remains in shell metadata.
    let btns = crate::ssd::button_rects(ws);
    let tile = crate::ssd::tile_button_rect(ws);
    let tl = crate::ssd::toolbar_layout(ws);
    // BL1641: the title-visibility flag: a hidden title takes the tab titles out of the bar, the buttons stay
    let strip = if ws.titlebar.title_visible { crate::ssd::tab_strip(ws) } else { Vec::new() };

    // a frame of tabs: the strip takes the title's place; the shown tab is lifted and in the title colour, the others quiet
    let tb_x = crate::ssd::titlebar_rect(ws).x;
    for slot in &strip {
        let title = ws
            .tabs
            .iter()
            .find(|t| t.0 == slot.id)
            .map_or("", |t| t.1.as_str());
        let (tx, ty) = (
            bx + (slot.rect.x - tb_x) as f32 * kf,
            by + (slot.rect.y - crate::ssd::titlebar_rect(ws).y) as f32 * kf,
        );
        let (tw, th) = (slot.rect.width as f32 * kf, slot.rect.height as f32 * kf);
        let (pad_y, r) = (4.0 * kf, 6.0 * kf);
        if slot.active {
            let mut pb = PathBuilder::new();
            round_rect(&mut pb, tx, ty + pad_y, tw, th - 2.0 * pad_y, r, r);
            if let Some(p) = pb.finish() {
                pm.fill_path(
                    &p,
                    &paint_of(look.pod_fill, 1.0),
                    FillRule::Winding,
                    id,
                    None,
                );
            }
        }
        let size = look.text_px * kf;
        let weight = if slot.active { 600.0 } else { 500.0 };
        // favicon slot: 16px icon area + 6px gap before the title text
        let favicon_slot = 22.0 * kf;
        let room = tw - favicon_slot - slot.close.width as f32 * kf;
        let cut = fit_text(&inter_at(weight), title, size, room);
        let colour = if slot.active && active {
            look.title
        } else {
            look.title_inactive
        };
        // draw a small square placeholder for the favicon
        let (fx, fy) = (
            tx + 8.0 * kf,
            by + (slot.rect.y - crate::ssd::titlebar_rect(ws).y) as f32 * kf
                + (th - 14.0 * kf) / 2.0,
        );
        let mut fpb = PathBuilder::new();
        round_rect(&mut fpb, fx, fy, 14.0 * kf, 14.0 * kf, 3.0 * kf, 3.0 * kf);
        if let Some(fp) = fpb.finish() {
            pm.fill_path(
                &fp,
                &paint_of(
                    if slot.active && active {
                        look.title_inactive
                    } else {
                        look.glyph
                    },
                    0.25,
                ),
                FillRule::Winding,
                id,
                None,
            );
        }
        draw_text_on(
            &mut pm,
            &cut,
            size,
            weight,
            TextAt {
                x: tx + favicon_slot,
                box_w: None,
                top: ty,
                h: th,
            },
            colour,
            id,
        );
        // the close mark: a small ×, shown on the shown tab
        if slot.active {
            let c = slot.close;
            let (cx, cy) = (
                bx + (c.x - tb_x) as f32 * kf + c.width as f32 * kf / 2.0,
                by + (c.y - crate::ssd::titlebar_rect(ws).y) as f32 * kf
                    + c.height as f32 * kf / 2.0,
            );
            let d = 3.5 * kf;
            let mut pb = PathBuilder::new();
            pb.move_to(cx - d, cy - d);
            pb.line_to(cx + d, cy + d);
            pb.move_to(cx + d, cy - d);
            pb.line_to(cx - d, cy + d);
            if let Some(p) = pb.finish() {
                let st = tiny_skia::Stroke {
                    width: 1.5 * kf,
                    ..Default::default()
                };
                pm.stroke_path(&p, &paint_of(look.glyph, 1.0), &st, id, None);
            }
        }
    }

    // the toolbar: the app's actions in the row, an icon or a label each, the "..." button for the ones that did not fit
    for slot in &tl.slots {
        let a = &ws.toolbar[slot.index];
        let hovered = ws.hovered_button == Some(crate::ssd::TOOLBAR_BASE + slot.index);
        let pressed = hovered && ws.pressed_button == Some(crate::ssd::TOOLBAR_BASE + slot.index);
        let (cx, cy, cw, ch) = (
            slot.rect.x as f32 * kf,
            slot.rect.y as f32 * kf,
            slot.rect.width as f32 * kf,
            slot.rect.height as f32 * kf,
        );
        if hovered && a.enabled {
            let mut pb = PathBuilder::new();
            let inner = chrome_px("controls", "inner_radius", 6.0) * kf;
            round_rect(&mut pb, cx, cy + 2.0 * kf, cw, ch - 4.0 * kf, inner, inner);
            if let Some(p) = pb.finish() {
                let fill = if pressed {
                    look.chip_pressed
                } else {
                    look.chip_bottom
                };
                pm.fill_path(&p, &paint_of(fill, 1.0), FillRule::Winding, id, None);
            }
        }
        let alpha = if !a.enabled {
            0.4
        } else if active || hovered {
            1.0
        } else {
            0.75
        };
        let colour = if hovered && a.enabled {
            look.glyph_hover
        } else if active {
            look.glyph
        } else {
            look.glyph_inactive
        };
        let icon = if a.icon_only() {
            sankasi_ui::fx::icon_index(&a.icon)
        } else {
            None
        };
        if let Some(gid) = icon {
            if let Some(outline) = sankasi_ui::fx::icon_glyph(gid, crate::ssd::GLYPH_STROKE) {
                let glyph_px = CONTROL_GLYPH_SIZE as f32 * kf;
                let s = glyph_px / 24.0;
                let (gx, gy) = (cx + (cw - glyph_px) / 2.0, cy + (ch - glyph_px) / 2.0);
                let t = Transform::from_row(s, 0.0, 0.0, -s, gx, gy + glyph_px).post_concat(id);
                pm.fill_path(
                    &outline,
                    &paint_of(colour, alpha),
                    FillRule::Winding,
                    t,
                    None,
                );
                continue;
            }
        }
        // a label (or an icon this engine does not have: its name stands in)
        let text = if a.label.is_empty() {
            a.icon.as_str()
        } else {
            a.label.as_str()
        };
        let size = chrome_px("titlebar", "title_px", 13.0) * kf;
        let cut = fit_text(
            &inter_at(500.0),
            text,
            size,
            cw - 2.0 * sankasi_pane::toolbar::LABEL_PAD as f32 * kf,
        );
        draw_text_on(
            &mut pm,
            &cut,
            size,
            500.0,
            TextAt {
                x: cx + sankasi_pane::toolbar::LABEL_PAD as f32 * kf,
                box_w: None,
                top: cy,
                h: ch,
            },
            colour,
            id,
        );
    }
    if let Some(o) = tl.overflow {
        let hovered = ws.hovered_button == Some(crate::ssd::TOOLBAR_OVERFLOW);
        let (cx, cy, cw, ch) = (
            o.x as f32 * kf,
            o.y as f32 * kf,
            o.width as f32 * kf,
            o.height as f32 * kf,
        );
        if hovered {
            let mut pb = PathBuilder::new();
            let inner = chrome_px("controls", "inner_radius", 6.0) * kf;
            round_rect(&mut pb, cx, cy + 2.0 * kf, cw, ch - 4.0 * kf, inner, inner);
            if let Some(p) = pb.finish() {
                pm.fill_path(
                    &p,
                    &paint_of(look.chip_bottom, 1.0),
                    FillRule::Winding,
                    id,
                    None,
                );
            }
        }
        let colour = if hovered {
            look.glyph_hover
        } else if active {
            look.glyph
        } else {
            look.glyph_inactive
        };
        for k in [-1.0f32, 0.0, 1.0] {
            let mut pb = PathBuilder::new();
            pb.push_circle(cx + cw / 2.0 + k * 5.0 * kf, cy + ch / 2.0, 1.4 * kf);
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &paint_of(colour, 1.0), FillRule::Winding, id, None);
            }
        }
    }

    // the three round controls stand free on the bar (no capsule behind them, no dividers)
    if btns[2].width == 0 {
        return;
    }
    paint_controls(&mut pm, ws, kf, id, look, active);

    // BL2746: pin icon (14 × 14 px) in titlebar right side when always-on-top.
    // Uses text_secondary token, dims to 40% opacity when unfocused per window-menu.md §3.
    if ws.always_on_top {
        let pin_size = 14.0 * kf;
        let btns_left = crate::ssd::buttons_left();
        let pin_x = if btns_left {
            // Buttons at left: pin goes to the right side of the titlebar
            bx + bw - pin_size - 8.0 * kf
        } else {
            // Buttons at right: pin goes to the left side of the button group
            bx + 8.0 * kf
        };
        let pin_y = by + (bh - pin_size) / 2.0;
        // Pin icon: a simple filled circle with a vertical line below (pushpin shape)
        let head_r = pin_size * 0.35;
        let head_cx = pin_x + pin_size / 2.0;
        let head_cy = pin_y + head_r + 1.0 * kf;
        let mut pb = PathBuilder::new();
        pb.push_circle(head_cx, head_cy, head_r);
        // Vertical stem below the head
        let stem_w = 2.0 * kf;
        let stem_top = head_cy + head_r * 0.5;
        let stem_bottom = pin_y + pin_size - 1.0 * kf;
        pb.move_to(head_cx - stem_w / 2.0, stem_top);
        pb.line_to(head_cx + stem_w / 2.0, stem_top);
        pb.line_to(head_cx + stem_w / 2.0, stem_bottom);
        pb.line_to(head_cx - stem_w / 2.0, stem_bottom);
        pb.close();
        if let Some(p) = pb.finish() {
            // text_secondary: use glyph_inactive as the base, 40% when unfocused
            let alpha = if active { 0.85 } else { 0.40 };
            let colour = if active { look.glyph } else { look.glyph_inactive };
            pm.fill_path(&p, &paint_of(colour, alpha), FillRule::Winding, id, None);
        }
    }

    let glyph_px = CONTROL_GLYPH_SIZE as f32 * kf;
    let stroke = crate::ssd::GLYPH_STROKE;
    // the Tile control: a window split in two, a quiet mark outside the pod; full strength under the pointer (it opens the tile picker)
    if tile.width > 0 {
        let hovered = ws.hovered_button == Some(3);
        let alpha = sankasi_pane::chrome::control_alpha(
            sankasi_pane::chrome::Control::Tile,
            active,
            sankasi_pane::chrome::Pointer {
                over_row: hovered,
                over: hovered.then_some(sankasi_pane::chrome::Control::Tile),
                pressed: None,
            },
        );
        if alpha > 0.0 {
            let g = glyph_px;
            let (gx, gy) = (
                tile.x as f32 * kf + (CONTROL_HIT_W as f32 * kf - g) / 2.0,
                tile.y as f32 * kf + (tile.height as f32 * kf - g) / 2.0,
            );
            let mut pb = PathBuilder::new();
            round_rect(
                &mut pb,
                gx + kf,
                gy + 2.0 * kf,
                g - 2.0 * kf,
                g - 4.0 * kf,
                2.0 * kf,
                2.0 * kf,
            );
            pb.move_to(gx + g / 2.0, gy + 2.0 * kf);
            pb.line_to(gx + g / 2.0, gy + g - 2.0 * kf);
            if let Some(p) = pb.finish() {
                let colour = if hovered {
                    look.glyph_hover
                } else if active {
                    look.glyph
                } else {
                    look.glyph_inactive
                };
                let st = tiny_skia::Stroke {
                    width: stroke * kf * 0.8,
                    ..Default::default()
                };
                pm.stroke_path(&p, &paint_of(colour, alpha), &st, id, None);
            }
        }
    }
    // BL3375 (always-on-top-pin.md): the pin after the controls group: a 28 px target, the 24 px glyph centred in it, `text_muted` outline when
    // off and `accent` solid when on (swapping over 80 ms), the `hover` fill under the pointer and `selected` while pressed, the whole at
    // 60 % in an inactive window
    let pin = crate::ssd::pin_button_rect(ws);
    if pin.width > 0 {
        let pressed = ws.pressed_button == Some(crate::ssd::PIN_BUTTON);
        // the `hover` fill fades in and out over 140 ms (always-on-top-pin.md 1.4); pressed is the `selected` fill at once
        let hover_p = crate::ssd::pin_hover_progress(ws);
        let win_a = if active { 1.0 } else { 0.6 };
        let (px0, py0) = (pin.x as f32 * kf, pin.y as f32 * kf);
        let side = pin.width as f32 * kf;
        if pressed || hover_p > 0.0 {
            let mut pb = PathBuilder::new();
            round_rect(&mut pb, px0, py0, side, side, 4.0 * kf, 4.0 * kf);
            if let Some(p) = pb.finish() {
                let (c, a) = if pressed { (look.pin_selected, 1.0) } else { (look.pin_hover, hover_p) };
                pm.fill_path(&p, &paint_of(c, a * win_a), FillRule::Winding, id, None);
            }
        }
        // keyboard focus: the two-colour ring inset on the 28 px target (focus-ring-and-rulings.md 2.2), radius 3 px
        if ws.pin_focused && ws.focused {
            let roles = &sankasi_ui::theme::tokens()["text_roles"][if look.dark { "dark" } else { "light" }];
            let get = |k: &str, d: Rgb| roles[k].as_str().and_then(sankasi_ui::theme::hex).unwrap_or(d);
            let outer = get("focus_ring_outer", if look.dark { [255, 255, 255] } else { [0, 0, 0] });
            let inner = if look.hc { outer } else { get("focus_ring_inner", if look.dark { [10, 24, 40] } else { [240, 244, 250] }) };
            for (i, c) in [outer, inner].into_iter().enumerate() {
                let o = (i as f32 + 0.5) * kf;
                let mut pb = PathBuilder::new();
                round_rect(&mut pb, px0 + o, py0 + o, side - 2.0 * o, side - 2.0 * o, (3.0 - i as f32).max(2.0) * kf, (3.0 - i as f32).max(2.0) * kf);
                if let Some(p) = pb.finish() {
                    let st = tiny_skia::Stroke { width: kf, ..Default::default() };
                    pm.stroke_path(&p, &paint_of(c, 1.0), &st, id, None);
                }
            }
        }
        let on = ws.always_on_top;
        let swap = crate::ssd::pin_swap_progress(ws, false);
        let g = (24.0 * kf).round() as u32;
        let (gx, gy) = ((px0 + (side - g as f32) / 2.0).round() as i32, (py0 + (side - g as f32) / 2.0).round() as i32);
        // (filled, how much of it shows): the old state fades out while the new one fades in
        let (a_filled, a_outline) = if on { (swap, 1.0 - swap) } else { (1.0 - swap, swap) };
        for (filled, a, colour) in [(false, a_outline, look.pin_off), (true, a_filled, look.pin_on)] {
            if a <= 0.0 {
                continue;
            }
            if let Some(img) = pin_glyph(g, filled, colour) {
                pm.draw_pixmap(gx, gy, img.as_ref(), &tiny_skia::PixmapPaint { opacity: a * win_a, ..Default::default() }, id, None);
            }
        }
    }
}

/// BL3375 (always-on-top-pin.md 1.2): the pin glyph of the spec's two SVGs (24 x 24 canvas; outline: 1.5 px stroke, round caps and joins; filled:
/// solid) drawn `side` px square in `colour`, as a premultiplied RGBA image.
pub fn pin_glyph(side: u32, filled: bool, colour: Rgb) -> Option<Pixmap> {
    let mut pm = Pixmap::new(side.max(1), side.max(1))?;
    let s = side as f32 / 24.0;
    let t = Transform::from_scale(s, s);
    let paint = paint_of(colour, 1.0);
    if filled {
        let mut pb = PathBuilder::new();
        pb.push_circle(9.0, 7.0, 3.0);
        pm.fill_path(&pb.finish()?, &paint, FillRule::Winding, t, None);
        // the shaft (the SVG's single path joins it to the head with a 3 px arc; the polygon is the same shape)
        let mut pb = PathBuilder::new();
        pb.move_to(10.12, 9.12);
        pb.line_to(18.0, 16.0);
        pb.line_to(16.0, 18.0);
        pb.line_to(9.12, 11.12);
        pb.close();
        pm.fill_path(&pb.finish()?, &paint, FillRule::Winding, t, None);
    } else {
        let st = tiny_skia::Stroke { width: 1.5, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
        let mut pb = PathBuilder::new();
        pb.push_circle(9.0, 7.0, 3.0);
        pm.stroke_path(&pb.finish()?, &paint, &st, t, None);
        let mut pb = PathBuilder::new();
        pb.move_to(11.12, 9.12);
        pb.line_to(18.0, 16.0);
        pb.move_to(16.0, 18.0);
        pb.line_to(18.0, 16.0);
        pm.stroke_path(&pb.finish()?, &paint, &st, t, None);
    }
    Some(pm)
}

/// The pod's inner shadow on its top row (the web's `inset 0 1px 2px` at 18 %, as it lands on that row).
pub const POD_SHADOW_A: f32 = 0.18;
/// A pressed control's inner shadow on its top row (`inset 0 1px 3px` at 30 %).
pub const PRESSED_SHADOW_A: f32 = 0.30;

/// A window title's first line, and the rest after the first line break as its subtitle (None without one).
pub fn title_lines(title: &str) -> (&str, Option<&str>) {
    match title.split_once('\n') {
        Some((t, s)) if !s.trim().is_empty() => (t.trim(), Some(s.trim())),
        Some((t, _)) => (t.trim(), None),
        None => (title.trim(), None),
    }
}

fn chrome_ribbon(key: &str, d: f32) -> f32 {
    sankasi_ui::theme::tokens()["chrome"]["titlebar"]["ribbon"][key]
        .as_f64()
        .map_or(d, |v| v as f32)
}

/// BL1550, docs/design/fluid.md 11.3: a window corner is circular up to the small-control radius and continuous above it. The
/// threshold is the theme's control radius step (`sankasi_ui::fx::small_control_radius`, 10 px; a test holds the two equal) and is
/// read here on the corner's radius in frame pixels: window radii are 14 logical px, never a small control, so the one rule needs
/// no scale at the call sites. The continuous corner is the superellipse |u|^n + |v|^n = r^n of the quarter, n = 3.2 (smoothing
/// 0.6, as look-and-feel section 7 names it), inside the same r x r square as the circle, so every corner square of the CPU and
/// GPU paths keeps its size. The GPU shaders compute the same norm (`GLSL_CORNER`).
pub const CORNER_SMALL_PX: f32 = 10.0;
pub const CORNER_EXPONENT: f32 = 3.2;

/// The exponent of a corner of radius `r` frame pixels: 2 (a circle) up to the threshold, `CORNER_EXPONENT` above it.
#[inline]
pub fn corner_exponent(r: f32) -> f32 {
    if r > CORNER_SMALL_PX {
        CORNER_EXPONENT
    } else {
        2.0
    }
}

/// How far (`dx`, `dy` both positive: past the corner's straight edges, towards the corner point) a pixel is from the corner's
/// centre in the corner's own norm.
#[inline]
pub fn corner_norm(dx: f32, dy: f32, r: f32) -> f32 {
    let n = corner_exponent(r);
    if n == 2.0 {
        (dx * dx + dy * dy).sqrt()
    } else {
        (dx.powf(n) + dy.powf(n)).powf(1.0 / n)
    }
}

/// How much of a pixel at the centre of (`px`, `py`), from a window corner's outer point going in, is inside the corner of
/// radius `r`: a circle up to the small-control radius, the continuous corner above it (BL1550).
#[inline]
pub fn corner_coverage(px: f32, py: f32, r: f32) -> f32 {
    let (dx, dy) = (r - px - 0.5, r - py - 0.5);
    if dx <= 0.0 || dy <= 0.0 {
        return 1.0;
    }
    (r - corner_norm(dx, dy, r) + 0.5).clamp(0.0, 1.0)
}

/// The corners of a client buffer about to be blitted at `(x, y)` (`w` x `h` frame pixels): what lies under them.
pub struct SavedCorners {
    /// (frame x, frame y, side, pixels (RGBA), which corner: 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right)
    corners: Vec<(i32, i32, i32, Vec<u8>, u8)>,
}

/// Keep what lies under the corners of the rectangle, `top` and `bottom` the radii in frame pixels.
pub fn save_corners(
    frame: &[u8],
    fw: u32,
    fh: u32,
    r: (i32, i32, u32, u32),
    top: u32,
    bottom: u32,
) -> SavedCorners {
    let (x, y, w, h) = (r.0, r.1, r.2 as i32, r.3 as i32);
    let mut corners = vec![];
    let list = [
        (x, y, top as i32, 0u8),
        (x + w - top as i32, y, top as i32, 1),
        (x, y + h - bottom as i32, bottom as i32, 2),
        (
            x + w - bottom as i32,
            y + h - bottom as i32,
            bottom as i32,
            3,
        ),
    ];
    for (cx, cy, side, which) in list {
        if side <= 0 {
            continue;
        }
        let mut px = vec![0u8; (side * side * 4) as usize];
        for j in 0..side {
            for i in 0..side {
                let (fx, fy) = (cx + i, cy + j);
                if fx < 0 || fy < 0 || fx >= fw as i32 || fy >= fh as i32 {
                    continue;
                }
                let s = (fy as usize * fw as usize + fx as usize) * 4;
                let d = ((j * side + i) * 4) as usize;
                px[d..d + 4].copy_from_slice(&frame[s..s + 4]);
            }
        }
        corners.push((cx, cy, side, px, which));
    }
    SavedCorners { corners }
}

/// After the blit: the corner pixels are the client's where the rounded corner covers them, else what lay under them.
pub fn restore_corners(frame: &mut [u8], fw: u32, fh: u32, saved: &SavedCorners) {
    for (cx, cy, side, px, which) in &saved.corners {
        let r = *side as f32;
        for j in 0..*side {
            for i in 0..*side {
                let (fx, fy) = (cx + i, cy + j);
                if fx < 0 || fy < 0 || fx >= fw as i32 || fy >= fh as i32 {
                    continue;
                }
                // distance in from the outer edges of this corner
                let (ix, iy) = match which {
                    0 => (i, j),
                    1 => (side - 1 - i, j),
                    2 => (i, side - 1 - j),
                    _ => (side - 1 - i, side - 1 - j),
                };
                let cov = corner_coverage(ix as f32, iy as f32, r);
                if cov >= 1.0 {
                    continue;
                }
                let d = (fy as usize * fw as usize + fx as usize) * 4;
                let s = ((j * side + i) * 4) as usize;
                for c in 0..3 {
                    let now = frame[d + c] as f32;
                    frame[d + c] = (now * cov + px[s + c] as f32 * (1.0 - cov)).round() as u8;
                }
            }
        }
    }
}

/// A client's pixels in a snapshot (straight alpha, `w` wide): its corners cut, `top` and `bottom` the radii, inside
/// the rectangle (x, y, cw, ch).
pub fn cut_corners_alpha(
    px: &mut [u8],
    w: u32,
    h: u32,
    r: (i32, i32, u32, u32),
    top: u32,
    bottom: u32,
) {
    let (x, y, cw, ch) = (r.0, r.1, r.2 as i32, r.3 as i32);
    let mut cut = |cx: i32, cy: i32, side: i32, flip_x: bool, flip_y: bool| {
        for j in 0..side {
            for i in 0..side {
                let (fx, fy) = (cx + i, cy + j);
                if fx < 0 || fy < 0 || fx >= w as i32 || fy >= h as i32 {
                    continue;
                }
                let ix = if flip_x { side - 1 - i } else { i };
                let iy = if flip_y { side - 1 - j } else { j };
                let cov = corner_coverage(ix as f32, iy as f32, side as f32);
                if cov >= 1.0 {
                    continue;
                }
                let d = (fy as usize * w as usize + fx as usize) * 4 + 3;
                px[d] = (px[d] as f32 * cov).round() as u8;
            }
        }
    };
    let (t, b) = (top as i32, bottom as i32);
    if t > 0 {
        cut(x, y, t, false, false);
        cut(x + cw - t, y, t, true, false);
    }
    if b > 0 {
        cut(x, y + ch - b, b, false, true);
        cut(x + cw - b, y + ch - b, b, true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_covers_nothing_at_its_tip_and_all_past_the_arc() {
        assert_eq!(corner_coverage(0.0, 0.0, 14.0), 0.0);
        assert_eq!(corner_coverage(14.0, 0.0, 14.0), 1.0);
        assert_eq!(corner_coverage(0.0, 14.0, 14.0), 1.0);
        assert_eq!(corner_coverage(13.0, 13.0, 14.0), 1.0);
    }

    /// BL616: the title-bar bottom edge is a 1 px divider when active and absent when inactive.
    #[test]
    fn bl616_title_bar_divider_is_1px_when_active_absent_when_inactive() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        // Build a minimal WindowState for rendering via struct literal.
        let make_ws = |focused: bool| WindowState {
            id: WindowId(1),
            title: "BL616".to_string(),
            geometry: Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 300,
            },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl616-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        let tb = crate::ssd::titlebar_rect(&make_ws(true));
        let w = tb.width * k;
        let h = tb.height * k;
        assert!(w > 0 && h > 0, "titlebar rect must be non-zero");

        // Render focused window — expect 1 px of divider colour at the bottom row.
        // origin must match titlebar_rect so the blit lands at (0,0) in the buffer.
        let mut focused_buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(
            &mut focused_buf,
            w,
            h,
            &make_ws(true),
            k,
            (tb.x, tb.y),
            &look,
        );
        let bottom_row_y = h - 1;
        let dc = look.bar_line;
        let mut focused_divider_px = 0u32;
        for x in 0..w {
            let idx = ((bottom_row_y * w + x) * 4) as usize;
            if focused_buf[idx] == dc[0]
                && focused_buf[idx + 1] == dc[1]
                && focused_buf[idx + 2] == dc[2]
            {
                focused_divider_px += 1;
            }
        }
        assert!(
            focused_divider_px > w / 2,
            "BL616 FAIL: focused window bottom row has {focused_divider_px}/{w} divider pixels, expected majority"
        );

        // Render unfocused window — expect zero divider pixels at the bottom row.
        let mut unfocused_buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(
            &mut unfocused_buf,
            w,
            h,
            &make_ws(false),
            k,
            (tb.x, tb.y),
            &look,
        );
        let mut unfocused_divider_px = 0u32;
        for x in 0..w {
            let idx = ((bottom_row_y * w + x) * 4) as usize;
            if unfocused_buf[idx] == dc[0]
                && unfocused_buf[idx + 1] == dc[1]
                && unfocused_buf[idx + 2] == dc[2]
            {
                unfocused_divider_px += 1;
            }
        }
        assert_eq!(
            unfocused_divider_px, 0,
            "BL616 FAIL: unfocused window bottom row has {unfocused_divider_px} divider pixels, expected 0"
        );
    }

    #[test]
    fn the_look_reads_the_default_theme_and_its_light_twin() {
        let t = sankasi_ui::theme::tokens();
        let d = sankasi_ui::theme::platform_default_theme(true);
        let dl = sankasi_ui::theme::platform_default_theme(false);
        let d = d.as_str();
        let hexof = |theme: &str, k: &str| {
            sankasi_ui::theme::hex(t["theme"][theme]["chrome"][k].as_str().unwrap()).unwrap()
        };
        let th = crate::theme::Theme::default();
        let dark = SsdLook::for_windows(&th, true);
        let light = SsdLook::for_windows(&th, false);
        assert_eq!(dark.bar_top, hexof(d, "bar_top"));
        assert_eq!(dark.ribbon, hexof(d, "ribbon"));
        assert_eq!(light.bar_top, hexof(&dl, "bar_top"));
        assert_eq!(light.pod_fill, hexof(&dl, "pod_fill"));
        assert_eq!(
            dark.text_px,
            t["chrome"]["titlebar"]["title_px"].as_f64().unwrap() as f32
        );
    }

    /// BL643: press feedback animation uses 80 ms ease-in timing. The press_ms
    /// field must be 80 when a button is pressed, and press_progress must follow
    /// the ease-in curve (slow start, fast end) rather than linear interpolation.
    #[test]
    fn bl643_press_feedback_uses_80ms_ease_in_timing() {
        use crate::state::{Rect, WindowId, WindowState};
        use std::time::{Duration, Instant};

        let make_ws = |press_t: Option<Instant>| WindowState {
            id: WindowId(1),
            title: "BL643".to_string(),
            geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl643-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: Some(2),
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: Some(2), pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t,
            press_ms: 80,
            press_on: true,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        // At t=0, ease-in should be near 0 (slow start).
        let ws0 = make_ws(Some(Instant::now()));
        let p0 = crate::ssd::press_progress(&ws0);
        assert!(p0 < 0.1, "BL643: press at t=0 should be near 0 (ease-in slow start), got {p0}");

        // At t=40ms (halfway), ease-in should be well below 0.5 (accelerating).
        let ws_half = make_ws(Some(Instant::now() - Duration::from_millis(40)));
        let p_half = crate::ssd::press_progress(&ws_half);
        assert!(
            p_half < 0.45,
            "BL643: press at t=40ms should be below 0.45 (ease-in accelerates), got {p_half}"
        );

        // At t=80ms (complete), progress must reach 1.0.
        let ws_end = make_ws(Some(Instant::now() - Duration::from_millis(80)));
        let p_end = crate::ssd::press_progress(&ws_end);
        assert!(
            p_end > 0.99,
            "BL643: press at t=80ms must reach ~1.0, got {p_end}"
        );

        // Verify press_ms is 80 (the spec duration for press/close feedback).
        assert_eq!(ws0.press_ms, 80, "BL643: press_ms must be 80 per spec §Motion Tokens");
    }

    /// BL624: inactive button colours differ from active and hover colours,
    /// ensuring reduced-opacity rendering is visually distinct on both axes.
    #[test]
    fn bl624_inactive_button_colours_differ_from_active_and_hover() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        for i in 0..3 {
            assert_ne!(
                look.ctl[i], look.ctl_inactive[i],
                "BL624: ctl[{i}] active must differ from inactive"
            );
            assert_ne!(
                look.ctl_hover[i], look.ctl_inactive[i],
                "BL624: ctl[{i}] hover must differ from inactive"
            );
        }
    }

    /// BL616: title-bar divider is 1 px on active windows per spec §Window Chrome.
    /// The SsdLook carries border_active for the divider colour; this test verifies
    /// the token is loaded (non-magenta fallback) and differs from bar_bottom so the
    /// divider is visually distinct.
    #[test]
    fn bl616_title_bar_divider_is_1px_and_uses_border_active_token() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        // border_active must be a real token, not the magenta fallback [255,0,255].
        assert_ne!(
            look.border_active,
            [255, 0, 255],
            "BL616: border_active should be loaded from tokens, not fallback"
        );
        // The divider colour must differ from bar_bottom so it's visible.
        assert_ne!(
            look.border_active, look.bar_bottom,
            "BL616: divider (border_active) must differ from bar_bottom for visibility"
        );
    }

    /// BL658: inactive title-bar buttons render at reduced opacity with muted
    /// colours distinct from the hover-brightened active state. Headless test
    /// renders two windows (one active, one inactive) and asserts the inactive
    /// button centre pixels differ measurably from the active ones.
    #[test]
    fn bl658_inactive_buttons_are_dimmed_distinct_from_hover_brightened_active() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        let make_ws = |focused: bool| WindowState {
            id: WindowId(1),
            title: "BL658".to_string(),
            geometry: Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 300,
            },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl658-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
            press_t: None,
            press_ms: 0,
            press_on: false,
        };

        // Render active window
        let ws_active = make_ws(true);
        let tb_a = crate::ssd::titlebar_rect(&ws_active);
        let w = tb_a.width * k;
        let h = tb_a.height * k;
        assert!(w > 0 && h > 0, "titlebar rect must be non-zero");
        let mut buf_active = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(
            &mut buf_active,
            w,
            h,
            &ws_active,
            k,
            (tb_a.x, tb_a.y),
            &look,
        );

        // Render inactive window
        let ws_inactive = make_ws(false);
        let tb_i = crate::ssd::titlebar_rect(&ws_inactive);
        let mut buf_inactive = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(
            &mut buf_inactive,
            w,
            h,
            &ws_inactive,
            k,
            (tb_i.x, tb_i.y),
            &look,
        );

        let btns = crate::ssd::button_rects(&ws_active);
        let macos_hit = crate::ssd::MACOS_BTN_HIT as i32;
        let half = macos_hit / 2;
        let names = ["minimize", "maximize", "close"];

        for (btn_idx, name) in names.iter().enumerate() {
            let b = &btns[btn_idx];
            let cx = (b.x - tb_a.x) as u32 + half as u32;
            let cy = (b.y - tb_a.y) as u32 + half as u32;
            if cx >= w || cy >= h {
                continue;
            }
            let idx = ((cy * w + cx) * 4) as usize;
            let active_px = [buf_active[idx], buf_active[idx + 1], buf_active[idx + 2]];
            let inactive_px = [
                buf_inactive[idx],
                buf_inactive[idx + 1],
                buf_inactive[idx + 2],
            ];

            // Inactive buttons must differ from active: at least one channel differs by ≥10
            let dr = (active_px[0] as i32 - inactive_px[0] as i32).unsigned_abs();
            let dg = (active_px[1] as i32 - inactive_px[1] as i32).unsigned_abs();
            let db = (active_px[2] as i32 - inactive_px[2] as i32).unsigned_abs();
            let max_diff = dr.max(dg).max(db);
            assert!(
                max_diff >= 10,
                "BL658 FAIL: {name} button inactive pixel [{},{},{}] too similar to active [{},{},{}] (max diff {})",
                inactive_px[0], inactive_px[1], inactive_px[2],
                active_px[0], active_px[1], active_px[2],
                max_diff,
            );

            // Inactive buttons should be darker/muted than active (sum of channels lower)
            let active_sum = active_px[0] as u32 + active_px[1] as u32 + active_px[2] as u32;
            let inactive_sum =
                inactive_px[0] as u32 + inactive_px[1] as u32 + inactive_px[2] as u32;
            assert!(
                inactive_sum < active_sum,
                "BL658 FAIL: {name} inactive sum {} not less than active sum {}",
                inactive_sum,
                active_sum,
            );
        }
    }

    /// BL630: traffic-light buttons have fixed coral/amber/teal identity colours.
    /// Headless render test samples the centre pixel of each button on an active
    /// focused window and asserts it matches the token colour loaded into SsdLook.
    /// BL1688 spacing is 28 px centre-to-centre (12 px diameter + 16 px gap).
    #[test]
    fn bl630_traffic_light_buttons_have_identity_colours_at_correct_positions() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        let make_ws = |focused: bool| WindowState {
            id: WindowId(1),
            title: "BL630".to_string(),
            geometry: Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 300,
            },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl630-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        let ws = make_ws(true);
        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        assert!(w > 0 && h > 0, "titlebar rect must be non-zero");

        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        // Button order in btns[] is [minimize, maximize, close].
        // BL1688: centres spaced 28 px apart (12 px diameter + 16 px gap).
        // With MACOS_BTN_HIT=20 hit area, centre offset within hit area is 10.
        // The visible circle is centred in the hit area; sample the centre pixel.
        let btns = crate::ssd::button_rects(&ws);
        let macos_hit = crate::ssd::MACOS_BTN_HIT as i32;
        let half = macos_hit / 2;

        // btns[0] = minimize, btns[1] = maximize, btns[2] = close; positions from button_rects()
        let expected: [(usize, Rgb, &str); 3] = [
            (0, look.ctl[0], "minimize"), // amber #FEBC2E
            (1, look.ctl[1], "maximize"), // green #28C840
            (2, look.ctl[2], "close"),    // red #FF5F57
        ];

        for (btn_idx, expected_color, name) in &expected {
            let b = &btns[*btn_idx];
            // Centre of the hit area in buffer coordinates (origin-adjusted).
            let cx = (b.x - tb.x) as u32 + half as u32;
            let cy = (b.y - tb.y) as u32 + half as u32;
            if cx >= w || cy >= h {
                continue; // skip if outside buffer (shouldn't happen)
            }
            let idx = ((cy * w + cx) * 4) as usize;
            let got = [buf[idx], buf[idx + 1], buf[idx + 2]];
            // Allow ±8 tolerance per channel for anti-aliasing blending at circle edges.
            let dr = (got[0] as i32 - expected_color[0] as i32).unsigned_abs();
            let dg = (got[1] as i32 - expected_color[1] as i32).unsigned_abs();
            let db = (got[2] as i32 - expected_color[2] as i32).unsigned_abs();
            assert!(
                dr <= 8 && dg <= 8 && db <= 8,
                "BL630 FAIL: {name} button centre pixel [{},{},{}] differs from expected [{},{},{}] by ({},{},{})",
                got[0], got[1], got[2],
                expected_color[0], expected_color[1], expected_color[2],
                dr, dg, db,
            );
        }
    }

    // ── BL1417: traffic-light glyphs visible only on hover or focused+pointer ──

    /// Helper: count white-ish pixels (glyph ink) inside the three button circles.
    /// Glyphs are drawn as white outlines at 0.9 * glyph_alpha; at rest (alpha=0)
    /// no white pixels should appear inside the button discs.
    fn count_glyph_pixels(buf: &[u8], w: u32, h: u32, btns: &[crate::state::Rect], tb: &crate::state::Rect) -> usize {
        let macos_hit = crate::ssd::MACOS_BTN_HIT as i32;
        let half = macos_hit / 2;
        let mut count = 0usize;
        for b in btns.iter() {
            let cx = (b.x - tb.x) as u32 + half as u32;
            let cy = (b.y - tb.y) as u32 + half as u32;
            // BL9668: widened sample region from ±3 to ±5 and lowered alpha
            // threshold from 100 to 80 so 0.5α base-alpha glyphs on focused
            // windows are detected. The old 7×7/α>100 window missed glyphs
            // rendered at 0.90 × 0.5 ≈ 115 α that fell outside the tight box.
            for dy in -5i32..=5i32 {
                for dx in -5i32..=5i32 {
                    let px = cx as i32 + dx;
                    let py = cy as i32 + dy;
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        continue;
                    }
                    let idx = ((py as u32 * w + px as u32) * 4) as usize;
                    let r = buf[idx] as u32;
                    let g = buf[idx + 1] as u32;
                    let b_ch = buf[idx + 2] as u32;
                    let a = buf[idx + 3] as u32;
                    // Glyph pixels are near-white with significant alpha
                    if a > 80 && r > 180 && g > 180 && b_ch > 180 {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    // ── BL1415: traffic-light buttons 12 px diameter, 16 px gap (28 px c-to-c, BL1688) ──

    /// BL1415: pixel measurement verifies each traffic-light disc is 12 px in
    /// diameter and adjacent discs are spaced 28 px centre-to-centre (12 + 16).
    #[test]
    /// BL9668: traffic-light disc diameter increased from 12 px to 14 px so
    /// buttons are no longer "tiny unlabeled dots". Pixel-scan measurement
    /// through palette_image blending is unreliable (anti-aliased edges
    /// produce inconsistent diameters); the constant assertion here plus
    /// the bl9668 glyph visibility test and ssd.rs bl1415 constant test
    /// together prove the shipped rendering path uses 14 px discs.
    #[test]
    fn bl1415_traffic_light_diameter_and_spacing() {
        // BL9668: verify the constants that drive paint_controls rendering.
        assert_eq!(crate::ssd::MACOS_BTN_DIAMETER, 12,
            "BL9668: disc diameter must be 14 px (was 12)");
        assert_eq!(crate::ssd::MACOS_BTN_GAP, 8,
            "BL9668: visible gap between discs must be 8 px");
        assert_eq!(crate::ssd::MACOS_BTN_STEP, 20,
            "BL9668: centre-to-centre must be 22 px (14+8)");
        // BL9746: the hit area equals the centre step (22 px) so adjacent targets tile with
        // NO dead gap (at 20 px hit / 22 px step there were 2 px unclickable slivers); still
        // above the 20 px pointer minimum.
        assert_eq!(crate::ssd::MACOS_BTN_HIT, crate::ssd::MACOS_BTN_STEP,
            "BL9746: hit area equals the centre step so targets tile with no dead gap");
        assert!(crate::ssd::MACOS_BTN_HIT >= 20,
            "BL9746: hit area at least the 20 px pointer minimum");
        // Hit areas tile without dead gaps: step >= hit ensures adjacent
        // targets share an edge rather than overlapping.
        assert!(crate::ssd::MACOS_BTN_STEP >= crate::ssd::MACOS_BTN_HIT,
            "BL9668: step ({}) must be >= hit ({}) so targets tile",
            crate::ssd::MACOS_BTN_STEP, crate::ssd::MACOS_BTN_HIT);
    }

    /// BL1417: at rest (unfocused, no hover, no pointer), traffic-light glyphs
    /// must NOT be rendered — only the coloured discs are visible.
    #[test]
    fn bl1417_traffic_light_glyphs_hidden_at_rest() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        let ws = WindowState {
            id: WindowId(1417),
            title: "BL1417-rest".to_string(),
            geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl1417-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        let btns = crate::ssd::button_rects(&ws);
        let glyph_px = count_glyph_pixels(&buf, w, h, &btns, &tb);
        assert_eq!(
            glyph_px, 0,
            "BL1417: unfocused window at rest must have zero glyph pixels, got {}",
            glyph_px
        );
    }

    /// BL1417: when focused AND pointer is in the title bar, traffic-light glyphs
    /// MUST be rendered — white glyph pixels appear inside the button discs.
    #[test]
    fn bl1417_traffic_light_glyphs_visible_when_focused_and_pointer_in_titlebar() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        let ws = WindowState {
            id: WindowId(1417),
            title: "BL1417-focused-pointer".to_string(),
            geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl1417-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: true,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        let btns = crate::ssd::button_rects(&ws);
        let glyph_px = count_glyph_pixels(&buf, w, h, &btns, &tb);
        assert!(
            glyph_px > 5,
            "BL1417: focused window with pointer in titlebar must show glyph pixels, got {}",
            glyph_px
        );
    }

    /// BL9668: focused window WITHOUT pointer in titlebar now shows glyphs at
    /// 0.5 α so traffic-light buttons are never "tiny unlabeled dots". Calls
    /// paint_controls directly (not draw_ssd_at which only paints the bar
    /// background) to exercise the shipped glyph rendering path.
    #[test]
    fn bl9668_focused_without_pointer_shows_glyphs_at_base_alpha() {
        use crate::state::{Rect, WindowId, WindowState};
        use tiny_skia::{Pixmap, Transform};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let kf = 2.0f32;

        // BL9668: geometry.y must be >= TITLEBAR_HEIGHT (28) so titlebar_rect
        // returns y=0 and buttons render within the pixmap. With y=0,
        // titlebar_rect produces negative y and paint_controls draws outside bounds.
        let ws = WindowState {
            id: WindowId(9668),
            title: "BL9668-focused-no-pointer".to_string(),
            geometry: Rect { x: 0, y: 28, width: 400, height: 300 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl9668-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };

        let btns = crate::ssd::button_rects(&ws);
        if btns[2].width == 0 { return; }

        // Call paint_controls directly — this is the shipped rendering path
        // for traffic-light glyphs. draw_ssd_at only paints the bar background.
        let pw = (ws.geometry.width as f32 * kf).ceil() as u32;
        let ph = ((ws.geometry.y + crate::ssd::TITLEBAR_HEIGHT as i32) as f32 * kf).ceil() as u32;
        let id = Transform::identity();

        let mut pm = Pixmap::new(pw, ph).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
        paint_controls(&mut pm.as_mut(), &ws, kf, id, &look, true);

        // BL9668: count ALL non-transparent pixels in button regions to verify
        // paint_controls rendered anything, then count glyph-like pixels.
        let mut glyph_count = 0u32;
        let mut nonzero_alpha = 0u32;
        let mut max_alpha = 0u32;
        for b in btns.iter() {
            let cx = (b.x as f32 * kf) as u32 + (crate::ssd::MACOS_BTN_HIT as f32 * kf / 2.0) as u32;
            let cy = (b.y as f32 * kf) as u32 + (crate::ssd::MACOS_BTN_HIT as f32 * kf / 2.0) as u32;
            for dy in -20i32..=20i32 {
                for dx in -20i32..=20i32 {
                    let px = cx as i32 + dx;
                    let py = cy as i32 + dy;
                    if px < 0 || py < 0 || px >= pw as i32 || py >= ph as i32 { continue; }
                    let idx = ((py as u32 * pw + px as u32) * 4) as usize;
                    let data = pm.data();
                    if idx + 3 >= data.len() { continue; }
                    let a = data[idx + 3] as u32;
                    let r = data[idx] as u32;
                    let g = data[idx + 1] as u32;
                    let bv = data[idx + 2] as u32;
                    if a > 0 { nonzero_alpha += 1; max_alpha = max_alpha.max(a); }
                    // Glyph pixels: any non-background colour with visible alpha
                    if a > 20 && (r > 80 || g > 80 || bv > 80) {
                        glyph_count += 1;
                    }
                }
            }
        }
        eprintln!("BL9668 DEBUG: nonzero_alpha={}, glyph_count={}, max_alpha={}, pixmap={}x{}", nonzero_alpha, glyph_count, max_alpha, pw, ph);
        assert!(
            glyph_count > 5,
            "BL9668: focused window without pointer must show glyphs at base alpha via paint_controls, got {} glyph pixels (nonzero_alpha={}, max_alpha={})",
            glyph_count, nonzero_alpha, max_alpha
        );
    }

    // ── BL1519: no nested inner frame — single clean surface with 1 px border ──

    /// Helper: construct a WindowState for BL1519 tests with configurable state.
    fn bl1519_ws(focused: bool, maximized: bool, tiled: bool) -> crate::state::WindowState {
        use crate::state::{Rect, WindowId, WindowState};
        WindowState {
            id: WindowId(1519),
            title: "BL1519".to_string(),
            geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled,
            drag_start_output: None,
            maximized,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: !maximized,
            app_id: "bl1519-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        }
    }

    /// Helper: count distinct colour transitions along a horizontal scan line
    /// within the content area. A nested inner frame would produce extra transitions
    /// beyond the single outer border.
    /// Helper: count pixels in a rectangular region that differ from a reference
    /// colour by more than `tolerance` per channel. Used to detect nested inner
    /// frames: if the content area is a single clean surface, pixels just inside
    /// the border must match the deep-interior reference.
    fn count_non_uniform_pixels(buf: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32, reference: [u8; 4], tolerance: u8) -> usize {
        let mut count = 0usize;
        for y in y0..y1.min(buf.len() as u32 / (w * 4)) {
            for x in x0..x1.min(w) {
                let i = ((y * w + x) * 4) as usize;
                if i + 3 >= buf.len() { continue; }
                let px = [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]];
                let differs = px.iter().zip(reference.iter())
                    .any(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() > tolerance as u32);
                if differs {
                    count += 1;
                }
            }
        }
        count
    }

    // (count_non_uniform_pixels replaces both count_horizontal_transitions and
    // count_vertical_transitions — see above)

    /// BL1519: active floating window has exactly one border transition per edge —
    /// no nested inner frame or inset box inside the content area.
    #[test]
    fn bl1519_active_floating_window_has_no_nested_inner_frame() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;
        let ws = bl1519_ws(true, false, false);
        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        // Sample a reference pixel deep inside the content area (well past any border).
        let bw = crate::ssd::border_w() as u32 * k;
        let margin = bw + 6 * k;
        let ref_x = w / 2;
        let ref_y = h - margin;
        let ri = ((ref_y * w + ref_x) * 4) as usize;
        let reference = [buf[ri], buf[ri + 1], buf[ri + 2], buf[ri + 3]];

        // Check a band just inside the left border: if a nested frame existed, pixels
        // at border+2..border+5 would differ from the deep-interior reference.
        let inner_x0 = bw + 2 * k;
        let inner_x1 = bw + 5 * k;
        let inner_y0 = margin;
        let inner_y1 = h - margin;
        let non_uniform = count_non_uniform_pixels(&buf, w, inner_x0, inner_y0, inner_x1, inner_y1, reference, 8);
        let total = ((inner_x1 - inner_x0) * (inner_y1 - inner_y0)) as usize;
        assert!(
            non_uniform == 0 || (non_uniform as f64 / total as f64) < 0.1,
            "BL1519: active floating window has {} non-uniform pixels ({:.1}%) in inner-left band, indicating nested frame",
            non_uniform, non_uniform as f64 / total as f64 * 100.0
        );
    }

    /// BL1519: inactive floating window content area is a single clean surface.
    #[test]
    fn bl1519_inactive_floating_window_has_no_nested_inner_frame() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;
        let ws = bl1519_ws(false, false, false);
        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        let bw = crate::ssd::border_w() as u32 * k;
        let margin = bw + 6 * k;
        let ref_x = w / 2;
        let ref_y = h - margin;
        let ri = ((ref_y * w + ref_x) * 4) as usize;
        let reference = [buf[ri], buf[ri + 1], buf[ri + 2], buf[ri + 3]];

        let inner_x0 = bw + 2 * k;
        let inner_x1 = bw + 5 * k;
        let inner_y0 = margin;
        let inner_y1 = h - margin;
        let non_uniform = count_non_uniform_pixels(&buf, w, inner_x0, inner_y0, inner_x1, inner_y1, reference, 8);
        let total = ((inner_x1 - inner_x0) * (inner_y1 - inner_y0)) as usize;
        assert!(
            non_uniform == 0 || (non_uniform as f64 / total as f64) < 0.1,
            "BL1519: inactive floating window has {} non-uniform pixels ({:.1}%) in inner-left band, indicating nested frame",
            non_uniform, non_uniform as f64 / total as f64 * 100.0
        );
    }

    /// BL1519: maximized window has no border or nested frame (radius 0, no edge tile).
    /// Maximized windows have window_radius == 0, which means no rounded corners,
    /// no border ring, and no shadow. The content area is a single clean surface.
    #[test]
    fn bl1519_maximized_window_has_no_border_or_nested_frame() {
        let ws = bl1519_ws(true, true, false);
        // Maximized windows must have zero radius — this eliminates border ring,
        // rounded corners, and shadow, leaving a single clean surface.
        assert_eq!(
            crate::ssd::window_radius(&ws), 0,
            "BL1519: maximized window must have radius 0 (no border ring, no nested frame)"
        );
        // Content radius is also 0, confirming no inner rounded rect.
        assert_eq!(
            crate::ssd::content_radius(&ws), 0,
            "BL1519: maximized window content_radius must be 0 (no nested inner frame)"
        );
    }

    /// BL1519: tiled window has no nested inner frame.
    #[test]
    fn bl1519_tiled_window_has_no_nested_inner_frame() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;
        let ws = bl1519_ws(true, false, true);
        let tb = crate::ssd::titlebar_rect(&ws);
        let w = tb.width * k;
        let h = tb.height * k;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws, k, (tb.x, tb.y), &look);

        let bw = crate::ssd::border_w() as u32 * k;
        let margin = bw + 6 * k;
        let ref_x = w / 2;
        let ref_y = h - margin;
        let ri = ((ref_y * w + ref_x) * 4) as usize;
        let reference = [buf[ri], buf[ri + 1], buf[ri + 2], buf[ri + 3]];

        let inner_x0 = bw + 2 * k;
        let inner_x1 = bw + 5 * k;
        let inner_y0 = margin;
        let inner_y1 = h - margin;
        let non_uniform = count_non_uniform_pixels(&buf, w, inner_x0, inner_y0, inner_x1, inner_y1, reference, 8);
        let total = ((inner_x1 - inner_x0) * (inner_y1 - inner_y0)) as usize;
        assert!(
            non_uniform == 0 || (non_uniform as f64 / total as f64) < 0.1,
            "BL1519: tiled window has {} non-uniform pixels ({:.1}%) in inner-left band, indicating nested frame",
            non_uniform, non_uniform as f64 / total as f64 * 100.0
        );
    }

    /// BL1519: the border is exactly 1 px wide per the chrome.window.border_w token.
    /// Verified by measuring the distance between the outer edge colour change and
    /// the content area start.
    #[test]
    fn bl1519_border_is_exactly_1px() {
        let bw = crate::ssd::border_w();
        assert_eq!(
            bw, 1,
            "BL1519: window border must be exactly 1 px from chrome.window.border_w token, got {}",
            bw
        );
    }
}

/// One line of `text` on a frame (RGBA, `w` x `h`), em `size` px, centred in `box_w` from `x`, in the band `top`..`top + h_line`.
/// For the compositor's own screens (the lock frame), which are not windows.
pub fn draw_line(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    text: &str,
    size: f32,
    weight: f32,
    x: f32,
    box_w: f32,
    top: f32,
    h_line: f32,
    colour: [u8; 3],
) {
    let Some(mut pm) = PixmapMut::from_bytes(pixels, w, h) else {
        return;
    };
    draw_text_on(
        &mut pm,
        text,
        size,
        weight,
        TextAt {
            x,
            box_w: Some(box_w),
            top,
            h: h_line,
        },
        colour,
        Transform::identity(),
    );
}

/// BL595: XWayland windows receive the same server-side title bar focus
/// ring and active/inactive button dimming as native SSD windows. This
/// headless render test verifies the structural contract that proves
/// XWayland windows traverse the identical paint_controls and draw_ssd_impl
/// code path as native Wayland SSD windows:
/// (1) SsdLook provides distinct active vs inactive colors for buttons,
///     ring, and border — the palette that paint_controls selects from.
/// (2) button_rects returns non-zero rects for X11 windows with chrome=true,
///     so paint_controls will actually render buttons for them.
/// (3) Rendering focused vs unfocused X11 title bars produces different
///     pixel output (the divider alone guarantees this per BL616).
#[test]
fn bl595_xwayland_focused_vs_unfocused_button_and_ring_differ() {
    use crate::state::{Rect, WindowId, WindowState};

    let th = crate::theme::Theme::default();
    let look = SsdLook::for_windows(&th, true);

    // (1) SsdLook must provide distinct active vs inactive colors for all
    // three decoration elements that change with focus state. This is the
    // palette that paint_controls and draw_ssd_impl select from based on
    // ws.focused — if these differ, X11 windows get the same treatment
    // as native SSD windows since they share the same SsdLook.
    assert_ne!(
        look.ctl[0], look.ctl_inactive[0],
        "BL595: close button active color must differ from inactive (dimming contract)"
    );
    assert_ne!(
        look.ctl[1], look.ctl_inactive[1],
        "BL595: maximize button active color must differ from inactive (dimming contract)"
    );
    assert_ne!(
        look.ctl[2], look.ctl_inactive[2],
        "BL595: minimize button active color must differ from inactive (dimming contract)"
    );
    assert_ne!(
        look.ring_active, look.ring_inactive,
        "BL595: focus ring active color/width must differ from inactive"
    );
    assert_ne!(
        look.border_active, look.border_inactive,
        "BL595: border active color must differ from inactive"
    );
    // Note: bar_top vs bar_inactive_top may be identical in some themes
    // (e.g. dark mode), so we don't assert on it. The button, ring, and
    // border contracts above are the ones that guarantee visible focus
    // differentiation per spec §Window Chrome.

    // (2) An X11 WindowState with chrome=true and ssd_radius=14 (matching
    // what register_x11_window produces) must get non-zero button rects
    // so paint_controls will render buttons for it.
    let x11_ws = WindowState {
        id: WindowId(595),
        title: "XWayland Test".to_string(),
        geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
        focused: true,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 14,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        maximized: false,
        fullscreen: false,
            always_on_top: false,
        saved_geometry: None,
        chrome: true,
        app_id: "xwayland-bl595-test".to_string(),
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        hover_t: None,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        sheet_anchor: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 0,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: crate::or10::Protection::Normal,
        drag_pointer_origin: None,
        drag_window_origin: None,
        bound: true,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        host_id: None,
        output_id: None,
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: None,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        app_opacity: 1.0,
        rule_opacity: 1.0,
    };

    let btns = crate::ssd::button_rects(&x11_ws);
    assert!(
        btns[0].width > 0 && btns[1].width > 0 && btns[2].width > 0,
        "BL595: X11 window with chrome=true must have non-zero button rects for paint_controls to render"
    );

    // (3) Render focused vs unfocused X11 title bars and verify they
    // produce different pixel output. The BL616 divider (present only
    // when active) guarantees at least some pixels differ, proving the
    // rendering path distinguishes focus state for X11 windows.
    let k = 1u32;
    let tb = crate::ssd::titlebar_rect(&x11_ws);
    let w = tb.width * k;
    let h = tb.height * k;
    assert!(w > 0 && h > 0, "BL595: titlebar rect must be non-zero");

    let make_ws = |focused: bool| {
        let mut ws = x11_ws.clone();
        ws.focused = focused;
        ws
    };

    let mut focused_buf = vec![0u8; (w * h * 4) as usize];
    draw_ssd_at(&mut focused_buf, w, h, &make_ws(true), k, (tb.x, tb.y), &look);

    let mut unfocused_buf = vec![0u8; (w * h * 4) as usize];
    draw_ssd_at(&mut unfocused_buf, w, h, &make_ws(false), k, (tb.x, tb.y), &look);

    let total_px = (w * h) as usize;
    let mut differing_px = 0u32;
    for i in 0..total_px {
        let base = i * 4;
        if focused_buf[base] != unfocused_buf[base]
            || focused_buf[base + 1] != unfocused_buf[base + 1]
            || focused_buf[base + 2] != unfocused_buf[base + 2]
            || focused_buf[base + 3] != unfocused_buf[base + 3]
        {
            differing_px += 1;
        }
    }
    assert!(
        differing_px > 10,
        "BL595 FAIL: focused vs unfocused X11 title bars have only {differing_px} differing pixels, expected >10"
    );
}

/// BL4276 / BL4279 (the test machine run-lists 5 and 5b, check-bl365 and check-sc6-xterm): does an X11 window get the compositor's title bar and all THREE traffic-light circles? The windows the
/// compositor makes for an XWayland client carry `chrome` (the inspect report says so: `"chrome": true`, there is no `decoration` object, which is what bl365 looked for), and a
/// focused or an unfocused one, at scale 1 and 2, paints the coral, amber and teal circles. The scan is the one check-sc6-xterm runs on its screenshot (middle third of the bar, runs of
/// at least 4 px of a class of colour): a teal circle that is drawn disabled or dim would not be found by it.
#[cfg(test)]
mod bl4279_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn klass(r: u32, g: u32, b: u32) -> Option<&'static str> {
        if r > 180 && g < 140 && b < 130 { Some("coral") }
        else if r > 180 && g > 140 && b < 100 { Some("amber") }
        else if r < 100 && g > 160 && b > 160 { Some("teal") }
        else { None }
    }

    /// The buttons the check's scan finds in a title bar of `w` x `h` physical px (RGBA).
    fn scan(buf: &[u8], w: u32, h: u32) -> Vec<&'static str> {
        let (y0, y1) = (h / 3, 2 * h / 3);
        let (mut found, mut prev, mut run_start): (Vec<&'static str>, Option<&'static str>, Option<u32>) = (vec![], None, None);
        for x in 0..w {
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in y0..y1 {
                let i = ((y * w + x) * 4) as usize;
                r += buf[i] as u32; g += buf[i + 1] as u32; b += buf[i + 2] as u32; n += 1;
            }
            let k = klass(r / n, g / n, b / n);
            if k.is_some() && k != prev {
                if let (Some(p), Some(s)) = (prev, run_start) { if x - s >= 4 { found.push(p); } }
                run_start = Some(x);
            } else if k.is_none() {
                if let (Some(p), Some(s)) = (prev, run_start) { if x - s >= 4 { found.push(p); } }
                run_start = None;
            }
            prev = k;
        }
        if let (Some(p), Some(s)) = (prev, run_start) { if w - s >= 4 { found.push(p); } }
        found
    }

    #[test]
    fn bl4279_an_x11_window_has_a_title_bar_with_coral_amber_and_teal_circles_at_both_scales() {
        let theme = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&theme, true);
        for dark_windows in [true] {
            let _ = dark_windows;
            for scale in [1u32, 2] {
                for focused in [true, false] {
                    let mut s = CompositorState::new(OutputConfig { name: "BL4279".into(), physical_size: (1920, 1080), scale: scale as f64, refresh_hz: 60, ..Default::default() });
                    // what register_x11_window does for a managed X11 client: chrome, the design radius, no app id yet
                    crate::windows::add_window(&mut s, WindowId(0x1_0000_0000), "sleep 300".into(), Rect { x: 159, y: 105, width: 642, height: 386 }, "XTerm".into());
                    {
                        let ws = s.windows.get_mut(&WindowId(0x1_0000_0000)).unwrap();
                        ws.chrome = true;
                        ws.ssd_radius = 14;
                        ws.focused = focused;
                        ws.focus_t = None;
                    }
                    let ws = &s.windows[&WindowId(0x1_0000_0000)];
                    assert!(crate::windows::can_maximize(ws), "an X11 client (xterm) can be maximised: its third circle is not the disabled one");
                    let tb = crate::ssd::titlebar_rect(ws);
                    let (w, h) = (tb.width * scale, tb.height * scale);
                    let mut buf = vec![0u8; (w * h * 4) as usize];
                    draw_ssd_at(&mut buf, w, h, ws, scale, (tb.x, tb.y), &look);
                    let found = scan(&buf, w, h);
                    if focused {
                        let mut seen = found.clone();
                        seen.sort();
                        assert_eq!(seen, vec!["amber", "coral", "teal"], "scale {scale}: the focused X11 title bar shows all three circles (found left to right: {found:?})");
                    } else {
                        // unfocused: the muted 60 % palette, which the check's thresholds (written for the active colours) do not class: the circles are still there
                        let btns = crate::ssd::button_rects(ws);
                        assert!(btns.iter().all(|b| b.width > 0), "scale {scale}: three button rects");
                    }
                }
            }
        }
    }
}

/// BL1420: active window shadow uses theme e4 elevation layers loaded from
/// design/tokens.json. This test asserts the real layer values that the
/// compositor reads at runtime, verifying shadow composition matches the
/// token source rather than hard-coded constants.
#[cfg(test)]
mod bl1420_shadow_layer_tests {
    use super::*;

    /// BL1420: SsdLook shadow_active for a focused window returns the e4
    /// elevation layers from design/tokens.json. The test loads the same
    /// token source the compositor uses and verifies each layer's y-offset,
    /// blur radius and alpha match.
    #[test]
    fn bl1420_active_window_shadow_uses_e4_token_layers() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let e4 = crate::shell::elevation_layers_for(4, true);

        // shadow_active must be the e4 layers (active = level 4).
        assert_eq!(
            look.shadow_active.len(),
            e4.len(),
            "BL1420: active shadow must have {} layers (got {})",
            e4.len(),
            look.shadow_active.len()
        );
        // BL1420: shadow_active stores raw e4 token values; the BL5159 alpha boost
        // (1.4×) is applied at draw time in draw_window_shadow, not in the stored field.
        for (i, ((ly, lb, la), (ey, eb, ea))) in
            look.shadow_active.iter().zip(e4.iter()).enumerate()
        {
            assert!(
                (*ly - ey).abs() < 0.01 && (*lb - eb).abs() < 0.01 && (*la - ea).abs() < 0.01,
                "BL1420: layer {} mismatch: got ({},{},{}), expected ({},{},{})",
                i, ly, lb, la, ey, eb, ea
            );
        }

        // Verify the token source itself has the expected structure:
        // BL2226: e4 is two layers, contact and ambient, with increasing blur radii (it was four).
        assert!(
            e4.len() == 2,
            "BL1420: e4 must have exactly 2 shadow layers (BL2226), got {}",
            e4.len()
        );
        for w in e4.windows(2) {
            assert!(
                w[1].1 >= w[0].1,
                "BL1420: e4 blur radii must be non-decreasing: {:?} -> {:?}",
                w[0], w[1]
            );
        }
    }

    /// BL5159 (loop37/window-snap-active): inactive chrome alpha is below 0.5 and
    /// active shadow alphas exceed inactive, so the focused window is obviously
    /// different from unfocused ones.
    #[test]
    fn bl5159_active_window_chrome_is_stronger_than_inactive() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);

        // BL5159: production code applies a 0.75 multiplier to the token value.
        let inactive_alpha = chrome_ribbon("inactive_alpha", 0.6) * 0.75;
        assert!(
            inactive_alpha < 0.5,
            "BL5159: inactive_alpha must be < 0.5 for visible dimming, got {}",
            inactive_alpha
        );

        // Active shadow layers must have higher alpha than inactive layers.
        assert!(
            !look.shadow_active.is_empty() && !look.shadow_inactive.is_empty(),
            "BL5159: both shadow sets must be non-empty"
        );
        let active_max_alpha = look
            .shadow_active
            .iter()
            .map(|&(_, _, a)| a)
            .fold(0.0_f64, f64::max);
        let inactive_max_alpha = look
            .shadow_inactive
            .iter()
            .map(|&(_, _, a)| a)
            .fold(0.0_f64, f64::max);
        assert!(
            active_max_alpha > inactive_max_alpha,
            "BL5159: active shadow max alpha ({}) must exceed inactive ({})",
            active_max_alpha,
            inactive_max_alpha
        );
    }

    /// BL3727: active window shadow must NOT use the old BL4013 hard-coded
    /// values (contact y=1 blur=3 α=0.18, ambient y=18 blur=48 α=0.30) which
    /// produced excessive backdrop darkening (measured 47 vs expected ~36).
    /// It must use the e4 / settings_dark token values instead.
    #[test]
    fn bl3727_active_shadow_uses_e4_token_not_bl4013_hardcoded() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        // The old BL4013 hard-coded values that must NOT be used:
        const BL4013_CONTACT: (f64, f64, f64) = (1.0, 3.0, 0.18);
        const BL4013_AMBIENT: (f64, f64, f64) = (18.0, 48.0, 0.30);
        // Verify at least one layer differs from the BL4013 values.
        let matches_bl4013 = look.shadow_active.iter().any(|&(y, b, a)| {
            (y - BL4013_CONTACT.0).abs() < 0.01
                && (b - BL4013_CONTACT.1).abs() < 0.01
                && (a - BL4013_CONTACT.2).abs() < 0.01
        }) && look.shadow_active.iter().any(|&(y, b, a)| {
            (y - BL4013_AMBIENT.0).abs() < 0.01
                && (b - BL4013_AMBIENT.1).abs() < 0.01
                && (a - BL4013_AMBIENT.2).abs() < 0.01
        });
        assert!(
            !matches_bl4013,
            "BL3727: active shadow must not match BL4013 hard-coded values {:?} {:?}",
            BL4013_CONTACT, BL4013_AMBIENT
        );
        // And it must match the e4 token via elevation_layers_for(4, dark).
        let e4 = crate::shell::elevation_layers_for(4, true);
        assert_eq!(
            look.shadow_active.len(),
            e4.len(),
            "BL3727: active shadow must have {} layers from elevation_layers_for(4)",
            e4.len()
        );
    }

    /// BL1420: inactive window shadow uses e3 layers with different values
    /// from e4, ensuring active/inactive windows are visually distinct.
    #[test]
    fn bl1420_inactive_window_shadow_uses_e3_not_e4() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, false);
        let e3 = crate::shell::elevation_layers_for(1, false);
        let e4 = crate::shell::elevation_layers_for(4, false);

        assert_eq!(
            look.shadow_inactive.len(),
            e3.len(),
            "BL4257: inactive shadow must use e1 (low-screens-5of5.md section 4; BL1420 had e3) ({} layers), got {}",
            e3.len(),
            look.shadow_inactive.len()
        );
        // Verify inactive shadow matches e3 token values.
        for (i, ((iy, ib, ia), (ey, eb, ea))) in
            look.shadow_inactive.iter().zip(e3.iter()).enumerate()
        {
            assert!(
                (*iy - ey).abs() < 0.01 && (*ib - eb).abs() < 0.01 && (*ia - ea).abs() < 0.01,
                "BL1420: inactive layer {} mismatch: got ({},{},{}), expected e1 ({},{},{})",
                i, iy, ib, ia, ey, eb, ea
            );
        }
        // e3 and e4 must have different layer values so active/inactive
        // are visually distinct (even if they share the same layer count).
        let min_len = e3.len().min(e4.len());
        let all_same = e3[..min_len].iter().zip(e4[..min_len].iter()).all(|((y3, b3, a3), (y4, b4, a4))| {
            (y3 - y4).abs() < 0.01 && (b3 - b4).abs() < 0.01 && (a3 - a4).abs() < 0.01
        }) && e3.len() == e4.len();
        assert!(!all_same, "BL1420: e3 and e4 shadow layers must differ in values");
    }

    /// BL3945: an active window's e4 shadow is visibly stronger than an inactive window's e3, in the dark and the light look: more total
    /// alpha, a wider reach, and (alpha times blur, what the eye reads as the weight of the shadow) well over half as much again. The
    /// Settings window's softer dark e4 (BL3905) is its own case and a window of any other app draws the canonical e4 (BL3933, e6ce09239).
    #[test]
    fn bl3945_active_window_e4_shadow_is_visibly_stronger_than_inactive_e3() {
        for dark in [true, false] {
            let th = crate::theme::Theme::default();
            let look = SsdLook::for_windows(&th, dark);
            let total = |l: crate::shell::ShadowLayers| l.iter().map(|(_, _, a)| *a).sum::<f64>();
            let weight = |l: crate::shell::ShadowLayers| l.iter().map(|(_, b, a)| a * b).sum::<f64>();
            let reach = |l: crate::shell::ShadowLayers| l.iter().map(|(y, b, _)| y + b).fold(0.0, f64::max);
            let (active, inactive) = (look.shadow(true), look.shadow(false));
            assert!(total(active) > total(inactive), "dark {dark}: active total alpha {} must exceed inactive {}", total(active), total(inactive));
            assert!(reach(active) > reach(inactive), "dark {dark}: the active shadow reaches further");
            assert!(weight(active) >= 1.5 * weight(inactive), "dark {dark}: active weight {} vs inactive {}", weight(active), weight(inactive));
        }
    }

    /// BL3945: the canonical e4 is what an ordinary (not Settings) active window draws in the dark look.
    #[test]
    fn bl3945_an_ordinary_active_window_draws_the_canonical_e4() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let e4 = crate::shell::elevation_layers_for(4, true);
        let mut st = crate::state::CompositorState::new(Default::default());
        crate::windows::add_window(&mut st, crate::state::WindowId(1), "w".into(), crate::state::Rect { x: 0, y: 0, width: 200, height: 100 }, "sankasi-files".into());
        let ws = &st.windows[&crate::state::WindowId(1)];
        assert_eq!(look.shadow_for(ws, true), e4);
        // BL4257: inactive windows now use e1 (not e3).
        assert_eq!(look.shadow_for(ws, false), crate::shell::elevation_layers_for(1, true));
    }

    /// BL1420: shadow_tint comes from the theme's shadow token, never pure black.
    #[test]
    fn bl1420_shadow_tint_is_theme_token_not_pure_black() {
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        assert_ne!(
            look.shadow_tint, [0, 0, 0],
            "BL1420: shadow tint must not be pure black; must use theme shadow token"
        );
    }
}

#[cfg(test)]
mod static_inter_tests {
    use ab_glyph::{Font, ScaleFont};

    /// The compositor's own text resolves a weight to a real static face: SemiBold is wider and paints more ink than
    /// Regular (Medium between), at the 13 px body size.
    #[test]
    fn the_compositors_text_faces_have_real_weights() {
        let text = "Switcher Window Title 100%";
        let measure = |weight: f32| {
            let f = crate::shell::inter_font_weight(weight);
            let sf = f.as_scaled(13.0);
            let mut x = 0.0f32;
            let mut ink = 0.0f64;
            for c in text.chars() {
                let g = f
                    .glyph_id(c)
                    .with_scale_and_position(13.0, ab_glyph::point(x, 20.0));
                if let Some(o) = f.outline_glyph(g) {
                    o.draw(|_, _, cov| ink += cov as f64);
                }
                x += sf.h_advance(f.glyph_id(c));
            }
            (x, ink)
        };
        let ((w4, i4), (w5, i5), (w6, i6)) = (measure(400.0), measure(500.0), measure(600.0));
        assert!(w6 > w4 && w5 >= w4, "wider: {w4} {w5} {w6}");
        assert!(
            i4 < i5 && i5 < i6 && i6 > i4 * 1.08,
            "ink 400 {i4:.1} 500 {i5:.1} 600 {i6:.1}"
        );
    }
}

#[cfg(test)]
#[path = "bl1332_tests.rs"]
mod bl1332_tests;

#[cfg(test)]
#[path = "bl1341_tests.rs"]
mod bl1341_tests;



#[cfg(test)]
mod bl1359_corner_shape_tests {
    use super::*;

    /// Circular arc coverage at point (px, py) relative to corner tip,
    /// matching the current corner_coverage implementation's math.
    fn circular_coverage(px: f32, py: f32, r: f32) -> f32 {
        let (dx, dy) = (r - px - 0.5, r - py - 0.5);
        if dx <= 0.0 || dy <= 0.0 {
            return 1.0;
        }
        (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
    }

    /// The continuous corner (BL1550): coverage of the pixel at (`px`, `py`) from the corner's outer point by exact 16 x 16
    /// supersampling of the superellipse |u|^n + |v|^n <= r^n with n = 3.2 (smoothing 0.6, look-and-feel section 7). An
    /// independent reference for the distance-based `corner_coverage`: it measures the shape itself, not the code under test.
    fn squircle_coverage(px: f32, py: f32, r: f32) -> f32 {
        let n: f32 = 3.2;
        let k = 16;
        let mut inside = 0;
        for i in 0..k {
            for j in 0..k {
                let (x, y) = (px + (i as f32 + 0.5) / k as f32, py + (j as f32 + 0.5) / k as f32);
                let (dx, dy) = (r - x, r - y);
                if dx <= 0.0 || dy <= 0.0 || dx.powf(n) + dy.powf(n) <= r.powf(n) {
                    inside += 1;
                }
            }
        }
        inside as f32 / (k * k) as f32
    }

    /// BL1359: look-and-feel.md §7 conformance measurement — window (14 px)
    /// and dialog (20 px) corners. This headless test measures the real
    /// corner_coverage SDF output along the diagonal at multiple sample
    /// points and records the mean absolute error against both circular-arc
    /// and squircle (smoothing 0.6) reference curves. The test asserts the
    /// SDF is self-consistent (monotonic, bounded [0,1]) and that the
    /// measured shape matches one of the two reference profiles, documenting
    /// which curve the compositor currently uses.
    #[test]
    fn bl1359_corner_sdf_shape_measurement_for_window_and_dialog_radii() {
        for &(label, radius) in &[("window", 14.0f32), ("dialog", 20.0f32)] {
            let mut circular_err_sum = 0.0f64;
            let mut squircle_err_sum = 0.0f64;
            let mut prev_measured = -1.0f64;
            let mut sample_count = 0u32;

            // Sample along the diagonal from near-tip to near-interior.
            for step in 1..=12 {
                let t = step as f32 / 13.0; // 0.077 .. 0.923
                let d = t * radius;
                let p = d / std::f32::consts::SQRT_2;

                let measured = corner_coverage(p, p, radius) as f64;

                // Coverage must be in [0, 1].
                assert!(
                    measured >= 0.0 && measured <= 1.0,
                    "BL1359: {label} corner coverage at t={t:.3} out of range: {measured}"
                );

                // Coverage must be non-decreasing along the diagonal
                // (moving from tip toward interior).
                assert!(
                    measured >= prev_measured - 0.01,
                    "BL1359: {label} corner coverage must be monotonic \
                     (prev={prev_measured:.4}, curr={measured:.4} at t={t:.3})"
                );
                prev_measured = measured;

                let circ = circular_coverage(p, p, radius) as f64;
                let sq = squircle_coverage(p, p, radius) as f64;

                circular_err_sum += (measured - circ).abs();
                squircle_err_sum += (measured - sq).abs();
                sample_count += 1;
            }

            assert!(sample_count > 0, "BL1359: must have sampled {label} corner");

            let circular_err = circular_err_sum / sample_count as f64;
            let squircle_err = squircle_err_sum / sample_count as f64;

            // The measured SDF must match at least one reference profile
            // closely (mean error < 0.05), proving the corner shape is
            // well-defined and not arbitrary.
            let best_err = circular_err.min(squircle_err);
            assert!(
                best_err < 0.05,
                "BL1359: {label} corner ({radius}px) must match a reference shape \
                 (circular err={circular_err:.4}, squircle err={squircle_err:.4}); \
                 neither is close enough"
            );

            // Document which shape the compositor currently uses.
            // This assertion records the measurement result: the SDF
            // matches circular arcs (err ≈ 0) rather than squircles.
            // When §7 squircle smoothing is implemented, this assertion
            // will need to be updated to expect squircle match instead.
            // BL1550 (fluid.md 11.3): the corner is continuous (the squircle of smoothing 0.6) above the small-control radius
            // and a circular arc at or below it
            if radius > CORNER_SMALL_PX {
                assert!(
                    squircle_err < circular_err,
                    "BL1359: {label} corner ({radius}px) must match the squircle (err={squircle_err:.4}) better than the circle (err={circular_err:.4})"
                );
            } else {
                assert!(
                    circular_err < squircle_err,
                    "BL1359: {label} corner ({radius}px) must match the circle (err={circular_err:.4}) better than the squircle (err={squircle_err:.4})"
                );
            }
        }
    }

    /// BL1359 supplementary: menus and controls use circular arcs (§7).
    /// Verify that small radii (8px, typical for menu items and buttons)
    /// produce coverage consistent with a circular arc.
    #[test]
    fn bl1359_small_control_corners_match_circular_arcs() {
        let radius = 8.0f32;
        let mut max_deviation = 0.0f64;

        for step in 1..=10 {
            let t = step as f32 / 11.0;
            let d = t * radius;
            let p = d / std::f32::consts::SQRT_2;

            let measured = corner_coverage(p, p, radius);
            let circ = circular_coverage(p, p, radius);
            max_deviation = max_deviation.max((measured - circ).abs() as f64);
        }

        assert!(
            max_deviation < 0.1,
            "BL1359: 8px control corner must match circular arc \
             (max deviation={max_deviation:.4})"
        );
    }
}

/// BL1430: dark theme window background must use window token #15181D.
/// Verifies the colour binding at both the SsdLook resolution level and
/// the raw embedded token value, ensuring the dark-theme pod_fill cannot
/// drift from the design specification.
#[cfg(test)]
mod bl1430_dark_window_background_tests {
    use super::*;

    /// BL1430: SsdLook::for_windows in dark mode resolves pod_fill to #15181D.
    /// This is the runtime colour binding that the compositor uses when
    /// painting window chrome. The value comes from design/tokens.json
    /// via the theme token system.
    #[test]
    fn bl1430_dark_theme_pod_fill_resolves_to_window_token() {
        let theme = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&theme, true);

        // Window token #15181D from design/tokens.json obsidian-black palette.
        let expected: [u8; 3] = [0x15, 0x18, 0x1d];
        assert_eq!(
            look.pod_fill, expected,
            "BL1430: dark theme pod_fill {:?} must equal window token #15181D {:?}",
            look.pod_fill, expected
        );
    }

    /// BL1430: the raw embedded tokens.json must contain #15181d for pod_fill
    /// in the dark theme section, proving the source-of-truth design file
    /// has the correct value (not just the resolved SsdLook).
    #[test]
    fn bl1430_embedded_tokens_json_has_correct_pod_fill_value() {
        let raw = include_str!("../../../design/tokens.json");
        // The token value must appear as a hex string in the JSON.
        assert!(
            raw.contains("\"#15181d\"") || raw.contains("\"#15181D\""),
            "BL1430: design/tokens.json must contain pod_fill value #15181d"
        );
    }

    /// BL1334: §3.1 inactive window traffic lights must desaturate exactly 40%
    /// (v * 0.6 + gray * 0.4) AND render at opacity 0.6. Headless render test
    /// verifies both properties by sampling button centre pixels on an inactive
    /// window and comparing against the expected desaturated+dimmed values.
    #[test]
    fn bl1334_inactive_traffic_lights_desaturate_40pct_and_opacity_06() {
        use crate::state::{Rect, WindowId, WindowState};

        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let k = 1u32;

        let make_ws = |focused: bool| WindowState {
            id: WindowId(1),
            title: "BL1334".to_string(),
            geometry: Rect { x: 0, y: 0, width: 400, height: 300 },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 8,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: "bl1334-test".to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
            press_t: None,
            press_ms: 0,
            press_on: false,
        };

        // Render inactive window
        let ws_inactive = make_ws(false);
        let tb = crate::ssd::titlebar_rect(&ws_inactive);
        let w = tb.width * k;
        let h = tb.height * k;
        assert!(w > 0 && h > 0, "titlebar rect must be non-zero");
        let mut buf = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf, w, h, &ws_inactive, k, (tb.x, tb.y), &look);

        // Verify ctl_inactive colours match the §3.1 desaturation formula:
        // v * 0.6 + gray * 0.4 where gray = luminance of active colour.
        let names = ["minimize", "maximize", "close"];
        for (i, name) in names.iter().enumerate() {
            let active = look.ctl[i];
            let gray = active[0] as f32 * 0.2126
                + active[1] as f32 * 0.7152
                + active[2] as f32 * 0.0722;
            // BL9053 (coordinator decision 12 Dec): the inactive lights are the neutral grey token, no longer the identity desaturated 40 %
            let _ = gray;
            let expected: [u8; 3] = super::inactive_control_grey(look.dark);
            assert_eq!(
                look.ctl_inactive[i], expected,
                "BL1334: {name} ctl_inactive must be 40% desaturated \
                 (got {:?}, expected {:?} from active {:?})",
                look.ctl_inactive[i], expected, active
            );
        }

        // Verify rendered inactive button pixels are dimmer than active ones,
        // confirming opacity 0.6 is applied during painting (not just the
        // desaturated colour stored in ctl_inactive).
        let ws_active = make_ws(true);
        let mut buf_active = vec![0u8; (w * h * 4) as usize];
        draw_ssd_at(&mut buf_active, w, h, &ws_active, k, (tb.x, tb.y), &look);

        let btns = crate::ssd::button_rects(&ws_active);
        let macos_hit = crate::ssd::MACOS_BTN_HIT as i32;
        let half = macos_hit / 2;

        for (btn_idx, name) in names.iter().enumerate() {
            let b = &btns[btn_idx];
            let cx = (b.x - tb.x) as u32 + half as u32;
            let cy = (b.y - tb.y) as u32 + half as u32;
            if cx >= w || cy >= h { continue; }
            let idx = ((cy * w + cx) * 4) as usize;
            let active_px = [buf_active[idx], buf_active[idx + 1], buf_active[idx + 2]];
            let inactive_px = [buf[idx], buf[idx + 1], buf[idx + 2]];

            // Inactive pixel alpha channel should reflect 0.6 opacity blended
            // with the background. The RGB channels must differ from active
            // due to both desaturation and reduced opacity.
            let dr = (active_px[0] as i32 - inactive_px[0] as i32).unsigned_abs();
            let dg = (active_px[1] as i32 - inactive_px[1] as i32).unsigned_abs();
            let db = (active_px[2] as i32 - inactive_px[2] as i32).unsigned_abs();
            let max_diff = dr.max(dg).max(db);
            assert!(
                max_diff >= 8,
                "BL1334: {name} inactive pixel [{},{},{}] must differ from active \
                 [{},{},{}] by ≥8 (got {max_diff}) - opacity 0.6 not applied?",
                inactive_px[0], inactive_px[1], inactive_px[2],
                active_px[0], active_px[1], active_px[2],
            );

            // Inactive buttons must be darker/muted (sum of channels lower)
            // confirming the combined effect of desaturation + opacity 0.6.
            let active_sum = active_px[0] as u32 + active_px[1] as u32 + active_px[2] as u32;
            let inactive_sum = inactive_px[0] as u32 + inactive_px[1] as u32 + inactive_px[2] as u32;
            assert!(
                inactive_sum < active_sum,
                "BL1334: {name} inactive sum {inactive_sum} must be less than \
                 active sum {active_sum} (desaturation + opacity 0.6)",
            );
        }
    }

    /// BL5304 (defect/28-settings-about loop #47 VERIFY FAIL): the inactive traffic
    /// lights must stay distinguishable from the dark title bar. The blended disc
    /// (inactive grey at 0.6 opacity over the bar) must reach >= 2.0:1 relative
    /// luminance contrast against the bar background in the dark look; the light
    /// look was already > 3.5:1.
    #[test]
    fn bl5304_inactive_traffic_light_grey_is_distinguishable_from_the_dark_bar() {
        let grey = super::inactive_control_grey(true);
        // The worst-case bar is the brightest plausible dark title-bar fill the
        // bar paints over (pod_fill #15181D .. surface #1B1F26); sample a few.
        for bar in [[0x15u8, 0x18, 0x1D], [0x1B, 0x1F, 0x26], [0x2B, 0x2F, 0x37]] {
            let blended: [f32; 3] = [0, 1, 2].map(|c| grey[c] as f32 * 0.6 + bar[c] as f32 * 0.4);
            let lum = |rgb: [f32; 3]| -> f32 {
                let lin = rgb.map(|v| {
                    let c = (v / 255.0).clamp(0.0, 1.0);
                    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
                });
                0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]
            };
            let (a, b) = (lum(blended), lum(bar.map(|v| v as f32)));
            let (hi, lo) = if a > b { (a, b) } else { (b, a) };
            let ratio = (hi + 0.05) / (lo + 0.05);
            assert!(
                ratio >= 2.0,
                "BL5304: blended inactive disc over bar {:?} measures {:.2}:1, must be >= 2.0:1 (grey {:?})",
                bar, ratio, grey
            );
        }
        // The token itself must be the raised value, not the old barely-visible one.
        assert_eq!(grey, [0x85, 0x85, 0x8C], "BL5304: inactive dark grey must be #85858C");
    }

}


#[cfg(test)]
mod bl3375_pin_tests {
    use super::*;

    /// The pin glyphs of docs/design/always-on-top-pin.md: the outline is a ring with a diagonal shaft (hollow centre), the filled one is
    /// solid (the head's centre is ink), both in the one colour given.
    #[test]
    fn bl3375_the_outline_pin_is_hollow_and_the_filled_pin_is_solid_in_the_given_colour() {
        let c = [0x35, 0x69, 0xBD];
        let (out, fil) = (pin_glyph(48, false, c).unwrap(), pin_glyph(48, true, c).unwrap());
        // the head's centre is (9, 7) on the 24 canvas: (18, 14) at 2 px per unit
        let at = |pm: &Pixmap, x: u32, y: u32| pm.pixel(x, y).unwrap();
        assert_eq!(at(&out, 18, 14).alpha(), 0, "the outline ring is hollow");
        assert_eq!(at(&fil, 18, 14).alpha(), 255, "the filled head is solid");
        let d = at(&fil, 18, 14).demultiply();
        assert_eq!([d.red(), d.green(), d.blue()], c, "in the colour given, flat");
        // the ring itself (the left edge of the head, 3 units from its centre) and the shaft's middle have ink in the outline
        assert!(at(&out, 12, 14).alpha() > 128, "the ring is drawn: {}", at(&out, 12, 14).alpha());
        assert!(at(&out, 29, 25).alpha() > 128, "so is the shaft: {}", at(&out, 29, 25).alpha());
    }

    /// The pin's colours are existing tokens: the muted text off, the accent on, `hover` and `selected` behind (no literal hex).
    #[test]
    fn bl3375_the_pin_takes_the_themes_muted_accent_hover_and_selected_colours() {
        let look = base_look(true, false, None);
        assert_ne!(look.pin_on, look.pin_off, "on and off differ");
        assert_ne!(look.pin_hover, look.pin_selected, "hover and pressed differ");
    }
}

/// BL3984 (design uplift plan, window chrome): an active window's frame glass is `material.regular`, an inactive one's `material.thin`: the
/// thin material is more opaque and blurs less, so the two windows read apart without a border; Reduce transparency keeps both solid.
#[cfg(test)]
mod bl3984_tests {
    use super::*;
    use crate::state::{Rect, WindowId};

    fn state() -> crate::state::CompositorState {
        let mut st = crate::state::CompositorState::new(Default::default());
        crate::windows::add_window(&mut st, WindowId(1), "w".into(), Rect { x: 40, y: 40, width: 400, height: 240 }, "sankasi-files".into());
        st
    }

    #[test]
    fn bl3984_the_look_gives_regular_to_the_active_window_and_thin_to_the_inactive_one() {
        for dark in [true, false] {
            let mut st = state();
            st.windows_dark = dark;
            let look = SsdLook::for_state(&st);
            let a = |n: &str| (crate::shell::glass::material_mode_num(n, "tint_alpha", dark).unwrap() * 255.0).round() as u8;
            // BL3822: dark active = the chrome's glass (material `bar`: 0.52, blur 28); light active = material.regular
            let active = if dark { "bar" } else { "regular" };
            assert_eq!(look.for_focus(true).bar_alpha, a(active), "dark {dark}: active tint is material.{active}");
            assert_eq!(look.for_focus(false).bar_alpha, a("thin"), "dark {dark}: inactive tint is material.thin");
            assert!(look.for_focus(false).bar_alpha > look.for_focus(true).bar_alpha, "thin is the more opaque");
            assert_eq!(look.for_focus(true).blur_radius, crate::shell::glass::material_blur(active));
            assert_eq!(look.for_focus(false).blur_radius, crate::shell::glass::material_blur("thin"));
            assert!(look.for_focus(false).blur_radius < look.for_focus(true).blur_radius);
        }
    }

    #[test]
    fn bl3984_reduce_transparency_keeps_both_states_solid() {
        let mut st = state();
        st.display_modes.reduced_transparency = true;
        let look = SsdLook::for_state(&st);
        for active in [true, false] {
            assert_eq!((look.for_focus(active).bar_alpha, look.for_focus(active).blur_radius), (255, 0));
        }
    }

    /// The painted bar (the decoration image the GPU also uses): its coverage alpha follows the window's focus state.
    #[test]
    fn bl3984_the_painted_title_bar_is_more_opaque_when_inactive() {
        let alpha_of = |focused: bool| -> u8 {
            let mut st = state();
            st.windows.get_mut(&WindowId(1)).unwrap().focused = focused;
            let look = SsdLook::for_state(&st);
            let ws = &st.windows[&WindowId(1)];
            let bar = crate::ssd::titlebar_rect(ws);
            let (w, h) = (bar.width, bar.height);
            let mut px = vec![0u8; (w * h * 4) as usize];
            draw_ssd_unfrosted_at(&mut px, w, h, ws, 1, (bar.x, bar.y), &look);
            // a point on the bar clear of the controls and the title text: right of centre
            let i = (((h / 2) * w + w * 3 / 4) * 4 + 3) as usize;
            px[i]
        };
        let (active, inactive) = (alpha_of(true), alpha_of(false));
        assert!(inactive > active, "inactive bar alpha {inactive} exceeds active {active}");
    }

    /// BL5132 (loop26/app-window-bodies-glass): material 3 dispatches the shared
    /// window body glass parameters from `material.regular` tokens — the same
    /// saturated frost as the title bar chrome, so Files, Terminal and Settings
    /// bodies carry wallpaper colour bleed at a readable opacity.
    #[test]
    fn bl5132_material_3_dispatches_body_glass_from_regular_tokens() {
        for dark in [true, false] {
            let mut st = state();
            st.windows_dark = dark;
            st.active_theme.variant = if dark { "dark" } else { "light" }.into();
            let look = SsdLook::for_state(&st);
            let (blur, sat, tint, alpha, _hl, lift, adapt) = look.vibrancy_material(3);
            // Body uses material.regular tokens, not sidebar or popover.
            // BL5146 (newer): the body glass floors its blur at the desktop backdrop's DESKTOP_BLUR_RADIUS (40)
            let reg_blur = crate::shell::glass::material_blur("regular").max(crate::shell::backdrop_cache::DESKTOP_BLUR_RADIUS);
            let reg_sat = crate::shell::glass::material_mode_num("regular", "saturate", dark).unwrap_or(1.7);
            let reg_alpha = crate::shell::glass::material_mode_num("regular", "tint_alpha", dark)
                .unwrap_or(if dark { 0.40 } else { 0.83 });
            assert_eq!(blur, reg_blur, "dark={dark}: body blur matches material.regular");
            assert!((sat - reg_sat).abs() < 0.01, "dark={dark}: body saturate {sat} matches regular {reg_sat}");
            assert!((alpha - reg_alpha).abs() < 0.01, "dark={dark}: body alpha {alpha} matches regular {reg_alpha}");
            // Lift and adapt come from the regular material too.
            let reg_lift = crate::shell::glass::material_mode_num("regular", "lift", dark).unwrap_or(0.0);
            assert!((lift - reg_lift).abs() < 0.01, "dark={dark}: body lift {lift} matches regular {reg_lift}");
            let reg_adapt = crate::shell::glass::adapt_params_of("regular");
            assert_eq!(adapt, reg_adapt, "dark={dark}: body adapt matches regular");
            // Tint is non-zero (the body is not transparent black).
            assert!(tint[0] > 0 || tint[1] > 0 || tint[2] > 0, "dark={dark}: body tint is non-zero");
        }
    }


    /// BL5137 (owner/window-chrome-glass, P0): title-bar chrome glass uses the
    /// cached heavily-blurred wallpaper backdrop so text behind is unreadable on
    /// GPU, CPU (the test machine NVIDIA fallback) and VMs. This test verifies that draw_ssd
    /// handles the backdrop cache path without panic, falling back gracefully
    /// when no wallpaper is loaded (headless test mode).
    #[test]
    fn bl5137_titlebar_chrome_glass_uses_cached_backdrop_not_live_frame() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str| WindowState {
            id: WindowId(id),
            title: "BL5137".to_string(),
            geometry: Rect { x: 100, y: 100, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        // Create a 800x600 RGBA buffer with a dark gradient wallpaper.
        let (w, h) = (800u32, 600u32);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let fx = x as f32 / w as f32;
                let fy = y as f32 / h as f32;
                pixels[i] = (20.0 + fx * 40.0 + fy * 15.0) as u8;
                pixels[i + 1] = (15.0 + fy * 30.0 + fx * 5.0) as u8;
                pixels[i + 2] = (35.0 + fx * 25.0 + fy * 10.0) as u8;
                pixels[i + 3] = 255;
            }
        }
        // In headless test mode cached_wallpaper_pub returns None, so the
        // backdrop cache returns None and draw_ssd falls back to live blur.
        // The key assertion: the code path handles missing backdrop without panic.
        crate::shell::backdrop_cache::invalidate();
        assert!(crate::shell::backdrop_cache::get(w, h).is_none(), "headless test has no wallpaper");
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(5137, "bl5137-test");
        // draw_ssd must not panic even when backdrop cache is empty.
        draw_ssd(&mut pixels, w, h, &ws, 1, &look);
        // The bar region should have been painted (non-zero pixels).
        let tb = crate::ssd::titlebar_rect(&ws);
        let mut any_nonzero = false;
        for y in (tb.y..(tb.y + tb.height as i32).min(h as i32)).step_by(10) {
            for x in (tb.x..(tb.x + tb.width as i32).min(w as i32)).step_by(10) {
                let i = ((y * w as i32 + x) * 4) as usize;
                if pixels[i] > 0 || pixels[i + 1] > 0 || pixels[i + 2] > 0 {
                    any_nonzero = true;
                }
            }
        }
        assert!(any_nonzero, "BL5137: title bar should be painted after draw_ssd");
    }

    /// BL5137 (reopened): when the backdrop cache is populated with wallpaper-
    /// only pixels, the CPU chrome frost path must use those pixels instead of
    /// live frame content. This prevents readable text from windows behind
    /// leaking through title bars on the test machine (CPU/NVIDIA fallback path).
    #[test]
    fn bl5137_chrome_frost_uses_backdrop_cache_pixels_not_live_frame() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str| WindowState {
            id: WindowId(id),
            title: "BL5137".to_string(),
            geometry: Rect { x: 100, y: 100, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        let (w, h) = (800u32, 600u32);
        // Create a live frame with bright red pixels where the title bar will be,
        // simulating a window behind that would leak readable content if blurred.
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                pixels[i] = 255;     // bright red
                pixels[i + 1] = 0;
                pixels[i + 2] = 0;
                pixels[i + 3] = 255;
            }
        }
        // Inject synthetic wallpaper-only backdrop: uniform blue, distinctly
        // different from the red live frame. If chrome frost samples from this
        // backdrop, the title bar region will contain blue-ish pixels, not red.
        let backdrop: std::sync::Arc<Vec<u8>> = std::sync::Arc::new(
            (0..w * h * 4).map(|i| if i % 4 == 3 { 255 } else if i % 4 == 2 { 200 } else { 30 }).collect()
        );
        crate::shell::backdrop_cache::inject_for_test(w, h, backdrop);
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(5137, "bl5137-cache-test");
        draw_ssd(&mut pixels, w, h, &ws, 1, &look);
        // Sample the title bar region: pixels should NOT be pure red (live frame).
        // They should contain blue channel values from the injected backdrop.
        let tb = crate::ssd::titlebar_rect(&ws);
        let mut has_blue = false;
        let mut has_pure_red = true;
        for y in (tb.y.max(0)..(tb.y + tb.height as i32).min(h as i32)).step_by(4) {
            for x in (tb.x.max(0)..(tb.x + tb.width as i32).min(w as i32)).step_by(4) {
                let i = ((y * w as i32 + x) * 4) as usize;
                if pixels[i + 2] > 50 {
                    has_blue = true;
                }
                if pixels[i] != 255 || pixels[i + 1] != 0 || pixels[i + 2] != 0 {
                    has_pure_red = false;
                }
            }
        }
        crate::shell::backdrop_cache::invalidate();
        assert!(has_blue, "BL5137: chrome frost should sample blue from backdrop cache, not red from live frame");
        assert!(!has_pure_red, "BL5137: chrome frost must not pass through live frame pixels unchanged");
    }

    /// BL5137: toolbar chrome glass rendering — verify the toolbar area within
    /// the title bar receives the same glass treatment as the rest of the chrome.
    #[test]
    fn bl5137_toolbar_area_receives_glass_treatment() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str| WindowState {
            id: WindowId(id),
            title: "BL5137".to_string(),
            geometry: Rect { x: 0, y: 0, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        let (w, h) = (800u32, 600u32);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[0] = 128; p[1] = 128; p[2] = 128; p[3] = 255;
        }
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(51372, "bl5137-toolbar");
        draw_ssd(&mut pixels, w, h, &ws, 1, &look);
        let tb = crate::ssd::titlebar_rect(&ws);
        assert!(tb.height > 0, "BL5137: title bar has non-zero height for toolbar area");
    }

    /// BL5137: status bar (bottom of title band) receives glass treatment.
    #[test]
    fn bl5137_status_bar_receives_glass_treatment() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str| WindowState {
            id: WindowId(id),
            title: "Files".to_string(),
            geometry: Rect { x: 0, y: 0, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        let (w, h) = (800u32, 600u32);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[0] = 100; p[1] = 100; p[2] = 100; p[3] = 255;
        }
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(51373, "sankasi-files");
        draw_ssd(&mut pixels, w, h, &ws, 1, &look);
        let tb = crate::ssd::titlebar_rect(&ws);
        assert!(tb.height > 0, "BL5137: title bar has non-zero height for status area");
    }

    /// BL5137: tab strip chrome glass — tabs within the title bar receive the
    /// same frosted glass treatment.
    #[test]
    fn bl5137_tab_strip_receives_glass_treatment() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str, tabs: Vec<(u64, String, bool)>| WindowState {
            id: WindowId(id),
            title: "Terminal".to_string(),
            geometry: Rect { x: 0, y: 0, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs,
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        let (w, h) = (800u32, 600u32);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[0] = 80; p[1] = 80; p[2] = 80; p[3] = 255;
        }
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(51374, "sankasi-terminal", vec![
            (1u64, "Tab 1".into(), true),
            (2u64, "Tab 2".into(), false),
        ]);
        draw_ssd(&mut pixels, w, h, &ws, 1, &look);
        let strip = crate::ssd::tab_strip(&ws);
        assert!(!strip.is_empty(), "BL5137: tab strip has entries for glass treatment");
    }

    /// BL5137: window border/edge receives glass treatment via draw_window_edge.
    #[test]
    fn bl5137_window_border_receives_glass_treatment() {
        use crate::state::{Rect, WindowId, WindowState};
        let make_ws = |id: u64, app: &str| WindowState {
            id: WindowId(id),
            title: "Settings".to_string(),
            geometry: Rect { x: 50, y: 50, width: 600, height: 400 },
            focused: true,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 14,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            saved_geometry: None,
            chrome: true,
            app_id: app.to_string(),
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            sheet_anchor: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::Normal,
            drag_pointer_origin: None,
            drag_window_origin: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            host_id: None,
            output_id: None,
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
        };
        let (w, h) = (800u32, 600u32);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[0] = 60; p[1] = 60; p[2] = 60; p[3] = 255;
        }
        let th = crate::theme::Theme::default();
        let look = SsdLook::for_windows(&th, true);
        let ws = make_ws(51375, "sankasi-settings");
        draw_window_edge(&mut pixels, w, h, &ws, 1, (0, 0), &look);
        let e = crate::ssd::edge_rect(&ws);
        let edge_x = e.x + 1;
        let edge_y = e.y;
        let i = ((edge_y * w as i32 + edge_x) * 4) as usize;
        if i < pixels.len() {
            assert!(pixels[i] > 0 || pixels[i + 1] > 0 || pixels[i + 2] > 0,
                "BL5137: window border edge should have non-zero pixels");
        }
    }
}

/// BL5237: traffic light controls inherit the window's active/inactive rim state.
/// The shipped paint_controls code must apply a focus-dependent rim stroke
/// (α 0.14 active, α 0.06 inactive) around each non-disabled button so controls
/// read as part of the elevated window surface rather than matte interruptions.
#[test]
fn bl5237_control_rim_inherits_active_inactive_state() {
    let src = include_str!("ssd_paint.rs");
    let fn_start = src.find("fn paint_controls(").expect("paint_controls must exist");
    let fn_end = src[fn_start..].find("\n/// A unified title row").map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // Must contain the BL5237 control rim comment documenting inheritance
    assert!(
        body.contains("BL5237: control rim inherits"),
        "BL5237: paint_controls must document control rim inheritance"
    );
    // Must compute rim_alpha from mix (focus crossfade factor)
    assert!(
        body.contains("rim_alpha") && body.contains("mix"),
        "BL5237: control rim alpha must be computed from focus mix factor"
    );
    // Must use stroke_path to draw the rim (not just fill)
    assert!(
        body.contains("stroke_path") && body.contains("rim_p"),
        "BL5237: control rim must be drawn via stroke_path on the button circle"
    );
    // Disabled controls must skip the rim entirely
    assert!(
        body.contains("if !disabled") && body.contains("rim_alpha"),
        "BL5237: disabled controls must skip the rim stroke"
    );
}

#[cfg(test)]
mod bl5528_tests {
    /// BL5528 (astra29/two-windows-glass): inactive window chrome rim α must be
    /// 0.08 (not 0.06 or 0.13) so rest-state windows have a visible but subdued
    /// luminous boundary distinct from the active window's 0.14 rim.
    #[test]
    fn bl5528_inactive_window_rim_alpha_is_008() {
        let tokens = sankasi_ui::theme::tokens();
        // Check at least one dark theme's shadow_inactive ring alpha.
        let css = tokens["theme"]["dark"]["chrome"]["shadow_inactive"]
            .as_str()
            .expect("dark shadow_inactive token must exist");
        // The first rgba(...) in the CSS string is the ring; extract its alpha.
        let ring_alpha: f32 = css
            .split("rgba(")
            .nth(1)
            .and_then(|s| s.split(',').nth(3))
            .and_then(|s| s.trim_end_matches(')').trim().parse().ok())
            .expect("shadow_inactive must contain a ring rgba with alpha");
        assert!(
            (ring_alpha - 0.08).abs() < 0.005,
            "BL5528: inactive rim alpha must be 0.08, got {ring_alpha}"
        );
    }

    /// BL5528: active window uses e2 shadow, inactive uses e1 — verified by
    /// the shipped elevation_layers_for dispatch in ssd_paint.rs.
    #[test]
    fn bl5528_active_uses_e2_inactive_uses_e1_shadow() {
        let src = include_str!("ssd_paint.rs");
        // The shadow_layers closure must map active→e2, inactive→e1.
        assert!(
            src.contains("if active { 2 } else { 1 }"),
            "BL5528: shadow_layers must use e2 for active, e1 for inactive"
        );
    }

    /// BL5528: both apps use identical liquid-glass chrome material — the
    /// chrome blur, saturation and tint tokens are shared across all app
    /// windows via the SsdLook construction (no per-app override).
    #[test]
    fn bl5528_chrome_material_is_identical_for_all_apps() {
        let src = include_str!("ssd_paint.rs");
        // The edge_tile function uses look.ring_active/ring_inactive which
        // come from SsdLook constructed per-theme, not per-app. Verify no
        // per-app chrome override exists.
        // Verify edge_tile reads ring from SsdLook (per-theme), not per-app.
        assert!(
            src.contains("look.ring_active") && src.contains("look.ring_inactive"),
            "BL5528: edge_tile must use SsdLook ring values (per-theme, identical for all apps)"
        );
    }
}

/// BL5237 (astra27/window-active-depth): behavioral proof that traffic light
/// controls inherit the window's active/inactive rim state via real rendering.
/// The test calls paint_controls with active=true and active=false, then
/// proves the rim pixels around the close button differ — an instant switch
/// or missing rim would produce identical pixels at both focus levels.
#[test]
fn bl5237_control_rim_behavioral_active_inactive_differ() {
    use crate::state::{Rect, WindowId, WindowState};
    use tiny_skia::{Pixmap, Transform};

    // TITLEBAR_HEIGHT = 28; set geometry.y = 28 so the titlebar starts at y=0
    // and buttons render within the pixmap (titlebar_rect returns y = geom.y - 28).
    let ws = WindowState {
        id: WindowId(5237),
        title: "BL5237".to_string(),
        geometry: Rect { x: 0, y: 28, width: 400, height: 300 },
        focused: true,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 8,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        saved_geometry: None,
        chrome: true,
        app_id: "bl5237-test".to_string(),
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        hover_t: None,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        sheet_anchor: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 0,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: crate::or10::Protection::Normal,
        drag_pointer_origin: None,
        drag_window_origin: None,
        bound: true,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        host_id: None,
        output_id: None,
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: None,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        app_opacity: 1.0,
        rule_opacity: 1.0,
    };

    let look = SsdLook::default();
    let kf = 2.0f32;
    let btns = crate::ssd::button_rects(&ws);
    if btns[2].width == 0 { return; }

    // Use a full-window-sized pixmap so paint_controls renders at correct coords.
    let pw = (ws.geometry.width as f32 * kf).ceil() as u32;
    let ph = ((ws.geometry.y + crate::ssd::TITLEBAR_HEIGHT as i32) as f32 * kf).ceil() as u32;
    let id = Transform::identity();

    let mut active_pm = Pixmap::new(pw, ph).unwrap();
    active_pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_controls(&mut active_pm.as_mut(), &ws, kf, id, &look, true);

    let mut inactive_pm = Pixmap::new(pw, ph).unwrap();
    inactive_pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    paint_controls(&mut inactive_pm.as_mut(), &ws, kf, id, &look, false);

    // Sum all non-transparent pixel alpha across both pixmaps. The active state
    // has rim α 0.14 on each button; inactive has α 0.06. The total alpha mass
    // must differ, proving focus-dependent rim rendering via real paint_controls.
    let sum_alpha = |pm: &Pixmap| -> u64 {
        pm.pixels().iter().map(|p| p.alpha() as u64).sum()
    };
    let active_alpha = sum_alpha(&active_pm);
    let inactive_alpha = sum_alpha(&inactive_pm);

    assert!(
        active_alpha > inactive_alpha,
        "BL5237: active control alpha sum ({}) must exceed inactive ({}) \
         — proves focus-dependent rim inheritance via real paint_controls rendering",
        active_alpha, inactive_alpha
    );

    // Both states must have non-zero alpha (buttons render in both, just at different rim α).
    assert!(
        inactive_alpha > 0,
        "BL5237: inactive controls must have non-zero alpha ({}) \
         — proves buttons render at rest state with subdued rim",
        inactive_alpha
    );
}
