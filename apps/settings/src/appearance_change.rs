//! BL4900: confirm-or-revert for Appearance changes. Picking a theme mode, an accent colour or a text size applies at once (the
//! preview stays live, BL4461) and the change is held in memory as an undo: a toast offers Undo for 30 s (the shared undo toast,
//! BL3472's window), after which the change is confirmed. Undo restores the previous values through the same setters the change
//! used, so the platform look file, gsettings and the compositor signal all follow (BL177, BL1972).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::bl3337_defaults_reset::{UndoSnapshot, UNDO_TOAST_MS};
use crate::desktop_config as dc;
use std::cell::RefCell;

/// The appearance fields an undo can restore, snapshotted before the change. BL9881 added the Multicolor
/// accent flag: picking a colour circle turns it off, so an undo must put it back.
type Snapshot = (String, String, u32, bool);

fn snap(c: &dc::DesktopConfig) -> Snapshot {
    (c.theme_mode.clone(), c.accent_colour.clone(), c.font_size, c.accent_multicolor)
}

struct Undo {
    before: Snapshot,
    window: UndoSnapshot,
}

thread_local! {
    static UNDO: RefCell<Option<Undo>> = const { RefCell::new(None) };
}

/// Run `change`, and when it altered any appearance setting hold it as an undo for 30 s.
fn begin(change: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    let before = snap(&dc::load());
    let message = change()?;
    if snap(&dc::load()) == before {
        return Ok(message); // nothing changed (e.g. the same colour picked again): nothing to revert
    }
    UNDO.with(|u| {
        *u.borrow_mut() = Some(Undo { before, window: UndoSnapshot { previous_values: Vec::new(), remaining_ms: UNDO_TOAST_MS } });
    });
    Ok(message)
}

/// BL4900: an appearance mode change (dark, light, auto) the person can undo.
pub fn theme(mode: &str) -> Result<String, String> {
    begin(|| dc::set_theme_mode(mode).map(|_| format!("theme {mode}")))
}

/// BL4900: the Palette row's cycle, as one undoable change.
pub fn theme_cycle() -> Result<String, String> {
    let next = match dc::load().theme_mode.as_str() {
        "dark" => "light",
        "light" => "auto",
        _ => "dark",
    };
    theme(next)
}

/// BL4900: an accent colour change the person can undo.
pub fn accent(hex: &str) -> Result<String, String> {
    begin(|| dc::set_accent_colour(hex).map(|_| format!("accent {hex}")))
}

/// BL4900: a text size change the person can undo.
pub fn font_size(pt: u32) -> Result<String, String> {
    begin(|| dc::set_font_size(pt).map(|_| format!("font size {pt}")))
}

/// Whether an appearance change is still within its undo window.
pub fn pending() -> bool {
    UNDO.with(|u| u.borrow().as_ref().is_some_and(|u| u.window.is_active()))
}

/// The undo toast's label while an appearance change can be undone.
pub fn toast_label() -> Option<String> {
    UNDO.with(|u| {
        u.borrow().as_ref().filter(|u| u.window.is_active()).map(|_| "Appearance changed".to_string())
    })
}

/// The pointer rests on the toast: the 30 s window starts again.
pub fn hold() {
    UNDO.with(|u| {
        if let Some(u) = u.borrow_mut().as_mut() {
            u.window.remaining_ms = UNDO_TOAST_MS;
        }
    });
}

/// Advance the undo window by `delta_ms`; true while it is still running. When it runs out the change is confirmed.
pub fn tick(delta_ms: u64) -> bool {
    let mut alive = false;
    UNDO.with(|u| {
        let mut u = u.borrow_mut();
        if let Some(pending) = u.as_mut() {
            alive = pending.window.tick(delta_ms);
            if !alive {
                *u = None;
            }
        }
    });
    alive
}

/// The toast's Undo: put every appearance setting that the change touched back through its own setter.
pub fn undo_last() -> Result<String, String> {
    let before = UNDO.with(|u| u.borrow_mut().take()).ok_or("Nothing to undo")?.before;
    let (mode, accent_hex, size, multicolor) = (before.0.clone(), before.1.clone(), before.2, before.3);
    let now = dc::load();
    let result = (|| {
        if now.theme_mode != mode {
            dc::set_theme_mode(&mode)?;
        }
        if now.accent_colour != accent_hex || now.accent_multicolor != multicolor {
            // BL9881: set_accent_colour turns Multicolor off, so the flag is put back afterwards when the
            // change had it on (picking the wheel then Undo).
            dc::set_accent_colour(&accent_hex)?;
            if multicolor && !now.accent_multicolor {
                dc::set_accent_multicolor(true)?;
            }
        }
        if now.font_size != size {
            dc::set_font_size(size)?;
        }
        Ok(())
    })();
    if result.is_err() {
        // keep the undo offer: the person can try again while the window runs
        UNDO.with(|slot| *slot.borrow_mut() = Some(Undo { before, window: UndoSnapshot { previous_values: Vec::new(), remaining_ms: UNDO_TOAST_MS } }));
        return result.map(|_| String::new());
    }
    Ok("appearance restored".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        UNDO.with(|u| *u.borrow_mut() = None);
    }

    #[test]
    fn bl4900_theme_change_offers_revert_and_undo_restores() {
        reset();
        let before = dc::load().theme_mode;
        let other = if before == "dark" { "light" } else { "dark" };
        theme(other).unwrap();
        assert_eq!(dc::load().theme_mode, other);
        assert!(pending(), "the change must sit in an undo window");
        assert_eq!(toast_label().as_deref(), Some("Appearance changed"));
        undo_last().unwrap();
        assert_eq!(dc::load().theme_mode, before, "undo restores the previous mode");
        assert!(!pending());
    }

    #[test]
    fn bl4900_accent_change_reverts_to_previous_colour() {
        reset();
        let colours = dc::available_accent_colours();
        let original = dc::load().accent_colour;
        let other = colours.iter().map(|(h, _)| *h).find(|h| *h != original).expect("a second accent");
        accent(other).unwrap();
        assert_eq!(dc::load().accent_colour, other);
        undo_last().unwrap();
        assert_eq!(dc::load().accent_colour, original);
        assert!(!dc::load().accent_multicolor);
    }

    /// BL9881: the wheel is the selection; picking a colour circle (which turns the wheel off) and
    /// Undo puts the wheel back, with the circle underneath untouched.
    #[test]
    fn bl9881_multicolor_is_restored_by_undo() {
        reset();
        let colours = dc::available_accent_colours();
        let original = dc::load().accent_colour;
        let other = colours.iter().map(|(h, _)| *h).find(|h| *h != original).expect("a second accent");
        let _ = accent(other);
        assert!(!dc::load().accent_multicolor, "the circle turned the wheel off");
        // A new change starts from here: the wheel on with a circle underneath.
        dc::set_accent_colour(&original).unwrap();
        dc::set_accent_multicolor(true).unwrap();
        let back = colours.iter().map(|(h, _)| *h).find(|h| *h != original).expect("a second accent");
        let _ = accent(back);
        undo_last().unwrap();
        let cfg = dc::load();
        assert_eq!(cfg.accent_colour, original);
        assert!(cfg.accent_multicolor, "undo restores the wheel");
        // And the other way round: an undo that turns the wheel off leaves it off.
        dc::set_accent_colour(&original).unwrap();
        let _ = accent(back);
        undo_last().unwrap();
        let cfg = dc::load();
        assert_eq!(cfg.accent_colour, original);
        assert!(!cfg.accent_multicolor, "the restored state had no wheel");
        reset();
    }

    #[test]
    fn bl4900_expiry_confirms_the_change_and_toast_goes() {
        reset();
        let before = dc::load().theme_mode;
        let other = if before == "dark" { "light" } else { "dark" };
        theme(other).unwrap();
        assert!(tick(UNDO_TOAST_MS - 1));
        assert!(toast_label().is_some());
        assert!(!tick(1), "the window closed");
        assert!(toast_label().is_none());
        assert_eq!(dc::load().theme_mode, other, "the expiry confirms the change");
    }

    #[test]
    fn bl4900_text_size_change_reverts() {
        reset();
        let before = dc::load().font_size;
        let other = if before >= 24 { 10 } else { before + 1 };
        font_size(other).unwrap();
        assert_eq!(dc::load().font_size, other);
        undo_last().unwrap();
        assert_eq!(dc::load().font_size, before);
    }

    #[test]
    fn bl4900_repeated_identical_pick_starts_no_undo() {
        reset();
        let hex = dc::load().accent_colour;
        accent(&hex).unwrap();
        assert!(toast_label().is_none(), "no change, nothing to revert");
    }

    /// BL4900: the undo toast renders with a working Undo control while an appearance change is on offer.
    #[test]
    fn bl4900_undo_toast_renders_with_undo_control() {
        reset();
        let before = dc::load().theme_mode;
        let other = if before == "dark" { "light" } else { "dark" };
        theme(other).unwrap();
        crate::panels::hits::clear();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = sankasi_toolkit::render::Renderer::new(900, 600);
        buf.clear(sankasi_ui::theme::Theme::dark().bg);
        crate::panels::links_ui::draw_toasts(&mut buf, &sankasi_ui::theme::Theme::dark(), &mut font, std::time::Instant::now());
        assert!(crate::panels::hits::all().iter().any(|h| h.act == crate::panels::hits::Act::PaneResetUndo), "the toast's Undo is a control");
        undo_last().unwrap();
    }
}
