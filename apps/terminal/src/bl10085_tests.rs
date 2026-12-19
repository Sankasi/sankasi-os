//! BL10085 (design review 17 Dec): the Terminal defaults the maintainers asked for — 11 px text
//! (macOS Terminal's SF Mono 11 pt = 11 logical px), a fresh window that opens at
//! 80×24 instead of the "78×29 at full height" regression, Ctrl+T opening a tab
//! instead of falling through to the window menu, and a default shell that is the
//! user's login shell (zsh when installed, the owner's confirmed default).

use crate::config::{TermConfig, TerminalProfile};
use crate::shortcuts::{self, Handled, KEY_T};
use crate::tabs::TabManager;
use sankasi_toolkit::text::FontCache;

/// A clipboard that stores nothing, like a compositor that hands a client back
/// nothing of its selection.
#[derive(Default)]
struct NoClip;
impl shortcuts::ClipboardIo for NoClip {
    fn set_text(&mut self, _text: &str) {}
    fn read_text(&mut self) -> Option<String> {
        None
    }
}

/// The default text is 11 px — the owner: "why are the fonts still bigger".
#[test]
fn bl10085_default_font_is_11_px() {
    assert_eq!(TermConfig::default().font_size, 11.0);
    assert_eq!(TermConfig::DEFAULT_FONT, 11.0);
    assert_eq!(
        TerminalProfile::default().font_size,
        11.0,
        "the macOS-style profile follows the same default"
    );
}

/// Saved earlier loops' defaults migrate to the owner's: the 13/16/17/20 px
/// presets (and BL9984's 18 px) become 11 px, and the frames that never opened
/// 80×24 (BL9984's 648×464, BL10038's 800×696) become the 80×24 frame. A size
/// or frame the user chose themselves is kept.
#[test]
fn bl10085_legacy_defaults_migrate() {
    for legacy in [13.0f32, 16.0, 17.0, 18.0, 20.0] {
        let mut cfg = TermConfig::default();
        cfg.font_size = legacy;
        cfg.migrate_legacy_defaults();
        assert_eq!(cfg.font_size, 11.0, "{legacy} px is a migrated default");
    }
    for kept in [12.0f32, 14.0, 24.0] {
        let mut cfg = TermConfig::default();
        cfg.font_size = kept;
        cfg.migrate_legacy_defaults();
        assert_eq!(cfg.font_size, kept, "{kept} px is the user's own size and is kept");
    }
    for (w, h) in [(648u32, 464u32), (800, 696)] {
        let mut cfg = TermConfig::default();
        cfg.width = w;
        cfg.height = h;
        cfg.migrate_legacy_defaults();
        assert_eq!(
            (cfg.width, cfg.height),
            TermConfig::default_frame(),
            "the {w}x{h} frame never opened 80x24 and migrates"
        );
    }
    let mut cfg = TermConfig::default();
    cfg.width = 700;
    cfg.height = 500;
    cfg.migrate_legacy_defaults();
    assert_eq!((cfg.width, cfg.height), (700, 500), "a frame the user saved is kept");
}

/// A fresh config opens a window whose grid is exactly 80 columns × 24 rows, on
/// the real layout path: Tab::new's initial grid and apply_font_px's resize
/// (the path the window's first layout takes) both land on 80×24 at the 11 px
/// default, and the saved-frame floor is that same frame.
#[test]
fn bl10085_fresh_window_is_80_by_24() {
    let config = TermConfig::default();
    let (w, h) = (config.width, config.height);
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    // Tab::new: the initial grid from the config frame.
    let (cols, rows) = (tabs.active().unwrap().state.cols, tabs.active().unwrap().state.rows);
    assert_eq!((cols, rows), (80, 24), "the initial grid is 80x24 at the default frame");
    // apply_font_px: the grid the window's layout settles on.
    let mut font = FontCache::new(config.font_size);
    tabs.active_tab_mut().apply_font_px(config.font_size, w, h);
    let _ = &mut font;
    let (cols, rows) = (tabs.active().unwrap().state.cols, tabs.active().unwrap().state.rows);
    assert_eq!((cols, rows), (80, 24), "the laid-out grid is 80x24");
    // The BL4915 floor is now the owner's default frame, not a 100x30 guess.
    assert_eq!(
        (TermConfig::MIN_WINDOW_WIDTH, TermConfig::MIN_WINDOW_HEIGHT),
        TermConfig::default_frame(),
        "the floor and the default frame are the same 80x24 frame"
    );
}

/// Ctrl+T opens a new tab (the owner's the test machine complaint: it opened the window menu
/// instead). The compositor passes a plain Ctrl+T through to a focused Terminal
/// (owns_tab_keys claims it only for Chat and tab groups); here it makes the
/// tab, and Ctrl+Shift+T keeps working (BL667).
#[test]
fn bl10085_ctrl_t_opens_a_tab() {
    let mut config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    assert_eq!(tabs.len(), 1);
    let mut font = FontCache::new(config.font_size);
    let mut clip = NoClip;
    let win = (config.width, config.height);
    let handled = shortcuts::handle(
        KEY_T, true, false, &mut config, &mut font, &mut tabs, &mut clip, win,
    );
    assert_eq!(handled, Handled::Redraw, "plain Ctrl+T is the Terminal's");
    assert_eq!(tabs.len(), 2, "Ctrl+T added a tab");
    let handled = shortcuts::handle(
        KEY_T, true, true, &mut config, &mut font, &mut tabs, &mut clip, win,
    );
    assert_eq!(handled, Handled::Redraw);
    assert_eq!(tabs.len(), 3, "Ctrl+Shift+T still adds a tab (BL667)");
}

/// The default shell: zsh when installed (sankasi-core depends on it), else the
/// user's login shell — never a hard-coded /bin/bash for a user who chose
/// another shell.
#[test]
fn bl10085_shell_follows_the_owner_and_the_user() {
    let shell = TermConfig::default_shell_path();
    if std::path::Path::new("/bin/zsh").is_file() {
        assert_eq!(shell, "/bin/zsh", "the owner's confirmed default when installed");
    } else {
        assert!(!shell.is_empty(), "a usable shell even without zsh");
    }
}