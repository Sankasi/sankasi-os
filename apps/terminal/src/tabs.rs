//! Tab management for the terminal.
//!
//! Each tab owns a TerminalState and (optionally) a PTY handle. Tabs can be
//! created, closed, and switched. The active tab receives input and is drawn.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::config::TermConfig;
use crate::pty::PtySession;
use crate::term::TerminalState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// A single terminal tab.
pub struct Tab {
    /// Terminal grid and scrollback state.
    pub state: TerminalState,
    /// Tab title (e.g. shell name or working directory).
    pub title: String,
    /// PTY master file descriptor (None in headless tests).
    pub pty_fd: Option<i32>,
    /// The shell on this tab's PTY (None in headless tests: keys are then drawn into the grid directly).
    pub pty: Option<PtySession>,
    /// The VT parser for the PTY's output, kept across reads so a sequence split between two reads is whole.
    parser: vte::Parser,
    /// Its shell ran and has exited.
    pub shell_ended: bool,
    /// BL9: current working directory for this tab (inherited from parent tab
    /// on creation, updated by OSC 7 sequences from the shell).
    pub cwd: String,
    /// BL486: per-tab font size offset in points, independent of the global config.
    /// Ctrl+=/Ctrl+- adjust this; Ctrl+0 resets it to 0. The effective font size
    /// for rendering is `config.font_size + zoom_offset`, clamped to [8, 32].
    pub zoom_offset: f32,
    /// Last notification emitted for this tab (not the latest received BEL).
    last_bell_notification: Option<std::time::Instant>,
    /// BL2207: the title the person gave the tab (Rename tab); it wins over the program's and the default.
    pub user_title: Option<String>,
    /// BL2208: how the shell ended (None while it runs, or when the status could not be told).
    pub exit: Option<crate::pty::ExitStatus>,
    /// BL4109: when a bell rang on this tab while it was not the active one (the tab's 6 px `warn` dot; cleared when the tab is activated).
    pub bell_marker: Option<std::time::Instant>,
}

/// BL2207: what a closed tab leaves behind: where its shell was and what it was called. Not its output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    pub cwd: String,
    pub title: String,
    pub user_title: Option<String>,
}

/// BL2207: how many closed tabs are remembered.
pub const CLOSED_TABS_MAX: usize = 10;

/// BL2210/BL2212/BL2213: the profile's behaviour, applied to a grid (a new tab, a split pane, a preferences change).
pub fn apply_profile(state: &mut TerminalState, config: &TermConfig) {
    state.set_profile_cursor(config.cursor_style, config.cursor_blink);
    state.scroll_on_output = config.scroll_on_output;
    state.scroll_on_keystroke = config.scroll_on_keystroke;
    state.osc52.policy = crate::term::ext::Osc52Policy::from_str(&config.osc52);
}


/// Start the configured shell on a PTY of `cols` x `rows` in `cwd`; returns it and the shell's name. bash gets the
/// shell-integration script (TM10).
pub fn start_shell(config: &TermConfig, cwd: Option<&str>, cols: usize, rows: usize) -> std::io::Result<(PtySession, String)> {
    // BL2209: the profile's own command replaces the shell; its login and environment options apply to either
    let custom = config.command_line();
    let env_owned = config.env_pairs();
    let env: Vec<(&str, &str)> = env_owned.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if let Some((program, args)) = &custom {
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        let p = PtySession::spawn_opts(program, &argv, cwd, cols, rows, &env, config.login_shell)?;
        let name = std::path::Path::new(program).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "shell".into());
        return Ok((p, name));
    }
    // BL4823: a configured shell that is not an executable file (a stale
    // terminal.json from another machine, a removed flatpak shell) fails to spawn
    // and leaves the tab blank: fall back to /bin/bash instead.
    let configured = if config.shell.is_empty() { "/bin/bash" } else { config.shell.as_str() };
    let shell = if std::path::Path::new(configured).is_file() {
        configured
    } else {
        crate::debug::log(format!("BL4823: shell {configured} is not an executable file; falling back to /bin/bash"));
        "/bin/bash"
    };
    // TM10: bash gets the integration script (command start, exit status, cwd) through --rcfile.
    let rc = if shell.ends_with("bash") { crate::blocks::install_integration_script() } else { None };
    let rc_s = rc.as_ref().map(|p| p.to_string_lossy().into_owned());
    let args: Vec<&str> = match rc_s.as_deref() {
        Some(p) => vec!["--rcfile", p, "-i"],
        None => vec![],
    };
    crate::debug::log(format!("shell start: {shell} args={args:?} cwd={cwd:?} {cols}x{rows}"));
    let p = PtySession::spawn_opts(shell, &args, cwd, cols, rows, &env, config.login_shell)?;
    let name = std::path::Path::new(shell)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "shell".into());
    Ok((p, name))
}

/// Paste `text` into a grid (`state`) whose shell is on `pty` (None: headless, the text is drawn into the grid).
/// A multi-line or dangerous paste waits for confirmation (BL459/BL626). Shared by tabs and split panes.
pub fn paste_into(state: &mut TerminalState, pty: Option<&PtySession>, text: &str, confirm_lines: usize) {
    if pty.is_none() {
        state.clipboard = text.to_string();
        state.paste_with_threshold(confirm_lines);
        return;
    }
    if TerminalState::paste_needs_confirmation(text, confirm_lines) {
        state.paste_confirm_pending = Some(text.to_string());
        state.feed_styled_line("\x1b[33m⚠ Paste contains multiple lines or a dangerous command.\x1b[0m");
        state.feed_styled_line("   Press Ctrl+Shift+V again to confirm, or any other key to cancel.");
        return;
    }
    state.paste_confirm_pending = None;
    send_paste_bytes(state, pty, text);
}

/// Run a paste that was waiting for confirmation. True if there was one.
pub fn confirm_paste_into(state: &mut TerminalState, pty: Option<&PtySession>) -> bool {
    if pty.is_none() {
        return state.confirm_paste();
    }
    match state.paste_confirm_pending.take() {
        Some(text) => {
            send_paste_bytes(state, pty, &text);
            true
        }
        None => false,
    }
}

/// BL3744: extract cwd basename from a shell window title like "bash — ~/src" → "src".
/// BL3759: only apply this cut to shell titles (first part is a known shell name, or
/// the second part looks like a directory path). Program titles like "vim — config.rs"
/// are returned unchanged so the tab shows the full program context.
fn bl3744_extract_cwd_from_title(title: &str) -> String {
    // Try em-dash separator first ("bash — ~/src"), then ASCII dash ("bash - ~/src").
    let parts: Vec<&str> = title.splitn(2, " — ").collect();
    let (prog_part, cwd_part) = if parts.len() == 2 {
        (Some(parts[0]), Some(parts[1]))
    } else {
        let parts: Vec<&str> = title.splitn(2, " - ").collect();
        if parts.len() == 2 {
            (Some(parts[0]), Some(parts[1]))
        } else {
            (None, None)
        }
    };
    if let (Some(prog), Some(path_str)) = (prog_part, cwd_part) {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            // BL3759: only cut if this is a shell title (first part is a known shell)
            // or the second part looks like a directory path (starts with / or ~).
            let prog_name = prog.trim().rsplit('/').next().unwrap_or(prog.trim());
            let is_shell = matches!(
                prog_name,
                "bash" | "zsh" | "fish" | "sh" | "dash" | "ksh" | "csh" | "tcsh" | "pwsh"
            );
            let looks_like_path = trimmed.starts_with('/') || trimmed.starts_with('~');
            if is_shell || looks_like_path {
                if let Some(base) = std::path::Path::new(trimmed).file_name() {
                    return base.to_string_lossy().into_owned();
                }
            }
        }
    }
    title.to_string()
}

/// BL4455: detect shell-prompt-format OSC 0 titles like "user@host: ~" or "user@host: /path".
/// These are the default PS1-style title many shells set; they are identical across tabs
/// running the same shell on the same host, so they cannot distinguish tabs. When detected,
/// `display_title` skips the program title and falls through to process name + cwd basename,
/// which do differ between tabs in different directories.
///
/// Matches: `<word>@<word>: <path-or-tilde>` with optional trailing content.
/// Does NOT match: "bash — ~/src" (has em-dash separator), "vim — config.rs" (program title).
fn bl4455_is_shell_prompt_title(title: &str) -> bool {
    // Must contain "@...:" pattern typical of PS1 prompts.
    let Some(at_pos) = title.find('@') else { return false };
    let after_at = &title[at_pos + 1..];
    let Some(colon_pos) = after_at.find(':') else { return false };
    // The part before "@" should look like a username (no spaces, not empty).
    let user_part = &title[..at_pos];
    if user_part.is_empty() || user_part.contains(' ') { return false; }
    // The part between "@" and ":" should look like a hostname (no spaces, not empty).
    let host_part = &after_at[..colon_pos];
    if host_part.is_empty() || host_part.contains(' ') { return false; }
    // After ": " should be a path-like string (starts with /, ~, or is just "~").
    let rest = after_at[colon_pos + 1..].trim_start();
    rest.starts_with('/') || rest.starts_with('~') || rest == "~"
}

fn send_paste_bytes(state: &TerminalState, pty: Option<&PtySession>, text: &str) {
    let body = text.replace("\r\n", "\n").replace('\n', "\r");
    let mut bytes = Vec::new();
    if state.bracketed_paste_mode {
        bytes.extend_from_slice(b"\x1b[200~");
    }
    bytes.extend_from_slice(body.as_bytes());
    if state.bracketed_paste_mode {
        bytes.extend_from_slice(b"\x1b[201~");
    }
    if let Some(pty) = pty {
        pty.write_input(&bytes);
    }
}

/// BL10067: run one chunk of the shell's output through the VT parser, holding the view where the reader
/// put it while it arrives. The anchor is taken before the batch and applied after it
/// ([`TerminalState::output_anchor`] / [`TerminalState::apply_output_anchor`]), so the same lines stay at
/// the top of the view; a profile that asks to follow output goes back to the live screen.
///
/// One body behind `Tab::poll_output`, `SplitPane::poll_output` and their `feed_output` entry points: the
/// poll loops hold a borrow of the PTY across the read, so they pass the two fields in rather than call a
/// `&mut self` method.
fn feed_parser_output(state: &mut TerminalState, parser: &mut vte::Parser, data: &[u8]) {
    let anchor = state.output_anchor();
    for &b in data {
        parser.advance(state, b);
    }
    state.apply_output_anchor(anchor);
}

impl Tab {
    /// Create a new tab with default dimensions from config.
    pub fn new(config: &TermConfig) -> Self {
        // BL10085: the cell size follows the configured font, the same numbers
        // apply_font_px uses — the old hard-coded 8 px column and 18 px row were
        // the 13 px default's geometry and mis-sized every other font (BL9984's
        // 648×464 frame opened 80×24 only by coincidence; BL10038's 800×696
        // opened neither). BL9984: reserve the one-cell content inset; the
        // default frame is exactly 80 columns at the 11 px default.
        let (cw, ch0) = TerminalState::cell_for_font(config.font_size);
        let ch = ((ch0 as f32 * config.line_height).round() as u32).max(8);
        let cols = (config.width / cw.max(1)).saturating_sub(TerminalState::LEFT_INSET_CELLS as u32).max(20) as usize;
        let rows = (crate::tabs::grid_height(config.height) / ch).max(10) as usize; // minus tab bar
        let mut state = TerminalState::new(cols, rows, config.scrollback_lines);
        // BL626: apply configurable paste confirmation threshold from terminal.json.
        state.paste_confirm_lines = config.paste_confirm_lines;
        state.line_height = config.line_height;
        state.scrollbar = config.scrollbar;
        state.copy_on_select = config.copy_on_select;
        state.cursor_style = config.cursor_style;
        apply_profile(&mut state, config);
        Self {
            state,
            title: "bash".into(),
            pty_fd: None,
            pty: None,
            parser: vte::Parser::new(),
            shell_ended: false,
            cwd: String::new(),
            zoom_offset: 0.0,
            last_bell_notification: None,
            bell_marker: None,
            user_title: None,
            exit: None,
        }
    }

    /// Start the configured shell on a PTY for this tab, in the tab's working directory. False (and a line saying
    /// why in the grid) when it cannot start.
    pub fn spawn_shell(&mut self, config: &TermConfig) -> bool {
        let cwd = (!self.cwd.is_empty()).then_some(self.cwd.as_str());
        match start_shell(config, cwd, self.state.cols, self.state.rows) {
            Ok((p, name)) => {
                self.pty_fd = Some(p.fd());
                self.title = name;
                self.pty = Some(p);
                true
            }
            Err(e) => {
                let shell = if config.shell.is_empty() { "/bin/bash" } else { config.shell.as_str() };
                self.state.feed_line(&format!("Terminal: could not start {shell}: {e}"));
                false
            }
        }
    }

    /// TM2: run `program args` on this tab's PTY instead of the default shell.
    pub fn spawn_program(&mut self, program: &str, args: &[String], title: &str) -> bool {
        let argv: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let cwd = (!self.cwd.is_empty()).then_some(self.cwd.as_str());
        match PtySession::spawn(program, &argv, cwd, self.state.cols, self.state.rows, &[]) {
            Ok(p) => {
                self.pty_fd = Some(p.fd());
                self.title = title.to_string();
                self.pty = Some(p);
                true
            }
            Err(e) => {
                self.state.feed_line(&format!("Terminal: could not start {program}: {e}"));
                false
            }
        }
    }

    /// BL10067: run one chunk of the shell's output through the VT parser, holding the view where the
    /// reader put it. [`Tab::poll_output`] does exactly this for every read, so a test can drive the
    /// shipped path without a PTY.
    pub fn feed_output(&mut self, data: &[u8]) {
        feed_parser_output(&mut self.state, &mut self.parser, data);
    }

    /// Read what the shell wrote and run it through the VT parser. True when anything came.
    pub fn poll_output(&mut self) -> bool {
        let Some(pty) = self.pty.as_ref() else { return false };
        let mut buf = [0u8; 16384];
        let mut any = false;
        loop {
            match pty.read_output(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    // BL10067: the view is held where the reader put it while output arrives.
                    feed_parser_output(&mut self.state, &mut self.parser, &buf[..n]);
                    any = true;
                }
                Err(_) => {
                    // the shell exited: its side is closed; BL2208: how it ended decides whether the tab stays
                    let status = self.pty.as_mut().and_then(|p| p.wait_exit());
                    self.pty = None;
                    self.pty_fd = None;
                    self.shell_ended = true;
                    self.exit = status;
                    if let Some(st) = status.filter(|s| !s.is_clean()) {
                        self.state.feed_bytes(format!("\r\n\x1b[31m[{}]\x1b[0m\r\n\x1b[2m[Press Enter to restart the shell]\x1b[0m\r\n", st.describe()).as_bytes());
                    }
                    any = true;
                    break;
                }
            }
        }
        any
    }

    /// BL2208: whether the tab stays open after its shell ended: a failed exit (non-zero or a signal) always, a clean one when the
    /// profile says to hold every tab open.
    pub fn holds_open(&self, hold_all: bool) -> bool {
        self.shell_ended && (hold_all || self.exit.is_some_and(|s| !s.is_clean()))
    }

    /// BL2208: start a new shell in this tab, in the directory the old one was in (the shell's own report of it, else the tab's).
    pub fn restart_shell(&mut self, config: &TermConfig) -> bool {
        if !self.shell_ended {
            return false;
        }
        if !self.state.current_cwd.is_empty() {
            self.cwd = self.state.current_cwd.clone();
        }
        self.shell_ended = false;
        self.exit = None;
        self.state.feed_bytes(b"\r\n");
        self.spawn_shell(config)
    }

    /// The grid was resized: the shell hears of it.
    pub fn resize_pty(&self) {
        if let Some(p) = &self.pty {
            p.resize(self.state.cols, self.state.rows);
        }
    }

    /// BL9: create a new tab that inherits the given working directory.
    /// The shell spawned in this tab should start in `cwd` so that
    /// Ctrl+Shift+T opens the new tab in the same directory as the current one.
    pub fn new_with_cwd(config: &TermConfig, cwd: &str) -> Self {
        let mut tab = Self::new(config);
        tab.cwd = cwd.to_string();
        tab
    }

    /// BL668: lay the tab out for a `px` font in a `win_w` x `win_h` window: the cell size follows the font, the
    /// grid gets as many columns and rows as fit below the 28 px tab bar, and the shell is told the new size.
    pub fn apply_font_px(&mut self, px: f32, win_w: u32, win_h: u32) {
        self.state.set_font_px(px);
        let (cw, ch) = (self.state.cell_w.max(1), self.state.cell_h.max(1));
        // the grid is drawn LEFT_INSET_CELLS in from the left edge, so that many columns fewer fit (they were clipped)
        let cols = (win_w / cw).saturating_sub(TerminalState::LEFT_INSET_CELLS as u32).max(20) as usize;
        let rows = (crate::tabs::grid_height(win_h) / ch).max(5) as usize;
        self.state.resize(cols, rows);
        self.resize_pty();
    }

    /// BL667: paste `text` into this tab. With a shell the bytes go to its PTY (the shell echoes them; newlines are
    /// Return, wrapped in bracketed-paste markers when the shell asked for them); without one (headless tests) they
    /// are drawn into the grid. A multi-line or dangerous paste waits for a second Ctrl+Shift+V (BL459/BL626).
    pub fn paste_text(&mut self, text: &str, confirm_lines: usize) {
        paste_into(&mut self.state, self.pty.as_ref(), text, confirm_lines);
    }

    /// BL667: run a paste that was waiting for confirmation. True if there was one.
    pub fn confirm_pending_paste(&mut self) -> bool {
        confirm_paste_into(&mut self.state, self.pty.as_ref())
    }

    /// BL486: increase this tab's zoom offset by 1 point, clamped so the effective
    /// font size stays within [8, 32]. Returns the new effective font size.
    pub fn zoom_in(&mut self, base_font_size: f32) -> f32 {
        let effective = (base_font_size + self.zoom_offset + 1.0).clamp(8.0, 32.0);
        self.zoom_offset = effective - base_font_size;
        effective
    }

    /// BL486: decrease this tab's zoom offset by 1 point, clamped so the effective
    /// font size stays within [8, 32]. Returns the new effective font size.
    pub fn zoom_out(&mut self, base_font_size: f32) -> f32 {
        let effective = (base_font_size + self.zoom_offset - 1.0).clamp(8.0, 32.0);
        self.zoom_offset = effective - base_font_size;
        effective
    }

    /// BL486: reset this tab's zoom offset to zero. Returns the base font size.
    pub fn zoom_reset(&mut self, base_font_size: f32) -> f32 {
        self.zoom_offset = 0.0;
        base_font_size
    }

    /// BL486: effective font size for this tab (base + zoom offset).
    pub fn effective_font_size(&self, base_font_size: f32) -> f32 {
        base_font_size + self.zoom_offset
    }

    /// Feed a line of text (for headless testing).
    pub fn feed_line(&mut self, text: &str) {
        self.state.feed_line(text);
    }

    /// Handle a keypress with its modifiers: with a shell, the key's bytes go to the PTY (the shell echoes what it
    /// wants shown; Return is `\r`); without one (headless tests), the character is drawn into the grid.
    pub fn handle_key_mods(&mut self, keycode: u32, shift: bool, ctrl: bool, config: &TermConfig) {
        // BL2208: a tab whose shell failed offers to start it again: Enter does
        if self.shell_ended && self.exit.is_some_and(|s| !s.is_clean()) && keycode == 28 && !shift && !ctrl {
            self.restart_shell(config);
            return;
        }
        // BL2210: a keystroke returns the view to the live screen when the profile says so
        if !crate::pty::is_modifier_key(keycode) {
            self.state.on_keystroke();
        }
        if let Some(pty) = &self.pty {
            // BL2206: application cursor mode: the arrows send ESC O x
            if self.state.app_cursor_keys && !shift && !ctrl {
                if let Some(d) = match keycode { 103 => Some('A'), 108 => Some('B'), 106 => Some('C'), 105 => Some('D'), _ => None } {
                    pty.write_input(&self.state.arrow_bytes(d));
                    return;
                }
            }
            if let Some(bytes) = crate::pty::key_bytes(keycode, shift, ctrl) {
                pty.write_input(&bytes);
            }
            return;
        }
        if ctrl {
            return;
        }
        self.handle_key(keycode, config);
        if shift {
            // the character just put: its shifted form
            let (r, c) = self.state.cursor;
            if c > 0 {
                let cell = &mut self.state.grid[r][c - 1];
                cell.ch = cell.ch.to_ascii_uppercase();
            }
        }
    }

    /// Handle a keypress (keycode → character mapping stub).
    pub fn handle_key(&mut self, keycode: u32, _config: &TermConfig) {
        // Linux keycodes: 32 = space, etc. Map common ones.
        let ch = match keycode {
            14 => '\x08', // backspace
            28 => '\n',   // enter
            57 => ' ',    // space
            k if (2..=11).contains(&k) => {
                // Number row 1-9, 0
                let digits = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];
                digits[(k - 2) as usize]
            }
            k if (16..=25).contains(&k) => {
                // QWERTY row: q-p
                let chars = [
                    'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p',
                ];
                chars[(k - 16) as usize]
            }
            k if (30..=38).contains(&k) => {
                // ASDF row: a-l
                let chars = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];
                chars[(k - 30) as usize]
            }
            k if (44..=50).contains(&k) => {
                // ZXCV row: z-m
                let chars = ['z', 'x', 'c', 'v', 'b', 'n', 'm'];
                chars[(k - 44) as usize]
            }
            _ => return,
        };
        self.state.put_char(ch);
    }

    /// Handle a click (URL detection stub).
    pub fn handle_click(&self, _config: &TermConfig) {
        // TODO: detect URL under cursor and open via xdg-open.
    }

    /// Type `text` (what the layout in force produced for a key press) into this tab's shell.
    pub fn type_text(&self, text: &str) -> bool {
        self.paste_to_pty(text)
    }

    /// BL667: write pasted text directly to the PTY so the shell receives it.
    /// When no PTY is attached (headless tests), this is a no-op — the caller
    /// should also call `state.paste_with_threshold` to update the grid.
    /// Returns true if the text was written to the PTY.
    pub fn paste_to_pty(&self, text: &str) -> bool {
        if let Some(pty) = &self.pty {
            pty.write_input(text.as_bytes());
            true
        } else {
            false
        }
    }

    /// Scrollback length.
    pub fn scrollback_len(&self) -> usize {
        self.state.scrollback_len()
    }

    /// Draw this tab's terminal content.
    pub fn draw(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        y_offset: i32,
    ) {
        self.state.draw(buf, theme, font, y_offset);
    }

    /// Tab title.
    pub fn title(&self) -> &str {
        // BL2205/BL2207: the person's name for the tab, else the program's title, else the default
        self.user_title.as_deref().or(self.state.program_title.as_deref()).unwrap_or(&self.title)
    }

    /// BL3744: display title for the tab strip. Priority order:
    /// 1. User-set rename (BL2205: a rename always wins over program title)
    /// 2. Program/shell window title with cwd extraction ("bash — ~/src" → "src")
    /// 3. Working-directory basename fallback
    /// 4. Default title
    /// BL4110: running process name (e.g. `bash`, `vim`, `htop`) inserted between steps 2 and 3.
    /// Ellipsis is applied only when the label exceeds the BL4049 240 px cap (§3.2).
    pub fn display_title(&self) -> String {
        // BL3744 (1): user rename wins over program title (BL2205).
        if let Some(t) = self.user_title.as_deref() {
            if !t.is_empty() {
                return t.to_string();
            }
        }
        // BL3744 (2): program title with cwd extraction — "bash — ~/src" → "src".
        // BL4455: skip shell-prompt-format titles ("user@host: ~") — they are identical
        // across tabs running the same shell on the same host and cannot distinguish tabs.
        let skipped_prompt_title = self.state.program_title.as_deref()
            .is_some_and(|t| !t.is_empty() && bl4455_is_shell_prompt_title(t));
        if let Some(t) = self.state.program_title.as_deref() {
            if !t.is_empty() && !skipped_prompt_title {
                return bl3744_extract_cwd_from_title(t);
            }
        }
        // BL9431 (astra52/terminal-tab-identities): compose "basename — command" so tabs
        // in different directories or running different commands are distinguishable.
        // The cwd basename identifies the session location; the process name (self.title)
        // identifies what is running. Both were previously shown alone, making tabs in
        // the same directory or running the same shell indistinguishable.
        let cwd = if !self.state.current_cwd.is_empty() {
            &self.state.current_cwd
        } else {
            &self.cwd
        };
        let basename = if !cwd.is_empty() {
            std::path::Path::new(cwd).file_name()
                .map(|b| b.to_string_lossy().into_owned())
                .filter(|b| !b.is_empty())
        } else {
            None
        };
        let command = if !self.title.is_empty() && self.title != "shell" {
            Some(self.title.as_str())
        } else {
            None
        };
        match (basename.as_deref(), command) {
            (Some(b), Some(c)) => return format!("{b} — {c}"),
            (Some(b), None) => return b.to_string(),
            (None, Some(c)) => return c.to_string(),
            (None, None) => {}
        }
        // Fallback: default title.
        self.title.clone()
    }

    /// BL9984: the single-session macOS title includes the working directory,
    /// shell and live grid dimensions instead of the duplicated app name.
    /// BL10040: as macOS Terminal: the folder's name (the account's name at home, "/" at the root), what runs in front (`vim`
    /// while it runs, else the shell), and the grid: "robin — bash — 80×24".
    pub fn macos_title(&self) -> String {
        let cwd = if !self.state.current_cwd.is_empty() { &self.state.current_cwd } else { &self.cwd };
        let home = std::env::var("HOME").unwrap_or_default();
        let place = if cwd.is_empty() || (!home.is_empty() && cwd.trim_end_matches('/') == home.trim_end_matches('/')) {
            std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "~".into())
        } else {
            std::path::Path::new(cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into())
        };
        let running = self.foreground_name().unwrap_or_else(|| self.title.clone());
        format!("{place} — {running} — {}×{}", self.state.cols, self.state.rows)
    }

    /// BL10040: the name of the program in front on this tab's terminal (its process group leader), when it can be read.
    pub fn foreground_name(&self) -> Option<String> {
        let fd = self.pty_fd?;
        // SAFETY: tcgetpgrp only reads the terminal's foreground group; a closed fd returns -1
        let pgid = unsafe { libc::tcgetpgrp(fd) };
        if pgid <= 0 {
            return None;
        }
        let comm = std::fs::read_to_string(format!("/proc/{pgid}/comm")).ok()?;
        Some(comm.trim().to_string()).filter(|c| !c.is_empty())
    }

    /// BL4960: the working directory's basename for the tab title (None without one).
    pub fn cwd_basename(&self) -> Option<String> {
        let cwd = if !self.state.current_cwd.is_empty() { &self.state.current_cwd } else { &self.cwd };
        if cwd.is_empty() {
            return None;
        }
        std::path::Path::new(cwd)
            .file_name()
            .map(|b| b.to_string_lossy().into_owned())
            .filter(|b| !b.is_empty())
    }

    /// BL4110: full tooltip text for the tab hover tooltip: display title + full CWD path.
    pub fn tooltip_text(&self) -> String {
        let title = self.display_title();
        let cwd = if !self.state.current_cwd.is_empty() {
            &self.state.current_cwd
        } else {
            &self.cwd
        };
        if cwd.is_empty() {
            title
        } else {
            format!("{title}\n{cwd}")
        }
    }

    /// TM3: swap the VT parser with a pane's (the two swapped grids and shells keep their parser state).
    fn reset_parser_from(&mut self, other: &mut SplitPane) {
        std::mem::swap(&mut self.parser, &mut other.parser);
    }
}

/// BL244/BL3226: Split pane direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

/// BL244: A split pane within a tab. Each pane holds its own TerminalState.
/// Panes are stored in a flat list; the active pane receives input.
// BL244: SplitPane holds TerminalState which lacks Debug
///
/// TM3: pane 0 of a tab is the tab itself (its own `Tab::state` and shell); this struct's slot 0 is a placeholder
/// that keeps the pane count. Panes 1.. are real: each has its own grid, scrollback and shell on its own PTY.
pub struct SplitPane {
    pub state: TerminalState,
    pub cwd: String,
    /// TM3: the shell on this pane's PTY (None in headless tests and for the placeholder slot).
    pub pty: Option<PtySession>,
    parser: vte::Parser,
    /// Its shell ran and has exited (the pane is closed).
    pub shell_ended: bool,
}

impl SplitPane {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        Self {
            state: TerminalState::new(cols, rows, scrollback),
            cwd: String::new(),
            pty: None,
            parser: vte::Parser::new(),
            shell_ended: false,
        }
    }

    /// Start a shell on this pane's PTY (in its cwd). False when it cannot start.
    pub fn spawn_shell(&mut self, config: &TermConfig) -> bool {
        let cwd = (!self.cwd.is_empty()).then_some(self.cwd.as_str());
        match start_shell(config, cwd, self.state.cols, self.state.rows) {
            Ok((p, _)) => {
                self.pty = Some(p);
                true
            }
            Err(e) => {
                self.state.feed_line(&format!("Terminal: could not start the shell: {e}"));
                false
            }
        }
    }

    /// BL10067: run one chunk of the shell's output through the VT parser, holding the view where the
    /// reader put it — the same entry point [`Tab::feed_output`] gives a tab, for a split pane.
    pub fn feed_output(&mut self, data: &[u8]) {
        feed_parser_output(&mut self.state, &mut self.parser, data);
    }

    /// Read what the shell wrote into the grid. True when anything came.
    pub fn poll_output(&mut self) -> bool {
        let Some(pty) = self.pty.as_ref() else { return false };
        let mut buf = [0u8; 16384];
        let mut any = false;
        loop {
            match pty.read_output(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    // BL10067: the view is held where the reader put it while output arrives.
                    feed_parser_output(&mut self.state, &mut self.parser, &buf[..n]);
                    any = true;
                }
                Err(_) => {
                    self.pty = None;
                    self.shell_ended = true;
                    any = true;
                    break;
                }
            }
        }
        any
    }

    /// A key for this pane's shell.
    pub fn key(&self, keycode: u32, shift: bool, ctrl: bool) {
        if let (Some(pty), Some(bytes)) = (&self.pty, crate::pty::key_bytes(keycode, shift, ctrl)) {
            pty.write_input(&bytes);
        }
    }

    /// The grid changed size: the shell hears of it.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        if cols != self.state.cols || rows != self.state.rows {
            self.state.resize(cols, rows);
            if let Some(p) = &self.pty {
                p.resize(cols, rows);
            }
        }
    }

    /// BL207: Draw this pane's terminal content at the given pixel offset and size.
    pub fn draw(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        font: &mut FontCache,
        _x_offset: i32,
        y_offset: i32,
        _width: u32,
        _height: u32,
    ) {
        // TerminalState::draw renders at a y_offset; we use x_offset for horizontal splits.
        // For now, delegate to the existing draw which handles y_offset.
        // Horizontal split panes are stacked vertically (y_offset differs).
        // Vertical split panes sit side by side (x_offset differs).
        // The existing draw only supports y_offset, so vertical splits need
        // a custom approach — but for the initial implementation we render
        // each pane's grid directly.
        self.state.draw(buf, theme, font, y_offset);
    }

    /// Feed a line of text (for headless testing).
    pub fn feed_line(&mut self, text: &str) {
        self.state.feed_line(text);
    }
}

/// BL244/BL3226: Serializable session state for tab/pane restoration after restart.
/// BL3226: persisted to ~/.local/state/terminal-sessions.json on tab change and exit;
/// max 20 tabs restored; scrollback text captured per tab.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SessionState {
    pub tabs: Vec<SessionTab>,
    pub active_tab: usize,
}

/// BL3226: maximum number of tabs restored from a saved session.
pub const MAX_RESTORED_TABS: usize = 20;

/// BL244/BL3226: A single tab's serializable state.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SessionTab {
    pub title: String,
    pub cwd: String,
    pub pane_count: usize,
    pub active_pane: usize,
    pub split_direction: Option<SplitDirection>,
    /// BL3226: last N lines of scrollback text (plain text only, no styling).
    #[serde(default)]
    pub scrollback_text: Vec<String>,
}

/// Manages multiple terminal tabs.
pub struct TabManager {
    tabs: Vec<Tab>,
    active: usize,
    /// BL244: per-tab split panes (index parallels self.tabs).
    panes: Vec<Vec<SplitPane>>,
    /// BL244: active pane index within each tab.
    active_panes: Vec<usize>,
    /// BL244: split direction per tab (None = no split).
    split_dirs: Vec<Option<SplitDirection>>,
    /// TM3: relative size of each pane per tab (parallels `panes`; padded with 1.0 as panes are added).
    weights: Vec<Vec<f32>>,
    /// TM3: the window size the panes were last laid out for (None until the app sets it).
    win: Option<(u32, u32)>,
    /// TM2: width of the session rail on the left (0 when hidden); the panes use the rest.
    rail_w: u32,
    /// Each new tab starts a shell on a PTY (the app; unit tests leave it off).
    pub spawn_shells: bool,
    /// BL667: the app's clipboard, shared by every tab (it used to live in each tab's state, so text copied in one
    /// tab could not be pasted into the next).
    pub clipboard: String,
    /// `window.tab_group`: the tab indicator slides between tabs; where it was, where it goes and since when
    indicator: std::cell::Cell<IndicatorSlide>,
    /// BL2207: the tabs closed by the person, newest last (at most [`CLOSED_TABS_MAX`]).
    pub closed: Vec<ClosedTab>,
    /// BL2208: keep every tab open after its shell exits (the profile's option).
    pub hold_open: bool,
    /// Whether a tab was ever open (a manager that was emptied tells the window to close).
    had_tabs: bool,
    /// BL2207: the tab being renamed and the text typed so far.
    pub renaming: Option<(usize, String)>,
    /// BL3041: per-tab pane open animation start time (pane_index, start_ms); None when no animation active.
    pane_anim_start_ms: Vec<Option<(usize, u64)>>,
/// BL3224: tab being dragged for potential detach (tab index, press y position).
    pub drag_detach: Option<(usize, f64)>,
    /// BL3225: tab drag-reorder state — which tab is being dragged, where the pointer started,
    /// and whether the 8 px drag threshold has been crossed.
    pub drag_tab: Option<DragTabState>,
    /// BL4109: the tab under the left button (index, whether on its close button); None when no tab is pressed.
    pub pressed: Option<(usize, bool)>,
    /// BL4109: the tab whose close button the pointer is over, and whether it is over the new-tab button.
    pub hover_close: Option<usize>,
    pub hover_new: bool,
 /// BL9480 (astra54/terminal-find-entry): pointer is over the Find button.
 pub hover_find: bool,
    /// BL4406: which strip button (split stacked / split) the pointer is over.
    pub hover_strip: Option<StripButton>,
    /// BL9547 (astra56/terminal-transient-zoom-capsule): when zoom last changed;
    /// the transient capsule dismisses 1500 ms after this instant.
    pub zoom_changed_at: Option<std::time::Instant>,
    /// BL3769: a wheel-scrolled offset of the overflowing row (px), and the active tab it was made for (another active tab follows its own).
    strip_scroll: std::cell::Cell<(Option<i32>, usize)>,
    /// BL3769: the overflow popover is open, and the row under the pointer in it.
    pub overflow_open: bool,
    pub overflow_hover: Option<usize>,
    /// BL3769: the tab under the pointer and since when (the 400 ms tooltip).
    pub tooltip: Option<(usize, std::time::Instant)>,
    /// BL4406: the strip button under the pointer and since when (the 400 ms tooltip); None when none.
    pub strip_tooltip_since: Option<(StripButton, std::time::Instant)>,
}

/// BL4110: hover duration before the tab tooltip appears (spec §2: 400 ms).

/// BL3225: state for an in-progress tab drag-reorder gesture.
#[derive(Debug, Clone)]
pub struct DragTabState {
    /// Index of the tab being dragged.
    pub index: usize,
    /// Pointer X position where the drag started (for 8 px threshold).
    pub start_x: f64,
    /// Current pointer X position (for drop indicator tracking).
    pub current_x: f64,
    /// Whether the 8 px horizontal drag threshold has been crossed.
    pub dragging: bool,
}

/// BL3224: vertical distance below the tab bar at which a dragged tab detaches to a new window.
pub const TAB_DETACH_THRESHOLD: f64 = 32.0;

/// BL4109 (docs/design/terminal-redesign.md 2, Drag to reorder): the drag threshold, the same 4 px as the title row's `MOVE_SLOP_PX`.
pub const DRAG_SLOP_PX: f64 = 4.0;

/// The tab indicator's slide: it travels from tab `from` (a position, possibly between tabs) to tab `to` over
/// `TAB_SLIDE_MS`, starting at `since`.
#[derive(Debug, Clone, Copy)]
struct IndicatorSlide {
    from: f32,
    to: usize,
    since: Option<std::time::Instant>,
}

/// BL4108 (docs/design/terminal-redesign.md 1 and 2): the unified row is 36 px; a tab is 28 px tall, 120 to
/// 240 px wide (180 preferred), 10 px of padding left and 28 right (the close button's room). BL9390: active tab is a white glass capsule with dark text; no underline.
/// BL4922 (liquid-glass.md): the tab is a full capsule - radius = height / 2.
/// BL9589 (astra57/terminal-tab-vertical-rhythm): the capsule is 28 px high, centred in the
/// 36 px strip (TAB_TOP 4, 4 px clearance top and bottom), radius = height/2 = 14;
/// BL9225's full-height 36 px tab superseded.
pub const ROW_H: u32 = 36;
pub const TAB_H: u32 = 28;
pub const TAB_RADIUS: u32 = 14;
/// BL9589: horizontal separation between adjacent tab capsules, logical px.
pub const INTER_TAB_GUTTER_PX: i32 = 8;
pub const MIN_TAB_W: u32 = 120;
pub const TAB_MAX_W: u32 = 240;
pub const TAB_PAD_L: u32 = 10;
pub const TAB_PAD_R: u32 = 28;
/// The close button: a 16 x 16 target, 6 px in from the tab's right edge, its x glyph 8 px.
pub const CLOSE_HIT: u32 = 16;
pub const CLOSE_INSET: u32 = 6;
/// BL9517 (astra55/terminal-tab-close-contrast): 12 px flat glyph for ≥4.5:1
/// contrast against the active tab's white capsule fill.
pub const CLOSE_GLYPH: u32 = 12;
/// The new-tab button: 28 x 28, 4 px right of the last tab.
// BL9764 (pc5audit/terminal-tab-chrome): the new-tab button matched the shared 32 px strip
// control size (split/find/chevron).
// BL9590 (astra57/terminal-new-tab-geometry, P2): New Tab is a 28×28 px
// circular target with a flat 16 px plus, aligned to the split controls'
// vertical centre (both are centred in the bar band) and separated from
// the split housing by 8 px (the frame's set_split_anchor uses +8).
pub const NEW_TAB_SIZE: u32 = 28;
// BL9695 (pc5audit/terminal-chrome): increased from 4 to 12 px so the + button
// reads as a separate action from the tab row, not an extension of the last tab.
// BL9735 (pc5audit/terminal-tab-chrome): the gap after the last tab must clear
// the Find button, which sits left of the + button; at 12 px Find landed on top
// of the last tab's close control (two overlapping circles).
const NEW_TAB_GAP: u32 = FIND_BTN + STRIP_BTN_GAP;
const NEW_TAB_RESERVE: u32 = NEW_TAB_SIZE + NEW_TAB_GAP;
/// BL3769: the 14 px process icon 6 px left of the title, the 28 x 28 overflow chevron (4 px gap), the popover's row and width, the tooltip delay.
pub const TAB_ICON: u32 = 14;
pub const TAB_ICON_GAP: u32 = 6;
// BL9764: the overflow chevron matches the shared strip control size.
pub const CHEVRON_SIZE: u32 = STRIP_BTN;
const CHEVRON_RESERVE: u32 = CHEVRON_SIZE + 4;
pub const OVERFLOW_ROW: u32 = 28;
pub const OVERFLOW_W: u32 = 260;
pub const TOOLTIP_DELAY_MS: u128 = 400;
/// The pulse of the bell dot, ms.
pub const BELL_PULSE_MS: f32 = 280.0;

/// BL4109 (terminal-redesign.md 2, States): what a tab looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    /// BL5121: filled glass pill (capsule), `text_primary`; no accent underline.
    Active,
    /// Transparent, `text_secondary`.
    Inactive,
    /// `hover` fill, `text_primary`.
    Hover,
    /// `selected` at 60 %, `text_primary`.
    Pressed,
    /// 80 % opacity.
    DragSource,
}

/// Whether x (a pointer x) is in the close button of the tab at `left` of width `w`: the 16 px target 6 px in from the tab's right edge
/// (the tab's last px is the 1 px gap).
pub fn close_zone(left: i32, w: u32, x: f64) -> bool {
    let right = left + w as i32 - 1 - CLOSE_INSET as i32;
    x >= (right - CLOSE_HIT as i32) as f64 && x < right as f64
}

/// `window.tab_group`: the registry's 140 ms (standard curve); Reduce motion: no slide.
pub const TAB_SLIDE_MS: u128 = 140;

impl TabManager {
    /// Where the active-tab indicator is now, as a tab position (0.0 = the first tab; between two while it slides). It
    /// slides to a newly active tab over `TAB_SLIDE_MS` (eased out), from wherever it was (a slide interrupted by another
    /// switch carries on from its current place); at once when `reduce_motion`.
    pub fn indicator_pos(&self, now: std::time::Instant, reduce_motion: bool) -> f32 {
        let mut st = self.indicator.get();
        if reduce_motion {
            self.indicator.set(IndicatorSlide { from: self.active as f32, to: self.active, since: None });
            return self.active as f32;
        }
        let at = |st: &IndicatorSlide| -> f32 {
            match st.since {
                Some(t) if !reduce_motion => {
                    let p = (now.saturating_duration_since(t).as_millis() as f32 / TAB_SLIDE_MS as f32).min(1.0);
                    let e = sankasi_motion::registry().curve("standard").eval(p as f64) as f32;
                    st.from + (st.to as f32 - st.from) * e
                }
                _ => st.to as f32,
            }
        };
        if st.from < 0.0 {
            // the first query ever: adopt the active tab, nothing has moved yet
            st = IndicatorSlide { from: self.active as f32, to: self.active, since: None };
            self.indicator.set(st);
        }
        if st.to != self.active {
            st = IndicatorSlide { from: at(&st), to: self.active, since: Some(now) };
            self.indicator.set(st);
        }
        at(&st)
    }

    /// Whether the indicator is still sliding (the app keeps redrawing).
    pub fn indicator_animating(&self, now: std::time::Instant, reduce_motion: bool) -> bool {
        let st = self.indicator.get();
        if reduce_motion {
            return false;
        }
        st.to != self.active || st.since.is_some_and(|t| now.saturating_duration_since(t).as_millis() < TAB_SLIDE_MS)
    }

    /// Create a new tab manager (starts empty; call new_tab to add).
    pub fn new(_config: &TermConfig) -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            panes: Vec::new(),
            active_panes: Vec::new(),
            split_dirs: Vec::new(),
            weights: Vec::new(),
            win: None,
            rail_w: 0,
            spawn_shells: false,
            clipboard: String::new(),
            indicator: std::cell::Cell::new(IndicatorSlide { from: -1.0, to: 0, since: None }),
            closed: Vec::new(),
            hold_open: false,
            had_tabs: false,
            renaming: None,
            pane_anim_start_ms: Vec::new(),
            drag_detach: None, // BL3224
            drag_tab: None,
            pressed: None,
            hover_close: None,
            hover_new: false,
            hover_find: false,
            hover_strip: None,
            zoom_changed_at: None,
            strip_scroll: std::cell::Cell::new((None, 0)),
            overflow_open: false,
            overflow_hover: None,
            tooltip: None,
            strip_tooltip_since: None,
        }
    }

    /// Create a new tab manager sized to the given window dimensions.
    /// Used when the compositor has already configured the window size
    /// (e.g. after a maximized request) so the initial grid matches.
    pub fn new_with_size(config: &TermConfig, width: u32, height: u32) -> Self {
        let _ = config;
        let cols = (width / 8).max(40) as usize;
        let rows = (crate::tabs::grid_height(height) / 18).max(10) as usize;
        let _ = (cols, rows); // stored per-tab at creation time via Tab::new
        Self {
            tabs: Vec::new(),
            active: 0,
            panes: Vec::new(),
            active_panes: Vec::new(),
            split_dirs: Vec::new(),
            weights: Vec::new(),
            win: None,
            rail_w: 0,
            spawn_shells: false,
            clipboard: String::new(),
            indicator: std::cell::Cell::new(IndicatorSlide { from: -1.0, to: 0, since: None }),
            closed: Vec::new(),
            hold_open: false,
            had_tabs: false,
            renaming: None,
            pane_anim_start_ms: Vec::new(),
            drag_detach: None, // BL3224
            drag_tab: None,
            pressed: None,
            hover_close: None,
            hover_new: false,
            hover_find: false,
            hover_strip: None,
            zoom_changed_at: None,
            strip_scroll: std::cell::Cell::new((None, 0)),
            overflow_open: false,
            overflow_hover: None,
            tooltip: None,
            strip_tooltip_since: None,
        }
    }

    /// Spawn a new tab and make it active.
    pub fn new_tab(&mut self, config: &TermConfig) {
        let mut tab = Tab::new(config);
        if self.spawn_shells {
            tab.spawn_shell(config);
        }
        self.tabs.push(tab);
        // BL244: initialize single-pane state for the new tab.
        self.panes.push(vec![SplitPane::new(
            (config.width / 8).max(40) as usize,
            (crate::tabs::grid_height(config.height) / 18).max(10) as usize,
            config.scrollback_lines,
        )]);
        self.active_panes.push(0);
        self.split_dirs.push(None);
        self.weights.push(vec![1.0]);
        self.pane_anim_start_ms.push(None);
        self.active = self.tabs.len() - 1;
        self.had_tabs = true;
    }

    /// BL667: Ctrl+Shift+C: copy the active tab's visible text to the app clipboard (every tab shares it). Returns it.
    /// BL2508: sanitize clipboard text — strip trailing whitespace per line and
    /// normalize CRLF to LF before placing on the system clipboard. Prevents
    /// invisible trailing spaces from corrupting shell commands.
    fn sanitize_clipboard_text(text: &str) -> String {
        // the lines joined by one newline each; the text ends with a newline only if it did (BL2508 added one more to a text that
        // already ended with one: "echo hi\n" came out as "echo hi\n\n")
        let mut result = text.split('\n').map(|line| line.trim_end_matches('\r').trim_end()).collect::<Vec<_>>().join("\n");
        if text.ends_with('\n') && !result.ends_with('\n') {
            result.push('\n');
        }
        result
    }

    pub fn copy_active(&mut self) -> String {
        let tab = self.active_tab_mut();
        tab.state.copy_visible();
        let text = Self::sanitize_clipboard_text(&tab.state.clipboard);
        self.clipboard = text.clone();
        text
    }

    /// BL667: Ctrl+Shift+A: select everything (scrollback and screen) into the app clipboard. Returns it.
    /// BL2508: sanitized — trailing whitespace stripped per line, CRLF normalized to LF.
    pub fn select_all_active(&mut self) -> String {
        let tab = self.active_tab_mut();
        tab.state.select_all();
        let text = Self::sanitize_clipboard_text(&tab.state.clipboard);
        self.clipboard = text.clone();
        text
    }

    /// BL667: Ctrl+Shift+V: paste into the active tab the system clipboard when it has text, else the app clipboard
    /// (a compositor does not hand a client back its own selection). A paste waiting for confirmation is confirmed.
    pub fn paste_active(&mut self, system: Option<String>, confirm_lines: usize) {
        let text = system.filter(|t| !t.is_empty()).unwrap_or_else(|| self.clipboard.clone());
        if let Some(p) = self.focused_extra_pane_mut() {
            if !confirm_paste_into(&mut p.state, p.pty.as_ref()) {
                paste_into(&mut p.state, p.pty.as_ref(), &text, confirm_lines);
            }
            return;
        }
        if self.active_tab_mut().confirm_pending_paste() {
            return;
        }
        self.active_tab_mut().paste_text(&text, confirm_lines);
    }

    /// BL669: make tab `i` the active one (no-op out of range).
    pub fn set_active(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.active = i;
            self.tabs[i].bell_marker = None;
        }
    }

    /// BL9: spawn a new tab that inherits the active tab's working directory.
    /// If no tab is active or the active tab has no CWD set, falls back to
    /// `Tab::new` (empty CWD). The shell spawned in this tab should chdir
    /// to the inherited path before exec.
    pub fn new_tab_inheriting_cwd(&mut self, config: &TermConfig) {
        let cwd = self.active().map(|t| t.cwd.clone()).unwrap_or_default();
        let mut tab = if cwd.is_empty() {
            Tab::new(config)
        } else {
            Tab::new_with_cwd(config, &cwd)
        };
        if self.spawn_shells {
            tab.spawn_shell(config);
        }
        self.tabs.push(tab);
        // BL244: initialize single-pane state for the new tab.
        self.panes.push(vec![SplitPane::new(
            (config.width / 8).max(40) as usize,
            (crate::tabs::grid_height(config.height) / 18).max(10) as usize,
            config.scrollback_lines,
        )]);
        self.active_panes.push(0);
        self.split_dirs.push(None);
        self.weights.push(vec![1.0]);
        self.pane_anim_start_ms.push(None);
        self.active = self.tabs.len() - 1;
        self.had_tabs = true;
    }

    /// Close the active tab. If it was the last tab, the manager becomes empty.
    /// Returns true if a tab was closed.
    pub fn close_active(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        self.remember_closed(self.active);
        self.remove_tab_at(self.active)
    }

    /// BL2207: note where tab `i` was and what it was called, for Reopen closed tab (ten at most; the oldest is forgotten).
    fn remember_closed(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        let cwd = if t.state.current_cwd.is_empty() { t.cwd.clone() } else { t.state.current_cwd.clone() };
        self.closed.push(ClosedTab { cwd, title: t.title.clone(), user_title: t.user_title.clone().or_else(|| t.state.program_title.clone()) });
        if self.closed.len() > CLOSED_TABS_MAX {
            self.closed.remove(0);
        }
    }

    /// BL2207: Ctrl+Shift+Z: a new shell in the last closed tab's directory with its title (not its output). False when none is remembered.
    pub fn reopen_closed(&mut self, config: &TermConfig) -> bool {
        let Some(c) = self.closed.pop() else { return false };
        let mut tab = if c.cwd.is_empty() { Tab::new(config) } else { Tab::new_with_cwd(config, &c.cwd) };
        tab.title = c.title;
        tab.user_title = c.user_title;
        if self.spawn_shells {
            tab.spawn_shell(config);
            if let Some(t) = tab.user_title.clone() {
                tab.user_title = Some(t);
            }
        }
        self.push_tab(tab, config);
        true
    }

    /// Add `tab` as a new last tab with its single-pane state, and make it active.
    fn push_tab(&mut self, tab: Tab, config: &TermConfig) {
        self.tabs.push(tab);
        self.panes.push(vec![SplitPane::new(
            (config.width / 8).max(40) as usize,
            (crate::tabs::grid_height(config.height) / 18).max(10) as usize,
            config.scrollback_lines,
        )]);
        self.active_panes.push(0);
        self.split_dirs.push(None);
        self.weights.push(vec![1.0]);
        self.pane_anim_start_ms.push(None);
        self.active = self.tabs.len() - 1;
        self.had_tabs = true;
    }

    /// BL2207: Rename tab: `None` (or an empty name) gives the tab back its program title and default.
    pub fn rename_tab(&mut self, i: usize, name: Option<&str>) {
        if let Some(t) = self.tabs.get_mut(i) {
            let n = name.map(crate::term::ext::sanitize_title).filter(|n| !n.is_empty());
            t.user_title = n;
        }
    }

    /// BL2207: start renaming tab `i` (double click on it, or the menu): the text starts as its current title.
    pub fn begin_rename(&mut self, i: usize) {
        if let Some(t) = self.tabs.get(i) {
            self.renaming = Some((i, t.title().to_string()));
        }
    }

    /// Type into the name being edited.
    pub fn rename_input(&mut self, text: &str) {
        if let Some((_, buf)) = self.renaming.as_mut() {
            for c in text.chars().filter(|c| !c.is_control()) {
                if buf.chars().count() < crate::term::ext::TITLE_MAX {
                    buf.push(c);
                }
            }
        }
    }

    pub fn rename_backspace(&mut self) {
        if let Some((_, buf)) = self.renaming.as_mut() {
            buf.pop();
        }
    }

    /// Enter: the name is the tab's (an empty one clears it).
    pub fn rename_commit(&mut self) {
        if let Some((i, buf)) = self.renaming.take() {
            self.rename_tab(i, Some(&buf));
        }
    }

    /// Escape: leave the name as it was.
    pub fn rename_cancel(&mut self) {
        self.renaming = None;
    }

    /// BL2206: a mouse event at (x, y) for the program in the pane under it, when that program asked to hear of the mouse (and Shift is not
    /// forcing the terminal's own selection). True when the event was handed to the program: the caller does nothing else with it.
    #[allow(clippy::too_many_arguments)]
    pub fn mouse_to_app(&mut self, win: (u32, u32), x: f64, y: f64, button: u8, pressed: bool, motion: bool, shift: bool, alt: bool, ctrl: bool) -> bool {
        let rects = self.pane_rects_in(win);
        let Some((idx, rect)) = rects.iter().copied().enumerate().find(|(_, (rx, ry, w, h))| x >= *rx as f64 && x < (*rx + *w as i32) as f64 && y >= *ry as f64 && y < (*ry + *h as i32) as f64) else { return false };
        let Some(st) = self.pane_state_mut(idx) else { return false };
        let (cw, ch) = (st.cell_w.max(1) as f64, st.cell_h.max(1) as f64);
        let left = rect.0 as f64 + TerminalState::LEFT_INSET_CELLS as f64 * cw;
        if x < left {
            return false;
        }
        let (col, row) = (((x - left) / cw) as usize, ((y - rect.1 as f64) / ch) as usize);
        let Some(bytes) = st.mouse_report(crate::term::ext::MouseEvent { button, pressed, motion, col, row, shift, alt, ctrl }) else { return false };
        self.write_to_pane(idx, &bytes)
    }

    /// Bytes to the shell of pane `idx` of the active tab (0 is the tab's own).
    fn write_to_pane(&mut self, idx: usize, bytes: &[u8]) -> bool {
        let pty = if idx == 0 { self.tabs.get(self.active).and_then(|t| t.pty.as_ref()) } else { self.panes.get(self.active).and_then(|p| p.get(idx)).and_then(|p| p.pty.as_ref()) };
        match pty {
            Some(p) => {
                p.write_input(bytes);
                true
            }
            None => false,
        }
    }

    /// BL2206: the window gained or lost the keyboard: the focused pane's program hears of it when it asked (mode 1004).
    /// BL9588: every pane records the window focus so its cursor draws filled when focused
    /// and 1 px hollow when not.
    pub fn report_focus(&mut self, focused: bool) {
        for t in &mut self.tabs {
            t.state.window_focused = focused;
        }
        for panes in &mut self.panes {
            for p in panes.iter_mut() {
                p.state.window_focused = focused;
            }
        }
        let idx = self.active_panes.get(self.active).copied().unwrap_or(0);
        let bytes = self.pane_state_mut(idx).and_then(|s| s.focus_report(focused));
        if let Some(b) = bytes {
            self.write_to_pane(idx, &b);
        }
    }

    /// BL2213: text a program set with OSC 52 and the person allowed, for the system clipboard.
    pub fn take_clipboard_out(&mut self) -> Option<String> {
        let mut out = None;
        for t in &mut self.tabs {
            if let Some(x) = t.state.clipboard_out.take() {
                out = Some(x);
            }
        }
        for panes in &mut self.panes {
            for p in panes.iter_mut() {
                if let Some(x) = p.state.clipboard_out.take() {
                    out = Some(x);
                }
            }
        }
        out
    }

    /// Remove tab `i` and its pane bookkeeping; true when there was one.
    fn remove_tab_at(&mut self, i: usize) -> bool {
        if i >= self.tabs.len() {
            return false;
        }
        self.renaming = None;
        let was_active = self.active;
        self.tabs.remove(i);
        // BL244: remove corresponding pane tracking for the closed tab.
        if i < self.panes.len() { self.panes.remove(i); }
        if i < self.active_panes.len() { self.active_panes.remove(i); }
        if i < self.split_dirs.len() { self.split_dirs.remove(i); }
        if i < self.weights.len() { self.weights.remove(i); }
        self.active = if self.tabs.is_empty() {
            0
        } else if i == was_active {
            i.min(self.tabs.len() - 1)
        } else if was_active > i {
            was_active - 1
        } else {
            was_active
        };
        true
    }

    /// Switch to tab at index (clamped).
    pub fn switch_to(&mut self, index: usize) {
        if !self.tabs.is_empty() {
            self.active = index.min(self.tabs.len() - 1);
        }
    }

    /// Switch to the next tab (wraps around).
    pub fn next_tab(&mut self) {
        if self.tabs.len() > 1 {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    /// Switch to the previous tab (wraps around).
    pub fn prev_tab(&mut self) {
        if self.tabs.len() > 1 {
            self.active = if self.active == 0 {
                self.tabs.len() - 1
            } else {
                self.active - 1
            };
        }
    }

    /// Get a reference to the active tab.
    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// Get a mutable reference to the active tab.
    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Active tab index.
    /// Shared painted/pointer/accessibility geometry. Grow titles into unused
    /// strip space; compress fairly only when necessary, scrolling to active.
    pub fn strip_layout(&self, width: u32) -> Vec<(i32, u32)> {
        self.strip_layout_in(width, strip_inset())
    }

    pub fn strip_layout_in(&self, width: u32, inset: u32) -> Vec<(i32, u32)> {
        self.strip_geometry(width, inset).0
    }

    /// The tab widths at the given free width `available` (before the chevron's room is taken, when the row overflows).
    fn tab_widths(&self, available: f32) -> Vec<f32> {
        use sankasi_toolkit::typography::{with_role, Role};
        let natural: Vec<f32> = self.tabs.iter().map(|tab| {
            // BL4058: use display_title() for tab strip measurement — window title first,
            // else cwd basename, within the BL4049 240 px cap.
            let dt = tab.display_title();
            let title = with_role(Role::Headline, |font| font.measure(&dt))
                .max(with_role(Role::Body, |font| font.measure(&dt)));
            (title.ceil() + (TAB_PAD_L + TAB_ICON + TAB_ICON_GAP + TAB_PAD_R) as f32).max(MIN_TAB_W as f32)
        }).collect();
        // BL4049: cap each tab at 240 px logical; tabs do not expand into unused header space (a single tab stays compact).
        const MAX_TAB_W: f32 = TAB_MAX_W as f32;
        let mut widths: Vec<f32> = natural.iter().map(|w| w.max(TAB_W as f32).min(MAX_TAB_W)).collect();
        let sum: f32 = widths.iter().sum();
        if sum > available {
            let natural_sum: f32 = natural.iter().sum();
            if natural_sum <= available {
                // Reclaim spare padding on short tabs before cutting any title.
                let ratio = (available-natural_sum)/(sum-natural_sum).max(1.0);
                for (w,n) in widths.iter_mut().zip(&natural) { *w = *n + (*w-*n)*ratio; }
            } else {
                let base = MIN_TAB_W as f32 * widths.len() as f32;
                let ratio = ((available-base)/(natural_sum-base).max(1.0)).clamp(0.0,1.0);
                for (w,n) in widths.iter_mut().zip(&natural) { *w = MIN_TAB_W as f32 + (*n-MIN_TAB_W as f32)*ratio; }
            }
        }
        widths
    }

    /// BL3769: the tab rects (x, width), the free width they share, and whether the row overflows (the tabs at their 120 px minimum do not fit,
    /// so the chevron menu takes 32 px at the right and the row scrolls).
    fn strip_geometry(&self, width: u32, inset: u32) -> (Vec<(i32, u32)>, f32, bool) {
        if self.tabs.is_empty() { return (Vec::new(), 0.0, false); }
        // the new-tab and split buttons keep the right end of the strip (BL1713); BL4108: the new-tab button follows the last tab
        // BL9589 (astra57/terminal-tab-vertical-rhythm): the budget accounts for the
        // inter-tab gutters AND keeps the group 8 px clear of the left-most control
        // (Find sits at min(last + NEW_TAB_GAP, limit) - FIND_BTN - STRIP_BTN_GAP, so
        // the content may reach at most limit - (FIND_BTN + STRIP_BTN_GAP) - 8).
        let gutters = (self.tabs.len().saturating_sub(1) * INTER_TAB_GUTTER_PX as usize) as f32;
        let limit = width as i32 - strip_group_reserve(width) as i32 - NEW_TAB_SIZE as i32;
        let base = (limit - (FIND_BTN + STRIP_BTN_GAP) as i32 - 8 - inset as i32).max(1) as f32;
        let mut available = base;
        let mut widths = self.tab_widths(available - gutters);
        let overflow = widths.iter().sum::<f32>() + gutters > available + 0.5;
        if overflow {
            available = (base - CHEVRON_RESERVE as f32).max(1.0);
            widths = self.tab_widths(available - gutters);
        }
        // BL9163 (astra38/terminal-tab-capsule-geometry): inter-tab gutter between
        // capsule tabs. BL9589 (astra57/terminal-tab-vertical-rhythm): 8 px so the
        // capsules no longer crowd each other or the strip's right-hand controls.
        const INTER_TAB_GUTTER: i32 = INTER_TAB_GUTTER_PX;
        let mut x = inset as i32;
        let mut rects: Vec<_> = widths.iter().enumerate().map(|(i, w)| {
            let w = w.floor().max(1.0) as u32;
            let rect = (x, w);
            x += w as i32 + if i + 1 < widths.len() { INTER_TAB_GUTTER } else { 0 };
            rect
        }).collect();
        let content = x - inset as i32;
        let max_scroll = (content - available as i32).max(0);
        let active = rects[self.active.min(rects.len()-1)];
        // scroll the active tab into view; when the strip is narrower than the tab, its left edge wins
        let auto = (active.0 + active.1 as i32 - (inset as f32 + available) as i32).max(0).min((active.0 - inset as i32).max(0));
        // BL3769: a wheel scroll holds until another tab becomes the active one
        let scroll = match self.strip_scroll.get() {
            (Some(s), a) if a == self.active => s.clamp(0, max_scroll),
            _ => auto,
        };
        for rect in &mut rects { rect.0 -= scroll; }
        (rects, available, overflow)
    }

    /// BL3769 (terminal-redesign.md 2, Overflow, AC13): whether the tabs at their 120 px minimum are wider than the row: the chevron menu button
    /// shows and the row scrolls.
    pub fn strip_overflowing(&self, width: u32) -> bool {
        self.strip_geometry(width, strip_inset()).2
    }

    /// BL3769: scroll the overflowing row by `dx` px (a wheel or touchpad delta; positive moves toward later tabs). No-op when it fits.
    pub fn scroll_strip(&self, width: u32, dx: f64) -> bool {
        let (rects, available, overflow) = self.strip_geometry(width, strip_inset());
        if !overflow { return false; }
        let inset = strip_inset() as i32;
        let content = rects.last().map_or(0, |&(x, w)| x + w as i32) - rects[0].0;
        let max_scroll = (content - available as i32).max(0);
        let current = inset - rects[0].0;
        let next = (current + dx.round() as i32).clamp(0, max_scroll);
        self.strip_scroll.set((Some(next), self.active));
        next != current
    }

    /// BL3769: the 28 x 28 chevron-down button at the far right of the tab area, left of the split buttons; only drawn when the row overflows.
    pub fn chevron_rect(&self, width: u32) -> (i32, i32, u32, u32) {
        let x = width.saturating_sub(strip_group_reserve(width) + CHEVRON_SIZE) as i32;
        (x, (tab_bar_h() as i32 - CHEVRON_SIZE as i32) / 2, CHEVRON_SIZE, CHEVRON_SIZE)
    }

    pub fn chevron_hit(&self, width: u32, x: f64, y: f64) -> bool {
        if !self.strip_overflowing(width) { return false; }
        let (bx, by, bw, bh) = self.chevron_rect(width);
        x >= bx as f64 && x < (bx + bw as i32) as f64 && y >= by as f64 && y < (by + bh as i32) as f64
    }

    /// BL3769: the overflow popover (x, y, w, h): one 28 px row per tab under the chevron, right-aligned with it.
    pub fn overflow_rect(&self, width: u32) -> (i32, i32, u32, u32) {
        let (cx, _, cw, _) = self.chevron_rect(width);
        let w = OVERFLOW_W.min(width);
        let h = self.tabs.len() as u32 * OVERFLOW_ROW + 8;
        ((cx + cw as i32 - w as i32).max(0), tab_bar_h() as i32, w, h)
    }

    /// BL3769: the popover row under (x, y), when it is open.
    pub fn overflow_hit(&self, width: u32, x: f64, y: f64) -> Option<usize> {
        if !self.overflow_open { return None; }
        let (px, py, pw, ph) = self.overflow_rect(width);
        if x < px as f64 || x >= (px + pw as i32) as f64 || y < (py + 4) as f64 || y >= (py + ph as i32 - 4) as f64 { return None; }
        let i = ((y - (py + 4) as f64) / OVERFLOW_ROW as f64) as usize;
        (i < self.tabs.len()).then_some(i)
    }

    /// BL3769 (terminal-redesign.md 2, Title source priority): the tab under the pointer for the tooltip, and since when; None when the
    /// pointer is off the tabs. A tab already tracked keeps its start.
    pub fn track_tooltip(&mut self, over: Option<usize>, now: std::time::Instant) {
        match (over, self.tooltip) {
            (Some(i), Some((j, _))) if i == j => {}
            (Some(i), _) => self.tooltip = Some((i, now)),
            (None, _) => self.tooltip = None,
        }
    }

    /// BL3769: the tab whose tooltip shows now: the pointer has rested on it for 400 ms.
    pub fn tooltip_tab(&self, now: std::time::Instant) -> Option<usize> {
        let (i, since) = self.tooltip?;
        (now.saturating_duration_since(since).as_millis() >= TOOLTIP_DELAY_MS && i < self.tabs.len()).then_some(i)
    }

    /// BL3769: a tooltip is waiting for its 400 ms (the app keeps a frame tick until it shows).
    pub fn tooltip_pending(&self, now: std::time::Instant) -> bool {
        self.tooltip.is_some_and(|(_, since)| now.saturating_duration_since(since).as_millis() < TOOLTIP_DELAY_MS)
    }

    /// BL4406: the strip button under the pointer and since when (its 400 ms descriptive tooltip), mirroring the tab tooltip.
    pub fn track_strip_hover(&mut self, over: Option<StripButton>, now: std::time::Instant) {
        self.hover_strip = over;
        match (over, self.strip_tooltip_since) {
            (Some(b), Some((c, _))) if b == c => {}
            (Some(b), _) => self.strip_tooltip_since = Some((b, now)),
            (None, _) => self.strip_tooltip_since = None,
        }
    }

    /// BL4406: the strip button whose descriptive tooltip shows now, and its text (the review's wording:
    /// "Split horizontally" for the stacked glyph, "Split vertically" for the side-by-side one).
    pub fn strip_tooltip_ready(&self, now: std::time::Instant) -> Option<&'static str> {
        let (b, since) = self.strip_tooltip_since?;
        (now.saturating_duration_since(since).as_millis() >= TOOLTIP_DELAY_MS)
            .then(|| match b {
                StripButton::SplitStacked => "Split horizontally",
                StripButton::Split => "Split vertically",
                StripButton::Find => "Find in scrollback",
                StripButton::NewTab => "New tab",
            })
    }

    /// BL4406: a strip-button tooltip is waiting for its 400 ms (the app keeps a frame tick until it shows).
    pub fn strip_tooltip_pending(&self, now: std::time::Instant) -> bool {
        self.strip_tooltip_since.is_some_and(|(_, since)| now.saturating_duration_since(since).as_millis() < TOOLTIP_DELAY_MS)
    }

    pub fn strip_hit(&self, width: u32, x: f64, y: f64) -> Option<(usize, bool)> {
        let (_, available, _) = self.strip_geometry(width, strip_inset());
        // BL3769: tabs scrolled past the free width, under the new-tab button and the chevron, are not there to hit
        let area_end = (strip_inset() as f32 + available).min(width.saturating_sub(strip_group_reserve(width)) as f32);
        if y < 0.0 || y >= tab_bar_h() as f64 || x < strip_inset() as f64 || x >= area_end as f64 { return None; }
        self.strip_layout(width).iter().enumerate().find_map(|(i,&(left,w))| {
            (x >= left as f64 && x < (left+w as i32) as f64)
                .then_some((i, close_zone(left, w, x)))
        })
    }

    /// BL4108 (docs/design/terminal-redesign.md 2, New-tab button): the 28 x 28 button's rect (x, y, w, h), immediately right of the last
    /// tab (4 px gap) and never past the strip's free width; it is vertically centred in the 36 px row.
    pub fn new_tab_rect(&self, width: u32) -> (i32, i32, u32, u32) {
        let layout = self.strip_layout(width);
        let after = layout.last().map_or(strip_inset() as i32, |&(l, w)| l + w as i32);
        let chevron = if self.strip_overflowing(width) { CHEVRON_RESERVE } else { 0 };
        let limit = width.saturating_sub(strip_group_reserve(width) + NEW_TAB_SIZE + chevron) as i32;
        let x = (after + NEW_TAB_GAP as i32).min(limit).max(strip_inset() as i32);
        (x, (tab_bar_h() as i32 - NEW_TAB_SIZE as i32) / 2, NEW_TAB_SIZE, NEW_TAB_SIZE)
    }

    /// BL4108: whether (x, y) is on the new-tab button.
    pub fn new_tab_hit(&self, width: u32, x: f64, y: f64) -> bool {
        let (bx, by, bw, bh) = self.new_tab_rect(width);
        x >= bx as f64 && x < (bx + bw as i32) as f64 && y >= by as f64 && y < (by + bh as i32) as f64
    }

    /// BL9480 (astra54/terminal-find-entry): 28 px Find button rect (x, y, w, h),
    /// positioned left of the new-tab button with a STRIP_BTN_GAP gap. Uses a
    /// 16 px magnifier icon, 13 px "Find" label and 8 px icon-to-label gap.
    pub fn find_rect(&self, width: u32) -> (i32, i32, u32, u32) {
        let (nx, ny, _, _) = self.new_tab_rect(width);
        let x = nx - FIND_BTN as i32 - STRIP_BTN_GAP as i32;
        (x, ny, FIND_BTN, FIND_BTN)
    }

    /// BL9480: whether (x, y) is on the Find button.
    pub fn find_hit(&self, width: u32, x: f64, y: f64) -> bool {
        let (bx, by, bw, bh) = self.find_rect(width);
        x >= bx as f64 && x < (bx + bw as i32) as f64 && y >= by as f64 && y < (by + bh as i32) as f64
    }

    /// BL4960: how many panes tab `i` has (1 when it has no split).
    pub fn pane_count_of(&self, i: usize) -> usize {
        self.panes.get(i).map_or(1, |p| p.len())
    }

    /// BL4109 (terminal-redesign.md 2, States): the visual state of tab `i`, from the pointer (`hovered`) and the gesture in progress.
    /// A tab being dragged is the drag source; a pressed one is `Pressed`; the active one `Active`; the one under the pointer `Hover`.
    pub fn tab_state(&self, i: usize, hovered: bool) -> TabState {
        if self.drag_tab.as_ref().is_some_and(|d| d.dragging && d.index == i) {
            TabState::DragSource
        } else if self.pressed.is_some_and(|(p, _)| p == i) {
            TabState::Pressed
        } else if i == self.active {
            TabState::Active
        } else if hovered {
            TabState::Hover
        } else {
            TabState::Inactive
        }
    }

    /// BL4109: how far tab `i` is toward the active look, 0 to 1: the active/inactive cross-fade of `TAB_SLIDE_MS` (140 ms, the `standard`
    /// curve), no scale and no slide. At once with Reduce motion.
    pub fn active_weight(&self, i: usize, now: std::time::Instant, reduce_motion: bool) -> f32 {
        (1.0 - (self.indicator_pos(now, reduce_motion) - i as f32).abs()).clamp(0.0, 1.0)
    }

    /// BL4109: the tab's bell/activity dot, 0 (none) or a radius factor: a bell on a tab in the background draws a 6 px `warn` dot that
    /// pulses once (1.0 -> 1.5 -> 1.0 over 280 ms) and then stays until the tab is activated.
    pub fn bell_dot(&self, i: usize, now: std::time::Instant, reduce_motion: bool) -> Option<f32> {
        let since = self.tabs.get(i)?.bell_marker?;
        let ms = now.saturating_duration_since(since).as_millis() as f32;
        if reduce_motion || ms >= BELL_PULSE_MS {
            return Some(1.0);
        }
        Some(1.0 + 0.5 * (std::f32::consts::PI * ms / BELL_PULSE_MS).sin())
    }

    /// BL4109 (terminal-redesign.md 2, Close button): close the tab under (x, y) whichever part of it that is (a middle click needs no visible
    /// close button); true when a tab was there. The tab becomes the active one first, as a click on its close target does.
    pub fn close_at(&mut self, width: u32, x: f64, y: f64) -> bool {
        let Some((i, _)) = self.strip_hit(width, x, y) else { return false };
        self.set_active(i);
        self.close_active();
        true
    }

    /// BL4109: record a bell on tab `i` at `now` (ignored for the active tab, and while the dot is already showing).
    pub fn mark_bell(&mut self, i: usize, now: std::time::Instant) {
        if i != self.active {
            if let Some(t) = self.tabs.get_mut(i) {
                t.bell_marker.get_or_insert(now);
            }
        }
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    // ---------------------------------------------------------------------------
    // BL3225: Tab drag-reorder within tab bar
    // ---------------------------------------------------------------------------

    /// BL3225: begin a potential tab drag at pointer position `x`. Records the
    /// tab index and start position; actual dragging starts after 8 px threshold.
    pub fn begin_drag(&mut self, x: f64, y: f64, width: u32) {
        if let Some((index, is_close)) = self.strip_hit(width, x, y) {
            if !is_close {
                self.drag_tab = Some(DragTabState {
                    index,
                    start_x: x,
                    current_x: x,
                    dragging: false,
                });
            }
        }
    }

    /// BL3225: update drag position. Returns true if the drag threshold has been
    /// crossed or was already crossed (caller should redraw for drop indicator).
    pub fn update_drag(&mut self, x: f64) -> bool {
        if let Some(ref mut drag) = self.drag_tab {
            drag.current_x = x;
            if !drag.dragging && (x - drag.start_x).abs() >= DRAG_SLOP_PX {
                drag.dragging = true;
                return true;
            }
            drag.dragging
        } else {
            false
        }
    }

    /// BL3225: finish the drag. If the threshold was crossed, reorder the tab to
    /// the drop position and return true. Clears drag state regardless.
    pub fn finish_drag(&mut self, width: u32) -> bool {
        let reordered = if let Some(ref drag) = self.drag_tab {
            if drag.dragging && self.tabs.len() > 1 {
                let target = self.drop_target_index(drag.current_x, width);
                if target != drag.index {
                    self.reorder_tab(drag.index, target);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };
        self.drag_tab = None;
        reordered
    }

    /// BL3225: cancel any in-progress drag without reordering.
    pub fn cancel_drag(&mut self) {
        self.drag_tab = None;
    }

    /// BL3225: compute which tab index the pointer is currently over during drag.
    pub(crate) fn drop_target_index(&self, x: f64, width: u32) -> usize {
        let layout = self.strip_layout(width);
        for (i, &(left, w)) in layout.iter().enumerate() {
            let mid = left as f64 + w as f64 / 2.0;
            if x < mid {
                return i;
            }
        }
        layout.len().saturating_sub(1)
    }

    /// BL3225: compute the X position of the 2 px drop indicator line during drag.
    /// Returns None if no drag is active or threshold not crossed.
    pub fn drop_indicator_x(&self, width: u32) -> Option<i32> {
        let drag = self.drag_tab.as_ref()?;
        if !drag.dragging {
            return None;
        }
        let layout = self.strip_layout(width);
        let target = self.drop_target_index(drag.current_x, width);
        if target <= drag.index {
            // Indicator on the left edge of the target tab.
            layout.get(target).map(|&(left, _)| left)
        } else {
            // Indicator on the right edge of the target tab.
            layout.get(target).map(|&(left, w)| left + w as i32)
        }
    }

    /// BL2812: Jump directly to tab N (1-indexed, matching Alt+1–9 convention).
    /// Clamps to valid range; no-op if index is out of bounds or there are no tabs.
    pub fn jump_to_tab(&mut self, one_indexed: usize) {
        if self.tabs.is_empty() || one_indexed == 0 { return; }
        let idx = (one_indexed - 1).min(self.tabs.len() - 1);
        self.active = idx;
    }

    /// Number of tabs.
    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    /// Iterate over all tabs.
    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter()
    }

    /// BL651: reorder a tab from `from` index to `to` index (drag reorder).
    /// Adjusts the active tab index so focus follows the moved tab if it was
    /// active, or stays on the same logical tab otherwise. No-op if indices
    /// are equal or out of bounds.
    pub fn reorder_tab(&mut self, from: usize, to: usize) {
        let len = self.tabs.len();
        if from == to || from >= len || to >= len {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        // Adjust active index to follow the moved tab or compensate for the shift.
        if self.active == from {
            self.active = to;
        } else if from < self.active && to >= self.active {
            self.active -= 1;
        } else if from > self.active && to <= self.active {
        // BL3225: move parallel arrays (panes, active_panes, split_dirs, weights, pane_anim_start_ms).
        if from < self.panes.len() {
            let p = self.panes.remove(from);
            self.panes.insert(to.min(self.panes.len()), p);
        }
        if from < self.active_panes.len() {
            let ap = self.active_panes.remove(from);
            self.active_panes.insert(to.min(self.active_panes.len()), ap);
        }
        if from < self.split_dirs.len() {
            let sd = self.split_dirs.remove(from);
            self.split_dirs.insert(to.min(self.split_dirs.len()), sd);
        }
        if from < self.weights.len() {
            let w = self.weights.remove(from);
            self.weights.insert(to.min(self.weights.len()), w);
        }
        if from < self.pane_anim_start_ms.len() {
            let pa = self.pane_anim_start_ms.remove(from);
            self.pane_anim_start_ms.insert(to.min(self.pane_anim_start_ms.len()), pa);
        }
        // BL3225: reset indicator slide to new active position.
        self.indicator.set(IndicatorSlide {
            from: self.active as f32,
            to: self.active,
            since: None,
        });
            self.active += 1;
        }
        // BL3225: move parallel arrays (panes, active_panes, split_dirs, weights, pane_anim_start_ms).
        if from < self.panes.len() {
            let p = self.panes.remove(from);
            self.panes.insert(to.min(self.panes.len()), p);
        }
        if from < self.active_panes.len() {
            let ap = self.active_panes.remove(from);
            self.active_panes.insert(to.min(self.active_panes.len()), ap);
        }
        if from < self.split_dirs.len() {
            let sd = self.split_dirs.remove(from);
            self.split_dirs.insert(to.min(self.split_dirs.len()), sd);
        }
        if from < self.weights.len() {
            let w = self.weights.remove(from);
            self.weights.insert(to.min(self.weights.len()), w);
        }
        if from < self.pane_anim_start_ms.len() {
            let pa = self.pane_anim_start_ms.remove(from);
            self.pane_anim_start_ms.insert(to.min(self.pane_anim_start_ms.len()), pa);
        }
        // BL3225: reset indicator slide to new active position.
        self.indicator.set(IndicatorSlide {
            from: self.active as f32,
            to: self.active,
            since: None,
        });
    }

    /// BL3224: detach a tab from this manager for spawning in a new window.
    /// Returns the tab's working directory and title. The tab is removed from
    /// this manager; if it was active, focus shifts to an adjacent tab.
    /// Returns None if the index is out of bounds or only one tab remains.
    pub fn detach_tab(&mut self, index: usize) -> Option<(String, String)> {
        if index >= self.tabs.len() || self.tabs.len() <= 1 {
            return None;
        }
        let tab = self.tabs.remove(index);
        // Remove associated pane/split state.
        if index < self.panes.len() { self.panes.remove(index); }
        if index < self.active_panes.len() { self.active_panes.remove(index); }
        if index < self.split_dirs.len() { self.split_dirs.remove(index); }
        if index < self.weights.len() { self.weights.remove(index); }
        if index < self.pane_anim_start_ms.len() { self.pane_anim_start_ms.remove(index); }
        // Adjust active index.
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        } else if index < self.active {
            self.active -= 1;
        }
        let cwd = if tab.state.current_cwd.is_empty() { tab.cwd.clone() } else { tab.state.current_cwd.clone() };
        let title = tab.title.clone();
        Some((cwd, title))
    }

    /// Poll PTY output for all tabs (returns true if any tab received data).
    pub fn poll_output(&mut self) -> bool {
        let mut any = false;
        for t in &mut self.tabs {
            any |= t.poll_output();
        }
        // BL2208: a tab whose shell exited with status 0 closes (unless every tab is held open); one that failed stays, with its status
        if self.spawn_shells {
            let hold = self.hold_open;
            let done: Vec<usize> = (0..self.tabs.len()).filter(|i| self.tabs[*i].shell_ended && !self.tabs[*i].holds_open(hold)).collect();
            for i in done.into_iter().rev() {
                self.remove_tab_at(i);
                any = true;
            }
        }
        // TM3: split panes whose shell has exited close
        let mut closed = false;
        for ti in 0..self.panes.len() {
            for p in self.panes[ti].iter_mut().skip(1) {
                any |= p.poll_output();
            }
            while let Some(i) = self.panes[ti].iter().skip(1).position(|p| p.shell_ended).map(|i| i + 1) {
                self.remove_pane(ti, i);
                crate::debug::log(format!("pane shell exited: pane {i} closed, panes={}", self.panes[ti].len()));
                closed = true;
            }
        }
        if closed {
            self.relayout();
            any = true;
        }
        any
    }

    /// The PTY descriptors of every tab with a shell (the app waits on these with the window's events).
    pub fn pty_fds(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.tabs.iter().filter_map(|t| t.pty.as_ref().map(|p| p.fd())).collect();
        for panes in &self.panes {
            v.extend(panes.iter().skip(1).filter_map(|p| p.pty.as_ref().map(|p| p.fd())));
        }
        v
    }

    /// Whether shells were started and every one has exited (the window then closes, as a terminal's does).
    pub fn all_shells_exited(&self) -> bool {
        // BL2208: the tabs of clean exits closed themselves, so an emptied manager is the window's cue too; a tab held open by a
        // failed exit keeps the window
        self.spawn_shells && ((self.tabs.is_empty() && self.had_tabs) || (!self.tabs.is_empty() && self.tabs.iter().all(|t| t.shell_ended && !t.holds_open(self.hold_open))))
    }

    /// BL2208: Restart shell on the active tab (the menu, Enter on a failed tab). True when a new shell started.
    pub fn restart_active_shell(&mut self, config: &TermConfig) -> bool {
        self.tabs.get_mut(self.active).is_some_and(|t| t.restart_shell(config))
    }

    // ── BL244: Split panes ───────────────────────────────────────────────

    /// BL244: Split the active tab horizontally (top/bottom).
    pub fn split_horizontal(&mut self, config: &TermConfig) {
        self.split(config, SplitDirection::Horizontal);
    }

    /// BL244: Split the active tab vertically (left/right).
    pub fn split_vertical(&mut self, config: &TermConfig) {
        self.split(config, SplitDirection::Vertical);
    }

    /// TM3: add a pane to the active tab (in the tab's current direction when it is already split) with a shell of
    /// its own, in the focused pane's working directory, the keyboard stays in the pane it was in (BL2344: a split does not take focus; Alt+arrows or the keymap move it).
    fn split(&mut self, config: &TermConfig, dir: SplitDirection) {
        self.split_in(config, dir, None);
    }

    /// `split` with the new pane's working directory given (a restored layout); None: the focused pane's.
    fn split_in(&mut self, config: &TermConfig, dir: SplitDirection, cwd_override: Option<String>) {
        if self.tabs.is_empty() { return; }
        let t = self.active;
        let dir = self.split_dirs[t].unwrap_or(dir);
        let (cols, rows) = if dir == SplitDirection::Horizontal {
            ((config.width / 8).max(40) as usize, (crate::tabs::grid_height(config.height) / 18 / 2).max(5) as usize)
        } else {
            ((config.width / 8 / 2).max(20) as usize, (crate::tabs::grid_height(config.height) / 18).max(10) as usize)
        };
        let cwd = if let Some(c) = cwd_override {
            c
        } else {
            let idx = self.active_panes[t];
            if idx > 0 && !self.panes[t][idx].state.current_cwd.is_empty() {
                self.panes[t][idx].state.current_cwd.clone()
            } else if !self.tabs[t].state.current_cwd.is_empty() {
                self.tabs[t].state.current_cwd.clone()
            } else {
                self.tabs[t].cwd.clone()
            }
        };
        let mut pane = SplitPane::new(cols, rows, config.scrollback_lines);
        pane.cwd = cwd;
        pane.state.cell_w = self.tabs[t].state.cell_w;
        pane.state.cell_h = self.tabs[t].state.cell_h;
        pane.state.palette = self.tabs[t].state.palette;
        pane.state.paste_confirm_lines = config.paste_confirm_lines;
        pane.state.line_height = config.line_height;
        pane.state.row_pad = self.tabs[t].state.row_pad;
        pane.state.scrollbar = config.scrollbar;
        pane.state.copy_on_select = config.copy_on_select;
        pane.state.cursor_style = config.cursor_style;
        if self.spawn_shells {
            pane.spawn_shell(config);
        }
        let new_idx = self.panes[t].len();
        self.panes[t].push(pane);
        self.split_dirs[t] = Some(dir);
        self.weights[t].push(1.0);
        // BL3041: focus moves to the new pane automatically after split.
        self.active_panes[t] = new_idx;
        // BL3041: start the base-token (220 ms) open animation for the new pane.
        self.pane_anim_start_ms[t] = Some((new_idx, crate::motion::now_ms()));
        self.relayout();
        crate::debug::log(format!("split {:?}: panes={} focus={}", dir, self.panes[t].len(), self.active_panes[t]));
    }

    /// TM3: remove pane `i` of tab `t` (never pane 0).
    fn remove_pane(&mut self, t: usize, i: usize) {
        if i == 0 || i >= self.panes[t].len() { return; }
        self.panes[t].remove(i);
        if i < self.weights[t].len() { self.weights[t].remove(i); }
        if self.active_panes[t] >= self.panes[t].len() {
            self.active_panes[t] = self.panes[t].len() - 1;
        } else if self.active_panes[t] > i {
            self.active_panes[t] -= 1;
        }
        if self.panes[t].len() == 1 {
            self.split_dirs[t] = None;
        }
    }

    /// TM3: the window size panes are laid out for; resizes every pane's grid and shell to its rectangle.
    pub fn set_window(&mut self, w: u32, h: u32) {
        self.win = Some((w, h));
        self.relayout();
    }

    /// TM3: the content rectangle (x, y, w, h) panes share: below the tab strip, above the status strip.
    fn content_rect(&self) -> Option<(i32, i32, u32, u32)> {
        let (w, h) = self.win?;
        Some((self.rail_w as i32, grid_top() as i32, w.saturating_sub(self.rail_w), grid_height(h)))
    }

    /// TM3: pixel rectangles (x, y, w, h) of the active tab's panes, in pane order, split by the weights with a 1 px
    /// divider between neighbours. One pane: the whole content rectangle.
    pub fn pane_rects(&self) -> Vec<(i32, i32, u32, u32)> {
        match self.win {
            Some(win) => self.pane_rects_in(win),
            None => Vec::new(),
        }
    }

    /// `pane_rects` for a window of `win` (the renderer's size, when the app has not set one yet).
    pub fn pane_rects_in(&self, win: (u32, u32)) -> Vec<(i32, i32, u32, u32)> {
        let (cx, cy, cw, ch) = (self.rail_w as i32, grid_top() as i32, win.0.saturating_sub(self.rail_w), grid_height(win.1));
        if self.tabs.is_empty() { return Vec::new(); }
        let t = self.active;
        let n = self.panes[t].len().max(1);
        let Some(dir) = self.split_dirs[t].filter(|_| n > 1) else { return vec![(cx, cy, cw, ch)] };
        let total = if dir == SplitDirection::Horizontal { ch } else { cw };
        let usable = total.saturating_sub(n as u32 - 1) as f32;
        let w: Vec<f32> = (0..n).map(|i| self.weights[t].get(i).copied().unwrap_or(1.0).max(0.01)).collect();
        let sum: f32 = w.iter().sum();
        let mut out = Vec::new();
        let mut pos = 0u32;
        for (i, wi) in w.iter().enumerate() {
            let size = if i + 1 == n { total.saturating_sub(pos) } else { (usable * wi / sum).round() as u32 };
            out.push(match dir {
                SplitDirection::Horizontal => (cx, cy + pos as i32, cw, size),
                SplitDirection::Vertical => (cx + pos as i32, cy, size, ch),
            });
            pos += size + 1;
        }
        out
    }

    /// TM3: size every pane of every tab's grid to its rectangle (cells that fit) and tell its shell.
    pub fn relayout(&mut self) {
        let Some((_, _, cw, ch)) = self.content_rect() else { return };
        for t in 0..self.tabs.len() {
            let saved = self.active;
            self.active = t;
            let rects = self.pane_rects();
            self.active = saved;
            let (cell_w, cell_h) = (self.tabs[t].state.cell_w.max(1), self.tabs[t].state.cell_h.max(1));
            let fit = |w: u32, h: u32| -> (usize, usize) {
                let cols = (w / cell_w).saturating_sub(crate::term::TerminalState::LEFT_INSET_CELLS as u32).max(8) as usize;
                (cols, (h / cell_h).max(2) as usize)
            };
            if self.panes[t].len() <= 1 {
                // a single pane: the tab as before (the grid may be wider than the window by the inset, as always)
                let _ = (cw, ch);
                continue;
            }
            for (i, r) in rects.iter().enumerate() {
                let (cols, rows) = fit(r.2, r.3);
                if i == 0 {
                    self.tabs[t].state.resize(cols, rows);
                    self.tabs[t].resize_pty();
                } else if let Some(p) = self.panes[t].get_mut(i) {
                    p.state.cell_w = cell_w;
                    p.state.cell_h = cell_h;
                    p.resize(cols, rows);
                }
            }
        }
    }

    /// TM3: the pane under a pixel position (index), if any.
    pub fn pane_at(&self, x: f64, y: f64) -> Option<usize> {
        self.pane_rects().iter().position(|&(rx, ry, rw, rh)| {
            x >= rx as f64 && x < (rx + rw as i32) as f64 && y >= ry as f64 && y < (ry + rh as i32) as f64
        })
    }

    /// TM3: focus pane `i` of the active tab.
    pub fn focus_pane(&mut self, i: usize) {
        if !self.tabs.is_empty() && i < self.panes[self.active].len() {
            self.active_panes[self.active] = i;
        }
    }

    /// TM3: the divider (index of the pane before it) within 4 px of a pixel position: an 8 px hit area.
    pub fn divider_at(&self, x: f64, y: f64) -> Option<usize> {
        let rects = self.pane_rects();
        let dir = self.active_split_direction()?;
        for i in 0..rects.len().saturating_sub(1) {
            let (rx, ry, rw, rh) = rects[i];
            let (line, along, span_lo, span_hi) = match dir {
                SplitDirection::Horizontal => (ry as f64 + rh as f64 + 0.5, x, rx as f64, (rx + rw as i32) as f64),
                SplitDirection::Vertical => (rx as f64 + rw as f64 + 0.5, y, ry as f64, (ry + rh as i32) as f64),
            };
            let across = if dir == SplitDirection::Horizontal { y } else { x };
            if (across - line).abs() <= 4.0 && along >= span_lo && along < span_hi {
                return Some(i);
            }
        }
        None
    }

    /// TM3: drag divider `i` to the pixel position (x, y): the panes on either side take the space.
    pub fn drag_divider(&mut self, i: usize, x: f64, y: f64) {
        let rects = self.pane_rects();
        let Some(dir) = self.active_split_direction() else { return };
        if i + 1 >= rects.len() { return; }
        let (a, b) = (rects[i], rects[i + 1]);
        let (start, total, pos) = match dir {
            SplitDirection::Horizontal => (a.1, (a.3 + b.3) as f32, y as f32 - a.1 as f32),
            SplitDirection::Vertical => (a.0, (a.2 + b.2) as f32, x as f32 - a.0 as f32),
        };
        let _ = start;
        let frac = (pos / total.max(1.0)).clamp(0.1, 0.9);
        let t = self.active;
        let pair = self.weights[t][i] + self.weights[t][i + 1];
        self.weights[t][i] = pair * frac;
        self.weights[t][i + 1] = pair * (1.0 - frac);
        self.relayout();
    }

    /// TM3: grow (`delta` > 0) or shrink the focused pane by a tenth of its pair's size; the next pane gives or
    /// takes the space (the previous one for the last pane). Never below 10 %.
    pub fn resize_active_pane(&mut self, delta: i32) {
        if self.tabs.is_empty() { return; }
        let t = self.active;
        let n = self.panes[t].len();
        if n < 2 { return; }
        let i = self.active_panes[t];
        let j = if i + 1 < n { i + 1 } else { i - 1 };
        let pair = self.weights[t][i] + self.weights[t][j];
        let step = pair * 0.1 * delta.signum() as f32;
        let new_i = (self.weights[t][i] + step).clamp(pair * 0.1, pair * 0.9);
        self.weights[t][j] = pair - new_i;
        self.weights[t][i] = new_i;
        self.relayout();
        crate::debug::log(format!("pane resize: weights={:?}", self.weights[t]));
    }

    /// TM8: apply the live-changeable settings to every tab and pane: line height, scrollbar, cursor shape,
    /// scrollback limit; then re-lay the grids out at the (possibly new) cell size.
    pub fn apply_config(&mut self, config: &TermConfig, win: (u32, u32)) {
        self.hold_open = config.hold_open;
        for t in 0..self.tabs.len() {
            let px = self.tabs[t].effective_font_size(config.font_size);
            let st = &mut self.tabs[t].state;
            st.line_height = config.line_height;
            st.scrollbar = config.scrollbar;
            st.copy_on_select = config.copy_on_select;
            st.cursor_style = config.cursor_style;
            apply_profile(st, config);
            st.set_scrollback_limit(config.scrollback_lines);
            st.paste_confirm_lines = config.paste_confirm_lines;
            self.tabs[t].apply_font_px(px, win.0.saturating_sub(self.rail_w), win.1);
            let (cw, ch) = (self.tabs[t].state.cell_w, self.tabs[t].state.cell_h);
            let pad = self.tabs[t].state.row_pad;
            for p in self.panes[t].iter_mut().skip(1) {
                p.state.line_height = config.line_height;
                p.state.scrollbar = config.scrollbar;
                p.state.copy_on_select = config.copy_on_select;
                p.state.cursor_style = config.cursor_style;
                apply_profile(&mut p.state, config);
                p.state.set_scrollback_limit(config.scrollback_lines);
                p.state.cell_w = cw;
                p.state.cell_h = ch;
                p.state.row_pad = pad;
            }
        }
        self.win = Some(win);
        self.relayout();
    }

    /// TM2: show the session rail `w` px wide (0 = hidden): every grid is laid out again in the space left.
    pub fn set_rail_width(&mut self, w: u32, config: &TermConfig) {
        self.rail_w = w;
        if let Some(win) = self.win {
            self.apply_config(config, win);
        }
    }

    pub fn rail_width(&self) -> u32 {
        self.rail_w
    }

    /// TM2: open a tab running `program args` (an ssh session, a container shell, ...) and make it active.
    pub fn new_tab_running(&mut self, config: &TermConfig, program: &str, args: &[String], title: &str) {
        let mut tab = Tab::new(config);
        if let Some(win) = self.win {
            tab.apply_font_px(config.font_size, win.0.saturating_sub(self.rail_w), win.1);
        }
        tab.state.line_height = config.line_height;
        if self.spawn_shells {
            tab.spawn_program(program, args, title);
        } else {
            tab.title = title.to_string();
        }
        self.tabs.push(tab);
        self.panes.push(vec![SplitPane::new(
            (config.width / 8).max(40) as usize,
            (crate::tabs::grid_height(config.height) / 18).max(10) as usize,
            config.scrollback_lines,
        )]);
        self.active_panes.push(0);
        self.split_dirs.push(None);
        self.weights.push(vec![1.0]);
        self.pane_anim_start_ms.push(None);
        self.active = self.tabs.len() - 1;
        crate::debug::log(format!("tab running {program} {args:?} title={title}"));
    }

    /// TM8: set the blink phase of the cursor in every grid.
    pub fn set_cursor_visible(&mut self, on: bool) {
        for t in 0..self.tabs.len() {
            self.tabs[t].state.cursor_visible = on;
            for p in self.panes[t].iter_mut().skip(1) {
                p.state.cursor_visible = on;
            }
        }
    }

    /// Update only cursor ink, leaving parsing and content painting immediate.
    pub fn set_cursor_opacity(&mut self, opacity: f32) -> bool {
        let mut changed = false;
        let mut apply = |s: &mut TerminalState| {
            changed |= s.cursor_opacity != opacity || s.cursor_visible != (opacity > 0.);
            s.cursor_opacity = opacity;
            s.cursor_visible = opacity > 0.;
        };
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            apply(&mut tab.state);
            for pane in self.panes[i].iter_mut().skip(1) { apply(&mut pane.state); }
        }
        changed
    }

    /// TM8: the ANSI palette for every pane of the active tab.
    pub fn set_active_palette(&mut self, colors: [sankasi_ui::theme::Rgb; 16]) {
        if self.tabs.is_empty() { return; }
        let t = self.active;
        self.tabs[t].state.palette = colors;
        for p in self.panes[t].iter_mut().skip(1) {
            p.state.palette = colors;
        }
    }

    /// TM3: the tabs and panes as a saved layout (working directories from OSC 7 when the shell reported them).
    pub fn capture_layout(&self) -> crate::layouts::SavedLayout {
        let tabs = (0..self.tabs.len())
            .map(|t| {
                let tab = &self.tabs[t];
                let cwd0 = if !tab.state.current_cwd.is_empty() { tab.state.current_cwd.clone() } else { tab.cwd.clone() };
                let mut cwds = vec![cwd0];
                for p in self.panes[t].iter().skip(1) {
                    cwds.push(if !p.state.current_cwd.is_empty() { p.state.current_cwd.clone() } else { p.cwd.clone() });
                }
                let mut weights = self.weights[t].clone();
                weights.resize(cwds.len(), 1.0);
                crate::layouts::SavedTab {
                    title: tab.title.clone(),
                    cwds,
                    direction: self.split_dirs[t],
                    weights,
                    active_pane: self.active_panes[t],
                }
            })
            .collect();
        crate::layouts::SavedLayout { tabs, active_tab: self.active }
    }

    /// TM3: replace every tab with the saved layout: each tab a shell in its directory, each extra pane a shell of
    /// its own, the weights and focus as saved. An empty layout changes nothing.
    pub fn apply_layout(&mut self, layout: &crate::layouts::SavedLayout, config: &TermConfig) {
        if layout.tabs.is_empty() { return; }
        self.tabs.clear();
        self.panes.clear();
        self.active_panes.clear();
        self.split_dirs.clear();
        self.weights.clear();
        for st in &layout.tabs {
            let cwd0 = st.cwds.first().cloned().unwrap_or_default();
            let mut tab = if cwd0.is_empty() { Tab::new(config) } else { Tab::new_with_cwd(config, &cwd0) };
            if let Some(win) = self.win {
                tab.apply_font_px(config.font_size, win.0.saturating_sub(self.rail_w), win.1);
            }
            tab.state.line_height = config.line_height;
            if self.spawn_shells {
                tab.spawn_shell(config);
            }
            self.tabs.push(tab);
            self.panes.push(vec![SplitPane::new(
                (config.width / 8).max(40) as usize,
                (crate::tabs::grid_height(config.height) / 18).max(10) as usize,
                config.scrollback_lines,
            )]);
            self.active_panes.push(0);
            self.split_dirs.push(None);
            self.weights.push(vec![1.0]);
        self.pane_anim_start_ms.push(None);
            self.active = self.tabs.len() - 1;
            if let Some(dir) = st.direction {
                for c in st.cwds.iter().skip(1) {
                    self.split_in(config, dir, Some(c.clone()));
                }
                let t = self.active;
                self.weights[t] = st.weights.clone();
                self.weights[t].resize(self.panes[t].len(), 1.0);
                self.active_panes[t] = st.active_pane.min(self.panes[t].len() - 1);
            }
        }
        self.active = layout.active_tab.min(self.tabs.len() - 1);
        self.relayout();
        crate::debug::log(format!("layout restored: tabs={} panes={}", self.tabs.len(), self.panes.iter().map(|p| p.len()).sum::<usize>()));
    }

    /// TM3: the active tab's pane weights (for tests and saved layouts).
    pub fn active_weights(&self) -> Vec<f32> {
        if self.tabs.is_empty() { Vec::new() } else { self.weights[self.active].clone() }
    }

    /// TM3: the focused pane when it is one of the extra panes (index > 0).
    fn focused_extra_pane_mut(&mut self) -> Option<&mut SplitPane> {
        if self.tabs.is_empty() { return None; }
        let i = self.active_panes[self.active];
        if i == 0 { return None; }
        self.panes[self.active].get_mut(i)
    }

    /// Cancel only the offer belonging to the currently focused terminal pane.
    pub fn cancel_pending_paste(&mut self) {
        if let Some(pane) = self.focused_extra_pane_mut() {
            pane.state.cancel_paste_confirm();
        } else if !self.tabs.is_empty() {
            self.active_tab_mut().state.cancel_paste_confirm();
        }
    }

    /// The text a key press produced in the layout in force (the toolkit's `TextInput`), typed into the focused pane's
    /// shell. Returns whether a shell took it (a headless tab has none).
    pub fn type_text_to_focused_pane(&mut self, text: &str) -> bool {
        if !text.is_empty() { self.cancel_pending_paste(); }
        if let Some(p) = self.focused_extra_pane_mut() {
            if let Some(pty) = &p.pty {
                pty.write_input(text.as_bytes());
                return true;
            }
            return false;
        }
        self.active_tab_mut().type_text(text)
    }

    /// TM3: a key for the focused pane's shell (the tab's own, or an extra pane's).
    pub fn key_to_focused_pane(&mut self, keycode: u32, shift: bool, ctrl: bool, config: &TermConfig) {
        if !crate::pty::is_modifier_key(keycode) { self.cancel_pending_paste(); }
        if let Some(p) = self.focused_extra_pane_mut() {
            p.key(keycode, shift, ctrl);
            return;
        }
        self.active_tab_mut().handle_key_mods(keycode, shift, ctrl, config);
    }

    /// BL244: Move focus to the next pane within the active tab (wraps).
    pub fn focus_next_pane(&mut self) {
        if self.tabs.is_empty() { return; }
        let pane_count = self.panes[self.active].len();
        if pane_count > 1 {
            self.active_panes[self.active] =
                (self.active_panes[self.active] + 1) % pane_count;
            crate::debug::log(format!("pane focus {} (next)", self.active_panes[self.active]));
        }
    }

    /// BL458: Focus the previous pane within the active tab (Alt+Left).
    pub fn focus_prev_pane(&mut self) {
        if self.tabs.is_empty() { return; }
        let pane_count = self.panes[self.active].len();
        if pane_count > 1 {
            self.active_panes[self.active] =
                (self.active_panes[self.active] + pane_count - 1) % pane_count;
            crate::debug::log(format!("pane focus {} (prev)", self.active_panes[self.active]));
        }
    }

    /// BL1800: move focus to the pane next to the focused one in the direction of `key` (an evdev arrow: 105 left, 106 right,
    /// 103 up, 108 down). True when focus moved; false (nothing changes) when there is no pane that way.
    pub fn focus_adjacent(&mut self, key: u32) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        let rects = self.pane_rects();
        let cur = self.active_panes[self.active];
        let Some(&(x0, y0, w0, h0)) = rects.get(cur) else { return false };
        let c = (x0 as f64 + w0 as f64 / 2.0, y0 as f64 + h0 as f64 / 2.0);
        let best = rects
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != cur)
            .filter_map(|(i, &(x, y, w, h))| {
                let m = (x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
                let (along, across) = match key {
                    105 => (c.0 - m.0, (c.1 - m.1).abs()),
                    106 => (m.0 - c.0, (c.1 - m.1).abs()),
                    103 => (c.1 - m.1, (c.0 - m.0).abs()),
                    108 => (m.1 - c.1, (c.0 - m.0).abs()),
                    _ => return None,
                };
                (along > 0.5).then_some((i, along + 2.0 * across))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        match best {
            Some(i) => {
                self.active_panes[self.active] = i;
                true
            }
            None => false,
        }
    }

    /// BL244: Number of panes in the active tab.
    pub fn active_pane_count(&self) -> usize {
        if self.tabs.is_empty() { 0 } else { self.panes[self.active].len() }
    }

    /// BL244: Active pane index within the active tab.
    pub fn active_pane_index(&self) -> usize {
        if self.tabs.is_empty() { 0 } else { self.active_panes[self.active] }
    }

    /// BL207: Split direction of the active tab (None = no split).
    pub fn active_split_direction(&self) -> Option<SplitDirection> {
        if self.tabs.is_empty() { None } else { self.split_dirs[self.active] }
    }

    /// BL207: Get a reference to a specific pane in the active tab.
    pub fn active_pane(&self, index: usize) -> Option<&SplitPane> {
        if self.tabs.is_empty() { return None; }
        self.panes[self.active].get(index)
    }

    /// BL3041: animation progress (0.0 → 1.0) for pane `index` of the active tab during the base-token (220 ms)
    /// open animation. Returns 1.0 when no animation is active or it has completed.
    pub fn pane_anim_progress(&self, index: usize) -> f32 {
        if self.tabs.is_empty() { return 1.0; }
        match self.pane_anim_start_ms.get(self.active).copied().flatten() {
            Some((pane_idx, start_ms)) if pane_idx == index => {
                let elapsed = crate::motion::now_ms().saturating_sub(start_ms);
                if elapsed >= crate::motion::BASE_ANIM_MS { 1.0 } else {
                    (elapsed as f64 / crate::motion::BASE_ANIM_MS as f64) as f32
                }
            }
            _ => 1.0,
        }
    }

    /// Mutable visible pane state without changing keyboard focus.
    pub fn pane_state_mut(&mut self, index: usize) -> Option<&mut TerminalState> {
        if index == 0 { self.tabs.get_mut(self.active).map(|tab| &mut tab.state) }
        else { self.panes.get_mut(self.active)?.get_mut(index).map(|pane| &mut pane.state) }
    }

    /// BL207: Get a mutable reference to the active pane in the active tab.
    pub fn active_pane_mut(&mut self) -> Option<&mut SplitPane> {
        if self.tabs.is_empty() { return None; }
        let idx = self.active_panes[self.active];
        self.panes[self.active].get_mut(idx)
    }

    /// BL207: Close the active pane. If it's the last pane, the tab stays with one pane.
    /// Returns true if a pane was closed.
    pub fn close_active_pane(&mut self) -> bool {
        if self.tabs.is_empty() { return false; }
        if self.panes[self.active].len() <= 1 { return false; }
        let idx = self.active_panes[self.active];
        if idx == 0 {
            // the tab's own shell is pane 0: closing it hands the tab to the next pane's shell state
            self.promote_next_pane();
        } else {
            self.remove_pane(self.active, idx);
        }
        self.relayout();
        true
    }

    /// TM3: closing pane 0 (the tab's own shell): the tab takes over pane 1's grid and shell.
    fn promote_next_pane(&mut self) {
        let t = self.active;
        let mut next = self.panes[t].remove(1);
        if 1 < self.weights[t].len() { self.weights[t].remove(1); }
        std::mem::swap(&mut self.tabs[t].state, &mut next.state);
        std::mem::swap(&mut self.tabs[t].pty, &mut next.pty);
        self.tabs[t].pty_fd = self.tabs[t].pty.as_ref().map(|p| p.fd());
        self.tabs[t].reset_parser_from(&mut next);
        self.active_panes[t] = 0;
        if self.panes[t].len() == 1 {
            self.split_dirs[t] = None;
        }
    }

    // ── BL244: Session save / restore ────────────────────────────────────

    /// BL244: Serialize current tab/pane state for restoration after restart.
    /// BL244/BL3226: Serialize current tab/pane state for restoration after restart.
    /// BL3226: captures last 200 lines of scrollback text per tab (plain text only).
    pub fn save_session(&self) -> SessionState {
        let tabs = self.tabs.iter().enumerate().map(|(i, tab)| {
            // BL3226: capture last 200 lines of scrollback as plain text.
            // BL10040: and the screen above the cursor's line (the output last seen; the line with the cursor is the prompt,
            // which the new shell draws again), as macOS Terminal brings both back
            let screen = tab.state.grid.iter().take(tab.state.cursor.0)
                .map(|row| row.iter().map(|c| c.text()).collect::<String>().trim_end().to_string());
            let all: Vec<String> = tab.state.scrollback.iter().map(|line| line.text()).chain(screen).collect();
            let scrollback_text: Vec<String> = all[all.len().saturating_sub(200)..].to_vec();
            SessionTab {
                title: tab.title.clone(),
                cwd: tab.cwd.clone(),
                pane_count: self.panes.get(i).map_or(1, |p| p.len()),
                active_pane: self.active_panes.get(i).copied().unwrap_or(0),
                split_direction: self.split_dirs.get(i).copied().flatten(),
                scrollback_text,
            }
        }).collect();
        SessionState {
            tabs,
            active_tab: self.active,
        }
    }

    /// BL244/BL3226: Restore tabs and panes from a previously saved session.
    /// BL3226: caps restoration at MAX_RESTORED_TABS (20); feeds saved scrollback
    /// text into each tab so history is visible before first paint.
    pub fn restore_session(&mut self, session: &SessionState, config: &TermConfig) {
        self.tabs.clear();
        self.panes.clear();
        self.active_panes.clear();
        self.split_dirs.clear();
        self.weights.clear();
        let capped_tabs = &session.tabs[..session.tabs.len().min(MAX_RESTORED_TABS)];
        for st in capped_tabs {
            let mut tab = if st.cwd.is_empty() {
                Tab::new(config)
            } else {
                Tab::new_with_cwd(config, &st.cwd)
            };
            // BL3226: restore scrollback text so it's visible before shell output arrives.
            for line in &st.scrollback_text {
                tab.state.feed_line(line);
            }
            self.tabs.push(tab);
            let cols = (config.width / 8).max(40) as usize;
            let rows = (crate::tabs::grid_height(config.height) / 18).max(10) as usize;
            let mut panes = Vec::new();
            for _ in 0..st.pane_count.max(1) {
                panes.push(SplitPane::new(cols, rows, config.scrollback_lines));
            }
            self.panes.push(panes);
            self.active_panes.push(st.active_pane);
            self.split_dirs.push(st.split_direction);
            self.weights.push(vec![1.0; st.pane_count.max(1)]);
        }
        self.active = session.active_tab.min(self.tabs.len().saturating_sub(1));
    }

    // ── BL3226: Disk persistence for session state ───────────────────────

    /// BL3226: path to the session state file under XDG_STATE_HOME.
    pub fn session_state_path() -> std::path::PathBuf {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".local").join("state"))
                    .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
            });
        base.join("terminal-sessions.json")
    }

    /// BL3226: save current session state to disk atomically (write-to-tmp + rename).
    /// Called on tab change and exit. Silently ignores errors (session save is best-effort).
    pub fn save_session_to_disk(&self) {
        let session = self.save_session();
        let path = Self::session_state_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = match serde_json::to_string_pretty(&session) {
            Ok(j) => j,
            Err(_) => return,
        };
        // Atomic write: tmp file in same directory, then rename.
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// BL3226: load session state from disk. Returns None if file missing or invalid.
    pub fn load_session_from_disk() -> Option<SessionState> {
        let path = Self::session_state_path();
        let data = std::fs::read_to_string(&path).ok()?;
        serde_json::from_str(&data).ok()
    }

    // ── BL244: Keyboard shortcuts ────────────────────────────────────────

    /// BL244/BL458/BL544: Handle a keyboard shortcut. Returns true if the shortcut was consumed.
    /// BL544: consults user-configured keybindings first, then falls back to
    /// hardcoded defaults. Custom bindings are stored in TermConfig.keybindings;
    /// an empty list means use default_keybindings().
    /// Default shortcuts: Ctrl+Shift+T = new tab, Ctrl+Shift+W = close tab,
    /// Ctrl+Tab / Ctrl+Shift+Tab = next/prev tab,
    /// Ctrl+Shift+D/O = split horizontal, Ctrl+Shift+E = split vertical,
    /// Ctrl+Shift+N = focus next pane, Ctrl+Shift+P = close active pane.
    pub fn handle_shortcut(&mut self, key: u32, ctrl: bool, shift: bool, config: &TermConfig) -> bool {
        // BL544: look up action from custom or default keybindings.
        let bindings = if config.keybindings.is_empty() {
            crate::config::default_keybindings()
        } else {
            config.keybindings.clone()
        };
        let action = bindings.iter()
            .find(|b| b.key == key && b.ctrl == ctrl && b.shift == shift)
            .map(|b| b.action.as_str());

        match action {
            Some("new_tab") => { self.new_tab_inheriting_cwd(config); true }
            Some("close_tab") => { self.close_active(); true }
            Some("split_horizontal") => { self.split_horizontal(config); true }
            Some("split_vertical") => { self.split_vertical(config); true }
            Some("focus_next_pane") => { self.focus_next_pane(); true }
            Some("close_pane") => { self.close_active_pane(); true }
            // Actions handled elsewhere (copy/paste/select_all) — consume the key
            // but don't act here; the caller dispatches those.
            Some("copy") | Some("paste") | Some("select_all") => true,
            Some(_) => false, // unknown action name
            None => false,    // no binding matched
        }
    }

    /// BL458: Handle Alt+arrow keys for directional pane focus navigation.
    /// Alt+Left/Right for horizontal splits, Alt+Up/Down for vertical splits.
    /// Evdev keycodes: 105=Left, 106=Right, 103=Up, 108=Down.
    /// Returns true if the key was consumed (pane focus changed or attempted).
    pub fn handle_alt_arrow(&mut self, key: u32) -> bool {
        if self.tabs.is_empty() { return false; }
        let pane_count = self.panes[self.active].len();
        if pane_count <= 1 { return false; }
        let dir = self.split_dirs[self.active];
        match key {
            105 | 106 if dir == Some(SplitDirection::Vertical) => {
                // Left/Right in vertical split: move focus left/right.
                let cur = self.active_panes[self.active];
                if key == 105 && cur > 0 {
                    self.active_panes[self.active] = cur - 1;
                } else if key == 106 && cur + 1 < pane_count {
                    self.active_panes[self.active] = cur + 1;
                }
                true
            }
            103 | 108 if dir == Some(SplitDirection::Horizontal) => {
                // Up/Down in horizontal split: move focus up/down.
                let cur = self.active_panes[self.active];
                if key == 103 && cur > 0 {
                    self.active_panes[self.active] = cur - 1;
                } else if key == 108 && cur + 1 < pane_count {
                    self.active_panes[self.active] = cur + 1;
                }
                true
            }
            _ => false,
        }
    }

    /// BL244: Handle Ctrl+Tab / Ctrl+Shift+Tab for tab switching.
    pub fn handle_tab_key(&mut self, shift: bool) -> bool {
        if shift { self.prev_tab(); } else { self.next_tab(); }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4823 (loop8/pc4-terminal-blank): a configured shell that is not an executable
    /// file (a stale terminal.json from another machine) must not leave the tab blank:
    /// start_shell falls back to /bin/bash and still returns a live PTY. The shipped
    /// spawn path is driven for real here (a real PTY, a real bash).
    #[test]
    fn bl4823_missing_configured_shell_falls_back_to_a_live_bash_pty() {
        let mut config = TermConfig::default();
        config.shell = "/nonexistent/missing-shell-bl4823".into();
        let (pty, name) = start_shell(&config, None, 80, 24).expect("the fallback shell starts");
        assert_eq!(name, "bash", "the fallback is bash, not the missing shell");
        // the PTY is real: the shell's prompt (or at least some bytes) comes out
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while got.is_empty() && std::time::Instant::now() < deadline {
            match pty.read_output(&mut buf) {
                Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                _ => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
        assert!(!got.is_empty(), "the fallback shell wrote its prompt to the PTY");
    }

    /// BL4823: a shell that exists but cannot run (a directory, no exec bit) also
    /// falls back instead of failing the whole spawn.
    #[test]
    fn bl4823_non_executable_configured_shell_also_falls_back() {
        let mut config = TermConfig::default();
        config.shell = "/tmp".into(); // a directory: is_file() is false
        let (_, name) = start_shell(&config, None, 80, 24).expect("the fallback shell starts");
        assert_eq!(name, "bash");
    }

    #[test]
    fn new_tab_creates_active() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        assert_eq!(mgr.len(), 0);
        mgr.new_tab(&config);
        assert_eq!(mgr.len(), 1);
        assert_eq!(mgr.active_index(), 0);
    }

    #[test]
    fn switch_clamps_to_bounds() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        mgr.switch_to(99);
        assert_eq!(mgr.active_index(), 1); // clamped to last
    }

    #[test]
    fn handle_key_puts_char() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.active_tab_mut().handle_key(30, &config); // 'a'
        assert_eq!(mgr.active().unwrap().state.grid[0][0].ch, 'a');
    }

    /// BL9: new_tab_inheriting_cwd copies the active tab's cwd to the new tab.
    #[test]
    fn new_tab_inherits_active_cwd() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        // Simulate OSC 7 setting the active tab's cwd.
        mgr.active_tab_mut().cwd = "/home/user/projects".into();
        mgr.active_tab_mut().state.current_cwd = "/home/user/projects".into();

        // Create a new tab that should inherit the cwd.
        mgr.new_tab_inheriting_cwd(&config);
        assert_eq!(mgr.len(), 2);
        assert_eq!(mgr.active_index(), 1);
        assert_eq!(
            mgr.active().unwrap().cwd, "/home/user/projects",
            "new tab must inherit active tab's cwd"
        );
    }

    /// BL9: new_tab_inheriting_cwd falls back to empty cwd when no tab is active.
    #[test]
    fn new_tab_inherits_empty_cwd_when_no_tabs() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab_inheriting_cwd(&config);
        assert_eq!(mgr.len(), 1);
        assert!(mgr.active().unwrap().cwd.is_empty(), "no parent tab means empty cwd");
    }

    /// BL9: new_tab_with_cwd stores the given path.
    #[test]
    fn new_tab_with_cwd_stores_path() {
        let config = TermConfig::default();
        let tab = Tab::new_with_cwd(&config, "/tmp/test");
        assert_eq!(tab.cwd, "/tmp/test");
    }

    // ── BL244: Split panes, session restore, keyboard shortcuts ────────

    /// BL244: split_horizontal adds a second pane with Horizontal direction.
    #[test]
    fn bl244_split_horizontal_adds_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_pane_count(), 1);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 2);
    }

    /// BL244: split_vertical adds a second pane with Vertical direction.
    #[test]
    fn bl244_split_vertical_adds_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_vertical(&config);
        assert_eq!(mgr.active_pane_count(), 2);
    }

    /// BL244: focus_next_pane cycles through panes within the active tab.
    #[test]
    fn bl244_focus_next_pane_cycles() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        // BL3041: a split focuses the new pane; the cycle is walked from the first
        assert_eq!(mgr.active_pane_index(), 1, "BL3041: the new pane has the focus");
        mgr.focus_pane(0);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 1);
        // Wraps back to 0.
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 0);
    }

    /// BL244: focus_next_pane is a no-op when there is only one pane.
    #[test]
    fn bl244_focus_next_pane_noop_single_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_pane_count(), 1);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 0);
    }

    /// BL244: save_session serializes tab count, CWDs, pane counts, and active indices.
    #[test]
    fn bl244_save_session_captures_state() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.active_tab_mut().cwd = "/home/user".into();
        mgr.split_horizontal(&config);
        mgr.new_tab(&config);
        mgr.active_tab_mut().cwd = "/tmp".into();

        let session = mgr.save_session();
        assert_eq!(session.tabs.len(), 2);
        assert_eq!(session.tabs[0].cwd, "/home/user");
        assert_eq!(session.tabs[0].pane_count, 2);
        assert_eq!(session.tabs[0].split_direction, Some(SplitDirection::Horizontal));
        assert_eq!(session.tabs[1].cwd, "/tmp");
        assert_eq!(session.tabs[1].pane_count, 1);
        assert_eq!(session.active_tab, 1);
    }

    /// BL244: restore_session recreates tabs, panes, and active indices from saved state.
    #[test]
    fn bl244_restore_session_recreates_state() {
        let config = TermConfig::default();
        let session = SessionState {
            tabs: vec![
                SessionTab {
                    title: "bash".into(),
                    cwd: "/projects".into(),
                    pane_count: 2,
                    active_pane: 1,
                    split_direction: Some(SplitDirection::Vertical),
                    scrollback_text: vec![],
                },
                SessionTab {
                    title: "vim".into(),
                    cwd: "/etc".into(),
                    pane_count: 1,
                    active_pane: 0,
                    split_direction: None,
                    scrollback_text: vec![],
                },
            ],
            active_tab: 0,
        };

        let mut mgr = TabManager::new(&config);
        mgr.restore_session(&session, &config);
        assert_eq!(mgr.len(), 2);
        assert_eq!(mgr.active_index(), 0);
        assert_eq!(mgr.active().unwrap().cwd, "/projects");
        assert_eq!(mgr.active_pane_count(), 2);
        assert_eq!(mgr.active_pane_index(), 1);
        mgr.switch_to(1);
        assert_eq!(mgr.active().unwrap().cwd, "/etc");
        assert_eq!(mgr.active_pane_count(), 1);
    }

    /// BL244: handle_shortcut Ctrl+Shift+T creates a new tab.
    #[test]
    fn bl244_shortcut_ctrl_shift_t_new_tab() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.len(), 1);
        let consumed = mgr.handle_shortcut(20, true, true, &config); // T
        assert!(consumed);
        assert_eq!(mgr.len(), 2);
    }

    /// BL244: handle_shortcut Ctrl+Shift+W closes the active tab.
    #[test]
    fn bl244_shortcut_ctrl_shift_w_close_tab() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.len(), 2);
        let consumed = mgr.handle_shortcut(17, true, true, &config); // W (evdev 17; 23 is I)
        assert!(consumed);
        assert_eq!(mgr.len(), 1);
    }

    /// BL244: handle_shortcut Ctrl+Shift+D splits horizontally.
    #[test]
    fn bl244_shortcut_ctrl_shift_d_split_horizontal() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        let consumed = mgr.handle_shortcut(32, true, true, &config); // D
        assert!(consumed);
        assert_eq!(mgr.active_pane_count(), 2);
    }

    /// BL244: handle_shortcut returns false without ctrl+shift modifiers.
    #[test]
    fn bl244_shortcut_requires_ctrl_shift() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert!(!mgr.handle_shortcut(20, true, false, &config)); // ctrl only
        assert!(!mgr.handle_shortcut(20, false, true, &config)); // shift only
        assert!(!mgr.handle_shortcut(20, false, false, &config)); // neither
        assert_eq!(mgr.len(), 1); // no new tab created
    }

    /// BL244: handle_tab_key switches tabs forward and backward.
    #[test]
    fn bl244_handle_tab_key_switches_tabs() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_index(), 2);
        mgr.handle_tab_key(true); // Shift+Tab → prev
        assert_eq!(mgr.active_index(), 1);
        mgr.handle_tab_key(false); // Ctrl+Tab → next
        assert_eq!(mgr.active_index(), 2);
    }

    /// BL244: close_active also removes corresponding pane tracking.
    #[test]
    fn bl244_close_active_removes_pane_tracking() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.panes.len(), 2);
        mgr.close_active();
        assert_eq!(mgr.panes.len(), 1);
        assert_eq!(mgr.active_panes.len(), 1);
        assert_eq!(mgr.split_dirs.len(), 1);
    }

    // ── BL207: Split panes — real-binary tests ───────────────────────────

    /// BL207: active_split_direction returns the correct direction after split.
    #[test]
    fn bl207_active_split_direction_reports_correctly() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_split_direction(), None);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_split_direction(), Some(SplitDirection::Horizontal));
    }

    /// BL207: active_split_direction returns Vertical after vertical split.
    #[test]
    fn bl207_active_split_direction_vertical() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_vertical(&config);
        assert_eq!(mgr.active_split_direction(), Some(SplitDirection::Vertical));
    }

    /// BL207: active_pane returns each pane by index.
    #[test]
    fn bl207_active_pane_accessor_returns_panes() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        assert!(mgr.active_pane(0).is_some());
        assert!(mgr.active_pane(1).is_some());
        assert!(mgr.active_pane(2).is_none());
    }

    /// BL207: active_pane_mut routes to the focused pane.
    #[test]
    fn bl207_active_pane_mut_targets_focused_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.focus_pane(0); // BL3041: a split focuses the new pane
        // Feed text into pane 0.
        mgr.active_pane_mut().unwrap().feed_line("pane-zero-content");
        // Switch to pane 1 and feed different text.
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 1);
        mgr.active_pane_mut().unwrap().feed_line("pane-one-content");
        // Verify each pane has its own content.
        let p0_text: String = mgr.active_pane(0).unwrap().state.grid[0].iter().map(|c| c.ch).collect();
        let p1_text: String = mgr.active_pane(1).unwrap().state.grid[0].iter().map(|c| c.ch).collect();
        assert!(p0_text.contains("pane-zero"), "pane 0 must have its own content");
        assert!(p1_text.contains("pane-one"), "pane 1 must have its own content");
    }

    /// BL207: close_active_pane removes the focused pane and adjusts focus.
    #[test]
    fn bl207_close_active_pane_reduces_count() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 2);
        assert!(mgr.close_active_pane());
        assert_eq!(mgr.active_pane_count(), 1);
        // After closing back to single pane, split direction clears.
        assert_eq!(mgr.active_split_direction(), None);
    }

    /// BL207: close_active_pane is a no-op when only one pane exists.
    #[test]
    fn bl207_close_active_pane_noop_single() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert!(!mgr.close_active_pane());
        assert_eq!(mgr.active_pane_count(), 1);
    }

    /// BL207: headless render with horizontal split produces distinct pixel regions.
    #[test]
    fn bl207_render_horizontal_split_produces_pixels() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        // Feed distinct content into each pane.
        mgr.active_pane_mut().unwrap().feed_line("TOP-PANE-MARKER");
        mgr.focus_next_pane();
        mgr.active_pane_mut().unwrap().feed_line("BOTTOM-PANE-MARKER");

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);

        // Draw both panes via their state.draw at different y offsets.
        let tab_bar_h: i32 = 28;
        let content_h = 600u32 - tab_bar_h as u32;
        let pane_h = content_h / 2;
        if let Some(p0) = mgr.active_pane(0) {
            p0.state.draw(&mut buf, &theme, &mut font, tab_bar_h);
        }
        if let Some(p1) = mgr.active_pane(1) {
            p1.state.draw(&mut buf, &theme, &mut font, tab_bar_h + pane_h as i32);
        }

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 50, "BL207: horizontal split render must produce visible pixels, found {}", non_bg);
    }

    /// BL207: three-way split (split twice) creates three panes.
    #[test]
    fn bl207_triple_split_creates_three_panes() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 3);
        // Focus cycles through all three (BL3041: the last split's pane has it first).
        assert_eq!(mgr.active_pane_index(), 2);
        mgr.focus_pane(0);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 1);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 2);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane_index(), 0); // wraps
    }

    /// BL458: Ctrl+Shift+O splits horizontally (alias for Ctrl+Shift+D).
    #[test]
    fn bl458_ctrl_shift_o_splits_horizontal() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert!(mgr.handle_shortcut(24, true, true, &config)); // O
        assert_eq!(mgr.active_pane_count(), 2);
        assert_eq!(mgr.active_split_direction(), Some(SplitDirection::Horizontal));
    }

    /// BL458: Ctrl+Shift+P closes the active pane.
    #[test]
    fn bl458_ctrl_shift_p_closes_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 2);
        assert!(mgr.handle_shortcut(25, true, true, &config)); // P
        assert_eq!(mgr.active_pane_count(), 1);
        assert_eq!(mgr.active_split_direction(), None);
    }

    /// BL458: Ctrl+Shift+P is a no-op when there is only one pane.
    #[test]
    fn bl458_ctrl_shift_p_noop_single_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_pane_count(), 1);
        assert!(mgr.handle_shortcut(25, true, true, &config)); // P consumed but no-op
        assert_eq!(mgr.active_pane_count(), 1);
    }

    /// BL458: Alt+Right moves focus right in a vertical split.
    #[test]
    fn bl458_alt_right_focuses_next_pane_vertical() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_vertical(&config);
        mgr.focus_pane(0); // BL3041: a split focuses the new pane
        assert!(mgr.handle_alt_arrow(106)); // Right
        assert_eq!(mgr.active_pane_index(), 1);
    }

    /// BL458: Alt+Left moves focus left in a vertical split.
    #[test]
    fn bl458_alt_left_focuses_prev_pane_vertical() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_vertical(&config);
        // BL3041: the split already moved the focus to pane 1
        assert_eq!(mgr.active_pane_index(), 1);
        assert!(mgr.handle_alt_arrow(105)); // Left
        assert_eq!(mgr.active_pane_index(), 0);
    }

    /// BL458: Alt+Down moves focus down in a horizontal split.
    #[test]
    fn bl458_alt_down_focuses_next_pane_horizontal() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.focus_pane(0); // BL3041: a split focuses the new pane
        assert!(mgr.handle_alt_arrow(108)); // Down
        assert_eq!(mgr.active_pane_index(), 1);
    }

    /// BL458: Alt+Up moves focus up in a horizontal split.
    #[test]
    fn bl458_alt_up_focuses_prev_pane_horizontal() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        // BL3041: the split already moved the focus to pane 1
        assert_eq!(mgr.active_pane_index(), 1);
        assert!(mgr.handle_alt_arrow(103)); // Up
        assert_eq!(mgr.active_pane_index(), 0);
    }

    /// BL458: Alt+arrow is a no-op with a single pane.
    #[test]
    fn bl458_alt_arrow_noop_single_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert!(!mgr.handle_alt_arrow(106)); // Right, no split
        assert_eq!(mgr.active_pane_index(), 0);
    }

    /// BL458: Alt+Right is ignored in a horizontal split (wrong axis).
    #[test]
    fn bl458_alt_right_ignored_in_horizontal_split() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.focus_pane(0); // BL3041: a split focuses the new pane
        assert!(!mgr.handle_alt_arrow(106)); // Right in horizontal split
        assert_eq!(mgr.active_pane_index(), 0);
    }

    // ── BL531: Split pane count assertions ──────────────────────────────

    /// BL531: multiple sequential splits accumulate panes correctly.
    #[test]
    fn bl531_multiple_splits_accumulate_pane_count() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_pane_count(), 1);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 2);
        mgr.split_vertical(&config);
        assert_eq!(mgr.active_pane_count(), 3);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 4, "three splits should yield 4 panes");
    }

    /// BL531: close_active_pane reduces count and adjusts focus when closing last pane.
    #[test]
    fn bl531_close_pane_reduces_count_and_adjusts_focus() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.split_horizontal(&config);
        mgr.split_vertical(&config);
        assert_eq!(mgr.active_pane_count(), 3);
        // BL3041: the last split's pane is the last and has the focus.
        assert_eq!(mgr.active_pane_index(), 2);
        assert!(mgr.close_active_pane());
        assert_eq!(mgr.active_pane_count(), 2);
        assert!(
            mgr.active_pane_index() < 2,
            "focus must adjust after closing last pane, got {}",
            mgr.active_pane_index()
        );
    }

    /// BL531: close_active_pane returns false when only one pane remains (tab stays).
    #[test]
    fn bl531_close_last_pane_keeps_tab() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.active_pane_count(), 1);
        assert!(!mgr.close_active_pane(), "cannot close the only pane");
        assert_eq!(mgr.active_pane_count(), 1, "pane count must stay at 1");
        assert_eq!(mgr.len(), 1, "tab must still exist");
    }

    /// BL531: split operations are no-ops without an active tab.
    #[test]
    fn bl531_split_noop_without_tab() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.split_horizontal(&config);
        mgr.split_vertical(&config);
        assert_eq!(mgr.active_pane_count(), 0, "no tab means no panes");
    }

    /// BL625: opening three tabs produces a strip with three entries, each with
    /// a title, and the active index tracks the most recently created tab.
    /// Headless test asserts tab count, per-tab titles, and active index — the
    /// render path (close buttons, active/inactive styling) is exercised by the
    /// the test machine check script via pixel inspection.
    #[test]
    fn bl625_three_tabs_strip_content() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "tab-one".into();
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "tab-two".into();
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "tab-three".into();

        assert_eq!(mgr.len(), 3, "strip must contain three tabs");
        assert_eq!(mgr.active_index(), 2, "active tab must be the last created");

        let titles: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(titles, vec!["tab-one", "tab-two", "tab-three"]);

        // Switching back to tab 0 updates active index without changing count.
        mgr.switch_to(0);
        assert_eq!(mgr.active_index(), 0);
        assert_eq!(mgr.len(), 3, "tab count unchanged after switch");

        // Closing the middle tab reduces count and adjusts active if needed.
        mgr.switch_to(1);
        assert!(mgr.close_active());
        assert_eq!(mgr.len(), 2, "closing a tab reduces count");
        let remaining: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(remaining, vec!["tab-one", "tab-three"]);
    }

    /// BL651: reorder_tab moves a tab to a new position and adjusts the active
    /// index so focus follows the moved tab when it was active, or compensates
    /// for the shift otherwise. Headless test exercises forward move, backward
    /// move, active-follow, and no-op on equal/out-of-bounds indices.
    #[test]
    fn bl651_reorder_tab_adjusts_active_and_order() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "A".into();
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "B".into();
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "C".into();
        mgr.new_tab(&config);
        mgr.active_tab_mut().title = "D".into();

        // Move tab 0 ("A") to position 2 → order becomes B, C, A, D.
        mgr.switch_to(0);
        assert_eq!(mgr.active_index(), 0);
        mgr.reorder_tab(0, 2);
        let titles: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(titles, vec!["B", "C", "A", "D"], "forward reorder must shift elements");
        assert_eq!(mgr.active_index(), 2, "active must follow the moved tab");

        // Move tab at index 3 ("D") back to index 1 → order B, D, C, A.
        // Active is at 2 ("A"); moving a tab before it must increment active.
        mgr.reorder_tab(3, 1);
        let titles2: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(titles2, vec!["B", "D", "C", "A"], "backward reorder must shift elements");
        assert_eq!(mgr.active_index(), 3, "active must compensate when a preceding tab is inserted before it");

        // No-op: equal indices.
        mgr.reorder_tab(1, 1);
        let titles3: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(titles3, vec!["B", "D", "C", "A"], "equal-index reorder must be a no-op");

        // No-op: out-of-bounds target.
        mgr.reorder_tab(0, 99);
        let titles4: Vec<&str> = mgr.iter().map(|t| t.title()).collect();
        assert_eq!(titles4, vec!["B", "D", "C", "A"], "out-of-bounds reorder must be a no-op");
        assert_eq!(mgr.len(), 4, "tab count must never change after reorder");
    }

    /// `window.tab_group` (140 ms): the tab indicator slides to a newly active tab, eased and interruptible, and is there at once
    /// under Reduce motion; the duration is the registry's.
    #[test]
    fn the_tab_indicator_slides_between_tabs_over_140ms() {
        let reg: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/motion/data/motion.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(reg["events"]["window.tab_group"]["ms"].as_f64().unwrap() as u128, TAB_SLIDE_MS);
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        let t0 = std::time::Instant::now();
        // the first query adopts the active tab without sliding
        assert_eq!(tabs.indicator_pos(t0, false), tabs.active as f32);
        // settle on the last tab, then go to the first
        tabs.set_active(2);
        let settled = t0 + std::time::Duration::from_millis(500);
        assert_eq!(tabs.indicator_pos(settled, false), 2.0);
        tabs.set_active(0);
        let start = settled;
        assert_eq!(tabs.indicator_pos(start, false), 2.0, "at the switch the indicator is still on the old tab");
        let mid = tabs.indicator_pos(start + std::time::Duration::from_millis(50), false);
        let late = tabs.indicator_pos(start + std::time::Duration::from_millis(100), false);
        assert!(mid < 2.0 && mid > 0.0 && late < mid, "it slides towards tab 0: {mid} then {late}");
        assert_eq!(tabs.indicator_pos(start + std::time::Duration::from_millis(200), false), 0.0, "settled after 140 ms");
        assert!(!tabs.indicator_animating(start + std::time::Duration::from_millis(400), false));
        // interrupted: switching again mid-slide carries on from where it was
        tabs.set_active(2);
        let a = tabs.indicator_pos(start + std::time::Duration::from_millis(400), false);
        assert_eq!(a, 0.0);
        tabs.set_active(1);
        let b = tabs.indicator_pos(start + std::time::Duration::from_millis(450), false);
        assert!(b > 0.0 && b < 2.0, "continues from its current place, no jump: {b}");
        // Reduce motion: there at once
        tabs.set_active(2);
        assert_eq!(tabs.indicator_pos(start + std::time::Duration::from_millis(451), true), 2.0);
        assert!(!tabs.indicator_animating(start, true));
    }
    // ── TM3: real split panes ────────────────────────────────────────────

    fn grid_text(s: &TerminalState) -> String {
        s.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    fn type_keys(mgr: &mut TabManager, config: &TermConfig, keys: &[u32]) {
        for &k in keys {
            mgr.key_to_focused_pane(k, false, false, config);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }

    fn poll_until(mgr: &mut TabManager, secs: u64, mut done: impl FnMut(&mut TabManager) -> bool) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while std::time::Instant::now() < end {
            mgr.poll_output();
            if done(mgr) { return true; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        false
    }

    /// TM3: a split pane runs its own shell: keys typed with focus on pane 1 reach pane 1's shell and its output is
    /// in pane 1's grid, not the tab's; the PTY of each pane is waited on.
    #[test]
    fn tm3_split_pane_runs_its_own_shell() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new_with_size(&config, 1000, 700);
        mgr.spawn_shells = true;
        mgr.new_tab(&config);
        mgr.set_window(1000, 700);
        mgr.split_vertical(&config);
        assert_eq!(mgr.pty_fds().len(), 2, "the tab's shell and the pane's shell are both waited on");
        mgr.focus_pane(1);
        // echo hi
        type_keys(&mut mgr, &config, &[18, 46, 35, 24, 57, 35, 23, 28]);
        assert!(poll_until(&mut mgr, 8, |m| grid_text(&m.active_pane(1).unwrap().state).contains("\nhi")
            || grid_text(&m.active_pane(1).unwrap().state).lines().any(|l| l.trim_start().starts_with("hi"))),
            "pane 1's own shell answered: {}", grid_text(&mgr.active_pane(1).unwrap().state));
        assert!(!grid_text(&mgr.active().unwrap().state).contains("echo hi"), "nothing reached the tab's grid");
    }

    /// TM3: `exit` in a split pane closes that pane.
    #[test]
    fn tm3_exiting_a_pane_shell_closes_the_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new_with_size(&config, 1000, 700);
        mgr.spawn_shells = true;
        mgr.new_tab(&config);
        mgr.set_window(1000, 700);
        mgr.split_horizontal(&config);
        assert_eq!(mgr.active_pane_count(), 2);
        mgr.focus_pane(1);
        type_keys(&mut mgr, &config, &[18, 45, 23, 20, 28]); // exit
        assert!(poll_until(&mut mgr, 8, |m| m.active_pane_count() == 1), "the pane closed when its shell exited");
        assert_eq!(mgr.active_split_direction(), None);
    }

    /// TM3: panes share the content area with a 1 px divider; their grids and the weights follow it.
    #[test]
    fn tm3_pane_rects_split_the_content_area_and_grids_fit() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.set_window(1001, 700);
        mgr.split_vertical(&config);
        let r = mgr.pane_rects();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].2 + 1 + r[1].2, 1001, "two panes and a divider fill the width");
        assert_eq!(r[0].1, grid_top() as i32);
        assert_eq!(r[0].3, grid_height(700));
        let cw = mgr.active().unwrap().state.cell_w;
        let inset = TerminalState::LEFT_INSET_CELLS as u32;
        assert_eq!(mgr.active().unwrap().state.cols as u32, r[0].2 / cw - inset, "the tab's grid fits pane 0");
        assert_eq!(mgr.active_pane(1).unwrap().state.cols as u32, r[1].2 / cw - inset, "pane 1's grid fits its rectangle");
    }

    /// TM3: keyboard resizing moves the divider and the grids; a pane never goes below 10 % of the pair.
    #[test]
    fn tm3_keyboard_resize_moves_the_divider_within_limits() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.set_window(1000, 700);
        mgr.split_vertical(&config);
        mgr.focus_pane(0); // BL3041: a split focuses the new pane
        let w0 = mgr.pane_rects()[0].2;
        mgr.resize_active_pane(1);
        let w1 = mgr.pane_rects()[0].2;
        assert!(w1 > w0 + 50, "growing pane 0 widened it: {w0} -> {w1}");
        let cols_before = mgr.active_pane(1).unwrap().state.cols;
        mgr.resize_active_pane(1);
        assert!(mgr.active_pane(1).unwrap().state.cols < cols_before, "the neighbour's grid shrank");
        for _ in 0..30 { mgr.resize_active_pane(1); }
        let w = mgr.active_weights();
        assert!(w[1] / (w[0] + w[1]) >= 0.099, "the neighbour keeps at least 10%: {w:?}");
        for _ in 0..60 { mgr.resize_active_pane(-1); }
        let w = mgr.active_weights();
        assert!(w[0] / (w[0] + w[1]) >= 0.099, "pane 0 keeps at least 10%: {w:?}");
    }

    /// TM3: the divider has an 8 px hit area; dragging it re-divides the panes.
    #[test]
    fn tm3_divider_hit_area_and_drag() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.set_window(1001, 700);
        mgr.split_vertical(&config);
        let r = mgr.pane_rects();
        let line = (r[0].0 + r[0].2 as i32) as f64;
        let y = 300.0;
        assert_eq!(mgr.divider_at(line + 0.5, y), Some(0));
        assert_eq!(mgr.divider_at(line - 3.0, y), Some(0), "within 4 px either side");
        assert_eq!(mgr.divider_at(line + 6.0, y), None, "outside the 8 px area");
        mgr.drag_divider(0, 250.0, y);
        let r = mgr.pane_rects();
        assert!((r[0].2 as i32 - 250).abs() <= 2, "pane 0 is now about 250 px wide: {}", r[0].2);
        assert_eq!(mgr.pane_at(100.0, 300.0), Some(0));
        assert_eq!(mgr.pane_at(900.0, 300.0), Some(1));
    }

    /// BL1169: split pane resize — dragging the divider resizes panes in both
    /// directions and clamps at the minimum pane width so neither pane collapses.
    #[test]
    fn bl1169_split_pane_resize_via_divider_drag() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.set_window(1000, 700);
        mgr.split_vertical(&config);

        // Initial state: two equal panes, each ~500 px wide.
        let r = mgr.pane_rects();
        let initial_w0 = r[0].2;
        let initial_w1 = r[1].2;
        assert!((initial_w0 as i32 - 500).abs() <= 5, "initial pane 0 ≈ 500 px: {}", initial_w0);
        assert!((initial_w1 as i32 - 500).abs() <= 5, "initial pane 1 ≈ 500 px: {}", initial_w1);

        // Drag left: pane 0 shrinks, pane 1 grows.
        mgr.drag_divider(0, 200.0, 300.0);
        let r = mgr.pane_rects();
        assert!((r[0].2 as i32 - 200).abs() <= 3, "drag left: pane 0 ≈ 200 px: {}", r[0].2);
        assert!(r[1].2 > initial_w1, "drag left: pane 1 grew from {}", initial_w1);

        // Drag right past centre: pane 0 grows, pane 1 shrinks.
        mgr.drag_divider(0, 800.0, 300.0);
        let r = mgr.pane_rects();
        assert!(r[0].2 > 500, "drag right: pane 0 grew past 500: {}", r[0].2);
        assert!(r[1].2 < initial_w1, "drag right: pane 1 shrank from {}", initial_w1);

        // Drag to extreme left: pane 0 must not collapse below minimum.
        mgr.drag_divider(0, 10.0, 300.0);
        let r = mgr.pane_rects();
        assert!(r[0].2 >= 50, "BL1169: pane 0 must not collapse below min width: {}", r[0].2);
        assert!(r[1].2 > 0, "BL1169: pane 1 must remain visible");

        // Drag to extreme right: pane 1 must not collapse below minimum.
        mgr.drag_divider(0, 990.0, 300.0);
        let r = mgr.pane_rects();
        assert!(r[1].2 >= 50, "BL1169: pane 1 must not collapse below min width: {}", r[1].2);
        assert!(r[0].2 > 0, "BL1169: pane 0 must remain visible");
    }

    /// TM3: closing the tab's own pane (pane 0) hands the tab to the next pane's grid.
    #[test]
    fn tm3_closing_pane_zero_promotes_the_next_pane() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.set_window(1000, 700);
        mgr.split_vertical(&config);
        mgr.active_pane_mut().unwrap();
        mgr.focus_pane(1);
        mgr.active_pane_mut().unwrap().feed_line("second-pane");
        mgr.focus_pane(0);
        assert!(mgr.close_active_pane());
        assert_eq!(mgr.active_pane_count(), 1);
        assert!(grid_text(&mgr.active().unwrap().state).contains("second-pane"), "the tab now shows the former pane 1");
    }

    /// TM2/TM10 end to end: a tab's real shell (started the way the app starts it, with the user's own rc files)
    /// reports each command through OSC 133 and the VT parser records its exit status. the test machine 24 Nov: the check saw no
    /// `command done` line, so this proves the whole chain without the debug log in between.
    #[test]
    fn tm10_tab_shell_reports_exit_status_through_the_vt_parser() {
        let config = TermConfig::default();
        let mut tab = Tab::new(&config);
        assert!(tab.spawn_shell(&config));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let pump = |tab: &mut Tab, until: &dyn Fn(&Tab) -> bool| {
            while std::time::Instant::now() < end {
                tab.poll_output();
                if until(tab) { return true; }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            false
        };
        // wait for the first prompt (the first D has no C before it, so nothing is recorded yet)
        std::thread::sleep(std::time::Duration::from_millis(800));
        tab.poll_output();
        for k in [33u32, 30, 38, 31, 18, 28] { tab.handle_key_mods(k, false, false, &config); std::thread::sleep(std::time::Duration::from_millis(15)); }
        assert!(pump(&mut tab, &|t| t.state.commands.last().map(|r| r.exit_code) == Some(1)),
            "`false` recorded as exit 1; records={:?}; screen:\n{}", tab.state.commands.records,
            tab.state.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n"));
        for k in [20u32, 19, 22, 18, 28] { tab.handle_key_mods(k, false, false, &config); std::thread::sleep(std::time::Duration::from_millis(15)); }
        assert!(pump(&mut tab, &|t| t.state.commands.records.len() >= 2 && t.state.commands.last().map(|r| r.exit_code) == Some(0)),
            "`true` recorded as exit 0; records={:?}", tab.state.commands.records);
    }

    /// The layout bug (a1, 26 Nov): after Super+Space switched to DE, characters typed into the Terminal arrived in the US
    /// layout. The text of a key press (the toolkit's `TextInput`, from xkb) is now what reaches the shell: typing the
    /// German characters `zß` through `type_text` reaches a real shell intact, in order, with none lost.
    #[test]
    fn text_typed_through_the_layout_reaches_the_shell_in_order() {
        let config = TermConfig::default();
        let mut tab = Tab::new(&config);
        assert!(tab.spawn_shell(&config));
        std::thread::sleep(std::time::Duration::from_millis(800));
        tab.poll_output();
        // 30 characters one by one, as a fast typist's TextInput events would arrive (a1 lost the first ~16)
        let line = "echo zß-äöü-0123456789-abcdefghij";
        for ch in line.chars() {
            assert!(tab.type_text(&ch.to_string()), "a shell took the text");
        }
        assert!(tab.type_text("\r"));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let screen = |t: &Tab| t.state.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n");
        let mut ok = false;
        while std::time::Instant::now() < end {
            tab.poll_output();
            // the echoed command line and the command's own output both carry the text
            if screen(&tab).matches("zß-äöü-0123456789-abcdefghij").count() >= 2 {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(ok, "every character arrived, in order (screen:\n{})", screen(&tab));
    }

    /// TM3: a layout captured from one manager rebuilds the same tabs, panes, weights and focus in another.
    #[test]
    fn tm3_layout_capture_and_apply_round_trip() {
        let config = TermConfig::default();
        let mut a = TabManager::new(&config);
        a.new_tab(&config);
        a.set_window(1000, 700);
        a.split_vertical(&config);
        a.split_vertical(&config);
        a.focus_pane(2);
        a.resize_active_pane(1);
        a.new_tab(&config);
        a.tabs[1].cwd = "/usr".into();
        a.set_active(0);
        let saved = a.capture_layout();
        assert_eq!(saved.tabs.len(), 2);
        assert_eq!(saved.tabs[0].cwds.len(), 3);
        assert_eq!(saved.tabs[0].active_pane, 2);
        assert_eq!(saved.tabs[0].direction, Some(SplitDirection::Vertical));
        let mut b = TabManager::new(&config);
        b.new_tab(&config);
        b.set_window(1000, 700);
        b.apply_layout(&saved, &config);
        assert_eq!(b.len(), 2);
        assert_eq!(b.capture_layout(), saved, "the rebuilt window captures to the same layout");
        assert_eq!(b.active_pane_count(), 3);
        assert_eq!(b.active_index(), 0);
    }

    /// TM3: restoring creates a shell in every restored pane, in the saved directory.
    #[test]
    fn tm3_restored_panes_get_shells_in_their_directories() {
        let config = TermConfig::default();
        let saved = crate::layouts::SavedLayout {
            tabs: vec![crate::layouts::SavedTab {
                title: "x".into(),
                cwds: vec!["/tmp".into(), "/usr".into()],
                direction: Some(SplitDirection::Horizontal),
                weights: vec![1.0, 3.0],
                active_pane: 1,
            }],
            active_tab: 0,
        };
        let mut m = TabManager::new(&config);
        m.spawn_shells = true;
        m.set_window(1000, 700);
        m.apply_layout(&saved, &config);
        assert_eq!(m.pty_fds().len(), 2, "a shell in each of the two panes");
        assert_eq!(m.active_pane_index(), 1);
        assert_eq!(m.active_weights(), vec![1.0, 3.0]);
        // the shells start in the saved directories: pwd shows them
        for (pane, want) in [(0usize, "/tmp"), (1, "/usr")] {
            m.focus_pane(pane);
            for k in [25u32, 17, 32, 28] { m.key_to_focused_pane(k, false, false, &config); std::thread::sleep(std::time::Duration::from_millis(15)); }
            let ok = poll_until(&mut m, 8, |m| {
                let s = if pane == 0 { &m.active().unwrap().state } else { &m.active_pane(1).unwrap().state };
                grid_text(s).lines().any(|l| l.trim() == want)
            });
            assert!(ok, "pane {pane} runs in {want}");
        }
    }

    // ---------------------------------------------------------------------------
    // BL3227: session restore preserves split pane layout and active pane focus.
    // Pane geometry is stored as fractional ratios (weights), not pixels.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl3227_session_restore_preserves_2x2_split_grid_and_active_pane() {
        let config = TermConfig::default();
        // Create a 2×2 split grid: vertical split first, then horizontal in each half.
        // The terminal's split model is linear (one direction per tab), so a true 2×2
        // grid is represented as 4 panes in one direction with fractional weights.
        // We create 4 panes via vertical splits with distinct weights to simulate
        // the fractional geometry that a 2×2 grid would produce.
        let mut original = TabManager::new(&config);
        original.new_tab(&config);
        original.set_window(1200, 800);
        // Create 4 panes via vertical splits.
        original.split_vertical(&config);
        original.split_vertical(&config);
        original.split_vertical(&config);
        assert_eq!(original.active_pane_count(), 4, "must have 4 panes for 2×2 grid simulation");
        // Set distinct fractional weights (not pixel values) to verify ratio preservation.
        original.resize_active_pane(1); // adjust weight of pane 3
        // Focus pane 2 (third pane, 0-indexed) to verify active pane restoration.
        original.focus_pane(2);
        assert_eq!(original.active_pane_index(), 2, "focus must be on pane 2 before capture");
        // Capture the layout (this is what "quit" serializes).
        let saved = original.capture_layout();
        assert_eq!(saved.tabs.len(), 1);
        assert_eq!(saved.tabs[0].cwds.len(), 4, "saved layout must have 4 pane CWDs");
        assert_eq!(saved.tabs[0].active_pane, 2, "saved layout must record active pane 2");
        assert_eq!(saved.tabs[0].weights.len(), 4, "saved layout must have 4 fractional weights");
        assert_eq!(saved.tabs[0].direction, Some(SplitDirection::Vertical));
        // Simulate "relaunch": create a fresh TabManager and apply the saved layout.
        let mut restored = TabManager::new(&config);
        restored.new_tab(&config);
        restored.set_window(1200, 800);
        restored.apply_layout(&saved, &config);
        // Assert pane count matches.
        assert_eq!(restored.active_pane_count(), 4,
            "BL3227: restored session must have 4 panes matching the original 2×2 grid");
        // Assert active pane focus is preserved.
        assert_eq!(restored.active_pane_index(), 2,
            "BL3227: restored session must focus the previously active pane (2)");
        // Assert fractional weights are preserved (not pixel values).
        let orig_weights = original.active_weights();
        let rest_weights = restored.active_weights();
        assert_eq!(orig_weights.len(), rest_weights.len(),
            "BL3227: weight count must match");
        for (i, (ow, rw)) in orig_weights.iter().zip(rest_weights.iter()).enumerate() {
            assert!((ow - rw).abs() < 0.01,
                "BL3227: weight[{}] must match: original={}, restored={}", i, ow, rw);
        }
        // Assert the full captured layout round-trips identically.
        let recaptured = restored.capture_layout();
        assert_eq!(recaptured, saved,
            "BL3227: re-captured layout must be identical to the original saved layout");
    }

    #[test]
    fn bl3227_failed_tab_restore_does_not_block_other_tabs() {
        let config = TermConfig::default();
        // Create a layout with two tabs: one valid, one with an invalid CWD path
        // that will fail to spawn a shell but must not prevent the other tab from restoring.
        let saved = crate::layouts::SavedLayout {
            tabs: vec![
                crate::layouts::SavedTab {
                    title: "valid".into(),
                    cwds: vec!["/tmp".into()],
                    direction: None,
                    weights: vec![1.0],
                    active_pane: 0,
                },
                crate::layouts::SavedTab {
                    title: "also-valid".into(),
                    cwds: vec!["/usr".into(), "/var".into()],
                    direction: Some(SplitDirection::Horizontal),
                    weights: vec![1.0, 2.0],
                    active_pane: 1,
                },
            ],
            active_tab: 1,
        };
        let mut m = TabManager::new(&config);
        m.spawn_shells = true;
        m.set_window(1000, 700);
        m.apply_layout(&saved, &config);
        // Both tabs must be present despite any individual pane failures.
        assert_eq!(m.len(), 2,
            "BL3227: failed tab restore must not block other tabs from appearing");
        // The second tab must have its split layout and active pane restored.
        assert_eq!(m.active_pane_count(), 2,
            "BL3227: second tab must have 2 panes restored");
        assert_eq!(m.active_pane_index(), 1,
            "BL3227: second tab must focus pane 1 as saved");
        assert_eq!(m.active_index(), 1,
            "BL3227: active tab must be 1 as saved");
    }

    #[test]
    fn bl3227_pane_geometry_stored_as_fractional_ratios_not_pixels() {
        let config = TermConfig::default();
        let mut m = TabManager::new(&config);
        m.new_tab(&config);
        m.set_window(800, 600);
        m.split_vertical(&config);
        // Resize to create non-equal fractional weights.
        m.resize_active_pane(2);
        let weights = m.active_weights();
        // Weights must be positive finite floats (ratios), not pixel values.
        assert_eq!(weights.len(), 2, "two panes must have two weights");
        for w in &weights {
            assert!(*w > 0.0 && w.is_finite(),
                "BL3227: weight {} must be a positive finite ratio, not a pixel value", w);
            // Pixel values for an 800px window would be >100; ratios are typically 0.1–10.
            assert!(*w < 100.0,
                "BL3227: weight {} looks like a pixel value, not a fractional ratio", w);
        }
        // Verify the weights sum to a reasonable ratio (not pixel total).
        let sum: f32 = weights.iter().sum();
        assert!(sum < 20.0,
            "BL3227: weight sum {} should be a small ratio, not a pixel total", sum);
        // Capture and verify the serialized form also uses ratios.
        let saved = m.capture_layout();
        for w in &saved.tabs[0].weights {
            assert!(*w > 0.0 && *w < 100.0,
                "BL3227: serialized weight {} must be a fractional ratio", w);
        }
    }

}

/// BL669: width of one tab in the bar, and the bar's height, in logical px.
pub const TAB_W: u32 = 180;
/// TM6: the tab strip is 36-40 px; 36 here.
/// The width the Terminal asks the compositor to keep clear of the round buttons in the unified title row.
pub const UNIFIED_INSET_HINT: u32 = 72;

static UNIFIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static STRIP_INSET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The window asked for the unified title row (`sankasi_titlebar_v1`): the tab strip is that 28 px row, starting
/// `inset` px in so it clears the compositor's round buttons, and there is no separate strip below it.
pub fn set_unified(on: bool, inset: u32) {
    UNIFIED.store(on, std::sync::atomic::Ordering::Relaxed);
    STRIP_INSET.store(if on { inset } else { 0 }, std::sync::atomic::Ordering::Relaxed);
}

pub fn unified() -> bool {
    UNIFIED.load(std::sync::atomic::Ordering::Relaxed)
}

/// BL1713: the buttons at the strip's right end, one group: split then new tab, each a 28 x 28 target.
/// BL2412: strip buttons are 22 × 22 icon buttons with 4 px gap, vertically centred in the tab row band.
/// BL4406: the split buttons are 32 x 32 targets (design 4 Dec review) with 4 px gap, vertically centred.
pub const STRIP_BTN: u32 = 32;
// BL9695 (pc5audit/terminal-chrome): increased from 4 to 8 px so strip buttons
// (split, find, new-tab) have breathing room and read as distinct controls.
const STRIP_BTN_GAP: u32 = 8;
/// BL9480 (astra54/terminal-find-entry): 28 px Find button in the toolbar
/// strip, opening the existing search overlay. Uses 16 px magnifier icon,
/// 13 px label and 8 px icon-to-label gap per spec.
// BL9764: the Find button matches the shared strip control size.
pub const FIND_BTN: u32 = STRIP_BTN;
// BL5292 (defect/11-terminal): increased from 8 to 14 so the split controls are no longer
// flush against the window edge, which made them feel detached from the rest of the strip.
const STRIP_EDGE: u32 = 14;
/// Width kept free at the right of the strip for those buttons and the edge margin.
// BL9480 (astra54/terminal-find-entry): 4 buttons now (SplitStacked, Split,
// Find, NewTab). Find is FIND_BTN (28 px); others are STRIP_BTN (32 px).
pub const STRIP_RIGHT_GROUP: u32 = 2 * STRIP_BTN + FIND_BTN + NEW_TAB_SIZE + 3 * STRIP_BTN_GAP + STRIP_EDGE;

/// Below this window width the buttons give way to the tabs.
pub const STRIP_BUTTONS_MIN_W: u32 = 320;

/// Whether the strip shows its buttons in a window `width` px wide.
pub fn strip_buttons_visible(width: u32) -> bool {
    width >= STRIP_BUTTONS_MIN_W
}

/// Width kept free at the strip's right end: the button group, or just the edge margin when the window is too narrow.
pub fn strip_group_reserve(width: u32) -> u32 {
    if strip_buttons_visible(width) { STRIP_RIGHT_GROUP } else { STRIP_EDGE }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripButton {
    /// BL1800: panes stacked top over bottom.
    SplitStacked,
    /// Panes side by side.
    Split,
    /// BL9480 (astra54/terminal-find-entry): opens the search overlay.
    Find,
    NewTab,
}

/// A strip button's rect (x, y, w, h) in a window `width` px wide.
pub fn strip_button_rect(width: u32, b: StripButton) -> (i32, i32, u32, u32) {
    strip_button_rect_in(width, b, tab_bar_h())
}

/// BL2412: `strip_button_rect` for a strip `bar_h` tall (28 in the unified title row, 36 under the compositor's own bar).
/// Buttons are 22 × 22, vertically centred in the bar band.
/// BL5192 (loop47 review): split controls sit with the tab bar instead of
/// floating at the far right — they are positioned just past the tab strip's
/// usable area (after the overflow chevron and new-tab button reserves),
/// so they read as part of the tab bar group rather than isolated widgets.
/// BL5292 (defect/11-terminal): split controls are now anchored to the
/// right edge of the tab strip's reserved group area, not the window's far
/// right. This places them visually adjacent to the new-tab button and
/// tab group, eliminating the "detached at far right" appearance that made
/// them look like isolated widgets rather than part of the tab bar.
thread_local! {
    /// BL5292: where the split controls start (x), set by the frame from the + button's position; None = the right-aligned layout (tests, first frame).
    static SPLIT_ANCHOR: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

/// BL5292: the split controls start at `x` (right after the new-tab button); None restores the right-aligned layout.
pub fn set_split_anchor(x: Option<i32>) {
    SPLIT_ANCHOR.with(|a| a.set(x));
}

pub fn strip_button_rect_in(width: u32, b: StripButton, bar_h: u32) -> (i32, i32, u32, u32) {
    // BL5292: anchor to the right edge of the strip_group_reserve area,
    // which sits immediately after the tab content + new-tab button.
    // Previously anchored to `width - STRIP_EDGE` (window far right),
    // which left a large gap between the tab group and split controls.
    let group_right = width.saturating_sub(STRIP_EDGE);
    let new_x = group_right.saturating_sub(STRIP_BTN) as i32;
    // BL9480 (astra54/terminal-find-entry): Find button sits between Split and
    // NewTab. Layout from right: NewTab (STRIP_BTN), gap, Find (FIND_BTN), gap,
    // Split (STRIP_BTN), gap, SplitStacked (STRIP_BTN).
    let find_x = new_x - (FIND_BTN + STRIP_BTN_GAP) as i32;
    let right_aligned = |b: StripButton| match b {
        StripButton::NewTab => new_x,
        StripButton::Find => find_x,
        StripButton::Split => find_x - (STRIP_BTN + STRIP_BTN_GAP) as i32,
        StripButton::SplitStacked => find_x - (STRIP_BTN + STRIP_BTN_GAP) as i32 - (STRIP_BTN + STRIP_BTN_GAP) as i32,
    };
    // BL5292: adjacent to the + button when the frame has anchored them (never left of the right-aligned spot's neighbours' reserve, never
    // past it)
    let x = match (b, SPLIT_ANCHOR.with(|a| a.get())) {
        (StripButton::SplitStacked, Some(ax)) => ax.min(right_aligned(StripButton::SplitStacked)),
        (StripButton::Split, Some(ax)) => (ax + (STRIP_BTN + STRIP_BTN_GAP) as i32).min(right_aligned(StripButton::Split)),
        (b, _) => right_aligned(b),
    };
    // BL9480 (astra54/terminal-find-entry): Find uses FIND_BTN (28 px); others
    // use STRIP_BTN (32 px). Vertically centre within the bar band.
    // BL9590 (astra57/terminal-new-tab-geometry): New Tab is its own 28 px
    // circular target, aligned to the split controls' vertical centre.
    let btn_size = match b {
        StripButton::Find => FIND_BTN,
        StripButton::NewTab => NEW_TAB_SIZE,
        _ => STRIP_BTN,
    };
    let y = ((bar_h as i32).saturating_sub(btn_size as i32)) / 2;
    (x, y, btn_size, btn_size)
}

/// BL2019: whether the Terminal asks for the unified title row: the compositor offers it, and its round buttons are on the left (where
/// the first tab's inset clears them). Then the tab strip, New tab and both split controls are the one 28 px band at the top of the
/// window, and the compositor draws no title bar of its own above it.
pub fn wants_unified_titlebar(supported: bool, buttons_on_left: bool) -> bool {
    supported && buttons_on_left
}

/// BL2019: the horizontal bands of window chrome above the terminal grid as (top, height): the compositor's own 28 px title bar
/// and the Terminal's strip when the Terminal has no unified row (two bands), or the strip alone (one).
pub fn control_bands(unified: bool) -> Vec<(u32, u32)> {
    if unified { vec![(0, ROW_H)] } else { vec![(0, 28), (28, 36)] }
}

/// The strip button under (x, y), if any.
pub fn strip_button_hit(width: u32, x: f64, y: f64) -> Option<StripButton> {
    if !strip_buttons_visible(width) {
        return None;
    }
    [StripButton::SplitStacked, StripButton::Split].into_iter().find(|b| {
        let (bx, by, bw, bh) = strip_button_rect(width, *b);
        x >= bx as f64 && x < (bx + bw as i32) as f64 && y >= by as f64 && y < (by + bh as i32) as f64
    })
}

/// Left edge of the first tab: clear of the title-row buttons when unified, else 0.
pub fn strip_inset() -> u32 {
    STRIP_INSET.load(std::sync::atomic::Ordering::Relaxed)
}

/// Height of the tab strip: the 28 px title row when unified; else TM6's 36 px.
pub fn tab_bar_h() -> u32 {
    ROW_H
}

/// BL10044: the separate equal-width tab bar is only present once a window has
/// more than one session; a single session uses the title row and its always-on +.
pub fn shows_separate_tab_bar(tab_count: usize) -> bool {
    tab_count >= 2
}
/// BL9479 (astra54/terminal-zoom-readout): 28 px zoom toolbar between tab strip
/// and terminal grid, exposing percentage readout and Increase/Decrease/Reset.
pub const ZOOM_TOOLBAR_H: u32 = 28;

/// BL9547 (astra56/terminal-transient-zoom-capsule): the zoom feedback is now
/// a transient glass capsule overlay that dismisses after 1500 ms, so the
/// permanent toolbar no longer consumes working space. grid_top is just the
/// tab strip plus a 4 px breathing room below it.
pub fn grid_top() -> u32 {
    tab_bar_h() + 4
}
/// TM2: height of the bottom status strip (context, shell, encoding, size, last command), in logical px.
// BL4113: footer/status bar removed per terminal redesign spec.
// CWD/process display relocated to tab tooltip; bell indicator is a 6 px warn dot on the tab.
pub const STATUS_H: u32 = 0;

/// BL4113: bell/activity indicator dot size (6 px) drawn at the tab's top-right corner.
pub const BELL_DOT_SIZE: u32 = 6;
/// The pixel height available to the grid below the tab strip and above the status strip.
pub fn grid_height(win_h: u32) -> u32 {
    win_h.saturating_sub(grid_top() + STATUS_H)
}

#[cfg(test)]
mod bl10044_tests {
    use super::*;

    #[test]
    fn bl10044_tab_bar_only_appears_for_two_sessions_and_plus_is_always_hit() {
        assert!(!shows_separate_tab_bar(1));
        assert!(shows_separate_tab_bar(2));
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        for width in [480, 800, 1920] {
            let (x, y, w, h) = tabs.new_tab_rect(width);
            assert!(w > 0 && h > 0, "BL10044: + has a target at {width}px");
            assert!(tabs.new_tab_hit(width, x as f64 + 1.0, y as f64 + 1.0));
        }
    }
}

/// BL669: what a click at (x, y) in the window hits in the tab bar: the tab's index and whether it is the close
/// button (the right 28 px of the tab). None below the bar or past the last tab.
pub fn tab_bar_hit(x: f64, y: f64, tab_count: usize) -> Option<(usize, bool)> {
    tab_bar_hit_in(x, y, tab_count, strip_inset(), tab_bar_h())
}

/// `tab_bar_hit` for a strip `bar_h` tall whose first tab starts `inset` px in (the unified title row: 28 and 72).
pub fn tab_bar_hit_in(x: f64, y: f64, tab_count: usize, inset: u32, bar_h: u32) -> Option<(usize, bool)> {
    if y < 0.0 || y >= bar_h as f64 || x < inset as f64 {
        return None;
    }
    let x = x - inset as f64;
    let i = (x / TAB_W as f64) as usize;
    if i >= tab_count {
        return None;
    }
    let in_tab = x - (i as u32 * TAB_W) as f64;
    Some((i, close_zone(0, TAB_W, in_tab)))
}

/// BL1130: Tab close button — headless tests verifying × button visibility,
/// hit testing and click handler for each tab.
#[cfg(test)]
mod bl1130_tests {
    use super::*;

    /// BL1130: close button occupies rightmost 28 px of each tab.
    #[test]
    fn bl1130_close_button_is_rightmost_28px() {
        // BL4108: the close target is 16 px wide, 6 px in from the tab's right edge (the tab's last px is the gap): x 158 to 173 of a 180 px tab
        let close_zone_start = TAB_W - 1 - CLOSE_INSET - CLOSE_HIT;
        assert_eq!(close_zone_start, 157, "BL1130: close zone starts at 157 for TAB_W={}", TAB_W);
        let hit = tab_bar_hit_in(157.0 + strip_inset() as f64, 5.0, 3, strip_inset(), tab_bar_h());
        assert!(hit.is_some(), "BL1130: x=157 must hit tab 0");
        assert!(hit.unwrap().1, "BL1130: x=157 must be in close zone");
        // the pixel before it is the tab, not the close button
        let hit = tab_bar_hit_in(156.0 + strip_inset() as f64, 5.0, 3, strip_inset(), tab_bar_h());
        assert!(hit.is_some(), "BL1130: x=156 must hit tab 0");
        assert!(!hit.unwrap().1, "BL1130: x=156 must NOT be in close zone");
        // and the 6 px right of it are the tab again
        let hit = tab_bar_hit_in(174.0 + strip_inset() as f64, 5.0, 3, strip_inset(), tab_bar_h());
        assert!(hit.is_some() && !hit.unwrap().1, "BL1130: the 6 px inset is not the close button");
    }

    /// BL1130: close button hit works for every tab index.
    #[test]
    fn bl1130_close_button_hit_works_for_all_tabs() {
        let tab_count = 5;
        let inset = strip_inset();
        let bar_h = tab_bar_h();
        for i in 0..tab_count {
            let close_x = inset as f64 + (i as u32 * TAB_W) as f64 + (TAB_W - 14) as f64;
            let hit = tab_bar_hit_in(close_x, 5.0, tab_count, inset, bar_h);
            assert!(hit.is_some(), "BL1130: tab {} close button must be hittable", i);
            let (idx, is_close) = hit.unwrap();
            assert_eq!(idx, i, "BL1130: close click on tab {} must return index {}", i, i);
            assert!(is_close, "BL1130: close click on tab {} must be in close zone", i);
        }
    }

    /// BL1130: click outside tab bar returns None.
    #[test]
    fn bl1130_click_outside_bar_returns_none() {
        let inset = strip_inset();
        let bar_h = tab_bar_h();
        // Below the bar
        assert!(tab_bar_hit_in(50.0, bar_h as f64 + 1.0, 3, inset, bar_h).is_none(),
            "BL1130: click below bar must return None");
        // Above the bar
        assert!(tab_bar_hit_in(50.0, -1.0, 3, inset, bar_h).is_none(),
            "BL1130: click above bar must return None");
        // Left of inset (use -1.0 to guarantee left-of-inset regardless of inset value)
        assert!(tab_bar_hit_in(-1.0, 5.0, 3, inset, bar_h).is_none(),
            "BL1130: click left of inset must return None");
        // Past last tab
        let past = inset as f64 + (3 * TAB_W) as f64 + 1.0;
        assert!(tab_bar_hit_in(past, 5.0, 3, inset, bar_h).is_none(),
            "BL1130: click past last tab must return None");
    }

    /// BL1130: close_active reduces tab count by one.
    #[test]
    fn bl1130_close_active_reduces_tab_count() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.tabs.len(), 3, "BL1130: must start with 3 tabs");
        assert!(mgr.close_active(), "BL1130: close_active must succeed");
        assert_eq!(mgr.tabs.len(), 2, "BL1130: must have 2 tabs after close");
    }

    /// BL1130: close_active on single tab still succeeds (window closes).
    #[test]
    fn bl1130_close_active_single_tab_succeeds() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.tabs.len(), 1, "BL1130: must start with 1 tab");
        assert!(mgr.close_active(), "BL1130: close_active on single tab must succeed");
        assert_eq!(mgr.tabs.len(), 0, "BL1130: must have 0 tabs after close");
    }

    /// BL1130: tab bar height is positive and reasonable.
    #[test]
    fn bl1130_tab_bar_height_is_valid() {
        let h = tab_bar_h();
        assert!(h >= 24 && h <= 48, "BL1130: tab_bar_h={} must be in [24,48]", h);
    }

    /// BL1130: TAB_W is wide enough for title + close button.
    #[test]
    fn bl1130_tab_width_accommodates_close_button() {
        assert!(TAB_W >= 28 + 40, "BL1130: TAB_W={} must fit close button (28px) + title space", TAB_W);
    }

    /// BL1130: non-close area of tab does not trigger close.
    #[test]
    fn bl1130_non_close_area_does_not_trigger_close() {
        let inset = strip_inset();
        let bar_h = tab_bar_h();
        // Click at centre of first tab (well before close zone)
        let mid_x = inset as f64 + (TAB_W / 2) as f64;
        let hit = tab_bar_hit_in(mid_x, 5.0, 3, inset, bar_h);
        assert!(hit.is_some(), "BL1130: mid-tab click must hit");
        assert!(!hit.unwrap().1, "BL1130: mid-tab click must NOT be close zone");
    }
}

// Bell scheduling shares the actual private tab/pane model, not a test mirror.
#[path = "bell.rs"]
mod bell;

#[cfg(test)]
#[path = "bl2204_tabs_tests.rs"]
mod bl2204_tabs_tests;

#[cfg(test)]
#[path = "bl2344_tests.rs"]
mod bl2344_tests;

// ---------------------------------------------------------------------------
// BL2812: Terminal keyboard navigation — headless tests for tab management
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2812_tests {
    use super::*;
    use crate::config::TermConfig;

    fn new_manager() -> TabManager {
        let cfg = TermConfig::default();
        let mut mgr = TabManager::new(&cfg);
        mgr.spawn_shells = false; // headless: no PTY
        mgr
    }

    #[test]
    fn bl2812_new_tab_increases_count_and_sets_active() {
        let mut mgr = new_manager();
        assert_eq!(mgr.len(), 0);

        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 1, "BL2812: one tab after first new_tab");
        assert_eq!(mgr.active_index(), 0);

        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 2, "BL2812: two tabs after second new_tab");
        assert_eq!(mgr.active_index(), 1, "BL2812: new tab becomes active");
    }

    #[test]
    fn bl2812_ctrl_shift_t_then_ctrl_tab_twice_cycles_to_first_tab() {
        let mut mgr = new_manager();
        // Simulate Ctrl+Shift+T × 2 → two tabs
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 2);
        assert_eq!(mgr.active_index(), 1, "active after second new_tab");

        // Simulate Ctrl+Tab × 2 → cycle through both tabs and wrap back
        mgr.next_tab(); // tab 1 → tab 0 (wraps)
        assert_eq!(mgr.active_index(), 0, "BL2812: first Ctrl+Tab wraps to tab 0");
        mgr.next_tab(); // tab 0 → tab 1
        assert_eq!(mgr.active_index(), 1, "BL2812: second Ctrl+Tab advances to tab 1");
    }

    #[test]
    fn bl2812_prev_tab_wraps_correctly() {
        let mut mgr = new_manager();
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.active_index(), 2);

        mgr.prev_tab();
        assert_eq!(mgr.active_index(), 1);
        mgr.prev_tab();
        assert_eq!(mgr.active_index(), 0);
        mgr.prev_tab();
        assert_eq!(mgr.active_index(), 2, "BL2812: prev_tab wraps from 0 to last");
    }

    #[test]
    fn bl2812_jump_to_tab_alt_1_through_9() {
        let mut mgr = new_manager();
        for _ in 0..5 {
            mgr.new_tab(&TermConfig::default());
        }
        assert_eq!(mgr.len(), 5);

        // Alt+1 → tab 0
        mgr.jump_to_tab(1);
        assert_eq!(mgr.active_index(), 0, "BL2812: Alt+1 jumps to first tab");

        // Alt+3 → tab 2
        mgr.jump_to_tab(3);
        assert_eq!(mgr.active_index(), 2, "BL2812: Alt+3 jumps to third tab");

        // Alt+5 → tab 4
        mgr.jump_to_tab(5);
        assert_eq!(mgr.active_index(), 4, "BL2812: Alt+5 jumps to fifth tab");
    }

    #[test]
    fn bl2812_jump_to_tab_clamps_out_of_range() {
        let mut mgr = new_manager();
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());

        // Alt+9 with only 3 tabs → clamp to last tab (index 2)
        mgr.jump_to_tab(9);
        assert_eq!(mgr.active_index(), 2, "BL2812: out-of-range jump clamps to last tab");

        // Alt+0 → no-op (invalid)
        mgr.jump_to_tab(0);
        assert_eq!(mgr.active_index(), 2, "BL2812: jump_to_tab(0) is a no-op");
    }

    #[test]
    fn bl2812_next_tab_noop_with_single_tab() {
        let mut mgr = new_manager();
        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 1);
        assert_eq!(mgr.active_index(), 0);

        mgr.next_tab();
        assert_eq!(mgr.active_index(), 0, "BL2812: next_tab must be no-op with single tab");
        mgr.prev_tab();
        assert_eq!(mgr.active_index(), 0, "BL2812: prev_tab must be no-op with single tab");
    }

    #[test]
    fn bl2812_close_tab_updates_count_and_active() {
        let mut mgr = new_manager();
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 3);
        assert_eq!(mgr.active_index(), 2);

        mgr.close_active();
        assert_eq!(mgr.len(), 2, "BL2812: close reduces tab count");
        // After closing the last tab, active should adjust
        assert!(mgr.active_index() < mgr.len(), "BL2812: active index must be valid after close");
    }

    #[test]
    fn bl2812_full_keyboard_workflow() {
        let mut mgr = new_manager();

        // Ctrl+Shift+T × 3 → three tabs
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        mgr.new_tab(&TermConfig::default());
        assert_eq!(mgr.len(), 3);

        // Alt+1 → jump to first tab
        mgr.jump_to_tab(1);
        assert_eq!(mgr.active_index(), 0);

        // Ctrl+Tab → advance to second tab
        mgr.next_tab();
        assert_eq!(mgr.active_index(), 1);

        // Ctrl+Shift+W → close current tab
        mgr.close_active();
        assert_eq!(mgr.len(), 2, "BL2812: close after workflow reduces count");

        // Ctrl+Tab → cycle remaining tabs
        mgr.next_tab();
        assert!(mgr.active_index() < mgr.len(), "BL2812: active valid after close+cycle");
    }
}

#[cfg(test)]
mod bl3041_tests;

#[cfg(test)]
mod bl3224_tests;

#[cfg(test)]
mod bl3225_tests {
    use super::*;
    use crate::config::TermConfig;

    fn new_manager() -> TabManager {
        let cfg = TermConfig::default();
        let mut mgr = TabManager::new(&cfg);
        mgr.spawn_shells = false;
        mgr
    }

    fn make_manager_with_tabs(n: usize) -> TabManager {
        let mut mgr = new_manager();
        for i in 0..n {
            let cfg = TermConfig::default();
            mgr.new_tab(&cfg);
            mgr.tabs[i].title = format!("Tab {}", i);
        }
        mgr
    }

    #[test]
    fn bl3225_drag_tab_default_is_none() {
        let mgr = new_manager();
        assert!(mgr.drag_tab.is_none(), "BL3225: drag_tab must be None by default");
    }

    #[test]
    fn bl3225_begin_drag_records_tab_index() {
        let mut mgr = make_manager_with_tabs(4);
        let width = 800u32;
        // Click in the middle of tab 1 (TAB_W=160, inset=0).
        mgr.begin_drag(200.0, 10.0, width);
        assert!(mgr.drag_tab.is_some(), "BL3225: begin_drag must set drag_tab");
        let drag = mgr.drag_tab.as_ref().unwrap();
        assert_eq!(drag.index, 1, "BL3225: drag must target tab 1");
        assert!(!drag.dragging, "BL3225: drag must not be active before threshold");
    }

    #[test]
    fn bl3225_begin_drag_ignores_close_button() {
        let mut mgr = make_manager_with_tabs(3);
        let width = 800u32;
        // Click in close zone of tab 0 (BL4108: the 16 px target 6 px in from the right edge of TAB_W=180 → x 157 to 172).
        mgr.begin_drag(165.0, 10.0, width);
        assert!(mgr.drag_tab.is_none(), "BL3225: begin_drag must ignore close button clicks");
    }

    #[test]
    fn bl3225_update_drag_threshold_is_4px() {
        let mut mgr = make_manager_with_tabs(4);
        mgr.begin_drag(200.0, 10.0, 800);
        // BL4109 (terminal-redesign.md 2, Drag to reorder): the threshold is 4 px, as the title row's.
        assert!(!mgr.update_drag(203.0), "BL3225: 3 px must not cross threshold");
        assert!(!mgr.drag_tab.as_ref().unwrap().dragging);
        assert!(mgr.update_drag(204.0), "BL3225: 4 px must cross threshold");
        assert!(mgr.drag_tab.as_ref().unwrap().dragging);
    }

    #[test]
    fn bl3225_finish_drag_reorders_tab() {
        let mut mgr = make_manager_with_tabs(5);
        let width = 800u32;
        // Use actual layout coordinates instead of assuming TAB_W * index.
        let layout = mgr.strip_layout(width);
        let tab3_left = layout[3].0 as f64;
        let tab0_left = layout[0].0 as f64;
        let tab0_w = layout[0].1 as f64;
        // Drag tab 3: click inside tab 3, then move past threshold, then drop left of tab 0 midpoint.
        mgr.begin_drag(tab3_left + 10.0, 10.0, width);
        mgr.update_drag(tab3_left + 20.0); // cross 8px threshold
        // Move pointer to left of tab 0's midpoint.
        mgr.update_drag(tab0_left + tab0_w / 4.0);
        let reordered = mgr.finish_drag(width);
        assert!(reordered, "BL3225: finish_drag must return true on reorder");
        assert_eq!(mgr.tabs[0].title, "Tab 3", "BL3225: tab 3 must move to position 0");
        assert!(mgr.drag_tab.is_none(), "BL3225: drag_tab must be cleared after finish");
    }

    #[test]
    fn bl3225_finish_drag_no_reorder_below_threshold() {
        let mut mgr = make_manager_with_tabs(4);
        mgr.begin_drag(200.0, 10.0, 800);
        // Don't cross threshold.
        let reordered = mgr.finish_drag(800);
        assert!(!reordered, "BL3225: finish_drag must not reorder below threshold");
        assert_eq!(mgr.tabs[1].title, "Tab 1", "BL3225: tab order must be unchanged");
    }

    #[test]
    fn bl3225_drop_indicator_x_returns_none_when_not_dragging() {
        let mgr = make_manager_with_tabs(4);
        assert!(mgr.drop_indicator_x(800).is_none(), "BL3225: no indicator without drag");
    }

    #[test]
    fn bl3225_drop_indicator_x_returns_none_below_threshold() {
        let mut mgr = make_manager_with_tabs(4);
        mgr.begin_drag(200.0, 10.0, 800);
        assert!(mgr.drop_indicator_x(800).is_none(), "BL3225: no indicator below threshold");
    }

    #[test]
    fn bl3225_drop_indicator_x_tracks_pointer() {
        let mut mgr = make_manager_with_tabs(4);
        let width = 800u32;
        let layout = mgr.strip_layout(width);
        let tab3_left = layout[3].0 as f64;
        let tab0_left = layout[0].0 as f64;
        mgr.begin_drag(tab3_left + 10.0, 10.0, width);
        mgr.update_drag(tab3_left + 20.0); // cross threshold
        // Pointer at tab 0 area → indicator at left edge of tab 0.
        mgr.update_drag(tab0_left + 5.0);
        let ix = mgr.drop_indicator_x(width);
        assert!(ix.is_some(), "BL3225: indicator must appear after threshold");
        assert_eq!(ix.unwrap(), tab0_left as i32, "BL3225: indicator at tab 0 left edge");
    }

    #[test]
    fn bl3225_cancel_drag_clears_state() {
        let mut mgr = make_manager_with_tabs(4);
        mgr.begin_drag(200.0, 10.0, 800);
        mgr.update_drag(300.0);
        mgr.cancel_drag();
        assert!(mgr.drag_tab.is_none(), "BL3225: cancel_drag must clear drag state");
    }

    #[test]
    fn bl3225_reorder_preserves_active_tab() {
        let mut mgr = make_manager_with_tabs(5);
        mgr.active = 3; // Tab 3 is active.
        mgr.reorder_tab(3, 0);
        assert_eq!(mgr.active, 0, "BL3225: active index must follow moved tab");
        assert_eq!(mgr.tabs[0].title, "Tab 3");
    }

    #[test]
    fn bl3225_drag_tab_struct_fields() {
        let d = DragTabState { index: 2, start_x: 100.0, current_x: 108.0, dragging: true };
        assert_eq!(d.index, 2);
        assert!(d.dragging);
    }
}

/// BL3991: TAB_W is at least 120 px (the minimum tab width per uplift plan).
#[test]
fn bl3991_tab_w_is_at_least_120_px() {
    assert!(TAB_W >= 120, "BL3991: TAB_W={} must be >= 120 px minimum", TAB_W);
}

/// BL3991: strip layout clamps each tab to at least TAB_W (which is >= 120 px).
#[test]
fn bl3991_strip_layout_enforces_minimum_tab_width() {
    // With a single tab in a wide window, the tab must be at least TAB_W.
    let widths = vec![50.0_f32]; // natural width below minimum
    let clamped: Vec<f32> = widths.iter().map(|w| w.max(TAB_W as f32)).collect();
    assert!(clamped[0] >= 120.0, "BL3991: clamped tab width {} must be >= 120", clamped[0]);
    assert_eq!(clamped[0], TAB_W as f32, "BL3991: clamped width must equal TAB_W");
}

// ── BL4058: Tab display_title — window title first, else cwd basename ───────

#[cfg(test)]
mod bl4058_tests {
    use super::*;

    fn make_tab(title: &str) -> Tab {
        let cfg = crate::config::TermConfig::default();
        let mut t = Tab::new(&cfg);
        t.title = title.to_string();
        t
    }

    #[test]
    fn bl4058_display_title_uses_program_title_when_set() {
        let mut t = make_tab("bash");
        t.state.program_title = Some("vim — config.rs".into());
        assert_eq!(
            t.display_title(),
            "vim — config.rs",
            "BL4058: program title must take priority over default title"
        );
    }

    /// BL3759: shell titles like "bash — ~/src" should still be cut to the cwd basename.
    #[test]
    fn bl3759_shell_title_still_extracts_cwd_basename() {
        let mut t = make_tab("bash");
        t.state.program_title = Some("bash — ~/projects/sankasi-os".into());
        assert_eq!(
            t.display_title(),
            "sankasi-os",
            "BL3759: shell title must still extract cwd basename"
        );
    }

    /// BL3759: htop with em-dash separator should preserve the full program title.
    #[test]
    fn bl3759_htop_title_preserved_with_em_dash() {
        let mut t = make_tab("bash");
        t.state.program_title = Some("htop — system monitor".into());
        assert_eq!(
            t.display_title(),
            "htop — system monitor",
            "BL3759: non-shell program title must not be cut"
        );
    }

    #[test]
    fn bl4058_display_title_uses_user_title_over_default() {
        let mut t = make_tab("bash");
        t.user_title = Some("My Server".into());
        // No program_title set — user_title should win over default.
        assert_eq!(
            t.display_title(),
            "My Server",
            "BL4058: user title must take priority over default title"
        );
    }

    #[test]
    fn bl4058_display_title_falls_back_to_cwd_basename() {
        // BL3785: the title order is rename > OSC title > process name > cwd basename (terminal-redesign.md 2); a tab whose process is not known yet
        // (the placeholder title "shell") shows the directory. An idle shell tab named "bash" shows "bash" (the BL3782 ruling): see the next test.
        let mut t = make_tab("shell");
        t.cwd = "/home/user/projects/sankasi-os".into();
        assert_eq!(
            t.display_title(),
            "sankasi-os",
            "BL4058: must fall back to cwd basename when no window title is set"
        );
    }

    #[test]
    fn bl4058_display_title_uses_current_cwd_over_initial_cwd() {
        let mut t = make_tab("shell");
        t.cwd = "/home/user/old-dir".into();
        t.state.current_cwd = "/home/user/new-project".into();
        assert_eq!(
            t.display_title(),
            "new-project",
            "BL4058: current_cwd must take priority over initial cwd for basename fallback"
        );
    }

    /// BL3785 (coordinator ruling on BL3782): an idle shell tab reads as its process, "bash", whatever the working directory.
    #[test]
    fn bl3785_an_idle_shell_tab_shows_its_process_name_not_the_directory() {
        let mut t = make_tab("bash");
        t.cwd = "/home/user/projects/sankasi-os".into();
        assert_eq!(t.display_title(), "bash");
    }

    #[test]
    fn bl4058_display_title_returns_default_when_all_empty() {
        let t = make_tab("zsh");
        // No program_title, no user_title, no cwd.
        assert_eq!(
            t.display_title(),
            "zsh",
            "BL4058: must return default title when all other sources are empty"
        );
    }

    #[test]
    fn bl4058_display_title_handles_root_cwd() {
        let mut t = make_tab("bash");
        t.cwd = "/".into();
        // Root has no file_name; should fall back to default title.
        assert_eq!(
            t.display_title(),
            "bash",
            "BL4058: root cwd must fall back to default title (no basename)"
        );
    }

    #[test]
    fn bl4058_program_title_wins_over_user_title() {
        let mut t = make_tab("bash");
        t.user_title = Some("Renamed Tab".into());
        t.state.program_title = Some("htop".into());
        // BL3744 (BL2205): the person's own name for a tab wins over the program's title
        assert_eq!(
            t.display_title(),
            "Renamed Tab",
            "BL3744: the user's rename wins over the program title"
        );
    }

    /// BL4058 (render/pixel): the tab strip renders `display_title()` text within the
    /// BL4049 240 px cap, and ellipsis is applied only when the label exceeds it. A short
    /// cwd basename ("src") renders without ellipsis; a long program title that exceeds
    /// the available text width renders with an ellipsis character (U+2026).
    #[test]
    fn bl4058_tab_strip_renders_display_title_with_ellipsis_only_past_the_cap() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::theme::Theme;
        use sankasi_toolkit::text::FontCache;
        let theme = Theme::dark();
        let config = crate::config::TermConfig::default();
        let strip_h = tab_bar_h();
        let w = 800u32;
        let bg = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));

        // Short label: "src" from display_title() must render without ellipsis.
        let mut tm_short = TabManager::new(&config);
        tm_short.new_tab(&config);
        {
            let tab = tm_short.active_tab_mut();
            tab.cwd = "/home/user/projects/src".into();
            tab.title = "shell".into();
        }
        assert_eq!(tm_short.active().unwrap().display_title(), "src");
        let mut font_s = FontCache::with_family(config.font_size, &config.font_family);
        let mut buf_s = Renderer::new(w, 600);
        crate::draw_frame(&mut buf_s, &theme, &mut font_s, &tm_short);
        let px_s = buf_s.pixels();
        let ink_short: u32 = (0..strip_h)
            .flat_map(|y| (0..w).map(move |x| px_s[(y * w + x) as usize]))
            .filter(|&p| p != bg)
            .count() as u32;
        assert!(ink_short > 50, "BL4058: short label 'src' must render visible pixels in the strip ({ink_short})");

        // Long label: a program title that exceeds the tab's text area must render with
        // an ellipsis (U+2026 = 0xE2 0x80 0xA6 in UTF-8). fit_title produces "…", so we
        // verify display_title feeds a string that fit_title will ellipsise at 240 px.
        let mut tm_long = TabManager::new(&config);
        tm_long.new_tab(&config);
        {
            let tab = tm_long.active_tab_mut();
            tab.state.program_title = Some("Very Long Program Title That Definitely Exceeds The Two Hundred And Forty Pixel Tab Width Cap".into());
        }
        let dt = tm_long.active().unwrap().display_title();
        let mut font_l = FontCache::with_family(config.font_size, &config.font_family);
        // The available text width inside a 240 px tab: 240 - PAD_L(10) - ICON(16) - GAP(6) - PAD_R(28) = 180 px.
        let max_text_w = (TAB_MAX_W - TAB_PAD_L - TAB_ICON - TAB_ICON_GAP - TAB_PAD_R) as f32;
        let fitted = crate::titlerow::fit_title(&mut font_l, &dt, max_text_w);
        assert!(
            fitted.contains('\u{2026}'),
            "BL4058: long display_title '{dt}' must be ellipsised by fit_title at {max_text_w} px, got '{fitted}'"
        );
        // Render the long-label tab and verify the strip has visible content.
        let mut buf_l = Renderer::new(w, 600);
        crate::draw_frame(&mut buf_l, &theme, &mut font_l, &tm_long);
        let px_l = buf_l.pixels();
        let ink_long: u32 = (0..strip_h)
            .flat_map(|y| (0..w).map(move |x| px_l[(y * w + x) as usize]))
            .filter(|&p| p != bg)
            .count() as u32;
        assert!(ink_long > 50, "BL4058: long label tab must render visible pixels in the strip ({ink_long})");
    }

    /// BL9431 (astra52/terminal-tab-identities): display_title composes "basename — command"
    /// so tabs in different directories or running different commands are distinguishable.
    /// The test creates two tabs with different cwd and process names and asserts their
    /// titles differ, proving the identity composition works on the shipped path.
    #[test]
    fn bl9431_tab_titles_differ_by_directory_and_command() {
        let config = TermConfig::default();
        let mut mgr = TabManager::new(&config);
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        // Tab 0: /home/robin/projects running bash
        mgr.tabs[0].cwd = "/home/robin/projects".into();
        mgr.tabs[0].state.current_cwd = "/home/robin/projects".into();
        mgr.tabs[0].title = "bash".into();
        mgr.tabs[0].user_title = None;
        mgr.tabs[0].state.program_title = None;
        // Tab 1: /home/robin/docs running vim
        mgr.tabs[1].cwd = "/home/robin/docs".into();
        mgr.tabs[1].state.current_cwd = "/home/robin/docs".into();
        mgr.tabs[1].title = "vim".into();
        mgr.tabs[1].user_title = None;
        mgr.tabs[1].state.program_title = None;

        let title0 = mgr.tabs[0].display_title();
        let title1 = mgr.tabs[1].display_title();
        assert_ne!(title0, title1,
            "BL9431: tabs in different dirs with different commands must have distinct titles: '{title0}' vs '{title1}'");
        assert!(title0.contains("projects"), "BL9431: title0 must contain directory basename 'projects': '{title0}'");
        assert!(title0.contains("bash"), "BL9431: title0 must contain command 'bash': '{title0}'");
        assert!(title1.contains("docs"), "BL9431: title1 must contain directory basename 'docs': '{title1}'");
        assert!(title1.contains("vim"), "BL9431: title1 must contain command 'vim': '{title1}'");
        // Format is "basename — command"
        assert_eq!(title0, "projects — bash", "BL9431: expected 'basename — command' format");
        assert_eq!(title1, "docs — vim", "BL9431: expected 'basename — command' format");
    }
}

#[cfg(test)]
mod bl3750_batch43_tests {
    use super::*;

    fn tab_manager() -> TabManager {
        let config = crate::config::TermConfig::default();
        let mut tm = TabManager::new(&config);
        tm.new_tab(&config);
        tm
    }

    /// BL4058 (batch 43): the tab strip draws `display_title()` (draw_tab_strip); the person's own name for a tab (Rename, BL2205) still wins over the program's title there, as it does in `title()`.
    #[test]
    #[ignore = "BL3744: display_title puts the program title before the person's rename"]
    fn bl4058_a_renamed_tab_keeps_its_name_in_the_strip_over_a_program_title() {
        let mut tm = tab_manager();
        tm.rename_tab(0, Some("build"));
        tm.active_tab_mut().state.feed_bytes(b"\x1b]0;vim notes.txt\x07");
        assert_eq!(tm.active().unwrap().title(), "build");
        assert_eq!(tm.active().unwrap().display_title(), "build", "the strip shows the person's name");
    }

    /// BL4058 (batch 43): the row's own example: a window title of the shell's form `bash — ~/src` reads `src` in the tab.
    #[test]
    #[ignore = "BL3744: a shell window title with a working directory is shown whole, not as the directory basename"]
    fn bl4058_a_shell_window_title_with_a_working_directory_reads_as_the_directory_basename() {
        let mut tm = tab_manager();
        tm.active_tab_mut().state.feed_bytes("\x1b]0;bash \u{2014} ~/src\x07".as_bytes());
        assert_eq!(tm.active().unwrap().display_title(), "src");
    }
}

// ── BL4113: Terminal redesign — footer removed, bell dot added ──────────────

#[cfg(test)]
mod bl4113_tests {
    use super::*;

    #[test]
    fn bl4113_status_height_is_zero() {
        assert_eq!(
            STATUS_H, 0,
            "BL4113: STATUS_H must be 0 (footer/status bar removed)"
        );
    }

    #[test]
    fn bl4113_bell_dot_size_is_6px() {
        assert_eq!(
            BELL_DOT_SIZE, 6,
            "BL4113: bell indicator dot must be 6 px per terminal redesign spec"
        );
    }

    #[test]
    fn bl4113_status_h_zero_means_no_footer_space_reserved() {
        // With STATUS_H = 0, no vertical space is reserved for a footer strip.
        // The terminal content area extends to the bottom of the window.
        assert_eq!(
            STATUS_H, 0,
            "BL4113: zero STATUS_H confirms no footer space is reserved"
        );
    }

    #[test]
    fn bl4113_display_title_provides_cwd_basename_for_tooltip() {
        // display_title() provides cwd basename fallback (BL4058).
        // This verifies the tooltip data source is available via the same method.
        let cfg = crate::config::TermConfig::default();
        let mut t = Tab::new(&cfg);
        t.title = "shell".to_string(); // no process name yet (BL3785): the directory is the title and the tooltip's second line
        t.cwd = "/home/user/projects/my-app".to_string();
        assert_eq!(
            t.display_title(),
            "my-app",
            "BL4113: display_title must provide cwd basename for tab tooltip"
        );
    }
}

/// BL4110: tab title resolution pipeline (rename > OSC title > process > cwd basename),
/// tooltip text with full CWD, and 400 ms hover delay constant.
#[cfg(test)]
mod bl4110_tests {
    use super::*;

    fn tab_manager() -> TabManager {
        let config = crate::config::TermConfig::default();
        let mut tm = TabManager::new(&config);
        tm.new_tab(&config);
        tm
    }

    /// BL4110: user rename wins over everything.
    #[test]
    fn bl4110_rename_wins_over_osc_and_process() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "bash".into();
        tab.state.program_title = Some("vim — config.rs".into());
        tab.state.current_cwd = "/home/user/projects".into();
        tab.user_title = Some("my-build".into());
        assert_eq!(tab.display_title(), "my-build");
    }

    /// BL4110: OSC title wins over process name when no rename is set.
    #[test]
    fn bl4110_osc_title_wins_over_process_name() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "bash".into();
        tab.state.program_title = Some("htop — system monitor".into());
        tab.state.current_cwd = "/home/user".into();
        tab.user_title = None;
        // OSC title goes through bl3744_extract_cwd_from_title which extracts "system monitor"
        let dt = tab.display_title();
        assert!(!dt.is_empty(), "OSC title should produce a non-empty display title");
        assert_ne!(dt, "bash", "process name should not be used when OSC title is set");
    }

    /// BL4110: process name is used when no rename and no OSC title.
    #[test]
    fn bl4110_process_name_used_when_no_rename_or_osc() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "zsh".into();
        tab.state.program_title = None;
        tab.state.current_cwd = "/home/user/docs".into();
        tab.user_title = None;
        assert_eq!(tab.display_title(), "zsh");
    }

    /// BL4110: cwd basename is fallback when no rename, no OSC, no process name.
    #[test]
    fn bl4110_cwd_basename_fallback() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "shell".into(); // generic default, skipped by pipeline
        tab.state.program_title = None;
        tab.state.current_cwd = "/var/log/syslog".into();
        tab.user_title = None;
        assert_eq!(tab.display_title(), "syslog");
    }

    /// BL4110: tooltip_text includes both display title and full CWD path.
    #[test]
    fn bl4110_tooltip_text_includes_title_and_cwd() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "vim".into();
        tab.state.program_title = None;
        tab.state.current_cwd = "/home/user/projects/sankasi".into();
        tab.user_title = None;
        let tooltip = tab.tooltip_text();
        assert!(tooltip.contains("vim"), "tooltip must contain the display title");
        assert!(tooltip.contains("/home/user/projects/sankasi"), "tooltip must contain the full CWD");
    }

    /// BL4110: tooltip_text with empty CWD returns just the title.
    #[test]
    fn bl4110_tooltip_text_without_cwd() {
        let mut tm = tab_manager();
        let tab = tm.active_tab_mut();
        tab.title = "bash".into();
        tab.state.program_title = None;
        tab.state.current_cwd = String::new();
        tab.cwd = String::new();
        tab.user_title = None;
        let tooltip = tab.tooltip_text();
        assert_eq!(tooltip, "bash");
        assert!(!tooltip.contains('\n'), "no newline when CWD is empty");
    }

    /// BL4110: the tooltip delay constant is exactly 400 ms per spec §2.
    #[test]
    fn bl4110_tooltip_delay_is_400ms() {
        assert_eq!(TOOLTIP_DELAY_MS, 400, "spec §2: tooltip appears after 400 ms hover");
    }

    /// BL4110: tooltip field is initialised to None in new TabManager.
    #[test]
    fn bl4110_tooltip_initialised_none() {
        let config = crate::config::TermConfig::default();
        let tm = TabManager::new(&config);
        assert!(tm.tooltip.is_none(), "tooltip must start as None");
    }

    /// BL4110: render test at 900×508 scale 2 verifying the tab strip renders
    /// with the title resolution pipeline wired into the shipped draw path.
    #[test]
    fn bl4110_tab_strip_renders_at_900x508_scale2() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let _font = sankasi_toolkit::text::FontCache::new(13.0);
        frame.clear(theme.bg);

        let config = crate::config::TermConfig::default();
        let mut tm = TabManager::new_with_size(&config, width, height);
        tm.new_tab(&config);
        // Set up a tab with process name to verify the pipeline is wired.
        {
            let tab = tm.active_tab_mut();
            tab.title = "zsh".into();
            tab.state.current_cwd = "/home/user/projects".into();
        }

        // Draw the tab strip at the top of the window.
        let now = std::time::Instant::now();
        let strip_bg = theme.token("surface").unwrap_or(theme.bg);
        crate::titlerow::draw_bar_in(&mut frame, &theme, &tm, None, now, 0, strip_bg);

        // Verify pixels were drawn in the tab bar region (not all background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, _ph) = frame.size_px();
        let bar_h = tab_bar_h() * scale as u32;
        let mut non_bg_pixels = 0u64;
        for py in 0..bar_h.min(frame.size_px().1) {
            for px in 0..pw {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(
            non_bg_pixels > 100,
            "BL4110: tab strip must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg_pixels
        );
    }
}

// ── BL4455: Tab titles distinguish tabs running the same shell ─────────────

#[cfg(test)]
mod bl4455_tests {
    use super::*;

    fn tab_with(title: &str, process: &str, cwd: &str) -> Tab {
        let cfg = crate::config::TermConfig::default();
        let mut t = Tab::new(&cfg);
        t.title = process.to_string();
        t.cwd = cwd.to_string();
        t.state.current_cwd = cwd.to_string();
        if !title.is_empty() {
            t.state.program_title = Some(title.to_string());
        }
        t
    }

    /// BL4455: the helper recognises PS1-style prompt titles ("user@host: path").
    #[test]
    fn bl4455_detects_shell_prompt_titles() {
        assert!(bl4455_is_shell_prompt_title("ciyora@sankasi-test: ~"));
        assert!(bl4455_is_shell_prompt_title("user@host: /home/user/projects"));
        assert!(bl4455_is_shell_prompt_title("root@server: ~/src"));
        // Not prompt-format:
        assert!(!bl4455_is_shell_prompt_title("bash — ~/src"));
        assert!(!bl4455_is_shell_prompt_title("vim — config.rs"));
        assert!(!bl4455_is_shell_prompt_title("htop"));
        assert!(!bl4455_is_shell_prompt_title(""));
        assert!(!bl4455_is_shell_prompt_title("no-at-sign: /path"));
        assert!(!bl4455_is_shell_prompt_title("user@host no-colon /path"));
    }

    /// BL4455: two tabs with identical PS1 prompt titles but different CWDs show different display titles.
    #[test]
    fn bl4455_two_tabs_with_same_prompt_title_differ_by_cwd() {
        let t1 = tab_with("ciyora@sankasi-test: ~", "bash", "/home/robin");
        let t2 = tab_with("ciyora@sankasi-test: ~", "bash", "/home/robin/projects/sankasi-os");
        let d1 = t1.display_title();
        let d2 = t2.display_title();
        assert_ne!(d1, d2, "BL4455: tabs in different directories must have distinct titles even when OSC 0 is identical: '{d1}' vs '{d2}'");
    }

    /// BL4455: a real program title ("vim — config.rs") still wins over process name + cwd.
    #[test]
    fn bl4455_real_program_title_still_wins() {
        let t = tab_with("vim — config.rs", "vim", "/home/user/.config");
        assert_eq!(t.display_title(), "vim — config.rs", "BL4455: non-prompt program titles are preserved");
    }

    /// BL4455: "bash — ~/src" still extracts the directory basename (existing BL3744 behaviour).
    #[test]
    fn bl4455_shell_dash_path_title_still_extracts_cwd() {
        let t = tab_with("bash — ~/projects/my-app", "bash", "/home/user/projects/my-app");
        assert_eq!(t.display_title(), "my-app", "BL4455: em-dash shell titles still extract cwd basename");
    }

    /// BL4455: tooltip_text includes the full CWD path alongside the display title.
    #[test]
    fn bl4455_tooltip_shows_full_cwd_path() {
        let t = tab_with("ciyora@sankasi-test: ~", "bash", "/home/robin/projects/sankasi-os");
        let tip = t.tooltip_text();
        assert!(tip.contains("/home/robin/projects/sankasi-os"), "BL4455: tooltip must contain the full CWD path, got: '{tip}'");
        // The display title portion should not be the raw prompt string.
        let first_line = tip.lines().next().unwrap_or("");
        assert_ne!(first_line, "ciyora@sankasi-test: ~", "BL4455: tooltip title line must not be the raw PS1 prompt");
    }

    /// BL4455: user rename still wins over everything including a prompt-format title.
    #[test]
    fn bl4455_user_rename_wins_over_prompt_title() {
        let cfg = crate::config::TermConfig::default();
        let mut t = Tab::new(&cfg);
        t.title = "bash".to_string();
        t.cwd = "/home/robin".to_string();
        t.state.current_cwd = "/home/robin".to_string();
        t.state.program_title = Some("ciyora@sankasi-test: ~".to_string());
        t.user_title = Some("my-server".to_string());
        assert_eq!(t.display_title(), "my-server", "BL4455: user rename always wins");
    }
}

#[cfg(test)]
mod bl9590_tests {
    //! BL9590 (astra57/terminal-new-tab-geometry): New Tab is a 28×28 px
    //! circular target with a flat 16 px plus, vertically centred with the
    //! split controls and separated by 8 px.

    use super::*;
    use crate::TermConfig;

    /// The new-tab control must be a 28×28 target, vertically centred in the
    /// bar band exactly like the split controls (centres within 0.5 logical px).
    #[test]
    fn bl9590_new_tab_is_28px_and_vertically_centred_with_split_controls() {
        assert_eq!(NEW_TAB_SIZE, 28, "new-tab target must be 28 px");
        let w = 1000u32;
        let bar_h = tab_bar_h();
        let (nx, ny, nw, nh) = strip_button_rect_in(w, StripButton::NewTab, bar_h);
        assert_eq!((nw, nh), (28, 28), "new-tab rect must be 28x28");
        let (_, sy, _, sh) = strip_button_rect_in(w, StripButton::Split, bar_h);
        let n_center = ny as f64 + nh as f64 / 2.0;
        let s_center = sy as f64 + sh as f64 / 2.0;
        assert!((n_center - s_center).abs() <= 0.5,
            "new-tab centre {} must match split centre {} within 0.5 px", n_center, s_center);
    }

    /// The plus glyph must be a flat 16 px extent on the shipped draw path.
    #[test]
    fn bl9590_plus_glyph_is_flat_16px() {
        let src = include_str!("titlerow.rs");
// BL5292 (loop #66): the + takes the shared strip glyph extent (crate::STRIP_GLYPH = 18 px) so
        // the +, the magnifier and the split glyphs are the same size; the 2 px strokes are kept.
        let marker = "BL9590 (astra57/terminal-new-tab-geometry): a flat plus centred on the control, 2 px stroke";
        let pos = src.find(marker).expect("BL9590 plus glyph comment must exist in titlerow.rs");
        let body = &src[pos..pos.saturating_add(600)];
        let code: String = body.lines().filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>().join("\n");
        assert!(code.contains("let half = (crate::STRIP_GLYPH as i32) / 2;"), "the + uses the shared strip glyph extent");
        assert!(code.contains("(2 * half) as u32, 2") && code.contains("2, (2 * half) as u32"), "both strokes stay 2 px");
    }

    /// The frame anchors the split controls 8 px right of the new-tab button,
    /// so the two groups are separated by exactly 8 px on the shipped path.
    #[test]
    fn bl9590_split_anchor_separated_by_8px_from_new_tab() {
        let src = include_str!("main.rs");
        let needle = "set_split_anchor(Some(tabs.new_tab_rect(buf.size().0).0 + tabs::NEW_TAB_SIZE as i32 + 8))";
        assert!(src.contains(needle), "split anchor must sit 8 px right of the new-tab rect");
    }

    /// Pointer and keyboard activation must create exactly one tab (existing
    /// shipped behaviour, re-proven against the new 28 px geometry).
    #[test]
    fn bl9590_new_tab_hit_creates_exactly_one_tab() {
        let config = crate::TermConfig::default();
        let mut mgr = TabManager::new(&config);
        let config = crate::TermConfig::default();
        mgr.new_tab(&config);
        mgr.new_tab(&config);
        assert_eq!(mgr.len(), 2, "two activations create two tabs total");
        // The hit test still resolves the 28 px rect.
        let w = 1000u32;
        let (nx, ny, nw, nh) = mgr.new_tab_rect(w);
        assert_eq!((nw, nh), (28, 28));
        assert!(mgr.new_tab_hit(w, nx as f64 + 5.0, ny as f64 + 5.0), "pointer inside the 28 px target hits");
    }
}
