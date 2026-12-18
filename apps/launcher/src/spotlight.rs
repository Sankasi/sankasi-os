//! BL10036: shared geometry and keyboard contract for the global Spotlight panel.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction { Close, MoveSelection, Open, Reveal, Copy, Web, NextCategory, JumpCategory }

pub const CATEGORIES: [&str; 9] = [
    "Top Hit", "Applications", "Settings", "Documents", "Folders", "Calculator", "Definitions", "Menu Items", "Recent",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry { pub field: (i32, i32, u32, u32), pub panel: (i32, i32, u32, u32), pub list: (i32, i32, u32, u32), pub preview: (i32, i32, u32, u32) }

pub fn geometry(width: u32, height: u32) -> Geometry {
    let field_w = 680u32.min(width.saturating_sub(32));
    let field_x = ((width - field_w) / 2) as i32;
    let field_y = (height as f32 * 0.22) as i32;
    let field = (field_x, field_y, field_w, 52);
    let panel_w = field_w;
    let panel_h = 420u32.min(height.saturating_sub(field_y as u32 + 24));
    let panel = (field_x, field_y + 60, panel_w, panel_h);
    let list_w = panel_w * 3 / 5;
    let list = (panel.0, panel.1, list_w, panel.3);
    let preview = (panel.0 + list_w as i32, panel.1, panel_w - list_w, panel.3);
    Geometry { field, panel, list, preview }
}

pub fn key_action(mods: u32, key: u32) -> Option<KeyAction> {
    match (mods, key) {
        (_, 1) => Some(KeyAction::Close), // Escape
        (4, 28) => Some(KeyAction::Reveal), // Ctrl+Enter
        (_, 28) => Some(KeyAction::Open), // Enter
        (4, 46) => Some(KeyAction::Copy), // Ctrl+C
        (4, 48) => Some(KeyAction::Web), // Ctrl+B
        (4, 103) | (4, 108) => Some(KeyAction::JumpCategory),
        (_, 103) | (_, 108) => Some(KeyAction::MoveSelection), // Up/Down
        (_, 15) => Some(KeyAction::NextCategory), // Tab
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl10036_spotlight_is_centred_and_splits_list_preview() {
        let g = geometry(1920, 1080);
        assert_eq!(g.field.2, 680);
        assert_eq!(g.field.3, 52);
        assert_eq!(g.field.0, (1920 - 680) as i32 / 2);
        assert!(g.preview.2 > 0 && g.list.2 > g.preview.2);
        assert_eq!(CATEGORIES[0], "Top Hit");
        assert_eq!(CATEGORIES[8], "Recent");
    }

    #[test]
    fn bl10036_spotlight_keyboard_contract() {
        assert_eq!(key_action(0, 1), Some(KeyAction::Close));
        assert_eq!(key_action(0, 28), Some(KeyAction::Open));
        assert_eq!(key_action(4, 28), Some(KeyAction::Reveal));
        assert_eq!(key_action(4, 46), Some(KeyAction::Copy));
        assert_eq!(key_action(4, 48), Some(KeyAction::Web));
        assert_eq!(key_action(0, 15), Some(KeyAction::NextCategory));
    }
}
