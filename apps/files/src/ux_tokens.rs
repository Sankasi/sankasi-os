//! BL1619: the Files typography and spacing tokens of docs/design/files-browser-ux.txt pp.12-13, in one place. Colours are not
//! here: they come from the OS theme tokens (`Theme::token`), never from literals.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_toolkit::text::FontCache;

/// One typography role: size and line height in logical px, CSS weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeRole {
    pub name: &'static str,
    pub size: f32,
    pub line: f32,
    pub weight: u16,
}

impl TypeRole {
    /// A font cache for the role (logical px; the renderer scales it).
    pub fn font(&self) -> FontCache {
        FontCache::with_weight(self.size, self.weight)
    }
}

const fn role(name: &'static str, size: f32, line: f32, weight: u16) -> TypeRole {
    TypeRole { name, size, line, weight }
}

pub const PAGE_HEADING: TypeRole = role("page heading", 22.0, 30.0, 600);
pub const APP_TITLE: TypeRole = role("app title", 12.0, 18.0, 600);
pub const SECTION_HEADING: TypeRole = role("section heading", 16.0, 24.0, 600);
// BL5185: weight raised from 500 to 600 so filenames stand out more clearly
// from metadata (400) — stronger visual hierarchy per macOS review item 4.
pub const LIST_FILENAME: TypeRole = role("list filename", 13.0, 20.0, 600);
// BL5290 (defect/10-files): metadata raised from 11px/400 to 12px/500 so
// size, type and modified columns are readable on frosted card surfaces
// instead of "extremely thin and faint" per the 2/5 review.
pub const METADATA: TypeRole = role("metadata", 12.0, 18.0, 500);
pub const TOOLBAR_LABEL: TypeRole = role("toolbar label", 12.0, 18.0, 500);
pub const SIDEBAR_ROW: TypeRole = role("sidebar row", 12.0, 18.0, 500);
pub const MENU_ITEM: TypeRole = role("menu item", 13.0, 20.0, 400);
pub const TOOLTIP_TOAST: TypeRole = role("tooltip/toast", 11.0, 17.0, 400);
pub const INSPECTOR_HEADING: TypeRole = role("inspector heading", 15.0, 22.0, 600);
pub const STATUS: TypeRole = role("status", 11.0, 17.0, 500);
pub const MONO: TypeRole = role("mono", 11.0, 18.0, 500);

pub const ROLES: [TypeRole; 12] = [
    PAGE_HEADING, APP_TITLE, SECTION_HEADING, LIST_FILENAME, METADATA, TOOLBAR_LABEL,
    SIDEBAR_ROW, MENU_ITEM, TOOLTIP_TOAST, INSPECTOR_HEADING, STATUS, MONO,
];

/// 4 px base grid: every spacing value is a multiple of it.
pub const GRID: i32 = 4;
/// Default and minimum window size (logical px).
pub const DEFAULT_WINDOW: (u32, u32) = (1120, 760);
pub const MIN_WINDOW: (u32, u32) = (820, 560);
/// Inclusive ranges from the spacing table.
pub const TITLE_BAR_H: (i32, i32) = (40, 44);
pub const TOOLBAR_H: (i32, i32) = (44, 48);
pub const SIDEBAR_W: (i32, i32) = (220, 248);
/// The sidebar is never resizable below this.
pub const SIDEBAR_FLOOR: i32 = 200;
pub const INSPECTOR_W: (i32, i32) = (280, 340);
pub const BUTTON_H: (i32, i32) = (34, 40);
/// Smallest pointer target.
pub const MIN_TARGET: i32 = 40;
/// Corner radii: inputs, cards, dialogs.
pub const RADIUS_INPUT: i32 = 8;
pub const RADIUS_CARD: i32 = 12;
pub const RADIUS_DIALOG: i32 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    /// BL2037: every Files typography role matches the spec table from
    /// docs/design/files-browser-ux.txt p.12 exactly — size, line height
    /// and weight. A failure names the role so the operator knows which
    /// token drifted from the design.
    #[test]
    fn bl2037_typography_roles_match_the_spec_table() {
        // (role constant, expected size, expected line height, expected weight)
        let spec: &[(&TypeRole, f32, f32, u16)] = &[
            (&PAGE_HEADING,      22.0, 30.0, 600),
            (&APP_TITLE,         12.0, 18.0, 600),
            (&SECTION_HEADING,   16.0, 24.0, 600),
            // BL5185: LIST_FILENAME weight raised to 600 for stronger hierarchy.
            (&LIST_FILENAME,     13.0, 20.0, 600),
            // BL5290: metadata raised from 11/400 to 12/18/500 for readability on frosted card surfaces
            (&METADATA,          12.0, 18.0, 500),
            (&TOOLBAR_LABEL,     12.0, 18.0, 500),
            (&SIDEBAR_ROW,       12.0, 18.0, 500),
            (&MENU_ITEM,         13.0, 20.0, 400),
            (&TOOLTIP_TOAST,     11.0, 17.0, 400),
            (&INSPECTOR_HEADING, 15.0, 22.0, 600),
            (&STATUS,            11.0, 17.0, 500),
            (&MONO,              11.0, 18.0, 500),
        ];
        for &(role, want_size, want_line, want_weight) in spec {
            assert!(
                (role.size - want_size).abs() < f32::EPSILON,
                "BL2037: {} size must be {} px, got {}",
                role.name, want_size, role.size
            );
            assert!(
                (role.line - want_line).abs() < f32::EPSILON,
                "BL2037: {} line height must be {} px, got {}",
                role.name, want_line, role.line
            );
            assert_eq!(
                role.weight, want_weight,
                "BL2037: {} weight must be {}, got {}",
                role.name, want_weight, role.weight
            );
        }
    }

    /// BL2037: the FontCache produced by each role carries the correct
    /// size so widgets that call `.font()` get the right computed style
    /// without further adjustment. Weight is set at construction via
    /// `with_weight` and is not exposed as a public accessor.
    #[test]
    fn bl2037_role_font_cache_carries_the_correct_size() {
        for role in &ROLES {
            let font = role.font();
            assert!(
                (font.size_px() - role.size).abs() < f32::EPSILON,
                "BL2037: {} font cache size must be {} px, got {}",
                role.name, role.size, font.size_px()
            );
        }
    }
}
