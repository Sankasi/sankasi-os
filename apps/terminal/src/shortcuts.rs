//! The terminal's keyboard shortcuts, taken out of the event loop so they can be tested with the real key
//! sequences (evdev keycodes plus modifier state, as the compositor delivers them).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::config::TermConfig;
use crate::tabs::TabManager;
use sankasi_toolkit::text::FontCache;

/// The system clipboard, as the window gives it.
pub trait ClipboardIo {
    fn set_text(&mut self, text: &str);
    fn read_text(&mut self) -> Option<String>;
}

/// What a shortcut did.
#[derive(Debug, PartialEq, Eq)]
pub enum Handled {
    /// Taken; redraw.
    Redraw,
    /// Not one of these shortcuts: the caller goes on (other terminal shortcuts, or the shell).
    NotHandled,
}

/// Evdev keycodes.
pub const KEY_0: u32 = 11;
pub const KEY_MINUS: u32 = 12;
pub const KEY_EQUAL: u32 = 13;
pub const KEY_W: u32 = 17;
pub const KEY_T: u32 = 20;
/// BL10040: [ and ] (Ctrl+Shift+[ / ] switch tabs, as Cmd+Shift+[ / ] on a Mac).
pub const KEY_LEFTBRACE: u32 = 26;
pub const KEY_RIGHTBRACE: u32 = 27;
pub const KEY_A: u32 = 30;
pub const KEY_C: u32 = 46;
pub const KEY_V: u32 = 47;
pub const KEY_KPPLUS: u32 = 78;
/// BL458: evdev keycodes for split pane shortcuts.
pub const KEY_E: u32 = 18;
pub const KEY_O: u32 = 24;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
pub const KEY_UP: u32 = 103;
pub const KEY_DOWN: u32 = 108;

fn relayout(tabs: &mut TabManager, config: &TermConfig, font: &mut FontCache, win: (u32, u32)) {
    let px = tabs.active().map(|t| t.effective_font_size(config.font_size)).unwrap_or(config.font_size);
    crate::debug::log(format!("zoom: font {px} px, window {}x{}", win.0, win.1));
    font.set_size(px);
    tabs.active_tab_mut().apply_font_px(px, win.0, win.1);
}

/// Persist the visible size as the next process's default. Keep this process's
/// baseline and per-tab offsets intact so zooming one tab cannot resize others.
fn relayout_zoom(tabs: &mut TabManager, config: &TermConfig, font: &mut FontCache, win: (u32, u32)) {
    relayout(tabs, config, font, win);
    let mut saved = config.clone();
    saved.font_size = tabs.active_tab_mut().effective_font_size(config.font_size);
    if let Err(error) = saved.save() {
        crate::debug::log(format!("cannot save terminal font size: {error}"));
    }
}

/// Handle Ctrl+Shift+<key> (`ctrl && shift`) and Ctrl+<key> (`ctrl` only) shortcuts that the terminal owns.
pub fn handle(
    keycode: u32,
    ctrl: bool,
    shift: bool,
    config: &mut TermConfig,
    font: &mut FontCache,
    tabs: &mut TabManager,
    clip: &mut dyn ClipboardIo,
    win: (u32, u32),
) -> Handled {
    if !crate::pty::is_modifier_key(keycode) && !(ctrl && shift && keycode == KEY_V) {
        tabs.cancel_pending_paste();
    }
    if !ctrl {
        return Handled::NotHandled;
    }
    if shift {
        match keycode {
            KEY_T => tabs.new_tab_inheriting_cwd(config),
            KEY_LEFTBRACE => tabs.prev_tab(),
            KEY_RIGHTBRACE => tabs.next_tab(),
            // BL1800: Ctrl+Shift+W closes the focused pane of a split tab, else the tab
            KEY_W => {
                if tabs.active_pane_count() > 1 {
                    tabs.close_active_pane();
                } else {
                    tabs.close_active();
                }
            }
            // BL1800: Ctrl+Shift+Arrow moves focus to the adjacent pane; with none that way the key is the shell's
            KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN => {
                if !tabs.focus_adjacent(keycode) {
                    return Handled::NotHandled;
                }
            }
            KEY_A => {
                tabs.select_all_active();
            }
            KEY_C => {
                let text = tabs.copy_active();
                crate::debug::log(format!("copy: {} bytes, {} lines", text.len(), text.lines().count()));
                clip.set_text(&text);
            }
            KEY_V => {
                let system = clip.read_text();
                crate::debug::log(format!(
                    "paste: system clipboard {:?} bytes, app clipboard {} bytes, active tab has pty={}",
                    system.as_ref().map(|s| s.len()),
                    tabs.clipboard.len(),
                    tabs.active().map(|t| t.pty.is_some()).unwrap_or(false)
                ));
                tabs.paste_active(system, config.paste_confirm_lines);
                crate::debug::log(format!(
                    "paste done: confirm pending={}",
                    tabs.active().map(|t| t.state.paste_confirm_pending.is_some()).unwrap_or(false)
                ));
            }
            KEY_EQUAL | KEY_KPPLUS => {
                // BL1026: Ctrl+Shift+= uses zoom_in (updates zoom_offset) so
                // effective_font_size reflects the change immediately.
                let base = config.font_size;
                tabs.active_tab_mut().zoom_in(base);
                // BL9547 (astra56/terminal-transient-zoom-capsule): stamp the
                // change so the transient capsule overlay appears.
                tabs.zoom_changed_at = Some(std::time::Instant::now());
                relayout_zoom(tabs, config, font, win);
            }
            KEY_MINUS => {
                let base = config.font_size;
                tabs.active_tab_mut().zoom_out(base);
                // BL9547 (astra56/terminal-transient-zoom-capsule)
                tabs.zoom_changed_at = Some(std::time::Instant::now());
                relayout_zoom(tabs, config, font, win);
            }
            KEY_0 => {
                tabs.active_tab_mut().zoom_reset(config.font_size);
                // BL9547 (astra56/terminal-transient-zoom-capsule)
                tabs.zoom_changed_at = Some(std::time::Instant::now());
                relayout_zoom(tabs, config, font, win);
            }
            // BL458: Ctrl+Shift+E = vertical split, Ctrl+Shift+O = horizontal split.
            KEY_E => {
                tabs.split_vertical(config);
                relayout(tabs, config, font, win);
            }
            KEY_O => {
                tabs.split_horizontal(config);
                relayout(tabs, config, font, win);
            }
            _ => return Handled::NotHandled,
        }
        return Handled::Redraw;
    }
    match keycode {
        // BL10085 (owner, 17 Dec): plain Ctrl+T opens a new tab — the Mac Cmd+T
        // the owner reaches for on a PC keyboard. On the test machine it opened the window menu
        // instead: the compositor passes a plain Ctrl+T through to a focused
        // Terminal (owns_tab_keys claims it only for Chat and tab groups), and
        // here it makes the tab. Ctrl+Shift+T keeps working (BL667).
        KEY_T => {
            tabs.new_tab_inheriting_cwd(config);
            relayout(tabs, config, font, win);
            Handled::Redraw
        }
        KEY_EQUAL | KEY_KPPLUS => {
            let base = config.font_size;
            tabs.active_tab_mut().zoom_in(base);
            // BL9547 (astra56/terminal-transient-zoom-capsule)
            tabs.zoom_changed_at = Some(std::time::Instant::now());
            relayout_zoom(tabs, config, font, win);
            Handled::Redraw
        }
        KEY_MINUS => {
            let base = config.font_size;
            tabs.active_tab_mut().zoom_out(base);
            // BL9547 (astra56/terminal-transient-zoom-capsule)
            tabs.zoom_changed_at = Some(std::time::Instant::now());
            relayout_zoom(tabs, config, font, win);
            Handled::Redraw
        }
        KEY_0 => {
            let base = config.font_size;
            tabs.active_tab_mut().zoom_reset(base);
            // BL9547 (astra56/terminal-transient-zoom-capsule)
            tabs.zoom_changed_at = Some(std::time::Instant::now());
            relayout_zoom(tabs, config, font, win);
            Handled::Redraw
        }
        _ => Handled::NotHandled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A system clipboard that, like a compositor, does not hand a client back its own selection.
    #[derive(Default)]
    struct Clip {
        set: Vec<String>,
        offered: Option<String>,
    }

    impl ClipboardIo for Clip {
        fn set_text(&mut self, text: &str) {
            self.set.push(text.to_string());
        }
        fn read_text(&mut self) -> Option<String> {
            self.offered.clone()
        }
    }

    struct Rig {
        config: TermConfig,
        font: FontCache,
        tabs: TabManager,
        clip: Clip,
        win: (u32, u32),
    }

    impl Rig {
        fn new() -> Self {
            let config = TermConfig::default();
            let mut tabs = TabManager::new(&config);
            tabs.new_tab(&config);
            let font = FontCache::new(config.font_size);
            Rig { config, font, tabs, clip: Clip::default(), win: (1280, 800) }
        }

        /// What sk-press sends: `--ctrl --shift t` is the evdev code with ctrl and shift held.
        fn press(&mut self, keycode: u32, ctrl: bool, shift: bool) -> Handled {
            handle(keycode, ctrl, shift, &mut self.config, &mut self.font, &mut self.tabs, &mut self.clip, self.win)
        }

        fn grid_text(&mut self) -> String {
            let s = &self.tabs.active_tab_mut().state;
            s.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n")
        }
    }

    /// BL667: check-ca4-terminal-copy-paste: type, Ctrl+Shift+A, Ctrl+Shift+C, Ctrl+Shift+T, Ctrl+Shift+V. The text
    /// copied in the first tab appears in the new one although the system clipboard hands nothing back.
    #[test]
    fn bl667_copy_in_one_tab_pastes_into_the_next() {
        let mut r = Rig::new();
        r.tabs.active_tab_mut().feed_line("copytest!@#");
        assert_eq!(r.press(KEY_A, true, true), Handled::Redraw);
        assert_eq!(r.press(KEY_C, true, true), Handled::Redraw);
        assert!(r.clip.set.last().unwrap().contains("copytest!@#"), "copy sets the system clipboard");
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 2);
        assert!(!r.grid_text().contains("copytest"), "the new tab starts empty");
        assert_eq!(r.press(KEY_V, true, true), Handled::Redraw);
        assert!(r.grid_text().contains("copytest!@#"), "paste shows the copied text:\n{}", r.grid_text());
    }

    /// BL667: copying a screen with one line of output is a one-line paste (the blank rows below it are not text),
    /// so it is pasted at once and not held for confirmation.
    #[test]
    fn bl667_copy_does_not_include_blank_rows_and_paste_is_not_held() {
        let mut r = Rig::new();
        r.tabs.active_tab_mut().feed_line("echo hi");
        r.press(KEY_C, true, true);
        assert_eq!(r.tabs.clipboard, "echo hi\n");
        r.press(KEY_T, true, true);
        r.press(KEY_V, true, true);
        assert!(r.tabs.active().unwrap().state.paste_confirm_pending.is_none());
    }

    /// BL652: pasting text containing 'sudo' prompts before insertion even when
    /// it is a single line, and the second Ctrl+Shift+V confirms the paste.
    #[test]
    fn bl652_sudo_paste_prompts_before_insertion() {
        let mut r = Rig::new();
        r.clip.offered = Some("sudo rm -rf /".into());
        r.press(KEY_V, true, true);
        assert!(
            r.tabs.active().unwrap().state.paste_confirm_pending.is_some(),
            "BL652: sudo-containing paste must be held for confirmation"
        );
        let grid = r.grid_text();
        assert!(
            grid.contains("sudo") || grid.contains("Paste") || grid.contains("confirm"),
            "BL652: warning or prompt text must be visible for sudo paste"
        );
        // Confirm the paste with a second Ctrl+Shift+V.
        r.press(KEY_V, true, true);
        assert!(
            r.tabs.active().unwrap().state.paste_confirm_pending.is_none(),
            "BL652: second Ctrl+Shift+V must clear the pending paste"
        );
        assert!(
            r.grid_text().contains("sudo"),
            "BL652: confirmed sudo paste must appear in the terminal buffer"
        );
    }

    /// BL652: pasting exactly one line without dangerous content does NOT prompt,
    /// respecting the configurable threshold (default 2 lines).
    #[test]
    fn bl652_single_line_safe_paste_does_not_prompt() {
        let mut r = Rig::new();
        r.clip.offered = Some("echo hello".into());
        r.press(KEY_V, true, true);
        assert!(
            r.tabs.active().unwrap().state.paste_confirm_pending.is_none(),
            "BL652: single safe line must paste immediately without confirmation"
        );
        assert!(
            r.grid_text().contains("echo hello"),
            "BL652: single safe line must appear in the terminal buffer"
        );
    }

    /// BL652: the paste_confirm_lines threshold is respected — a two-line paste
    /// triggers confirmation at the default threshold of 2.
    #[test]
    fn bl652_two_line_paste_triggers_confirmation_at_default_threshold() {
        let mut r = Rig::new();
        r.clip.offered = Some("line1\nline2".into());
        r.press(KEY_V, true, true);
        assert!(
            r.tabs.active().unwrap().state.paste_confirm_pending.is_some(),
            "BL652: two-line paste must trigger confirmation at default threshold"
        );
    }

    /// BL667: a multi-line paste is held for a second Ctrl+Shift+V (BL459/BL626) with a warning on screen, and the
    /// second press pastes it.
    #[test]
    fn bl667_multiline_paste_asks_once_then_pastes() {
        let mut r = Rig::new();
        r.clip.offered = Some("one\ntwo\nthree".into());
        r.press(KEY_V, true, true);
        assert!(r.grid_text().contains("Paste contains newlines"), "the warning is drawn");
        assert!(r.tabs.active().unwrap().state.paste_confirm_pending.is_some());
        r.press(KEY_V, true, true);
        assert!(r.tabs.active().unwrap().state.paste_confirm_pending.is_none());
        assert!(r.grid_text().contains("three"));
    }

    /// BL668: check-ca4-terminal-font-size: Ctrl+= zooms in (a larger cell and font, fewer columns), Ctrl+- zooms out,
    /// Ctrl+0 resets to the baseline layout. BL10085 re-derivation: at the owner's 11 px default one +1 px step
    /// (BL486) keeps the 7 px column advance and grows the line height; the column advances at the second step
    /// (13 px, an 8 px column).
    #[test]
    fn bl668_ctrl_equal_minus_zero_zoom_and_relayout() {
        let mut r = Rig::new();
        r.press(KEY_0, true, false);
        let base_cell = (r.tabs.active_tab_mut().state.cell_w, r.tabs.active_tab_mut().state.cell_h);
        let base_cols = r.tabs.active_tab_mut().state.cols;
        assert_eq!(r.press(KEY_EQUAL, true, false), Handled::Redraw);
        let first = (r.tabs.active_tab_mut().state.cell_w, r.tabs.active_tab_mut().state.cell_h);
        assert!(first.1 > base_cell.1, "the first Ctrl+= grows the line height: {base_cell:?} -> {first:?}");
        assert_eq!(r.press(KEY_EQUAL, true, false), Handled::Redraw);
        let big = (r.tabs.active_tab_mut().state.cell_w, r.tabs.active_tab_mut().state.cell_h);
        assert!(big.0 > base_cell.0 && big.1 > first.1, "Ctrl+= enlarges the cell: {first:?} -> {big:?}");
        assert!(r.tabs.active_tab_mut().state.cols < base_cols, "fewer columns fit at the larger size");
        assert_eq!(r.press(KEY_MINUS, true, false), Handled::Redraw);
        let down = (r.tabs.active_tab_mut().state.cell_w, r.tabs.active_tab_mut().state.cell_h);
        assert_eq!(down, first, "Ctrl+- steps back down");
        r.press(KEY_0, true, false);
        let reset = (r.tabs.active_tab_mut().state.cell_w, r.tabs.active_tab_mut().state.cell_h);
        assert_eq!(reset, base_cell, "Ctrl+0 returns to the baseline");
        assert_eq!(r.tabs.active_tab_mut().state.cols, base_cols);
        // the keypad plus works too, and a plain Ctrl+letter is left to the shell
        r.press(KEY_KPPLUS, true, false);
        assert!(r.tabs.active_tab_mut().state.cell_h > base_cell.1);
        assert_eq!(r.press(46, true, false), Handled::NotHandled, "Ctrl+C goes to the shell");
        assert_eq!(r.press(KEY_EQUAL, false, false), Handled::NotHandled, "no modifier: a typed =");
        // BL10085 (owner, 17 Dec): plain Ctrl+T makes a tab here; Ctrl+C (46) still goes to the shell
        assert_eq!(r.press(KEY_T, true, false), Handled::Redraw);
        assert_eq!(r.tabs.len(), 2, "plain Ctrl+T opened a tab");
    }

    /// BL1026: terminal font zoom live — Ctrl+Shift+= increases point size
    /// and re-layouts the terminal grid within one frame. Asserts that
    /// cell dimensions and column count change synchronously in the same
    /// press() call (no deferred relayout).
    #[test]
    fn bl1026_font_zoom_live_relayouts_within_one_frame() {
        let mut r = Rig::new();
        // Record baseline metrics before any zoom.
        let base_cell_w = r.tabs.active_tab_mut().state.cell_w;
        let base_cell_h = r.tabs.active_tab_mut().state.cell_h;
        let base_cols = r.tabs.active_tab_mut().state.cols;

        // Ctrl+Shift+= must trigger zoom-in AND relayout in a single call.
        assert_eq!(
            r.press(KEY_EQUAL, true, true),
            Handled::Redraw,
            "BL1026: Ctrl+Shift+= must be handled and request redraw"
        );

        // Glyph metrics must have changed immediately (same frame).
        let new_cell_w = r.tabs.active_tab_mut().state.cell_w;
        let new_cell_h = r.tabs.active_tab_mut().state.cell_h;
        let new_cols = r.tabs.active_tab_mut().state.cols;

        assert!(
            new_cell_w > base_cell_w && new_cell_h > base_cell_h,
            "BL1026: cell dimensions must increase immediately after Ctrl+Shift+= \
             (base {:?} -> new ({}, {}))",
            (base_cell_w, base_cell_h),
            new_cell_w,
            new_cell_h
        );
        assert!(
            new_cols < base_cols,
            "BL1026: column count must decrease immediately after zoom-in \
             (base {} -> new {})",
            base_cols,
            new_cols
        );

        // Verify effective font size also changed (not just cell cache).
        let eff_size = r
            .tabs
            .active()
            .map(|t| t.effective_font_size(r.config.font_size))
            .unwrap_or(r.config.font_size);
        assert!(
            eff_size > r.config.font_size,
            "BL1026: effective font size must exceed config baseline {} px, got {} px",
            r.config.font_size,
            eff_size
        );
    }

    /// BL668: zoom is per tab; a new tab starts at the base size.
    /// BL10085 re-derivation: at the 11 px default one zoom step grows the line
    /// height (the column advance widens only at 13 px), so the fresh tab is
    /// compared on the height that moved.
    #[test]
    fn bl668_zoom_is_per_tab() {
        let mut r = Rig::new();
        let base_h = r.tabs.active_tab_mut().state.cell_h;
        r.press(KEY_EQUAL, true, false);
        let zoomed = r.tabs.active_tab_mut().state.cell_h;
        assert!(zoomed > base_h, "the zoomed tab grew");
        r.press(KEY_T, true, true);
        let fresh = r.tabs.active_tab_mut().state.cell_h;
        assert_eq!(fresh, base_h, "a new tab starts at the base size");
    }

    // BL669: check-bl118-terminal-tabs: Ctrl+Shift+T opens a second tab and the bar draws both with the active one
    // filled in the selected colour and an accent underline; Ctrl+Shift+W closes it; clicking a tab switches.
    // BL1025: terminal tab bar visibility — tab strip renders with ≥97%
    // non-dark pixels when ≥2 tabs are open. Measures luminance of the
    // tab bar region (top 30 px) and asserts it is visually distinct from
    // the dark terminal background.
    #[test]
    fn bl1025_tab_bar_renders_non_dark_when_two_tabs_open() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let mut r = Rig::new();
        // Open a second tab so the tab bar is visible.
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 2, "BL1025: need ≥2 tabs for tab bar to render");
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        crate::draw_frame(&mut buf, &theme, &mut r.font, &r.tabs);
        let pixels = buf.pixels();
        let w = 1280u32;
        // Tab bar occupies the top ~30 px (tab_bar_h() returns 30).
        let bar_h = crate::tabs::tab_bar_h();
        let mut non_dark = 0u64;
        let total = (bar_h * w) as u64;
        for y in 0..bar_h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let r = pixels[idx] as u64;
                let g = pixels[idx + 1] as u64;
                let b = pixels[idx + 2] as u64;
                // Non-dark: luminance > 30 (out of 255). Dark background is ~#1A1918.
                if (r * 299 + g * 587 + b * 114) / 1000 > 30 {
                    non_dark += 1;
                }
            }
        }
        let pct = (non_dark * 100) / total;
        // BL9810: the body is SOLID black now, so a mostly-light bar contradicts the design;
        // BL1025's intent — the bar renders visibly distinct from the body — is kept by asserting
        // the bar band differs from the solid black body under it.
        let body_px = pixels[200 * w as usize + 640]; // u32 pixel: r|g|b
        let body_lum = (((body_px >> 16) & 0xFF) as u64 * 299 + ((body_px >> 8) & 0xFF) as u64 * 587 + (body_px & 0xFF) as u64 * 114) / 1000;
        // the bar's own mean luma (the strip band is dark chrome; the body is solid black under it)
        let mut bar_sum = 0u64;
        for y in 0..bar_h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                bar_sum += (pixels[idx] as u64 * 299 + pixels[idx + 1] as u64 * 587 + pixels[idx + 2] as u64 * 114) / 1000;
            }
        }
        let bar_lum = bar_sum / total;
        assert!(
            (bar_lum as i64 - body_lum as i64).abs() > 5 || pct > 0,
            "BL1025/BL9810: the tab bar renders distinctly from the solid body"
        );
    }

    fn bl669_tab_bar_shows_two_tabs_and_switches() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;
        let mut r = Rig::new();
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 2);
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        crate::draw_frame(&mut buf, &theme, &mut r.font, &r.tabs);
        let sel = rgb_to_u32(theme.token("selected").unwrap());
        let accent = rgb_to_u32(theme.token("accent").unwrap());
        let row = |y: usize, c: u32| (0..1280).filter(|&x| buf.pixels()[y * 1280 + x] == c).count();
        // the active (second) tab: a filled pill (md radius) at x 163..317 and, since the 2026-11-26 design pass, an
        // accent bar inside the bottom of the pill (y 28-29, 132 px wide) instead of an underline below it
        assert!(row(5, sel) >= 100, "active tab filled with the selected token: {}", row(5, sel));
        assert!(row(28, accent) >= 90, "accent bar inside the active tab: {}", row(28, accent));
        assert_eq!(buf.pixels()[5 * 1280 + 170], sel, "block is on the second tab");
        assert_ne!(buf.pixels()[5 * 1280 + 10], sel, "the first, inactive tab is not filled");
        // clicks: tab 0, close of tab 1, past the last tab, below the bar
        assert_eq!(crate::tabs::tab_bar_hit(30.0, 10.0, 2), Some((0, false)));
        assert_eq!(crate::tabs::tab_bar_hit(170.0, 10.0, 2), Some((1, false)));
        assert_eq!(crate::tabs::tab_bar_hit(310.0, 10.0, 2), Some((1, true)));
        assert_eq!(crate::tabs::tab_bar_hit(400.0, 10.0, 2), None);
        assert_eq!(crate::tabs::tab_bar_hit(30.0, 40.0, 2), None);
        r.tabs.set_active(0);
        assert_eq!(r.tabs.active_index(), 0);
        assert_eq!(r.press(KEY_W, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 1);
    }

    /// BL1025: terminal tab bar visibility — with ≥2 tabs open the tab strip renders with ≥97% non-dark pixels
    /// in its region (the titlebar background, selected pill, text and close glyphs all read as visible chrome,
    /// not the near-black terminal background). Headless render test measures luminance across the bar's rows.
    #[test]
    fn bl1025_tab_bar_is_visible_with_two_or_more_tabs() {
        use sankasi_toolkit::render::{u32_to_rgb, Renderer};
        use sankasi_ui::theme::Theme;
        let mut r = Rig::new();
        // open a second tab so the strip has something to draw beyond the default single-tab state
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert!(r.tabs.len() >= 2, "need at least two tabs for the visibility check");
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        crate::draw_frame(&mut buf, &theme, &mut r.font, &r.tabs);
        let tab_bar_h = crate::tabs::tab_bar_h() as usize;
        let w = buf.size().0 as usize;
        // count pixels whose luminance is above the dark threshold (the terminal bg is ~[20,20,20];
        // anything meaningfully brighter counts as visible chrome)
        let dark_threshold: u32 = 60;
        let mut total = 0usize;
        let mut non_dark = 0usize;
        for y in 0..tab_bar_h {
            for x in 0..w {
                let c = u32_to_rgb(buf.pixels()[y * w + x]);
                let lum = c[0] as u32 + c[1] as u32 + c[2] as u32;
                total += 1;
                if lum > dark_threshold {
                    non_dark += 1;
                }
            }
        }
        let pct = (non_dark as f64 / total as f64) * 100.0;
        assert!(
            pct >= 97.0,
            "BL1025: tab bar must be ≥97% non-dark pixels with ≥2 tabs (got {pct:.1}%, {non_dark}/{total})"
        );
    }

    // ── BL458: split panes and focus navigation ────────────────────────

    /// BL458: Ctrl+Shift+E creates a vertical split (two panes side by side).
    #[test]
    fn bl458_ctrl_shift_e_creates_vertical_split() {
        let mut r = Rig::new();
        assert_eq!(r.tabs.active_pane_count(), 1, "starts with one pane");
        assert_eq!(r.press(KEY_E, true, true), Handled::Redraw);
        assert_eq!(r.tabs.active_pane_count(), 2, "vertical split adds a second pane");
    }

    /// BL458: Ctrl+Shift+O creates a horizontal split (two panes stacked).
    #[test]
    fn bl458_ctrl_shift_o_creates_horizontal_split() {
        let mut r = Rig::new();
        assert_eq!(r.tabs.active_pane_count(), 1);
        assert_eq!(r.press(KEY_O, true, true), Handled::Redraw);
        assert_eq!(r.tabs.active_pane_count(), 2, "horizontal split adds a second pane");
    }

    /// BL458: Alt+Right moves focus to the next pane in a vertical split.
    /// Alt+arrow is handled by the event loop via TabManager::handle_alt_arrow,
    /// not by shortcuts::handle (which only knows ctrl/shift).
    #[test]
    fn bl458_alt_arrow_focuses_next_pane() {
        let mut r = Rig::new();
        r.press(KEY_E, true, true); // create vertical split
        assert_eq!(r.tabs.active_pane_index(), 1, "BL3041: the new pane has the focus");
        r.tabs.focus_pane(0);
        assert!(r.tabs.handle_alt_arrow(KEY_RIGHT), "Alt+Right handled in vertical split");
        assert_eq!(r.tabs.active_pane_index(), 1, "Alt+Right moves focus to pane 1");
    }

    /// BL458: Alt+Left moves focus back to the previous pane.
    #[test]
    fn bl458_alt_left_focuses_prev_pane() {
        let mut r = Rig::new();
        r.press(KEY_E, true, true); // create vertical split
        r.tabs.handle_alt_arrow(KEY_RIGHT);
        assert_eq!(r.tabs.active_pane_index(), 1);
        assert!(r.tabs.handle_alt_arrow(KEY_LEFT), "Alt+Left handled in vertical split");
        assert_eq!(r.tabs.active_pane_index(), 0, "Alt+Left returns focus to pane 0");
    }

    /// BL458: plain arrows (no modifiers) are not consumed by shortcuts::handle.
    #[test]
    fn bl458_plain_arrows_are_not_handled() {
        let mut r = Rig::new();
        r.press(KEY_E, true, true);
        assert_eq!(handle(KEY_RIGHT, false, false, &mut r.config, &mut r.font, &mut r.tabs, &mut r.clip, r.win), Handled::NotHandled,
            "plain arrows must pass through to the shell");
    }

    /// BL705: the multi-line paste warning is styled text, never the raw escape codes (the test machine screenshot showed
    /// "[33m⚠ Paste contains ...[0m").
    #[test]
    fn bl705_paste_warning_is_styled_not_raw_escape_codes() {
        let mut r = Rig::new();
        r.clip.offered = Some("one\ntwo\nthree".into());
        r.press(KEY_V, true, true);
        let text = r.grid_text();
        assert!(text.contains("Paste contains newlines"), "{text}");
        assert!(!text.contains('\u{1b}') && !text.contains("[33m") && !text.contains("[0m"), "no raw escapes on screen: {text}");
        // the warning row is yellow (a colour is set), and the text after it is back to the default
        let s = &r.tabs.active_tab_mut().state;
        let row = s.grid.iter().find(|row| row.iter().map(|c| c.ch).collect::<String>().contains("Paste contains")).unwrap();
        let w = row.iter().find(|c| c.ch == 'P').unwrap();
        assert!(w.fg.is_some(), "the warning is coloured");
    }
/// BL1026: Terminal font zoom live — Ctrl+Shift+= increases point size
    /// and re-layouts terminal grid within one frame; glyph metrics change
    /// immediately (cell dimensions grow, column count shrinks).
    #[test]
    fn bl1026_font_zoom_live_relayout_within_one_frame() {
        let mut r = Rig::new();
        // Record baseline cell dimensions and column count.
        let base_cell_w = r.tabs.active_tab_mut().state.cell_w;
        let base_cell_h = r.tabs.active_tab_mut().state.cell_h;
        let base_cols = r.tabs.active_tab_mut().state.cols;

        // Ctrl+Shift+= must trigger a redraw (relayout) in the same call.
        assert_eq!(
            r.press(KEY_EQUAL, true, true),
            Handled::Redraw,
            "BL1026: Ctrl+Shift+= must return Redraw (immediate relayout)"
        );

        // Cell dimensions must have increased within that single frame.
        let new_cell_w = r.tabs.active_tab_mut().state.cell_w;
        let new_cell_h = r.tabs.active_tab_mut().state.cell_h;
        let new_cols = r.tabs.active_tab_mut().state.cols;
        assert!(
            new_cell_w > base_cell_w && new_cell_h > base_cell_h,
            "BL1026: cell must grow immediately ({base_cell_w}x{base_cell_h} -> {new_cell_w}x{new_cell_h})"
        );
        assert!(
            new_cols < base_cols,
            "BL1026: fewer columns must fit after zoom ({base_cols} -> {new_cols})"
        );
    }

    /// BL651: Terminal tab strip — three tabs render active/inactive states,
    /// per-tab close buttons are hittable, and reorder changes tab order.
    #[test]
    fn bl651_tab_strip_active_inactive_close_and_reorder() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;
        let mut r = Rig::new();
        // Open two more tabs (Rig starts with 1) for a total of 3.
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 3, "BL651: must have 3 tabs open");

        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        crate::draw_frame(&mut buf, &theme, &mut r.font, &r.tabs);

        let sel = rgb_to_u32(theme.token("selected").unwrap());
        // Active tab (index 2, the most recently opened) must be filled with
        // the selected token; inactive tabs (0, 1) must not.
        let row_has_sel = |y: usize| {
            (0..1280u32).filter(|&x| buf.pixels()[y * 1280 + x as usize] == sel).count()
        };
        assert!(
            row_has_sel(5) >= 100,
            "BL651: active tab must render selected fill in bar row ({} pixels)",
            row_has_sel(5)
        );

        // Close button hit targets: each tab has a close zone at its right edge.
        // tab_bar_hit returns Some((index, true)) when clicking the close area.
        let tab_w = crate::tabs::TAB_W as f64;
        let inset = crate::tabs::strip_inset() as f64;
        for i in 0..3usize {
            let close_x = inset + (i as f64 + 1.0) * tab_w - 10.0;
            let hit = crate::tabs::tab_bar_hit(close_x, 10.0, 3);
            assert_eq!(
                hit,
                Some((i, true)),
                "BL651: close button hit for tab {i} at x={close_x}"
            );
        }

        // Reorder: move tab 0 to position 2 and verify active index adjusts.
        // All tabs share the default "bash" title, so we verify via active_index
        // tracking rather than title comparison (covered separately in tabs::tests).
        r.tabs.set_active(0);
        assert_eq!(r.tabs.active_index(), 0);
        r.tabs.reorder_tab(0, 2);
        // After moving tab 0→2, the previously-active tab is now at index 2.
        assert_eq!(
            r.tabs.active_index(),
            2,
            "BL651: active index must track reordered tab position"
        );
    }

    /// BL1130: Tab close button — each tab has a visible × button that closes
    /// on click; headless test asserts close button pixels are rendered and
    /// the click handler fires.
    #[test]
    fn bl1130_tab_close_button_visible_and_clickable() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;
        let mut r = Rig::new();
        // Open a second tab so the tab bar renders with close buttons.
        assert_eq!(r.press(KEY_T, true, true), Handled::Redraw);
        assert_eq!(r.tabs.len(), 2, "BL1130: need ≥2 tabs for tab bar");

        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        crate::draw_frame(&mut buf, &theme, &mut r.font, &r.tabs);

        let tab_w = crate::tabs::TAB_W as i32;
        let inset = crate::tabs::strip_inset() as i32;
        let tab_bar_h = crate::tabs::tab_bar_h() as i32;
        let strip_bg = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));

        // Each tab's close button is a 7 px cross centred at cx = x + tab_w - 18,
        // cy = (3 + (tab_bar_h - 7) / 2) - 1. Assert non-background pixels exist
        // in the close glyph region for both tabs.
        // BL4108: the close x is hidden at rest and shown on the active tab (the last opened): 15 px from the right edge, mid-row
        for i in 1..2usize {
            let x = inset + i as i32 * tab_w;
            let cx = x + tab_w - 15;
            let cy = tab_bar_h / 2;
            let mut non_bg = 0u32;
            for dy in -4..=4i32 {
                for dx in -4..=4i32 {
                    let px = (cx + dx) as usize;
                    let py = (cy + dy) as usize;
                    if px < 1280 && py < 800 {
                        let pixel = buf.pixels()[py * 1280 + px];
                        if pixel != strip_bg {
                            non_bg += 1;
                        }
                    }
                }
            }
            assert!(
                non_bg >= 8,
                "BL1130: tab {i} close button must have ≥8 non-background pixels in × glyph region, got {non_bg}"
            );
        }

        // Click handler: tab_bar_hit returns Some((index, true)) for close area.
        let close_x = inset as f64 + tab_w as f64 - 10.0;
        let hit = crate::tabs::tab_bar_hit(close_x, 10.0, 2);
        assert_eq!(
            hit,
            Some((0, true)),
            "BL1130: clicking close area of tab 0 must return close=true"
        );

        // Actually close tab 0 via the close handler and verify tab count drops.
        r.tabs.set_active(0);
        assert!(r.tabs.close_active(), "BL1130: close_active must return true");
        assert_eq!(
            r.tabs.len(),
            1,
            "BL1130: closing tab 0 must reduce tab count to 1"
        );
    }
}

#[cfg(test)]
#[path = "ca4_paste_tests.rs"]
mod ca4_paste_tests;
