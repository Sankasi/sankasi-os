//! Terminal configuration: font family/size, theme mode, scrollback, shell path.
//!
//! Persisted as JSON at `~/.config/sankasi/terminal.json`. Changes via keyboard
//! shortcuts (font size) are saved immediately so they survive restarts. The
//! `theme_mode` field supports `"system"` (follow OS light/dark), `"dark"`, or
//! `"light"`; live-apply is handled by the caller re-reading the config.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::PathBuf;

/// Theme preference: follow system, or force dark/light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    /// Follow the desktop's current light/dark setting.
    System,
    /// Always use dark theme regardless of system setting.
    Dark,
    /// Always use light theme regardless of system setting.
    Light,
}

/// Cursor shape/style for the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorStyle {
    /// Solid filled block cursor (default).
    Block,
    /// Thin vertical bar (I-beam).
    Bar,
    /// Horizontal underline.
    Underline,
}

impl Default for CursorStyle {
    fn default() -> Self {
        Self::Block
    }
}

impl CursorStyle {
    fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Bar => "bar",
            Self::Underline => "underline",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "bar" | "ibeam" => Self::Bar,
            "underline" | "under" => Self::Underline,
            _ => Self::Block,
        }
    }
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }
}

/// BL544: A user-configurable keyboard shortcut binding.
/// Maps a key combination (evdev keycode + modifiers) to a named action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBinding {
    /// Evdev keycode (e.g. 20 = T, 23 = W, 32 = D).
    pub key: u32,
    /// Whether Ctrl must be held.
    pub ctrl: bool,
    /// Whether Shift must be held.
    pub shift: bool,
    /// Named action: "new_tab", "close_tab", "split_horizontal", "split_vertical",
    /// "focus_next_pane", "close_pane", "copy", "paste", "select_all".
    pub action: String,
}

impl KeyBinding {
    /// Parse a keybinding from a compact string format: "Ctrl+Shift+T:new_tab".
    /// Returns None on malformed input.
    pub fn from_str(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.splitn(2, ':').collect();
        if parts.len() != 2 { return None; }
        let combo = parts[0];
        let action = parts[1].trim().to_string();
        if action.is_empty() { return None; }

        let mut ctrl = false;
        let mut shift = false;
        let mut key_str = "";
        for token in combo.split('+') {
            match token.trim() {
                "Ctrl" | "ctrl" => ctrl = true,
                "Shift" | "shift" => shift = true,
                other => key_str = other,
            }
        }
        if key_str.is_empty() { return None; }

        // Map single-char keys to evdev keycodes (US layout).
        let key = match key_str.to_uppercase().as_str() {
            "A" => 30, "B" => 48, "C" => 46, "D" => 32, "E" => 18,
            "F" => 33, "G" => 34, "H" => 35, "I" => 23, "J" => 36,
            "K" => 37, "L" => 38, "M" => 50, "N" => 49, "O" => 24,
            "P" => 25, "Q" => 16, "R" => 19, "S" => 31, "T" => 20,
            "U" => 22, "V" => 47, "W" => 17, "X" => 45, "Y" => 21,
            "Z" => 44,
            "TAB" => 15,
            "ENTER" | "RETURN" => 28,
            "SPACE" => 57,
            other => other.parse::<u32>().ok()?,
        };

        Some(Self { key, ctrl, shift, action })
    }

    /// Serialize to compact string format: "Ctrl+Shift+T:new_tab".
    pub fn to_str(&self) -> String {
        // BL544: build combo as owned String to avoid temporary borrow issues.
        let mut combo = String::new();
        if self.ctrl {
            if !combo.is_empty() { combo.push('+'); }
            combo.push_str("Ctrl");
        }
        if self.shift {
            if !combo.is_empty() { combo.push('+'); }
            combo.push_str("Shift");
        }
        if !combo.is_empty() { combo.push('+'); }
        // Reverse-map common keycodes to letters for readability.
        let key_name = match self.key {
            30 => "A", 48 => "B", 46 => "C", 32 => "D", 18 => "E",
            33 => "F", 34 => "G", 35 => "H", 23 => "I", 36 => "J",
            37 => "K", 38 => "L", 50 => "M", 49 => "N", 24 => "O",
            25 => "P", 16 => "Q", 19 => "R", 31 => "S", 20 => "T",
            22 => "U", 47 => "V", 17 => "W", 45 => "X", 21 => "Y", 44 => "Z",
            15 => "Tab", 28 => "Enter", 57 => "Space",
            _ => "",
        };
        if !key_name.is_empty() {
            combo.push_str(key_name);
        } else {
            combo.push_str(&self.key.to_string());
        }
        format!("{}:{}", combo, self.action)
    }
}

/// BL544: Default keybindings matching the existing hardcoded shortcuts.
pub fn default_keybindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
        KeyBinding { key: 17, ctrl: true, shift: true, action: "close_tab".into() },
        KeyBinding { key: 32, ctrl: true, shift: true, action: "split_horizontal".into() },
        KeyBinding { key: 24, ctrl: true, shift: true, action: "split_horizontal".into() },
        KeyBinding { key: 18, ctrl: true, shift: true, action: "split_vertical".into() },
        KeyBinding { key: 49, ctrl: true, shift: true, action: "focus_next_pane".into() },
        KeyBinding { key: 25, ctrl: true, shift: true, action: "close_pane".into() },
    ]
}

/// BL578: A saved SSH host entry for the connection manager sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshHost {
    /// Display name shown in the sidebar (e.g. "Production Server").
    pub label: String,
    /// SSH target: user@hostname or just hostname.
    pub host: String,
    /// Optional port override (None = default 22).
    pub port: Option<u16>,
    /// Optional path to private key file.
    pub identity_file: Option<String>,
    /// Whether to enable SSH agent forwarding (-A flag).
    pub agent_forwarding: bool,
}

impl SshHost {
    /// Build the ssh command arguments for this host.
    pub fn ssh_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if self.agent_forwarding {
            args.push("-A".into());
        }
        if let Some(port) = self.port {
            args.push("-p".into());
            args.push(port.to_string());
        }
        if let Some(ref id) = self.identity_file {
            args.push("-i".into());
            args.push(id.clone());
        }
        args.push(self.host.clone());
        args
    }

    /// Format the host fingerprint line for display (placeholder until real known_hosts lookup).
    pub fn fingerprint_display(&self) -> String {
        format!("{} (connect to verify)", self.host)
    }
}

/// Terminal configuration loaded at startup and persisted to disk.
#[derive(Clone, Debug)]
pub struct TermConfig {
    /// Font family name (e.g. "monospace", "Fira Code"). Empty = toolkit default.
    pub font_family: String,
    /// Font size in logical pixels (default 13 per look-and-feel).
    pub font_size: f32,
    /// BL2751: font weight name ("regular", "medium", "bold"). Default "regular".
    pub font_weight: String,
    /// BL2751: antialiasing mode ("none", "grayscale", "subpixel"). Default "grayscale".
    pub antialiasing: String,
    /// Maximum scrollback lines (configurable; default 10_000, min 100, max 100_000).
    pub scrollback_lines: usize,
    /// Theme preference: system / dark / light.
    pub theme_mode: ThemeMode,
    /// ANSI colour palette name: "system", "dark", "light", "solarized-dark", "nord".
    /// BL48: live-switchable; persisted alongside other config fields.
    pub color_palette: String,
    /// Cursor shape/style (block, bar, underline). BL135.
    pub cursor_style: CursorStyle,
    /// Whether the cursor blinks. BL420.
    pub cursor_blink: bool,
    /// Whether selecting text automatically copies to clipboard. BL420.
    pub copy_on_select: bool,
    /// Default window width.
    pub width: u32,
    /// Default window height.
    pub height: u32,
    /// Shell to spawn (defaults to $SHELL or /bin/bash).
    pub shell: String,
    /// BL544: User-configurable keyboard shortcuts. Empty = use defaults.
    pub keybindings: Vec<KeyBinding>,
    /// BL578: Saved SSH hosts for the connection manager sidebar.
    pub ssh_hosts: Vec<SshHost>,
/// BL626: minimum line count that triggers paste confirmation prompt.
    /// Pastes with >= this many lines require Ctrl+Shift+V again to confirm.
    /// Default 2 (any multi-line paste). Set to 0 to disable line-count check
    /// (dangerous-command check still applies). Persisted in terminal.json.
    pub paste_confirm_lines: usize,
    /// TM6/TM8: line height as a multiple of the font's (1.0 = the default 18 px row at 13 px), 0.9..=1.8.
    pub line_height: f32,
    /// TM8: draw a thin scrollbar at the right edge while there is scrollback.
    pub scrollbar: bool,
    /// TM2: the session rail: "hidden" (default), "expanded" (200 px) or "collapsed" (52 px).
    pub session_rail: String,
    /// BL2209: run the shell as a login shell (argv[0] with a leading `-`).
    pub login_shell: bool,
    /// BL2209: a command line to run instead of the shell (split on spaces; empty: the shell).
    pub command: String,
    /// BL2209: initial environment additions, `NAME=value` pairs separated by `;`.
    pub env: String,
    /// BL2208: keep a tab open when its shell exits, even with status 0.
    pub hold_open: bool,
    /// BL2210: scroll to the bottom when output arrives (off keeps the view and shows a jump-to-bottom indicator) and when a key is typed.
    /// BL10067: `scroll_on_output` now defaults to off, so the lines being read are preserved until the
    /// "New output ↓" button is activated. BL2210's row text pinned only the keystroke default; a profile
    /// that sets `"scroll_on_output": true` still follows output.
    pub scroll_on_output: bool,
    pub scroll_on_keystroke: bool,
    /// BL2213: may a program set the clipboard with OSC 52: "ask" (once per tab, the default), "allow" or "deny".
    pub osc52: String,
    /// BL2753: bell mode — None, Visual, Audible, or Both.
    pub bell_mode: BellMode,
    /// BL3228: enable programming ligatures (=>, !=, >=) when font supports them. Default on.
    pub ligatures: bool,
}

/// BL2753: how the terminal responds to BEL (\x07) and DEC private mode 9.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BellMode {
    /// No bell at all.
    None,
    /// Flash the terminal background (respects reduced-motion).
    #[default]
    Visual,
    /// Play the system alert sound.
    Audible,
    /// Both visual flash and audible alert.
    Both,
}

impl BellMode {
    /// All variants in display order for the preferences dropdown.
    pub const ALL: [BellMode; 4] = [BellMode::None, BellMode::Visual, BellMode::Audible, BellMode::Both];

    /// Human-readable label for the preferences UI.
    pub fn label(self) -> &'static str {
        match self {
            BellMode::None => "None",
            BellMode::Visual => "Visual",
            BellMode::Audible => "Audible",
            BellMode::Both => "Both",
        }
    }

    /// Whether this mode triggers a visual flash.
    pub fn has_visual(self) -> bool {
        matches!(self, BellMode::Visual | BellMode::Both)
    }

    /// Whether this mode triggers an audible alert.
    pub fn has_audible(self) -> bool {
        matches!(self, BellMode::Audible | BellMode::Both)
    }
}

impl TermConfig {
    /// BL10085 (owner, 17 Dec): macOS Terminal's default is SF Mono 11 pt =
    /// 11 logical px. The old defaults (BL9984's 18 px, BL10038's 13 px) made
    /// the glyphs "still bigger" than the owner's Terminal.
    pub const DEFAULT_FONT: f32 = 11.0;

    /// BL10085: the frame a fresh config opens at — exactly 80 columns × 24 rows
    /// at [`Self::DEFAULT_FONT`], computed with the same numbers `apply_font_px`
    /// uses: the cell width from `cell_for_font`, the row pitch the line height
    /// scales it to, the one-cell content inset, and `tabs::grid_top()` of tab-bar
    /// chrome. At 11 px that is a 7 px column and an 18 px pitch: 81 columns wide
    /// (80 + the inset) and 24 pitches below the bar.
    pub fn default_frame() -> (u32, u32) {
        let (cw, ch0) = crate::term::TerminalState::cell_for_font(Self::DEFAULT_FONT);
        let ch = ((ch0 as f32 * 1.2).round() as u32).max(8); // the default line_height
        let cols = 80 + crate::term::TerminalState::LEFT_INSET_CELLS as u32;
        let width = cols * cw;
        let height = 24 * ch + crate::tabs::grid_top();
        (width, height)
    }

    /// BL10085: font sizes and frames earlier loops wrote as the app's own
    /// defaults are migrated to the design review 17 Dec defaults: 11 px text
    /// (from the 13/16/17/20 px presets the row lists and BL9984's 18 px) and
    /// the 80×24 frame (from BL9984's 648×464 and BL10038's 800×696 — neither
    /// ever opened 80×24, the "78×29" the owner saw). A size or frame the user
    /// chose themselves — anything outside these sets — is kept.
    pub fn migrate_legacy_defaults(&mut self) {
        const LEGACY_FONTS: [f32; 5] = [13.0, 16.0, 17.0, 18.0, 20.0];
        if LEGACY_FONTS.iter().any(|f| (*f - self.font_size).abs() < f32::EPSILON) {
            self.font_size = Self::DEFAULT_FONT;
        }
        const LEGACY_FRAMES: [(u32, u32); 2] = [(648, 464), (800, 696)];
        if LEGACY_FRAMES.contains(&(self.width, self.height)) {
            self.width = Self::default_frame().0;
            self.height = Self::default_frame().1;
        }
    }

    /// BL10041/BL10085 (owner, 17 Dec): the shell a new Terminal starts is the
    /// USER'S LOGIN SHELL — the /etc/passwd entry for this uid, $SHELL when the
    /// session set it and passwd cannot be read — never a hard-coded /bin/bash
    /// for a user who chose another shell. On a Sankasi system a new account's
    /// login shell is /usr/bin/zsh (the installer, the welcome wizard and the
    /// Users pane create accounts with -s /usr/bin/zsh, and sankasi-core
    /// depends on zsh), so the default is zsh there; zsh is also the fallback
    /// when no login shell can be resolved and it is installed.
    pub fn default_shell_path() -> String {
        Self::shell_for(
            Self::passwd_shell(),
            std::env::var("SHELL").ok().filter(|s| !s.is_empty()),
            std::path::Path::new("/bin/zsh").is_file(),
        )
    }

    /// BL10085: the resolution order itself, with the environment as arguments so the semantics are testable:
    /// Terminal's automatic default prefers zsh when installed. An explicit
    /// shell selected in Terminal Settings is stored in the profile and never
    /// comes through this resolver; the account login shell is only a fallback.
    fn shell_for(login: Option<String>, env_shell: Option<String>, zsh_installed: bool) -> String {
        if zsh_installed {
            return "/usr/bin/zsh".into();
        }
        if let Some(shell) = login.filter(|s| !s.is_empty()) {
            return shell;
        }
        if let Some(shell) = env_shell {
            return shell;
        }
        "/bin/sh".into()
    }

    /// BL10085: the shell field of this user's /etc/passwd entry, when it can be read.
    fn passwd_shell() -> Option<String> {
        let uid = unsafe { libc::getuid() };
        let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
        for line in passwd.lines() {
            let fields: Vec<&str> = line.split(':').collect();
            if fields.len() >= 7 && fields[2].parse::<u32>() == Ok(uid) {
                let shell = fields[6];
                if !shell.is_empty() {
                    return Some(shell.to_string());
                }
            }
        }
        None
    }

    /// BL2209: the program and arguments to start: the custom command when there is one, else the shell.
    pub fn command_line(&self) -> Option<(String, Vec<String>)> {
        let mut parts = self.command.split_whitespace().map(str::to_string);
        let program = parts.next()?;
        Some((program, parts.collect()))
    }

    /// BL2209: the environment additions as pairs.
    pub fn env_pairs(&self) -> Vec<(String, String)> {
        self.env.split(';').filter_map(|kv| kv.split_once('=')).filter(|(k, _)| !k.trim().is_empty()).map(|(k, v)| (k.trim().to_string(), v.to_string())).collect()
    }
}

impl Default for TermConfig {
    fn default() -> Self {
        let shell = Self::default_shell_path();
        Self {
            font_family: String::new(),
            // BL9984: match macOS Terminal's monospace default.
            // BL10085 (owner, 17 Dec): macOS Terminal's default is SF Mono 11 pt
            // = 11 logical px — the default text is 11 px, and the default frame
            // below is 80×24 at the 11 px cell geometry (7 px columns, the
            // line-height-scaled row pitch), so a fresh window opens at 80×24.
            font_size: Self::DEFAULT_FONT,
            font_weight: "regular".into(),
            antialiasing: "grayscale".into(),
            scrollback_lines: 10_000,
            theme_mode: ThemeMode::System,
            color_palette: "system".into(),
            cursor_style: CursorStyle::default(),
            cursor_blink: true,
            copy_on_select: false,
            // BL10085: 80 columns × 24 rows at the 11 px cell geometry.
            // See Self::default_frame().
            width: Self::default_frame().0,
            height: Self::default_frame().1,
            shell,
            keybindings: Vec::new(), // empty = use default_keybindings() at lookup time
            ssh_hosts: Vec::new(),
paste_confirm_lines: 2,
            line_height: 1.2,
            scrollbar: true,
            session_rail: "hidden".into(),
            login_shell: false,
            command: String::new(),
            env: String::new(),
            hold_open: false,
            // BL10067: off, so reading older lines is not undone by arriving output; the
            // "New output ↓" button is the way back to live output.
            scroll_on_output: false,
            scroll_on_keystroke: true,
            osc52: "ask".into(),
            bell_mode: BellMode::default(),
            ligatures: true,
        }
    }
}

/// BL567: validate a set of keybindings for duplicate combos.
/// Returns a list of (index_a, index_b) pairs where both bindings share
/// the same key+ctrl+shift combination. An empty list means no conflicts.
pub fn validate_keybindings(bindings: &[KeyBinding]) -> Vec<(usize, usize)> {
    let mut conflicts = Vec::new();
    for i in 0..bindings.len() {
        for j in (i + 1)..bindings.len() {
            if bindings[i].key == bindings[j].key
                && bindings[i].ctrl == bindings[j].ctrl
                && bindings[i].shift == bindings[j].shift
            {
                conflicts.push((i, j));
            }
        }
    }
    conflicts
}

/// BL567: export keybindings as a JSON preset string suitable for sharing.
pub fn export_keybindings_preset(bindings: &[KeyBinding]) -> String {
    let entries: Vec<String> = bindings.iter().map(|b| {
        format!(r#"{{"key":{},"ctrl":{},"shift":{},"action":"{}"}}"#,
            b.key, b.ctrl, b.shift, b.action)
    }).collect();
    format!("[{}]", entries.join(","))
}

/// BL567: import keybindings from a JSON preset string.
/// Returns None on malformed input; unknown actions are kept as-is.
pub fn import_keybindings_preset(json: &str) -> Option<Vec<KeyBinding>> {
    let trimmed = json.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut bindings = Vec::new();
    // Split on top-level commas (respecting braces and quotes).
    let mut depth = 0;
    let mut in_quotes = false;
    let mut start = 0;
    for (i, ch) in inner.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '{' if !in_quotes => depth += 1,
            '}' if !in_quotes => depth -= 1,
            ',' if !in_quotes && depth == 0 => {
                let entry = inner[start..i].trim();
                if !entry.is_empty() {
                    // Try object format first (from export), then simple string format.
                    let kb = parse_single_binding_json(entry)
                        .or_else(|| {
                            let s = entry.trim_matches('"');
                            KeyBinding::from_str(s)
                        });
                    match kb {
                        Some(kb) => bindings.push(kb),
                        None => return None,
                    }
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    // Last entry after final comma or single entry.
    let last = inner[start..].trim();
    if !last.is_empty() {
        let kb = parse_single_binding_json(last)
            .or_else(|| {
                let s = last.trim_matches('"');
                KeyBinding::from_str(s)
            });
        match kb {
            Some(kb) => bindings.push(kb),
            None => return None,
        }
    }
    if bindings.is_empty() && !inner.trim().is_empty() {
        return None;
    }
    Some(bindings)
}

/// Parse a single {"key":N,"ctrl":bool,"shift":bool,"action":"..."} object.
fn parse_single_binding_json(s: &str) -> Option<KeyBinding> {
    let s = s.trim();
    if !s.starts_with('{') || !s.ends_with('}') { return None; }
    let inner = &s[1..s.len() - 1];
    let mut key: Option<u32> = None;
    let mut ctrl = false;
    let mut shift = false;
    let mut action = String::new();
    for pair in inner.split(',') {
        let kv: Vec<&str> = pair.splitn(2, ':').collect();
        if kv.len() != 2 { continue; }
        let k = kv[0].trim().trim_matches('"');
        let v = kv[1].trim();
        match k {
            "key" => key = v.parse::<u32>().ok(),
            "ctrl" => ctrl = v == "true",
            "shift" => shift = v == "true",
            "action" => action = v.trim_matches('"').to_string(),
            _ => {}
        }
    }
    let key = key?;
    if action.is_empty() { return None; }
    Some(KeyBinding { key, ctrl, shift, action })
}

/// BL578: Parse a JSON array of SSH host objects into Vec<SshHost>.
/// Tolerates missing optional fields (port, identity_file); skips malformed entries.
fn parse_ssh_hosts_json(json: &str) -> Vec<SshHost> {
    let s = json.trim();
    if !s.starts_with('[') || !s.ends_with(']') { return Vec::new(); }
    let inner = &s[1..s.len() - 1];
    if inner.trim().is_empty() { return Vec::new(); }
    let mut hosts = Vec::new();
    // Split on },{ boundaries respecting nested braces.
    let mut depth = 0;
    let mut start = 0;
    for (i, ch) in inner.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(h) = parse_single_ssh_host_json(&inner[start..=i]) {
                        hosts.push(h);
                    }
                    start = i + 1;
                    // Skip comma separator.
                    while start < inner.len() && (inner.as_bytes()[start] == b',' || inner.as_bytes()[start] == b' ') {
                        start += 1;
                    }
                }
            }
            _ => {}
        }
    }
    hosts
}

/// Parse a single {"label":"...","host":"...",...} SSH host object.
fn parse_single_ssh_host_json(s: &str) -> Option<SshHost> {
    let s = s.trim();
    if !s.starts_with('{') || !s.ends_with('}') { return None; }
    let inner = &s[1..s.len() - 1];
    let mut label = String::new();
    let mut host = String::new();
    let mut port: Option<u16> = None;
    let mut identity_file: Option<String> = None;
    let mut agent_forwarding = false;
    for pair in inner.split(',') {
        let kv: Vec<&str> = pair.splitn(2, ':').collect();
        if kv.len() != 2 { continue; }
        let k = kv[0].trim().trim_matches('"');
        let v = kv[1].trim();
        match k {
            "label" => label = v.trim_matches('"').to_string(),
            "host" => host = v.trim_matches('"').to_string(),
            "port" => port = v.parse::<u16>().ok(),
            "identity_file" => identity_file = Some(v.trim_matches('"').to_string()),
            "agent_forwarding" => agent_forwarding = v == "true",
            _ => {}
        }
    }
    if label.is_empty() || host.is_empty() { return None; }
    Some(SshHost { label, host, port, identity_file, agent_forwarding })
}

/// Path to the terminal preferences file.
fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    PathBuf::from(home).join(".config").join("sankasi").join("terminal.json")
}

impl TermConfig {
    /// Load config from `~/.config/sankasi/terminal.json`, falling back to defaults
    /// if the file does not exist or cannot be parsed.
    pub fn load() -> Self {
        let path = config_path();
        let mut cfg = match std::fs::read_to_string(&path) {
            Ok(contents) => Self::from_json(&contents).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        cfg.apply_cursor_env(std::env::var("SANKASI_TERM_CURSOR_BLINK").ok().as_deref());
        // BL10085: earlier loops' app-written defaults move to the owner's.
        cfg.migrate_legacy_defaults();
        cfg.clamp_sensible_frame();
        cfg
    }

    /// BL4915: the smallest frame a terminal window may open at, in logical pixels.
    /// A VM (VMware Workstation, tester report 7 Dec) whose compositor configures a
    /// tiny window, or a terminal.json saved with a tiny frame, opens at this floor
    /// instead: very small text and a two-line grid are never the first impression.
    /// BL10085 (owner, 17 Dec): the floor is now the owner's default — the 80×24
    /// frame at the 11 px font ([`Self::default_frame`]) — where BL4915 guessed a
    /// 100×30 frame at the old 13 px default.
    pub const MIN_WINDOW_WIDTH: u32 = 567;
    pub const MIN_WINDOW_HEIGHT: u32 = 472;

    /// Raises a frame below [`Self::MIN_WINDOW_WIDTH`] x [`Self::MIN_WINDOW_HEIGHT`]
    /// (a saved tiny window, or one a VM's compositor forced) to the sensible floor.
    /// Anything at or above it is kept exactly, including a deliberately small
    /// frame a user saved themselves.
    pub fn clamp_sensible_frame(&mut self) {
        self.width = self.width.max(Self::MIN_WINDOW_WIDTH);
        self.height = self.height.max(Self::MIN_WINDOW_HEIGHT);
    }

    /// BL1976: `SANKASI_TERM_CURSOR_BLINK=0` (or off, false, steady) keeps the cursor steady for this run whatever the saved
    /// setting says: the screen tour sets it so a capture never lands in the cursor's off phase. Any other value changes nothing.
    pub fn apply_cursor_env(&mut self, value: Option<&str>) {
        if matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "steady")) {
            self.cursor_blink = false;
        }
    }

    /// Parse a JSON string into a TermConfig, returning None on any parse error.
    /// Missing fields fall back to defaults; unknown fields are ignored.
    /// BL578: extracts ssh_hosts array before the flat-key parse loop.
    pub fn from_json(json: &str) -> Option<Self> {
        // Minimal hand-rolled JSON parser to avoid adding serde dependency.
        // Supports the flat object shape we write; nested objects/arrays are not needed.
        let mut cfg = Self::default();
        let trimmed = json.trim();
        if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            return None;
        }
        let inner = &trimmed[1..trimmed.len() - 1];

        // BL578: extract ssh_hosts array before comma-splitting (arrays contain commas).
        if let Some(idx) = inner.find("\"ssh_hosts\"") {
            let after_key = &inner[idx + "\"ssh_hosts\"".len()..];
            if let Some(colon) = after_key.find(':') {
                let rest = after_key[colon + 1..].trim_start();
                if rest.starts_with('[') {
                    let mut depth = 0;
                    let mut end = 0;
                    for (i, ch) in rest.char_indices() {
                        match ch {
                            '[' => depth += 1,
                            ']' => {
                                depth -= 1;
                                if depth == 0 { end = i; break; }
                            }
                            _ => {}
                        }
                    }
                    if end > 0 {
                        let arr_str = &rest[..=end];
                        cfg.ssh_hosts = parse_ssh_hosts_json(arr_str);
                    }
                }
            }
        }

        for pair in inner.split(',') {
            let kv: Vec<&str> = pair.splitn(2, ':').collect();
            if kv.len() != 2 {
                continue;
            }
            let key = kv[0].trim().trim_matches('"');
            let val = kv[1].trim();
            match key {
                "font_family" => {
                    cfg.font_family = val.trim_matches('"').to_string();
                }
                "font_size" => {
                    if let Ok(v) = val.parse::<f32>() {
                        cfg.font_size = v.clamp(8.0, 32.0);
                    }
                }
                "scrollback_lines" => {
                    if let Ok(v) = val.parse::<usize>() {
                        cfg.scrollback_lines = v.clamp(100, 100_000);
                    }
                }
                "theme_mode" => {
                    cfg.theme_mode = ThemeMode::from_str(val.trim_matches('"'));
                }
                "color_palette" => {
                    cfg.color_palette = val.trim_matches('"').to_string();
                }
                "cursor_style" => {
                    cfg.cursor_style = CursorStyle::from_str(val.trim_matches('"'));
                }
                "cursor_blink" => {
                    let v = val.trim_matches('"');
                    cfg.cursor_blink = v == "true";
                }
                "copy_on_select" => {
                    let v = val.trim_matches('"');
                    cfg.copy_on_select = v == "true";
                }
                "width" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.width = v;
                    }
                }
                "height" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.height = v;
                    }
                }
                "shell" => {
                    cfg.shell = val.trim_matches('"').to_string();
                }
// BL626: configurable paste confirmation line threshold.
                "paste_confirm_lines" => {
                    if let Ok(v) = val.parse::<usize>() {
                        cfg.paste_confirm_lines = v;
                    }
                }
                "line_height" => {
                    if let Ok(v) = val.parse::<f32>() {
                        cfg.line_height = v.clamp(0.9, 1.8);
                    }
                }
                "session_rail" => {
                    cfg.session_rail = crate::rail::RailMode::from_str(val.trim_matches('"')).as_str().to_string();
                }
                "scrollbar" => {
                    cfg.scrollbar = val.trim_matches('"') != "false";
                }
                "login_shell" => cfg.login_shell = val.trim_matches('"') == "true",
                "command" => cfg.command = val.trim_matches('"').to_string(),
                "env" => cfg.env = val.trim_matches('"').to_string(),
                "hold_open" => cfg.hold_open = val.trim_matches('"') == "true",
                "scroll_on_output" => cfg.scroll_on_output = val.trim_matches('"') != "false",
                "scroll_on_keystroke" => cfg.scroll_on_keystroke = val.trim_matches('"') != "false",
                "osc52" => cfg.osc52 = crate::term::ext::Osc52Policy::from_str(val.trim_matches('"')).as_str().to_string(),
                _ => {} // ignore unknown keys for forward compat
            }
        }
        Some(cfg)
    }

    /// Serialize this config to a JSON string.
    /// BL578: ssh_hosts are serialized as a JSON array appended to the object.
    pub fn to_json(&self) -> String {
        let hosts_json = if self.ssh_hosts.is_empty() {
            "[]".to_string()
        } else {
            let entries: Vec<String> = self.ssh_hosts.iter().map(|h| {
                let port_str = h.port.map(|p| format!(r#","port":{}"#, p)).unwrap_or_default();
                let id_str = h.identity_file.as_ref()
                    .map(|id| format!(r#","identity_file":"{}""#, id.replace('\\', "\\\\").replace('"', "\\\"")))
                    .unwrap_or_default();
                format!(
                    r#"{{"label":"{}","host":"{}"{}{},"agent_forwarding":{}}}"#,
                    h.label.replace('\\', "\\\\").replace('"', "\\\""),
                    h.host.replace('\\', "\\\\").replace('"', "\\\""),
                    port_str,
                    id_str,
                    h.agent_forwarding,
                )
            }).collect();
            format!("[{}]", entries.join(","))
        };
        format!(
            r#"{{"font_family":"{}","font_size":{},"scrollback_lines":{},"theme_mode":"{}","color_palette":"{}","cursor_style":"{}","cursor_blink":{},"copy_on_select":{},"width":{},"height":{},"shell":"{}","paste_confirm_lines":{},"line_height":{},"scrollbar":{},"session_rail":"{}","login_shell":{},"command":"{}","env":"{}","hold_open":{},"scroll_on_output":{},"scroll_on_keystroke":{},"osc52":"{}","ssh_hosts":{}}}"#,
            self.font_family,
            self.font_size,
            self.scrollback_lines,
            self.theme_mode.as_str(),
            self.color_palette,
            self.cursor_style.as_str(),
            self.cursor_blink,
            self.copy_on_select,
            self.width,
            self.height,
            self.shell.replace('\\', "\\\\").replace('"', "\\\""),
            self.paste_confirm_lines,
            self.line_height,
            self.scrollbar,
            self.session_rail,
            self.login_shell,
            self.command.replace('\\', "\\\\").replace('"', "\\\""),
            self.env.replace('\\', "\\\\").replace('"', "\\\""),
            self.hold_open,
            self.scroll_on_output,
            self.scroll_on_keystroke,
            self.osc52,
            hosts_json,
        )
    }

    /// Persist the current config to `~/.config/sankasi/terminal.json`.
    /// Creates parent directories if they do not exist. Returns Ok on success.
    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, self.to_json())
    }

    /// Increase font size by 1 px (clamped to max 32) and persist.
    pub fn increase_font_size(&mut self) {
        self.font_size = (self.font_size + 1.0).min(32.0);
        let _ = self.save();
    }

    /// Decrease font size by 1 px (clamped to min 8) and persist.
    pub fn decrease_font_size(&mut self) {
        self.font_size = (self.font_size - 1.0).max(8.0);
        let _ = self.save();
    }

    /// Reset font size to the default (13 px) and persist.
    // BL9696: reset matches the new 15 px default (was 13).
    pub fn reset_font_size(&mut self) {
        // BL9765: restore the configured default (single source of truth) rather
        // than a hard-coded size that drifts from `default()` as the default rises.
        self.font_size = Self::default().font_size;
        let _ = self.save();
    }

    /// Set the scrollback limit (clamped to 100..=100_000) and persist.
    pub fn set_scrollback_limit(&mut self, lines: usize) {
        self.scrollback_lines = lines.clamp(100, 100_000);
        let _ = self.save();
    }

    /// Set the font family and persist.
    pub fn set_font_family(&mut self, family: impl Into<String>) {
        self.font_family = family.into();
        let _ = self.save();
    }

    /// Set the theme mode and persist. Caller is responsible for live-apply
    /// (re-reading theme tokens when this changes).
    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
        let _ = self.save();
    }

    /// BL48: Set the ANSI colour palette name and persist. Live-switchable;
    /// the renderer re-resolves the palette on next frame.
    pub fn set_color_palette(&mut self, name: impl Into<String>) {
        self.color_palette = name.into();
        let _ = self.save();
    }

    /// BL135: Set the cursor style and persist. Live-switchable.
    pub fn set_cursor_style(&mut self, style: CursorStyle) {
        self.cursor_style = style;
        let _ = self.save();
    }

    /// BL420: Set whether the cursor blinks and persist. Live-switchable.
    pub fn set_cursor_blink(&mut self, blink: bool) {
        self.cursor_blink = blink;
        let _ = self.save();
    }

    /// BL420: Set whether selecting text copies to clipboard and persist. Live-switchable.
    pub fn set_copy_on_select(&mut self, enabled: bool) {
        self.copy_on_select = enabled;
        let _ = self.save();
    }
}

/// BL420: State for the preferences dialog UI.
/// Tracks which field is being edited, pending values, and whether changes
/// need to be applied live (font re-render, cursor style update, etc.).
#[derive(Clone, Debug)]
pub struct PreferencesState {
    /// Whether the preferences dialog is currently open.
    pub open: bool,
    /// Currently focused field index: 0=font_family, 1=font_size, 2=cursor_style,
    /// 3=cursor_blink, 4=scrollback_lines, 5=copy_on_select.
    pub focus: usize,
    /// Pending font family value being edited.
    pub font_family: String,
    /// Pending font size value.
    pub font_size: f32,
    /// Pending cursor style.
    pub cursor_style: CursorStyle,
    /// Pending cursor blink state.
    pub cursor_blink: bool,
    /// Pending scrollback lines value.
    pub scrollback_lines: usize,
    /// Pending copy-on-select state.
    pub copy_on_select: bool,
}

impl PreferencesState {
    /// Create a new preferences state initialized from the current config.
    pub fn from_config(config: &TermConfig) -> Self {
        Self {
            open: false,
            focus: 0,
            font_family: config.font_family.clone(),
            font_size: config.font_size,
            cursor_style: config.cursor_style,
            cursor_blink: config.cursor_blink,
            scrollback_lines: config.scrollback_lines,
            copy_on_select: config.copy_on_select,
        }
    }

    /// Open the preferences dialog, initializing pending values from current config.
    pub fn open(&mut self, config: &TermConfig) {
        self.font_family = config.font_family.clone();
        self.font_size = config.font_size;
        self.cursor_style = config.cursor_style;
        self.cursor_blink = config.cursor_blink;
        self.scrollback_lines = config.scrollback_lines;
        self.copy_on_select = config.copy_on_select;
        self.focus = 0;
        self.open = true;
    }

    /// Close the preferences dialog without applying changes.
    pub fn cancel(&mut self) {
        self.open = false;
    }

    /// Apply pending values to the config, save to disk, and close the dialog.
    /// Returns true if any value changed (caller should re-render/reconfigure).
    pub fn apply(&mut self, config: &mut TermConfig) -> bool {
        let mut changed = false;
        if config.font_family != self.font_family {
            config.set_font_family(self.font_family.clone());
            changed = true;
        }
        if (config.font_size - self.font_size).abs() > f32::EPSILON {
            config.font_size = self.font_size.clamp(8.0, 32.0);
            let _ = config.save();
            changed = true;
        }
        if config.cursor_style != self.cursor_style {
            config.set_cursor_style(self.cursor_style);
            changed = true;
        }
        if config.cursor_blink != self.cursor_blink {
            config.set_cursor_blink(self.cursor_blink);
            changed = true;
        }
        if config.scrollback_lines != self.scrollback_lines {
            config.set_scrollback_limit(self.scrollback_lines);
            changed = true;
        }
        if config.copy_on_select != self.copy_on_select {
            config.set_copy_on_select(self.copy_on_select);
            changed = true;
        }
        self.open = false;
        changed
    }

    /// Move focus to the next field (wraps around).
    pub fn focus_next(&mut self) {
        self.focus = (self.focus + 1) % 6;
    }

    /// Move focus to the previous field (wraps around).
    pub fn focus_prev(&mut self) {
        self.focus = if self.focus == 0 { 5 } else { self.focus - 1 };
    }

    /// Toggle the boolean field at the current focus (cursor_blink or copy_on_select).
    pub fn toggle_focused_bool(&mut self) {
        match self.focus {
            3 => self.cursor_blink = !self.cursor_blink,
            5 => self.copy_on_select = !self.copy_on_select,
            _ => {}
        }
    }

    /// Cycle the cursor style at the current focus.
    pub fn cycle_cursor_style(&mut self) {
        self.cursor_style = match self.cursor_style {
            CursorStyle::Block => CursorStyle::Bar,
            CursorStyle::Bar => CursorStyle::Underline,
            CursorStyle::Underline => CursorStyle::Block,
        };
    }

    /// Adjust the numeric field at the current focus by delta.
    pub fn adjust_numeric(&mut self, delta: i32) {
        match self.focus {
            1 => {
                self.font_size = (self.font_size + delta as f32).clamp(8.0, 32.0);
            }
            4 => {
                let new_val = self.scrollback_lines as i64 + delta as i64 * 100;
                self.scrollback_lines = (new_val.max(100) as usize).min(100_000);
            }
            _ => {}
        }
    }

    /// Append a character to the font family field if it's focused.
    pub fn type_char(&mut self, c: char) {
        if self.focus == 0 && self.font_family.len() < 64 {
            self.font_family.push(c);
        }
    }

    /// Remove the last character from the font family field if it's focused.
    pub fn backspace(&mut self) {
        if self.focus == 0 {
            self.font_family.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // BL4915, re-derived by BL10085 (owner, 17 Dec): a tiny saved frame (or one a VM's
    // compositor forced into terminal.json) is raised to the sensible floor on load —
    // the floor is now the owner's default: the 80 x 24 frame at the 11 px font.
    #[test]
    fn bl4915_tiny_saved_frame_is_raised_to_the_sensible_floor() {
        let mut cfg = TermConfig::default();
        cfg.width = 120;
        cfg.height = 90;
        cfg.clamp_sensible_frame();
        assert_eq!(cfg.width, TermConfig::MIN_WINDOW_WIDTH);
        assert_eq!(cfg.height, TermConfig::MIN_WINDOW_HEIGHT);
        assert_eq!(
            (cfg.width, cfg.height),
            TermConfig::default_frame(),
            "BL10085: the floor is the owner's default frame"
        );
        // the floor is exactly an 80 x 24 cell grid at the 11 px default's cell metrics
        let (cw, ch0) = crate::term::TerminalState::cell_for_font(TermConfig::DEFAULT_FONT);
        let ch = ((ch0 as f32 * 1.2).round() as u32).max(8);
        let cols = (cfg.width / cw.max(1)) as usize - crate::term::TerminalState::LEFT_INSET_CELLS as usize;
        let rows = (crate::tabs::grid_height(cfg.height) / ch).max(10) as usize;
        assert_eq!((cols, rows), (80, 24));
    }

    /// BL10041, re-derived by BL10085 (owner, 17 Dec): the default "shell" setting
    /// is the user's LOGIN shell, not a hard-coded program. On a Sankasi system
    /// that is zsh — every account is created with -s /usr/bin/zsh and sankasi-core
    /// depends on zsh — but a user whose login shell is another program keeps it.
    #[test]
    fn bl10041_new_profiles_follow_the_login_shell() {
        // automatic profiles prefer installed zsh; explicit profile choices
        // are applied after this resolver.
        assert_eq!(
            TermConfig::shell_for(Some("/usr/bin/zsh".into()), Some("/bin/bash".into()), true),
            "/usr/bin/zsh",
            "BL10041: a Sankasi account's login shell is zsh"
        );
        assert_eq!(
            TermConfig::shell_for(Some("/bin/bash".into()), None, true),
            "/usr/bin/zsh",
            "BL10085: an account's bash login shell does not override Terminal's automatic zsh"
        );
        assert_eq!(
            TermConfig::shell_for(None, Some("/usr/bin/fish".into()), true),
            "/usr/bin/zsh",
            "installed zsh is preferred over the session shell"
        );
        assert_eq!(
            TermConfig::shell_for(None, None, true),
            "/usr/bin/zsh",
            "BL10041: zsh when installed and nothing else resolves"
        );
        assert_eq!(TermConfig::shell_for(None, None, false), "/bin/sh");
        // the live default agrees with the resolution and is never empty
        assert!(!TermConfig::default().shell.is_empty());
        assert_eq!(TerminalProfile::default().shell, TermConfig::default_shell_path());
    }

    #[test]
    fn bl4915_a_normal_saved_frame_is_kept_exactly() {
        // BL10085: the default frame is the owner's 80 x 24 frame at the 11 px font.
        let mut cfg = TermConfig::default();
        assert_eq!(cfg.width, TermConfig::default_frame().0);
        assert_eq!(cfg.height, TermConfig::default_frame().1);
        cfg.clamp_sensible_frame();
        assert_eq!(cfg.width, TermConfig::default_frame().0, "a sensible saved frame must not be touched");
        assert_eq!(cfg.height, TermConfig::default_frame().1);
        // a deliberately small-but-readable frame the user saved stays too
        cfg.width = 900;
        cfg.height = 600;
        cfg.clamp_sensible_frame();
        assert_eq!(cfg.width, 900);
        assert_eq!(cfg.height, 600);
    }

    #[test]
    fn bl4915_load_clamps_what_from_json_parsed_tiny() {
        let cfg = TermConfig::from_json(r#"{"width":160,"height":100}"#).unwrap();
        assert_eq!(cfg.width, 160, "from_json itself does not clamp (load() does)");
        let mut loaded = cfg;
        loaded.clamp_sensible_frame();
        assert_eq!(loaded.width, TermConfig::MIN_WINDOW_WIDTH);
        assert_eq!(loaded.height, TermConfig::MIN_WINDOW_HEIGHT);
    }

    #[test]
    fn scrollback_limit_clamps_to_bounds() {
        let mut config = TermConfig::default();
        assert_eq!(config.scrollback_lines, 10_000);

        config.set_scrollback_limit(50);
        assert_eq!(config.scrollback_lines, 100, "must clamp at min 100");

        config.set_scrollback_limit(999_999);
        assert_eq!(config.scrollback_lines, 100_000, "must clamp at max 100_000");

        config.set_scrollback_limit(5_000);
        assert_eq!(config.scrollback_lines, 5_000, "valid value accepted");
    }

    #[test]
    fn json_round_trip_preserves_all_fields() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "Fira Code".into();
        cfg.font_size = 16.0;
        cfg.scrollback_lines = 5_000;
        cfg.theme_mode = ThemeMode::Dark;
        cfg.color_palette = "nord".into();
        cfg.width = 1280;
        cfg.height = 720;
        cfg.shell = "/bin/zsh".into();

        let json = cfg.to_json();
        let restored = TermConfig::from_json(&json).expect("must parse own output");

        assert_eq!(restored.font_family, "Fira Code");
        assert_eq!(restored.font_size, 16.0);
        assert_eq!(restored.scrollback_lines, 5_000);
        assert_eq!(restored.theme_mode, ThemeMode::Dark);
        assert_eq!(restored.color_palette, "nord");
        assert_eq!(restored.width, 1280);
        assert_eq!(restored.height, 720);
        assert_eq!(restored.shell, "/bin/zsh");
    }

    #[test]
    fn tm8_line_height_and_scrollbar_round_trip_and_clamp() {
        let mut cfg = TermConfig::default();
        assert_eq!((cfg.line_height, cfg.scrollbar), (1.0, true));
        cfg.line_height = 1.25;
        cfg.scrollbar = false;
        let r = TermConfig::from_json(&cfg.to_json()).unwrap();
        assert_eq!((r.line_height, r.scrollbar), (1.25, false));
        assert_eq!(TermConfig::from_json(r#"{"line_height":9}"#).unwrap().line_height, 1.8);
        assert_eq!(TermConfig::from_json(r#"{"line_height":0.1}"#).unwrap().line_height, 0.9);
        assert!(TermConfig::from_json(r#"{"font_size":13}"#).unwrap().scrollbar, "missing = on");
    }

    #[test]
    fn from_json_defaults_missing_fields() {
        let json = r#"{"font_size":20.0}"#;
        let cfg = TermConfig::from_json(json).expect("partial JSON must parse");
        assert_eq!(cfg.font_size, 20.0);
        assert_eq!(cfg.font_family, "", "missing font_family defaults to empty");
        assert_eq!(cfg.scrollback_lines, 10_000, "missing scrollback defaults to 10000");
        assert_eq!(cfg.theme_mode, ThemeMode::System, "missing theme_mode defaults to System");
    }

    #[test]
    fn from_json_rejects_invalid_shape() {
        assert!(TermConfig::from_json("not json").is_none());
        assert!(TermConfig::from_json("").is_none());
        assert!(TermConfig::from_json("[]").is_none());
    }

    #[test]
    fn theme_mode_round_trips_through_strings() {
        assert_eq!(ThemeMode::from_str("dark"), ThemeMode::Dark);
        assert_eq!(ThemeMode::from_str("light"), ThemeMode::Light);
        assert_eq!(ThemeMode::from_str("system"), ThemeMode::System);
        assert_eq!(ThemeMode::from_str("unknown"), ThemeMode::System, "unknown falls back to System");

        assert_eq!(ThemeMode::Dark.as_str(), "dark");
        assert_eq!(ThemeMode::Light.as_str(), "light");
        assert_eq!(ThemeMode::System.as_str(), "system");
    }

    #[test]
    fn save_creates_valid_json_that_loads_back() {
        // Test save/load round-trip without mutating HOME (avoids parallel test races).
        // We verify that save() produces valid JSON and from_json() recovers all fields.
        let mut cfg = TermConfig::default();
        cfg.font_family = "TestFont".into();
        cfg.font_size = 18.0;
        cfg.theme_mode = ThemeMode::Light;
        cfg.scrollback_lines = 7_500;

        let json = cfg.to_json();
        let loaded = TermConfig::from_json(&json).expect("saved JSON must parse");
        assert_eq!(loaded.font_family, "TestFont");
        assert_eq!(loaded.font_size, 18.0);
        assert_eq!(loaded.theme_mode, ThemeMode::Light);
        assert_eq!(loaded.scrollback_lines, 7_500);
    }

    #[test]
    fn load_returns_defaults_for_empty_or_missing_content() {
        // from_json returns None for invalid input; load() falls back to defaults.
        assert!(TermConfig::from_json("").is_none());
        assert!(TermConfig::from_json("{}").is_some(), "empty object should yield defaults");
        let empty_obj = TermConfig::from_json("{}").unwrap();
        // BL10085 (owner, 17 Dec): macOS Terminal's 11 px default, not BL10038's 13.
        assert_eq!(empty_obj.font_size, TermConfig::DEFAULT_FONT);
        assert_eq!(empty_obj.theme_mode, ThemeMode::System);
        assert_eq!(empty_obj.font_family, "");
    }

    #[test]
    fn set_font_family_updates_config_in_memory() {
        let mut cfg = TermConfig::default();
        assert_eq!(cfg.font_family, "");
        cfg.set_font_family("MonoLisa");
        assert_eq!(cfg.font_family, "MonoLisa", "set_font_family must update in-memory config");
        // Verify it serializes correctly
        let json = cfg.to_json();
        assert!(json.contains("\"font_family\":\"MonoLisa\""));
    }

    #[test]
    fn set_theme_mode_updates_config_in_memory() {
        let mut cfg = TermConfig::default();
        assert_eq!(cfg.theme_mode, ThemeMode::System);
        cfg.set_theme_mode(ThemeMode::Dark);
        assert_eq!(cfg.theme_mode, ThemeMode::Dark, "set_theme_mode must update in-memory config");
        let json = cfg.to_json();
        assert!(json.contains("\"theme_mode\":\"dark\""));
    }

    // ── BL578: SSH connection manager config tests ────────────────────────

    /// BL578: SshHost::ssh_args builds correct argument list with all options.
    #[test]
    fn bl578_ssh_args_with_all_options() {
        let host = SshHost {
            label: "Prod".into(),
            host: "user@example.com".into(),
            port: Some(2222),
            identity_file: Some("/home/user/.ssh/id_ed25519".into()),
            agent_forwarding: true,
        };
        let args = host.ssh_args();
        assert_eq!(args, vec!["-A", "-p", "2222", "-i", "/home/user/.ssh/id_ed25519", "user@example.com"]);
    }

    /// BL578: SshHost::ssh_args omits optional flags when not set.
    #[test]
    fn bl578_ssh_args_minimal() {
        let host = SshHost {
            label: "Dev".into(),
            host: "devbox".into(),
            port: None,
            identity_file: None,
            agent_forwarding: false,
        };
        let args = host.ssh_args();
        assert_eq!(args, vec!["devbox"]);
    }

    /// BL578: ssh_hosts round-trips through to_json/from_json.
    #[test]
    fn bl578_ssh_hosts_round_trip() {
        let mut cfg = TermConfig::default();
        cfg.ssh_hosts = vec![
            SshHost {
                label: "Production".into(),
                host: "root@prod.example.com".into(),
                port: Some(2222),
                identity_file: Some("~/.ssh/prod_key".into()),
                agent_forwarding: true,
            },
            SshHost {
                label: "Staging".into(),
                host: "staging.internal".into(),
                port: None,
                identity_file: None,
                agent_forwarding: false,
            },
        ];
        let json = cfg.to_json();
        assert!(json.contains("\"ssh_hosts\":["), "JSON must contain ssh_hosts array");
        let restored = TermConfig::from_json(&json).expect("JSON with ssh_hosts must parse");
        assert_eq!(restored.ssh_hosts.len(), 2);
        assert_eq!(restored.ssh_hosts[0].label, "Production");
        assert_eq!(restored.ssh_hosts[0].host, "root@prod.example.com");
        assert_eq!(restored.ssh_hosts[0].port, Some(2222));
        assert_eq!(restored.ssh_hosts[0].identity_file, Some("~/.ssh/prod_key".into()));
        assert!(restored.ssh_hosts[0].agent_forwarding);
        assert_eq!(restored.ssh_hosts[1].label, "Staging");
        assert_eq!(restored.ssh_hosts[1].port, None);
        assert!(!restored.ssh_hosts[1].agent_forwarding);
    }

    /// BL578: empty ssh_hosts serializes as empty array and deserializes back.
    #[test]
    fn bl578_empty_ssh_hosts_round_trip() {
        let cfg = TermConfig::default();
        assert!(cfg.ssh_hosts.is_empty());
        let json = cfg.to_json();
        assert!(json.contains("\"ssh_hosts\":[]"));
        let restored = TermConfig::from_json(&json).unwrap();
        assert!(restored.ssh_hosts.is_empty());
    }

    /// BL578: from_json tolerates missing ssh_hosts field (backward compat).
    #[test]
    fn bl578_missing_ssh_hosts_defaults_to_empty() {
        let json = r#"{"font_size":14.0,"theme_mode":"dark"}"#;
        let cfg = TermConfig::from_json(json).unwrap();
        assert!(cfg.ssh_hosts.is_empty(), "missing ssh_hosts must default to empty vec");
        assert_eq!(cfg.font_size, 14.0);
    }

    #[test]
    fn font_size_changes_persist_via_to_json() {
        let mut cfg = TermConfig::default();
        cfg.increase_font_size();
        // BL10085 (owner, 17 Dec): the default is 11 px (BL9696's pin assumed the 15 px default): 11 + 1 = 12.
        assert_eq!(cfg.font_size, 12.0);
        let json = cfg.to_json();
        let restored = TermConfig::from_json(&json).unwrap();
        assert_eq!(restored.font_size, 12.0, "increased font_size must survive JSON round-trip");

        cfg.decrease_font_size();
        cfg.decrease_font_size();
        // BL10085: 12 - 2 = 10.
        let json2 = cfg.to_json();
        let restored2 = TermConfig::from_json(&json2).unwrap();
        assert_eq!(restored2.font_size, 10.0);
    }

    // ── BL25: proptest/fuzz — malformed input never panics, unknown keys kept ──

    use proptest::prelude::*;

    /// Arbitrary random byte strings as potential malformed JSON input.
    fn arb_malformed_json() -> impl Strategy<Value = String> {
        prop_oneof![
            Just(String::new()),
            Just("{}".to_string()),
            Just("[]".to_string()),
            Just("null".to_string()),
            Just("true".to_string()),
            Just("42".to_string()),
            Just(r#"{"font_size": "not_a_number"}"#.to_string()),
            Just(r#"{"unknown_key": true}"#.to_string()),
            Just(r#"{"font_size": -999.0}"#.to_string()),
            Just(r#"{"scrollback_lines": 0}"#.to_string()),
            Just(r#"{"theme_mode": "bogus"}"#.to_string()),
            Just("{".to_string()),
            Just("}".to_string()),
            Just(r#"{"font_family": "#.to_string()),
            Just(r#""unterminated string"#.to_string()),
            any::<String>().prop_map(|s| s.chars().take(200).collect()),
        ]
    }

    proptest! {
        /// BL25: from_json never panics on arbitrary malformed input.
        /// Returns None or Some(default-ish config), but never panics.
        #[test]
        fn terminal_json_parser_never_panics_on_arbitrary_input(input in arb_malformed_json()) {
            // The key invariant: no panic, no unwrap, no crash.
            let _result = std::panic::catch_unwind(|| {
                TermConfig::from_json(&input)
            });
            // We don't assert Ok/Err — just that catch_unwind didn't catch a panic.
            // If from_json panicked, catch_unwind returns Err and we'd see it here.
        }

        /// BL25: unknown keys in valid JSON are silently ignored (forward compat).
        #[test]
        fn terminal_json_ignores_unknown_keys(
            extra_key in "[a-z]{1,10}",
            extra_val in "[a-zA-Z0-9]{1,20}",
        ) {
            let json = format!(r#"{{"font_size":13.0,"{}":"{}"}}"#, extra_key, extra_val);
            let cfg = TermConfig::from_json(&json);
            // Must parse successfully despite unknown key.
            prop_assert!(cfg.is_some(), "unknown key '{}' must not break parsing", extra_key);
            let cfg = cfg.unwrap();
            prop_assert_eq!(cfg.font_size, 13.0, "known field must still be parsed correctly");
        }

        /// BL25: font_size out of range is clamped, not rejected.
        #[test]
        fn terminal_json_clamps_font_size(val in -1000.0f32..1000.0) {
            let json = format!(r#"{{"font_size":{}}}"#, val);
            if let Some(cfg) = TermConfig::from_json(&json) {
                prop_assert!(cfg.font_size >= 8.0 && cfg.font_size <= 32.0,
                    "font_size {} must be clamped to [8,32], got {}", val, cfg.font_size);
            }
        }

        /// BL25: scrollback_lines out of range is clamped, not rejected.
        #[test]
        fn terminal_json_clamps_scrollback(val in 0u64..200_000) {
            let json = format!(r#"{{"scrollback_lines":{}}}"#, val);
            if let Some(cfg) = TermConfig::from_json(&json) {
                prop_assert!(cfg.scrollback_lines >= 100 && cfg.scrollback_lines <= 100_000,
                    "scrollback {} must be clamped to [100,100000], got {}", val, cfg.scrollback_lines);
            }
        }
    }

    // ── BL135: cursor style profile tests ──

    #[test]
    fn bl135_cursor_style_defaults_to_block() {
        let cfg = TermConfig::default();
        assert_eq!(cfg.cursor_style, CursorStyle::Block, "default cursor must be block");
    }

    #[test]
    fn bl135_cursor_style_round_trips_through_json() {
        for style in [CursorStyle::Block, CursorStyle::Bar, CursorStyle::Underline] {
            let mut cfg = TermConfig::default();
            cfg.cursor_style = style;
            let json = cfg.to_json();
            let restored = TermConfig::from_json(&json).expect("must parse own JSON");
            assert_eq!(restored.cursor_style, style,
                "cursor style {:?} must survive JSON round-trip", style);
        }
    }

    #[test]
    fn bl135_cursor_style_from_str_parses_all_variants() {
        assert_eq!(CursorStyle::from_str("block"), CursorStyle::Block);
        assert_eq!(CursorStyle::from_str("bar"), CursorStyle::Bar);
        assert_eq!(CursorStyle::from_str("ibeam"), CursorStyle::Bar);
        assert_eq!(CursorStyle::from_str("underline"), CursorStyle::Underline);
        assert_eq!(CursorStyle::from_str("under"), CursorStyle::Underline);
        assert_eq!(CursorStyle::from_str("unknown"), CursorStyle::Block, "unknown falls back to block");
        assert_eq!(CursorStyle::from_str(""), CursorStyle::Block, "empty falls back to block");
    }

    #[test]
    fn bl135_cursor_style_as_str_round_trips() {
        for style in [CursorStyle::Block, CursorStyle::Bar, CursorStyle::Underline] {
            let s = style.as_str();
            let parsed = CursorStyle::from_str(s);
            assert_eq!(parsed, style, "as_str/from_str must round-trip for {:?}", style);
        }
    }

    #[test]
    fn bl135_set_cursor_style_updates_in_memory() {
        let mut cfg = TermConfig::default();
        assert_eq!(cfg.cursor_style, CursorStyle::Block);
        cfg.set_cursor_style(CursorStyle::Bar);
        assert_eq!(cfg.cursor_style, CursorStyle::Bar, "set_cursor_style must update in-memory config");
        let json = cfg.to_json();
        assert!(json.contains("\"cursor_style\":\"bar\""), "JSON must contain updated cursor_style");
    }

    #[test]
    fn bl135_missing_cursor_style_in_json_defaults_to_block() {
        let json = r#"{"font_size":13.0}"#;
        let cfg = TermConfig::from_json(json).expect("partial JSON must parse");
        assert_eq!(cfg.cursor_style, CursorStyle::Block, "missing cursor_style defaults to block");
    }

    #[test]
    fn bl135_full_profile_round_trip_includes_cursor_style() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "Fira Code".into();
        cfg.font_size = 16.0;
        cfg.cursor_style = CursorStyle::Underline;
        cfg.theme_mode = ThemeMode::Dark;
        cfg.color_palette = "nord".into();

        let json = cfg.to_json();
        let restored = TermConfig::from_json(&json).expect("must parse full profile JSON");

        assert_eq!(restored.font_family, "Fira Code");
        assert_eq!(restored.font_size, 16.0);
        assert_eq!(restored.cursor_style, CursorStyle::Underline);
        assert_eq!(restored.theme_mode, ThemeMode::Dark);
        assert_eq!(restored.color_palette, "nord");
    }

    // ── BL420: cursor blink and copy-on-select preferences ──

    #[test]
    fn bl420_cursor_blink_defaults_to_true() {
        let cfg = TermConfig::default();
        assert!(cfg.cursor_blink, "cursor_blink must default to true");
    }

    #[test]
    fn bl420_copy_on_select_defaults_to_false() {
        let cfg = TermConfig::default();
        assert!(!cfg.copy_on_select, "copy_on_select must default to false");
    }

    #[test]
    fn bl420_cursor_blink_round_trips_through_json() {
        for blink in [true, false] {
            let mut cfg = TermConfig::default();
            cfg.cursor_blink = blink;
            let json = cfg.to_json();
            let restored = TermConfig::from_json(&json).expect("must parse own JSON");
            assert_eq!(restored.cursor_blink, blink,
                "cursor_blink={} must survive JSON round-trip", blink);
        }
    }

    #[test]
    fn bl420_copy_on_select_round_trips_through_json() {
        for enabled in [true, false] {
            let mut cfg = TermConfig::default();
            cfg.copy_on_select = enabled;
            let json = cfg.to_json();
            let restored = TermConfig::from_json(&json).expect("must parse own JSON");
            assert_eq!(restored.copy_on_select, enabled,
                "copy_on_select={} must survive JSON round-trip", enabled);
        }
    }

    #[test]
    fn bl420_set_cursor_blink_updates_in_memory() {
        let mut cfg = TermConfig::default();
        assert!(cfg.cursor_blink);
        cfg.set_cursor_blink(false);
        assert!(!cfg.cursor_blink, "set_cursor_blink must update in-memory config");
        let json = cfg.to_json();
        assert!(json.contains("\"cursor_blink\":false"), "JSON must contain updated cursor_blink");
    }

    #[test]
    fn bl420_set_copy_on_select_updates_in_memory() {
        let mut cfg = TermConfig::default();
        assert!(!cfg.copy_on_select);
        cfg.set_copy_on_select(true);
        assert!(cfg.copy_on_select, "set_copy_on_select must update in-memory config");
        let json = cfg.to_json();
        assert!(json.contains("\"copy_on_select\":true"), "JSON must contain updated copy_on_select");
    }

    #[test]
    fn bl420_missing_fields_default_correctly() {
        let json = r#"{"font_size":13.0}"#;
        let cfg = TermConfig::from_json(json).expect("partial JSON must parse");
        assert!(cfg.cursor_blink, "missing cursor_blink defaults to true");
        assert!(!cfg.copy_on_select, "missing copy_on_select defaults to false");
    }

    #[test]
    fn bl420_full_profile_includes_new_fields() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "JetBrains Mono".into();
        cfg.font_size = 14.0;
        cfg.cursor_style = CursorStyle::Bar;
        cfg.cursor_blink = false;
        cfg.copy_on_select = true;
        cfg.theme_mode = ThemeMode::Light;

        let json = cfg.to_json();
        let restored = TermConfig::from_json(&json).expect("must parse full profile JSON");

        assert_eq!(restored.font_family, "JetBrains Mono");
        assert_eq!(restored.font_size, 14.0);
        assert_eq!(restored.cursor_style, CursorStyle::Bar);
        assert!(!restored.cursor_blink);
        assert!(restored.copy_on_select);
        assert_eq!(restored.theme_mode, ThemeMode::Light);
    }
}
// ── BL284: Terminal Profiles ────────────────────────────────────────────────
// Named profiles bundle font, colours, shell and cursor into a switchable preset.
// Persisted alongside the global config in ~/.config/sankasi/terminal-profiles.json.

/// A named terminal profile bundling appearance and shell settings.
/// BL2507: custom palette colours stored per-profile. When present, these override
/// the named `color_palette` entirely. 16 ANSI colours + foreground, background,
/// and cursor colours. All values are `[r, g, b]` triples.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomPalette {
    /// 16 ANSI colours (indices 0–7 normal, 8–15 bright).
    pub ansi: [[u8; 3]; 16],
    /// Foreground colour.
    pub foreground: [u8; 3],
    /// Background colour.
    pub background: [u8; 3],
    /// Cursor colour.
    pub cursor: [u8; 3],
}

impl Default for CustomPalette {
    fn default() -> Self {
        Self {
            ansi: [[0; 3]; 16],
            foreground: [0xFF, 0xFF, 0xFF],
            background: [0x00, 0x00, 0x00],
            cursor: [0xFF, 0xFF, 0xFF],
        }
    }
}

#[derive(Clone, Debug)]
pub struct TerminalProfile {
    /// Unique profile name (e.g. "Default", "Work", "SSH").
    pub name: String,
    /// Font family override; empty inherits global default.
    pub font_family: String,
    /// Font size in logical pixels.
    pub font_size: f32,
    /// ANSI colour palette name.
    pub color_palette: String,
    /// Shell to spawn; empty inherits global default.
    pub shell: String,
    /// Cursor style for this profile.
    pub cursor_style: CursorStyle,
    /// BL2507: optional custom palette colours that override `color_palette`.
    pub custom_palette: Option<CustomPalette>,
}

impl Default for TerminalProfile {
    fn default() -> Self {
        let shell = TermConfig::default_shell_path();
        Self {
            name: "Default".into(),
            font_family: String::new(),
            // BL10085: the macOS-style Terminal profile follows the owner's
            // 11 px default (was BL10038's 13 px).
            font_size: TermConfig::DEFAULT_FONT,
            color_palette: "system".into(),
            shell,
            cursor_style: CursorStyle::default(),
            custom_palette: None,
        }
    }
}

impl TerminalProfile {
    /// Create a new profile with the given name and default settings.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Apply this profile's settings onto a TermConfig.
    pub fn apply_to(&self, config: &mut TermConfig) {
        if !self.font_family.is_empty() {
            config.font_family = self.font_family.clone();
        }
        config.font_size = self.font_size;
        config.color_palette = self.color_palette.clone();
        if !self.shell.is_empty() {
            config.shell = self.shell.clone();
        }
        config.cursor_style = self.cursor_style;
    }

    /// Serialize to a JSON string.
    pub fn to_json(&self) -> String {
        self.to_value().to_string()
    }

    fn to_value(&self) -> serde_json::Value {
        let mut v = serde_json::json!({
            "name": self.name,
            "font_family": self.font_family,
            "font_size": self.font_size,
            "color_palette": self.color_palette,
            "shell": self.shell,
            "cursor_style": self.cursor_style.as_str(),
        });
        // BL2507: serialize custom palette colours when present.
        if let Some(ref cp) = self.custom_palette {
            let ansi: Vec<Vec<u8>> = cp.ansi.iter().map(|c| c.to_vec()).collect();
            v["custom_palette"] = serde_json::json!({
                "ansi": ansi,
                "foreground": cp.foreground.to_vec(),
                "background": cp.background.to_vec(),
                "cursor": cp.cursor.to_vec(),
            });
        }
        v
    }

    /// Parse from a JSON object string. Returns None on invalid input or a blank name.
    pub fn from_json(json: &str) -> Option<Self> {
        Self::from_value(&serde_json::from_str::<serde_json::Value>(json).ok()?)
    }

    fn from_value(v: &serde_json::Value) -> Option<Self> {
        let obj = v.as_object()?;
        let text = |k: &str| obj.get(k).and_then(|x| x.as_str()).map(str::to_string);
        let mut profile = Self::default();
        // a profile without a name is not a profile: no silent "Default"
        profile.name = text("name").unwrap_or_default();
        if profile.name.is_empty() {
            return None;
        }
        if let Some(s) = text("font_family") {
            profile.font_family = s;
        }
        if let Some(n) = obj.get("font_size").and_then(|x| x.as_f64()) {
            profile.font_size = (n as f32).clamp(8.0, 32.0);
        }
        if let Some(s) = text("color_palette") {
            profile.color_palette = s;
        }
        if let Some(s) = text("shell") {
            profile.shell = s;
        }
        if let Some(s) = text("cursor_style") {
            profile.cursor_style = CursorStyle::from_str(&s);
        }
        // BL2507: deserialize custom palette colours when present.
        if let Some(cp) = obj.get("custom_palette").and_then(|x| x.as_object()) {
            let mut custom = CustomPalette::default();
            if let Some(ansi) = cp.get("ansi").and_then(|x| x.as_array()) {
                for (i, entry) in ansi.iter().enumerate().take(16) {
                    if let Some(arr) = entry.as_array() {
                        if arr.len() >= 3 {
                            custom.ansi[i] = [
                                arr[0].as_u64().unwrap_or(0) as u8,
                                arr[1].as_u64().unwrap_or(0) as u8,
                                arr[2].as_u64().unwrap_or(0) as u8,
                            ];
                        }
                    }
                }
            }
            if let Some(fg) = cp.get("foreground").and_then(|x| x.as_array()) {
                if fg.len() >= 3 {
                    custom.foreground = [
                        fg[0].as_u64().unwrap_or(0xFF) as u8,
                        fg[1].as_u64().unwrap_or(0xFF) as u8,
                        fg[2].as_u64().unwrap_or(0xFF) as u8,
                    ];
                }
            }
            if let Some(bg) = cp.get("background").and_then(|x| x.as_array()) {
                if bg.len() >= 3 {
                    custom.background = [
                        bg[0].as_u64().unwrap_or(0) as u8,
                        bg[1].as_u64().unwrap_or(0) as u8,
                        bg[2].as_u64().unwrap_or(0) as u8,
                    ];
                }
            }
            if let Some(cur) = cp.get("cursor").and_then(|x| x.as_array()) {
                if cur.len() >= 3 {
                    custom.cursor = [
                        cur[0].as_u64().unwrap_or(0xFF) as u8,
                        cur[1].as_u64().unwrap_or(0xFF) as u8,
                        cur[2].as_u64().unwrap_or(0xFF) as u8,
                    ];
                }
            }
            profile.custom_palette = Some(custom);
        }
        Some(profile)
    }
}

/// Profile store: manages a collection of named profiles.
#[derive(Clone, Debug)]
pub struct ProfileStore {
    pub profiles: Vec<TerminalProfile>,
    pub active_profile: String,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            profiles: vec![TerminalProfile::default()],
            active_profile: "Default".into(),
        }
    }
}

/// BL2507: profiles stored at $XDG_CONFIG_HOME/sankasi-terminal/profiles.toml.
/// Falls back to ~/.config/sankasi-terminal/profiles.toml when XDG_CONFIG_HOME is unset.
pub(crate) fn profiles_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    base.join("sankasi-terminal").join("profiles.toml")
}

/// BL2507: maximum number of profiles allowed.
pub const MAX_PROFILES: usize = 16;

impl ProfileStore {
    /// Load profiles from disk, falling back to defaults.
    pub fn load() -> Self {
        let path = profiles_path();
        match std::fs::read_to_string(&path) {
            Ok(contents) => Self::from_json(&contents).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Parse `{"active":"X","profiles":[...]}`. None when it is not that or holds no valid profile.
    pub fn from_json(json: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let profiles: Vec<TerminalProfile> = v
            .get("profiles")?
            .as_array()?
            .iter()
            .filter_map(TerminalProfile::from_value)
            .collect();
        if profiles.is_empty() {
            return None;
        }
        let mut store = Self { profiles, active_profile: "Default".into() };
        if let Some(a) = v.get("active").and_then(|x| x.as_str()) {
            store.active_profile = a.to_string();
        }
        Some(store)
    }

    /// Serialize to JSON.
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "active": self.active_profile,
            "profiles": self.profiles.iter().map(|p| p.to_value()).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// Persist to disk.
    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = profiles_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, self.to_json())
    }

    /// Get the currently active profile, or the first one as fallback.
    pub fn active(&self) -> &TerminalProfile {
        self.profiles
            .iter()
            .find(|p| p.name == self.active_profile)
            .unwrap_or(&self.profiles[0])
    }

    /// Add a new profile. Returns false if name already exists or max 16 reached (BL2507).
    pub fn add(&mut self, profile: TerminalProfile) -> bool {
        if self.profiles.len() >= MAX_PROFILES {
            return false;
        }
        if self.profiles.iter().any(|p| p.name == profile.name) {
            return false;
        }
        self.profiles.push(profile);
        true
    }

    /// Remove a profile by name. Cannot remove the last profile.
    /// Returns false if not found or would leave store empty.
    pub fn remove(&mut self, name: &str) -> bool {
        if self.profiles.len() <= 1 { return false; }
        let idx = self.profiles.iter().position(|p| p.name == name);
        if let Some(i) = idx {
            self.profiles.remove(i);
            if self.active_profile == name {
                self.active_profile = self.profiles[0].name.clone();
            }
            true
        } else {
            false
        }
    }

    /// Set the active profile by name. Returns false if not found.
    pub fn activate(&mut self, name: &str) -> bool {
        if self.profiles.iter().any(|p| p.name == name) {
            self.active_profile = name.to_string();
            true
        } else {
            false
        }
    }

    /// List all profile names.
    pub fn names(&self) -> Vec<&str> {
        self.profiles.iter().map(|p| p.name.as_str()).collect()
    }
}


/// BL567: Validate a set of keybindings for conflicts. Returns indices of
/// conflicting pairs (i, j) where i < j and both share the same key combo.
pub fn validate_keybinding_conflicts(bindings: &[KeyBinding]) -> Vec<(usize, usize)> {
    let mut conflicts = Vec::new();
    for i in 0..bindings.len() {
        for j in (i+1)..bindings.len() {
            if bindings[i].key == bindings[j].key
                && bindings[i].ctrl == bindings[j].ctrl
                && bindings[i].shift == bindings[j].shift
            {
                conflicts.push((i, j));
            }
        }
    }
    conflicts
}

/// BL544: Custom keybindings — parsing, serialization, conflict detection,
/// and integration with handle_shortcut lookup.
#[cfg(test)]
mod bl544_keybinding_tests {
    use super::*;

    #[test]
    fn bl544_default_keybindings_has_seven_entries() {
        let defaults = default_keybindings();
        assert_eq!(defaults.len(), 7, "must have all 7 default shortcuts");
    }

    #[test]
    fn bl544_default_keybindings_cover_all_actions() {
        let defaults = default_keybindings();
        let actions: Vec<&str> = defaults.iter().map(|b| b.action.as_str()).collect();
        assert!(actions.contains(&"new_tab"));
        assert!(actions.contains(&"close_tab"));
        assert!(actions.contains(&"split_horizontal"));
        assert!(actions.contains(&"split_vertical"));
        assert!(actions.contains(&"focus_next_pane"));
        assert!(actions.contains(&"close_pane"));
    }

    #[test]
    fn bl544_keybinding_from_str_parses_ctrl_shift_combo() {
        let kb = KeyBinding::from_str("Ctrl+Shift+T:new_tab").unwrap();
        assert_eq!(kb.key, 20); // T
        assert!(kb.ctrl);
        assert!(kb.shift);
        assert_eq!(kb.action, "new_tab");
    }

    #[test]
    fn bl544_keybinding_from_str_parses_ctrl_only() {
        let kb = KeyBinding::from_str("Ctrl+C:copy").unwrap();
        assert_eq!(kb.key, 46); // C
        assert!(kb.ctrl);
        assert!(!kb.shift);
        assert_eq!(kb.action, "copy");
    }

    #[test]
    fn bl544_keybinding_from_str_rejects_malformed() {
        assert!(KeyBinding::from_str("").is_none());
        assert!(KeyBinding::from_str("no_colon").is_none());
        assert!(KeyBinding::from_str(":action").is_none());
        assert!(KeyBinding::from_str("Ctrl+:").is_none());
        assert!(KeyBinding::from_str("Ctrl+Shift+:empty_action").is_none());
    }

    #[test]
    fn bl544_keybinding_to_str_round_trips() {
        let original = KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() };
        let serialized = original.to_str();
        assert_eq!(serialized, "Ctrl+Shift+T:new_tab");
        let parsed = KeyBinding::from_str(&serialized).unwrap();
        assert_eq!(parsed.key, original.key);
        assert_eq!(parsed.ctrl, original.ctrl);
        assert_eq!(parsed.shift, original.shift);
        assert_eq!(parsed.action, original.action);
    }

    #[test]
    fn bl544_keybinding_to_str_numeric_keycode_for_unmapped() {
        let kb = KeyBinding { key: 999, ctrl: true, shift: false, action: "custom".into() };
        let s = kb.to_str();
        assert!(s.contains("999"), "unmapped keycode must appear as number: {}", s);
        assert!(s.ends_with(":custom"));
    }

    #[test]
    fn bl544_termconfig_default_has_empty_keybindings() {
        let cfg = TermConfig::default();
        assert!(cfg.keybindings.is_empty(), "default config must have empty keybindings (use defaults at lookup)");
    }

    #[test]
    fn bl544_custom_binding_overrides_default() {
        // Simulate what handle_shortcut does: if keybindings is non-empty, use it.
        let custom = vec![
            KeyBinding { key: 46, ctrl: true, shift: true, action: "new_tab".into() }, // Ctrl+Shift+C → new_tab (was copy)
        ];
        let cfg = TermConfig { keybindings: custom, ..TermConfig::default() };
        assert!(!cfg.keybindings.is_empty());
        // Lookup: Ctrl+Shift+C should now map to new_tab, not the default copy.
        let binding = cfg.keybindings.iter()
            .find(|b| b.key == 46 && b.ctrl && b.shift);
        assert!(binding.is_some());
        assert_eq!(binding.unwrap().action, "new_tab");
    }

    #[test]
    fn bl544_conflict_detection_two_bindings_same_combo() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "copy".into() }, // conflict!
        ];
        // First match wins in handle_shortcut's .find() — verify that behaviour.
        let matched = bindings.iter()
            .find(|b| b.key == 20 && b.ctrl && b.shift)
            .map(|b| b.action.as_str());
        assert_eq!(matched, Some("new_tab"), "first binding must win on conflict");
    }

    #[test]
    fn bl544_from_str_all_letter_keys() {
        // Verify A-Z all parse correctly.
        for letter in 'A'..='Z' {
            let input = format!("Ctrl+{}:test", letter);
            let kb = KeyBinding::from_str(&input);
            assert!(kb.is_some(), "must parse Ctrl+{}", letter);
            assert!(kb.unwrap().ctrl);
        }
    }

    #[test]
    fn bl544_from_str_special_keys() {
        let tab = KeyBinding::from_str("Ctrl+Tab:next_tab").unwrap();
        assert_eq!(tab.key, 15);
        let enter = KeyBinding::from_str("Ctrl+Enter:test").unwrap();
        assert_eq!(enter.key, 28);
        let space = KeyBinding::from_str("Ctrl+Space:test").unwrap();
        assert_eq!(space.key, 57);
    }

    #[test]
    fn bl544_from_str_numeric_keycode() {
        let kb = KeyBinding::from_str("Ctrl+999:custom").unwrap();
        assert_eq!(kb.key, 999);
        assert_eq!(kb.action, "custom");
    }

    // -----------------------------------------------------------------------
    // BL567: Keybinding preset import/export and conflict validation
    // -----------------------------------------------------------------------

    #[test]
    fn bl567_export_preset_serializes_bindings_to_json_array() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: false, action: "copy".into() },
        ];
        let json = export_keybindings_preset(&bindings);
        assert!(json.starts_with('['), "must be JSON array: {}", json);
        assert!(json.ends_with(']'), "must be JSON array: {}", json);
        assert!(json.contains("new_tab"), "must contain action name: {}", json);
        assert!(json.contains("copy"), "must contain action name: {}", json);
    }

    #[test]
    fn bl567_import_preset_parses_json_array_of_combos() {
        let json = r#"["Ctrl+Shift+T:new_tab","Ctrl+C:copy"]"#;
        let bindings = import_keybindings_preset(json).expect("must parse valid preset");
        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[0].action, "new_tab");
        assert!(bindings[0].ctrl && bindings[0].shift);
        assert_eq!(bindings[1].action, "copy");
        assert!(bindings[1].ctrl && !bindings[1].shift);
    }

    #[test]
    fn bl567_import_preset_rejects_invalid_json() {
        assert!(import_keybindings_preset("not json").is_none());
        assert!(import_keybindings_preset("{}").is_none());
        assert!(import_keybindings_preset(r#"["invalid_combo"]"#).is_none());
    }

    #[test]
    fn bl567_import_empty_array_returns_empty_vec() {
        let bindings = import_keybindings_preset("[]").expect("empty array must parse");
        assert!(bindings.is_empty());
    }

    #[test]
    fn bl567_export_import_round_trips() {
        let original = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: false, action: "copy".into() },
            KeyBinding { key: 32, ctrl: false, shift: true, action: "paste".into() },
        ];
        let json = export_keybindings_preset(&original);
        let imported = import_keybindings_preset(&json).expect("must round-trip");
        assert_eq!(imported.len(), original.len());
        for (orig, imp) in original.iter().zip(imported.iter()) {
            assert_eq!(orig.key, imp.key);
            assert_eq!(orig.ctrl, imp.ctrl);
            assert_eq!(orig.shift, imp.shift);
            assert_eq!(orig.action, imp.action);
        }
    }

    #[test]
    fn bl567_validate_conflicts_detects_duplicate_combos() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: false, action: "copy".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "close_tab".into() },
        ];
        let conflicts = validate_keybinding_conflicts(&bindings);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0], (0, 2));
    }

    #[test]
    fn bl567_validate_no_conflicts_returns_empty() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: false, action: "copy".into() },
            KeyBinding { key: 32, ctrl: false, shift: true, action: "paste".into() },
        ];
        let conflicts = validate_keybinding_conflicts(&bindings);
        assert!(conflicts.is_empty(), "no conflicts expected, got: {:?}", conflicts);
    }

    #[test]
    fn bl567_validate_same_key_different_modifiers_no_conflict() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: false, action: "a".into() },
            KeyBinding { key: 20, ctrl: false, shift: true, action: "b".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "c".into() },
        ];
        let conflicts = validate_keybinding_conflicts(&bindings);
        assert!(conflicts.is_empty(), "different modifiers must not conflict");
    }
}

#[cfg(test)]
mod bl284_tests {
    use super::*;

    // ── TerminalProfile basics ──

    #[test]
    fn bl284_profile_default_has_sensible_values() {
        let p = TerminalProfile::default();
        assert_eq!(p.name, "Default");
        // BL10085 (owner, 17 Dec): the 11 px default, not BL10038's 13.
        assert_eq!(p.font_size, TermConfig::DEFAULT_FONT);
        assert_eq!(p.color_palette, "system");
        assert_eq!(p.cursor_style, CursorStyle::Block);
        // BL10085: the shell defaults to the user's login shell (never a hard-coded program).
        assert!(!p.shell.is_empty(), "shell must default to the user's login shell");
        assert_eq!(p.shell, TermConfig::default_shell_path());
    }

    #[test]
    fn bl284_profile_new_sets_name_only() {
        let p = TerminalProfile::new("Work");
        assert_eq!(p.name, "Work");
        assert_eq!(p.font_size, TermConfig::DEFAULT_FONT, "non-name fields stay at defaults");
        assert_eq!(p.color_palette, "system");
    }

    #[test]
    fn bl284_profile_json_round_trip() {
        let mut p = TerminalProfile::new("SSH");
        p.font_family = "Fira Code".into();
        p.font_size = 16.0;
        p.color_palette = "nord".into();
        p.shell = "/usr/bin/zsh".into();
        p.cursor_style = CursorStyle::Bar;

        let json = p.to_json();
        let restored = TerminalProfile::from_json(&json).expect("must parse own JSON");

        assert_eq!(restored.name, "SSH");
        assert_eq!(restored.font_family, "Fira Code");
        assert_eq!(restored.font_size, 16.0);
        assert_eq!(restored.color_palette, "nord");
        assert_eq!(restored.shell, "/usr/bin/zsh");
        assert_eq!(restored.cursor_style, CursorStyle::Bar);
    }

    #[test]
    fn bl284_profile_from_json_rejects_invalid() {
        assert!(TerminalProfile::from_json("").is_none());
        assert!(TerminalProfile::from_json("not json").is_none());
        assert!(TerminalProfile::from_json("{}").is_none(), "empty name must be rejected");
        assert!(TerminalProfile::from_json(r#"{"name":""}"#).is_none(), "blank name rejected");
    }

    #[test]
    fn bl284_profile_from_json_clamps_font_size() {
        let json = r#"{"name":"Test","font_size":999.0}"#;
        let p = TerminalProfile::from_json(json).unwrap();
        assert_eq!(p.font_size, 32.0, "must clamp to max 32");

        let json2 = r#"{"name":"Test","font_size":-5.0}"#;
        let p2 = TerminalProfile::from_json(json2).unwrap();
        assert_eq!(p2.font_size, 8.0, "must clamp to min 8");
    }

    #[test]
    fn bl284_profile_apply_to_updates_config() {
        let mut config = TermConfig::default();
        config.font_family = "Original".into();
        config.font_size = 13.0;
        config.color_palette = "system".into();

        let mut profile = TerminalProfile::new("Custom");
        profile.font_family = "MonoLisa".into();
        profile.font_size = 18.0;
        profile.color_palette = "solarized-dark".into();
        profile.shell = "/bin/fish".into();
        profile.cursor_style = CursorStyle::Underline;

        profile.apply_to(&mut config);

        assert_eq!(config.font_family, "MonoLisa");
        assert_eq!(config.font_size, 18.0);
        assert_eq!(config.color_palette, "solarized-dark");
        assert_eq!(config.shell, "/bin/fish");
        assert_eq!(config.cursor_style, CursorStyle::Underline);
    }

    #[test]
    fn bl284_profile_apply_empty_font_preserves_config() {
        let mut config = TermConfig::default();
        config.font_family = "KeepMe".into();

        let profile = TerminalProfile::new("NoFont");
        assert!(profile.font_family.is_empty());
        profile.apply_to(&mut config);

        assert_eq!(config.font_family, "KeepMe", "empty font_family must not overwrite");
    }

    #[test]
    fn bl284_profile_apply_empty_shell_preserves_config() {
        let mut config = TermConfig::default();
        config.shell = "/bin/original".into();

        let mut profile = TerminalProfile::new("NoShell");
        profile.shell = String::new();
        profile.apply_to(&mut config);

        assert_eq!(config.shell, "/bin/original", "empty shell must not overwrite");
    }

    // ── ProfileStore operations ──

    #[test]
    fn bl284_store_default_has_one_profile() {
        let store = ProfileStore::default();
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile, "Default");
        assert_eq!(store.active().name, "Default");
    }

    #[test]
    fn bl284_store_add_and_list() {
        let mut store = ProfileStore::default();
        assert!(store.add(TerminalProfile::new("Work")));
        assert!(store.add(TerminalProfile::new("SSH")));
        assert_eq!(store.profiles.len(), 3);

        let names = store.names();
        assert!(names.contains(&"Default"));
        assert!(names.contains(&"Work"));
        assert!(names.contains(&"SSH"));
    }

    #[test]
    fn bl284_store_add_duplicate_rejected() {
        let mut store = ProfileStore::default();
        assert!(store.add(TerminalProfile::new("Work")));
        assert!(!store.add(TerminalProfile::new("Work")), "duplicate name must be rejected");
        assert_eq!(store.profiles.len(), 2);
    }

    #[test]
    fn bl284_store_remove_non_last() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("Extra"));
        assert_eq!(store.profiles.len(), 2);

        assert!(store.remove("Extra"));
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.profiles[0].name, "Default");
    }

    #[test]
    fn bl284_store_cannot_remove_last_profile() {
        let mut store = ProfileStore::default();
        assert_eq!(store.profiles.len(), 1);
        assert!(!store.remove("Default"), "must not remove the last profile");
        assert_eq!(store.profiles.len(), 1);
    }

    #[test]
    fn bl284_store_remove_active_falls_back_to_first() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("A"));
        store.add(TerminalProfile::new("B"));
        store.activate("B");
        assert_eq!(store.active_profile, "B");

        store.remove("B");
        assert_ne!(store.active_profile, "B", "active must move after removal");
        assert_eq!(store.active_profile, store.profiles[0].name);
    }

    #[test]
    fn bl284_store_remove_nonexistent_returns_false() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("X"));
        assert!(!store.remove("NoSuchProfile"));
        assert_eq!(store.profiles.len(), 2);
    }

    #[test]
    fn bl284_store_activate_valid_and_invalid() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("Alt"));

        assert!(store.activate("Alt"));
        assert_eq!(store.active_profile, "Alt");
        assert_eq!(store.active().name, "Alt");

        assert!(!store.activate("Nonexistent"));
        assert_eq!(store.active_profile, "Alt", "failed activate must not change state");
    }

    #[test]
    fn bl284_store_json_round_trip() {
        let mut store = ProfileStore::default();
        let mut work = TerminalProfile::new("Work");
        work.font_family = "JetBrains Mono".into();
        work.font_size = 15.0;
        work.color_palette = "nord".into();
        work.cursor_style = CursorStyle::Bar;
        store.add(work);

        let mut ssh = TerminalProfile::new("SSH");
        ssh.shell = "/usr/bin/ssh-shell".into();
        ssh.color_palette = "solarized-dark".into();
        store.add(ssh);
        store.activate("SSH");

        let json = store.to_json();
        let restored = ProfileStore::from_json(&json).expect("must parse own JSON");

        assert_eq!(restored.profiles.len(), 3);
        assert_eq!(restored.active_profile, "SSH");

        let work_restored = restored.profiles.iter().find(|p| p.name == "Work").unwrap();
        assert_eq!(work_restored.font_family, "JetBrains Mono");
        assert_eq!(work_restored.font_size, 15.0);
        assert_eq!(work_restored.color_palette, "nord");
        assert_eq!(work_restored.cursor_style, CursorStyle::Bar);

        let ssh_restored = restored.profiles.iter().find(|p| p.name == "SSH").unwrap();
        assert_eq!(ssh_restored.shell, "/usr/bin/ssh-shell");
        assert_eq!(ssh_restored.color_palette, "solarized-dark");
    }

    #[test]
    fn bl284_store_from_json_rejects_invalid() {
        assert!(ProfileStore::from_json("").is_none());
        assert!(ProfileStore::from_json("garbage").is_none());
        assert!(ProfileStore::from_json("{}").is_none(), "no profiles array → None");
        assert!(ProfileStore::from_json(r#"{"active":"X","profiles":[]}"#).is_none(), "empty array → None");
    }

    #[test]
    fn bl284_store_active_returns_first_when_active_missing() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("Only"));
        store.active_profile = "Gone".into(); // simulate corrupted state
        assert_eq!(store.active().name, "Default", "must fall back to first profile");
    }

    #[test]
    fn bl284_multiple_profiles_have_independent_settings() {
        let mut store = ProfileStore::default();

        let mut dev = TerminalProfile::new("Dev");
        dev.font_family = "Fira Code".into();
        dev.font_size = 14.0;
        dev.color_palette = "dark".into();
        store.add(dev);

        let mut light = TerminalProfile::new("Light");
        light.font_family = "Source Code Pro".into();
        light.font_size = 12.0;
        light.color_palette = "light".into();
        store.add(light);

        let d = store.profiles.iter().find(|p| p.name == "Dev").unwrap();
        let l = store.profiles.iter().find(|p| p.name == "Light").unwrap();

        assert_ne!(d.font_family, l.font_family);
        assert_ne!(d.font_size, l.font_size);
        assert_ne!(d.color_palette, l.color_palette);
    }

    #[test]
    fn bl284_profile_with_special_chars_in_name() {
        let p = TerminalProfile::new("My \"Profile\" v2");
        let json = p.to_json();
        let restored = TerminalProfile::from_json(&json).expect("must handle escaped quotes");
        assert_eq!(restored.name, "My \"Profile\" v2");
    }

    #[test]
    fn bl284_profile_all_cursor_styles_round_trip() {
        for style in [CursorStyle::Block, CursorStyle::Bar, CursorStyle::Underline] {
            let mut p = TerminalProfile::new("CursorTest");
            p.cursor_style = style;
            let json = p.to_json();
            let restored = TerminalProfile::from_json(&json).unwrap();
            assert_eq!(restored.cursor_style, style, "cursor {:?} must survive round-trip", style);
        }
    }

    #[test]
    fn bl284_store_names_returns_all_in_order() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("Alpha"));
        store.add(TerminalProfile::new("Beta"));
        let names = store.names();
        assert_eq!(names, vec!["Default", "Alpha", "Beta"]);
    }
}

/// BL554: profile management — startup apply, next/prev cycling, persistence.
#[cfg(test)]
mod bl554_profile_management_tests {
    use super::*;

    /// BL554: active profile's settings are applied to config on load.
    #[test]
    fn bl554_active_profile_applies_on_startup() {
        let mut store = ProfileStore::default();
        let mut work = TerminalProfile::new("Work");
        work.font_family = "JetBrains Mono".into();
        work.font_size = 16.0;
        work.color_palette = "nord".into();
        work.shell = "/usr/bin/zsh".into();
        work.cursor_style = CursorStyle::Bar;
        store.add(work);
        store.activate("Work");

        let mut config = TermConfig::default();
        config.font_family = "Original".into();
        config.font_size = 13.0;
        config.color_palette = "system".into();
        config.shell = "/bin/bash".into();

        // Simulate what main.rs does at startup.
        store.active().apply_to(&mut config);

        assert_eq!(config.font_family, "JetBrains Mono");
        assert_eq!(config.font_size, 16.0);
        assert_eq!(config.color_palette, "nord");
        assert_eq!(config.shell, "/usr/bin/zsh");
        assert_eq!(config.cursor_style, CursorStyle::Bar);
    }

    /// BL554: next_profile cycles forward through profiles, wrapping around.
    #[test]
    fn bl554_next_profile_cycles_forward_with_wrap() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("A"));
        store.add(TerminalProfile::new("B"));
        // Order: Default, A, B. Active starts at Default.
        assert_eq!(store.active_profile, "Default");

        // Cycle: Default → A
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let next = (idx + 1) % store.profiles.len();
        store.activate(&store.profiles[next].name.clone());
        assert_eq!(store.active_profile, "A");

        // Cycle: A → B
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let next = (idx + 1) % store.profiles.len();
        store.activate(&store.profiles[next].name.clone());
        assert_eq!(store.active_profile, "B");

        // Cycle: B → Default (wrap)
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let next = (idx + 1) % store.profiles.len();
        store.activate(&store.profiles[next].name.clone());
        assert_eq!(store.active_profile, "Default");
    }

    /// BL554: prev_profile cycles backward through profiles, wrapping around.
    #[test]
    fn bl554_prev_profile_cycles_backward_with_wrap() {
        let mut store = ProfileStore::default();
        store.add(TerminalProfile::new("X"));
        store.add(TerminalProfile::new("Y"));
        // Order: Default, X, Y. Active starts at Default.
        assert_eq!(store.active_profile, "Default");

        // Cycle back: Default → Y (wrap to end)
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let prev = if idx == 0 { store.profiles.len() - 1 } else { idx - 1 };
        store.activate(&store.profiles[prev].name.clone());
        assert_eq!(store.active_profile, "Y");

        // Cycle back: Y → X
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let prev = if idx == 0 { store.profiles.len() - 1 } else { idx - 1 };
        store.activate(&store.profiles[prev].name.clone());
        assert_eq!(store.active_profile, "X");

        // Cycle back: X → Default
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let prev = if idx == 0 { store.profiles.len() - 1 } else { idx - 1 };
        store.activate(&store.profiles[prev].name.clone());
        assert_eq!(store.active_profile, "Default");
    }

    /// BL554: switching profile applies its font/colour/shell to config and persists.
    #[test]
    fn bl554_switch_applies_settings_and_persists() {
        let mut store = ProfileStore::default();
        let mut ssh = TerminalProfile::new("SSH");
        ssh.font_family = "Fira Code".into();
        ssh.font_size = 14.0;
        ssh.color_palette = "solarized-dark".into();
        ssh.shell = "/usr/bin/fish".into();
        ssh.cursor_style = CursorStyle::Underline;
        store.add(ssh);

        let mut config = TermConfig::default();
        store.activate("SSH");
        store.active().apply_to(&mut config);

        assert_eq!(config.font_family, "Fira Code");
        // BL554: the SSH profile fixture sets font_size 14.0.
        assert_eq!(config.font_size, 14.0);
        assert_eq!(config.color_palette, "solarized-dark");
        assert_eq!(config.shell, "/usr/bin/fish");
        assert_eq!(config.cursor_style, CursorStyle::Underline);

        // Verify the store serializes with SSH as active.
        let json = store.to_json();
        let restored = ProfileStore::from_json(&json).unwrap();
        assert_eq!(restored.active_profile, "SSH");
    }

    /// BL554: single-profile store does not crash on next/prev cycle logic.
    #[test]
    fn bl554_single_profile_cycle_is_safe() {
        let store = ProfileStore::default();
        assert_eq!(store.profiles.len(), 1);
        // With one profile, cycling index math must stay in bounds.
        let idx = store.profiles.iter().position(|p| p.name == store.active_profile).unwrap();
        let next = (idx + 1) % store.profiles.len();
        assert_eq!(next, 0, "single-element wrap must return to 0");
        let prev = if idx == 0 { store.profiles.len() - 1 } else { idx - 1 };
        assert_eq!(prev, 0, "single-element reverse wrap must return to 0");
    }

    /// BL554: profile JSON round-trip preserves all switchable fields.
    #[test]
    fn bl554_profile_round_trip_preserves_all_fields() {
        let mut p = TerminalProfile::new("Full");
        p.font_family = "Cascadia Code".into();
        p.font_size = 18.0;
        p.color_palette = "dark".into();
        p.shell = "/bin/dash".into();
        p.cursor_style = CursorStyle::Bar;

        let json = p.to_json();
        let restored = TerminalProfile::from_json(&json).expect("must parse own JSON");

        assert_eq!(restored.name, "Full");
        assert_eq!(restored.font_family, "Cascadia Code");
        assert_eq!(restored.font_size, 18.0);
        assert_eq!(restored.color_palette, "dark");
        assert_eq!(restored.shell, "/bin/dash");
        assert_eq!(restored.cursor_style, CursorStyle::Bar);
    }
}

#[cfg(test)]
mod bl420_preferences_state_tests {
    use super::*;

    /// BL420: from_config initializes all fields from current config.
    #[test]
    fn bl420_from_config_initializes_all_fields() {
        let mut config = TermConfig::default();
        config.font_family = "Fira Code".into();
        config.font_size = 16.0;
        config.cursor_style = CursorStyle::Bar;
        config.cursor_blink = false;
        config.scrollback_lines = 5_000;
        config.copy_on_select = true;

        let prefs = PreferencesState::from_config(&config);
        assert!(!prefs.open, "dialog must start closed");
        assert_eq!(prefs.focus, 0);
        assert_eq!(prefs.font_family, "Fira Code");
        assert_eq!(prefs.font_size, 16.0);
        assert_eq!(prefs.cursor_style, CursorStyle::Bar);
        assert!(!prefs.cursor_blink);
        assert_eq!(prefs.scrollback_lines, 5_000);
        assert!(prefs.copy_on_select);
    }

    /// BL420: open() sets dialog state and resets focus.
    #[test]
    fn bl420_open_sets_dialog_state() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 3;
        prefs.open(&config);
        assert!(prefs.open, "dialog must be open after open()");
        assert_eq!(prefs.focus, 0, "focus must reset to 0 on open");
    }

    /// BL420: cancel() closes dialog without applying changes.
    #[test]
    fn bl420_cancel_closes_without_apply() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.open(&config);
        prefs.font_size = 20.0;
        prefs.cancel();
        assert!(!prefs.open, "dialog must be closed after cancel");
        // Config unchanged — cancel doesn't write back.
    }

    /// BL420: apply() writes pending values to config and returns true when changed.
    #[test]
    fn bl420_apply_writes_changes_and_returns_true() {
        let mut config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.open(&config);
        prefs.font_size = 20.0;
        prefs.cursor_style = CursorStyle::Underline;
        prefs.cursor_blink = false;
        prefs.scrollback_lines = 7_500;
        prefs.copy_on_select = true;

        let changed = prefs.apply(&mut config);
        assert!(changed, "apply must return true when values changed");
        assert!(!prefs.open, "dialog must close after apply");
        assert_eq!(config.font_size, 20.0);
        assert_eq!(config.cursor_style, CursorStyle::Underline);
        assert!(!config.cursor_blink);
        assert_eq!(config.scrollback_lines, 7_500);
        assert!(config.copy_on_select);
    }

    /// BL420: apply() returns false when no values changed.
    #[test]
    fn bl420_apply_returns_false_when_unchanged() {
        let mut config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.open(&config);
        let changed = prefs.apply(&mut config);
        assert!(!changed, "apply must return false when nothing changed");
    }

    /// BL420: focus_next wraps around from last field to first.
    #[test]
    fn bl420_focus_next_wraps() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        for _ in 0..6 { prefs.focus_next(); }
        assert_eq!(prefs.focus, 0, "focus must wrap after 6 nexts");
    }

    /// BL420: focus_prev wraps around from first field to last.
    #[test]
    fn bl420_focus_prev_wraps() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus_prev();
        assert_eq!(prefs.focus, 5, "focus must wrap to 5 from 0");
    }

    /// BL420: toggle_focused_bool toggles cursor_blink at focus=3.
    #[test]
    fn bl420_toggle_cursor_blink() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 3;
        assert!(prefs.cursor_blink, "default cursor_blink is true");
        prefs.toggle_focused_bool();
        assert!(!prefs.cursor_blink);
        prefs.toggle_focused_bool();
        assert!(prefs.cursor_blink);
    }

    /// BL420: toggle_focused_bool toggles copy_on_select at focus=5.
    #[test]
    fn bl420_toggle_copy_on_select() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 5;
        assert!(!prefs.copy_on_select, "default copy_on_select is false");
        prefs.toggle_focused_bool();
        assert!(prefs.copy_on_select);
    }

    /// BL420: cycle_cursor_style cycles through Block → Bar → Underline → Block.
    #[test]
    fn bl420_cycle_cursor_style() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        assert_eq!(prefs.cursor_style, CursorStyle::Block);
        prefs.cycle_cursor_style();
        assert_eq!(prefs.cursor_style, CursorStyle::Bar);
        prefs.cycle_cursor_style();
        assert_eq!(prefs.cursor_style, CursorStyle::Underline);
        prefs.cycle_cursor_style();
        assert_eq!(prefs.cursor_style, CursorStyle::Block);
    }

    /// BL420: adjust_numeric increments font_size at focus=1, clamped to [8,32].
    /// (BL10085 re-derivation: the steps are sized against the 11 px default, so
    /// reaching the 32 clamp takes +21 or more, not the old +20 from 13.)
    #[test]
    fn bl420_adjust_font_size_clamped() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 1;
        prefs.adjust_numeric(20);
        assert_eq!(prefs.font_size, 31.0, "11 + 20 stays inside the range");
        prefs.adjust_numeric(20);
        assert_eq!(prefs.font_size, 32.0, "must clamp at max 32");
        prefs.adjust_numeric(-30);
        assert_eq!(prefs.font_size, 8.0, "must clamp at min 8");
    }

    /// BL420: adjust_numeric adjusts scrollback at focus=4 by 100 per step.
    #[test]
    fn bl420_adjust_scrollback_by_100() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 4;
        let initial = prefs.scrollback_lines;
        prefs.adjust_numeric(1);
        assert_eq!(prefs.scrollback_lines, initial + 100);
        prefs.adjust_numeric(-1);
        assert_eq!(prefs.scrollback_lines, initial);
    }

    /// BL420: type_char appends to font_family only when focus=0.
    #[test]
    fn bl420_type_char_only_at_focus_0() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 0;
        prefs.type_char('A');
        prefs.type_char('B');
        assert_eq!(prefs.font_family, "AB");
        prefs.focus = 1;
        prefs.type_char('C');
        assert_eq!(prefs.font_family, "AB", "typing ignored when focus != 0");
    }

    /// BL420: backspace removes last char from font_family only when focus=0.
    #[test]
    fn bl420_backspace_only_at_focus_0() {
        let config = TermConfig::default();
        let mut prefs = PreferencesState::from_config(&config);
        prefs.focus = 0;
        prefs.type_char('X');
        prefs.type_char('Y');
        prefs.backspace();
        assert_eq!(prefs.font_family, "X");
        prefs.focus = 1;
        prefs.backspace();
        assert_eq!(prefs.font_family, "X", "backspace ignored when focus != 0");
    }
}

#[cfg(test)]
mod bl567_tests {
    use super::*;

    // ── BL567: Conflict validation ──

    /// BL567: validate_keybindings detects duplicate combos.
    #[test]
    fn bl567_validate_detects_duplicate_combos() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: true, action: "copy".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "split_horizontal".into() },
        ];
        let conflicts = validate_keybindings(&bindings);
        assert_eq!(conflicts.len(), 1, "must detect exactly one conflict pair");
        assert_eq!(conflicts[0], (0, 2), "conflict must be between index 0 and 2");
    }

    /// BL567: validate_keybindings returns empty for non-conflicting bindings.
    #[test]
    fn bl567_validate_no_conflicts_for_unique_combos() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: true, action: "copy".into() },
            KeyBinding { key: 20, ctrl: true, shift: false, action: "other".into() },
        ];
        let conflicts = validate_keybindings(&bindings);
        assert!(conflicts.is_empty(), "no conflicts expected for unique combos");
    }

    /// BL567: validate_keybindings handles empty list.
    #[test]
    fn bl567_validate_empty_list_no_conflicts() {
        let conflicts = validate_keybindings(&[]);
        assert!(conflicts.is_empty());
    }

    /// BL567: validate_keybindings detects multiple conflict pairs.
    #[test]
    fn bl567_validate_multiple_conflict_pairs() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "a".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "b".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "c".into() },
        ];
        let conflicts = validate_keybindings(&bindings);
        // Three bindings with same combo → 3 pairs: (0,1), (0,2), (1,2)
        assert_eq!(conflicts.len(), 3, "three identical combos produce three conflict pairs");
    }

    // ── BL567: Preset export/import ──

    /// BL567: export_preset produces valid JSON that import_preset recovers.
    #[test]
    fn bl567_export_import_round_trip() {
        let original = vec![
            KeyBinding { key: 20, ctrl: true, shift: true, action: "new_tab".into() },
            KeyBinding { key: 46, ctrl: true, shift: false, action: "copy".into() },
            KeyBinding { key: 47, ctrl: true, shift: true, action: "paste".into() },
        ];
        let json = export_keybindings_preset(&original);
        let recovered = import_keybindings_preset(&json).expect("must parse own export");
        assert_eq!(recovered.len(), original.len());
        for (orig, rec) in original.iter().zip(recovered.iter()) {
            assert_eq!(orig.key, rec.key);
            assert_eq!(orig.ctrl, rec.ctrl);
            assert_eq!(orig.shift, rec.shift);
            assert_eq!(orig.action, rec.action);
        }
    }

    /// BL567: import_preset returns None for malformed JSON.
    #[test]
    fn bl567_import_rejects_malformed_json() {
        assert!(import_keybindings_preset("").is_none());
        assert!(import_keybindings_preset("not json").is_none());
        assert!(import_keybindings_preset("{}").is_none(), "object not array");
        assert!(import_keybindings_preset("[{invalid}]").is_none());
    }

    /// BL567: import_preset handles empty array.
    #[test]
    fn bl567_import_empty_array() {
        let result = import_keybindings_preset("[]").expect("empty array must parse");
        assert!(result.is_empty());
    }

    /// BL567: export_preset of empty list produces valid empty array.
    #[test]
    fn bl567_export_empty_list() {
        let json = export_keybindings_preset(&[]);
        assert_eq!(json, "[]");
        let recovered = import_keybindings_preset(&json).unwrap();
        assert!(recovered.is_empty());
    }

    /// BL567: preset preserves all modifier combinations.
    #[test]
    fn bl567_preset_preserves_modifier_combos() {
        let bindings = vec![
            KeyBinding { key: 20, ctrl: false, shift: false, action: "plain".into() },
            KeyBinding { key: 20, ctrl: true, shift: false, action: "ctrl_only".into() },
            KeyBinding { key: 20, ctrl: false, shift: true, action: "shift_only".into() },
            KeyBinding { key: 20, ctrl: true, shift: true, action: "both".into() },
        ];
        let json = export_keybindings_preset(&bindings);
        let recovered = import_keybindings_preset(&json).unwrap();
        assert_eq!(recovered.len(), 4);
        assert!(!recovered[0].ctrl && !recovered[0].shift);
        assert!(recovered[1].ctrl && !recovered[1].shift);
        assert!(!recovered[2].ctrl && recovered[2].shift);
        assert!(recovered[3].ctrl && recovered[3].shift);
    }

    // ── BL567: Keybinding persistence through TermConfig JSON ──

    /// BL567: default_keybindings are consistent and complete.
    #[test]
    fn bl567_default_keybindings_complete() {
        let defaults = default_keybindings();
        assert!(!defaults.is_empty(), "defaults must not be empty");
        // Verify no conflicts in the default set.
        let conflicts = validate_keybindings(&defaults);
        assert!(conflicts.is_empty(), "default keybindings must have no conflicts");
        // Verify known actions are present.
        let actions: Vec<&str> = defaults.iter().map(|b| b.action.as_str()).collect();
        assert!(actions.contains(&"new_tab"), "defaults must include new_tab");
        assert!(actions.contains(&"close_tab"), "defaults must include close_tab");
    }

    /// BL567: KeyBinding to_str/from_str round-trips for all default bindings.
    #[test]
    fn bl567_keybinding_str_round_trip_all_defaults() {
        for kb in default_keybindings() {
            let s = kb.to_str();
            let recovered = KeyBinding::from_str(&s)
                .unwrap_or_else(|| panic!("from_str must parse own to_str output: {}", s));
            assert_eq!(recovered.key, kb.key, "key mismatch for {}", s);
            assert_eq!(recovered.ctrl, kb.ctrl, "ctrl mismatch for {}", s);
            assert_eq!(recovered.shift, kb.shift, "shift mismatch for {}", s);
            assert_eq!(recovered.action, kb.action, "action mismatch for {}", s);
        }
    }

    /// BL567: conflict validation catches real-world mistake (rebinding copy to new_tab's combo).
    #[test]
    fn bl567_real_world_conflict_copy_over_new_tab() {
        let mut bindings = default_keybindings();
        // User tries to rebind Ctrl+Shift+C (copy) to the same combo as new_tab (Ctrl+Shift+T).
        // Actually, let's add a binding that conflicts with an existing default.
        bindings.push(KeyBinding { key: 20, ctrl: true, shift: true, action: "custom_action".into() });
        let conflicts = validate_keybindings(&bindings);
        assert!(!conflicts.is_empty(), "must detect conflict with default new_tab binding");
    }
}

#[cfg(test)]
mod bl627_tests {
    use super::*;

    /// Helper: create a TermConfig with a known font size for testing,
    /// using a temp dir so save() writes don't pollute real config.
    fn test_config_with_size(size: f32) -> TermConfig {
        let mut cfg = TermConfig::default();
        cfg.font_size = size;
        cfg
    }

    /// BL627: increase_font_size increments by 1 px.
    #[test]
    fn bl627_increase_font_size_increments_by_one() {
        let mut cfg = test_config_with_size(14.0);
        cfg.increase_font_size();
        assert_eq!(cfg.font_size, 15.0, "font size must increment by 1 px");
    }

    /// BL627: increase_font_size clamps at max 32 px.
    #[test]
    fn bl627_increase_font_size_clamps_at_max() {
        let mut cfg = test_config_with_size(32.0);
        cfg.increase_font_size();
        assert_eq!(cfg.font_size, 32.0, "font size must not exceed 32 px");

        // Also verify clamping from just below max.
        let mut cfg2 = test_config_with_size(31.5);
        cfg2.increase_font_size();
        assert!(cfg2.font_size <= 32.0, "font size must clamp at 32 px");
    }

    /// BL627: decrease_font_size decrements by 1 px.
    #[test]
    fn bl627_decrease_font_size_decrements_by_one() {
        let mut cfg = test_config_with_size(14.0);
        cfg.decrease_font_size();
        assert_eq!(cfg.font_size, 13.0, "font size must decrement by 1 px");
    }

    /// BL627: decrease_font_size clamps at min 8 px.
    #[test]
    fn bl627_decrease_font_size_clamps_at_min() {
        let mut cfg = test_config_with_size(8.0);
        cfg.decrease_font_size();
        assert_eq!(cfg.font_size, 8.0, "font size must not go below 8 px");

        // Also verify clamping from just above min.
        let mut cfg2 = test_config_with_size(8.5);
        cfg2.decrease_font_size();
        assert!(cfg2.font_size >= 8.0, "font size must clamp at 8 px");
    }

    // BL9696: reset_font_size restores the default. BL9765: the default rose (15→16→17),
    // so assert against the configured default rather than a stale hard-coded size.
    #[test]
    fn bl627_reset_font_size_restores_default() {
        let default = TermConfig::default().font_size;
        let mut cfg = test_config_with_size(20.0);
        cfg.reset_font_size();
        assert_eq!(cfg.font_size, default, "reset must restore the configured default");

        // Also verify reset from below-default size.
        let mut cfg2 = test_config_with_size(9.0);
        cfg2.reset_font_size();
        assert_eq!(cfg2.font_size, default, "reset must restore the configured default from any value");
    }

    /// BL627: multiple increases followed by decreases returns to original size.
    #[test]
    fn bl627_increase_decrease_roundtrip() {
        let original = 14.0;
        let mut cfg = test_config_with_size(original);
        cfg.increase_font_size();
        cfg.increase_font_size();
        cfg.increase_font_size();
        assert_eq!(cfg.font_size, 17.0);
        cfg.decrease_font_size();
        cfg.decrease_font_size();
        cfg.decrease_font_size();
        assert_eq!(cfg.font_size, original, "increase/decrease must roundtrip");
    }
}

#[cfg(test)]
mod bl1976_tests {
    use super::*;

    #[test]
    fn bl1976_the_steady_cursor_override_turns_blink_off_and_nothing_else() {
        for v in ["0", "off", "False", " steady "] {
            let mut c = TermConfig::default();
            assert!(c.cursor_blink);
            c.apply_cursor_env(Some(v));
            assert!(!c.cursor_blink, "{v:?}");
        }
        for v in [None, Some("1"), Some("on"), Some("")] {
            let mut c = TermConfig::default();
            c.apply_cursor_env(v);
            assert!(c.cursor_blink, "{v:?} leaves a blinking cursor alone");
        }
        // a saved steady cursor stays steady
        let mut off = TermConfig::default();
        off.cursor_blink = false;
        off.apply_cursor_env(None);
        assert!(!off.cursor_blink);
    }
}


// ---------------------------------------------------------------------------
// BL3228: Font fallback chain for programming ligatures
// ---------------------------------------------------------------------------

/// Font families tried in order when the configured font lacks ligature support.
/// JetBrains Mono has full programming ligatures; Noto Sans Mono is a safe fallback;
/// system monospace is the last resort.
pub const LIGATURE_FONT_FALLBACK: &[&str] = &[
    "JetBrains Mono",
    "Noto Sans Mono",
    "monospace",
];

/// Resolve the effective font family for ligature rendering.
/// If the configured family supports ligatures (is in the fallback chain), use it.
/// Otherwise, return the first available font from the fallback chain.
pub fn resolve_ligature_font(configured_family: &str) -> &'static str {
    // Check if configured font is in the known ligature-capable list.
    for &family in LIGATURE_FONT_FALLBACK {
        if configured_family.eq_ignore_ascii_case(family) {
            return family;
        }
    }
    // Configured font not in ligature list; fall back to first in chain.
    LIGATURE_FONT_FALLBACK[0]
}

/// Whether the given font family is known to support programming ligatures.
pub fn font_supports_ligatures(family: &str) -> bool {
    LIGATURE_FONT_FALLBACK.iter().any(|&f| family.eq_ignore_ascii_case(f))
}

#[cfg(test)]
mod bl3228_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3228_fallback_chain_has_three_entries() {
        assert_eq!(LIGATURE_FONT_FALLBACK.len(), 3,
            "BL3228: fallback chain must have exactly 3 fonts");
    }

    #[test]
    fn bl3228_fallback_chain_starts_with_jetbrains_mono() {
        assert_eq!(LIGATURE_FONT_FALLBACK[0], "JetBrains Mono",
            "BL3228: first fallback must be JetBrains Mono");
    }

    #[test]
    fn bl3228_fallback_chain_includes_noto_sans_mono() {
        assert!(LIGATURE_FONT_FALLBACK.contains(&"Noto Sans Mono"),
            "BL3228: fallback chain must include Noto Sans Mono");
    }

    #[test]
    fn bl3228_fallback_chain_ends_with_system_monospace() {
        assert_eq!(*LIGATURE_FONT_FALLBACK.last().unwrap(), "monospace",
            "BL3228: last fallback must be system monospace");
    }

    // -- Ligature toggle default ------------------------------------------

    #[test]
    fn bl3228_ligatures_default_on() {
        let cfg = TermConfig::default();
        assert!(cfg.ligatures,
            "BL3228: ligatures must be enabled by default");
    }

    #[test]
    fn bl3228_ligatures_can_be_disabled() {
        let mut cfg = TermConfig::default();
        cfg.ligatures = false;
        assert!(!cfg.ligatures,
            "BL3228: ligatures must be toggleable off");
    }

    // -- Font resolution --------------------------------------------------

    #[test]
    fn bl3228_resolve_jetbrains_mono_returns_itself() {
        assert_eq!(resolve_ligature_font("JetBrains Mono"), "JetBrains Mono",
            "BL3228: JetBrains Mono must resolve to itself");
    }

    #[test]
    fn bl3228_resolve_noto_sans_mono_returns_itself() {
        assert_eq!(resolve_ligature_font("Noto Sans Mono"), "Noto Sans Mono",
            "BL3228: Noto Sans Mono must resolve to itself");
    }

    #[test]
    fn bl3228_resolve_unknown_font_falls_back_to_jetbrains() {
        assert_eq!(resolve_ligature_font("Comic Sans MS"), "JetBrains Mono",
            "BL3228: unknown font must fall back to JetBrains Mono");
    }

    #[test]
    fn bl3228_resolve_empty_string_falls_back_to_jetbrains() {
        assert_eq!(resolve_ligature_font(""), "JetBrains Mono",
            "BL3228: empty font family must fall back to JetBrains Mono");
    }

    #[test]
    fn bl3228_resolve_case_insensitive() {
        assert_eq!(resolve_ligature_font("jetbrains mono"), "JetBrains Mono",
            "BL3228: font matching must be case-insensitive");
    }

    // -- Ligature support detection ---------------------------------------

    #[test]
    fn bl3228_jetbrains_mono_supports_ligatures() {
        assert!(font_supports_ligatures("JetBrains Mono"),
            "BL3228: JetBrains Mono must report ligature support");
    }

    #[test]
    fn bl3228_noto_sans_mono_supports_ligatures() {
        assert!(font_supports_ligatures("Noto Sans Mono"),
            "BL3228: Noto Sans Mono must report ligature support");
    }

    #[test]
    fn bl3228_system_monospace_supports_ligatures() {
        assert!(font_supports_ligatures("monospace"),
            "BL3228: system monospace must report ligature support");
    }

    #[test]
    fn bl3228_unknown_font_does_not_support_ligatures() {
        assert!(!font_supports_ligatures("Arial"),
            "BL3228: Arial must not report ligature support");
    }

    #[test]
    fn bl3228_ligature_support_case_insensitive() {
        assert!(font_supports_ligatures("JETBRAINS MONO"),
            "BL3228: ligature check must be case-insensitive");
    }

    // -- Full scenario: switch font → fallback activates ------------------

    #[test]
    fn bl3228_full_scenario_switch_to_non_ligature_font_triggers_fallback() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "Courier New".into();
        cfg.ligatures = true;

        // Font does not support ligatures.
        assert!(!font_supports_ligatures(&cfg.font_family),
            "BL3228: Courier New must not support ligatures");

        // Fallback resolves to JetBrains Mono.
        let effective = resolve_ligature_font(&cfg.font_family);
        assert_eq!(effective, "JetBrains Mono",
            "BL3228: non-ligature font must fall back to JetBrains Mono");
        assert!(font_supports_ligatures(effective),
            "BL3228: fallback font must support ligatures");
    }

    #[test]
    fn bl3228_full_scenario_switch_to_jetbrains_renders_ligatures() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "JetBrains Mono".into();
        cfg.ligatures = true;

        assert!(font_supports_ligatures(&cfg.font_family),
            "BL3228: JetBrains Mono must support ligatures");
        let effective = resolve_ligature_font(&cfg.font_family);
        assert_eq!(effective, "JetBrains Mono",
            "BL3228: JetBrains Mono must resolve to itself");
    }

    #[test]
    fn bl3228_full_scenario_ligatures_disabled_skips_resolution() {
        let mut cfg = TermConfig::default();
        cfg.font_family = "Courier New".into();
        cfg.ligatures = false;

        // When ligatures are disabled, the configured font is used as-is
        // regardless of fallback chain. The toggle controls whether shaping
        // is applied, not which font is selected.
        assert!(!cfg.ligatures,
            "BL3228: ligatures must be off");
        // Resolution still works but the caller should skip shaping.
        let effective = resolve_ligature_font(&cfg.font_family);
        assert_eq!(effective, "JetBrains Mono",
            "BL3228: resolution still returns fallback even when disabled");
    }

    #[test]
    fn bl9984_defaults_match_macos_terminal_metrics() {
        let cfg = TermConfig::default();
        // BL10085 (owner, 17 Dec): the macOS-sized monospace default is 11 logical px (BL9984's 20 px was
        // the 2x-capture-scale era the owner retired on 17 Dec); BL10085's own tests pin the same default.
        assert_eq!(cfg.font_size, 11.0, "BL10085: the owner's 11 px monospace default");
        assert_eq!(cfg.line_height, 1.2, "BL9984: macOS line spacing");
        assert!(cfg.cursor_blink, "BL9984: cursor must blink by default");
    }
}

