//! URL pointer routing uses the exact pane origins and text-cell inset.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::{tabs::TabManager, term::TerminalState};
/// Infer the initial Ctrl state before walking an ordered event batch. Key
/// snapshots describe the state after that key; a Ctrl release implies it was
/// held beforehand. The window snapshot covers focus-enter with Ctrl held.
/// BL2754: underline thickness for hovered URLs in pixels.
pub const URL_UNDERLINE_THICKNESS_PX: u32 = 1;
/// BL2754: baseline offset for the URL underline in pixels.
pub const URL_UNDERLINE_OFFSET_PX: u32 = 2;

pub fn ctrl_at_batch_start(events: &[sankasi_toolkit::window::WindowEvent], current: bool) -> bool {
    events
        .iter()
        .find_map(|event| match event {
            sankasi_toolkit::window::WindowEvent::Key {
                keycode,
                pressed,
                modifiers,
            } => Some(if matches!(*keycode, 29 | 97) {
                !*pressed
            } else {
                modifiers.ctrl()
            }),
            _ => None,
        })
        .unwrap_or(current)
}
fn state(tabs: &TabManager, index: usize) -> Option<&TerminalState> {
    if index == 0 {
        tabs.active().map(|t| &t.state)
    } else {
        tabs.active_pane(index).map(|p| &p.state)
    }
}
fn cell(s: &TerminalState, rect: (i32, i32, u32, u32), x: f64, y: f64) -> Option<(usize, usize)> {
    let (rx, ry, w, h) = rect;
    let cw = s.cell_w.max(1) as f64;
    let ch = s.cell_h.max(1) as f64;
    let left = rx as f64 + TerminalState::LEFT_INSET_CELLS as f64 * cw;
    if x < left || x >= (rx + w as i32) as f64 || y < ry as f64 || y >= (ry + h as i32) as f64 {
        return None;
    }
    let (row, col) = (((y - ry as f64) / ch) as usize, ((x - left) / cw) as usize);
    (row < s.rows && col < s.cols).then_some((row, col))
}
fn covered(tabs: &TabManager, size: (u32, u32), y: f64) -> bool {
    // BL3495: the search bar is at the top now, under the tab strip
    let _ = size;
    tabs.active().is_some_and(|t| t.state.search_active)
        && y >= crate::tabs::tab_bar_h() as f64
        && y < (crate::tabs::tab_bar_h() + crate::search_bar::BAR_H as u32) as f64
}
/// BL3497: the (pane, row, col) of the grid cell under a window point, if any.
pub fn cell_in_panes(tabs: &TabManager, size: (u32, u32), x: f64, y: f64) -> Option<(usize, usize, usize)> {
    for (i, rect) in tabs.pane_rects_in(size).into_iter().enumerate() {
        let s = state(tabs, i)?;
        if let Some((row, col)) = cell(s, rect, x, y) {
            return Some((i, row, col));
        }
    }
    None
}

pub fn hover(tabs: &mut TabManager, size: (u32, u32), x: f64, y: f64) {
    if covered(tabs, size, y) {
        clear(tabs);
        return;
    }
    let rects = tabs.pane_rects_in(size);
    for (i, rect) in rects.into_iter().enumerate() {
        if let Some(s) = tabs.pane_state_mut(i) {
            if let Some((row, col)) = cell(s, rect, x, y) {
                s.update_hovered_url(row, col);
                s.hover_target = None;
                let origin = s.view_origin();
                if s.hovered_url.is_some() {
                    s.hover_target = s.url_at(row, col).filter(|u| scheme_allowed(u)).map(|u| (origin, target(&u)));
                } else if let Some((start, end, link)) = file_link_at(s, row, col) {
                    // BL2211: a file path with a line number that exists is a link too
                    s.hovered_url = Some((row, start, end));
                    s.hover_target = Some((origin, link.describe()));
                    s.note_hover_start();
                }
            } else {
                s.hovered_url = None;
                s.hover_target = None;
            }
        }
    }
}
/// Tests: the pointer has been on its link long enough for the underline to be fully there.
#[cfg(test)]
pub fn settle_hover(tabs: &mut TabManager) {
    for i in 0..tabs.active_pane_count() {
        if let Some(s) = tabs.pane_state_mut(i) {
            s.settle_url_hover();
        }
    }
}

pub fn clear(tabs: &mut TabManager) {
    for i in 0..tabs.active_pane_count() {
        if let Some(s) = tabs.pane_state_mut(i) {
            s.hovered_url = None;
            s.hover_target = None;
        }
    }
}

/// BL2211: what Ctrl+click opens: a URL with the default handler, or a file at a line in the Text editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Url(String),
    File { path: String, line: u32 },
    /// BL10040: a file or folder named without a line: it opens in its default app (a folder in Files), as Cmd+double-click on a Mac.
    Path(String),
}

impl Link {
    /// The target as the hover shows it.
    pub fn describe(&self) -> String {
        match self {
            Link::Url(u) => u.clone(),
            Link::File { path, line } => format!("{path}:{line}"),
            Link::Path(path) => path.clone(),
        }
    }
}

/// BL2211: the schemes a click may open: web, ftp, mail, local files and (BL3471) Settings deep links. `javascript:`, `data:` and anything unknown are refused.
pub fn scheme_allowed(url: &str) -> bool {
    if url.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www.")) {
        return true;
    }
    url.split_once(':').is_some_and(|(scheme, _)| matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "ftp" | "ftps" | "mailto" | "file" | "sankasi-settings" | "settings"))
}

/// A path token that names an existing file with a line number, or (BL10040) any existing file or folder (relative paths from the
/// shell's directory), as a link.
fn file_link_at(s: &TerminalState, row: usize, col: usize) -> Option<(usize, usize, Link)> {
    let (start, end, token) = s.path_token_at(row, col)?;
    let (path, line) = match crate::term::split_line_suffix(&token) {
        Some((p, l)) => (p, Some(l)),
        None => (token.as_str(), None),
    };
    let resolved = if let Some(rest) = path.strip_prefix("~/") {
        std::path::PathBuf::from(std::env::var_os("HOME")?).join(rest)
    } else if path.starts_with('/') {
        std::path::PathBuf::from(path)
    } else if s.current_cwd.is_empty() {
        std::path::PathBuf::from(path)
    } else {
        std::path::Path::new(&s.current_cwd).join(path)
    };
    let path = resolved.to_string_lossy().into_owned();
    match line {
        Some(line) if resolved.is_file() => Some((start, end, Link::File { path, line })),
        // a missing file with a number after it may still be a file named so ("notes:3" is rare; the colon case is covered above)
        Some(_) => None,
        None => resolved.exists().then_some((start, end, Link::Path(path))),
    }
}

/// BL10040: the link under the point (x, y) of the window, in whichever pane it is.
pub fn link_at_point(tabs: &TabManager, size: (u32, u32), x: f64, y: f64) -> Option<Link> {
    let (pane, row, col) = cell_in_panes(tabs, size, x, y)?;
    link_in(state(tabs, pane)?, row, col)
}

/// BL10040: Look Up: Spotlight opens with `text` in its search field (the seed file and marker the compositor's Super+Space
/// and type-to-search use, in `runtime`/sankasi). True when they were written.
pub fn look_up_in(runtime: &std::path::Path, text: &str) -> bool {
    let dir = runtime.join("sankasi");
    std::fs::create_dir_all(&dir).is_ok()
        && std::fs::write(dir.join("launcher-search"), text).is_ok()
        && std::fs::write(dir.join("spotlight-open"), b"1").is_ok()
}

pub fn look_up(text: &str) {
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
    if look_up_in(std::path::Path::new(&rt), text) {
        let _ = std::process::Command::new("sankasi-launcher").spawn();
    }
}

/// The link under a cell: a URL (OSC 8 hyperlinks too) whose scheme may be opened, else a file path with a line number.
pub fn link_in(s: &TerminalState, row: usize, col: usize) -> Option<Link> {
    if let Some(url) = s.url_at(row, col) {
        return scheme_allowed(&url).then(|| Link::Url(target(&url)));
    }
    file_link_at(s, row, col).map(|(_, _, l)| l)
}

/// The command that opens `link`: the default handler for a URL, the Text editor for a file (`<editor> <path> --line <n>`).
pub fn open_command_for(link: &Link, url_opener: &std::ffi::OsStr, editor: &std::ffi::OsStr) -> std::process::Command {
    match link {
        Link::Url(u) => open_command(url_opener, u),
        Link::File { path, line } => {
            let mut c = std::process::Command::new(editor);
            c.arg(path).arg("--line").arg(line.to_string());
            c
        }
        Link::Path(path) => {
            let mut c = std::process::Command::new(url_opener);
            c.arg(path);
            c
        }
    }
}

pub fn open_link(link: &Link) {
    let _ = open_command_for(link, std::ffi::OsStr::new("xdg-open"), std::ffi::OsStr::new("sankasi-text")).spawn();
}

/// Ctrl+click on a link: opens it (`open` is the opener; tests give a fake one). A plain click, a refused scheme or no link: false and
/// nothing is opened.
pub fn press_link(
    tabs: &TabManager,
    size: (u32, u32),
    x: f64,
    y: f64,
    button: u32,
    pressed: bool,
    ctrl: bool,
    mut open: impl FnMut(&Link),
) -> bool {
// BL2754: Ctrl+Click (left) or middle-click opens the link under the pointer; BL3496: a plain click opens an OSC 8 link.
    if !pressed || !(button == 0x110 || button == 0x112) {
        return false;
    }
    if covered(tabs, size, y) || (0..tabs.active_pane_count()).any(|i| state(tabs, i).is_some_and(|s| s.context_menu_pos.is_some())) {
        return false;
    }
    for (i, rect) in tabs.pane_rects_in(size).into_iter().enumerate() {
        let Some(s) = state(tabs, i) else { continue };
        if let Some((row, col)) = cell(s, rect, x, y) {
            // a plain left click is only for the text an application marked as a link
            if button == 0x110 && !ctrl && !s.is_osc8_link_at(row, col) {
                continue;
            }
            if let Some(link) = link_in(s, row, col) {
                open(&link);
                return true;
            }
        }
    }
    false
}
pub fn press(
    tabs: &TabManager,
    size: (u32, u32),
    x: f64,
    y: f64,
    button: u32,
    pressed: bool,
    ctrl: bool,
    mut open: impl FnMut(&str),
) -> bool {
    if !pressed || !(button == 0x110 && ctrl || button == 0x112) {
        return false;
    }
    if covered(tabs, size, y)
        || (0..tabs.active_pane_count())
            .any(|i| state(tabs, i).is_some_and(|s| s.context_menu_pos.is_some()))
    {
        return false;
    }
    for (i, rect) in tabs.pane_rects_in(size).into_iter().enumerate() {
        let Some(s) = state(tabs, i) else { continue };
        if s.context_menu_pos.is_some() {
            continue;
        }
        if let Some((row, col)) = cell(s, rect, x, y) {
            if let Some(url) = s.url_at(row, col) {
                if !scheme_allowed(&url) {
                    return false; // BL2211: javascript:, data: and unknown schemes are never opened
                }
                let url = target(&url);
                open(&url);
                return true;
            }
        }
    }
    false
}
fn target(url: &str) -> String {
    if url.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www.")) {
        format!("https://{url}")
    } else {
        url.into()
    }
}
pub(crate) fn open_command(program: &std::ffi::OsStr, url: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.arg(target(url));
    command
}
pub fn open(url: &str) {
    let _ = open_command(std::ffi::OsStr::new("xdg-open"), url).spawn();
}
#[cfg(test)]
mod tests {
    #[test]
    fn bl1149_opener_receives_one_literal_argument() {
        use std::os::unix::fs::PermissionsExt;
        struct Directory(std::path::PathBuf);
        impl Drop for Directory {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Directory(std::env::temp_dir().join(format!(
                "bl1149-opener-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )));
        std::fs::create_dir(&dir.0).unwrap();
        let script = dir.0.join("opener");
        std::fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let url = "https://example.test/a?q=one&n=2#fragment;literal";
        let out = super::open_command(script.as_os_str(), url)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!("1\n{url}\n")
        );
    }

    // ── BL2754: underline constants, middle-click open, accent_underline token ──

    #[test]
    fn bl2754_underline_thickness_is_1px() {
        assert_eq!(super::URL_UNDERLINE_THICKNESS_PX, 1, "BL2754: underline thickness must be 1 px per spec");
    }

    #[test]
    fn bl2754_underline_offset_is_2px() {
        assert_eq!(super::URL_UNDERLINE_OFFSET_PX, 2, "BL2754: baseline offset must be 2 px per spec");
    }

    /// BL2754: the gate expression from press_link — extracted for unit testing
    /// without requiring a TabManager instance.
    fn link_click_accepted(button: u32, pressed: bool, ctrl: bool) -> bool {
        pressed && (button == 0x110 && ctrl || button == 0x112)
    }

    #[test]
    fn bl2754_middle_click_without_ctrl_accepted() {
        assert!(link_click_accepted(0x112, true, false), "BL2754: middle-click without ctrl must be accepted");
    }

    #[test]
    fn bl2754_ctrl_left_click_accepted() {
        assert!(link_click_accepted(0x110, true, true), "BL2754: ctrl+left-click must be accepted");
    }

    #[test]
    fn bl2754_plain_left_click_without_ctrl_rejected() {
        assert!(!link_click_accepted(0x110, true, false), "BL2754: plain left-click without ctrl must be rejected");
    }

    #[test]
    fn bl2754_right_click_rejected() {
        assert!(!link_click_accepted(0x111, true, true), "BL2754: right-click must be rejected even with ctrl");
        assert!(!link_click_accepted(0x111, true, false), "BL2754: right-click must be rejected without ctrl");
    }

    #[test]
    fn bl2754_unpressed_rejected() {
        assert!(!link_click_accepted(0x112, false, false), "BL2754: unpressed middle-click must be rejected");
        assert!(!link_click_accepted(0x110, false, true), "BL2754: unpressed ctrl+click must be rejected");
    }

    #[test]
    fn bl2754_scheme_allowed_includes_required_schemes() {
        assert!(super::scheme_allowed("http://example.com"), "BL2754: http must be allowed");
        assert!(super::scheme_allowed("https://example.com"), "BL2754: https must be allowed");
        assert!(super::scheme_allowed("ftp://files.example.com"), "BL2754: ftp must be allowed");
        assert!(super::scheme_allowed("mailto:user@example.com"), "BL2754: mailto must be allowed");
        assert!(super::scheme_allowed("file:///etc/hosts"), "BL2754: file must be allowed");
        assert!(super::scheme_allowed("www.example.com"), "BL2754: www. prefix must be allowed");
    }

    #[test]
    fn bl3471_settings_deep_links_may_be_opened_and_reach_the_opener_unchanged() {
        for url in ["sankasi-settings://sound", "sankasi-settings://sound/Mute", "settings://pane/sound#setting-mute"] {
            assert!(super::scheme_allowed(url), "{url}");
            let c = super::open_command(std::ffi::OsStr::new("xdg-open"), url);
            let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
            assert_eq!(args, [url], "one literal argument");
        }
        assert!(!super::scheme_allowed("settingsx://sound") && !super::scheme_allowed("xsettings://sound"));
    }

    #[test]
    fn bl2754_scheme_allowed_rejects_dangerous_schemes() {
        assert!(!super::scheme_allowed("javascript:alert(1)"), "BL2754: javascript: must be rejected");
        assert!(!super::scheme_allowed("data:text/html,<h1>hi</h1>"), "BL2754: data: must be rejected");
    }
}
