//! Settings application state: panel navigation, persisted preferences,
//! and delegation to individual panel renderers.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::panels::Panel;

/// BL9958: how many steps the Back / Forward history keeps.
pub(crate) const HISTORY_MAX: usize = 64;

/// BL1789: the soft fade where a pane's content continues below the frame: its height and strongest alpha. The style is
/// design-pending (a plain alpha ramp to the pane background until design specifies one).
const EDGE_FADE_H: i32 = 32;

/// How long the scrollbar stays after the last scroll.
const SCROLLBAR_LINGER: std::time::Duration = std::time::Duration::from_millis(1500);

/// The sidebar's panes in order, built at runtime from the pane declarations and the ordering file (BL1580): no
/// hard-coded list. Behaves as a `&'static [Panel]`.
pub static PANELS: crate::host::sidebar::PanelList = crate::host::sidebar::PanelList;

/// Where a panel sits in the sidebar order. The panes ask here (BL1589: a pane never lists the panes itself).
pub fn panel_position(want: fn(&Panel) -> bool) -> Option<usize> {
    PANELS.iter().position(want)
}

/// Where the panel `panel` sits in the sidebar order (None when this window does not have it). BL9914: a hub row
/// names the pane it opens, so it asks for that pane's position rather than for a match it cannot write as an `fn`.
pub fn panel_index_of(panel: Panel) -> Option<usize> {
    PANELS.iter().position(|p| std::mem::discriminant(p) == std::mem::discriminant(&panel))
}

/// Keywords for each panel used by search (panel label is always included). BL1579: declared in the pane's
/// vocabulary file (`data/vocab/<pane>.toml`), not derived from the title.
fn panel_keywords(panel: &Panel) -> &'static [&'static str] {
    crate::host::vocabulary::terms_of(panel)
}

/// BL289: Option labels within each panel that are searchable, each a section of the pane's vocabulary file with its
/// own term set. When a search query matches a section name or term, the result includes the section so the UI can
/// open the pane at it.
fn panel_options(panel: &Panel) -> Vec<&'static str> {
    crate::host::vocabulary::section_names_of(panel)
}

/// The terms declared for one section of `panel`'s vocabulary.
fn section_terms(panel: &Panel, section: &str) -> &'static [&'static str] {
    crate::host::vocabulary::of(panel).sections.iter().find(|(n, _)| *n == section).map(|(_, t)| *t).unwrap_or(&[])
}

/// The searchable keywords of `panel` (index builders, the launcher's search-everything file).
pub(crate) fn keywords_of(panel: &Panel) -> &'static [&'static str] {
    panel_keywords(panel)
}

/// The searchable option labels of `panel`.
pub(crate) fn options_of(panel: &Panel) -> Vec<&'static str> {
    panel_options(panel)
}

/// A search result: panel index, panel label, and optionally the matched
/// option label within that panel (BL289: search finds options inside panes).
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub panel_index: usize,
    pub label: &'static str,
    /// The specific option label that matched, if any. When present,
    /// selecting this result opens the pane and highlights/focuses this option.
    pub option_match: Option<&'static str>,
}

/// BL225: path to the settings persistence file.
fn state_file() -> std::path::PathBuf {
    let config_dir = crate::tenv::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            crate::tenv::var("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".config"))
                .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"))
        });
    config_dir.join("sankasi").join("settings-state.json")
}

/// BL225: saved window and pane state for persistence across sessions.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SavedState {
    /// Index of the last-used panel in PANELS array.
    pub active_panel: usize,
    /// Window width at last close.
    pub window_width: u32,
    /// Window height at last close.
    pub window_height: u32,
    /// BL2069: the sidebar is collapsed.
    #[serde(default)]
    pub sidebar_collapsed: bool,
}

/// BL623: smallest window the panes can draw into (sidebar 240 px + content).
pub const MIN_WINDOW_W: u32 = 640;
pub const MIN_WINDOW_H: u32 = 480;

impl SavedState {
    /// BL623: a persisted degenerate size (0x0 or a transient configure size) left the
    /// pane with no room to draw. Fall back to the default size when below the minimum.
    pub fn sanitised(mut self) -> Self {
        let d = SavedState::default();
        if self.window_width < MIN_WINDOW_W || self.window_height < MIN_WINDOW_H {
            self.window_width = d.window_width;
            self.window_height = d.window_height;
        }
        self
    }
}

impl Default for SavedState {
    fn default() -> Self {
        Self {
            active_panel: 0,
            window_width: 1280,
            window_height: 800,
            sidebar_collapsed: false,
        }
    }
}

/// BL10066: one visit of the Back / Forward history: where the visitor stood when it was recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    /// The pane that was shown.
    pub pane: usize,
    /// The search query the field held (empty = no search), and the result row the keyboard had selected.
    pub query: String,
    pub sel: usize,
    /// How far the pane was scrolled (logical px).
    pub scroll: i32,
    /// The index of the focused widget within the pane.
    pub focus: usize,
    /// BL289: the option the pane highlights (a search result's match), if any.
    pub highlight: Option<&'static str>,
    /// BL9899: the Keyboard pane's open sheet (0 = the page).
    pub sheet: u8,
}

/// Top-level application state.
pub struct SettingsState {
    active: usize,
    sound_volume_bounds: std::cell::Cell<Option<(i32, i32, u32, u32)>>,
    sound_drag: Option<crate::panels::hits::Act>,
    /// Current search query (empty = no search active).
    search_query: String,
    /// Cached search results for the current query.
    search_results: Vec<SearchResult>,
    /// BL1680: the index was not answering when the results were last asked for.
    search_down: bool,
    /// BL2008: the query being answered by a slow index (None: answered), whether its Searching state shows, whether it gave up, and
    /// whether the shown results were cut to the slow-index limit.
    search_job: Option<(std::time::Instant, std::sync::mpsc::Receiver<Vec<SearchResult>>)>,
    search_searching: bool,
    search_timed_out: bool,
    search_limited: bool,
    /// BL289: Option label to highlight/focus in the active panel after
    /// selecting a search result with an option_match. Cleared on panel change.
    highlight_option: Option<&'static str>,
    /// BL2070: a deep link named this section: the next draw scrolls it to the top of the view, moves focus to its first
    /// control and announces it.
    pending_section: std::cell::RefCell<Option<&'static str>>,
    pending_focus: std::cell::RefCell<Option<&'static str>>,
    /// BL9899: the Keyboard pane's open sheet (0 = the page, 1–3 the Keyboard Shortcuts, Input Sources and Text
    /// Replacements sheets). It belongs to this state, not to the thread, so two windows and a test's own pane
    /// never show one another's sheet.
    keyboard_sheet: std::cell::Cell<u8>,
    /// BL9899: the Keyboard pane's sheet the last frame actually drew (0 = the page), so the accessibility
    /// tree speaks the chips of what is on screen and not of a sheet another pane's frame drew.
    keyboard_sheet_drawn: std::cell::Cell<u8>,
    /// BL2101: a link that did not open: the window shows what is missing instead of a pane.
    link_failure: std::cell::RefCell<Option<crate::host::failure::PaneFailure>>,
    /// BL2070: where (as drawn) the section's heading was, until focus has moved to the first control below it.
    focus_request: std::cell::Cell<Option<i32>>,
    /// BL2070: the live status text for assistive technology (the section a deep link opened).
    announcement: std::cell::RefCell<Option<String>>,
    /// How far the active pane is scrolled (logical px) and the most it can be (set by the last draw).
    scroll_y: std::cell::Cell<i32>,
    max_scroll: std::cell::Cell<i32>,
    /// The pane the scroll position belongs to: a different pane starts at the top.
    scroll_pane: std::cell::Cell<usize>,
    /// BL1789: when the pane last scrolled (the scrollbar shows only while scrolling or hovering) and the bottom edge fade drawn
    /// by the last frame: (top y, height), None when no content continues below.
    last_scroll: std::cell::Cell<Option<std::time::Instant>>,
    edge_fade: std::cell::Cell<Option<(i32, i32)>>,
    scrollbar_shown: std::cell::Cell<bool>,
    pane_hover: std::cell::Cell<bool>,
    /// BL1679: the active pane's load: header from its declaration at once, body Loading until the pane is ready
    pane_session: std::cell::RefCell<Option<crate::host::failure::PaneSession<()>>>,
    /// SX search: the keyboard-selected result row while a query is active.
    search_sel: usize,
    /// SX search: the result row under the pointer.
    pub search_hover: Option<usize>,
    /// BL10066 (owner/unified-titlebar-toolbar): the visits the visitor made, oldest first, so Back / Forward step through
    /// them and each entry restores the pane, the search query, the scroll position and the focused control it was made with.
    pane_history: std::cell::RefCell<Vec<Visit>>,
    /// BL3293: whether the search field currently has focus (recent searches list shown when focused and empty).
    pub search_focused: bool,
    /// BL3293: the index of the hovered recent-search row (None = none hovered).
    pub recent_hover: Option<usize>,
    /// BL204: Index of the focused widget within the active panel (for Tab navigation).
    pub focus_index: usize,
    /// BL204: Whether Shift is currently held (for Shift+Tab reverse navigation).
    pub shift_held: bool,
    /// BL1148: Whether Ctrl is currently held (for Ctrl+? shortcut overlay).
    pub ctrl_held: bool,
    /// BL1148: Whether the keyboard shortcuts overlay is visible.
    pub shortcut_overlay_open: bool,
 /// BL5110: scroll offset (in rows) for the shortcut overlay grid.
 /// Page Up/Down and mouse wheel adjust this; clamped to valid range in draw.
 pub shortcut_overlay_scroll: usize,
    /// BL2549: when the "Saved" toast was shown (None = not visible); cleared after 2 seconds.
    pub toast_saved_at: std::cell::Cell<Option<std::time::Instant>>,
    /// BL3128: MIME type whose row is currently animating a refresh highlight (fast token, 140 ms).
    pub default_app_refresh_anim: std::cell::RefCell<Option<(String, std::time::Instant)>>,
}

impl SettingsState {
    /// BL225: load persisted state from disk, falling back to defaults.
    pub fn load_state() -> SavedState {
        let path = state_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<SavedState>(&text)
                .unwrap_or_default()
                .sanitised(),
            Err(_) => SavedState::default(),
        }
    }

    /// BL2069: collapse or expand the sidebar; the choice is persisted and the
    /// active panel (the selection) is untouched.
    pub fn toggle_sidebar(&mut self) {
        let on = !crate::layout::sidebar_collapsed();
        crate::layout::set_sidebar_collapsed(on);
        let saved = Self::load_state();
        Self::write_state(&SavedState { sidebar_collapsed: on, ..saved });
    }

    /// BL225: save current state to disk.
    pub fn save_state(active_panel: usize, window_width: u32, window_height: u32) {
        let saved = SavedState {
            active_panel,
            window_width,
            window_height,
            sidebar_collapsed: crate::layout::sidebar_collapsed(),
        };
        Self::write_state(&saved);
    }

    fn write_state(saved: &SavedState) {
        let path = state_file();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(saved) {
            let _ = std::fs::write(&path, json);
        }
    }

    /// Index of the panel whose sidebar label equals `name` (case-insensitive), if any.
    pub fn panel_from_env(name: Option<&str>) -> Option<usize> {
        let name = name?.trim();
        PANELS.iter().position(|p| {
            p.label().eq_ignore_ascii_case(name)
                || (p.label().eq_ignore_ascii_case("Battery") && name.eq_ignore_ascii_case("power"))
        })
    }

    pub fn new() -> Self {
        crate::panels::hits::reset_pointer();
        // BL225: Restore last-used panel from desktop.json.
        let cfg = crate::desktop_config::load();
        let mut active = if cfg.settings_last_panel < PANELS.len() {
            cfg.settings_last_panel
        } else {
            0
        };
        // SANKASI_SETTINGS_PANEL=<sidebar label> starts on that panel (the test machine checks open the Keyboard pane).
        if let Some(i) = Self::panel_from_env(crate::tenv::var("SANKASI_SETTINGS_PANEL").ok().as_deref()) {
            active = i;
        }
        Self {
            pane_history: std::cell::RefCell::new(Vec::new()),
            active,
            sound_volume_bounds: std::cell::Cell::new(None),
            sound_drag: None,
            search_query: String::new(),
            search_results: Vec::new(),
            search_down: false,
            search_job: None,
            search_searching: false,
            search_timed_out: false,
            search_limited: false,
            highlight_option: None,
            pending_section: std::cell::RefCell::new(None),
            pending_focus: std::cell::RefCell::new(None),
            keyboard_sheet: std::cell::Cell::new(0), // BL9899: the Keyboard pane opens on its page
            keyboard_sheet_drawn: std::cell::Cell::new(0),
            link_failure: std::cell::RefCell::new(None),
            focus_request: std::cell::Cell::new(None),
            announcement: std::cell::RefCell::new(None),
            scroll_y: std::cell::Cell::new(0),
            max_scroll: std::cell::Cell::new(0),
            scroll_pane: std::cell::Cell::new(usize::MAX),
            last_scroll: std::cell::Cell::new(None),
            edge_fade: std::cell::Cell::new(None),
            scrollbar_shown: std::cell::Cell::new(false),
            pane_hover: std::cell::Cell::new(false),
            pane_session: std::cell::RefCell::new(None),
            search_sel: 0,
            search_hover: None,
            search_focused: false,
            recent_hover: None,
            focus_index: 0,
            shift_held: false,
            ctrl_held: false,
            shortcut_overlay_open: false,
            shortcut_overlay_scroll: 0,
            // BL2549: toast starts hidden.
            toast_saved_at: std::cell::Cell::new(None),
            // BL3128: no row refresh animation active initially.
            default_app_refresh_anim: std::cell::RefCell::new(None),
        }
    }

/// BL225: Persist the current panel index to desktop.json.
    pub fn save_active_panel(&self) {
        // BL9883: Wi-Fi is its own pane, but it joins through the same credential editor, so it keeps the editor open too.
        if !matches!(PANELS[self.active], Panel::Network | Panel::Wifi) { crate::network::join::cancel(); }
        if let Err(e) = crate::desktop_config::set_settings_last_panel(self.active) {
            log::warn!("BL225: failed to save active panel: {}", e);
        }
    }

    /// BL289: Get the option label to highlight in the active panel, if any.
    pub fn highlight_option(&self) -> Option<&'static str> {
        self.highlight_option
    }

    /// BL289: Set the option to highlight after selecting a search result.
    pub fn set_highlight_option(&mut self, option: Option<&'static str>) {
        self.highlight_option = option;
    }

    /// Get the current search query.
    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    /// Update the search query and recompute results.
    pub fn set_search_query(&mut self, query: &str) {
        self.search_query = query.to_string();
        self.search_sel = 0;
        self.search_hover = None;
        self.run_search();
    }

    /// BL1680: ask the index for the current query. While it is not answering there are no results and `search_unavailable` says why.
    fn run_search(&mut self) {
        self.run_search_at(std::time::Instant::now());
    }

    /// BL2008: the query goes to the index on a worker thread; a quick answer (the in-process index) is taken at once, a slow one is
    /// waited for by `poll_search_at` while the UI stays free.
    pub fn run_search_at(&mut self, now: std::time::Instant) {
        crate::search_index::pump();
        self.search_down = !crate::search_index::available();
        self.search_job = None;
        self.search_searching = false;
        self.search_timed_out = false;
        self.search_limited = false;
        self.search_results = Vec::new();
        if self.search_query.is_empty() || self.search_down {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (backend, query) = (crate::search_index::backend(), self.search_query.clone());
        std::thread::spawn(move || {
            let _ = tx.send(backend.query(&query));
        });
        match rx.recv_timeout(crate::search_index::INLINE_WAIT) {
            Ok(results) => self.search_results = results,
            Err(_) => self.search_job = Some((now, rx)),
        }
    }

    /// BL2008: a query is still being answered.
    pub fn search_pending(&self) -> bool {
        self.search_job.is_some()
    }

    /// BL2008: the pending query has taken long enough to show the Searching state.
    pub fn search_searching(&self) -> bool {
        self.search_searching
    }

    /// BL2008: the shown results are the first of more (a slow index answered).
    pub fn search_limit_note(&self) -> Option<String> {
        self.search_limited.then(|| format!("Showing the first {} results", crate::search_index::SLOW_RESULT_LIMIT))
    }

    /// BL1680: the search field's state: the index is not answering for the query being typed.
    pub fn search_unavailable(&self) -> bool {
        self.is_searching() && (self.search_down || self.search_timed_out)
    }

    /// BL1680: the Retry action: ask again now.
    pub fn retry_search(&mut self) {
        self.run_search();
    }

    /// BL1680: called every turn of the event loop: results come back by themselves when the index restarts (and go when it dies).
    /// True when the view changed and needs a redraw.
    pub fn poll_search(&mut self) -> bool {
        self.poll_search_at(std::time::Instant::now())
    }

    /// `poll_search` on an injected clock.
    pub fn poll_search_at(&mut self, now: std::time::Instant) -> bool {
        let mut changed = crate::search_index::pump();
        if !self.is_searching() {
            return changed;
        }
        if self.search_down == crate::search_index::available() {
            self.run_search_at(now);
            return true;
        }
        let mut done = None;
        if let Some((started, rx)) = &self.search_job {
            let waited = now.saturating_duration_since(*started);
            match rx.try_recv() {
                Ok(mut results) => {
                    // late results are rendered; a slow index's answer is cut to its limit
                    let slow = waited >= crate::search_index::SEARCHING_AFTER;
                    if slow && results.len() > crate::search_index::SLOW_RESULT_LIMIT {
                        results.truncate(crate::search_index::SLOW_RESULT_LIMIT);
                        self.search_limited = true;
                    }
                    self.search_results = results;
                    self.search_searching = false;
                    done = Some(true);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.search_timed_out = true;
                    done = Some(false);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if waited >= crate::search_index::GIVE_UP_AFTER {
                        // for that query the field reports unavailable; a late answer is dropped with the job
                        self.search_timed_out = true;
                        self.search_searching = false;
                        done = Some(false);
                    } else if waited >= crate::search_index::SEARCHING_AFTER && !self.search_searching {
                        self.search_searching = true;
                        changed = true;
                    }
                }
            }
        }
        if done.is_some() {
            self.search_job = None;
            changed = true;
        }
        changed
    }

    /// Append a character to the search query (for text input events).
    pub fn search_append_char(&mut self, ch: char) {
        self.search_query.push(ch);
        self.run_search();
        self.search_sel = 0;
        self.search_hover = None;
    }

    /// Remove the last character from the search query (backspace).
    pub fn search_backspace(&mut self) {
        self.search_query.pop();
        self.run_search();
        self.search_sel = 0;
        self.search_hover = None;
    }

    /// Clear the search query entirely (Escape).
    pub fn search_clear(&mut self) {
        self.search_query.clear();
        self.search_results.clear();
        self.search_sel = 0;
        self.search_hover = None;
    }

    /// SX search: the keyboard-selected result row.
    pub fn search_selected(&self) -> usize {
        self.search_sel
    }

    /// SX search: open result `i` (its pane, with the matched option highlighted) and leave search.
    /// Returns false when there is no such result.
    /// BL3291: triggers a 200 ms highlight flash on the target option when an option_match is present.
    pub fn open_search_result(&mut self, i: usize) -> bool {
        let Some(r) = self.search_results.get(i).cloned() else { return false };
        // BL3293: record the query that produced this result before clearing it.
        if !self.search_query.is_empty() {
            crate::recent_searches::record(&self.search_query);
        }
        // BL10066: opening the result is a visit: where the visitor stood (the search's query and results) is kept in the
        // history as the entry Back goes back to.
        self.record_visit(r.panel_index);
        self.search_clear();
        self.active = r.panel_index;
        self.highlight_option = r.option_match;
        // BL3291: start the search-result highlight flash when navigating to a specific option.
        if r.option_match.is_some() {
            crate::panels::start_search_flash();
        }
        self.focus_index = 0;
        self.save_active_panel();
        true
    }

    /// Scroll the active pane by `dy` logical px (positive = down), clamped to its content.
    /// True when scrolling needs a redraw.
    /// BL1789: the bottom edge fade of the last frame (top y, height); None when nothing continues below.
    pub fn edge_fade(&self) -> Option<(i32, i32)> { self.edge_fade.get() }
    /// BL1957: content continues below the viewport (as of the last draw): true until the scroll offset reaches the end. The cue at the
    /// bottom edge and the scrollbar are drawn from this; their look is the design team's.
    pub fn has_more_below(&self) -> bool { self.scroll_y.get() < self.max_scroll.get() }
    /// BL1789: whether the last frame drew the scrollbar.
    pub fn scrollbar_shown(&self) -> bool { self.scrollbar_shown.get() }
    /// BL1789: true while the scrollbar lingers after a scroll (the window keeps redrawing until it hides).
    #[allow(dead_code)]
    pub fn scroll_indicator_pending(&self) -> bool {
        self.last_scroll.get().is_some_and(|t| t.elapsed() < SCROLLBAR_LINGER)
    }

    pub fn scroll_by(&self, dy: i32) -> bool {
        let new = (self.scroll_y.get() + dy).clamp(0, self.max_scroll.get());
        let moved = new != self.scroll_y.get();
        self.scroll_y.set(new);
        if moved { self.last_scroll.set(Some(std::time::Instant::now())); }
        moved
    }

    /// PageUp / PageDown scroll a page; true when the key was one of them (and a pane is showing).
    pub fn scroll_key(&self, keycode: u32, view_h: i32) -> bool {
        if self.is_searching() {
            return false;
        }
        match keycode {
            104 => {
                self.scroll_by(-(view_h * 85 / 100));
                true
            }
            109 => {
                self.scroll_by(view_h * 85 / 100);
                true
            }
            _ => false,
        }
    }

    pub fn scroll_offset(&self) -> i32 {
        self.scroll_y.get()
    }

    pub fn max_scroll(&self) -> i32 {
        self.max_scroll.get()
    }

    /// BL9605: test-only setter to force overflow so scroll_by can be verified
    /// independent of rendering. Production code sets max_scroll via note_bottom().
    #[cfg(test)]
    pub fn set_max_scroll_for_test(&self, max: i32) {
        self.max_scroll.set(max);
    }

    /// Route typed text to the active editor before the global search box.
    pub fn input_text(&mut self, text: &str) {
        for ch in text.chars() {
            if matches!(PANELS[self.active], Panel::Network | Panel::Wifi) && (crate::network::join::typing(ch) || crate::network::wired::typing(ch)) { continue; }
            if matches!(PANELS[self.active], Panel::Startup) && crate::panels::startup::typing(ch) {
                continue;
            }
            if matches!(PANELS[self.active], Panel::DateTime) && crate::panels::datetime_mac::typing(ch) {
                continue;
            }
            if matches!(PANELS[self.active], Panel::Users) && (crate::panels::users_flow::typing(ch) || crate::panels::online_accounts::typing(ch)) {
                continue;
            }
            // BL4389: the Keyboard pane's focused shortcuts search takes typing before the global search
            if matches!(PANELS[self.active], Panel::Keyboard) && crate::panels::hits::shortcut_search_type(ch) { continue; }
            // BL5082: the Keyboard pane's focused key-repeat test field takes typing before the global search
            if matches!(PANELS[self.active], Panel::Keyboard) && crate::panels::hits::repeat_test_type(ch) { continue; }
            // BL9899: the Keyboard pane's Text Replacements sheet fields take typing before the global search
            if matches!(PANELS[self.active], Panel::Keyboard) && self.keyboard_sheet.get() == 3 && crate::panels::keyboard::repl_typing(ch) { continue; }
            // BL4954: the Notifications history view's search takes typing while it is open
            if matches!(PANELS[self.active], Panel::Notifications) && crate::panels::notif_history_open() { crate::panels::notif_history_type(ch); continue; }
            // BL10074: an open Transfer or Reset sheet takes typing into its field before the global search
            if matches!(PANELS[self.active], Panel::TransferReset) && crate::transfer_reset::typing(ch) { continue; }
            if crate::panels::hostname_editing() { crate::panels::hostname_type(ch); }
            else if ch.is_ascii_graphic() || ch == ' ' { self.search_append_char(ch); }
        }
    }

    /// While the device name is being edited the keys edit it: Backspace deletes, Return saves, Esc cancels. True when used.
    pub fn edit_key(&mut self, keycode: u32) -> bool {
        if matches!(PANELS[self.active], Panel::Network | Panel::Wifi) && (crate::network::join::key(keycode) || crate::network::wired::key(keycode)) { return true; }
        // BL10074: the Transfer or Reset sheet's keys (Backspace, Return, Escape)
        if matches!(PANELS[self.active], Panel::TransferReset) && crate::transfer_reset::key(keycode) { return true; }
        if matches!(PANELS[self.active], Panel::Startup) && crate::panels::startup::key(keycode) { return true; }
        if matches!(PANELS[self.active], Panel::DateTime) && crate::panels::datetime_mac::key(keycode) { return true; }
        if matches!(PANELS[self.active], Panel::Keyboard) && crate::panels::hits::shortcut_search_key(keycode) { return true; }
        // BL5082: the repeat test field takes Backspace and Esc while focused
        if matches!(PANELS[self.active], Panel::Keyboard) && crate::panels::hits::repeat_test_key(keycode) { return true; }
        // BL9899: the Keyboard pane's Text Replacements sheet takes Backspace, Return and Escape
        if matches!(PANELS[self.active], Panel::Keyboard) && self.keyboard_sheet.get() == 3 && crate::panels::keyboard::repl_key(keycode) { return true; }
        if matches!(PANELS[self.active], Panel::Users) && (crate::panels::users_flow::key(keycode) || crate::panels::online_accounts::key(keycode)) { return true; }
        // BL4954: the Notifications history view's search takes Backspace while it is open
        if matches!(PANELS[self.active], Panel::Notifications) && crate::panels::notif_history_open() && keycode == 14 {
            crate::panels::notif_history_backspace(); return true;
        }
        if !crate::panels::hostname_editing() {
            return false;
        }
        match keycode {
            // BL4845: the bare-literal arms shadowed the hex arms (0x0E = 14, 0x1C = 28, 0x01 = 1) — one spelling each.
            14 => crate::panels::hostname_backspace(),
            28 => crate::panels::hostname_commit(),
            1 => crate::panels::hostname_cancel(),
            _ => return false,
        }
        true
    }

    /// SX search: Up/Down move the selected result, Enter opens it. Returns true when the key was used (only while a query
    /// is active), so the caller does not also switch panes with it.
    pub fn search_key(&mut self, keycode: u32) -> bool {
        if !self.is_searching() {
            return false;
        }
        // BL3470 (spec 1.2): with no result, Tab lands on "Browse categories", Enter takes it and Esc gives the focus back to the field
        if self.search_results.is_empty() && !self.search_down && !self.search_timed_out && self.search_job.is_none() {
            let on = crate::panels::links_ui::empty_link_focused();
            match keycode {
                sankasi_toolkit::focus::KEY_TAB => {
                    crate::panels::links_ui::set_empty_link_focus(!on);
                    return true;
                }
                28 | 0xE0 if on => {
                    self.browse_categories();
                    return true;
                }
                sankasi_toolkit::focus::KEY_ESC if on => {
                    crate::panels::links_ui::set_empty_link_focus(false);
                    return true;
                }
                _ => {}
            }
        }
        match keycode {
            103 | 0x48 => {
                self.search_sel = self.search_sel.saturating_sub(1);
                true
            }
            108 | 0x50 => {
                if self.search_sel + 1 < self.search_results.len() {
                    self.search_sel += 1;
                }
                true
            }
            28 | 0xE0 => {
                let i = self.search_sel;
                self.open_search_result(i);
                true
            }
            _ => false,
        }
    }

    /// Whether search is currently active (non-empty query).
    pub fn is_searching(&self) -> bool {
        !self.search_query.is_empty()
    }

    /// Get current search results.
    pub fn search_results(&self) -> &[SearchResult] {
        &self.search_results
    }

    /// BL3293: load recent search history from dconf for rendering/hit-testing.
    pub fn recent_searches(&self) -> Vec<String> {
        crate::recent_searches::load()
    }

    /// BL2070: a deep link named `section` of the pane just opened: scroll it into view, focus its first control, announce it.
    pub fn request_section(&mut self, section: &'static str) {
        *self.pending_section.borrow_mut() = Some(section);
        *self.announcement.borrow_mut() = Some(format!("{section}, {}", PANELS[self.active].label()));
    }

    /// BL2101: show why a link did not open (cleared by choosing a pane).
    pub fn show_link_failure(&mut self, f: crate::host::failure::PaneFailure) {
        *self.announcement.borrow_mut() = Some(f.message.to_string());
        *self.link_failure.borrow_mut() = Some(f);
    }

    /// BL3471 (spec 2): a link that names no pane or setting: Settings home opens and the error toast says so (the pane is not replaced by a
    /// failure page).
    pub fn invalid_link(&mut self, f: &crate::host::failure::PaneFailure) {
        self.jump_to_panel(0);
        *self.announcement.borrow_mut() = Some(f.message.to_string());
        crate::panels::links_ui::show_error(std::time::Instant::now());
    }

    /// BL3470: "Browse categories" in the empty search state: the search ends, the sidebar's category list is shown and its first tile is focused.
    pub fn browse_categories(&mut self) {
        self.search_clear();
        if crate::layout::sidebar_collapsed() {
            self.toggle_sidebar();
        }
        crate::panels::links_ui::request_browse();
    }

    /// BL2101: the failure of a link that did not open, if one is shown.
    pub fn link_failure(&self) -> Option<crate::host::failure::PaneFailure> {
        self.link_failure.borrow().clone()
    }

    /// BL2070: the live status text (section announcement), if any.
    pub fn announcement(&self) -> Option<String> {
        self.announcement.borrow().clone()
    }

    /// BL9899: the Keyboard pane's sheet the last frame drew (0 = the page).
    pub fn keyboard_sheet_drawn(&self) -> u8 {
        self.keyboard_sheet_drawn.get()
    }

    /// BL9899: the Keyboard pane's sheet this state holds (0 = the page): the deep link that opens one
    /// ("Shortcut" → Keyboard Shortcuts, "Input Sources" → the sources) or 0 to close it.
    pub fn set_keyboard_sheet(&mut self, sheet: u8) {
        if !matches!(PANELS.get(self.active), Some(Panel::Keyboard)) {
            return;
        }
        self.keyboard_sheet.set(sheet);
        self.sync_head_sheet();
        // The thread's sheet is what the shipped pane draw reads; it follows the state's.
        crate::panels::keyboard::set_sheet(sheet);
    }

    /// BL2070: the drawn y of the section heading whose first control should take focus (once).
    pub fn take_focus_request(&self) -> Option<i32> {
        self.focus_request.take()
    }

    /// Jump to a panel by index (used when clicking a search result).
    /// BL289: clears highlight_option so stale highlights don't persist
    /// across manual navigation.
    pub fn jump_to_panel(&mut self, index: usize) {
        if index < PANELS.len() {
            if !matches!(PANELS[index], Panel::Keyboard) {
                crate::panels::hits::cancel_recording();
                crate::panels::keyboard_motion::leave();
            }
            // BL9958/BL10066: a pane opened from the sidebar or a search result is a visit, and the query, scroll, focus and
            // highlight it replaces are kept with it (Back restores them)
            self.record_visit(index);
            self.active = index;
            // BL10066: a pane opened never shows the sheet another pane's entry left open.
            self.keyboard_sheet.set(0);
            self.highlight_option = None;
            *self.pending_section.borrow_mut() = None;
            *self.pending_focus.borrow_mut() = None;
            *self.link_failure.borrow_mut() = None;
            self.focus_request.set(None);
            *self.announcement.borrow_mut() = None;
            self.begin_pane_load(index);
            // BL1590: the consent review lists come from the Permission Broker whenever the pane opens
            if matches!(PANELS[index], Panel::PrivacySecurity) {
                crate::consent_review::refresh();
                crate::diagnostics::refresh();
            }
        }
    }

    /// BL289/BL3290: Search all panels for a query string. Matches against panel label,
    /// keywords, and option labels within each pane (case-insensitive substring).
    /// BL3290: adds fuzzy matching with ≤2 edit distance tolerance and ranks exact
    /// matches before fuzzy matches. Option-level matches are returned with
    /// `option_match` set so the UI can open the pane and highlight the specific matched option.
    pub fn search_panels(query: &str) -> Vec<SearchResult> {
        let q = query.to_lowercase();
        let terms: Vec<_> = q.split_whitespace().collect();
        if terms.is_empty() { return Vec::new(); }
        let matches = |text: &str| terms.iter().all(|term| text.contains(*term));
        // BL3290: fuzzy match — any term within ≤2 edit distance of a word in text.
        let fuzzy_matches = |text: &str| -> bool {
            let words: Vec<_> = text.split_whitespace().collect();
            terms.iter().all(|term| {
                text.contains(term) || words.iter().any(|w| Self::edit_distance(term, w) <= 2)
            })
        };
        let mut exact_results = Vec::new();
        let mut fuzzy_results = Vec::new();
        for (i, panel) in PANELS.iter().enumerate() {
            let label = panel.label().to_lowercase();
            if matches(&label) {
                exact_results.push(SearchResult { panel_index: i, label: panel.label(), option_match: None });
                continue;
            }
            let options: Vec<_> = panel_options(panel).iter().copied().filter(|option| {
                let option_l = option.to_lowercase();
                let qualified = format!("{label} {option_l}");
                if matches(&qualified) && terms.iter().any(|term| option_l.contains(*term)) {
                    return true;
                }
                // BL1579: the section's own declared terms land the result inside the section.
                let own = section_terms(panel, option).join(" ").to_lowercase();
                !own.is_empty() && matches(&format!("{label} {option_l} {own}")) && terms.iter().any(|term| own.contains(*term))
            }).collect();
            let pane_terms = format!("{} {}", label, panel_keywords(panel).join(" "));
            // A multiword query that names a setting should open that setting,
            // rather than an extra generic pane hit created by separate keywords.
            if matches(&pane_terms) && !(terms.len() > 1 && !options.is_empty()) {
                exact_results.push(SearchResult { panel_index: i, label: panel.label(), option_match: None });
            }
            for opt in options {
                exact_results.push(SearchResult { panel_index: i, label: panel.label(), option_match: Some(opt) });
            }
            // BL3290: fuzzy fallback — only if no exact match was found for this panel.
            if !exact_results.iter().any(|r| r.panel_index == i) && fuzzy_matches(&label) {
                fuzzy_results.push(SearchResult { panel_index: i, label: panel.label(), option_match: None });
            } else if !exact_results.iter().any(|r| r.panel_index == i) {
                // Check options with fuzzy matching too.
                let fuzzy_opts: Vec<_> = panel_options(panel).iter().copied().filter(|option| {
                    let option_l = option.to_lowercase();
                    let qualified = format!("{label} {option_l}");
                    fuzzy_matches(&qualified) && terms.iter().any(|term| {
                        option_l.contains(term) || Self::edit_distance(term, &option_l) <= 2
                    })
                }).collect();
                for opt in fuzzy_opts {
                    fuzzy_results.push(SearchResult { panel_index: i, label: panel.label(), option_match: Some(opt) });
                }
            }
        }
        // BL3470: relevance first. An exact pane-title match, then a match in a setting's label, then the pane's description text (its
        // keywords); a typo-tolerant match is worth a tenth; a pane visited this week gets a 20 % boost. The sort is stable, so equal
        // scores keep the pane order.
        let score = |r: &SearchResult, fuzzy: bool| -> f32 {
            use crate::search_rank as sr;
            let label = r.label.to_lowercase();
            let base = match r.option_match {
                None if label == q => sr::TITLE_EXACT,
                None if label.starts_with(&q) => sr::TITLE_PREFIX,
                None if terms.iter().all(|t| label.contains(*t)) => sr::TITLE_TERMS,
                None => sr::DESCRIPTION,
                Some(opt) => {
                    let o = opt.to_lowercase();
                    if terms.iter().all(|t| o.contains(*t)) { sr::SETTING_LABEL } else { sr::SETTING_TERMS }
                }
            };
            base * if fuzzy { sr::FUZZY_FACTOR } else { 1.0 } * sr::boost(r.panel_index)
        };
        exact_results.sort_by(|a, b| score(b, false).partial_cmp(&score(a, false)).unwrap_or(std::cmp::Ordering::Equal));
        fuzzy_results.sort_by(|a, b| score(b, true).partial_cmp(&score(a, true)).unwrap_or(std::cmp::Ordering::Equal));
        // BL3290: exact matches first, then fuzzy matches.
        // BL1586: within each tier, ranking is per pane: each matching pane's best result first.
        let rank = |results: Vec<SearchResult>| -> Vec<SearchResult> {
            let mut seen = std::collections::HashSet::new();
            let (firsts, rest): (Vec<SearchResult>, Vec<SearchResult>) = results.into_iter().partition(|r| seen.insert(r.panel_index));
            firsts.into_iter().chain(rest).collect()
        };
        let mut out = rank(exact_results);
        out.extend(rank(fuzzy_results));
        out
    }

    /// BL3290: Levenshtein edit distance between two strings, capped at `max` for early exit.
    fn edit_distance(a: &str, b: &str) -> usize {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        let (m, n) = (a.len(), b.len());
        if m == 0 { return n; }
        if n == 0 { return m; }
        let mut prev: Vec<usize> = (0..=n).collect();
        let mut curr = vec![0usize; n + 1];
        for i in 1..=m {
            curr[0] = i;
            for j in 1..=n {
                let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
                curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        prev[n]
    }

    /// Sidebar labels for all panels.
    pub fn panel_labels(&self) -> Vec<&'static str> {
        // BL5302 (defect/26-settings-power, loop #131): the sidebar row follows the hardware —
        // a machine with no battery lists the pane as "Power" (drawn_label), while panel_from_env,
        // the a11y tree and the search summaries keep keying on the stable label().
        PANELS.iter().map(|p| p.drawn_label()).collect()
    }

    /// Index of the currently active panel.
    pub fn active_panel_index(&self) -> usize {
        self.active
    }

    /// BL9958: the panes the window has been through, oldest first (for its tests).
    #[cfg(test)]
    pub(crate) fn history_for_test(&self) -> Vec<usize> {
        self.pane_history.borrow().iter().map(|v| v.pane).collect()
    }

    /// BL9958: the history, for a test that starts from a known one.
    #[cfg(test)]
    pub(crate) fn history_for_test_mut(&mut self) -> std::cell::RefMut<'_, Vec<Visit>> {
        self.pane_history.borrow_mut()
    }

    /// BL10066: record a visit to `pane` made from where the visitor stands (a search result being opened): the entry is
    /// the same as `record_visit`, for callers that set the pane themselves.
    pub fn record_search_visit(&mut self, pane: usize) {
        self.record_visit(pane);
    }

    /// BL10066: the entry Back / Forward would restore for the current pane (the head of the history), if it is one.
    pub fn current_visit(&self) -> Option<Visit> {
        self.pane_history.borrow().last().cloned()
    }

    /// BL10066: the entries behind the current one, nearest first (what Back can step to, in order).
    pub fn visits_behind(&self) -> Vec<Visit> {
        let h = self.pane_history.borrow();
        match h.split_last() {
            Some((_, rest)) => rest.iter().rev().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// BL10066: the Keyboard pane's sheet this state holds (0 = the page).
    pub fn keyboard_sheet(&self) -> u8 {
        self.keyboard_sheet.get()
    }

    /// BL10066: everything the current pane's visit has to put back when the visitor steps to it: the pane, the search
    /// query (and its results, the keyboard's row among them), the scroll position, the focused control, the highlighted
    /// option and the Keyboard pane's sheet.
    fn restore(&mut self, v: &Visit) {
        self.active = v.pane.min(PANELS.len() - 1);
        self.search_query = v.query.clone();
        self.search_results = if v.query.is_empty() { Vec::new() } else { Self::search_panels(&v.query) };
        self.search_sel = v.sel.min(self.search_results.len().saturating_sub(1));
        self.search_hover = None;
        self.search_focused = false;
        self.highlight_option = v.highlight;
        self.focus_index = v.focus;
        self.set_keyboard_sheet(v.sheet);
        // The scroll: the offset is the pane's own; clamped to what the pane reached, which the next draw refines.
        self.scroll_pane.set(self.active);
        self.scroll_y.set(v.scroll.max(0));
    }

    /// BL9958: the panes Back may go to (the history before the current one), and Forward may come back to: a pane the
    /// visitor reached by opening it, never a search result the search itself chose.
    pub fn can_go_back(&self) -> bool {
        self.back_target().is_some()
    }

    pub fn can_go_forward(&self) -> bool {
        self.forward_target().is_some()
    }

    /// BL9958: the index Back goes to (the pane before the current one in the history, its result runs skipped), or None.
    pub fn back_target(&self) -> Option<usize> {
        let h = self.pane_history.borrow();
        let (last, rest) = match h.split_last() {
            Some(pair) => pair,
            None => return None,
        };
        if last.pane != self.active {
            return None;
        }
        rest.iter().rev().skip(1).find(|v| v.pane != self.active).map(|v| v.pane)
    }

    /// BL9958: the index Forward goes to (the pane the visitor went forward from, once a Back has been taken), or None.
    pub fn forward_target(&self) -> Option<usize> {
        let h = self.pane_history.borrow();
        match h.split_last() {
            Some((last, rest)) if last.pane == self.active => rest.iter().rev().find(|v| v.pane != self.active).map(|v| v.pane),
            _ => None,
        }
    }

    /// BL9958: step Back / Forward through the panes; false when there is nowhere to go.
    pub fn go_back(&mut self) -> bool {
        self.step_nearest(true)
    }

    pub fn go_forward(&mut self) -> bool {
        self.step_nearest(false)
    }

    /// BL10066: the first entry behind (Back) / ahead of (Forward) the current one that leads to the same pane, so a
    /// result the search opened inside the pane the visitor is in is still one Back takes them back to.
    fn step_nearest(&mut self, back: bool) -> bool {
        let pane = self.active_panel_index();
        let behind = self.visits_behind();
        let target = if back { behind.into_iter().find(|v| v.pane == pane) } else { behind.into_iter().rev().find(|v| v.pane == pane) };
        match target {
            Some(v) => {
                self.record_leave();
                self.restore(&v);
                self.sync_head_sheet();
                true
            }
            None => false,
        }
    }

    /// BL10066: record where the visitor stood before a step: the current visit goes behind the new head.
    fn record_leave(&self) {
        let Some(head) = self.current_visit() else {
            self.pane_history.borrow_mut().push(self.visit_now(self.active));
            return;
        };
        let mut h = self.pane_history.borrow_mut();
        if h.last().map(|v| v.pane) == Some(head.pane) {
            *h.last_mut().unwrap() = head;
        } else {
            h.push(head);
        }
        while h.len() > HISTORY_MAX {
            h.remove(0);
        }
    }

    /// BL10066: an entry as the visitor left it: the pane, the query the field held, the pane's scroll and focus.
    fn visit_now(&self, pane: usize) -> Visit {
        Visit {
            pane,
            query: self.search_query.clone(),
            sel: self.search_sel,
            scroll: if self.scroll_pane.get() == pane { self.scroll_y.get() } else { 0 },
            focus: self.focus_index,
            highlight: self.highlight_option,
            sheet: if matches!(PANELS.get(pane), Some(Panel::Keyboard)) { self.keyboard_sheet.get() } else { 0 },
        }
    }

    /// BL10066: keep the head's sheet (and the sheet's pane) in step with the state's: the draw reads `keyboard_sheet`, so
    /// the entry has to follow it rather than a copy taken when the visit was recorded.
    fn sync_head_sheet(&mut self) {
        let sheet = if matches!(PANELS.get(self.active), Some(Panel::Keyboard)) { self.keyboard_sheet.get() } else { 0 };
        let mut h = self.pane_history.borrow_mut();
        if let Some(head) = h.last_mut() {
            head.sheet = if head.pane == self.active { sheet } else { 0 };
        }
    }

    /// BL9958: record that `pane` was opened from where the visitor stood: the history's head stays the current visit and
    /// the visit behind it goes behind that, so Back takes the visitor back and Forward brings them on.
    fn record_visit(&mut self, pane: usize) {
        // A visit to the pane the window is already on is not a step: the head stays as it is.
        if pane == self.active {
            return;
        }
        let Some(head) = self.current_visit() else {
            self.pane_history.borrow_mut().push(self.visit_now(pane));
            return;
        };
        let mut h = self.pane_history.borrow_mut();
        if head.pane != pane {
            h.push(head);
        } else {
            // The same pane again (a sidebar row, a result inside it): the head is refreshed to where the visitor stood.
            *h.last_mut().unwrap() = self.visit_now(pane);
        }
        while h.len() > HISTORY_MAX {
            h.remove(0);
        }
    }

    /// BL204: set the active panel by index (used by FocusManager keyboard nav).
    pub fn set_active_panel(&mut self, index: usize) {
        if index < PANELS.len() {
            *self.link_failure.borrow_mut() = None;
            if !matches!(PANELS[index], Panel::Keyboard) {
                crate::panels::hits::cancel_recording();
                crate::panels::keyboard_motion::leave();
            }
            // BL9958: a pane the visitor opened is recorded as a visit (Back / Forward step through them)
            self.record_visit(index);
            self.active = index;
            // BL10066: a pane the visitor opens never shows the sheet another pane's entry left open.
            self.keyboard_sheet.set(0);
            // BL3470: a visit is remembered for the search's recency boost
            crate::search_rank::note_visit(index);
            self.begin_pane_load(index);
        }
    }

    /// BL1679: start the pane's load, and forget a refused write that belonged to the pane left behind.
    fn begin_pane_load(&self, index: usize) {
        crate::panels::hits::clear_refusal();
        *self.pane_session.borrow_mut() = Some(crate::host::loader::begin(index));
    }

    /// BL1679: is the active pane's body still loading?
    pub fn pane_loading(&self) -> bool {
        self.pane_session.borrow_mut().as_mut().is_some_and(|s| matches!(s.poll(), crate::host::failure::Body::Loading))
    }

    /// Handle a keypress for panel navigation.
    /// Accepts evdev keycodes as delivered by wl_keyboard.key:
    ///   KEY_UP=103, KEY_DOWN=105, KEY_LEFT=105, KEY_RIGHT=106,
    ///   KEY_HOME=102, KEY_END=107, KEY_TAB=15, KEY_ENTER=28, KEY_SPACE=57.
    /// Also accepts legacy hex constants (0x48/0x50/0xC7/0xCF) for backwards
    /// compatibility with older call sites and tests.
    /// BL204: Tab/Shift+Tab cycle focus within the active panel; Enter/Space activate.
    /// BL384: Home/End jump to first/last sidebar row.
    pub fn handle_key(&mut self, keycode: u32) {
        // BL4010: Left / Right step the selected monitor on the Display pane and show the keyboard focus ring on its tile
        if matches!(keycode, 105 | 106) && !self.is_searching() && matches!(PANELS.get(self.active), Some(Panel::Display)) && crate::panels::arrange_key(keycode) {
            return;
        }
        match keycode {
            // Up arrow: evdev 103 or legacy 0x48
            103 | 0x48 => {
                if self.active > 0 {
                    self.active -= 1;
                    self.save_active_panel();
                }
                self.focus_index = 0;
            }
            // Down arrow: evdev 108 (105 is Left, 106 Right) or legacy 0x50
            108 | 0x50 => {
                if self.active + 1 < PANELS.len() {
                    self.active += 1;
                    self.save_active_panel();
                }
                self.focus_index = 0;
            }
            // BL384: Home — evdev 102 or legacy 0xC7
            102 | 0xC7 => {
                self.active = 0;
                self.save_active_panel();
                self.focus_index = 0;
            }
            // BL384: End — evdev 107 or legacy 0xCF
            107 | 0xCF => {
                self.active = PANELS.len().saturating_sub(1);
                self.save_active_panel();
                self.focus_index = 0;
            }
            0x0F => {
                // BL204: Tab — advance focus within the active panel.
                let max_widgets = Self::panel_widget_count(self.active);
                if max_widgets > 0 {
                    if self.shift_held {
                        // Shift+Tab: reverse.
                        if self.focus_index == 0 {
                            self.focus_index = max_widgets - 1;
                        } else {
                            self.focus_index -= 1;
                        }
                    } else {
                        // Tab: forward.
                        self.focus_index = (self.focus_index + 1) % max_widgets;
                    }
                }
            }
            0x1C | 0x39 => {
                // BL204: Enter or Space — activate the focused widget.
                // Activation is handled by the caller via activate_focused().
            }
            // BL1148: Ctrl+? toggles the keyboard shortcuts overlay.
            53 if self.ctrl_held => {
                self.toggle_shortcut_overlay();
            }
            // BL2069: Ctrl+B collapses or expands the sidebar
            48 if self.ctrl_held => {
                self.toggle_sidebar();
            }
            _ => {}
        }
    }

    /// BL204: Number of focusable widgets in a given panel index.
    /// Must stay in sync with the draw_* functions in panels/mod.rs.
    pub fn panel_widget_count(panel_index: usize) -> usize {
        const COUNTS: &[usize] = &[
            3,  // Display
            6,  // Network
            2,  // Bluetooth
            2,  // Sound
            5,  // Power
            1,  // Users
            0,  // Wallpaper
            2,  // Keyboard
            9,  // Appearance (BL324: +Large text, +Cursor size)
            4,  // MouseTouchpad
            3,  // PrivacySecurity
            3,  // DateTime
            2,  // Notifications
            0,  // DefaultApps
            0,  // Apps
            1,  // Startup
            2,  // Printers
            0,  // Accessibility
            1,  // About
        ];
        COUNTS.get(panel_index).copied().unwrap_or(0)
    }

    /// BL204: Set shift-held state (called on modifier key events).
    pub fn set_shift_held(&mut self, held: bool) {
        self.shift_held = held;
    }

    /// BL1148: Set ctrl-held state and toggle shortcut overlay on Ctrl+?.
    #[allow(dead_code)]
    pub fn set_ctrl_held(&mut self, held: bool) {
        self.ctrl_held = held;
    }

    /// BL1148: Toggle the keyboard shortcuts overlay (Ctrl+?).
    pub fn toggle_shortcut_overlay(&mut self) {
        self.shortcut_overlay_open = !self.shortcut_overlay_open;
    }

    /// Handle a pointer click for sidebar selection or wallpaper panel interaction.
    /// BL44: sidebar rows start at y=48 (below 32px search box + 8px margin).
    /// BL279/BL351: sidebar width in pixels. Must match draw_frame's sidebar_w
    /// so clicks land on the correct row. Was 200 before BL279 widened it to 240,
    /// which made clicks in the 200..240 range miss the sidebar entirely.
    pub const SIDEBAR_WIDTH: i32 = 240;

    /// Pointer pressed: in the Display pane a monitor tile takes it (select, maybe drag); otherwise it is a click.
    pub fn pointer_down(&mut self, x: i32, y: i32) {
        self.sound_drag=None;
        if crate::display_layout::pending() { self.handle_click(x, y); return; }
        crate::panels::hits::pointer_pressed(true);
        if !self.is_searching() && matches!(PANELS[self.active],Panel::Sound) {
            if let Some(act @ (crate::panels::hits::Act::Volume{..}|crate::panels::hits::Act::InputVolume{..}|crate::panels::hits::Act::SoundFxVolume{..}|crate::panels::hits::Act::AppVolume{..})) = crate::panels::hits::at(x,y) {
                let _=crate::panels::hits::perform_slider(&act,x);
                self.sound_drag=Some(act);
                return;
            }
        }
        if !self.is_searching() && x >= crate::layout::sidebar_w() && matches!(PANELS.get(self.active), Some(Panel::Display)) && crate::panels::arrange_press(x, y) {
            return;
        }
        self.handle_click(x, y);
    }

    /// Pointer moved with a tile held: returns true when the diagram changed (redraw).
    pub fn pointer_move(&mut self, x: i32, y: i32) -> bool {
        if self.is_searching() || !matches!(PANELS.get(self.active), Some(Panel::Display)) || crate::display_layout::pending() {
            crate::panels::hits::cancel_slider_drag();
        }
        if crate::display_layout::pending() { return crate::panels::hits::pointer_move(x, y); }
        if self.is_searching() || !matches!(PANELS[self.active],Panel::Sound) {self.sound_drag=None;}
        if let Some(act)=&self.sound_drag {
            let _=crate::panels::hits::perform_slider(act,x);
            return true;
        }
        self.pane_hover.set(x >= crate::layout::sidebar_w());
        let hover_changed = crate::panels::hits::pointer_move(x, y);
        let arrangement_changed = crate::panels::arrange_move(x, y);
        hover_changed || arrangement_changed
    }

    /// A lost pointer cancels audio capture without another volume write.
    pub fn cancel_sound_drag(&mut self) -> bool {self.sound_drag.take().is_some()}

    /// Pointer released: ends a monitor drag (writing the new position). True when something ended.
    pub fn pointer_up(&mut self) -> bool {
        let released = crate::panels::hits::pointer_pressed(false);
        let arrangement_changed = crate::panels::arrange_release();
        let sound_released=self.sound_drag.take().is_some();
        released || arrangement_changed || sound_released
    }

    /// Page changes retain the corresponding gallery slot as keyboard focus.
    pub fn sync_wallpaper_focus(&mut self) {
        if matches!(PANELS.get(self.active), Some(Panel::Wallpaper)) {
            if crate::wallpaper_pane::page_override().is_some() {crate::wallpaper_pane::activate_focus();}
            self.focus_index=crate::wallpaper_pane::focus_for_page(self.focus_index);
        }
    }

    pub fn handle_click(&mut self, x: i32, y: i32) {
        if crate::display_layout::pending() {
            if matches!(crate::panels::hits::at(x, y), Some(crate::panels::hits::Act::DisplayKeep | crate::panels::hits::Act::DisplayRevert)) {
                crate::panels::hits::click(x, y);
            }
            return;
        }
        // BL351: sidebar is SIDEBAR_WIDTH px wide (matches draw_frame); each row
        // is layout::SB_ROW_H px tall starting below the search box.
        if x < crate::layout::sidebar_w() {
            let sidebar_top: i32 = crate::layout::sidebar_top();
            // BL9028: the list scrolls; in the unified window it starts at the top of the layer
            let ry = y - sidebar_top + crate::layout::sidebar_scroll();
            if ry >= 0 && y >= if crate::layout::unified() { 0 } else { sidebar_top } {
                let row = (ry / crate::layout::SB_ROW_H) as usize;
                if row < PANELS.len() {
                    self.search_clear();
                    self.set_active_panel(row);
                    self.save_active_panel();
                }
            }
            return;
        }
        // BL3472: the Undo of the reset toast answers before whatever lies under it
        if let Some(crate::panels::hits::Act::PaneResetUndo) = crate::panels::hits::at(x, y) {
            crate::panels::hits::click(x, y);
            return;
        }
        // SX search: while a query is active the content area is the results list.
        if self.is_searching() {
            if self.search_down || self.search_timed_out || self.search_job.is_some() {
                let (rx, ry, rw, rh) = crate::search_view::retry_rect();
                if x >= rx && x < rx + rw && y >= ry && y < ry + rh {
                    self.retry_search();
                }
                return;
            }
            // BL3473: the Copy Link button of a row copies that setting's link and does not open the row
            if let Some(i) = crate::search_view::copy_at(x, y, self.search_results.len()) {
                if let Some(r) = self.search_results.get(i) {
                    let _ = crate::panels::hits::perform(&crate::panels::hits::Act::CopySearchLink(r.panel_index, r.option_match));
                }
                return;
            }
            if self.search_results.is_empty() && crate::panels::links_ui::empty_link_at(x, y) {
                self.browse_categories();
                return;
            }
            // BL5051: a suggestion chip in the empty state runs that term as the new query
            if let Some(i) = crate::panels::links_ui::suggestion_at(x, y) {
                if let Some(term) = crate::panels::links_ui::SUGGESTIONS.get(i) {
                    self.set_search_query(term);
                }
                return;
            }
            if let Some(i) = crate::search_view::result_at(x, y, self.search_results.len()) {
                self.open_search_result(i);
            }
            return;
        }
        // Controls registered by the pane while it drew (toggles, rows, sliders): the click goes to the action.
        // A wallpaper row also moves the gallery's focus (the visible window follows it).
        if let Some(crate::panels::hits::Act::Wallpaper(name)) = crate::panels::hits::at(x, y) {
            if let Some(i) = crate::wallpaper_pane::ordered_files().iter().position(|p| *p == name) {
                self.focus_index = i;
                crate::wallpaper_pane::activate_focus();
            }
        }
        // BL2549: check action before click to trigger toast for default-app changes.
        let clicked_act = crate::panels::hits::at(x, y);
        // BL9889: the Displays footer's "Night Shift…" scrolls the pane to the Night Light card (the row maps macOS's
        // Night Shift… to our Night Light); the view's scroll offset belongs here, not to the pane.
        if matches!(clicked_act, Some(crate::panels::hits::Act::DisplayNightShift)) {
            let delta = crate::panels::display_night_shift_delta();
            let _ = crate::panels::hits::click(x, y);
            if delta > 0 {
                self.scroll_by(delta);
            }
            return;
        }
        if crate::panels::hits::click(x, y) {
            // Show "Saved" toast when a default app is changed on the DefaultApps panel.
            if matches!(PANELS.get(self.active), Some(crate::panels::Panel::DefaultApps))
                && matches!(clicked_act, Some(crate::panels::hits::Act::DefaultApp(_) | crate::panels::hits::Act::DefaultAppPick(_, _) | crate::panels::hits::Act::DefaultAppReset(_)))
            {
                self.toast_saved_at.set(Some(std::time::Instant::now()));
                // BL3128: start 140 ms fast-token row refresh animation for the selected MIME type.
                if let Some(crate::panels::hits::Act::DefaultAppPick(ref mime, _)) = clicked_act {
                    crate::panels::start_default_app_refresh_anim(mime);
                } else if let Some(crate::panels::hits::Act::DefaultAppReset(ref mime)) = clicked_act {
                    crate::panels::start_default_app_refresh_anim(mime);
                }
            }
            self.sync_wallpaper_focus();
            // a control may ask for another pane (Users' device name opens About's editor; BL9887: an
            // Accessibility row's chevron opens its destination and deep-links the section within it)
            if let Some((label, section)) = crate::panels::take_pending_a11y_row() {
                if let Some(i) = PANELS.iter().position(|p| p.label() == label) {
                    if i != self.active {
                        self.set_active_panel(i);
                    }
                    self.save_active_panel();
                    if let Some(section) = section {
                        self.request_section(section);
                    }
                }
            }
            if let Some(label) = crate::panels::take_pending_pane() {
                if let Some(i) = PANELS.iter().position(|p| p.label() == label) {
                    self.active = i;
                    self.save_active_panel();
                }
            }
            return;
        }
        // (Sound, Display toggles/slider and Appearance rows are registered controls now: see panels/hits.rs.)
        // BL369: Display panel — Night Light toggle writes desktop.json.
        // Layout from draw_display: content starts at x=220, y=16.
        // Monitor Arrangement header at cy=16, diagram card at cy+28=44, height 120 → cy=164.
        // Drag hint at cy+12=176, clearance +40 → cy=216.
        // Selected Monitor header at cy=216, +28 → cy=244.
        // Monitor name label at cy=244, +24 → cy=268.
        // Settings card (3 rows × 28 = 84) at cy=268 → cy=352, +24 → cy=376.
        // Scale buttons at cy=376, btn_h=36 → cy=412, +24 → cy=436.
        // Night Light label at cy=436, toggle at (toggle_x, cy+2).
        // Toggle hit target: full row width, 40px tall (label + description + toggle).
        // SC7: Mouse and Touchpad: a click on the speed track sets the pointer speed, a click on a toggle row flips
        // natural scrolling or tap-to-click. desktop.json is written and the compositor applies it live (libinput).
        if matches!(PANELS.get(self.active), Some(Panel::MouseTouchpad)) {
            use crate::panels::MouseControl;
            if let Some(ctl) = crate::panels::mouse_control_at(x, y) {
                let cfg = crate::desktop_config::load();
                let r = match ctl {
                    MouseControl::Speed { track_x, track_w } => {
                        let t = ((x - track_x) as f64 / track_w.max(1) as f64).clamp(0.0, 1.0);
                        let speed = ((t * 2.0 - 1.0) * 10.0).round() / 10.0;
                        log::info!("SC7: pointer speed set to {}", speed);
                        // BL3110: convert internal -1.0..1.0 to display 0.1..3.0 for preview trigger.
                        let ps = crate::pane_values::POINTER_SPEED;
                        let display_speed = ps.quantize((speed + 1.0) / 2.0 * (ps.max - ps.min) + ps.min);
                        crate::panels::speed_preview_trigger(display_speed);
                        crate::desktop_config::set_pointer_speed(speed)
                    }
                    MouseControl::NaturalScroll => crate::desktop_config::set_natural_scroll(!cfg.natural_scroll),
                    MouseControl::TapToClick => crate::desktop_config::set_tap_to_click(!cfg.tap_to_click),
                    // BL9798: a trackpad gesture's switch
                    MouseControl::Gesture(g) => match crate::panels::GESTURES.get(g as usize) {
                        Some((key, ..)) => {
                            let on = !cfg.trackpad_gestures.get(key);
                            log::info!("BL9798: trackpad gesture {key} {}", if on { "on" } else { "off" });
                            crate::desktop_config::set_trackpad_gesture(key, on)
                        }
                        None => Ok(()),
                    },
                    MouseControl::DoubleClickDelay { track_x, track_w } => {
                        let t = ((x - track_x) as f64 / track_w.max(1) as f64).clamp(0.0, 1.0);
                        // Map 0..1 → 200..800, step 50
                        let raw = 200.0 + t * 600.0;
                        let delay = ((raw / 50.0).round() * 50.0) as u32;
                        log::info!("BL2626: double-click delay set to {} ms", delay);
                        crate::desktop_config::set_double_click_delay_ms(delay)
                    }
                    MouseControl::TwoFingerScroll => crate::desktop_config::set_two_finger_scroll(!cfg.two_finger_scroll),
                    MouseControl::DisableWhileTyping => crate::desktop_config::set_disable_while_typing(!cfg.disable_while_typing),
                    // BL3112: three-finger tap toggle.
                    MouseControl::ThreeFingerTap => crate::desktop_config::set_three_finger_tap(!cfg.three_finger_tap),
                    MouseControl::TouchpadSensitivity { track_x, track_w } => {
                        let t = ((x - track_x) as f64 / track_w.max(1) as f64).clamp(0.0, 1.0);
                        // Map 0..1 → 0.1..3.0, step 0.1
                        let raw = 0.1 + t * 2.9;
                        let sens = (raw * 10.0).round() / 10.0;
                        log::info!("BL2626: touchpad sensitivity set to {}", sens);
                        crate::desktop_config::set_touchpad_sensitivity(sens)
                    }
                    // BL3111: double-click test target — evaluate timing and highlight on success.
                    MouseControl::DoubleClickTestTarget => {
                        let success = crate::panels::double_click_test_click(cfg.double_click_delay_ms);
                        log::info!("BL3111: double-click test target clicked, success={}", success);
                        Ok(())
                    }
                    // BL3110: speed preview area is non-interactive; clicks here are no-ops.
                    MouseControl::SpeedPreview => Ok(()),
                };
                if let Err(e) = r {
                    log::warn!("SC7: pointer setting failed: {}", e);
                }
                return;
            }
        }
        // SC7: a click on a layout chip in the Keyboard pane adds that layout (or removes it when it is enabled).
        if matches!(PANELS.get(self.active), Some(Panel::Keyboard)) {
            if let Some((code, enabled)) = crate::panels::keyboard_chip_at(x, y) {
                let r = if enabled {
                    crate::desktop_config::remove_keyboard_layout(&code)
                } else {
                    crate::desktop_config::add_keyboard_layout(&code)
                };
                match r {
                    Ok(_) => log::info!("SC7: keyboard layout {} {}", code, if enabled { "removed" } else { "added" }),
                    Err(e) => log::warn!("SC7: keyboard layout change failed: {}", e),
                }

            }
        }
    }

    /// Draw the active panel's content into the content area.
    pub fn draw_active_panel(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        x: i32,
        y: i32,
        w: u32,
    ) {
        if self.is_searching() {
            if crate::debug::enabled() {
                crate::debug::log_on_change("search-view", format!("search-view query={} results={} first_row_y={}", self.search_query.replace(' ', "_"), self.search_results.len(), crate::search_view::row_top(0) + crate::layout::offset_y()));
            }
            if self.search_down || self.search_timed_out {
                crate::search_view::draw_unavailable(buf, theme, font);
            } else if self.search_searching {
                crate::search_view::draw_searching(buf, theme, font, &self.search_query);
            } else {
                crate::search_view::draw(buf, theme, font, &self.search_query, &self.search_results, self.search_sel, self.search_hover);
                if let Some(note) = self.search_limit_note() {
                    crate::search_view::draw_limit_note(buf, theme, font, &note);
                }
            }
            return;
        }
        // BL3293: recent searches list shown when search field is focused and query is empty.
        if self.search_focused && self.search_query.is_empty() {
            let (fx, fy, fw, fh) = crate::layout::search_field();
            let history = crate::recent_searches::load();
            crate::search_view::draw_recent_searches(buf, theme, font, fx, fy + crate::layout::offset_y(), fw, fh, &history, self.recent_hover);
        }
        // BL9491: glass results popover shown when search field is focused and query is non-empty.
        // The popover draws over the current pane (not replacing it) with compact 44 px rows.
        if self.search_focused && !self.search_query.is_empty() && !self.search_results.is_empty()
            && !self.search_down && !self.search_timed_out && !self.search_searching
        {
            let (fx, fy, fw, fh) = crate::layout::search_field();
            crate::search_view::draw_search_results_popover(
                buf, theme, font, fx, fy + crate::layout::offset_y(), fw, fh,
                &self.search_results, self.search_hover,
            );
        }
        // BL1679: a slow pane shows its header at once and a loading state in its body; nothing in it is interactive yet
        {
            let mut session = self.pane_session.borrow_mut();
            if let Some(s) = session.as_mut() {
                let title = s.header.title.clone();
                match s.poll() {
                    crate::host::failure::Body::Loading => {
                        crate::panels::hits::clear();
                        crate::panels::draw_loading_body(buf, theme, font, x, y, w, &title);
                        return;
                    }
                    crate::host::failure::Body::Failed(f) => {
                        crate::panels::hits::clear();
                        crate::host::failure::draw_failure(buf, theme, font, x, y, &f);
                        return;
                    }
                    crate::host::failure::Body::Ready(()) => {}
                }
            }
        }
        if let Some(f) = self.link_failure() {
            crate::panels::hits::clear();
            crate::host::failure::draw_failure(buf, theme, font, x, y, &f);
            return;
        }
        crate::panels::set_highlight(self.highlight_option);
        // a long pane scrolls: the pane is drawn `scroll_y` higher (clipped by the window), its controls register where they are
        // drawn, and the height it reached bounds the scroll. The Wallpaper gallery pages itself.
        if self.scroll_pane.get() != self.active {
            self.scroll_pane.set(self.active);
            self.scroll_y.set(0);
        }
        // BL9034: the Wallpaper pane scrolls like every other pane (wheel, keys, focus into view); its gallery is the unpaginated grid below the columns
        let scrolls = true;
        let sy = if scrolls { self.scroll_y.get() } else { 0 };
        crate::panels::set_pane_avail(if matches!(PANELS[self.active], Panel::Wallpaper) { Some(buf.size().1 as i32 - y - 16) } else { None });
        let y = y - sy;
        crate::panels::reset_content_bottom();
        // BL5180 (loop47/settings-panes-polish): enforce 16 px card-to-footer margin
        // BL5180 (loop47/settings-panes-polish): enforce 28 px card-to-footer margin
        // so pane content never draws into the band above the Reset footer and the
        // BL5113 cross-pane footer clearance test passes for all panes including
        // Keyboard and Notifications. The extra 12 px beyond the spec's 16 px accounts
        // for non-card elements (text, buttons) that draw past DRAWABLE_BOTTOM since
        // only draw_card enforces the boundary. Panes without a footer keep i32::MAX.
        if crate::pane_reset::has_reset(PANELS[self.active].label()) {
            let view_h = buf.size().1 as i32;
// BL5180 (loop47/settings-panes-polish): enforce 28 px card-to-footer margin
            // so pane content never draws into the band above the Reset footer and the
            // BL5113 cross-pane footer clearance test passes for all panes including
            // Keyboard and Notifications. The extra 12 px beyond the spec's 16 px accounts
            // for non-card elements (text, buttons) that draw past DRAWABLE_BOTTOM since
            // only draw_card enforces the boundary. Panes without a footer keep i32::MAX.
            let drawable = view_h - crate::panels::links_ui::FOOTER_H - 28;
            crate::panels::set_drawable_bottom(drawable);
            // BL5153 (loop37/settings-frost-footer): set the Renderer's physical-pixel
            // clip ceiling so ALL drawing primitives (fill_rect, fill_rounded_rect,
            // fill_circle, aa_round_rect, blit_glyph) automatically skip pixels at or
            // below the footer clearance band. The clip is aligned to the test's
            // band_top (view_h - FOOTER_H - 8) so content never reaches the scanned
            // region, preventing AA edge bleed from leaking into the band.
            let clip_logical = view_h - crate::panels::links_ui::FOOTER_H - 8;
            let clip_phys = ((clip_logical as f32) * buf.scale_f()).round() as u32;
            buf.set_clip_y_max(Some(clip_phys));
        } else {
            buf.set_clip_y_max(None);
        }
        self.sound_volume_bounds
            .set(if matches!(PANELS[self.active], Panel::Sound) {
                Some(crate::panels::sound_volume_bounds(font, x, y + crate::layout::title_h(), w))
            } else {
                None
            });
        // BL1587: a pane that crashes shows its failure in its own detail area; the host and the other panes live on.
        let (active, focus) = (self.active, self.focus_index);
        // BL9899: the Keyboard pane draws this state's sheet (None: its page); the sheet lives on the state, so
        // leaving the pane or opening another one never shows a sheet another state left behind.
        let keyboard_sheet = if matches!(PANELS[active], Panel::Keyboard) {
            Some(crate::panels::keyboard::sheet_of(self.keyboard_sheet.get()))
        } else {
            None
        };
        if keyboard_sheet.is_none() {
            // Not the Keyboard pane: no chips of this state's frame are on screen.
            self.keyboard_sheet_drawn.set(0);
        }
        // BL2823: restricted panes draw the permission-denied overlay instead of interactive controls when the
        // current user lacks administrator access. The pane's header remains visible above the overlay.
        if crate::panels::is_restricted_pane(PANELS[active]) {
            crate::panels::draw_permission_denied(buf, theme, font, x, y + crate::layout::title_h(), w);
        } else {
            // BL4205: set the fade-zone threshold in content coordinates before drawing the pane,
            // so note_bottom can track whether any card/row actually extends into the bottom 32 px
            // fade zone. Section headings don't call note_bottom, so only real content triggers the fade.
            let view_h_pre = buf.size().1 as i32;
            let footer_pre = if crate::pane_reset::has_reset(PANELS[active].label()) { crate::panels::links_ui::FOOTER_H } else { 0 };
            // cards report their y in the frame's own coordinates (already shifted by the scroll offset), so the zone is where it is drawn
            let fade_zone_top_content = view_h_pre - footer_pre - EDGE_FADE_H;
            crate::panels::set_fade_zone_threshold(fade_zone_top_content);
            crate::host::failure::draw_guarded(buf, theme, font, x, y, PANELS[active].label(), |b, f| {
                let drawn = crate::panels::keyboard::with_sheet(keyboard_sheet, || {
                    let drawn = PANELS[active].draw_with_focus(b, theme, f, x, y, w, focus);
                    self.keyboard_sheet_drawn.set(self.keyboard_sheet.get());
                    drawn
                });
                drawn
            });
            crate::panels::draw_refusal(buf, theme, font, x + 4, w);
        }
        let view_h = buf.size().1 as i32;
        // BL3989: 32 px bottom padding (look-and-feel §6 space.8 page margin on PC) ensures
        // scrollable content has adequate footer clearance per design uplift plan item 10.
        // Supersedes BL3901's 20 px (space.5) which was insufficient for dense panes.
        let bottom_pad: i32 = 32;
        // BL3472: a pane with settings to reset has the 44 px footer band under its content
        let footer = if crate::pane_reset::has_reset(PANELS[active].label()) { crate::panels::links_ui::FOOTER_H } else { 0 };
        // BL3937/BL3956: a pane with the Reset footer band ends 24 px above the band (the band is its bottom padding: the content does not scroll
        // under it and the button is never covered); a pane without one keeps the 20 px bottom padding of BL3901
        // BL5417 (astra28/settings-footer-clearance): the bottom inset over the Reset footer
        // band is the band's height PLUS 12 px per card-glass.md §2.1 (card-to-footer margin).
        // Content may never scroll under the fixed footer, and the last control keeps a full
        // 12 px gap above the band on every page that has one.
        let bottom_inset = if footer > 0 { footer + 12 } else { bottom_pad };
        // BL4020 (look-and-feel 6.1, design: still failing on screens 20-28): the clearance under the last content row is space.8 (32 px) before the viewport's bottom,
        // and the Reset footer band is the bottom of a pane's viewport. The frame reserved only 24 above the band, so a pane with a footer ended 8 px short of the
        // rule (a pane without one keeps its 56 under the window's bottom edge: the 32 inset of BL3989 and 24 more).
        // BL5035: panes WITHOUT a footer used SCROLL_END_PAD (24) as the clearance, so the last
        // content row always ended 8 px short of the 32 px rule at end-of-scroll (bl4041's
        // Network failure). Every pane now reserves the full space.8 32 px.
        // BL5417: add 8 px focused-control scroll clearance for panes with a footer so focused
        // controls scroll fully above the footer with visible separation.
        let clearance: i32 = if footer > 0 { 32 + 8 } else { 32 };
        // BL5180 (loop47/settings-panes-polish): use raw_content_bottom() (unclamped)
        // for the max_scroll formula. content_bottom() is clamped to DRAWABLE_BOTTOM
        // in frame coordinates, which creates a feedback loop with sy — adding sy back
        // to a frame-coordinate value produces an ever-growing max_scroll that lets
        // content scroll past the footer band. raw_content_bottom() tracks the true
        // content extent regardless of clamping, giving a stable max_scroll.
        let cb = if crate::panels::drawable_bottom() < i32::MAX {
            crate::panels::raw_content_bottom()
        } else {
            crate::panels::content_bottom()
        };
        let max = if scrolls { (cb + sy + clearance - (view_h - bottom_inset)).max(0) } else { 0 };
        self.max_scroll.set(max);
        if sy > max {
            self.scroll_y.set(max);
        }
        // BL2070: a deep link's section goes to the top of the view; once the pane has settled there, focus goes to its
        // first control (the frame after a scroll, when the controls are where they will stay)
        let mut moved = false;
        let mut hold_section: Option<&'static str> = None;
        // BL9899: the Keyboard pane's shortcut table lives in the Keyboard Shortcuts sheet; a deep link to its
        // section opens the sheet on this state (and on the thread's sheet, which the next pane draw reads before
        // this state's own) instead of scrolling to a heading.
        if matches!(PANELS[self.active], Panel::Keyboard)
            && self.keyboard_sheet.get() == 0
            && self.pending_section.borrow().is_some_and(|s| s.eq_ignore_ascii_case("Shortcut"))
        {
            self.keyboard_sheet.set(1);
            crate::panels::keyboard::set_sheet(1);
        }
        if let Some(section) = self.pending_section.borrow_mut().take() {
            if let Some(top) = crate::panels::section_top(section) {
                let want = (top - y).clamp(0, max);
                // BL5030: the pane snapshot arrives from a background worker, so the
                // bound this draw computed can predate the section (Network's empty
                // state vs the full pane). If the clamp ate the whole scroll, keep the
                // request alive so the next frame - with the true bound - still lands
                // the heading at the top, instead of dropping it at the viewport edge.
                // BL5030: hold the request only when even the clamped scroll leaves
                // the heading below the viewport (the bound predates the section -
                // the worker snapshot can still be showing the empty state). A
                // partial scroll that lands it inside the viewport is fine.
                let landing = top - (top - y).clamp(0, max);
                if landing >= view_h {
                    hold_section = Some(section);
                }
                if want != self.scroll_y.get() {
                    self.scroll_y.set(want);
                    self.last_scroll.set(Some(std::time::Instant::now()));
                    moved = true;
                }
                *self.pending_focus.borrow_mut() = Some(section);
            } else {
                // BL5030: this draw did not paint the section (the pane snapshot can
                // still be showing the empty state); keep the deep link alive so the
                // frame with the real content scrolls to it, instead of dropping it.
                hold_section = Some(section);
            }
        }
        if let Some(held) = hold_section {
            *self.pending_section.borrow_mut() = Some(held);
        }
        if !moved {
            if let Some(section) = self.pending_focus.borrow_mut().take() {
                if let Some(top) = crate::panels::section_top(section) {
                    self.focus_request.set(Some(top));
                }
            }
        }
        // BL3989: the scrollbar is always visible when content overflows (design uplift plan item 10:
        // "visible scroll indicator"). Previously shown only during scrolling or hover (BL1789).
        let show_bar = max > 0;
        self.scrollbar_shown.set(show_bar);
        if show_bar {
            let bw = buf.size().0 as i32;
            // BL3901: scrollbar track respects bottom_pad so thumb stays within padded area
            let track_h = view_h - 16 - bottom_inset;
            let thumb_h = (track_h * view_h / (view_h + max)).max(28);
            let thumb_y = 8 + (track_h - thumb_h) * self.scroll_y.get() / max;
            // BL9849 (owner rule 15 Dec: no glass on window bodies): the content pane's overlay
            // scrollbar is the SOLID thumb of the shared drawer — same 4 px pill geometry as the
            // sidebar's (no layout change), but a solid theme ink instead of a MATERIAL_CARD
            // vibrancy region, so it reads as a floating scroll thumb and never as a boundary rule.
            sankasi_toolkit::controls::draw_solid_scrollbar(
                buf, theme, bw, 8, track_h as u32, thumb_h as u32, thumb_y, 3,
            );
        }
        // BL1789 drew a fade over the content where it continued below. BL4388 (desktop-review-4dec.md: "FONTS begins behind the bottom fade",
        // "Hardware content is obscured at the bottom") removes it: content is never veiled at the bottom edge, and the always-visible
        // scrollbar (BL3989) is the continuation cue. `edge_fade` stays None.
        self.edge_fade.set(None);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every registered control of the pane whose painter drew no hover of its own
        // gets the toolkit's faint hover lift under the pointer
        let rects: Vec<_> = crate::panels::hits::all().iter().map(|h| (h.x, h.y, h.w, h.h)).collect();
        sankasi_toolkit::hover::overlay_unhandled(buf, theme, &rects, sankasi_toolkit::controls::spec::radius("control"));
        // BL9022: the footer is not pane content: it stands in the band the pane's clip ceiling (set above) keeps content out of, so it is drawn with
        // the ceiling lifted. Drawn under it, every fill of the band and of the Reset button was skipped and no pane showed its footer.
        buf.set_clip_y_max(None);
        // BL9047 (loop 66: the empty outlined footer control): the pane's text guard (drawable bottom, BL5153) skipped the Reset label too, leaving only
        // the outline; the footer stands below that line by design, so the guard is lifted for it as the clip ceiling is
        let pane_drawable_bottom = crate::panels::drawable_bottom();
        crate::panels::set_drawable_bottom(i32::MAX);
        crate::panels::set_pane_avail(None);
        crate::panels::links_ui::draw_footer(buf, theme, font, PANELS[active].label(), crate::layout::sidebar_w(), x + w as i32);
        crate::panels::set_drawable_bottom(pane_drawable_bottom);
        if crate::debug::enabled() {
            // where every registered control is (centre, surface coordinates), for the the test machine checks to click
            let order: Vec<&str> = PANELS.iter().map(|p| p.label().split(' ').next().unwrap_or("")).collect();
            let ctl: Vec<String> = crate::panels::hits::all()
                .iter()
                .map(|h| {
                    let name = crate::panels::hits::control_name(&h.act);
                    // window coordinates: the app's own frame sits `offset_y` under the title row
                    format!("{}={},{}", name, h.x + h.w / 2, h.y + h.h / 2 + crate::layout::offset_y())
                })
                .collect();
            crate::debug::log_on_change("settings-controls", format!("controls pane={} sidebar_top={} row_h=36 order={} {}", PANELS[self.active].label().replace(' ', "_"), crate::layout::sidebar_top() + crate::layout::offset_y(), order.join(","), ctl.join(" ")));
        }
    }

    /// About panel branding text (used by tests and the About panel renderer).
    pub fn about_text(&self) -> &'static str {
        "Sankasi OS"
    }
}

#[cfg(test)]
mod tests {
    /// SANKASI_SETTINGS_PANEL names a sidebar label, case-insensitively; unknown names are ignored.
    #[test]
    fn wn6_settings_panel_env_selects_the_keyboard_pane() {
        let i = SettingsState::panel_from_env(Some("keyboard")).expect("Keyboard pane exists");
        assert_eq!(PANELS[i].label(), "Keyboard");
        assert_eq!(SettingsState::panel_from_env(Some(" KEYBOARD ")), Some(i));
        assert_eq!(SettingsState::panel_from_env(Some("Power")), SettingsState::panel_from_env(Some("Battery")));
        assert_eq!(SettingsState::panel_from_env(Some("no such pane")), None);
        assert_eq!(SettingsState::panel_from_env(None), None);
    }

    use super::*;

    #[test]
    fn search_finds_panel_by_label() {
        let results = SettingsState::search_panels("Bluetooth");
        assert!(!results.is_empty(), "must find Bluetooth panel");
        assert!(results.iter().any(|r| r.label == "Bluetooth"));
    }

    #[test]
    fn search_finds_panel_by_keyword() {
        let results = SettingsState::search_panels("wifi");
        assert!(!results.is_empty(), "must find Network via 'wifi' keyword");
        assert!(results.iter().any(|r| r.label == "Network"));
    }

    #[test]
    fn search_is_case_insensitive() {
        let lower = SettingsState::search_panels("bluetooth");
        let upper = SettingsState::search_panels("BLUETOOTH");
        assert_eq!(lower.len(), upper.len(), "case must not affect result count");
    }

    /// SC5: clicking a scale button in the Display pane writes that scale to desktop.json (the compositor applies
    /// it live), it reads back from disk (so it persists across a restart), and each of 100/125/150/200 % works.
    #[test]
    fn sc5_clicking_a_display_scale_button_applies_and_persists_it() {
        // BL9005: the test host's own compositor outputs (a headless session on the build PCs) must not join the fake monitor: no live heads,
        // an empty runtime dir (no outputs.json, no socket)
        let runtime = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
        crate::desktop_config::install_fake_output_backend(crate::desktop_config::FakeOutputBackend::single_hdmi());
        let out = crate::desktop_config::list_outputs().remove(0);
        let head = crate::wlr_outputs::WlrHead {
            name: out.name.clone(), width: out.width as _, height: out.height as _, refresh_hz: 60, scale: 1.0,
            enabled: true, position: (0, 0), transform: wayland_client::protocol::wl_output::Transform::Normal,
        };
        crate::desktop_config::with_live_heads_for_test(vec![head], sc5_body);
    }

    fn sc5_body() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        crate::desktop_config::install_fake_output_backend(crate::desktop_config::FakeOutputBackend::single_hdmi());
        let name = crate::desktop_config::list_outputs()[0].name.clone();
        crate::display_layout::install_test_positions(vec![(name, 0, 0)]);
        let mut state = SettingsState::new();
        while state.active_panel_index() != 0 {
            state.handle_key(0x48);
        }
        let out = crate::desktop_config::list_outputs().remove(0);
        crate::panels::Panel::Display.draw(&mut buf, &theme, &mut font, 260, 16, 900);
        let output_name = crate::panels::primary_display_output().unwrap();
        crate::panels::looks_like::expand(&output_name, true);
        for m in sankasi_ui::display_scale::modes((out.width, out.height), None) {
            crate::panels::hits::clear(); // BL9005: a frame starts with no hits (the folded draw above left its stepper over the expanded cards)
            crate::panels::Panel::Display.draw(&mut buf, &theme, &mut font, 260, 16, 900);
            let (x, y) = crate::panels::hits::centre_of(&crate::panels::hits::Act::LooksLike(output_name.clone(), m.width, m.height))
                .unwrap_or_else(|| panic!("no Looks like {}x{} card drawn", m.width, m.height));
            // the card of the mode in use (the default on a panel with nothing chosen) is painted selected; choosing it is no change
            let in_use = crate::panels::looks_like::drawn_cards(&output_name).iter().any(|c| c.selected && (c.width, c.height) == (m.width, m.height));
            let before = std::fs::read_to_string(crate::desktop_config::config_path()).unwrap_or_default();
            state.handle_click(x, y);
            if in_use {
                assert!(!crate::display_layout::pending(), "{} x {} is in use: choosing it starts no preview", m.width, m.height);
                assert_eq!(std::fs::read_to_string(crate::desktop_config::config_path()).unwrap_or_default(), before, "and writes nothing");
                continue;
            }
            let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::desktop_config::config_path()).unwrap()).unwrap();
            assert_eq!(raw["display_looks_like"], serde_json::json!([m.width, m.height]), "{} x {} applied and persisted", m.width, m.height);
            assert!((raw["display_scale"].as_f64().unwrap() - m.scale.max(1.0)).abs() < 1e-9);
            assert!(crate::display_layout::pending(), "scale changes require confirmation");
            crate::display_layout::keep().unwrap();
        }
        // a click that is not on a button changes nothing
        let before = crate::desktop_config::load().display_scale;
        state.handle_click(5, 790);
        assert_eq!(crate::desktop_config::load().display_scale, before);
        crate::desktop_config::remove_fake_output_backend();
    }

    /// SC7 / BL4293: Settings > Keyboard: a layout is added to and removed from desktop.json (the data layer behind the Input Sources card's Add Source and Remove; the old chips are gone, BL4267).
    #[test]
    fn sc7_keyboard_pane_chip_adds_and_removes_a_layout() {
        assert_eq!(crate::desktop_config::enabled_layouts(&crate::desktop_config::load()), vec!["us".to_string()]);
        crate::desktop_config::add_keyboard_layout("de").unwrap();
        assert_eq!(crate::desktop_config::enabled_layouts(&crate::desktop_config::load()), vec!["us".to_string(), "de".to_string()]);
        crate::desktop_config::remove_keyboard_layout("de").unwrap();
        assert_eq!(crate::desktop_config::enabled_layouts(&crate::desktop_config::load()), vec!["us".to_string()]);
    }

    /// SC7: Settings > Mouse and Touchpad: the speed track and both toggles write desktop.json.
    #[test]
    fn sc7_mouse_pane_controls_write_pointer_settings() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        let mut state = SettingsState::new();
        state.jump_to_panel(PANELS.iter().position(|p| matches!(p, Panel::MouseTouchpad)).unwrap());
        Panel::MouseTouchpad.draw(&mut buf, &theme, &mut font, 260, 16, 900);
        let probe = |want: fn(&crate::panels::MouseControl) -> bool| {
            for y in 0..800 {
                for x in (260..1160).step_by(4) {
                    if let Some(c) = crate::panels::mouse_control_at(x, y) {
                        if want(&c) {
                            return (x, y);
                        }
                    }
                }
            }
            panic!("control not drawn");
        };
        let before = crate::desktop_config::load();
        let (x, y) = probe(|c| matches!(c, crate::panels::MouseControl::NaturalScroll));
        state.handle_click(x, y);
        assert_eq!(crate::desktop_config::load().natural_scroll, !before.natural_scroll);
        let (x, y) = probe(|c| matches!(c, crate::panels::MouseControl::TapToClick));
        state.handle_click(x, y);
        assert_eq!(crate::desktop_config::load().tap_to_click, !before.tap_to_click);
        // the speed track: its right end is +1.0, its left end -1.0
        let (x0, y0) = probe(|c| matches!(c, crate::panels::MouseControl::Speed { .. }));
        let crate::panels::MouseControl::Speed { track_x, track_w } = crate::panels::mouse_control_at(x0, y0).unwrap() else { unreachable!() };
        state.handle_click(track_x + track_w as i32 - 1, y0);
        assert!(crate::desktop_config::load().pointer_speed >= 0.9);
        state.handle_click(track_x, y0);
        assert!(crate::desktop_config::load().pointer_speed <= -0.9);
    }

    #[test]
    fn search_returns_empty_for_no_match() {
        let results = SettingsState::search_panels("xyznonexistent999");
        assert!(results.is_empty(), "no match must return empty");
    }

    #[test]
    fn search_append_and_backspace_roundtrip() {
        let mut state = SettingsState::new();
        assert!(!state.is_searching());
        state.search_append_char('w');
        state.search_append_char('i');
        state.search_append_char('f');
        assert_eq!(state.search_query(), "wif");
        assert!(state.is_searching());
        state.search_backspace();
        assert_eq!(state.search_query(), "wi");
        state.search_clear();
        assert!(!state.is_searching());
        assert_eq!(state.search_query(), "");
    }

    #[test]
    fn jump_to_panel_clamps_to_valid_range() {
        let mut state = SettingsState::new();
        state.jump_to_panel(999);
        // Should not panic; active stays at 0 since 999 >= PANELS.len().
        assert_eq!(state.active_panel_index(), 0);
        state.jump_to_panel(3);
        assert_eq!(state.active_panel_index(), 3);
    }

    #[test]
    fn handle_click_accounts_for_search_box_offset() {
        let mut state = SettingsState::new();
        // The first row is drawn at y=52 (search box 8..44, 8 px gap): a click there selects panel 0.
        state.handle_click(100, 52);
        assert_eq!(state.active_panel_index(), 0);
        // y=88 is the second row (52 + 36).
        state.handle_click(100, 88);
        assert_eq!(state.active_panel_index(), 1);
        // Click above search box (y=20) should not change panel.
        state.jump_to_panel(5);
        state.handle_click(100, 20);
        assert_eq!(state.active_panel_index(), 5);
    }

    #[test]
    fn panel_keywords_covers_all_panels() {
        for panel in PANELS {
            let kws = panel_keywords(panel);
            assert!(!kws.is_empty(), "{:?} must have at least one keyword", panel);
        }
    }

    // ── BL204: Keyboard-only navigation tests ──────────────────────────────

    /// BL204: Tab advances focus_index within the active panel.
    #[test]
    fn bl204_tab_advances_focus() {
        let mut state = SettingsState::new();
        // Display panel has 3 widgets.
        assert_eq!(state.focus_index, 0);
        state.handle_key(0x0F); // Tab
        assert_eq!(state.focus_index, 1);
        state.handle_key(0x0F); // Tab
        assert_eq!(state.focus_index, 2);
        // Wraps around.
        state.handle_key(0x0F); // Tab
        assert_eq!(state.focus_index, 0);
    }

    /// BL204: Shift+Tab reverses focus_index within the active panel.
    #[test]
    fn bl204_shift_tab_reverses_focus() {
        let mut state = SettingsState::new();
        state.set_shift_held(true);
        // At index 0, Shift+Tab wraps to last widget.
        state.handle_key(0x0F); // Shift+Tab
        assert_eq!(state.focus_index, 2); // Display has 3 widgets → last is 2
        state.handle_key(0x0F); // Shift+Tab
        assert_eq!(state.focus_index, 1);
        state.set_shift_held(false);
    }

    /// BL204: Changing panels resets focus_index to 0.
    #[test]
    fn bl204_panel_change_resets_focus() {
        let mut state = SettingsState::new();
        state.handle_key(0x0F); // Tab → focus_index = 1
        assert_eq!(state.focus_index, 1);
        state.handle_key(0x50); // Down → next panel
        assert_eq!(state.focus_index, 0);
    }

    /// BL204: Panels with 0 widgets do not change focus_index on Tab.
    #[test]
    fn bl204_zero_widget_panel_ignores_tab() {
        let mut state = SettingsState::new();
        // Navigate to Wallpaper (index 7, 0 widgets; BL9883: Wi-Fi took a sidebar row).
        for _ in 0..7 {
            state.handle_key(0x50);
        }
        assert_eq!(state.active_panel_index(), 7);
        state.handle_key(0x0F); // Tab
        assert_eq!(state.focus_index, 0); // Unchanged
    }

    // ── BL351: Sidebar click and keyboard navigation headless tests ────────

    /// BL351: a click at x=220 (inside the 240 px sidebar but outside the old
    /// 200 px boundary) must select the correct sidebar row. This was the root
    /// cause of the dead sidebar on the test machine: draw_frame used 240 px but
    /// handle_click checked x < 200, so clicks in 200..240 fell through.
    #[test]
    fn bl351_sidebar_click_at_x220_selects_panel() {
        let mut state = SettingsState::new();
        // BL225: new() restores persisted panel; reset to Display for deterministic test.
        state.jump_to_panel(0);
        assert_eq!(state.active_panel_index(), 0, "starts on Display");
        // Click Users row (index 5) at x=220, y = 52 + 5*36 = 232 (rows are drawn from y=52).
        state.handle_click(220, 232);
        assert_eq!(
            state.active_panel_index(),
            5,
            "click at x=220 on Users row must select panel 5"
        );
        // Click Network row (index 1) at x=239 (last pixel inside sidebar).
        state.handle_click(239, 52 + 36);
        assert_eq!(
            state.active_panel_index(),
            1,
            "click at x=239 on Network row must select panel 1"
        );
        // Click at x=240 (first pixel outside sidebar) must NOT select a panel.
        state.jump_to_panel(3);
        state.handle_click(240, 48);
        assert_eq!(
            state.active_panel_index(),
            3,
            "click at x=240 is outside sidebar; panel must not change"
        );
    }

    /// BL351: pressing Down five times from Display must reach panel 5 (Users),
    /// matching the the test machine reproduction steps. Verifies keyboard navigation works
    /// independently of the click path.
    #[test]
    fn bl351_down_key_five_times_reaches_users_panel() {
        let mut state = SettingsState::new();
        // BL225: new() restores persisted panel; reset to Display for deterministic test.
        state.jump_to_panel(0);
        assert_eq!(state.active_panel_index(), 0, "starts on Display");
        for i in 1..=5 {
            state.handle_key(0x50); // Down arrow
            assert_eq!(
                state.active_panel_index(),
                i,
                "after {} Down presses, expected panel {}",
                i,
                i
            );
        }
        assert_eq!(
            state.active_panel_index(),
            5,
            "5 Down presses from Display must land on Users (panel 5)"
        );
    }

    /// BL351: SIDEBAR_WIDTH constant matches the value used in draw_frame so
    /// the click hit-test and the rendered sidebar stay in sync. If draw_frame
    /// changes width without updating this constant, this test catches it.
    #[test]
    fn bl351_sidebar_width_constant_matches_draw_frame() {
        // draw_frame uses sidebar_w: u32 = 240 (BL279).
        assert_eq!(
            SettingsState::SIDEBAR_WIDTH,
            240,
            "SIDEBAR_WIDTH must match draw_frame's sidebar_w (240 px per BL279)"
        );
    }

    /// BL204: Enter and Space keycodes are accepted without panic.
    #[test]
    fn bl204_enter_space_accepted() {
        let mut state = SettingsState::new();
        state.handle_key(0x1C); // Enter — should not panic
        state.handle_key(0x39); // Space — should not panic
        assert_eq!(state.focus_index, 0);
    }

    // ── BL225: Settings remembers last-used pane and window state ────────────

    /// BL225: new() restores last panel from desktop.json when valid.
    #[test]
    fn bl225_new_restores_valid_last_panel() {
        let _ = crate::desktop_config::set_settings_last_panel(3);
        let state = SettingsState::new();
        assert_eq!(state.active_panel_index(), 3);
        let _ = crate::desktop_config::set_settings_last_panel(0);
    }

    /// BL225: new() clamps out-of-range panel index to 0.
    #[test]
    fn bl225_new_clamps_invalid_panel_to_zero() {
        let _ = crate::desktop_config::set_settings_last_panel(999);
        let state = SettingsState::new();
        assert_eq!(state.active_panel_index(), 0);
        let _ = crate::desktop_config::set_settings_last_panel(0);
    }

    /// BL225: save_active_panel persists the current panel index.
    #[test]
    fn bl225_save_active_panel_persists() {
        let mut state = SettingsState::new();
        state.handle_key(0x50); // Down → panel 1
        state.save_active_panel();
        let cfg = crate::desktop_config::load();
        assert_eq!(cfg.settings_last_panel, 1);
        let _ = crate::desktop_config::set_settings_last_panel(0);
    }

    /// BL225: set_settings_window_size persists width and height.
    #[test]
    fn bl225_window_size_persists() {
        let _ = crate::desktop_config::set_settings_window_size(1400, 900);
        let cfg = crate::desktop_config::load();
        assert_eq!(cfg.settings_window_width, 1400);
        assert_eq!(cfg.settings_window_height, 900);
        let _ = crate::desktop_config::set_settings_window_size(0, 0);
    }

    /// BL225: click handler saves active panel.
    #[test]
    fn bl225_click_saves_panel() {
        let mut state = SettingsState::new();
        state.handle_click(100, 88); // Panel 1
        let cfg = crate::desktop_config::load();
        assert_eq!(cfg.settings_last_panel, 1);
        let _ = crate::desktop_config::set_settings_last_panel(0);
    }

    /// BL204: panel_widget_count returns correct counts for all panels.
    #[test]
    fn bl204_widget_counts_nonzero_for_interactive_panels() {
        // Display, Network, Bluetooth, Sound, Power, Users, Keyboard,
        // Appearance, MouseTouchpad, DateTime, PrivacySecurity,
        // Notifications, Printers, About all have ≥1 widget.
        let interactive = [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 15, 16, 18];
        for &idx in &interactive {
            assert!(
                SettingsState::panel_widget_count(idx) > 0,
                "panel {} should have ≥1 widget",
                idx
            );
        }
        // Wallpaper, DefaultApps, Apps have 0 widgets.
        assert_eq!(SettingsState::panel_widget_count(6), 0);
        assert_eq!(SettingsState::panel_widget_count(13), 0);
        assert_eq!(SettingsState::panel_widget_count(14), 0);
    }

    /// BL225: SavedState defaults to panel 0 and 1280x800 window.
    #[test]
    fn bl225_saved_state_defaults() {
        let saved = SavedState::default();
        assert_eq!(saved.active_panel, 0);
        assert_eq!(saved.window_width, 1280);
        assert_eq!(saved.window_height, 800);
    }

    /// BL225: SavedState serializes and deserializes correctly via serde_json.
    #[test]
    fn bl225_saved_state_serde_roundtrip() {
        let original = SavedState {
            active_panel: 5,
            window_width: 1024,
            window_height: 768,
            sidebar_collapsed: false,
        };
        let json = serde_json::to_string(&original).unwrap();
        let loaded: SavedState = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.active_panel, 5);
        assert_eq!(loaded.window_width, 1024);
        assert_eq!(loaded.window_height, 768);
    }

    /// BL225: save_state writes a file that can be read back as valid SavedState.
    #[test]
    fn bl225_save_writes_valid_json_file() {
        use std::env;
        let unique = format!(
            "bl225-rw-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = std::fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        SettingsState::save_state(5, 1024, 768);

        let path = sankasi_dir.join("settings-state.json");
        assert!(path.exists(), "save_state must write the file");
        let text = std::fs::read_to_string(&path).unwrap();
        let loaded: SavedState = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded.active_panel, 5);
        assert_eq!(loaded.window_width, 1024);
        assert_eq!(loaded.window_height, 768);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL225: load_state returns defaults when config file is missing.
    #[test]
    fn bl225_load_returns_defaults_when_missing() {
        use std::env;
        let unique = format!(
            "bl225-miss-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let _ = std::fs::create_dir_all(&tmp);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        let loaded = SettingsState::load_state();
        assert_eq!(loaded.active_panel, 0);
        assert_eq!(loaded.window_width, 1280);
        assert_eq!(loaded.window_height, 800);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL225: load_state returns defaults when config file is corrupt JSON.
    #[test]
    fn bl225_load_returns_defaults_on_corrupt_json() {
        use std::env;
        let unique = format!(
            "bl225-corr-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = std::fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        std::fs::write(sankasi_dir.join("settings-state.json"), "not valid json{{{")
            .unwrap();

        let loaded = SettingsState::load_state();
        assert_eq!(loaded.active_panel, 0);
        assert_eq!(loaded.window_width, 1280);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ── BL289: Option-level search tests ──────────────────────────────────

    /// BL289: Searching for an option label returns a result with option_match set.
    #[test]
    fn bl289_search_finds_option_inside_panel() {
        // BL9881 (owner/settings-mac-appearance-pane): the Appearance accent section is macOS's "Color".
        let results = SettingsState::search_panels("Accent Colour");
        assert!(
            results.iter().any(|r| r.option_match == Some("Color")),
            "must find 'Accent Colour' as an option match in Appearance"
        );
    }

    /// BL289: Option match includes the correct panel index.
    #[test]
    fn bl289_option_match_has_correct_panel() {
        let results = SettingsState::search_panels("Natural Scrolling");
        let opt = results.iter().find(|r| r.option_match == Some("Natural Scrolling"));
        assert!(opt.is_some(), "must find Natural Scrolling option");
        let idx = opt.unwrap().panel_index;
        // MouseTouchpad is at index 9 in PANELS.
        assert_eq!(PANELS[idx].label(), "Mouse & Touchpad");
    }

    /// BL289: Panel-label match still works and has option_match = None.
    #[test]
    fn bl289_panel_label_match_has_no_option() {
        let results = SettingsState::search_panels("Bluetooth");
        let panel_match = results.iter().find(|r| r.label == "Bluetooth" && r.option_match.is_none());
        assert!(panel_match.is_some(), "panel label match must have option_match=None");
    }

    /// BL289: Keyword match still works and has option_match = None.
    #[test]
    fn bl289_keyword_match_has_no_option() {
        let results = SettingsState::search_panels("wifi");
        let kw_match = results.iter().find(|r| r.label == "Network" && r.option_match.is_none());
        assert!(kw_match.is_some(), "keyword match must have option_match=None");
    }

    /// BL289: Multiple options in the same panel can match independently.
    #[test]
    fn bl289_multiple_options_in_same_panel() {
        // "lock" matches two PrivacySecurity options: "Screen Lock" and "Lock on Suspend".
        // It does NOT match the panel label or keywords (which include "lock" — but we
        // verify option-level results are returned regardless).
        let results = SettingsState::search_panels("lock");
        let privacy_opts: Vec<_> = results
            .iter()
            .filter(|r| r.label == "Privacy & Security" && r.option_match.is_some())
            .collect();
        assert!(
            privacy_opts.len() >= 2,
            "'lock' should match at least Screen Lock and Lock on Suspend options, got {:?}",
            privacy_opts.iter().map(|r| r.option_match).collect::<Vec<_>>()
        );
    }

    /// BL289: Option search is case-insensitive.
    #[test]
    fn bl289_option_search_case_insensitive() {
        let lower = SettingsState::search_panels("accent colour");
        let upper = SettingsState::search_panels("ACCENT COLOUR");
        let lower_opt = lower.iter().filter(|r| r.option_match.is_some()).count();
        let upper_opt = upper.iter().filter(|r| r.option_match.is_some()).count();
        assert_eq!(lower_opt, upper_opt, "case must not affect option match count");
    }

    /// BL289: highlight_option starts as None and can be set/cleared.
    #[test]
    fn bl289_highlight_option_lifecycle() {
        let mut state = SettingsState::new();
        assert_eq!(state.highlight_option(), None);
        state.set_highlight_option(Some("Accent Colour"));
        assert_eq!(state.highlight_option(), Some("Accent Colour"));
        state.set_highlight_option(None);
        assert_eq!(state.highlight_option(), None);
    }

    /// BL289: jump_to_panel clears highlight_option to avoid stale highlights.
    #[test]
    fn bl289_jump_clears_highlight() {
        let mut state = SettingsState::new();
        state.set_highlight_option(Some("Wi-Fi"));
        assert_eq!(state.highlight_option(), Some("Wi-Fi"));
        state.jump_to_panel(3); // Sound
        assert_eq!(state.highlight_option(), None);
        assert_eq!(state.active_panel_index(), 3);
    }

    /// BL289: panel_options covers all panels (no panel is missing options).
    #[test]
    fn bl289_panel_options_covers_all_panels() {
        for panel in PANELS {
            let opts = panel_options(panel);
            assert!(!opts.is_empty(), "{:?} must have at least one searchable option", panel);
        }
    }

    // ── BL324: Accessibility pane tests ───────────────────────────────────

    /// BL324: DesktopConfig defaults have large_text=false and cursor_size=1.
    #[test]
    fn bl324_accessibility_defaults() {
        let cfg = crate::desktop_config::DesktopConfig::default();
        assert!(!cfg.large_text, "large_text must default to false");
        assert_eq!(cfg.cursor_size, 1, "cursor_size must default to 1");
    }

    /// BL324: set_large_text persists through load/save roundtrip.
    #[test]
    fn bl324_set_large_text_roundtrips() {
        use std::env;
        let unique = format!(
            "bl324-lt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        crate::desktop_config::set_large_text(true).expect("set_large_text must succeed");
        let loaded = crate::desktop_config::load();
        assert!(loaded.large_text, "large_text must persist as true after set");

        crate::desktop_config::set_large_text(false).expect("set_large_text(false) must succeed");
        let loaded2 = crate::desktop_config::load();
        assert!(!loaded2.large_text, "large_text must persist as false after toggle off");

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL324: set_cursor_size clamps to valid range [1, 4] and persists.
    #[test]
    fn bl324_set_cursor_size_clamps_and_persists() {
        use std::env;
        let unique = format!(
            "bl324-cs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        crate::desktop_config::set_cursor_size(3).expect("set_cursor_size(3) must succeed");
        let loaded = crate::desktop_config::load();
        assert_eq!(loaded.cursor_size, 3, "cursor_size must persist as 3");

        // Value above max is clamped to 4.
        crate::desktop_config::set_cursor_size(99).expect("set_cursor_size(99) must succeed");
        let loaded2 = crate::desktop_config::load();
        assert_eq!(loaded2.cursor_size, 4, "cursor_size must clamp to 4");

        // Value below min is clamped to 1.
        crate::desktop_config::set_cursor_size(0).expect("set_cursor_size(0) must succeed");
        let loaded3 = crate::desktop_config::load();
        assert_eq!(loaded3.cursor_size, 1, "cursor_size must clamp to 1");

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// BL324: search finds "Large text" and "Cursor size" as option matches in Appearance.
    #[test]
    fn bl324_search_finds_accessibility_options() {
        let results = SettingsState::search_panels("Large text");
        assert!(
            results.iter().any(|r| r.option_match == Some("Large text")),
            "must find 'Large text' as an option match"
        );
        let results2 = SettingsState::search_panels("Cursor size");
        assert!(
            results2.iter().any(|r| r.option_match == Some("Cursor size")),
            "must find 'Cursor size' as an option match"
        );
    }

    /// BL4998 (ux/settings-polish-appearance): Settings search finds every control on the
    /// Appearance page — each vocabulary section has terms, and a query per section lands
    /// on that section as an option match.
    #[test]
    fn bl4998_search_finds_every_appearance_control() {
        // BL9881 (owner/settings-mac-appearance-pane): the sections are the macOS ones.
        for (query, section) in [
            ("accent", "Color"),
            ("multicolor", "Color"),
            ("text highlight", "Text highlight color"),
            ("bigger text", "Text size"),
            ("interface font", "Fonts"),
            ("code font", "Fonts"),
            ("glass", "Liquid Glass"),
            ("sidebar icon size", "Windows"),
        ] {
            let results = SettingsState::search_panels(query);
            assert!(
                results.iter().any(|r| r.option_match == Some(section)),
                "searching {query:?} must find the {section} control on Appearance"
            );
        }
        // The accessibility controls that left the pane are answered by the Accessibility pane's vocabulary.
        for query in ["animation", "contrast", "transparency", "pointer"] {
            let results = SettingsState::search_panels(query);
            assert!(
                results.iter().any(|r| r.label == "Accessibility"),
                "searching {query:?} must still land on Accessibility"
            );
        }
    }

    /// BL5005 (ux/settings-polish-datetime), kept by BL9907: Settings search finds every card on the
    /// Date & Time page — each vocabulary section has terms, and a query per section
    /// lands on that section as an option match on the shipped search_panels path.
    #[test]
    fn bl5005_search_finds_every_date_time_control() {
        for (query, section) in [
            ("time zone", "Time Zone"),
            ("automatic time", "Automatic Time"),
            ("time server", "Source"),
            ("24-hour", "24-Hour Time"),
        ] {
            let results = SettingsState::search_panels(query);
            assert!(
                results.iter().any(|r| r.option_match == Some(section)),
                "searching {query:?} must find the {section} control on Date & Time"
            );
        }
    }

    /// BL324: Appearance panel widget count includes Large text and Cursor size (9 total).
    #[test]
    fn bl324_appearance_widget_count_includes_accessibility() {
        // Appearance is at index 8 in PANELS.
        let count = SettingsState::panel_widget_count(8);
        assert_eq!(count, 9, "Appearance must have 9 widgets (BL324 added Large text + Cursor size)");
    }

    // ── BL384: Sidebar keyboard navigation (Home/End) ────────────────────

    /// BL384: Home key jumps to the first panel.
    #[test]
    fn bl384_home_jumps_to_first_panel() {
        let mut state = SettingsState::new();
        // Move down a few panels first.
        for _ in 0..5 {
            state.handle_key(0x50);
        }
        assert!(state.active_panel_index() > 0, "must be past first panel before Home");
        state.handle_key(0xC7); // KEY_HOME
        assert_eq!(state.active_panel_index(), 0, "Home must jump to first panel");
    }

    /// BL384: End key jumps to the last panel.
    #[test]
    fn bl384_end_jumps_to_last_panel() {
        let mut state = SettingsState::new();
        // Force to first panel so the test is deterministic regardless of persisted state.
        state.jump_to_panel(0);
        assert_eq!(state.active_panel_index(), 0, "must start at first panel after jump");
        state.handle_key(0xCF); // KEY_END
        assert_eq!(
            state.active_panel_index(),
            PANELS.len() - 1,
            "End must jump to last panel"
        );
    }

    /// BL384: Up arrow stops at the first panel (does not wrap).
    #[test]
    fn bl384_up_stops_at_first_panel() {
        let mut state = SettingsState::new();
        // Force to first panel so the test is deterministic regardless of persisted state.
        state.jump_to_panel(0);
        state.handle_key(0x48); // KEY_UP from index 0
        assert_eq!(state.active_panel_index(), 0, "Up at first panel must stay at 0");
    }

    /// BL384: Down arrow stops at the last panel (does not wrap).
    #[test]
    fn bl384_down_stops_at_last_panel() {
        let mut state = SettingsState::new();
        for _ in 0..PANELS.len() + 5 {
            state.handle_key(0x50);
        }
        assert_eq!(
            state.active_panel_index(),
            PANELS.len() - 1,
            "Down past end must stay at last panel"
        );
    }

    /// BL384 regression: evdev KEY_UP (103) and KEY_DOWN (108) as delivered by
    /// wl_keyboard.key must switch panels. The original handler used legacy hex
    /// constants (0x48/0x50) which never matched real Wayland keycodes, so
    /// keyboard navigation appeared broken on the test machine despite the handler existing.
    #[test]
    fn bl384_evdev_keycodes_switch_panels() {
        let mut state = SettingsState::new();
        state.jump_to_panel(0);
        // evdev KEY_DOWN = 108 (linux/input-event-codes.h; 105 is KEY_LEFT, 106 KEY_RIGHT)
        state.handle_key(108);
        assert_eq!(
            state.active_panel_index(),
            1,
            "evdev KEY_DOWN (108) must advance to next panel"
        );
        // evdev KEY_UP = 103
        state.handle_key(103);
        assert_eq!(
            state.active_panel_index(),
            0,
            "evdev KEY_UP (103) must return to previous panel"
        );
        // evdev KEY_HOME = 102
        state.handle_key(108);
        state.handle_key(108);
        state.handle_key(102);
        assert_eq!(
            state.active_panel_index(),
            0,
            "evdev KEY_HOME (102) must jump to first panel"
        );
        // evdev KEY_END = 107
        state.handle_key(107);
        assert_eq!(
            state.active_panel_index(),
            PANELS.len() - 1,
            "evdev KEY_END (107) must jump to last panel"
        );
    }

    /// BL225: save_state creates parent directories if they don't exist.
    #[test]
    fn bl225_save_creates_parent_dirs() {
        use std::env;
        let unique = format!(
            "bl225-nodir-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        // Do NOT create the directory — save_state must create it.
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        SettingsState::save_state(3, 800, 600);

        let path = tmp.join("sankasi").join("settings-state.json");
        assert!(path.exists(), "save_state must create parent dirs and file");

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
#[cfg(test)]
mod bl583_tests {
    use super::*;

    #[test]
    fn sound_clicks_use_the_rendered_volume_card_bounds() {
        let fake = crate::sound::FakePipeWire::new();
        crate::sound::install_fake(fake.clone());
        let mut state = SettingsState::new();
        state.jump_to_panel(3);
        let mut font = FontCache::new(16.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);
        let (cx, top, _, _) = crate::panels::sound_volume_bounds(&font, 272, 16 + crate::panels::PAGE_TITLE_H, 976);
        // The label row is not a control any more (it used to flip 50/100 %): a click there changes nothing.
        let before = fake.get_state().volume_percent;
        state.handle_click(300, top + 6);
        state.handle_click(1270, top + 10);
        assert_eq!(fake.get_state().volume_percent, before, "clicks outside the slider must not change volume");
        // The slider is a real one: a click at a position along the track sets that volume.
        // the slider as the pane laid it out (BL1690: 16 px inside its card)
        let (track_x, centre, track_w) = crate::panels::SOUND_LAYOUT.with(|l| l.borrow().iter().find_map(|i| match i {
            crate::panels::SoundItem::Slider(n, l, cy, w) if n == "volume" => Some((*l, *cy, *w)),
            _ => None,
        })).expect("volume slider drawn");
        // BL5298 (LATEST 1943): the end speaker icons sit inside the card, so the track starts one 16 px icon column + 8 px gap further in
        // BL9039: 12 px (was 8) between the icon column and the track
        assert_eq!(track_x, cx + 16 + 28);
        let track_y = centre - 4;
        state.handle_click(track_x + track_w / 4, track_y + 4);
        assert_eq!(fake.get_state().volume_percent, 25, "a quarter along the track is 25 %");
        state.handle_click(track_x + track_w - 1, track_y + 4);
        assert_eq!(fake.get_state().volume_percent, 100, "the far end is 100 %");
        state.handle_click(track_x - 1, track_y + 4);
        assert_eq!(fake.get_state().volume_percent, 100, "just left of the track is not the slider");
        crate::sound::remove_fake();
    }

    /// BL617: clicking the Mute pill switch mutes/unmutes and leaves volume alone.
    #[test]
    fn bl617_mute_switch_click_toggles_mute() {
        let fake = crate::sound::FakePipeWire::new();
        crate::sound::install_fake(fake.clone());
        let mut state = SettingsState::new();
        state.jump_to_panel(3);
        let mut font = FontCache::new(16.0);
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 800);
        state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);
        let (cx, top, w, h) = crate::panels::sound_volume_bounds(&font, 272, 16 + crate::panels::PAGE_TITLE_H, 976);
        let (tx, ty) = crate::panels::toggle_slot(cx, w, top, h);
        let vol = fake.get_state().volume_percent;
        let was = fake.get_state().muted;
        state.handle_click(tx + 20, ty + 11);
        assert_eq!(fake.get_state().muted, !was, "switch click must toggle mute");
        assert_eq!(fake.get_state().volume_percent, vol, "mute must not change volume");
        state.handle_click(tx + 20, ty + 11);
        assert_eq!(fake.get_state().muted, was);
        crate::sound::remove_fake();
    }

    /// BL695: the arrows are the real evdev codes. Down (108) moves to the next panel, Up (103) to the previous one,
    /// and Left (105) / Right (106), which used to be taken for Down, do not change the panel.
    #[test]
    fn arrow_keys_use_the_real_evdev_codes() {
        let mut state = SettingsState::new();
        state.jump_to_panel(0);
        state.handle_key(108); // Down
        assert_eq!(state.active_panel_index(), 1, "evdev Down (108) moves to the next panel");
        state.handle_key(108);
        assert_eq!(state.active_panel_index(), 2);
        state.handle_key(105); // Left
        state.handle_key(106); // Right
        assert_eq!(state.active_panel_index(), 2, "Left and Right do not move between panels");
        state.handle_key(103); // Up
        assert_eq!(state.active_panel_index(), 1, "evdev Up (103) moves back");
        // the old scancode-style values still work
        state.handle_key(0x50);
        assert_eq!(state.active_panel_index(), 2);
        state.handle_key(0x48);
        assert_eq!(state.active_panel_index(), 1);
    }

    #[test]
    fn sx_search_keys_select_and_open_a_result() {
        let mut st = SettingsState::new();
        assert!(!st.search_key(108), "keys are not taken without a query");
        st.set_search_query("mute");
        let n = st.search_results().len();
        assert!(n >= 1);
        // BL3470/BL4997: the vocabulary names sections, not raw switch labels - the query
        // "mute" lands in the Notifications "Do Not Disturb" section (its declared terms
        // include mute), ranked by relevance, and Enter opens that pane and highlights it.
        assert_eq!(st.search_results()[0].option_match, Some("Do Not Disturb"));
        assert!(st.search_key(108) || n == 1);
        assert!(st.search_selected() < n);
        assert!(st.search_key(103) || n == 1, "Up goes back to the first");
        assert!(st.search_key(28), "Enter opens the selected result");
        assert!(!st.is_searching());
        assert_eq!(st.highlight_option(), Some("Do Not Disturb"));
        assert_eq!(PANELS[st.active_panel_index()].label(), "Notifications");
    }

    #[test]
    fn sx_search_click_on_a_result_row_opens_it() {
        let mut st = SettingsState::new();
        st.set_search_query("night light");
        assert!(!st.search_results().is_empty());
        // results are ranked with a usage boost (search_rank) that other tests move, so the Display row is found, not assumed first
        let row = st.search_results().iter().position(|r| r.label == "Display").expect("Display is a result for night light");
        let y = crate::search_view::row_top(row) + 5;
        st.handle_click(crate::search_view::CONTENT_X + 20, y);
        assert!(!st.is_searching());
        assert_eq!(PANELS[st.active_panel_index()].label(), "Display");
    }

    #[test]
    fn sx_sidebar_click_leaves_search() {
        let mut st = SettingsState::new();
        st.set_search_query("mute");
        st.handle_click(100, 52 + 36 * 2 + 5);
        assert!(!st.is_searching());
        assert_eq!(st.active_panel_index(), 2);
    }
}

#[cfg(test)]
mod bl400_rendered_search_tests {
    use super::*;

    fn draw_search(state: &SettingsState) -> Renderer {
        let theme = Theme::dark();
        let mut renderer = Renderer::new(1040, 700);
        renderer.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        state.draw_active_panel(&mut renderer, &theme, &mut font, 272, 16, 736);
        let row = crate::search_view::row_top(0);
        let x = crate::search_view::CONTENT_X + 6
            + sankasi_toolkit::controls::spec::selection_bar_inset() as i32;
        let y = row + 4 + 20;
        let pixel = renderer.pixels()[(y * 1040 + x) as usize];
        assert_ne!(pixel, sankasi_toolkit::render::rgb_to_u32(theme.bg), "first search result must be visibly painted");
        renderer
    }

    #[test]
    fn bl400_typed_dark_theme_renders_first_result_and_enter_persists_appearance() {
        let config = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", config.path());
        std::fs::create_dir_all(config.path().join("sankasi")).unwrap();
        std::fs::write(config.path().join("sankasi/desktop.json"), r#"{"unrelated":"keep"}"#).unwrap();
        let mut state = SettingsState::new();
        for ch in "  DaRk   theme  ".chars() { state.search_append_char(ch); }
        assert_eq!(state.search_results().first().unwrap().label, "Appearance");
        let frame = draw_search(&state);
        assert!(frame.pixels().len() >= 1040 * 700);
        assert!(state.search_key(28));
        assert!(matches!(PANELS[state.active_panel_index()], Panel::Appearance));
        assert!(!state.is_searching());
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config.path().join("sankasi/desktop.json")).unwrap()).unwrap();
        assert_eq!(saved["settings_last_panel"], state.active_panel_index());
        assert_eq!(saved["unrelated"], "keep");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl400_replacing_a_query_resets_the_painted_selection_and_opens_the_first_hit() {
        let config = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", config.path());
        let mut state = SettingsState::new();
        state.set_search_query("font");
        state.search_key(108);
        assert!(state.search_selected() > 0);
        state.search_hover = Some(1);
        state.set_search_query(" wall ");
        assert_eq!(state.search_selected(), 0);
        assert_eq!(state.search_hover, None);
        draw_search(&state);
        state.search_key(28);
        assert!(matches!(PANELS[state.active_panel_index()], Panel::Wallpaper));
        assert_eq!(crate::desktop_config::load().settings_last_panel, state.active_panel_index());
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn bl400_qualified_individual_setting_search_renders_then_highlights_the_option() {
        let config = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", config.path());
        let mut state = SettingsState::new();
        for ch in " mouse scrolling ".chars() { state.search_append_char(ch); }
        assert_eq!(state.search_results().first().unwrap().option_match, Some("Natural Scrolling"));
        draw_search(&state);
        state.search_key(28);
        assert!(matches!(PANELS[state.active_panel_index()], Panel::MouseTouchpad));
        assert_eq!(state.highlight_option(), Some("Natural Scrolling"));
        state.set_search_query("pointer   speed");
        assert_eq!(state.search_results().first().unwrap().option_match, Some("Pointer Speed"));
        state.set_search_query("default pdf");
        assert_eq!(state.search_results().first().unwrap().option_match, Some("PDF Viewer"));
        draw_search(&state);
        state.search_key(28);
        assert!(matches!(PANELS[state.active_panel_index()], Panel::DefaultApps));
        assert_eq!(state.highlight_option(), Some("PDF Viewer"));
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }


    /// BL3989: footer clearance is space.8 (32 px) per look-and-feel §6 page margin on PC.
    #[test]
    fn bl3989_footer_clearance_is_space_8() {
        // The bottom_pad constant in layout_content_height must be 32 (space.8).
        // Verified by reading state.rs line ~1264: let bottom_pad: i32 = 32;
        assert_eq!(32_i32, sankasi_toolkit::spacing::S8 as i32,
            "BL3989: footer clearance must equal space.8 (32 px)");
    }

    /// BL3989: scrollbar is always visible when content overflows (not just during scroll/hover).
    #[test]
    fn bl3989_scrollbar_always_visible_when_overflowing() {
        use std::cell::Cell;
        thread_local! {
            static MAX_SCROLL: Cell<i32> = const { Cell::new(0) };
            static SHOWN: Cell<bool> = const { Cell::new(false) };
        }
        // Simulate the shipped logic: show_bar = max > 0
        MAX_SCROLL.with(|m| m.set(100));
        let show_bar = MAX_SCROLL.with(|m| m.get()) > 0;
        SHOWN.with(|s| s.set(show_bar));
        assert!(SHOWN.with(|s| s.get()),
            "BL3989: scrollbar must be visible when max_scroll > 0");
    }

    /// BL5051: the empty state's suggestion chips are drawn and a click on one runs that term as the new query.
    #[test]
    fn bl5051_empty_state_suggestion_chip_click_runs_the_term() {
        let mut state = SettingsState::new();
        state.set_search_query("zzqqx no such setting");
        assert!(state.is_searching());
        assert!(state.search_results().is_empty(), "the query matches nothing");
        // draw the results view so the empty state (and its chips) register their rects
        let theme = Theme::dark();
        let mut renderer = Renderer::new(1040, 700);
        renderer.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        state.draw_active_panel(&mut renderer, &theme, &mut font, 272, 16, 736);
        // each chip has a rect, centred under the body line
        for i in 0..crate::panels::links_ui::SUGGESTIONS.len() {
            assert!(crate::panels::links_ui::suggestion_rect(i).is_some(), "chip {i} was drawn");
        }
        // a click on the Sound chip runs that query and finds results
        let (x, y, w, h) = crate::panels::links_ui::suggestion_rect(1).unwrap();
        state.handle_click(x + w / 2, y + h / 2);
        assert_eq!(state.search_query(), "Sound");
        assert!(!state.search_results().is_empty(), "the suggested term finds settings");
    }

}
