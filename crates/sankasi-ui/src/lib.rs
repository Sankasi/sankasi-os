//! The part of the former `sankasi-ui` engine that the compositor needs: theme tokens (design/tokens.json), vector icons
//! and app icons (fx), and the `Rect` type. Nothing else of the engine is carried over.
pub mod first_boot;
pub mod layout_direction;
/// BL3277: Hebrew locale — RTL mirroring, DD/MM/YYYY, Sunday week start.
pub mod bl3277_hebrew_locale;
pub mod password_strength;
pub mod pointer;
pub mod display_scale;
pub mod fx;
pub mod theme;
pub mod font_scale;
pub mod auto_theme;
pub mod time_format;
/// BL9956 (owner/no-glass-menus-and-bodies): the one central solid-material API.
pub mod material;

pub mod node {
    #[derive(Clone, Copy, Default, Debug, PartialEq)]
    pub struct Rect {
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
    }
    impl Rect {
        pub fn contains(&self, x: f32, y: f32) -> bool {
            x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
        }
    }
}

pub mod build {
    /// The role colour of an app's monogram icon (an app with no icon of its own): FNV-1a of its id over six roles.
    pub fn monogram_tone(id: &str) -> &'static str {
        const TONES: [&str; 6] = ["accent", "violet", "ok", "warn", "danger", "info"];
        let mut h: u32 = 0x811c9dc5;
        for b in id.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x01000193);
        }
        TONES[(h % 6) as usize]
    }
}
