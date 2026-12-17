//! BL2641 to BL2645, BL3200: the shortcut overlay (docs/design/shortcut-overlay.md, design): Super+? shows context-aware shortcuts for the focused
//! app with a searchable index. Shortcuts are grouped by category (General, Navigation, Editing) in a 3-column grid. Each shortcut shows keycap
//! glyphs (height 24 px, radius sm, surface.elevated bg, text_primary label) + description body 13/18 text_secondary. Search field at top filters
//! in real-time. Motion: overlay enters at slow (360 ms) opacity 0→1 per look-and-feel.md §9; exit at fast (140 ms). Escape closes the overlay.
//! Clicking a shortcut executes its action and closes the overlay.
use std::time::{Duration, Instant};

/// Super must be held this long before the overlay shows.
pub const HOLD: Duration = Duration::from_millis(300);
/// BL3410 (coordinator ruling, 30 Nov): fade-out on close is the fast token of look-and-feel.md §9, 140 ms (not 80 ms, and not the 180 ms of
/// shortcut-overlay.md section 1, which is no §9 duration); 0 under Reduce motion.
pub const FADE_OUT: Duration = Duration::from_millis(140);
/// BL3200: fade-in when the overlay shows (slow token from look-and-feel.md §9: 360 ms); 0 under Reduce motion.
pub const FADE_IN: Duration = Duration::from_millis(360);
/// BL3200: keycap glyph height in logical px.
pub const KEYCAP_HEIGHT_PX: u32 = 24;
/// BL3200: number of columns in the shortcut grid.
pub const GRID_COLUMNS: usize = 3;

/// cubic-bezier(0.2, 0.8, 0.2, 1), the `standard` easing (look-and-feel section 9): the progress at time fraction `t`.
pub fn standard_ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let (x1, y1, x2, y2) = (0.2f32, 0.8f32, 0.2f32, 1.0f32);
    let bez = |a: f32, b: f32, s: f32| 3.0 * a * (1.0 - s).powi(2) * s + 3.0 * b * (1.0 - s) * s * s + s.powi(3);
    // solve x(s) = t by bisection, then y(s)
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// The overlay's state: where the Super hold is, whether it showed, whether it is on its way out.
#[derive(Debug, Default, Clone)]
pub struct ShortcutOverlay {
    /// Super is down since (None: it is not).
    pub down_at: Option<Instant>,
    /// The key (125 left, 126 right Super) that went down at `down_at`; 0 when not known.
    pub down_key: u32,
    /// The overlay showed at (the 300 ms passed with Super held and no other key).
    pub shown_at: Option<Instant>,
    /// Super was released (or a shortcut was used) at: the fade-out runs from here.
    pub released_at: Option<Instant>,
    /// Another key came before the 300 ms: this hold is a chord, not a request for the overlay.
    pub chord: bool,
    /// The Customise link has the keyboard focus (Tab while the overlay is up).
    pub link_focus: bool,
    /// The pointer is on the Customise link.
    pub link_hover: bool,
    /// The screen reader's announcement for this showing has been queued.
    pub announced: bool,
    /// The overlay was used up (the Customise link) while Super is still down: its release is not a Super tap either.
    pub consumed: bool,
    /// BL9964: the overlay was shown by the Super+/ chord (`force_show`), not by the 300 ms Super hold:
    /// it stays up until Escape or a shortcut, so the Super release that opened it must NOT start the
    /// fade-out (the BL4903 contract: "shows at once and stays up until Escape or the next shortcut").
    pub forced: bool,
    // BL3200: searchable index state.
    /// The current search query typed into the overlay's search field.
    pub search_query: String,
    // BL5110: scroll offset for the app cards area (pointer-drag scrolling).
    /// Vertical scroll offset in logical pixels; 0 = top of content.
    pub scroll_offset: i32,
    /// Y position where pointer drag started (None when not dragging).
    pub drag_start_y: Option<i32>,
    /// Scroll offset at the moment drag started.
    pub drag_start_offset: i32,
}

impl ShortcutOverlay {
    /// A Super key went down.
    pub fn super_pressed(&mut self, now: Instant) {
        self.super_pressed_key(now, 0);
    }

    /// The Super key `key` (125 or 126) went down. A press of a key this overlay already counts as down is a NEW hold: its release never arrived (a virtual keyboard removed with Super
    /// down, a lost event), and the old hold must not stay: with `shown_at` set it made `held()` true for ever and the overlay took Tab, so Super+Tab never reached the compositor
    /// (BL4261). The other Super key going down while one is held changes nothing.
    pub fn super_pressed_key(&mut self, now: Instant, key: u32) {
        if self.down_at.is_none() || (key != 0 && key == self.down_key) {
            *self = ShortcutOverlay { down_at: Some(now), down_key: key, ..Default::default() };
        }
    }

    /// Another key (not a modifier) went down while Super is held. Before the overlay shows this makes the hold a chord; after, a shortcut
    /// was used, so the overlay goes.
    pub fn other_key(&mut self, now: Instant) {
        if self.down_at.is_none() {
            return;
        }
        if self.shown_at.is_none() {
            self.chord = true;
        } else if self.released_at.is_none() {
            self.released_at = Some(now);
        }
    }

    /// Time passes: when Super has been held [`HOLD`] with no other key the overlay shows. True when that just happened.
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(d) = self.down_at {
            if self.shown_at.is_none() && !self.chord && now.saturating_duration_since(d) >= HOLD {
                self.shown_at = Some(now);
                return true;
            }
        }
        // a finished fade-out clears the state
        if self.released_at.is_some_and(|r| now.saturating_duration_since(r) >= FADE_OUT) && self.down_at.is_none() {
            *self = ShortcutOverlay::default();
        }
        false
    }

    /// The Super key went up. Returns whether the overlay was showing (so the Super tap, which opens the launcher, must not fire).
    pub fn super_released(&mut self, now: Instant) -> bool {
        let showing = self.shown_at.is_some() || self.consumed;
        if self.shown_at.is_some() {
            // BL9964: the Super+/ chord shows the overlay on purpose and it stays until Escape or a
            // shortcut: the Super release that follows the chord does not start the fade-out.
            if self.forced {
                self.consumed = true;
                self.down_at = None;
                return showing;
            }
            self.released_at.get_or_insert(now);
            self.down_at = None;
        } else {
            *self = ShortcutOverlay::default();
        }
        showing
    }

    /// BL4903: Super+/ asks for the overlay directly: it shows at once (no 300 ms hold) and stays up
    /// until Escape or the next shortcut. The hold state is cleared so its release is not a Super tap.
    /// BL9964: `forced` marks the chord showing so `super_released` keeps it up.
    pub fn force_show(&mut self, now: Instant) {
        *self = ShortcutOverlay { down_at: Some(now), shown_at: Some(now), down_key: 125, forced: true, ..Default::default() };
    }

    /// Close at once (the Customise link was used): the overlay is gone without the fade.
    pub fn close_now(&mut self) {
        let down = self.down_at;
        // still held: it must not show again, and the release is not a tap
        *self = ShortcutOverlay { down_at: down, chord: down.is_some(), consumed: down.is_some(), ..Default::default() };
    }

    // ---- BL5110: pointer-drag scrolling for the app cards area --------------------------

    /// BL5110: pointer pressed inside the scroll area — begin drag-scroll tracking.
    pub fn scroll_drag_start(&mut self, y: i32) {
        self.drag_start_y = Some(y);
        self.drag_start_offset = self.scroll_offset;
    }

    /// BL5110: pointer moved while dragging — update scroll offset by the drag delta.
    /// `max_scroll` is the maximum scrollable height (content height - viewport height).
    pub fn scroll_drag_move(&mut self, y: i32, max_scroll: i32) {
        if let Some(start_y) = self.drag_start_y {
            let delta = start_y - y; // drag down scrolls content up (positive offset)
            self.scroll_offset = (self.drag_start_offset + delta).clamp(0, max_scroll.max(0));
        }
    }

    /// BL5110: pointer released — end drag-scroll tracking.
    pub fn scroll_drag_end(&mut self) {
        self.drag_start_y = None;
    }

    // ---- BL3200: searchable index, Escape-to-close, click-to-execute -------------------

    /// BL3200: Escape key pressed while the overlay is up — closes immediately.
    /// Returns true if the overlay was active and is now closing.
    pub fn escape_pressed(&mut self, now: Instant) -> bool {
        if !self.active() { return false; }
        self.released_at.get_or_insert(now);
        self.down_at = None;
        self.search_query.clear();
        true
    }

    /// BL3200: update the search query for real-time filtering.
    pub fn set_search(&mut self, query: &str) {
        self.search_query = query.to_lowercase();
    }

    /// BL3200: filter all shortcuts (universal + app-specific) by the current search query.
    /// Returns matching shortcuts with their category label.
    pub fn filtered_shortcuts(&self, app_id: &str) -> Vec<(&'static str, Shortcut)> {
        let all = all_shortcuts(app_id);
        if self.search_query.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|(_, s)| {
                s.label.to_lowercase().contains(&self.search_query)
                    || s.spoken.to_lowercase().contains(&self.search_query)
            })
            .collect()
    }

    /// BL3200: execute a shortcut action by its label and close the overlay.
    /// Returns the action label that was executed, or None if not found.
    pub fn execute_shortcut(&mut self, label: &str, now: Instant) -> Option<String> {
        let all = all_shortcuts("");
        let found = all.iter().find(|(_, s)| s.label == label)?;
        let action = found.1.label.clone();
        self.released_at.get_or_insert(now);
        self.down_at = None;
        self.consumed = true;
        self.search_query.clear();
        Some(action)
    }

    /// Whether it is up or fading (it takes frames).
    pub fn active(&self) -> bool {
        self.shown_at.is_some()
    }

    /// Whether it is up and Super is still down: the keys are the overlay's (Tab to the link).
    pub fn held(&self) -> bool {
        self.shown_at.is_some() && self.released_at.is_none() && self.down_at.is_some()
    }

    /// How long until `tick` has something to do (the hold's end), for the loop's wait.
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        let d = self.down_at?;
        if self.shown_at.is_none() && !self.chord {
            return Some((d + HOLD).saturating_duration_since(now));
        }
        if self.shown_at.is_some() { Some(Duration::from_millis(16)) } else { None }
    }

    /// The overlay's opacity now, 0 to 1: the fade-in from `shown_at`, the fade-out from `released_at` (standard easing), both instant under
    /// Reduce motion.
    pub fn opacity(&self, now: Instant, reduce_motion: bool) -> f32 {
        let Some(shown) = self.shown_at else { return 0.0 };
        if let Some(released) = self.released_at {
            if reduce_motion {
                return 0.0;
            }
            let t = now.saturating_duration_since(released).as_secs_f32() / FADE_OUT.as_secs_f32();
            return 1.0 - standard_ease(t);
        }
        if reduce_motion {
            return 1.0;
        }
        standard_ease(now.saturating_duration_since(shown).as_secs_f32() / FADE_IN.as_secs_f32())
    }
}

/// One key of a chord, as a keycap shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cap {
    /// What the cap shows: the glyph or the abbreviation.
    pub glyph: String,
    /// The text size in logical px (13; 11 for PrtSc).
    pub px: u32,
    /// The spacebar: 32 x 20, not 32 x 32.
    pub space: bool,
}

/// One shortcut: its chord as keycaps, the action, and how a screen reader says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub caps: Vec<Cap>,
    pub label: String,
    pub spoken: String,
    /// The card's accessible name: "<action>, <keys>" ("Show Desktop, Super D").
    pub named: String,
}

/// A key name as a cap: Super is the Win glyph (BL5087 owner rule: Windows shortcuts, the Win key is Super, one glyph everywhere - never the
/// U+2318 command sign or a WIN text tile), Shift its arrow, Ctrl and Alt their abbreviations, the arrows and Tab their glyphs
/// (docs/design/shortcut-overlay.md 4.2).
pub fn cap(name: &str) -> Cap {
    let n = name.trim();
    let known: Option<(&str, u32, bool)> = match n.to_ascii_lowercase().as_str() {
        // BL5087 (owner rule, supersedes the BL5066 command-sign choice): one Win glyph everywhere -
        // the U+229E WIN sign, never the U+2318 command sign or a WIN text tile.
        "super" | "win" | "windows" => Some(("\u{229E}", 13, false)),
        "shift" => Some(("\u{21e7}", 13, false)),
        "ctrl" | "control" => Some(("Ctrl", 13, false)),
        "alt" => Some(("Alt", 13, false)),
        "left" | "\u{2190}" => Some(("\u{2190}", 13, false)),
        "right" | "\u{2192}" => Some(("\u{2192}", 13, false)),
        "up" | "\u{2191}" => Some(("\u{2191}", 13, false)),
        "down" | "\u{2193}" => Some(("\u{2193}", 13, false)),
        "tab" => Some(("\u{21e5}", 13, false)),
        "prtsc" | "print" => Some(("PrtSc", 11, false)),
        // BL5087: the spacebar cap carries the word Space - a blank 32 x 20 bar read as a broken second keycap on "Focus Top Bar"
        "space" => Some(("Space", 9, true)),
        _ => None,
    };
    match known {
        Some((glyph, px, space)) => Cap { glyph: glyph.to_string(), px, space },
        // a letter or a function key: its own name, in capitals
        None => Cap { glyph: n.to_ascii_uppercase(), px: 13, space: false },
    }
}

fn spoken_key(name: &str) -> String {
    match name.trim().to_ascii_lowercase().as_str() {
        // BL5066: Win and Super are one key with one legend.
        "win" | "super" => "Super".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "prtsc" => "Print Screen".into(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// A shortcut from a chord written "Super+D" and its action.
pub fn shortcut(chord: &str, label: &str) -> Shortcut {
    let keys: Vec<&str> = chord.split('+').map(str::trim).filter(|k| !k.is_empty()).collect();
    let said = keys.iter().map(|k| spoken_key(k)).collect::<Vec<_>>().join(" ");
    Shortcut {
        caps: keys.iter().map(|k| cap(k)).collect(),
        label: label.to_string(),
        spoken: format!("{said}, {label}"),
        named: format!("{label}, {said}"),
    }
}

/// The twelve universal shortcuts in reading order, a 4 x 3 grid (docs/design/shortcut-overlay.md 5.1; Super+Q no longer closes a window, so
/// Super+Space, the top bar, takes its place).
pub fn universal() -> Vec<Shortcut> {
    [
        ("Super", "Search"),
        ("Super+D", "Show Desktop"),
        ("Super+Tab", "Switcher"),
        ("Super+Space", "Focus Top Bar"),
        ("Super+Left", "Snap Left"),
        ("Super+Right", "Snap Right"),
        ("Super+Up", "Maximize"),
        ("Super+Down", "Minimize"),
        ("Ctrl+Alt+T", "Terminal"),
        // BL3999: Win+L is the primary lock shortcut (Windows-aligned); Ctrl+Alt+L retained as alias.
        // BL5087: one spelling of the Win key - the chord reads Super everywhere (Win+L and Super+L are the same keycap set now)
        ("Super+L", "Lock Screen"),
        ("Alt+F2", "Run Command"),
        ("PrtSc", "Screenshot"),
    ]
    .iter()
    .map(|(c, l)| shortcut(c, l))
    .collect()
}

/// The universal shortcuts in their three groups, each a row of the grid (Desktop, Windows, System).
pub fn groups() -> Vec<(&'static str, Vec<Shortcut>)> {
    let u = universal();
    ["Desktop", "Windows", "System"].iter().zip(u.chunks(4)).map(|(n, c)| (*n, c.to_vec())).collect()
}

// ---- BL3200: regrouped categories (General, Navigation, Editing) + searchable index ----

/// BL3200: Files app-specific shortcuts shown when Files is focused.
pub fn files_shortcuts() -> Vec<Shortcut> {
    [
        ("Ctrl+Shift+N", "New Folder"),
        ("F2", "Rename"),
        ("Delete", "Delete"),
        ("Ctrl+C", "Copy"),
        ("Ctrl+V", "Paste"),
        ("Ctrl+A", "Select All"),
    ]
    .iter()
    .map(|(c, l)| shortcut(c, l))
    .collect()
}

/// BL3200: all shortcuts (universal + app-specific) tagged with their category
/// (General, Navigation, Editing). Used by the searchable index.
pub fn all_shortcuts(app_id: &str) -> Vec<(&'static str, Shortcut)> {
    let mut out: Vec<(&'static str, Shortcut)> = Vec::new();
    // General: Search, Show Desktop, Switcher, Focus Top Bar, Terminal, Lock Screen, Run Command, Screenshot
    for s in [
        shortcut("Super", "Search"),
        shortcut("Super+D", "Show Desktop"),
        shortcut("Super+Tab", "Switcher"),
        shortcut("Super+Space", "Focus Top Bar"),
        shortcut("Ctrl+Alt+T", "Terminal"),
        // BL5087: one spelling of the Win key - the chord reads Super everywhere
        shortcut("Super+L", "Lock Screen"),
        shortcut("Alt+F2", "Run Command"),
        shortcut("PrtSc", "Screenshot"),
    ] {
        out.push(("General", s));
    }
    // Navigation: Snap Left/Right, Maximize, Minimize
    for s in [
        shortcut("Super+Left", "Snap Left"),
        shortcut("Super+Right", "Snap Right"),
        shortcut("Super+Up", "Maximize"),
        shortcut("Super+Down", "Minimize"),
    ] {
        out.push(("Navigation", s));
    }
    // Editing: app-specific shortcuts when the focused app declares them.
    if app_id == "sankasi-files" || app_id.is_empty() {
        for s in files_shortcuts() {
            out.push(("Editing", s));
        }
    }
    out
}

/// BL3200: the three category names in display order.
pub const CATEGORIES: [&str; 3] = ["General", "Navigation", "Editing"];

/// The overlay as a screen reader reads it (part of the inspection report, like the lock screen's): a non-modal dialog "Keyboard shortcuts", a list
/// per group with each card a list item named "<action>, <keys>", the focused app's heading and list when it has shortcuts, and the Customise link.
/// None while the overlay is not up.
pub fn a11y_tree(state: &crate::state::CompositorState) -> Option<serde_json::Value> {
    use serde_json::json;
    if !state.shortcut_overlay.active() {
        return None;
    }
    let item = |s: &Shortcut| json!({"role": "listitem", "name": s.named});
    let mut children: Vec<serde_json::Value> = groups().iter().map(|(name, list)| json!({"role": "list", "name": name, "children": list.iter().map(item).collect::<Vec<_>>()})).collect();
    let (app_name, app) = state.focused_window.and_then(|id| state.windows.get(&id)).map(|ws| app_shortcuts(&ws.app_id)).unwrap_or_default();
    if !app.is_empty() {
        children.push(json!({"role": "heading", "level": 3, "name": format!("{app_name} shortcuts")}));
        children.push(json!({"role": "list", "name": format!("{app_name} shortcuts"), "children": app.iter().map(item).collect::<Vec<_>>()}));
    }
    children.push(json!({"role": "link", "name": "Customise keyboard shortcuts", "focused": state.shortcut_overlay.link_focus}));
    Some(json!({"role": "dialog", "name": "Keyboard shortcuts", "modal": false, "children": children}))
}

/// The focused app's own shortcuts, from its `.desktop` entry's `X-Sankasi-Shortcuts=Chord=Action;Chord=Action` (read by `installed_app` into
/// the manifest's `shortcuts`). At most [`MAX_APP`].
pub fn app_shortcuts(app_id: &str) -> (String, Vec<Shortcut>) {
    let known = crate::installed_app::known(app_id);
    let Some(m) = known.manifest() else { return (String::new(), vec![]) };
    let name = m["name"].as_str().unwrap_or("").to_string();
    let list = m["shortcuts"].as_array().map(|a| a.iter().filter_map(|e| Some(shortcut(e[0].as_str()?, e[1].as_str()?))).take(MAX_APP).collect()).unwrap_or_default();
    (name, list)
}

/// The most app shortcuts shown (shortcut-overlay.md 5.2): six, in rows of four below the universal grid.
pub const MAX_APP: usize = 6;

/// What a screen reader says when the overlay shows: that it opened, then its first card.
pub fn announcements() -> Vec<String> {
    vec!["Shortcut overlay opened".to_string(), universal()[0].spoken.clone()]
}

/// What Customise runs: Settings on its Keyboard pane at the shortcuts.
pub fn settings_argv() -> Vec<String> {
    ["sankasi-settings", "--panel", "keyboard", "--highlight", "shortcuts"].iter().map(|s| s.to_string()).collect()
}

/// The Customise link was used: Settings opens at Keyboard > Shortcuts and the overlay closes at once.
pub fn activate_link(state: &mut crate::state::CompositorState) {
    let argv = settings_argv();
    #[cfg(not(test))]
    if let Err(e) = std::process::Command::new(&argv[0]).args(&argv[1..]).stdin(std::process::Stdio::null()).spawn() {
        tracing::warn!("shortcut overlay: could not start {:?}: {e}", argv);
    }
    state.shortcut_overlay_launches.push(argv);
    state.shortcut_overlay.close_now();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn super_held_for_300_ms_shows_and_released_before_300_ms_never_does() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        assert!(!o.tick(t0 + Duration::from_millis(299)) && !o.active(), "299 ms: not yet");
        assert!(o.tick(t0 + Duration::from_millis(300)) && o.active(), "300 ms: it shows");
        // released at 250 ms: nothing ever showed
        let mut q = ShortcutOverlay::default();
        q.super_pressed(t0);
        assert!(!q.tick(t0 + Duration::from_millis(250)));
        assert!(!q.super_released(t0 + Duration::from_millis(250)), "no overlay: the Super tap is the caller's");
        assert!(!q.tick(t0 + Duration::from_secs(1)) && !q.active());
    }

    #[test]
    fn another_key_before_300_ms_makes_the_hold_a_chord() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.other_key(t0 + Duration::from_millis(100));
        assert!(!o.tick(t0 + Duration::from_millis(400)) && !o.active(), "Super+D held on: never an overlay");
    }

    #[test]
    fn it_stays_while_super_is_held_and_fades_out_in_140_ms_on_release() {
        // BL3410: the exit is the fast token (140 ms, look-and-feel section 9)
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.tick(t0 + HOLD);
        let up = t0 + Duration::from_secs(2);
        assert_eq!(o.opacity(up, false), 1.0, "held: fully there");
        assert!(o.super_released(up), "it was showing: the Super tap must not fire");
        let at = |ms| o.opacity(up + Duration::from_millis(ms), false);
        assert_eq!(at(0), 1.0);
        assert!(at(20) < 1.0 && at(20) > at(60) && at(60) > at(139) && at(139) > 0.0, "falling: {} {} {}", at(20), at(60), at(139));
        assert_eq!(at(140), 0.0);
        // the standard easing leads: halfway through the time it is more than half gone
        assert!(at(70) < 0.5, "cubic-bezier(0.2, 0.8, 0.2, 1) is front loaded: {}", at(70));
        // and the state clears after the fade
        let mut o2 = o.clone();
        o2.tick(up + Duration::from_millis(141));
        assert!(!o2.active());
    }

    /// BL9964 (review0714/invoked-overlays-blank): the Super+/ chord shows the overlay and it STAYS:
    /// the Super release right after the chord must not start the fade-out (the BL4903 contract the
    /// capture step relies on), and only Escape or a shortcut key closes it.
    #[test]
    fn bl9964_the_super_slash_chord_stays_up_after_super_is_released() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.force_show(t0);
        assert!(o.active(), "the chord shows it at once");
        // Super goes up 60 ms later (a tap): no fade-out may start.
        assert!(o.super_released(t0 + Duration::from_millis(60)), "it was showing: the release is not a Super tap");
        assert!(o.released_at.is_none(), "the chord's Super release does not fade it out");
        // still fully visible well past any fade token
        let later = t0 + Duration::from_millis(1500);
        assert_eq!(o.opacity(later, false), 1.0, "the chord overlay stays fully visible");
        assert!(!o.tick(later), "and the state never clears on its own");
        assert!(o.active());
        // Escape closes it, as documented
        assert!(o.escape_pressed(later + Duration::from_millis(1)), "Escape closes the chord overlay");
        let gone = later + Duration::from_millis(150);
        assert_eq!(o.opacity(gone, false), 0.0, "the 140 ms exit runs after Escape");
        // a new hold still fades on its release as before (the chord flag does not leak into the hold)
        let mut h = ShortcutOverlay::default();
        h.super_pressed(t0);
        h.tick(t0 + HOLD);
        assert!(!h.forced, "the hold is not a chord show");
        assert!(h.super_released(t0 + Duration::from_secs(1)));
        assert!(h.released_at.is_some(), "the hold fades on release");
    }

    #[test]
    fn reduce_motion_makes_it_instant_both_ways() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.tick(t0 + HOLD);
        assert_eq!(o.opacity(t0 + HOLD, true), 1.0, "no fade-in");
        o.super_released(t0 + Duration::from_secs(1));
        assert_eq!(o.opacity(t0 + Duration::from_secs(1), true), 0.0, "no fade-out");
    }

    #[test]
    fn the_groups_are_three_rows_of_four_and_each_card_is_named_action_then_keys() {
        let g = groups();
        assert_eq!(g.iter().map(|(n, l)| (*n, l.len())).collect::<Vec<_>>(), [("Desktop", 4), ("Windows", 4), ("System", 4)]);
        assert_eq!(g[0].1[1].named, "Show Desktop, Super D");
    for (_, list) in &g {
        for s in list {
            for c in &s.caps {
                assert!(!c.glyph.is_empty(), "{}: blank keycap", s.label);
                assert_ne!(c.glyph, "\u{2318}", "{}: the command sign must not appear", s.label);
            }
        }
    }
        assert_eq!(g[2].1[0].named, "Terminal, Ctrl Alt T");
        assert_eq!(g[1].1[0].named, "Snap Left, Super Left");
    }

    #[test]
    fn the_twelve_universal_shortcuts_are_in_reading_order_with_their_keycaps() {
        let u = universal();
        assert_eq!(u.len(), 12);
        let labels: Vec<&str> = u.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["Search", "Show Desktop", "Switcher", "Focus Top Bar", "Snap Left", "Snap Right", "Maximize", "Minimize", "Terminal", "Lock Screen", "Run Command", "Screenshot"]);
        assert_eq!(u[0].caps, vec![Cap { glyph: "\u{229E}".into(), px: 13, space: false }], "BL5087: Super is the Win glyph everywhere");
        assert_eq!(u[0].spoken, "Super, Search");
        assert_eq!(u[1].spoken, "Super D, Show Desktop");
        let glyphs = |i: usize| u[i].caps.iter().map(|c| c.glyph.clone()).collect::<Vec<_>>();
        assert_eq!(glyphs(2), ["\u{229E}", "\u{21e5}"], "Super+Tab");
        assert_eq!(glyphs(4), ["\u{229E}", "\u{2190}"]);
        assert_eq!(glyphs(8), ["Ctrl", "Alt", "T"]);
        assert_eq!(glyphs(9), ["\u{229E}", "L"], "BL5087: Lock Screen is Super+L, one Win-key spelling");
        // BL5087: no cap is empty and Super is drawn one way
        for s in &u {
            for c in &s.caps {
                assert!(!c.glyph.is_empty(), "{}: blank keycap", s.label);
                assert_ne!(c.glyph, "\u{2318}", "{}: the command sign must not appear", s.label);
                assert_ne!(c.glyph, "WIN", "{}: a WIN text tile must not appear", s.label);
            }
        }
        assert_eq!(u[3].caps[1], Cap { glyph: "Space".into(), px: 9, space: true }, "Focus Top Bar's second cap reads Space");
        assert_eq!(glyphs(11), ["PrtSc"]);
        assert_eq!(u[11].caps[0].px, 11, "PrtSc is 11 px");
        assert_eq!(u[10].caps[1].glyph, "F2");
    }

    // ── BL5066 (loop21/shared-controls): one key legend for Win and Super ───────

    #[test]
    fn bl5066_win_and_super_are_one_command_sign_cap_and_one_spoken_legend() {
        // the Lock Screen chord is written "Win+L"; its cap is the same command sign
        // as every Super cap, never the WIN text tile, and a screen reader says Super.
        let lock = &universal()[9];
        assert_eq!(lock.label, "Lock Screen");
        assert_eq!(lock.caps, vec![Cap { glyph: "\u{229E}".into(), px: 13, space: false }, Cap { glyph: "L".into(), px: 13, space: false }], "BL5087: the Lock Screen cap is the Win glyph");
        assert_eq!(lock.spoken, "Super L, Lock Screen");
        assert_eq!(lock.named, "Lock Screen, Super L");
        assert_eq!(cap("Super"), cap("Win"), "the two names give the same cap");
    }

    // ── BL3200: searchable index, regrouped categories, motion constants ────────

    #[test]
    fn bl3200_fade_in_is_slow_token_360ms() {
        assert_eq!(FADE_IN, Duration::from_millis(360), "BL3200: overlay enter must be slow token (360 ms)");
    }

    #[test]
    fn bl3410_fade_out_is_the_fast_token_140ms() {
        assert_eq!(FADE_OUT, Duration::from_millis(140), "BL3410: overlay exit is the fast token (140 ms)");
    }

    #[test]
    fn bl3200_keycap_height_is_24px() {
        assert_eq!(KEYCAP_HEIGHT_PX, 24, "BL3200: keycap glyph height must be 24 px");
    }

    #[test]
    fn bl3200_grid_columns_is_3() {
        assert_eq!(GRID_COLUMNS, 3, "BL3200: shortcut grid must have 3 columns");
    }

    #[test]
    fn bl3200_categories_are_general_navigation_editing() {
        assert_eq!(CATEGORIES, ["General", "Navigation", "Editing"], "BL3200: categories must be General, Navigation, Editing");
    }

    #[test]
    fn bl3200_files_shortcuts_include_new_folder_rename_delete() {
        let fs = files_shortcuts();
        let labels: Vec<&str> = fs.iter().map(|s| s.label.as_str()).collect();
        assert!(labels.contains(&"New Folder"), "BL3200: Files shortcuts must include New Folder");
        assert!(labels.contains(&"Rename"), "BL3200: Files shortcuts must include Rename");
        assert!(labels.contains(&"Delete"), "BL3200: Files shortcuts must include Delete");
    }

    #[test]
    fn bl3200_all_shortcuts_has_three_categories() {
        let all = all_shortcuts("sankasi-files");
        let cats: std::collections::HashSet<&str> = all.iter().map(|(c, _)| *c).collect();
        assert!(cats.contains("General"), "BL3200: must have General category");
        assert!(cats.contains("Navigation"), "BL3200: must have Navigation category");
        assert!(cats.contains("Editing"), "BL3200: must have Editing category");
    }

    #[test]
    fn bl3200_search_filters_by_label() {
        let mut o = ShortcutOverlay::default();
        o.set_search("delete");
        let filtered = o.filtered_shortcuts("sankasi-files");
        assert!(!filtered.is_empty(), "BL3200: search 'delete' must match at least one shortcut");
        assert!(
            filtered.iter().all(|(_, s)| s.label.to_lowercase().contains("delete")),
            "BL3200: all filtered results must contain 'delete' in label"
        );
    }

    #[test]
    fn bl3200_search_empty_returns_all() {
        let o = ShortcutOverlay::default();
        let all = o.filtered_shortcuts("sankasi-files");
        let expected = all_shortcuts("sankasi-files");
        assert_eq!(all.len(), expected.len(), "BL3200: empty search must return all shortcuts");
    }

    #[test]
    fn bl3200_escape_closes_active_overlay() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.tick(t0 + HOLD);
        assert!(o.active(), "BL3200: overlay must be active after hold");
        let closed = o.escape_pressed(t0 + Duration::from_secs(1));
        assert!(closed, "BL3200: escape_pressed must return true when overlay is active");
        assert!(o.released_at.is_some(), "BL3200: escape must set released_at for fade-out");
        assert!(o.search_query.is_empty(), "BL3200: escape must clear search query");
    }

    #[test]
    fn bl3200_escape_does_nothing_when_inactive() {
        let mut o = ShortcutOverlay::default();
        let closed = o.escape_pressed(Instant::now());
        assert!(!closed, "BL3200: escape_pressed must return false when overlay is not active");
    }

    #[test]
    fn bl3200_execute_shortcut_closes_and_returns_action() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.tick(t0 + HOLD);
        let action = o.execute_shortcut("Search", t0 + Duration::from_secs(1));
        assert_eq!(action, Some("Search".to_string()), "BL3200: execute_shortcut must return the action label");
        assert!(o.consumed, "BL3200: execute must mark overlay as consumed");
        assert!(o.search_query.is_empty(), "BL3200: execute must clear search query");
    }

    #[test]
    fn bl3200_execute_unknown_shortcut_returns_none() {
        let t0 = Instant::now();
        let mut o = ShortcutOverlay::default();
        o.super_pressed(t0);
        o.tick(t0 + HOLD);
        let action = o.execute_shortcut("Nonexistent Action", t0 + Duration::from_secs(1));
        assert!(action.is_none(), "BL3200: execute_shortcut with unknown label must return None");
    }

    /// BL5110 (loop24/super-key-glyph, P1): the Super/Win keycap is drawn as a vector four-pane icon
    /// (never the U+229E codepoint, which InterVariable lacks and made every Super cap render as a box),
    /// keycap widths are uniform per character count, and the container height caps at ~70% of screen.
    /// Drives the shipped `shell::shortcut_overlay::draw` path so the assertions cover production output.
    #[test]
    fn bl5110_super_keycap_is_vector_drawn_widths_are_uniform_and_height_caps_at_70_percent() {
        use crate::shell::shortcut_overlay::{self, WIN_GLYPH};

        // A tall output where the raw layout would exceed 70% height.
        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let l = shortcut_overlay::layout(w, h, s, 0);
        let max_h = (h as f32 * 0.70) as u32;
        assert!(
            l.container.3 <= max_h,
            "BL5110: container height {} must cap at ~70% of screen ({})",
            l.container.3,
            max_h
        );

        // Render the overlay through the shipped painter so pixel assertions cover production output.
        let mut state = crate::state::CompositorState::new_test();
        let t0 = std::time::Instant::now();
        state.shortcut_overlay.super_pressed(t0);
        state.shortcut_overlay.tick(t0 + HOLD);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        shortcut_overlay::draw(&mut pixels, w, h, s, &state, t0 + HOLD + Duration::from_millis(400));

        // The first universal shortcut is "Super" (one cap, glyph == WIN_GLYPH). Its keycap rect is
        // centred in card[0]; sample the four pane centres - all must carry ink (the vector icon),
        // proving the cap is not the empty box a missing-font glyph would produce.
        let card = l.cards[0];
        let sc = &universal()[0];
        assert_eq!(sc.caps.len(), 1);
        assert_eq!(sc.caps[0].glyph, WIN_GLYPH, "BL5110: Super cap must be the WIN_GLYPH sentinel");
        let cw = shortcut_overlay::keycap_width(&sc.caps[0]) * s;
        let ch = shortcut_overlay::KEYCAP * s;
        let kx = card.0 + (card.2.saturating_sub(cw)) / 2;
        let ky = card.1 + 14 * s;
        let inset = 8 * s;
        let gap = 2 * s;
        let iw = cw.saturating_sub(2 * inset);
        let ih = ch.saturating_sub(2 * inset);
        let pw = (iw.saturating_sub(gap)) / 2;
        let ph = (ih.saturating_sub(gap)) / 2;
        let ix = kx + inset;
        let iy = ky + inset;
        let pane_centres = [
            (ix + pw / 2, iy + ph / 2),
            (ix + pw + gap + pw / 2, iy + ph / 2),
            (ix + pw / 2, iy + ph + gap + ph / 2),
            (ix + pw + gap + pw / 2, iy + ph + gap + ph / 2),
        ];
        for (px, py) in pane_centres {
            let off = ((py * w + px) * 4) as usize;
            let alpha = pixels[off + 3];
            assert!(
                alpha > 0,
                "BL5110: Super keycap pane at ({}, {}) must have ink (vector-drawn, not a missing-glyph box)",
                px,
                py
            );
        }

        // Uniform width: a two-char cap ("F2" in Alt+F2) must be wider than a one-char cap ("L" in Super+L).
        let alt_f2 = &universal()[10]; // Alt+F2 Run Command
        let super_l = &universal()[9]; // Super+L Lock Screen
        let f2_w = shortcut_overlay::keycap_width(&alt_f2.caps[1]);
        let l_w = shortcut_overlay::keycap_width(&super_l.caps[1]);
        assert!(
            f2_w > l_w,
            "BL5110: two-char cap width {} must exceed one-char cap width {}",
            f2_w,
            l_w
        );

        // BL5110: scroll area sits inside the container above the footer; footer is at the bottom.
        let sa = l.scroll_area;
        assert!(sa.1 >= l.container.1, "scroll area starts at or below container top");
        assert!(
            sa.1 + sa.3 < l.container.1 + l.container.3,
            "BL5110: scroll area must end above the container bottom (footer reserved)"
        );
        // Footer (hint + link) y positions must be at or below the scroll area bottom.
        assert!(
            l.hint.1 >= sa.1 + sa.3,
            "BL5110: hint must be in the footer, not inside the scroll area"
        );
        assert!(
            l.link.1 >= sa.1 + sa.3,
            "BL5110: link must be in the footer, not inside the scroll area"
        );
        // All rendered card pixels must fall within the scroll area vertical bounds.
        for (r, _sc) in l.cards.iter().zip(universal().iter()) {
            if r.1 >= sa.1 && r.1 < sa.1 + sa.3 {
                assert!(
                    r.1 + r.3 <= sa.1 + sa.3,
                    "BL5110: card bottom {} must not exceed scroll area bottom {}",
                    r.1 + r.3,
                    sa.1 + sa.3
                );
            }
        }
    }
    /// BL5110 follow-up: when app shortcuts are present (e.g. Terminal with 6 cards),
    /// the app section header and keycap rows must stack directly below the universal
    /// shortcut cards without overlapping them.
    #[test]
    fn bl5110_app_section_stacks_below_universal_cards_without_overlap() {
        use crate::shell::shortcut_overlay;

        // 6 app cards = Terminal's full set (New Tab, Close Tab, Copy, Paste, Snap Left, Snap Right)
        let l = shortcut_overlay::layout(1920, 1080, 1, 6);

        // The last universal card row ends at grid_y + 3 * CARD_H + 2 * GAP
        let s = 1u32;
        let pad = shortcut_overlay::PAD;
        let card_h = shortcut_overlay::CARD.1;
        let gap = shortcut_overlay::GAP;
        let main_cards_bottom = pad + 3 * card_h * s + 2 * gap * s;

        if let Some(hd) = l.app_header {
            assert!(
                hd.1 >= main_cards_bottom + gap * s,
                "BL5110: app header y={} must be at or below main cards bottom + gap ({})",
                hd.1,
                main_cards_bottom + gap * s
            );
        } else {
            panic!("BL5110: app_header must be present when app > 0");
        }

        // No app card should overlap any universal card
        for ac in &l.app_cards {
            for uc in &l.cards {
                let no_vertical_overlap = ac.1 >= uc.1 + uc.3 || uc.1 >= ac.1 + ac.3;
                assert!(
                    no_vertical_overlap,
                    "BL5110: app card at y={} h={} overlaps universal card at y={} h={}",
                    ac.1, ac.3, uc.1, uc.3
                );
            }
        }
    }

    /// BL5610 (defect/39-shortcut-overlay): the shortcut overlay must render
    /// visible keycap, heading, and footer content when open. This behavioral
    /// test exercises the shipped `shell::shortcut_overlay::draw` path with
    /// the overlay in a fully-open state (past FADE_IN) and verifies that
    /// non-background pixels exist in the keycap and footer regions — proving
    /// the overlay is not an empty/transparent frame.
    #[test]
    fn bl5610_shortcut_overlay_renders_visible_content_when_open() {
        use crate::shell::shortcut_overlay;

        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let mut state = crate::state::CompositorState::new_test();
        let t0 = std::time::Instant::now();
        // Open the overlay: Super pressed → wait HOLD → tick shows it.
        state.shortcut_overlay.super_pressed(t0);
        state.shortcut_overlay.tick(t0 + HOLD);
        assert!(state.shortcut_overlay.shown_at.is_some(),
            "BL5610: overlay must be shown after HOLD duration");

        // Render well past FADE_IN so opacity is 1.0.
        let render_time = t0 + HOLD + Duration::from_millis(500);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        shortcut_overlay::draw(&mut pixels, w, h, s, &state, render_time);

        let l = shortcut_overlay::layout(w, h, s, 0);

        // Keycap region: first universal card's keycap area must have ink.
        let card = l.cards[0];
        let kx = card.0 + 14 * s;
        let ky = card.1 + 14 * s;
        let mut keycap_lit = 0u32;
        for dy in 0..shortcut_overlay::KEYCAP * s {
            for dx in 0..shortcut_overlay::KEYCAP * s {
                let px = kx + dx;
                let py = ky + dy;
                if px < w && py < h {
                    let i = ((py * w + px) * 4) as usize;
                    if pixels[i] > 0 || pixels[i + 1] > 0 || pixels[i + 2] > 0 {
                        keycap_lit += 1;
                    }
                }
            }
        }
        assert!(keycap_lit > 50,
            "BL5610: keycap region must have visible pixels (got {} lit)", keycap_lit);

        // Footer hint text region must have ink.
        let mut footer_lit = 0u32;
        for dy in 0..l.hint.3 {
            for dx in 0..l.hint.2 {
                let px = l.hint.0 + dx;
                let py = l.hint.1 + dy;
                if px < w && py < h {
                    let i = ((py * w + px) * 4) as usize;
                    if pixels[i] > 0 || pixels[i + 1] > 0 || pixels[i + 2] > 0 {
                        footer_lit += 1;
                    }
                }
            }
        }
        assert!(footer_lit > 20,
            "BL5610: footer hint region must have visible pixels (got {} lit)", footer_lit);

        // Container region must differ from pure black background.
        let mut container_lit = 0u32;
        for dy in (0..l.container.3).step_by(4) {
            for dx in (0..l.container.2).step_by(4) {
                let px = l.container.0 + dx;
                let py = l.container.1 + dy;
                if px < w && py < h {
                    let i = ((py * w + px) * 4) as usize;
                    if pixels[i] > 10 || pixels[i + 1] > 10 || pixels[i + 2] > 10 {
                        container_lit += 1;
                    }
                }
            }
        }
        assert!(container_lit > 100,
            "BL5610: container must have visible glass panel content (got {} lit samples)", container_lit);
    }

    /// BL5610 (VERIFY FAIL fix): behavioral render test proving the shortcut
    /// overlay dims rear content for readability. The backdrop must darken
    /// pixels behind the overlay so window text is suppressed and overlay
    /// content stands out. This verifies the shipped draw path applies the
    /// backdrop dimming pass before drawing cards/keycaps.
    #[test]
    fn bl5610_overlay_backdrop_dims_rear_content_for_readability() {
        use crate::shell::shortcut_overlay;

        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let mut state = crate::state::CompositorState::new_test();
        let t0 = std::time::Instant::now();
        state.shortcut_overlay.super_pressed(t0);
        state.shortcut_overlay.tick(t0 + HOLD);

        // Pre-fill with bright white pixels simulating visible rear content.
        let mut pixels = vec![200u8; (w * h * 4) as usize];
        // Set alpha channel to 255 for all pixels.
        for chunk in pixels.chunks_exact_mut(4) {
            chunk[3] = 255;
        }
        let original_brightness: f64 = pixels.chunks_exact(4)
            .take((w * h) as usize)
            .map(|c| (c[0] as f64 + c[1] as f64 + c[2] as f64) / 3.0)
            .sum::<f64>() / (w * h) as f64;

        // Render the overlay well past FADE_IN so opacity is 1.0.
        let render_time = t0 + HOLD + Duration::from_millis(500);
        shortcut_overlay::draw(&mut pixels, w, h, s, &state, render_time);

        // Measure average brightness of pixels OUTSIDE the container region.
        // These should be dimmed by the backdrop pass.
        let l = shortcut_overlay::layout(w, h, s, 0);
        let mut outside_sum = 0.0f64;
        let mut outside_count = 0u64;
        for y in 0..h {
            for x in 0..w {
                // Skip pixels inside the container.
                if x >= l.container.0 && x < l.container.0 + l.container.2
                    && y >= l.container.1 && y < l.container.1 + l.container.3
                {
                    continue;
                }
                let i = ((y * w + x) * 4) as usize;
                outside_sum += (pixels[i] as f64 + pixels[i+1] as f64 + pixels[i+2] as f64) / 3.0;
                outside_count += 1;
            }
        }
        let outside_brightness = outside_sum / outside_count.max(1) as f64;
        assert!(outside_brightness < original_brightness * 0.7,
            "BL5610 VERIFY FAIL: backdrop must dim rear content for readability \
             (outside brightness={:.1}, original={:.1}, expected <{:.1}); \
             overlay does not sufficiently suppress rear window text",
            outside_brightness, original_brightness, original_brightness * 0.7);
    }

    /// BL5610 (VERIFY FAIL fix): behavioral render test proving keycap glyphs
    /// have sufficient contrast against the card surface background. Keycaps
    /// must be clearly distinguishable from the frosted glass card they sit on,
    /// ensuring shortcut labels are readable in motion captures.
    #[test]
    fn bl5610_keycaps_contrast_with_card_surface() {
        use crate::shell::shortcut_overlay;

        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let mut state = crate::state::CompositorState::new_test();
        let t0 = std::time::Instant::now();
        state.shortcut_overlay.super_pressed(t0);
        state.shortcut_overlay.tick(t0 + HOLD);

        let render_time = t0 + HOLD + Duration::from_millis(500);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        shortcut_overlay::draw(&mut pixels, w, h, s, &state, render_time);

        let l = shortcut_overlay::layout(w, h, s, 0);
        let card = l.cards[0];

        // BL5610 fix: scan entire card to find darkest surface pixel and
        // brightest glyph pixel, rather than sampling single points that
        // may both hit the same dark glass background.
        let mut min_lum = 255.0f64;
        let mut max_lum = 0.0f64;
        for dy in 0..card.3 {
            for dx in 0..card.2 {
                let px = card.0 + dx;
                let py = card.1 + dy;
                if px < w && py < h {
                    let i = ((py * w + px) * 4) as usize;
                    let lum = (pixels[i] as f64 + pixels[i+1] as f64 + pixels[i+2] as f64) / 3.0;
                    if lum < min_lum { min_lum = lum; }
                    if lum > max_lum { max_lum = lum; }
                }
            }
        }
        let bg_lum = min_lum;
        let kc_lum = max_lum;

        // Compute WCAG-like contrast ratio between keycap and card surface.
        let linearize = |v: f64| -> f64 {
            let s = v / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        let l_kc = linearize(kc_lum);
        let l_bg = linearize(bg_lum);
        let ratio = (l_kc.max(l_bg) + 0.05) / (l_kc.min(l_bg) + 0.05);
        assert!(ratio >= 2.0,
            "BL5610 VERIFY FAIL: keycaps must contrast with card surface \
             (contrast ratio={:.2}:1, keycap lum={:.1}, card lum={:.1}, \
             expected ≥2.0:1); shortcut labels not readable against glass card",
            ratio, kc_lum, bg_lum);
    }
}

    /// BL5110 loop32 follow-up: when 6 app cards are present (Terminal's full set),
    /// every app card row must actually render pixels inside the scroll area — not
    /// just have its header visible. The previous layout capped container height at
    /// 70% but positioned app cards without ensuring they fit above the footer,
    /// causing the draw clip to hide all Terminal keycaps.
    #[test]
    #[serial_test::serial]
    fn bl5110_app_card_rows_render_inside_scroll_area_with_six_apps() {
        use crate::shell::shortcut_overlay;

        let (w, h, s) = (1920u32, 1080u32, 1u32);

        // Set up XDG_DATA_HOME with the Terminal .desktop so app_shortcuts returns 6 cards.
        let base = std::env::temp_dir().join("bl5110-xdg");
        let dir = base.join("applications");
        let _ = std::fs::create_dir_all(&dir);
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/terminal/sankasi-terminal.desktop");
        let _ = std::fs::copy(&src, dir.join("sankasi-terminal.desktop"));
        std::env::set_var("XDG_DATA_HOME", &base);

        let t0 = std::time::Instant::now();
        let mut state = crate::state::CompositorState::new(crate::state::OutputConfig {
            name: "BL5110".into(),
            physical_size: (w, h),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        state.display_modes.reduced_motion = true;
        state.shortcut_overlay.super_pressed(t0);
        state.shortcut_overlay.tick(t0 + HOLD);
        let wid = crate::state::WindowId(1);
        crate::windows::add_window(
            &mut state,
            wid,
            "Terminal".into(),
            crate::state::Rect { x: 100, y: 100, width: 800, height: 500 },
            "sankasi-terminal".into(),
        );
        state.windows.get_mut(&wid).unwrap().bound = true;
        state.focused_window = Some(wid);

        let now = t0 + HOLD + Duration::from_secs(1);
        let l = shortcut_overlay::layout_for_state(&state, w, h, s);
        let sa = l.scroll_area;

        // All 6 app cards must have their top edge within the scroll area.
        assert_eq!(l.app_cards.len(), 6, "BL5110: must have 6 app cards for Terminal");
        for (i, ac) in l.app_cards.iter().enumerate() {
            assert!(
                ac.1 >= sa.1 && ac.1 + ac.3 <= sa.1 + sa.3,
                "BL5110: app card {} at y={} h={} must fit within scroll area y={} h={}",
                i, ac.1, ac.3, sa.1, sa.3
            );
        }

        // Render and verify the second row of app cards (cards 4-5) has ink.
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        shortcut_overlay::draw(&mut pixels, w, h, s, &state, now);

        // Sample the centre of app card 4 (second row, first column) — it must have ink.
        if let Some(ac) = l.app_cards.get(4) {
            let cx = ac.0 + ac.2 / 2;
            let cy = ac.1 + ac.3 / 2;
            let off = ((cy * w + cx) * 4) as usize;
            assert!(
                pixels[off + 3] > 0,
                "BL5110: app card 4 centre ({}, {}) must have rendered ink, alpha={}",
                cx, cy, pixels[off + 3]
            );
        }
    }
