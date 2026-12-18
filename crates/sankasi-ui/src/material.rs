//! BL9956 (owner/no-glass-menus-and-bodies): the ONE central material API.
//!
//! The owner's decision of 15 Dec 2026 ("let's remove glass-styled menus and body") overrides the BL5164-5166 frosted cards
//! and every glass body/menu row: NO glass, translucency or blur on menus, context menus, popovers (Wi-Fi, Sound, Battery,
//! Control Centre, Notification Centre, calendar), the launcher panel, dialogs, sheets, OSD, window bodies, cards, tabs or
//! list backgrounds. Those surfaces take a SOLID theme material from here.
//!
//! BL10072 (design review 17 Dec 2026: "why did the glass theme come back in all windows? it should be the dark/light theme"): the
//! 15 Dec exception is withdrawn: NO glass anywhere in windows. The app sidebars are solid `#262628` dark / `#F2F2F7` light
//! and the top bar is BL10023's solid black bar; `glass` is false for every kind.
//!
//! One token set, both themes, so the compositor (which has no `Theme`, only `windows_dark`), the top bar, the toolkit and
//! the core apps all agree on the same colours:
//!
//! | Kind                  | Dark        | Light       |
//! |-----------------------|-------------|-------------|
//! | Window body           | `#1E1E1E`    | `#F5F5F5`    |
//! | Card / Menu / Popover | `#2A2A2C`    | `#FFFFFF`    |
//! | Separator / row hover | `#3A3A3C`    | `#E5E5EA`    |
//!
//! Floating surfaces (Card, Menu, Popover, Sheet, Osd) carry a 1 px hairline border — white at 8 % in dark
//! (`#FFFFFF14`), black at 8 % in light (`#00000014`) — and a macOS-like soft shadow drawn by the caller.

/// The solid window body, dark: "#1e1e1e".
pub const WINDOW_DARK: [u8; 3] = [0x1e, 0x1e, 0x1e];
/// The solid window body, light: "#f5f5f5".
pub const WINDOW_LIGHT: [u8; 3] = [0xf5, 0xf5, 0xf5];
/// Cards, menus and popovers, dark: "#2a2a2c".
pub const CARD_DARK: [u8; 3] = [0x2a, 0x2a, 0x2c];
/// Cards, menus and popovers, light: "#ffffff".
pub const CARD_LIGHT: [u8; 3] = [0xff, 0xff, 0xff];
/// Separators and row hover, dark: "#3a3a3c".
pub const SEPARATOR_DARK: [u8; 3] = [0x3a, 0x3a, 0x3c];
/// Separators and row hover, light: "#e5e5ea".
pub const SEPARATOR_LIGHT: [u8; 3] = [0xe5, 0xe5, 0xea];
/// The 1 px hairline on a floating surface, dark: white.
pub const HAIRLINE_DARK: [u8; 3] = [0xff, 0xff, 0xff];
/// The 1 px hairline on a floating surface, light: black.
pub const HAIRLINE_LIGHT: [u8; 3] = [0, 0, 0];
/// The hairline opacity: 8 % ("#FFFFFF14" / "#00000014").
pub const HAIRLINE_ALPHA: f32 = 0x14 as f32 / 255.0;
/// BL10072: the solid app sidebar, dark: "#262628".
pub const SIDEBAR_DARK: [u8; 3] = [0x26, 0x26, 0x28];
/// BL10072: the solid app sidebar, light: "#F2F2F7".
pub const SIDEBAR_LIGHT: [u8; 3] = [0xF2, 0xF2, 0xF7];
/// BL10072 / BL10023: the top bar, solid near-black in both looks: "#1C1C1E".
pub const BAR: [u8; 3] = [0x1C, 0x1C, 0x1E];
/// The menu body's corner radius: 10 px (BL9949).
pub const MENU_RADIUS: f32 = 10.0;

/// A surface's kind, mapped by [`material`] to its solid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// A window body (app content plane, window background).
    Window,
    /// A card, tile or list background.
    Card,
    /// A menu: top-bar app menu, dbusmenu, context menu, window/desktop/toolbar menu, launcher tile menu.
    Menu,
    /// A popover: Wi-Fi, Sound, Battery, Control Centre, Notification Centre, calendar.
    Popover,
    /// A modal dialog or a portal sheet.
    Sheet,
    /// The volume/brightness OSD.
    Osd,
    /// A separator line or a hovered/selected row inside a list.
    Separator,
    /// The top bar: solid black (BL10023, BL10072).
    Bar,
    /// An app sidebar: solid #262628 / #F2F2F7 (BL10072).
    Sidebar,
}

/// One solid material: the body colour a surface fills with, its hairline and whether it may show the blurred wallpaper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// The solid body colour (always opaque — BL9956 removes translucency from these surfaces).
    pub body: [u8; 3],
    /// The 1 px hairline colour (`None` for the flat, non-floating kinds).
    pub hairline: Option<[u8; 3]>,
    /// The hairline opacity.
    pub hairline_alpha: f32,
    /// False for every kind since BL10072 (it was true for the bar and the sidebars): no surface may draw a
    /// blurred-wallpaper backdrop.
    pub glass: bool,
    /// True for the floating surfaces (Card, Menu, Popover, Sheet, Osd): the caller draws a macOS-like soft shadow.
    pub shadow: bool,
}

/// The material for `kind` in `dark` mode: the one central answer to "what colour is this surface, and may it be glass?".
pub fn material(kind: SurfaceKind, dark: bool) -> Material {
    let (body, hairline, glass, shadow) = match kind {
        SurfaceKind::Window => (if dark { WINDOW_DARK } else { WINDOW_LIGHT }, None, false, false),
        SurfaceKind::Card | SurfaceKind::Menu | SurfaceKind::Popover => {
            (if dark { CARD_DARK } else { CARD_LIGHT }, Some(if dark { HAIRLINE_DARK } else { HAIRLINE_LIGHT }), false, true)
        }
        SurfaceKind::Sheet | SurfaceKind::Osd => {
            (if dark { CARD_DARK } else { CARD_LIGHT }, Some(if dark { HAIRLINE_DARK } else { HAIRLINE_LIGHT }), false, true)
        }
        SurfaceKind::Separator => (if dark { SEPARATOR_DARK } else { SEPARATOR_LIGHT }, None, false, false),
        // BL10072: solid like everything else: the sidebar its own grey, the bar BL10023's black
        SurfaceKind::Sidebar => (if dark { SIDEBAR_DARK } else { SIDEBAR_LIGHT }, None, false, false),
        SurfaceKind::Bar => (BAR, None, false, false),
    };
    Material {
        body,
        hairline,
        hairline_alpha: HAIRLINE_ALPHA,
        glass,
        shadow,
    }
}

impl Material {
    /// The solid window body.
    pub fn window(dark: bool) -> Material {
        material(SurfaceKind::Window, dark)
    }
    /// The solid card/tile/list body.
    pub fn card(dark: bool) -> Material {
        material(SurfaceKind::Card, dark)
    }
    /// The solid menu body.
    pub fn menu(dark: bool) -> Material {
        material(SurfaceKind::Menu, dark)
    }
    /// The solid popover body.
    pub fn popover(dark: bool) -> Material {
        material(SurfaceKind::Popover, dark)
    }
    /// The body colour alone, for callers that only need the RGB.
    pub fn body_colour(&self) -> [u8; 3] {
        self.body
    }
    /// True when this surface may show the blurred wallpaper (only the top bar and sidebars).
    pub fn is_glass(&self) -> bool {
        self.glass
    }
}

#[cfg(test)]
mod bl9956_tests {
    use super::*;

    /// BL9956: the token values match the owner's decision exactly, in both modes.
    #[test]
    fn bl9956_token_values_match_the_owner_decision() {
        assert_eq!(WINDOW_DARK, [0x1e, 0x1e, 0x1e], "Dark window body must be #1e1e1e");
        assert_eq!(WINDOW_LIGHT, [0xf5, 0xf5, 0xf5], "Light window body must be #f5f5f5");
        assert_eq!(CARD_DARK, [0x2a, 0x2a, 0x2c], "Dark card/menu must be #2a2a2c");
        assert_eq!(CARD_LIGHT, [255, 255, 255], "Light card/menu must be #ffffff");
        assert_eq!(SEPARATOR_DARK, [0x3a, 0x3a, 0x3c], "Dark separator must be #3a3a3c");
        assert_eq!(SEPARATOR_LIGHT, [0xe5, 0xe5, 0xea], "Light separator must be #e5e5ea");
        // The menu IS the card: BL9949's menu row is folded into this one.
        assert_eq!(Material::menu(true).body, Material::card(true).body);
        assert_eq!(Material::menu(false).body, Material::card(false).body);
    }

    /// BL9956: the hairline is 1 px, white 8 % in dark and black 8 % in light, on every floating surface.
    #[test]
    fn bl9956_floating_surfaces_carry_the_eight_percent_hairline() {
        for kind in [
            SurfaceKind::Card,
            SurfaceKind::Menu,
            SurfaceKind::Popover,
            SurfaceKind::Sheet,
            SurfaceKind::Osd,
        ] {
            let d = material(kind, true);
            let l = material(kind, false);
            assert_eq!(d.hairline, Some(HAIRLINE_DARK), "{kind:?} dark hairline");
            assert_eq!(l.hairline, Some(HAIRLINE_LIGHT), "{kind:?} light hairline");
            assert!((d.hairline_alpha - 0x14 as f32 / 255.0).abs() < 1e-6, "{kind:?} hairline alpha");
            assert!(d.shadow, "{kind:?} is a floating surface and casts a soft shadow");
        }
        assert_eq!(Material::window(true).hairline, None);
        assert!(!Material::window(false).shadow);
    }

    /// BL9956 + BL10072: no surface is glass any more, the top bar and the app sidebars included (design review 17 Dec); the sidebar
    /// is the solid #262628 / #F2F2F7 and the bar the solid #1C1C1E.
    #[test]
    fn bl10072_nothing_is_glass_and_the_sidebar_and_bar_are_solid() {
        for dark in [true, false] {
            assert_eq!(material(SurfaceKind::Sidebar, dark).body, if dark { [0x26, 0x26, 0x28] } else { [0xF2, 0xF2, 0xF7] });
            assert_eq!(material(SurfaceKind::Bar, dark).body, [0x1C, 0x1C, 0x1E]);
            for kind in [
                SurfaceKind::Bar,
                SurfaceKind::Sidebar,
                SurfaceKind::Window,
                SurfaceKind::Card,
                SurfaceKind::Menu,
                SurfaceKind::Popover,
                SurfaceKind::Sheet,
                SurfaceKind::Osd,
                SurfaceKind::Separator,
            ] {
                assert!(
                    !material(kind, dark).is_glass(),
                    "{kind:?} must NOT be glass in mode dark={dark}"
                );
            }
        }
    }

    /// BL9956: the menu corner radius stays the BL9949 10 px.
    #[test]
    fn bl9956_menu_radius_is_ten_px() {
        assert_eq!(MENU_RADIUS, 10.0);
    }
}