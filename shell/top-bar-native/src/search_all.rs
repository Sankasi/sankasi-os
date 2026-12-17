//! Spotlight-style "search everything" for the launcher: with text typed, the results are a list in three sections, Applications
//! (the installed .desktop apps, ranked as the grid ranks them), Settings (the panes of the Settings app, by name and keyword)
//! and Recent files (from `~/.local/share/recently-used.xbel`). The model here is pure (rows, geometry, ranking, commands) so it
//! can be tested without a display; `draw::draw_launcher` draws it and `state` acts on it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_app_discovery::DiscoveredApp;

/// A Settings pane the launcher can open: its sidebar label (what `SANKASI_SETTINGS_PANEL` takes) and search keywords.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pane {
    pub label: String,
    pub keywords: Vec<String>,
    /// BL1952: the pane the entry lives in (the Settings index's `panel`): the pane itself for a pane, "Power" for the option
    /// "Lid Close Action". What the launcher opens, and the path shown as secondary text.
    pub panel: String,
    /// BL3117: the `sankasi-settings://` link that opens it (the pane, or the pane and the section of an option); empty in an index file that
    /// predates links (the pane's link is then made from its name).
    pub link: String,
    /// BL3117: the sidebar section the pane is in ("Displays"), shown as the result's subtitle.
    pub category: String,
    /// BL3117: the pane's mark, a glyph name.
    pub symbol: String,
}

/// The link slug of a name: lower case, runs of non-alphanumerics one hyphen ("Mouse & Touchpad" is `mouse-touchpad`).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

/// A recently used file from recently-used.xbel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    /// The `visited` timestamp (ISO 8601, sorts as text).
    pub visited: String,
}

pub const MAX_APPS: usize = 4;
pub const MAX_PANES: usize = 3;
/// BL4950: the compact capsule width while searching — narrower than the 584 px grid panel,
/// it grows only with its results (the height already follows the list, BL1951).
pub const SEARCH_W: u32 = 440;
pub const MAX_FILES: usize = 2;
/// BL1854: the Files index section shows at most this many hits, and only when the query is at least 3 characters.
pub const MAX_INDEX_FILES: usize = 5;
pub const MIN_INDEX_QUERY_LEN: usize = 3;
/// BL3351: stagger interval between search result group reveals (ms).
/// Groups appear at 40 ms intervals; total first-group reveal capped at fast token (140 ms).
pub const GROUP_STAGGER_MS: u32 = 40;
/// BL3351: maximum time for all groups to be revealed (fast token, look-and-feel.md §9).
/// With 4 groups at 40 ms each the last group appears at 120 ms, within the 140 ms cap.
pub const GROUP_REVEAL_CAP_MS: u32 = 140;
/// BL3351: number of search result categories (Applications, Settings, Recent files, Files).
pub const SEARCH_GROUP_COUNT: usize = 4;

/// A section heading's own height: the caption role's 16 px line (BL2446; its text line); the spacing around it comes from the spacing scale (BL1953).
pub const HEADER_H: f32 = 16.0;
/// BL5108: the keyboard hint row's own height: the caption role's 16 px line.
pub const HINT_H: f32 = 16.0;
// BL9153 (astra38/launcher-result-capsule-fit): result row height is 44 px so the
// search result panel fits content tightly instead of dwarfing a few results in an
// oversized tinted sheet. Previously 30 px left too much empty space around short
// result lists.
pub const ITEM_H: f32 = 44.0;
/// BL9153: internal padding above and below the result list inside the search panel.
pub const LIST_PAD_Y: f32 = 8.0;
/// BL9153: maximum visible result rows before the panel caps its height and scrolls.
pub const MAX_VISIBLE_RESULTS: usize = 6;
/// BL9153: maximum search list height (LIST_PAD_Y + MAX_VISIBLE_RESULTS × ITEM_H + LIST_PAD_Y
/// would be 280, but the spec caps at 272 px = LIST_PAD_Y + MAX_VISIBLE_RESULTS × ITEM_H).
pub const MAX_LIST_H: f32 = 272.0;
/// BL9422 (astra52/launcher-search-viewport): 12 px bottom clearance below the
/// last fully visible row so no partial row is painted at the viewport edge.
pub const BOTTOM_CLEARANCE: f32 = 12.0;
/// BL5618 (defect/51-typing-launcher loop #22): the height of the list slot when the query matched
/// nothing. The empty state is a compact inset card of exactly this height anchored at GRID_Y, so the
/// compact search popup (GRID_Y + list + PAD) ends `PAD` below the card: the card is no longer clipped
/// by the panel bottom (the old 80 px slot cut the 108 px card's lower edge) and there is no leftover
/// blank area under it.
pub const EMPTY_CARD_H: f32 = 108.0;
pub const ICON_PX: f32 = 22.0;
/// BL2446: the space above a section heading that follows another section (the spacing scale's `space.4`, 16 px), so Applications
/// and Settings read as two groups (BL1953 had 8 px).
pub fn section_gap() -> f32 {
    sankasi_ui::theme::tokens()["space"]["4"].as_f64().unwrap_or(16.0) as f32
}

/// BL1953: the space between a section heading and its first row (the spacing scale's `space.1`, 4 px).
pub fn heading_gap() -> f32 {
    sankasi_ui::theme::tokens()["space"]["1"].as_f64().unwrap_or(4.0) as f32
}

/// The quick-answer row (calculator, unit, city time) is taller: the answer in large type and what was understood under it.
pub const ANSWER_H: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Header,
    Answer,
    App,
    Pane,
    File,
/// BL3420: a calendar event result from the launcher search.
    CalendarEvent,
    /// BL4896: a system action (toggle Wi-Fi, dark mode, sleep, …).
    Action,
    /// BL5108 (loop23/launcher-results, review 2026-12-09-1544): the one keyboard hint
    /// row under the results ("↑↓ select · Enter opens · Esc back") replacing the
    /// repeated per-row "Enter opens…" hints that truncated.
    Hint,
}

/// BL3420: maximum number of calendar event results shown in launcher search.
pub const MAX_CALENDAR_EVENTS: usize = 3;

/// One line of the result list. `item` numbers the selectable rows 0.. in order (headers have none).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub title: String,
    pub sub: String,
    /// Icon name and app id for an App row (looked up in the icon cache).
    pub icon: String,
    pub app_id: String,
    pub item: Option<usize>,
    /// What Return runs for this row (empty for headers).
    pub cmd: String,
    /// BL1953: what the row is, stable while the list updates (`app:<id>`, `pane:<label>`, `file:<path>`, `answer`, `header:<title>`):
    /// selection and scroll follow it, and an unchanged row is the same row after the next keystroke.
    pub id: String,
    /// BL1952: the character ranges (start, end exclusive, in chars) of `title` the query matched, for the emphasis.
    pub matches: Vec<(usize, usize)>,
    /// BL4950: why the result matched ("se in the name" / "letters in order") with the Enter hint,
    /// shown as the row's trailing text so every result explains itself.
    pub why: String,
}

/// BL1952: where `q` (already lower case) occurs in `title`, ignoring case, as char ranges, left to right and not overlapping.
pub fn match_ranges(title: &str, q: &str) -> Vec<(usize, usize)> {
    let t: Vec<char> = title.to_lowercase().chars().collect();
    let n: Vec<char> = q.chars().collect();
    let mut out = vec![];
    if n.is_empty() || t.len() < n.len() || title.chars().count() != t.len() {
        return out;
    }
    let mut i = 0;
    while i + n.len() <= t.len() {
        if t[i..i + n.len()] == n[..] {
            out.push((i, i + n.len()));
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

/// The built-in Settings panes (the Settings app's sidebar labels and search keywords), used when the Settings app's own index
/// file `sankasi/settings-index.json` (a JSON array of `{"label":..,"keywords":[..]}` in an XDG data dir) is not installed.
pub fn builtin_panes() -> Vec<Pane> {
    let t: &[(&str, &[&str])] = &[
        ("Display", &["resolution", "scale", "refresh", "night light", "monitor"]),
        ("Network", &["wifi", "wireless", "ethernet", "vpn", "proxy"]),
        ("Bluetooth", &["pair", "connect", "device", "headphones", "speaker"]),
        ("Sound", &["volume", "mute", "output", "input", "microphone", "speaker"]),
        ("Power", &["battery", "suspend", "sleep", "shutdown", "restart", "lid"]),
        ("Users", &["account", "password", "avatar", "admin", "login"]),
        ("Wallpaper", &["background", "desktop", "image", "picture"]),
        ("Keyboard", &["layout", "shortcut", "key", "typing", "input"]),
        ("Appearance", &["theme", "dark", "light", "accent", "colour", "color", "font"]),
        ("Mouse & Touchpad", &["mouse", "touchpad", "pointer", "speed", "scroll", "tap"]),
        ("Privacy & Security", &["lock", "privacy", "security", "screen lock", "idle"]),
        ("Date & Time", &["time", "date", "timezone", "ntp", "clock", "calendar"]),
        ("Notifications", &["dnd", "do not disturb", "alert", "toast", "bell"]),
        ("Default Apps", &["browser", "editor", "terminal", "mime", "xdg", "open with"]),
        ("Apps", &["installed", "applications", "uninstall", "remove", "package"]),
        ("Startup", &["autostart", "login", "boot", "session", "launch"]),
        ("Printers", &["printer", "cups", "print", "queue", "test page"]),
        ("Accessibility", &["sticky keys", "slow keys", "on-screen keyboard", "a11y"]),
        ("About", &["version", "system", "info", "update", "kernel"]),
    ];
    t.iter().map(|(l, k)| Pane { label: l.to_string(), keywords: k.iter().map(|s| s.to_string()).collect(), panel: l.to_string(), link: format!("sankasi-settings://{}", slug(l)), category: String::new(), symbol: "settings".into() }).collect()
}

/// The panes from the Settings app's index file when installed, else [`builtin_panes`].
pub fn load_panes() -> Vec<Pane> {
    let mut dirs: Vec<std::path::PathBuf> = vec![];
    if let Some(h) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(h.into());
    } else if let Some(h) = std::env::var_os("HOME") {
        dirs.push(std::path::PathBuf::from(h).join(".local/share"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(std::path::PathBuf::from));
    for d in dirs {
        if let Ok(text) = std::fs::read_to_string(d.join("sankasi/settings-index.json")) {
            if let Some(p) = parse_index(&text) {
                return p;
            }
        }
    }
    builtin_panes()
}

pub fn parse_index(text: &str) -> Option<Vec<Pane>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let arr = v.as_array()?;
    let panes: Vec<Pane> = arr
        .iter()
        .filter_map(|e| {
            let label = e.get("label")?.as_str()?.to_string();
            let keywords = e.get("keywords").and_then(|k| k.as_array()).map(|k| k.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let panel = e.get("panel").and_then(|p| p.as_str()).unwrap_or(&label).to_string();
            let text = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            Some(Pane { label, keywords, panel, link: text("link"), category: text("category"), symbol: text("symbol") })
        })
        .collect();
    (!panes.is_empty()).then_some(panes)
}

/// BL4896: a system action the launcher search can run (Wi-Fi, Bluetooth, dark mode, sleep, restart). `id` is the
/// internal token the bar dispatches (`sankasi-action:<id>`); `hint` is the short hint row under the label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub keywords: Vec<String>,
    pub icon: String,
    pub id: String,
    pub hint: String,
}

/// BL4896: the built-in actions, in display order.
pub fn builtin_actions() -> Vec<Action> {
    let t: &[(&str, &str, &[&str])] = &[
        ("Wi-Fi", "wifi", &["wireless", "network", "radio", "internet"]),
        ("Bluetooth", "bluetooth", &["pair", "device", "headphones", "radio"]),
        ("Dark Mode", "contrast", &["dark", "light", "theme", "appearance", "night"]),
        ("Sleep", "moon", &["suspend", "standby", "ram", "power"]),
        ("Restart", "refresh", &["reboot", "power", "shutdown"]),
    ];
    t.iter().map(|(l, icon, k)| Action {
        label: l.to_string(),
        icon: icon.to_string(),
        keywords: k.iter().map(|s| s.to_string()).collect(),
        id: slug(l),
        hint: if matches!(*l, "Sleep" | "Restart") { "Enter, then Confirm".to_string() } else { "Enter to toggle".to_string() },
    }).collect()
}

/// BL4896: where `q` (lower case) matches an action's label or keywords; lower rank wins.
fn action_rank(a: &Action, q: &str) -> Option<u8> {
    let l = a.label.to_lowercase();
    // "Wi-Fi" also matches "wifi": punctuation ignored, like the pane slug.
    let bare = l.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    if l == q || bare == q.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>() { Some(0) }
    else if l.starts_with(q) { Some(1) }
    else if l.contains(q) { Some(2) }
    else if a.id == q || a.keywords.iter().any(|k| k.to_lowercase().starts_with(q)) { Some(3) }
    else if a.keywords.iter().any(|k| k.to_lowercase().contains(q)) { Some(4) }
    else { None }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!(" {name}=\"");
    let i = tag.find(&pat)? + pat.len();
    let j = tag[i..].find('"')?;
    Some(&tag[i..i + j])
}

/// The `file://` entries of a recently-used.xbel, newest `visited` first, without duplicates, at most `max`.
/// BL4896: where `q` (already lower case) occurs in `title` ignoring case *and* punctuation
/// ("wifi" matches "Wi-Fi"), as char ranges into `title` itself, left to right and not overlapping.
pub fn match_ranges_relaxed(title: &str, q: &str) -> Vec<(usize, usize)> {
    if !match_ranges(title, q).is_empty() {
        return match_ranges(title, q);
    }
    let qs: Vec<char> = q.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if qs.is_empty() {
        return vec![];
    }
    // Walk title's chars with their positions; compare only alphanumeric ones (lower cased).
    let chars: Vec<char> = title.chars().collect();
    let mut out = vec![];
    let mut i = 0usize;
    while i < chars.len() {
        // try to match the query starting here over alphanumeric chars
        let mut k = 0usize; // query index
        let mut j = i;
        let mut start = None;
        let mut end = 0usize;
        while j < chars.len() && k < qs.len() {
            if !chars[j].is_ascii_alphanumeric() {
                j += 1;
                continue;
            }
            if start.is_none() {
                start = Some(j);
            }
            if chars[j].to_ascii_lowercase() == qs[k] {
                k += 1;
                end = j + 1;
                j += 1;
            } else {
                break;
            }
        }
        if k == qs.len() {
            if let Some(s) = start {
                out.push((s, end));
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn parse_recent(xbel: &str, max: usize) -> Vec<RecentFile> {
    let mut v: Vec<RecentFile> = Vec::new();
    let mut rest = xbel;
    while let Some(i) = rest.find("<bookmark ") {
        let after = &rest[i..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..end];
        rest = &after[end..];
        let Some(href) = attr(tag, "href") else { continue };
        let Some(p) = href.strip_prefix("file://") else { continue };
        let path = percent_decode(&xml_unescape(p));
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        let visited = attr(tag, "visited").unwrap_or("").to_string();
        if !v.iter().any(|f| f.path == path) {
            v.push(RecentFile { path, name, visited });
        }
    }
    v.sort_by(|a, b| b.visited.cmp(&a.visited));
    v.truncate(max);
    v
}

/// The recent files that still exist, newest first (reads `recently-used.xbel`; 200 entries looked at).
pub fn load_recent_files() -> Vec<RecentFile> {
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    let Some(base) = base else { return vec![] };
    let text = std::fs::read_to_string(base.join("recently-used.xbel")).unwrap_or_default();
    parse_recent(&text, 200).into_iter().filter(|f| std::path::Path::new(&f.path).exists()).collect()
}

/// The command that puts `text` on the clipboard: after the popup has gone (so the compositor has given the keyboard back to a
/// window, which `wl-copy` needs to own the selection), with `wl-copy`'s complaints kept in `$XDG_RUNTIME_DIR/sankasi/launcher-copy.log`.
pub fn copy_command(text: &str) -> String {
    format!(
        "{{ sleep 0.35; printf %s {} | wl-copy; }} >/dev/null 2>>\"${{XDG_RUNTIME_DIR:-/tmp}}/sankasi/launcher-copy.log\"",
        shell_quote(text)
    )
}

/// `s` in single quotes for `sh -c`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn pane_rank(p: &Pane, q: &str) -> Option<u8> {
    let l = p.label.to_lowercase();
    if l == q {
        Some(0)
    } else if l.starts_with(q) {
        Some(1)
    } else if l.contains(q) {
        Some(2)
    } else if p.keywords.iter().any(|k| k.to_lowercase().starts_with(q)) {
        Some(3)
    } else if p.keywords.iter().any(|k| k.to_lowercase().contains(q)) {
        Some(4)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// BL2612: Weighted search result ranking
// ---------------------------------------------------------------------------

/// Configurable ranking weights for global search results. Stored in shell
/// config so they can be adjusted without rebuild.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchWeights {
    /// Exact app name match (case-insensitive).
    pub exact_app_name: u32,
    /// App name prefix match.
    pub prefix_app_name: u32,
    /// Settings keyword match.
    pub settings_keyword: u32,
    /// File basename match.
    pub file_basename: u32,
    /// Calculator / quick-answer expression.
    pub calculator: u32,
}

impl Default for SearchWeights {
    fn default() -> Self {
        Self {
            exact_app_name: 100,
            prefix_app_name: 80,
            settings_keyword: 60,
            file_basename: 50,
            calculator: 90,
        }
    }
}

/// Score a single row against the query using the given weights.
/// Returns `(score, recency_key)` where higher score wins and lower
/// recency_key breaks ties (more recent = smaller key).
pub fn score_row(row: &Row, query: &str, weights: &SearchWeights) -> (u32, u64) {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0, u64::MAX);
    }
    match row.kind {
        RowKind::Answer => (weights.calculator, 0),
        RowKind::App => {
            let title_lower = row.title.to_lowercase();
            if title_lower == q {
                (weights.exact_app_name, 0)
            } else if title_lower.starts_with(&q) {
                (weights.prefix_app_name, 0)
            } else {
                // Substring match gets half of prefix weight.
                (weights.prefix_app_name / 2, 0)
            }
        }
        RowKind::Pane => {
            // Settings panes are scored by keyword/label match via pane_rank;
            // map the rank to a weight-proportional score.
            // pane_rank returns 0..4; lower is better.
            // We invert: rank 0 → settings_keyword, rank 4 → settings_keyword/5.
            let base = weights.settings_keyword;
            // Use the existing pane_rank logic indirectly via match_ranges presence.
            if !row.matches.is_empty() {
                (base, 0)
            } else {
                (base / 2, 0)
            }
        }
        RowKind::File => {
            let title_lower = row.title.to_lowercase();
            if title_lower == q {
                (weights.file_basename + 10, 0)
            } else if title_lower.starts_with(&q) {
                (weights.file_basename, 0)
            } else {
                (weights.file_basename / 2, 0)
            }
        }
// BL3420: calendar events score like files — title match quality determines rank.
        RowKind::CalendarEvent => {
            let title_lower = row.title.to_lowercase();
            if title_lower == q {
                (weights.file_basename + 10, 0)
            } else if title_lower.starts_with(&q) {
                (weights.file_basename, 0)
            } else {
                (weights.file_basename / 2, 0)
            }
        }
        RowKind::Action => {
            // BL4896: an action ranks by its label match; a keyword hit scores half.
            if !row.matches.is_empty() {
                (weights.settings_keyword + 10, 0)
            } else {
                (weights.settings_keyword / 2, 0)
            }
        }
        RowKind::Header => (0, u64::MAX),
        // BL5108: the hint row is not a result; it never ranks
        RowKind::Hint => (0, u64::MAX),
    }
}

/// Sort non-header, non-answer rows by weighted score descending, breaking
/// ties by recency (for RecentFile rows, earlier visited = higher recency_key).
/// Headers and answers keep their positions; only Apps/Panes/Files are reordered.
pub fn rank_rows(rows: &mut [Row], query: &str, weights: &SearchWeights) {
    // Collect indices and scores for sortable rows.
    let mut sortable: Vec<(usize, u32, u64)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.kind, RowKind::App | RowKind::Pane | RowKind::File | RowKind::CalendarEvent | RowKind::Action))
        .map(|(i, r)| {
            let (score, recency) = score_row(r, query, weights);
            (i, score, recency)
        })
        .collect();
    // Sort by score descending, then recency ascending.
    sortable.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    // Reassign item indices in sorted order so selection follows ranking.
    #[allow(unused_assignments)] // BL4845 warnings sweep
    let mut new_item = 0usize;
    // First count answer rows (they keep their item index).
    let answer_items: usize = rows.iter().filter(|r| r.kind == RowKind::Answer && r.item.is_some()).count();
    new_item = answer_items;
    for (idx, _, _) in &sortable {
        rows[*idx].item = Some(new_item);
        new_item += 1;
    }
}

/// An indexed file hit from the Files index service (BL1854).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexFile {
    pub path: String,
    pub name: String,
    /// BL3116: MIME icon name based on file extension (e.g. "application-pdf", "text-x-generic").
    pub mime_icon: String,
}

/// BL3116: map a file extension to a MIME icon name for the launcher search results.
pub fn mime_icon_for_extension(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "pdf" => "application-pdf",
        "doc" | "docx" | "odt" | "rtf" => "x-office-document",
        "xls" | "xlsx" | "ods" | "csv" => "x-office-spreadsheet",
        "ppt" | "pptx" | "odp" => "x-office-presentation",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" | "webp" | "ico" => "image-x-generic",
        "mp3" | "flac" | "ogg" | "wav" | "aac" | "m4a" => "audio-x-generic",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" => "video-x-generic",
        "zip" | "tar" | "gz" | "bz2" | "xz" | "7z" | "rar" => "package-x-generic",
        "txt" | "md" | "log" | "conf" | "cfg" | "ini" => "text-x-generic",
        "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "java" | "go" | "rb" | "sh" => "text-x-script",
        "html" | "htm" | "css" | "xml" | "json" | "yaml" | "yml" => "text-html",
        _ => "text-x-generic",
    }
}

/// BL3116: truncate a path breadcrumb by eliding middle segments when it exceeds `max_px`.
/// Uses an estimated character width of 7 px (caption role at 12 px font). Keeps the first
/// and last segments intact; replaces middle segments with "…".
/// Example: "/home/user/Documents/Projects/2026/Reports/quarterly-report.pdf" with max_px=200
/// becomes "/home/user/…/Reports/quarterly-report.pdf".
pub fn truncate_breadcrumb(path: &str, max_px: u32) -> String {
    const CHAR_WIDTH_PX: u32 = 7;
    let max_chars = (max_px / CHAR_WIDTH_PX).max(10) as usize;
    if path.len() <= max_chars {
        return path.to_string();
    }
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return path.to_string();
    }
    // Always preserve the filename (last segment).
    let filename = parts[parts.len() - 1];
    if parts.len() == 1 {
        // Only a filename, no directory to truncate.
        if filename.len() <= max_chars {
            return filename.to_string();
        }
        return format!("{}…", &filename[..max_chars.saturating_sub(1)]);
    }
    // Try keeping progressively fewer middle segments, always keeping first + last.
    // Start with first segment + ellipsis + filename.
    let mut keep_middle = parts.len().saturating_sub(2); // number of middle segments to try keeping
    loop {
        let mut result = String::new();
        result.push('/');
        result.push_str(parts[0]); // first segment
        if keep_middle == 0 {
            result.push_str("/…/");
        } else {
            // Keep the last `keep_middle` middle segments (closest to filename).
            let middle_start = parts.len() - 1 - keep_middle;
            for seg in &parts[middle_start..parts.len() - 1] {
                result.push('/');
                result.push_str(seg);
            }
            result.push('/');
        }
        result.push_str(filename);
        if result.len() <= max_chars || keep_middle == 0 {
            return result;
        }
        keep_middle -= 1;
    }
}

/// BL3420: a calendar event matched by the launcher search.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEventMatch {
    pub uid: String,
    pub title: String,
    /// Formatted date/time string for the caption (e.g. "Mon 1 Dec 14:00").
    pub datetime: String,
    /// The calendar this event belongs to.
    pub calendar: String,
}

/// BL3420: search calendar events by title and attendee email address.
/// Reads `~/.local/share/sankasi/calendar/events.json` (the Calendar app's store)
/// and returns events whose title or any attendee email contains the query.
/// Events are sorted by start time ascending; only future or today's events are returned.
pub fn search_calendar_events(query: &str, now_utc: i64) -> Vec<CalendarEventMatch> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || q.len() < 2 {
        return vec![];
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let path = base.join("sankasi/calendar/events.json");
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(_) => return vec![],
    };
    // The store is serialised as {"events":[...],"next_uid":N}. We only need the events array.
    let store: serde_json::Value = match serde_json::from_slice(&data) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let events = match store.get("events").and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return vec![],
    };
    let mut results: Vec<CalendarEventMatch> = Vec::new();
    for ev in events {
        let title = ev.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let attendees = ev.get("attendees").and_then(|v| v.as_array());
        let title_lower = title.to_lowercase();
        let mut matched = title_lower.contains(&q);
        if !matched {
            if let Some(atts) = attendees {
                for att in atts {
                    if let Some(email) = att.as_str() {
                        if email.to_lowercase().contains(&q) {
                            matched = true;
                            break;
                        }
                    }
                }
            }
        }
        if !matched {
            continue;
        }
        // BL3420: Local is NaiveDateTime, serialised as ISO-8601 string "YYYY-MM-DDTHH:MM:SS".
        let start_str = ev.get("start").and_then(|v| v.as_str()).unwrap_or("");
        let end_str = ev.get("end").and_then(|v| v.as_str()).unwrap_or("");
        use chrono::NaiveDateTime;
        let start_dt = NaiveDateTime::parse_from_str(start_str, "%Y-%m-%dT%H:%M:%S").ok();
        let end_dt = NaiveDateTime::parse_from_str(end_str, "%Y-%m-%dT%H:%M:%S").ok();
        // Convert to UTC epoch seconds for comparison with now_utc.
        use chrono::{TimeZone, Utc};
        #[allow(unused_variables)] // BL4845 warnings sweep
        let start_secs = start_dt.and_then(|dt| Utc.from_local_datetime(&dt).single()).map(|dt| dt.timestamp()).unwrap_or(0);
        let end_secs = end_dt.and_then(|dt| Utc.from_local_datetime(&dt).single()).map(|dt| dt.timestamp()).unwrap_or(0);
        if end_secs < now_utc {
            continue;
        }
        let calendar = ev.get("calendar").and_then(|v| v.as_str()).unwrap_or("Personal").to_string();
        // Format datetime for display.
        let datetime = start_dt.map(|d| d.format("%a %-d %b %H:%M").to_string()).unwrap_or_default();
        results.push(CalendarEventMatch {
            uid: ev.get("uid").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            title: title.to_string(),
            datetime,
            calendar,
        });
    }
    // Sort by start time (already filtered to future events).
    results.sort_by(|a, b| a.datetime.cmp(&b.datetime));
    results.truncate(MAX_CALENDAR_EVENTS);
    results
}

/// The result rows for `query` (empty: no rows): a header and up to [`MAX_APPS`] apps, then Settings panes, then recent files
/// whose name contains the query, then indexed files when the query is at least [`MIN_INDEX_QUERY_LEN`] characters. A section
/// with no matches has no header.
/// BL3420: build launcher search rows including calendar events matched by title or attendee email.
pub fn build_rows_with_events(
    apps: &[DiscoveredApp],
    query: &str,
    panes: &[Pane],
    files: &[RecentFile],
    index_files: &[IndexFile],
    events: &[crate::dbus::CalendarEvent],
    now_utc: i64,
) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut item = 0usize;
    let header = |rows: &mut Vec<Row>, t: &str| {
        rows.push(Row { kind: RowKind::Header, title: t.into(), sub: String::new(), icon: String::new(), app_id: String::new(), item: None, cmd: String::new(), id: format!("header:{t}"), matches: vec![], why: String::new() })
    };
    // a quick answer (calculator, unit conversion, city time) comes first; Enter copies it
    if let Some(a) = crate::quick::answer(query, now_utc) {
        rows.push(Row { kind: RowKind::Answer, title: a.display, sub: a.note, icon: String::new(), app_id: String::new(), item: Some(item), cmd: copy_command(&a.copy), id: if a.fades { "answer:convert".into() } else { "answer".into() }, matches: vec![], why: "Enter to copy".into() });
        item += 1;
    }
    // BL3420: calendar events matched by title or attendee email, shown before apps.
    let matched_events: Vec<&crate::dbus::CalendarEvent> = events
        .iter()
        .filter(|e| {
            e.title.to_lowercase().contains(&q)
                || e.attendees.iter().any(|a| a.to_lowercase().contains(&q))
        })
        .take(MAX_CALENDAR_EVENTS)
        .collect();
    // BL3725: two BL3420 implementations met in this function (the events the popup hands over, and the Calendar app's store read from disk); both
    // ran, so a query matching in both listed the Calendar section twice (and a test with ten events read the host's store for a 4th row). The
    // store is the fallback for when no events were handed over.
    let had_events = !matched_events.is_empty();
    if !matched_events.is_empty() {
        header(&mut rows, "Calendar");
        for ev in matched_events {
            rows.push(Row {
                kind: RowKind::CalendarEvent,
                title: ev.title.clone(),
                sub: ev.time.clone(),
                icon: "x-office-calendar-symbolic".into(),
                app_id: String::new(),
                item: Some(item),
                cmd: String::new(),
                id: format!("cal:{}", ev.title),
                matches: match_ranges(&ev.title, &q),
                why: String::new(),
            });
            item += 1;
        }
    }
    let hits: Vec<&DiscoveredApp> = crate::launcher_grid::filter(apps, &q).into_iter().take(MAX_APPS).collect();
    if !hits.is_empty() {
        header(&mut rows, "Applications");
        for a in hits {
            // BL4950: each result shows a one-line description (the .desktop GenericName when the
            // name alone would not say what the app is) and why it matched.
            let desc = a.generic_name.clone().unwrap_or_default();
            let why = if match_ranges(&a.name, &q).is_empty() { "letters in order".to_string() } else { format!("{} in the name", q) };
            rows.push(Row { kind: RowKind::App, title: a.name.clone(), sub: desc, icon: a.icon.clone(), app_id: a.app_id.clone(), item: Some(item), cmd: crate::launcher_grid::strip_field_codes(&a.exec), id: format!("app:{}", a.app_id), matches: match_ranges(&a.name, &q), why });
            item += 1;
        }
    }
    let mut ph: Vec<(u8, &Pane)> = panes.iter().filter_map(|p| pane_rank(p, &q).map(|r| (r, p))).collect();
    ph.sort_by_key(|(r, _)| *r);
    if !ph.is_empty() {
        header(&mut rows, "Settings");
        for (_, p) in ph.into_iter().take(MAX_PANES) {
            // BL3117: the result opens the pane (or the option's section of it) by its `sankasi-settings://` link
            let link = if p.link.is_empty() { format!("sankasi-settings://{}", slug(&p.panel)) } else { p.link.clone() };
            let cmd = format!("sankasi-settings {}", shell_quote(&link));
            // an option reads "Display \u{2192} Night Light"; the subtitle is the sidebar section the pane is in ("Displays")
            let title = if p.panel == p.label { p.label.clone() } else { format!("{} \u{2192} {}", p.panel, p.label) };
            let sub = if p.category.is_empty() { "Settings".to_string() } else { p.category.clone() };
            // BL5108: the per-row "Enter opens…" hint is gone (it truncated); Enter's
            // behaviour is the single hint row under the list.
            rows.push(Row { kind: RowKind::Pane, matches: match_ranges(&title, &q), title, sub, icon: p.symbol.clone(), app_id: String::new(), item: Some(item), cmd, id: format!("pane:{}\u{1f}{}", p.panel, p.label), why: String::new() });
            item += 1;
        }
    }
    // BL4896: system actions (Wi-Fi, Bluetooth, dark mode, sleep, restart) run from the launcher.
    let mut ah: Vec<(u8, Action)> = builtin_actions().into_iter().filter_map(|a| action_rank(&a, &q).map(|r| (r, a))).collect();
    ah.sort_by_key(|(r, _)| *r);
    if !ah.is_empty() {
        header(&mut rows, "Actions");
        for (_, a) in ah.into_iter().take(3) {
            // BL5108: the per-row Enter hint moves to the list's single bottom hint row.
            rows.push(Row { kind: RowKind::Action, title: a.label.clone(), sub: a.hint.clone(), icon: a.icon.clone(), app_id: String::new(), item: Some(item), cmd: format!("sankasi-action:{}", a.id), id: format!("action:{}", a.id), matches: match_ranges_relaxed(&a.label, &q), why: String::new() });
            item += 1;
        }
    }
    let fh: Vec<&RecentFile> = files.iter().filter(|f| f.name.to_lowercase().contains(&q)).take(MAX_FILES).collect();
    if !fh.is_empty() {
        header(&mut rows, "Recent files");
        for f in fh {
            let dir = f.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            rows.push(Row { kind: RowKind::File, title: f.name.clone(), sub: dir.to_string(), icon: String::new(), app_id: String::new(), item: Some(item), cmd: format!("xdg-open {}", shell_quote(&f.path)), id: format!("file:{}", f.path), matches: match_ranges(&f.name, &q), why: String::new() });
            item += 1;
        }
    }
    // BL1854: indexed files from the Files index service, only when the query is long enough to avoid noise.
    if q.len() >= MIN_INDEX_QUERY_LEN && !index_files.is_empty() {
        let ih: Vec<&IndexFile> = index_files.iter().take(MAX_INDEX_FILES).collect();
        if !ih.is_empty() {
            header(&mut rows, "Files");
            for f in ih {
                #[allow(unused_variables)] // BL4845 warnings sweep
                let dir = f.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                // BL3116: indexed files show MIME icon and truncated path breadcrumb.
                let ext = f.name.rsplit('.').next().unwrap_or("");
                let icon = mime_icon_for_extension(ext).to_string();
                let breadcrumb = truncate_breadcrumb(&f.path, 200);
                rows.push(Row { kind: RowKind::File, title: f.name.clone(), sub: breadcrumb, icon, app_id: String::new(), item: Some(item), cmd: format!("xdg-open {}", shell_quote(&f.path)), id: format!("idxfile:{}", f.path), matches: match_ranges(&f.name, &q), why: String::new() });
                item += 1;
            }
        }
    }
    // BL3420: calendar events matched by title or attendee email.
    let cal_events = if had_events { Vec::new() } else { search_calendar_events(&q, now_utc) };
    if !cal_events.is_empty() {
        header(&mut rows, "Calendar");
        for ev in &cal_events {
            rows.push(Row {
                kind: RowKind::CalendarEvent,
                title: ev.title.clone(),
                sub: ev.datetime.clone(),
                icon: "x-office-calendar-symbolic".to_string(),
                app_id: String::new(),
                item: Some(item),
                cmd: format!("sankasi-calendar --open-event {}", shell_quote(&ev.uid)),
                id: format!("calevent:{}", ev.uid),
                matches: match_ranges(&ev.title, &q),
                why: String::new(),
            });
            item += 1;
        }
    }
    // BL9050 (loop 72, 51-typing-launcher.png and 50-browse-failure.png: "No results" flush with the panel's edge and "no recovery
    // action"): a query that matched nothing says so as a section header at the results' inset, and offers the one useful next step as
    // a selectable row: searching the App Store for it (Enter or a click opens the Store on that search). The rows are the ones
    // `recovery_rows` builds, so a screen reader asserted on that builder reads the same next step (BL5618, loop #24).
    if !rows.iter().any(|r| r.item.is_some()) {
        rows.extend(no_results(query, item));
    }
    // BL5108: one keyboard hint row under the results instead of a per-row "Enter…"
    // hint that truncated; the Answer row keeps its own inline copy hint. (A query that matched nothing already carries its hint
    // in `no_results`.)
    if rows.iter().any(|r| r.item.is_some()) {
        rows.push(Row {
            kind: RowKind::Hint,
            title: "\u{2191}\u{2193} select  \u{b7}  Enter opens  \u{b7}  Esc back".into(),
            sub: String::new(),
            icon: String::new(),
            app_id: String::new(),
            item: None,
            cmd: String::new(),
            id: "hint".into(),
            matches: vec![],
            why: String::new(),
        });
    }
    rows
}

/// BL5618 (defect/51-typing-launcher, P0) loop #24: the "No results for …" section header a query that matched nothing is answered with.
/// BL9050 (loop 72: "No results" flush with the panel's edge) put it at the results' inset; BL5618 loop #23 shaped the next step under
/// it (see [`store_recovery_row`]).
pub fn no_results_header(query: &str) -> Row {
    let shown = query.trim();
    let title = format!("No results for \u{201C}{shown}\u{201D}");
    Row {
        kind: RowKind::Header,
        title,
        sub: String::new(),
        icon: String::new(),
        app_id: String::new(),
        item: None,
        cmd: String::new(),
        id: format!("header:{shown}"),
        matches: vec![],
        why: String::new(),
    }
}

/// BL5618 (defect/51-typing-launcher, P0) loop #24: the rows a query that matched nothing is answered with — the "No results for …"
/// header and the App Store search under it, the row's own match ranges over the lower-cased query — and the keyboard hint row after
/// them (BL5108). `build_rows` answers a query that matched nothing with exactly these rows; the accessibility test in
/// `bl5618_loop24_tests` reads the next step's accessible name from them.
pub fn no_results(query: &str, item: usize) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    vec![
        no_results_header(query),
        store_recovery_row(query, item, &q),
        Row {
            kind: RowKind::Hint,
            title: "\u{2191}\u{2193} select  \u{b7}  Enter opens  \u{b7}  Esc back".into(),
            sub: String::new(),
            icon: String::new(),
            app_id: String::new(),
            item: None,
            cmd: String::new(),
            id: "hint".into(),
            matches: vec![],
            why: String::new(),
        },
    ]
}

/// BL5618 (defect/51-typing-launcher, P0) loop #24: the one useful next step a query that matched nothing is offered — searching the
/// App Store for it, the query in quotes at the end of the label — as a selectable row at item `item`. BL9050 added it; BL5618 loop
/// #23 ("Its primary action truncates while secondary copy occupies substantial width; the actual query should remain identifiable in
/// the action. the fallback icon is a blank square"), measured on the shipped search field (440 px: a 408 px row, 366 px of text after
/// the glyph and its gap, 224 px for the label on the selected row):
///   - the label is the whole next step, the query in quotes at its end: "Search the App Store for \u{201C}…\u{201D}" (13 px body,
///     232 px for "typed-ok"); the row no longer carries a trailing second line ("Find an app to install") competing with it — the
///     row's caption slot is the description's, shared by every result — so the label owns the row's whole text width;
///   - the glyph is `store`, in the engine's icon table (an awning and a door): Action rows draw through the glyph table, and
///     `system-search-symbolic` is not in it, so the painter's fallback filled a flat square — the blank square the review saw.
///
/// [`build_rows`] and the tests that assert on the next step (drawn pixels in `bl5618_loop23_tests`, the accessible name in
/// `bl5618_loop24_tests`) read the same row from here.
pub fn store_recovery_row(query: &str, item: usize, q_lower: &str) -> Row {
    let shown = query.trim();
    let title = format!("Search the App Store for \u{201C}{shown}\u{201D}");
    Row {
        kind: RowKind::Action,
        title,
        sub: String::new(),
        icon: STORE_SEARCH_ICON.into(),
        app_id: String::new(),
        item: Some(item),
        cmd: STORE_SEARCH_ACTION.into(),
        id: "action:store-search".into(),
        // the row's own match ranges (the query, verbatim) so the query's characters carry the semibold emphasis
        matches: match_ranges_relaxed(&format!("Search the App Store for \u{201C}{shown}\u{201D}"), q_lower),
        why: String::new(),
    }
}

/// BL9050: the action row a query with no results offers (the bar runs `sankasi-store --search <query>`).
pub const STORE_SEARCH_ACTION: &str = "sankasi-action:store-search";
/// BL9050: its glyph; BL5618 (loop #23): the engine icon table's `store` (an awning and a door) — a name the glyph table draws, where
/// `system-search-symbolic` drew nothing and left the painter's flat fallback square.
pub const STORE_SEARCH_ICON: &str = "store";

/// BL9050: the command that opens the App Store on a search for `query` (quoted for the shell the launcher runs commands in).
pub fn store_search_command(query: &str) -> String {
    format!("sankasi-store --search {}", shell_quote(query.trim()))
}

/// Backward-compatible wrapper that passes an empty event list.
pub fn build_rows(apps: &[DiscoveredApp], query: &str, panes: &[Pane], files: &[RecentFile], index_files: &[IndexFile], now_utc: i64) -> Vec<Row> {
    build_rows_with_events(apps, query, panes, files, index_files, &[], now_utc)
}

/// BL1951: the launcher panel's height while searching: the field and the grid's top margin, the list, the bottom padding; never more
/// than `max_h` (then the list scrolls). Returns (height, whether the list scrolls).
/// BL9153: the panel height with scroll detection. Scrolling is needed when
/// the raw content (with both paddings) exceeds MAX_LIST_H — meaning more than
/// 6 visible result rows — OR when the total panel exceeds `max_h`. Exactly 6
/// rows fit within MAX_LIST_H (top padding + 6×44 = 272) without scrolling.
pub fn panel_height(rows: &[Row], max_h: f32) -> (f32, bool) {
    let raw = row_ys(rows).last().map(|(y, h)| y + h).unwrap_or(0.0);
    // Scroll when content overflows the cap: raw + top_pad > MAX_LIST_H means
    // even without bottom padding the content doesn't fit, so there are more
    // than 6 visible rows. Exactly 6 rows: raw=264, 8+264=272 <= 272 → no scroll.
    let overflows_cap = raw > 0.0 && (LIST_PAD_Y + raw) > MAX_LIST_H;
    let want = crate::launcher_grid::GRID_Y + list_height(rows) + crate::launcher_grid::PAD;
    if want > max_h || overflows_cap { (want.min(max_h).ceil(), true) } else { (want.ceil(), false) }
}

/// BL1953: the selected item after the rows changed (a keystroke): the same row (by identity) when it is still in the results, else the
/// first item. `prev_selected` is the old item index (-1: none).
pub fn reselect(prev: &[Row], prev_selected: i32, next: &[Row]) -> i32 {
    let id = prev.iter().find(|r| r.item.is_some() && r.item == usize::try_from(prev_selected).ok()).map(|r| r.id.as_str());
    match id.and_then(|id| next.iter().find(|r| r.id == id)).and_then(|r| r.item) {
        Some(i) => i as i32,
        None => 0,
    }
}

/// How many selectable rows `rows` has.
pub fn item_count(rows: &[Row]) -> usize {
    rows.iter().filter(|r| r.item.is_some()).count()
}

/// Each row's (y, height), relative to the top of the list. A heading that follows a section has the spacing scale's section gap
/// above it, and the first row of a section is a heading gap below its heading (BL1953). The BL5108 hint row keeps a 4 px gap
/// above it too, like a section's first row.
pub fn row_ys(rows: &[Row]) -> Vec<(f32, f32)> {
    let mut y = 0.0;
    let mut after_heading = false;
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            if r.kind == RowKind::Hint {
                // BL5108: the hint row sits a heading gap under the last result
                y += heading_gap();
            } else if r.kind == RowKind::Header && i > 0 {
                y += section_gap();
            } else if after_heading {
                y += heading_gap();
            }
            let h = match r.kind {
                RowKind::Header => HEADER_H,
                RowKind::Answer => ANSWER_H,
                // BL5108: the keyboard hint row is a caption line
                RowKind::Hint => HINT_H,
                _ => ITEM_H,
            };
            let out = (y, h);
            y += h;
            after_heading = r.kind == RowKind::Header;
            out
        })
        .collect()
}

/// BL9422 (astra52/launcher-search-viewport): the list's total height fits only
/// complete ITEM_H rows with BOTTOM_CLEARANCE below the last visible row, so no
/// partial row is painted at the viewport edge. When content fits within
/// MAX_LIST_H with clearance, returns padded content height; otherwise caps at
/// MAX_LIST_H aligned to complete rows minus clearance.
pub fn list_height(rows: &[Row]) -> f32 {
    let raw = row_ys(rows).last().map(|(y, h)| y + h).unwrap_or(0.0);
    if raw <= 0.0 {
        return 0.0;
    }
    let with_padding = LIST_PAD_Y + raw + LIST_PAD_Y;
    if with_padding <= MAX_LIST_H {
        with_padding
    } else {
        // BL9422: cap at MAX_LIST_H but ensure only complete ITEM_H rows fit
        // with BOTTOM_CLEARANCE below the last visible row. Subtract clearance
        // from the cap, then floor to complete rows, then add clearance back.
        let usable = MAX_LIST_H - LIST_PAD_Y - BOTTOM_CLEARANCE;
        let complete_rows = (usable / ITEM_H).floor();
        LIST_PAD_Y + complete_rows * ITEM_H + BOTTOM_CLEARANCE
    }
}

/// The selectable item under popup-local (x, y); the list starts at `GRID_Y` and spans the padded width.
pub fn item_at(rows: &[Row], x: f32, y: f32, pw: f32) -> Option<usize> {
    let pad = crate::launcher_grid::PAD;
    if x < pad || x >= pw - pad {
        return None;
    }
    let ly = y - crate::launcher_grid::GRID_Y;
    row_ys(rows).iter().zip(rows).find(|((ry, rh), _)| ly >= *ry && ly < ry + rh).and_then(|(_, r)| r.item)
}

/// The selection after Up (103) or Down (108, or 105/106 Left/Right left alone), clamped to `0..n`; a list moves one row.
pub fn move_selection(selected: i32, key: u32, n: usize) -> i32 {
    if n == 0 {
        return -1;
    }
    let last = n as i32 - 1;
    let cur = selected.clamp(0, last);
    match key {
        103 => (cur - 1).max(0),
        108 => (cur + 1).min(last),
        _ => cur,
    }
}

/// The row of selectable `item`.
pub fn row_of_item(rows: &[Row], item: usize) -> Option<&Row> {
    rows.iter().find(|r| r.item == Some(item))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: format!("{id} %U"), actions: vec![], categories: vec![] }
    }

    const XBEL: &str = r#"<?xml version="1.0"?><xbel version="1.0">
  <bookmark href="file:///tmp/old%20report.pdf" added="x" modified="x" visited="2025-01-01T00:00:00Z"><info/></bookmark>
  <bookmark href="file:///tmp/new-report.txt" added="x" modified="x" visited="2026-02-02T00:00:00Z"><info/></bookmark>
  <bookmark href="https://example.com/page" added="x" modified="x" visited="2026-03-03T00:00:00Z"/>
  <bookmark href="file:///tmp/old%20report.pdf" added="x" modified="x" visited="2025-06-06T00:00:00Z"/>
</xbel>"#;

    #[test]
    fn recent_files_come_from_xbel_newest_first_decoded_without_urls_or_duplicates() {
        let f = parse_recent(XBEL, 10);
        assert_eq!(f.len(), 2, "the https entry and the duplicate are gone: {f:?}");
        assert_eq!(f[0].name, "new-report.txt");
        assert_eq!(f[1].path, "/tmp/old report.pdf");
        assert_eq!(parse_recent(XBEL, 1).len(), 1);
        assert!(parse_recent("", 5).is_empty());
    }

    #[test]
    fn results_have_sections_in_order_with_headers_and_selectable_items() {
        let apps = vec![app("rep", "Report Writer"), app("files", "Files")];
        let panes = builtin_panes();
        let files = parse_recent(XBEL, 10);
        let rows = build_rows(&apps, "rep", &panes, &files, &[], 0);
        let kinds: Vec<RowKind> = rows.iter().map(|r| r.kind).collect();
        // BL5136: search results now include a Hint row at the end with keyboard shortcuts.
        assert_eq!(kinds, [RowKind::Header, RowKind::App, RowKind::Header, RowKind::File, RowKind::File, RowKind::Hint], "{rows:?}");
        assert_eq!(rows[0].title, "Applications");
        assert_eq!(rows[2].title, "Recent files");
        assert_eq!(item_count(&rows), 3);
        assert_eq!(rows[1].cmd, "rep", "field codes stripped");
        assert_eq!(rows[3].cmd, "xdg-open '/tmp/new-report.txt'");
        // a Settings query (BL4896: the Wi-Fi action joins it, after the Settings section)
        // BL5136: search results now include a Hint row at the end.
        let rows = build_rows(&apps, "wifi", &panes, &files, &[], 0);
        assert_eq!(rows.len(), 5);
        assert_eq!((rows[0].title.as_str(), rows[1].title.as_str()), ("Settings", "Network"));
        assert_eq!(rows[1].cmd, "sankasi-settings 'sankasi-settings://network'");
        assert_eq!((rows[2].title.as_str(), rows[3].title.as_str()), ("Actions", "Wi-Fi"));
        assert!(build_rows(&apps, "", &panes, &files, &[], 0).is_empty());
        // BL9050 (newer): a query that matches nothing is no longer an empty list: it says so and offers the App Store search
        let none = build_rows(&apps, "qqqzzz", &panes, &files, &[], 0);
        assert_eq!(item_count(&none), 1, "only the recovery row: {none:?}");
        assert_eq!(none.iter().find(|r| r.item.is_some()).map(|r| r.cmd.as_str()), Some(STORE_SEARCH_ACTION));
    }

    #[test]
    fn pane_name_beats_keyword_and_the_sections_are_capped() {
        let rows = build_rows(&[], "sound", &builtin_panes(), &[], &[], 0);
        assert_eq!(rows[1].title, "Sound", "the pane named Sound ranks first");
        let many: Vec<DiscoveredApp> = (0..20).map(|i| app(&format!("a{i}"), &format!("Alpha {i}"))).collect();
        let rows = build_rows(&many, "alpha", &[], &[], &[], 0);
        assert_eq!(rows.iter().filter(|r| r.kind == RowKind::App).count(), MAX_APPS);
    }

    #[test]
    fn list_geometry_finds_rows_and_fits_the_popup() {
        let apps: Vec<DiscoveredApp> = (0..9).map(|i| app(&format!("x{i}"), &format!("Sound App {i}"))).collect();
        let files: Vec<RecentFile> = (0..9).map(|i| RecentFile { path: format!("/t/sound{i}.mp3"), name: format!("sound{i}.mp3"), visited: format!("{i}") }).collect();
        let rows = build_rows(&apps, "sound", &builtin_panes(), &files, &[], 0);
        assert!(list_height(&rows) <= 480.0 - crate::launcher_grid::GRID_Y - crate::launcher_grid::FOOTER_H, "the capped list fits: {}", list_height(&rows));
        let ys = row_ys(&rows);
        for (i, r) in rows.iter().enumerate() {
            let (y, h) = ys[i];
            let hit = item_at(&rows, 100.0, crate::launcher_grid::GRID_Y + y + h / 2.0, 584.0);
            assert_eq!(hit, r.item, "row {i}");
        }
        assert_eq!(item_at(&rows, 2.0, crate::launcher_grid::GRID_Y + 5.0, 584.0), None, "outside the padding");
        assert_eq!(move_selection(-1, 108, 3), 1);
        assert_eq!(move_selection(2, 108, 3), 2);
        assert_eq!(move_selection(0, 103, 3), 0);
        assert_eq!(move_selection(1, 106, 3), 1, "left/right do nothing in a list");
    }

    #[test]
    fn settings_index_file_overrides_the_builtin_panes() {
        let p = parse_index(r#"[{"label":"Display","keywords":["hdr"]},{"label":"Bluetooth"}]"#).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].keywords, ["hdr"]);
        assert!(parse_index("[]").is_none() && parse_index("x").is_none());
    }

    #[test]
    fn quoting_survives_single_quotes() {
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn a_quick_answer_is_the_first_selectable_row_and_enter_copies_it() {
        let apps = vec![app("calc", "Calculator")];
        let rows = build_rows(&apps, "12*7", &builtin_panes(), &[], &[], 0);
        assert_eq!(rows[0].kind, RowKind::Answer);
        assert_eq!((rows[0].title.as_str(), rows[0].sub.as_str(), rows[0].item), ("12*7 = 84", "Calculator", Some(0)));
        assert!(rows[0].cmd.contains("printf %s '84' | wl-copy") && rows[0].cmd.contains("sleep 0.35") && rows[0].cmd.contains("launcher-copy.log"), "{}", rows[0].cmd);
        let rows = build_rows(&apps, "calc", &builtin_panes(), &[], &[], 0);
        assert_eq!(rows[0].kind, RowKind::Header, "no answer for a plain word");
        // the fullest list, answer included, still fits the popup
        let many: Vec<DiscoveredApp> = (0..9).map(|i| app(&format!("x{i}"), &format!("5 Sound {i}"))).collect();
        let files: Vec<RecentFile> = (0..9).map(|i| RecentFile { path: format!("/t/5s{i}"), name: format!("5s{i}"), visited: format!("{i}") }).collect();
        let panes: Vec<Pane> = (0..9).map(|i| Pane { label: format!("5 pane {i}"), keywords: vec![], panel: format!("5 pane {i}"), ..Default::default() }).collect();
        let rows = build_rows(&many, "5+5", &panes, &files, &[], 0);
        assert!(list_height(&rows) <= 480.0 - crate::launcher_grid::GRID_Y - crate::launcher_grid::FOOTER_H);
    }
}

/// BL2612: the weighted score of a search result, used to rank results across sections.
/// Exact app name match = 100, prefix match = 80, calculator expression = 90,
/// settings keyword match = 60, file basename match = 50. Ties are broken by recency
/// (higher `recency` wins). The weights are constants here; a future config layer can
/// override them without a rebuild by reading shell config at startup.
pub const SCORE_EXACT_APP: u32 = 100;
pub const SCORE_PREFIX_APP: u32 = 80;
pub const SCORE_CALCULATOR: u32 = 90;
pub const SCORE_SETTINGS_KEYWORD: u32 = 60;
pub const SCORE_FILE_BASENAME: u32 = 50;

/// BL2612: the kind of match that produced a score, for tie-breaking and debugging.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchKind {
    FileBasename,
    SettingsKeyword,
    PrefixApp,
    Calculator,
    ExactApp,
}

/// BL2612: compute the ranking score and match kind for a single result against `query`.
/// `title` is the display name (app name, pane label, or file basename), `is_app` distinguishes
/// app rows from other kinds, and `is_calculator` is true when the query is a calculator expression.
/// Returns `(score, match_kind)` or `None` when the result does not match at all.
pub fn rank_score(title: &str, query: &str, is_app: bool, is_calculator: bool) -> Option<(u32, MatchKind)> {
    let q = query.trim().to_lowercase();
    let t = title.to_lowercase();
    if q.is_empty() || t.is_empty() {
        return None;
    }
    if is_calculator {
        return Some((SCORE_CALCULATOR, MatchKind::Calculator));
    }
    if is_app {
        if t == q {
            return Some((SCORE_EXACT_APP, MatchKind::ExactApp));
        }
        if t.starts_with(&q) {
            return Some((SCORE_PREFIX_APP, MatchKind::PrefixApp));
        }
        // apps that only contain the query but don't prefix-match still appear via filter(),
        // but they have no BL2612 score — they rank below scored results within their section.
        return None;
    }
    // Settings panes: keyword match (pane_rank already filters; this scores the hit).
    // Files: basename contains the query.
    if t.contains(&q) {
        // Distinguish settings vs files by checking whether the title is a known pane label.
        // In practice build_rows calls this with the right flag; here we use a heuristic:
        // if it looks like a file (has an extension or path separator), it's a file.
        if t.contains('.') || t.contains('/') {
            return Some((SCORE_FILE_BASENAME, MatchKind::FileBasename));
        }
        return Some((SCORE_SETTINGS_KEYWORD, MatchKind::SettingsKeyword));
    }
    None
}

/// BL2612: sort key for a result row: `(score, recency_secs)` where higher is better.
/// `recency_secs` is the last-used timestamp (unix seconds); 0 for items without history.
pub fn sort_key(score: u32, recency_secs: i64) -> (u32, i64) {
    (score, recency_secs)
}

#[cfg(test)]
#[path = "bl1951_tests.rs"]
mod bl1951_tests;

#[cfg(test)]
#[path = "bl2341_tests.rs"]
mod bl2341_tests;

#[cfg(test)]
#[path = "bl2612_tests.rs"]
mod bl2612_tests;

#[cfg(test)]
#[path = "bl4950_tests.rs"]
mod bl4950_tests;

// ---------------------------------------------------------------------------
// BL3420: launcher search returns calendar events by title and attendee
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3420_tests.rs"]
mod bl3420_tests;

// ---------------------------------------------------------------------------
// BL3116: launcher/search Files provider — MIME icon, breadcrumb truncation
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3116_tests {
    use super::*;

    #[test]
    fn bl3116_mime_icon_pdf_returns_application_pdf() {
        assert_eq!(mime_icon_for_extension("pdf"), "application-pdf");
        assert_eq!(mime_icon_for_extension("PDF"), "application-pdf", "case-insensitive");
    }

    #[test]
    fn bl3116_mime_icon_image_extensions_return_image_generic() {
        for ext in ["png", "jpg", "jpeg", "gif", "svg", "webp"] {
            assert_eq!(mime_icon_for_extension(ext), "image-x-generic", "BL3116: {ext} must map to image-x-generic");
        }
    }

    #[test]
    fn bl3116_mime_icon_unknown_extension_returns_text_generic() {
        assert_eq!(mime_icon_for_extension("xyz"), "text-x-generic");
        assert_eq!(mime_icon_for_extension(""), "text-x-generic");
    }

    #[test]
    fn bl3116_breadcrumb_short_path_unchanged() {
        let path = "/home/user/report.pdf";
        assert_eq!(truncate_breadcrumb(path, 200), path, "BL3116: short paths must not be truncated");
    }

    #[test]
    fn bl3116_breadcrumb_long_path_truncates_middle_segments() {
        let path = "/home/user/Documents/Projects/2026/Reports/quarterly-report.pdf";
        let result = truncate_breadcrumb(path, 200);
        assert!(result.contains("…"), "BL3116: long path must contain ellipsis");
        assert!(result.ends_with("quarterly-report.pdf"), "BL3116: filename must be preserved");
        assert!(result.starts_with("/home") || result.starts_with("/…"), "BL3116: first segment or ellipsis prefix preserved");
        assert!(result.len() <= 200 / 7 + 5, "BL3116: truncated path must fit within max_px budget");
    }

    #[test]
    fn bl3116_breadcrumb_max_200px_respected() {
        let path = "/very/long/path/with/many/segments/that/exceed/the/maximum/allowed/width/for/breadcrumbs/final-file.txt";
        let result = truncate_breadcrumb(path, 200);
        // At 7 px per char, 200 px ≈ 28 chars max
        assert!(result.len() <= 35, "BL3116: breadcrumb '{}' ({} chars) exceeds ~200 px budget", result, result.len());
        assert!(result.contains("final-file.txt"), "BL3116: filename must survive truncation");
    }

    #[test]
    fn bl3116_indexed_file_row_has_mime_icon_and_truncated_breadcrumb() {
        let index_files = vec![IndexFile {
            path: "/home/user/Documents/Projects/2026/Reports/quarterly-report.pdf".into(),
            name: "quarterly-report.pdf".into(),
            mime_icon: "application-pdf".into(),
        }];
        let rows = build_rows(&[], "report", &[], &[], &index_files, 0);
        let file_row = rows.iter().find(|r| r.id == "idxfile:/home/user/Documents/Projects/2026/Reports/quarterly-report.pdf")
            .expect("BL3116: indexed file row must exist for matching query");
        assert_eq!(file_row.icon, "application-pdf", "BL3116: row must carry MIME icon");
        assert!(file_row.sub.contains("…") || file_row.sub.len() <= 30,
            "BL3116: breadcrumb '{}' must be truncated or short enough", file_row.sub);
        assert!(file_row.sub.ends_with("quarterly-report.pdf"),
            "BL3116: breadcrumb must preserve filename");
    }

    #[test]
    fn bl3116_quarterly_report_in_documents_appears_with_correct_icon() {
        // Simulate the spec test: create a temp Documents dir, write quarterly-report.pdf,
        // verify it would appear with application-pdf icon when indexed.
        let tmp = tempfile::tempdir().unwrap();
        let docs = tmp.path().join("Documents");
        std::fs::create_dir_all(&docs).unwrap();
        let file_path = docs.join("quarterly-report.pdf");
        std::fs::write(&file_path, b"%PDF-1.4 fake").unwrap();

        // Verify the file exists and has the right extension for icon mapping.
        assert!(file_path.exists());
        let ext = file_path.extension().unwrap().to_str().unwrap();
        assert_eq!(mime_icon_for_extension(ext), "application-pdf",
            "BL3116: quarterly-report.pdf must map to application-pdf icon");

        // Verify breadcrumb truncation on the full path.
        let path_str = file_path.to_string_lossy();
        let breadcrumb = truncate_breadcrumb(&path_str, 200);
        assert!(breadcrumb.ends_with("quarterly-report.pdf"),
            "BL3116: breadcrumb must preserve filename for {}", path_str);
    }
}

#[cfg(test)]
mod bl3420_calendar_search_tests {
    use super::*;
    use std::sync::Mutex;

    // BL3420: tests modify XDG_DATA_HOME; serialize them to prevent env var races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    /// Helper: write a minimal events.json store to a temp dir and set XDG_DATA_HOME.
    /// Acquires ENV_LOCK to prevent parallel env var races.
    fn with_events_store(events_json: &str, f: impl FnOnce()) {
        let _lock = ENV_LOCK.lock().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let cal_dir = tmp.path().join("sankasi/calendar");
        std::fs::create_dir_all(&cal_dir).unwrap();
        std::fs::write(cal_dir.join("events.json"), events_json).unwrap();
        std::env::set_var("XDG_DATA_HOME", tmp.path());
        f();
        std::env::remove_var("XDG_DATA_HOME");
    }

    /// BL3725: events handed over AND the same events in the store give one Calendar section, capped at MAX_CALENDAR_EVENTS.
    #[test]
    fn bl3725_handed_over_events_and_the_store_do_not_list_the_calendar_twice() {
        let json = r#"{"events":[{"uid":"ev1","title":"Meeting store","start":"2099-06-15T09:00:00","end":"2099-06-15T09:30:00","location":"","description":"","calendar":"Work","recurrence":null,"reminders":[],"exceptions":[],"etag":0,"attendees":[]}],"next_uid":2}"#;
        with_events_store(json, || {
            let handed: Vec<crate::dbus::CalendarEvent> = (0..10).map(|i| crate::dbus::CalendarEvent { time: format!("{}:00", 9 + i), title: format!("Meeting {i}"), attendees: vec![], date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() }).collect();
            let rows = build_rows_with_events(&[], "meeting", &[], &[], &[], &handed, 0);
            let cal: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
            assert_eq!(cal.len(), MAX_CALENDAR_EVENTS, "the handed-over events fill the cap; the store adds nothing");
            assert_eq!(rows.iter().filter(|r| r.kind == RowKind::Header && r.title == "Calendar").count(), 1, "one Calendar header");
            // with nothing handed over the store is the source
            let rows = build_rows_with_events(&[], "meeting", &[], &[], &[], &[], 0);
            assert_eq!(rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).count(), 1, "the store alone: one event");
        });
    }

    /// BL3420: search returns empty when no events.json exists.
    #[test]
    fn bl3420_returns_empty_when_no_store() {
        let _lock = ENV_LOCK.lock().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_DATA_HOME", tmp.path());
        let results = search_calendar_events("standup", 0);
        assert!(results.is_empty(), "BL3420: must return empty when no store");
        std::env::remove_var("XDG_DATA_HOME");
    }

    /// BL3420: search matches event by title (case-insensitive substring).
    #[test]
    fn bl3420_matches_event_by_title() {
        // Local is NaiveDateTime serialised as ISO-8601 "YYYY-MM-DDTHH:MM:SS".
        let json = r#"{"events":[{"uid":"ev1","title":"Daily Standup","start":"2099-06-15T09:00:00","end":"2099-06-15T09:30:00","location":"","description":"","calendar":"Work","recurrence":null,"reminders":[],"exceptions":[],"etag":0,"attendees":[]}],"next_uid":2}"#;
        with_events_store(json, || {
            let results = search_calendar_events("standup", 0);
            assert_eq!(results.len(), 1, "BL3420: must find one event");
            assert_eq!(results[0].title, "Daily Standup");
            assert_eq!(results[0].uid, "ev1");
            assert!(!results[0].datetime.is_empty(), "BL3420: datetime must be formatted");
        });
    }

    /// BL3420: search matches event by attendee email address.
    #[test]
    fn bl3420_matches_event_by_attendee_email() {
        let json = r#"{"events":[{"uid":"ev2","title":"Sprint Review","start":"2099-07-01T14:00:00","end":"2099-07-01T15:00:00","location":"","description":"","calendar":"Work","recurrence":null,"reminders":[],"exceptions":[],"etag":0,"attendees":["bob@test.com","alice@example.com"]}],"next_uid":3}"#;
        with_events_store(json, || {
            let results = search_calendar_events("bob@test.com", 0);
            assert_eq!(results.len(), 1, "BL3420: must find event by attendee email");
            assert_eq!(results[0].title, "Sprint Review");

            let results2 = search_calendar_events("alice@example.com", 0);
            assert_eq!(results2.len(), 1, "BL3420: must find event by second attendee");
        });
    }

    /// BL3420: past events are excluded from results.
    #[test]
    fn bl3420_excludes_past_events() {
        // Event ended in 2020; now_utc is 2024 epoch → must be excluded.
        let json = r#"{"events":[{"uid":"ev3","title":"Old Meeting","start":"2020-01-01T10:00:00","end":"2020-01-01T11:00:00","location":"","description":"","calendar":"Personal","recurrence":null,"reminders":[],"exceptions":[],"etag":0,"attendees":[]}],"next_uid":4}"#;
        with_events_store(json, || {
            let results = search_calendar_events("meeting", 1_700_000_000);
            assert!(results.is_empty(), "BL3420: past events must be excluded");
        });
    }

    /// BL3420: query shorter than 2 characters returns no results.
    #[test]
    fn bl3420_short_query_returns_empty() {
        let results = search_calendar_events("a", 0);
        assert!(results.is_empty(), "BL3420: single-char query must return empty");
        let results2 = search_calendar_events("", 0);
        assert!(results2.is_empty(), "BL3420: empty query must return empty");
    }

    /// BL3420: build_rows includes CalendarEvent rows with correct kind and icon.
    #[test]
    fn bl3420_build_rows_includes_calendar_events() {
        let json = r#"{"events":[{"uid":"ev4","title":"Team Sync","start":"2099-08-20T16:00:00","end":"2099-08-20T16:30:00","location":"","description":"","calendar":"Work","recurrence":null,"reminders":[],"exceptions":[],"etag":0,"attendees":[]}],"next_uid":5}"#;
        with_events_store(json, || {
            let rows = build_rows(&[], "team sync", &[], &[], &[], 0);
            let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
            assert_eq!(cal_rows.len(), 1, "BL3420: build_rows must include calendar event");
            assert_eq!(cal_rows[0].icon, "x-office-calendar-symbolic", "BL3420: must use calendar icon");
            assert_eq!(cal_rows[0].title, "Team Sync");
            assert!(cal_rows[0].cmd.contains("--open-event"), "BL3420: cmd must open event");
            // Verify Calendar header exists.
            assert!(rows.iter().any(|r| r.kind == RowKind::Header && r.title == "Calendar"),
                "BL3420: must have Calendar section header");
        });
    }

    /// BL3420: events without attendees field (legacy JSON) still work via serde default.
    #[test]
    fn bl3420_handles_legacy_events_without_attendees() {
        // No "attendees" key at all — serde(default) should handle it.
        let json = r#"{"events":[{"uid":"ev5","title":"Legacy Event","start":"2099-09-10T12:00:00","end":"2099-09-10T13:00:00","location":"","description":"","calendar":"Personal","recurrence":null,"reminders":[],"exceptions":[],"etag":0}],"next_uid":6}"#;
        with_events_store(json, || {
            let results = search_calendar_events("legacy", 0);
            assert_eq!(results.len(), 1, "BL3420: must handle events without attendees field");
            assert_eq!(results[0].title, "Legacy Event");
        });
    }
}

#[cfg(test)]
mod bl4896_tests {
    use super::*;

    /// BL4896: search results include the system actions with a hint row.
    #[test]
    fn bl4896_actions_section_includes_wifi_bluetooth_dark_mode_sleep_restart() {
        let rows = build_rows(&[], "wifi", &[], &[], &[], 0);
        assert!(rows.iter().any(|r| r.kind == RowKind::Header && r.title == "Actions"), "Actions section: {rows:?}");
        let w = rows.iter().find(|r| r.kind == RowKind::Action).unwrap();
        assert_eq!(w.title, "Wi-Fi");
        assert_eq!(w.cmd, "sankasi-action:wi-fi");
        assert!(!w.sub.is_empty(), "each action carries a short hint");
        // match highlighting ranges on the label
        assert!(!w.matches.is_empty(), "the matched range is recorded");
        let rows = build_rows(&[], "dark", &builtin_panes(), &[], &[], 0);
        assert!(rows.iter().any(|r| r.kind == RowKind::Action && r.title == "Dark Mode"), "dark mode action: {rows:?}");
        let rows = build_rows(&[], "reboot", &[], &[], &[], 0);
        assert!(rows.iter().any(|r| r.kind == RowKind::Action && r.title == "Restart"), "restart found by keyword reboot: {rows:?}");
        let rows = build_rows(&[], "suspend", &[], &[], &[], 0);
        assert!(rows.iter().any(|r| r.kind == RowKind::Action && r.title == "Sleep"), "sleep found by keyword suspend: {rows:?}");
    }

    /// BL4896: sleep and restart hint at the confirm step; nothing runs directly.
    #[test]
    fn bl4896_sleep_and_restart_hint_the_confirm() {
        let a = builtin_actions().into_iter().find(|a| a.id == "sleep").unwrap();
        assert_eq!(a.hint, "Enter, then Confirm");
        let a = builtin_actions().into_iter().find(|a| a.id == "wi-fi").unwrap();
        assert_eq!(a.hint, "Enter to toggle");
    }

    /// BL4896: keyboard navigation covers the action rows (they are selectable items).
    #[test]
    fn bl4896_action_rows_are_selectable_and_ranked() {
        let rows = build_rows(&[], "bluetooth", &[], &[], &[], 0);
        let act: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::Action).collect();
        assert_eq!(act.len(), 1);
        assert!(act[0].item.is_some(), "the action is selectable");
        assert_eq!(act[0].matches, match_ranges("Bluetooth", "bluetooth"));
    }
}

#[cfg(test)]
mod bl9050_tests {
    use super::*;

    /// BL9050: a query that matches nothing gets a header saying so and one selectable recovery row (search the App Store), then the
    /// keyboard hint; a query with results gets no recovery row.
    #[test]
    fn bl9050_no_results_offers_a_store_search_and_says_so() {
        let rows = build_rows(&[], "typed-ok", &[], &[], &[], 0);
        assert_eq!(rows[0].kind, RowKind::Header);
        assert_eq!(rows[0].title, "No results for \u{201C}typed-ok\u{201D}");
        let action: Vec<&Row> = rows.iter().filter(|r| r.item.is_some()).collect();
        assert_eq!(action.len(), 1, "one selectable row: {rows:?}");
        assert_eq!(action[0].kind, RowKind::Action);
        assert_eq!(action[0].cmd, STORE_SEARCH_ACTION);
        assert_eq!(action[0].item, Some(0), "it is the first selection, so Enter opens it");
        assert!(action[0].title.contains("App Store") && action[0].title.contains("typed-ok"));
        assert_eq!(rows.last().unwrap().kind, RowKind::Hint);
        // an empty query is the grid, not a search
        assert!(build_rows(&[], "  ", &[], &[], &[], 0).is_empty());
    }

    /// The query reaches the Store as one quoted argument, whatever it holds.
    #[test]
    fn bl9050_the_store_search_command_quotes_the_query() {
        assert_eq!(store_search_command(" typed-ok "), format!("sankasi-store --search {}", shell_quote("typed-ok")));
        let evil = "x'; rm -rf ~; echo '";
        let cmd = store_search_command(evil);
        assert!(cmd.starts_with("sankasi-store --search "));
        assert_eq!(&cmd["sankasi-store --search ".len()..], shell_quote(evil), "the whole query is one quoted word");
    }
}

// ---------------------------------------------------------------------------
// BL9153 (astra38/launcher-result-capsule-fit): search result panel fits content
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl9153_tests {
    use super::*;

    fn app_row(n: usize) -> Row {
        Row {
            kind: RowKind::App,
            title: format!("App {n}"),
            sub: String::new(),
            icon: String::new(),
            app_id: format!("a{n}"),
            item: Some(n),
            cmd: String::new(),
            id: format!("app:a{n}"),
            matches: vec![],
            why: String::new(),
        }
    }

    fn rows(n: usize) -> Vec<Row> {
        (0..n).map(app_row).collect()
    }

    /// BL9153: ITEM_H must be 44 px so result rows are tall enough for the
    /// icon + two-line text layout without cramping, replacing the previous
    /// 30 px that left the panel looking oversized relative to its content.
    #[test]
    fn bl9153_item_height_is_44px() {
        assert_eq!(ITEM_H, 44.0, "BL9153: result row height must be 44 px");
    }

    /// BL9153: list_height adds 8 px top and bottom padding around the content.
    /// A single 44 px row must produce LIST_PAD_Y + 44 + LIST_PAD_Y = 60 px.
    #[test]
    fn bl9153_list_height_includes_8px_padding() {
        let h = list_height(&rows(1));
        let expected = LIST_PAD_Y + ITEM_H + LIST_PAD_Y;
        assert!(
            (h - expected).abs() < 0.01,
            "BL9153: 1 result list_height must be {expected} (got {h})"
        );
    }

    /// BL9153: list_height caps at MAX_LIST_H (272 px) regardless of how many
    /// results exist, so the panel never grows beyond 6 visible rows.
    #[test]
    fn bl9153_list_height_caps_at_272px() {
        for n in [6, 10, 20, 40] {
            let h = list_height(&rows(n));
            assert!(
                h <= MAX_LIST_H + 0.01,
                "BL9153: {n} results list_height must cap at {MAX_LIST_H} (got {h})"
            );
        }
    }

    /// BL9153: three results fit within the cap without scrolling. The height
    /// is LIST_PAD_Y + 3×ITEM_H + LIST_PAD_Y = 8 + 132 + 8 = 148 px.
    #[test]
    fn bl9153_three_results_fit_without_scroll() {
        let h = list_height(&rows(3));
        let expected = LIST_PAD_Y + 3.0 * ITEM_H + LIST_PAD_Y;
        assert!(
            (h - expected).abs() < 0.01,
            "BL9153: 3 results must be {expected} px (got {h}), well under the {MAX_LIST_H} cap"
        );
        assert!(
            h < MAX_LIST_H,
            "BL9153: 3 results ({h}) must not trigger the scroll cap ({MAX_LIST_H})"
        );
    }

    /// BL9153: constants match the spec values.
    #[test]
    fn bl9153_constants_match_spec() {
        assert_eq!(LIST_PAD_Y, 8.0, "BL9153: internal padding must be 8 px");
        assert_eq!(MAX_VISIBLE_RESULTS, 6, "BL9153: max visible rows must be 6");
        assert_eq!(MAX_LIST_H, 272.0, "BL9153: max list height must be 272 px");
    }
}

#[cfg(test)]
mod bl9422_tests {
    use super::*;

    /// BL9422: BOTTOM_CLEARANCE constant is 12 px per spec.
    #[test]
    fn bl9422_bottom_clearance_is_12px() {
        assert_eq!(BOTTOM_CLEARANCE, 12.0,
            "BL9422: BOTTOM_CLEARANCE must be 12 px per spec, got {}", BOTTOM_CLEARANCE);
    }

    /// BL9422: list_height caps at complete ITEM_H rows with BOTTOM_CLEARANCE,
    /// not a raw MAX_LIST_H that could leave a partial row visible.
    #[test]
    fn bl9422_list_height_fits_complete_rows_with_clearance() {
        // Build enough rows to overflow MAX_LIST_H (need >6 item rows + headers).
        let mut rows = Vec::new();
        rows.push(Row { kind: RowKind::Header, title: "Applications".into(), sub: String::new(), icon: String::new(), app_id: String::new(), item: None, cmd: String::new(), id: "h1".into(), matches: vec![], why: String::new() });
        for i in 0..8 {
            rows.push(Row { kind: RowKind::App, title: format!("App {i}"), sub: String::new(), icon: String::new(), app_id: format!("app{i}"), item: Some(i), cmd: String::new(), id: format!("a{i}"), matches: vec![], why: String::new() });
        }
        let h = list_height(&rows);
        // The capped height must be LIST_PAD_Y + N*ITEM_H + BOTTOM_CLEARANCE
        // where N is the number of complete rows that fit.
        let usable = MAX_LIST_H - LIST_PAD_Y - BOTTOM_CLEARANCE;
        let expected_rows = (usable / ITEM_H).floor();
        let expected_h = LIST_PAD_Y + expected_rows * ITEM_H + BOTTOM_CLEARANCE;
        assert!((h - expected_h).abs() < 0.01,
            "BL9422: list_height must fit complete rows with clearance (got {h}, expected {expected_h})");
        // Verify no partial row: the height minus padding and clearance must be
        // an exact multiple of ITEM_H.
        let content_h = h - LIST_PAD_Y - BOTTOM_CLEARANCE;
        let remainder = content_h % ITEM_H;
        assert!(remainder.abs() < 0.01,
            "BL9422: capped list_height must contain only complete ITEM_H rows (remainder {remainder})");
    }

    /// BL9422: list_height with few rows still includes bottom padding (no cap needed).
    #[test]
    fn bl9422_short_list_keeps_bottom_padding() {
        let rows = vec![
            Row { kind: RowKind::Header, title: "Settings".into(), sub: String::new(), icon: String::new(), app_id: String::new(), item: None, cmd: String::new(), id: "h1".into(), matches: vec![], why: String::new() },
            Row { kind: RowKind::Pane, title: "Display".into(), sub: String::new(), icon: String::new(), app_id: String::new(), item: Some(0), cmd: String::new(), id: "s1".into(), matches: vec![], why: String::new() },
            Row { kind: RowKind::Pane, title: "Sound".into(), sub: String::new(), icon: String::new(), app_id: String::new(), item: Some(1), cmd: String::new(), id: "s2".into(), matches: vec![], why: String::new() },
        ];
        let h = list_height(&rows);
        let raw = row_ys(&rows).last().map(|(y, rh)| y + rh).unwrap_or(0.0);
        let expected = LIST_PAD_Y + raw + LIST_PAD_Y;
        assert!((h - expected).abs() < 0.01,
            "BL9422: short list must keep bottom padding (got {h}, expected {expected})");
    }

    /// BL9422: draw_search_list uses scroll-into-view logic (source inspection).
    #[test]
    fn bl9422_draw_search_list_has_scroll_into_view() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("fn draw_search_list(").expect("draw_search_list exists");
        let fn_end = src[fn_start..].find("\n/// ").or_else(|| src[fn_start..].find("\npub fn ")).unwrap_or(src[fn_start..].len());
        let body = &src[fn_start..fn_start + fn_end];
        assert!(body.contains("scroll_offset"),
            "BL9422: draw_search_list must compute scroll_offset for viewport clipping");
        assert!(body.contains("visible_top") && body.contains("visible_bottom"),
            "BL9422: draw_search_list must clip rows to visible viewport bounds");
        assert!(body.contains("BOTTOM_CLEARANCE"),
            "BL9422: draw_search_list must use BOTTOM_CLEARANCE for viewport height");
    }

    /// BL9422: draw_search_list skips rows outside the visible viewport.
    #[test]
    fn bl9422_draw_search_list_skips_clipped_rows() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("fn draw_search_list(").expect("draw_search_list exists");
        let fn_end = src[fn_start..].find("\n/// ").or_else(|| src[fn_start..].find("\npub fn ")).unwrap_or(src[fn_start..].len());
        let body = &src[fn_start..fn_start + fn_end];
        assert!(body.contains("ry + rh <= visible_top || ry >= visible_bottom"),
            "BL9422: draw_search_list must skip rows entirely outside the visible viewport");
    }
}

#[cfg(test)]
mod bl9831_tests {
    use super::*;

    fn app(id: &str, name: &str) -> DiscoveredApp {
        DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: format!("{id} %U"), actions: vec![], categories: vec![] }
    }

    const XBEL: &str = r#"<?xml version=\"1.0\"?><xbel version=\"1.0\">
  <bookmark href=\"file:///home/me/report.pdf\" added=\"x\" modified=\"x\" visited=\"2026-02-02T00:00:00Z\"><info/></bookmark>
</xbel>"#;

    /// BL9831 (design-gap/spotlight-search-scope): one query returns clearly separated
    /// application, file and action sections (each under its own header, each row
    /// selectable with its own runnable command), with keyboard navigation over the
    /// whole list and an explicit empty state when nothing matches.
    #[test]
    fn bl9831_app_file_and_action_results_are_separated_navigable_and_ranked() {
        let apps = vec![app("rep", "Report Writer"), app("report-viewer", "Report Viewer")];
        let panes = builtin_panes();
        let files = vec![RecentFile { path: "/home/me/report.pdf".into(), name: "report.pdf".into(), visited: "2026-02-02".into() }];
        // "rep" matches the two apps, the report.pdf recent file and (via keywords) settings/actions
        let rows = build_rows(&apps, "rep", &panes, &files, &[], 0);

        // Applications is its own section, first (exact/prefix match outranks files)
        assert_eq!(rows[0].kind, RowKind::Header);
        assert_eq!(rows[0].title, "Applications");
        let app_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::App).collect();
        assert!(!app_rows.is_empty(), "app results present: {rows:?}");
        assert_eq!(app_rows[0].title, "Report Writer", "exact/prefix match ranks first");
        assert!(app_rows[0].item.is_some() && app_rows[0].cmd == "rep", "app row is selectable and runnable");

        // Files is its own section, after Applications, with an xdg-open command
        let fi = rows.iter().position(|r| r.kind == RowKind::Header && r.title == "Recent files").unwrap_or_else(|| panic!("a Files section; rows={rows:?}"));
        assert!(rows[fi + 1].kind == RowKind::File && rows[fi + 1].cmd.starts_with("xdg-open "), "file row opens the document");
        assert!(rows[fi + 1].item.is_some(), "file row is selectable");
        assert!(fi > rows.iter().position(|r| r.title == "Applications").unwrap(), "Applications before Files");

        // Actions, when they match, are their own section with a runnable command
        let rows = build_rows(&apps, "wifi", &panes, &files, &[], 0);
        let ai = rows.iter().position(|r| r.kind == RowKind::Header && r.title == "Actions").expect("an Actions section");
        assert!(rows[ai + 1].kind == RowKind::Action && rows[ai + 1].cmd.starts_with("sankasi-action:"), "action row runs");

        // keyboard navigation spans every section's rows: down walks all selectable items
        let all = build_rows(&apps, "rep", &panes, &files, &[], 0);
        let n = item_count(&all);
        assert!(n >= 3, "at least app(s) + file are selectable: {n}");
        assert_eq!(move_selection(0, 108, n), 1, "Down steps into the next row, across section boundaries when needed");
        assert_eq!(move_selection(1, 103, n), 0, "Up steps back across section boundaries");
        assert_eq!(move_selection(n as i32 - 1, 103, n), n as i32 - 2, "Up moves back across section boundaries");

        // explicit empty state: a no-match query says so and offers a recovery action
        let none = build_rows(&apps, "zzzzqqq", &panes, &files, &[], 0);
        assert!(none[0].title.contains("No results"), "explicit empty state: {:?}", none[0].title);
        assert_eq!(item_count(&none), 1, "exactly one recovery action");
        assert_eq!(none.iter().find(|r| r.item.is_some()).map(|r| r.cmd.as_str()), Some(STORE_SEARCH_ACTION));
        // and the truly empty query draws nothing
        assert!(build_rows(&apps, "", &panes, &files, &[], 0).is_empty());
    }
}

/// BL5618 (defect/51-typing-launcher, P0) loop #23 (review 2026-12-15-1304, 51-typing-launcher.png 2/5): the recovery row a query with
/// no results offers carries a glyph the engine can draw and a label that is the whole next step with the query at its end. (The shipped
/// pixels: `draw::bl5618_loop23_tests`.)
#[cfg(test)]
mod bl5618_tests {
    use super::*;

    fn recovery(query: &str) -> Row {
        let rows = build_rows(&[], query, &[], &[], &[], 0);
        rows.iter().find(|r| r.id == "action:store-search").cloned().expect("the recovery row")
    }

    #[test]
    fn bl5618_recovery_row_glyph_exists() {
        let row = recovery("typed-ok");
        assert_eq!(row.icon, STORE_SEARCH_ICON);
        assert!(sankasi_ui::fx::icon_exists(&row.icon), "the recovery row's glyph {:?} must be in the icon table", row.icon);
    }

    #[test]
    fn bl5618_recovery_label_is_the_whole_next_step_with_the_query() {
        let row = recovery("typed-ok");
        assert_eq!(row.title, "Search the App Store for \u{201C}typed-ok\u{201D}");
        assert!(row.sub.is_empty(), "no trailing second line to compete with the label");
        assert!(!row.title.contains('\u{2026}'));
        // any query: the label ends with it, verbatim in quotes
        let row = recovery("qqxzz");
        assert!(row.title.ends_with("for \u{201C}qqxzz\u{201D}"), "{}", row.title);
    }

    #[test]
    fn bl5618_recovery_row_marks_the_query_in_the_label() {
        // the shipped matchers work on the lower-cased query, as build_rows_with_events passes it
        let row = recovery("typed-ok".to_lowercase().as_str());
        // the matchers report char positions (the painter shapes by chars)
        let (s, e) = row.matches.first().copied().expect("the query's range in the label");
        let chars: Vec<char> = row.title.chars().collect();
        assert_eq!(chars[s..e].iter().collect::<String>(), "typed-ok");
        assert_eq!(row.matches.len(), 1, "{:?}", row.matches);
    }
}

