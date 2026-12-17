//! BL9812 (owner/core-apps-solid-appearance): one shared Appearance token set
//! giving every core app a solid body. No hardcoded black: Dark mode content is
//! #1e1e1e, sidebars #252525; Light mode content #ffffff, sidebars #f5f5f7;
//! Terminal is #000 in Dark and white with dark text in Light. Wallpaper does
//! not show through app content; glass remains only for the top bar, title
//! bars and sidebar headers. Settings (BL9811) consumes these first; Terminal
//! (pc1-u12) and the other core apps follow.
//!
//! BL9956 (owner/no-glass-menus-and-bodies): menus, popovers, cards, dialogs and
//! bodies take their solid colours from the ONE central material API in
//! `sankasi_ui::material`; the helpers below are the `Theme`-shaped face of it.

use sankasi_ui::material::{self, Material, SurfaceKind};
use sankasi_ui::theme::Theme;

/// Dark-mode solid window content ("#1e1e1e").
pub const DARK_CONTENT: [u8; 3] = [0x1e, 0x1e, 0x1e];
/// Dark-mode solid sidebar ("#252525").
pub const DARK_SIDEBAR: [u8; 3] = [0x25, 0x25, 0x25];
/// Light-mode solid window content ("#ffffff").
pub const LIGHT_CONTENT: [u8; 3] = [255, 255, 255];
/// Light-mode solid sidebar ("#f5f5f7").
pub const LIGHT_SIDEBAR: [u8; 3] = [0xf5, 0xf5, 0xf7];
/// Terminal canvas in Dark mode: black.
pub const TERMINAL_DARK: [u8; 3] = [0, 0, 0];
/// Terminal canvas in Light mode: white (dark text is the theme's own fg).
pub const TERMINAL_LIGHT: [u8; 3] = [255, 255, 255];

/// The solid window body for `theme` (content area, never translucent):
/// DARK_CONTENT on dark, LIGHT_CONTENT on light.
pub fn content(theme: &Theme) -> [u8; 3] {
    if theme.dark { DARK_CONTENT } else { LIGHT_CONTENT }
}

/// The solid sidebar body for `theme` (never translucent):
/// DARK_SIDEBAR on dark, LIGHT_SIDEBAR on light.
pub fn sidebar(theme: &Theme) -> [u8; 3] {
    if theme.dark { DARK_SIDEBAR } else { LIGHT_SIDEBAR }
}

/// The solid Terminal canvas for `theme`: TERMINAL_DARK on dark,
/// TERMINAL_LIGHT on light.
pub fn terminal(theme: &Theme) -> [u8; 3] {
    if theme.dark { TERMINAL_DARK } else { TERMINAL_LIGHT }
}

/// Solid-body apps: the mode is solid in both, so the glass key (which makes
/// root fills transparent over the compositor's acrylic) must never win for
/// the content plane. This helper is the root fill for a solid body: the
/// appearance token, ignoring the glass key.
pub fn body_fill(theme: &Theme) -> [u8; 3] {
    content(theme)
}

/// BL9956 (owner/no-glass-menus-and-bodies), folding in BL9949 (owner/menus-solid-theme-not-blue): the central material
/// for a surface kind, from a `Theme`. Every menu, popover, card, dialog and body goes through here — one token set for
/// the top bar's menus, the Files context menu, the compositor's window and desktop menus and the core apps.
pub fn surface(kind: SurfaceKind, theme: &Theme) -> Material {
    material::material(kind, theme.dark)
}

/// BL9949/BL9956: the solid body of every MENU surface — dark #2A2A2C, light #FFFFFF, drawn OPAQUE so the wallpaper never
/// bleeds a hue into a menu (BL9956 removes the translucency the old BL9949 "96 %" left).
pub fn menu(theme: &Theme) -> [u8; 3] {
    Material::menu(theme.dark).body
}

/// BL9949/BL9956: the menu body's 1 px hairline colour (white in dark, black in light; the alpha is
/// [`sankasi_ui::material::HAIRLINE_ALPHA`], 8 %).
pub fn menu_border(theme: &Theme) -> [u8; 3] {
    Material::menu(theme.dark).hairline.unwrap_or([0, 0, 0])
}

/// BL9949/BL9956: the menu body's corner radius, 10 px.
pub fn menu_radius() -> f32 {
    sankasi_ui::material::MENU_RADIUS
}

/// BL9949: the accent pill of the item a menu hovers or selects — the theme accent, solid.
pub fn menu_hover_fill(theme: &Theme) -> [u8; 3] {
    theme.accent
}

/// BL9949: the ink on a menu's accent pill: the theme's `accent_fg` when it is a plain black or white, white otherwise
/// (the owner rule: white text on the accent).
pub fn menu_hover_ink(theme: &Theme) -> [u8; 3] {
    let fg = theme.accent_fg;
    match fg {
        [0, 0, 0] | [255, 255, 255] => fg,
        _ => [255, 255, 255],
    }
}

#[cfg(test)]
mod bl9812_tests {
    use super::*;

    /// BL9812: the token values match the owner's spec exactly, in both modes.
    #[test]
    fn bl9812_token_values_match_the_owner_spec() {
        assert_eq!(DARK_CONTENT, [0x1e, 0x1e, 0x1e], "Dark content must be #1e1e1e");
        assert_eq!(DARK_SIDEBAR, [0x25, 0x25, 0x25], "Dark sidebar must be #252525");
        assert_eq!(LIGHT_CONTENT, [255, 255, 255], "Light content must be #ffffff");
        assert_eq!(LIGHT_SIDEBAR, [0xf5, 0xf5, 0xf7], "Light sidebar must be #f5f5f7");
        assert_eq!(TERMINAL_DARK, [0, 0, 0], "Terminal in Dark is #000");
        assert_eq!(TERMINAL_LIGHT, [255, 255, 255], "Terminal in Light is white");
    }

    /// BL9812: accessors pick by theme mode and no hardcoded black leaks in
    /// (Light content is white, dark text contrast >= 7:1 by construction).
    #[test]
    fn bl9812_accessors_follow_theme_mode_with_real_contrast() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert_eq!(content(&dark), DARK_CONTENT);
        assert_eq!(sidebar(&dark), DARK_SIDEBAR);
        assert_eq!(terminal(&dark), TERMINAL_DARK);
        assert_eq!(content(&light), LIGHT_CONTENT);
        assert_eq!(sidebar(&light), LIGHT_SIDEBAR);
        assert_eq!(terminal(&light), TERMINAL_LIGHT);
        assert_eq!(body_fill(&dark), DARK_CONTENT);
        assert_eq!(body_fill(&light), LIGHT_CONTENT);
        // Text contrast on the solid bodies: dark fg on light content and
        // light fg on dark content both reach the owner's 7:1 bar.
        let cd = sankasi_ui::theme::contrast(dark.fg, DARK_CONTENT);
        let cl = sankasi_ui::theme::contrast(light.fg, LIGHT_CONTENT);
        assert!(cd >= 7.0, "dark theme fg on solid dark body must be >= 7:1, got {cd}");
        assert!(cl >= 7.0, "light theme fg on solid light body must be >= 7:1, got {cl}");
    }
}

#[cfg(test)]
mod bl9956_solid_tests {
    use super::*;

    /// BL9956/BL9949: the Theme-shaped menu face answers with the central API's values in both modes.
    #[test]
    fn bl9956_menu_face_matches_the_central_api() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert_eq!(menu(&dark), [0x2a, 0x2a, 0x2c], "dark menu body");
        assert_eq!(menu(&light), [255, 255, 255], "light menu body (BL9956 card token)");
        assert_eq!(menu_border(&dark), [255, 255, 255], "dark hairline is white");
        assert_eq!(menu_border(&light), [0, 0, 0], "light hairline is black");
        assert_eq!(menu_radius(), 10.0);
        assert_eq!(surface(SurfaceKind::Menu, &dark).body, menu(&dark));
        // The hovered item is the accent pill; its ink is white unless the accent fg is already plain.
        assert_eq!(menu_hover_fill(&dark), dark.accent);
        let ink = menu_hover_ink(&dark);
        assert!(ink == [255, 255, 255] || ink == dark.accent_fg);
    }
}