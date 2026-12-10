//! The Terminal's accessibility tree (AT-SPI through `sankasi-a11y`): one page tab per terminal tab and the terminal itself,
//! whose `Text` interface is the last 500 lines of scrollback followed by the visible screen, with the caret at the cursor and the
//! selection (what Select All or Copy last put in the clipboard, while it is still what the terminal shows), so a screen reader reads the
//! prompt and speaks new output as `TextChanged` events as the shell prints it. Keys stay the shell's; assistive technology
//! switches tabs through the tab nodes' action.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(test)]
use crate::config::TermConfig;
use crate::tabs::{grid_top, tab_bar_h, TabManager, TAB_W};
use crate::term::TerminalState;
use sankasi_a11y::{Node, TextContent, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

/// Scrollback lines the text includes before the screen.
pub const SCROLLBACK_LINES: usize = 500;

/// The text, the caret in characters and the selected range: the tail of the scrollback, then the visible screen. Screen lines
/// are the grid's rows with trailing blanks cut (except up to the cursor on the cursor's row, where the prompt's trailing space
/// is part of the text), and no blank rows below the cursor. The selection is the whole text when the clipboard holds what
/// Select All makes of it, or the screen's part when it holds what Copy makes of the screen.
pub fn text_and_caret(state: &TerminalState) -> (String, usize, Option<(usize, usize)>) {
    let (screen, caret) = screen_text(state);
    let skip = state.scrollback.len().saturating_sub(SCROLLBACK_LINES);
    let mut text = String::new();
    for line in state.scrollback.iter().skip(skip) {
        let row = line.text();
        text.push_str(row.trim_end());
        text.push('\n');
    }
    let prefix = text.chars().count();
    text.push_str(&screen);
    let total = text.chars().count();
    let clip = state.clipboard.as_str();
    let selection = if clip.is_empty() {
        None
    } else if clip == state.all_text() {
        Some((0, total))
    } else {
        let mut copied = String::new();
        for row in &state.grid {
            let l: String = row.iter().map(|c| c.text()).collect();
            copied.push_str(l.trim_end());
            copied.push('\n');
        }
        let copied = format!("{}\n", copied.trim_end_matches('\n'));
        (clip == copied).then(|| (prefix, total))
    };
    (text, prefix + caret, selection)
}

/// The visible screen as text, and the caret in characters (see `text_and_caret`).
pub fn screen_text(state: &TerminalState) -> (String, usize) {
    let (crow, ccol) = state.cursor;
    let last = state
        .grid
        .iter()
        .rposition(|r| r.iter().any(|c| c.ch != ' ' && c.ch != '\0'))
        .map(|i| i.max(crow))
        .unwrap_or(crow);
    let mut text = String::new();
    let mut caret = 0usize;
    for (i, row) in state.grid.iter().enumerate().take(last + 1) {
        let nonblank = row.iter().rposition(|c| c.ch != ' ' && c.ch != '\0').map_or(0, |c| c+1);
        let keep = if i == crow { ccol.max(nonblank) } else { nonblank };
        let cell_text = |c: &crate::term::Cell| if c.ch == '\0' { " ".to_string() } else { c.text() };
        let mut line: String = row.iter().take(keep).map(cell_text).collect();
        if i == crow {
            caret = text.chars().count() + row.iter().take(ccol).map(|c| cell_text(c).chars().count()).sum::<usize>();
            for _ in row.len()..ccol { line.push(' '); caret += 1; }
        }
        text.push_str(&line);
        if i < last {
            text.push('\n');
        }
    }
    (text, caret)
}

/// The tree of the window: the tabs and the screen of the active one.
pub fn tree(tabs: &TabManager, win: (u32, u32)) -> Tree {
    let mut nodes: Vec<Node> = tabs
        .iter()
        .enumerate()
        .map(|(i, t)| Node {
            key: format!("tab-{i}"),
            role: Role::Tab,
            name: if t.title().trim().is_empty() { format!("Terminal {}", i + 1) } else { t.title().to_string() },
            bounds: Rect { x: (i as u32 * TAB_W) as f32, y: 0.0, w: TAB_W as f32, h: tab_bar_h() as f32 },
            enabled: true,
            focused: false,
            text: None,
            parent: None, selected: i == tabs.active_index(), value: None,
        })
        .collect();
    if let Some(t) = tabs.active() {
        let (text, caret, selection) = text_and_caret(&t.state);
        nodes.push(Node {
            key: "screen".into(),
            role: Role::Terminal,
            name: "Terminal".into(),
            bounds: Rect { x: 0.0, y: grid_top() as f32, w: win.0 as f32, h: crate::tabs::grid_height(win.1) as f32 },
            enabled: true,
            // BL3499: the keyboard is in the search entry while the bar is open and back in the buffer when it closes
            focused: !t.state.search_active,
            text: Some(TextContent { text, caret, selection }),
            parent: None, selected: false, value: None,
        });
        // BL3482: the prompt input field — the current cursor row as an editable TextField so AT-SPI clients
        // can read and verify typed characters via getTextAtOffset and SendKeys against this node.
        let (crow, ccol) = t.state.cursor;
        let prompt_line: String = if crow < t.state.grid.len() {
            t.state.grid[crow].iter().map(|c| if c.ch == '\0' { ' ' } else { c.ch }).collect::<String>().trim_end().to_string()
        } else {
            String::new()
        };
        let prompt_caret = ccol.min(prompt_line.chars().count());
        let cell_h = t.state.cell_h;
        nodes.push(Node {
            key: "prompt_input".into(),
            role: Role::TextField,
            name: "Prompt input".into(),
            bounds: Rect { x: 0.0, y: (grid_top() as u32 + crow as u32 * cell_h) as f32, w: win.0 as f32, h: cell_h as f32 },
            enabled: true,
            focused: !t.state.search_active,
            text: Some(TextContent { text: prompt_line, caret: prompt_caret, selection: None }),
            parent: Some("screen".into()), selected: false, value: None,
        });
        nodes.extend(search_nodes(tabs, win));
    }
    Tree::new("sankasi-terminal", "Terminal", nodes)
}

/// BL3499: the accessible name of the search entry.
pub const SEARCH_ENTRY_NAME: &str = "Search terminal buffer";
/// BL3499: the name of the match count, when there is no count to say yet.
pub const SEARCH_COUNT_IDLE: &str = "Search matches";

/// BL3499: the search bar's nodes while it is open: the entry (an editable search field, keyboard focus), the match count (a polite
/// live region: its name and text change as the matches do, which assistive technology announces as "N of M matches"), and the
/// Previous match and Next match buttons. Empty when the bar is closed, which hands the focus back to the buffer.
pub fn search_nodes(tabs: &TabManager, win: (u32, u32)) -> Vec<Node> {
    let Some(t) = tabs.active().filter(|t| t.state.search_active) else { return Vec::new() };
    let _x0 = tabs.rail_width() as i32;
    // BL4115: layout now takes full window width for top-right overlay anchoring.
 let l = crate::search_bar::layout(0, tab_bar_h() as i32, win.0 as i32);
    let rect = |r: (i32, i32, i32, i32)| Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 };
    let count = crate::search_bar::count_text(&t.state);
    let count_name = if count.is_empty() { SEARCH_COUNT_IDLE.to_string() } else { count.clone() };
    let query = t.state.search_query.clone();
    let caret = query.chars().count();
    let node = |key: &str, role: Role, name: &str, bounds: Rect, focused: bool, text: Option<TextContent>| Node {
        key: key.into(), role, name: name.into(), bounds, enabled: true, focused, text, parent: Some("search".into()), selected: false, value: None,
    };
    vec![
        Node {
            key: "search".into(), role: Role::Group, name: "Search".into(), bounds: rect(l.bar), enabled: true, focused: false,
            text: None, parent: None, selected: false, value: None,
        },
        node("search-entry", Role::TextField, SEARCH_ENTRY_NAME, rect(l.field), true, Some(TextContent { text: query, caret, selection: None })),
        node("search-count", Role::Status, &count_name, Rect { x: l.count_x as f32, y: l.bar.1 as f32, w: 120.0, h: l.bar.3 as f32 }, false,
            Some(TextContent { text: count, caret: 0, selection: None })),
        node("search-prev", Role::Button, "Previous match", rect(l.prev), false, None),
        node("search-next", Role::Button, "Next match", rect(l.next), false, None),
    ]
}

/// BL3499: what assistive technology asked of the search bar: Previous match or Next match. True when it was one of those.
pub fn activate_search(tabs: &mut TabManager, key: &str) -> bool {
    let state = &mut tabs.active_tab_mut().state;
    if !state.search_active {
        return false;
    }
    match key {
        "search-prev" => state.search_prev(),
        "search-next" => state.search_next(),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::TerminalState;

    fn state(lines: &[&str], cursor: (usize, usize)) -> TerminalState {
        let mut s = TerminalState::new(20, 6, 100);
        for (r, l) in lines.iter().enumerate() {
            for (c, ch) in l.chars().enumerate() {
                s.grid[r][c].ch = ch;
            }
        }
        s.cursor = cursor;
        s
    }

    #[test]
    fn the_screen_is_the_grids_lines_with_the_caret_at_the_cursor() {
        let s = state(&["user@host:~$ ls", "Documents  Pictures", "user@host:~$ "], (2, 13));
        let (text, caret) = screen_text(&s);
        assert_eq!(text, "user@host:~$ ls\nDocuments  Pictures\nuser@host:~$ ");
        assert_eq!(caret, text.chars().count(), "after the prompt's space");
    }

    #[test]
    fn blank_rows_below_are_not_text_and_a_cursor_above_the_end_is_inside() {
        let s = state(&["one", "two", "three"], (1, 1));
        let (text, caret) = screen_text(&s);
        assert_eq!(text, "one\ntwo\nthree");
        assert_eq!(caret, 5, "row 1 col 1");
        let empty = state(&[], (0, 0));
        assert_eq!(screen_text(&empty), (String::new(), 0));
    }

    #[test]
    fn scrollback_comes_first_and_the_caret_counts_it() {
        let mut s = state(&["now$ "], (0, 5));
        for l in ["old one", "old two  "] {
            s.scrollback.push_back(l.chars().map(|ch| crate::term::Cell { ch, hyperlink_url: None, ..s.grid[0][0].clone() }).collect());
        }
        let (text, caret, sel) = text_and_caret(&s);
        assert_eq!(text, "old one\nold two\nnow$ ");
        assert_eq!(caret, text.chars().count(), "the caret is after the prompt, past the scrollback");
        assert_eq!(sel, None);
    }

    #[test]
    fn select_all_selects_the_whole_text_and_copy_the_screen() {
        let mut s = state(&["one", "two"], (1, 3));
        s.scrollback.push_back("old".chars().map(|ch| crate::term::Cell { ch, hyperlink_url: None, ..s.grid[0][0].clone() }).collect());
        let (text, _, sel) = text_and_caret(&s);
        assert_eq!(sel, None, "nothing selected yet");
        s.select_all();
        let (_, _, sel) = text_and_caret(&s);
        assert_eq!(sel, Some((0, text.chars().count())));
        s.copy_visible();
        let (_, _, sel) = text_and_caret(&s);
        assert_eq!(sel, Some((4, text.chars().count())), "the screen part: after \"old\\n\"");
        s.clipboard = "something else".into();
        assert_eq!(text_and_caret(&s).2, None, "a clipboard that is not the terminal's text selects nothing");
    }

    #[test]
    fn a_cursor_past_the_typed_text_pads_the_line() {
        let s = state(&["ab"], (0, 5));
        let (text, caret) = screen_text(&s);
        assert_eq!((text.as_str(), caret), ("ab   ", 5));
    }

    /// BL3482: the a11y tree includes a prompt_input TextField node with role="text" and editable state,
    /// exposing the current cursor row's text and caret position for AT-SPI SendKeys/getTextAtOffset verification.
    #[test]
    fn bl3482_prompt_input_node_has_textfield_role_and_current_line_text() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        // Type "echo hello" into the active tab's grid to simulate user input.
        let t = tabs.active_tab_mut();
        let input = "echo hello";
        for (c, ch) in input.chars().enumerate() {
            t.state.grid[0][c].ch = ch;
        }
        t.state.cursor = (0, input.len());
        let tr = tree(&tabs, (640, 480));
        let prompt = tr.nodes.iter().find(|n| n.key == "prompt_input")
            .expect("BL3482: prompt_input node must exist");
        assert_eq!(prompt.role, Role::TextField, "BL3482: prompt_input must have TextField role");
        assert_eq!(prompt.name, "Prompt input", "BL3482: prompt_input must have accessible name");
        let tc = prompt.text.as_ref().expect("BL3482: prompt_input must have TextContent");
        assert_eq!(tc.text.trim_end(), "echo hello", "BL3482: prompt text must match typed input");
        assert_eq!(tc.caret, input.len(), "BL3482: caret must be at end of typed text");
        assert_eq!(tc.selection, None, "BL3482: no selection on fresh input");
        assert_eq!(prompt.parent.as_deref(), Some("screen"), "BL3482: prompt_input must be child of screen");
        assert!(prompt.enabled, "BL3482: prompt_input must be enabled");
        assert!(prompt.focused, "BL3482: prompt_input must be focused when terminal is active");
    }

    /// BL3482: the prompt_input node reflects cursor movement — typing mid-line updates the caret.
    #[test]
    fn bl3482_prompt_input_caret_tracks_cursor_position() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let t = tabs.active_tab_mut();
        let line = "user@host:~$ ";
        for (c, ch) in line.chars().enumerate() {
            t.state.grid[0][c].ch = ch;
        }
        // Cursor at column 5 (mid-prompt).
        t.state.cursor = (0, 5);
        let tr = tree(&tabs, (640, 480));
        let prompt = tr.nodes.iter().find(|n| n.key == "prompt_input").unwrap();
        assert_eq!(prompt.role, Role::TextField);
        let tc = prompt.text.as_ref().unwrap();
        assert_eq!(tc.caret, 5, "BL3482: caret must track cursor column");
    }

    /// BL3482: the screen Terminal node still exposes full scrollback+screen text alongside the prompt_input node.
    #[test]
    fn bl3482_screen_terminal_node_coexists_with_prompt_input() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let t = tabs.active_tab_mut();
        t.state.grid[0][0].ch = '$';
        t.state.grid[0][1].ch = ' ';
        t.state.cursor = (0, 2);
        let tr = tree(&tabs, (640, 480));
        let screen = tr.nodes.iter().find(|n| n.key == "screen").unwrap();
        let prompt = tr.nodes.iter().find(|n| n.key == "prompt_input").unwrap();
        assert_eq!(screen.role, Role::Terminal, "BL3482: screen must remain Terminal role");
        assert_eq!(prompt.role, Role::TextField, "BL3482: prompt must be TextField");
        assert!(screen.text.is_some(), "BL3482: screen must still have TextContent");
        assert!(prompt.text.is_some(), "BL3482: prompt must have TextContent");
    }
}

/// Use the control bounds and focus identity that paint the keyboard ring.
pub fn with_focus(mut tree: Tree, fm: &sankasi_toolkit::focus::FocusManager) -> Tree {
    let owned = fm.focused_id().is_some();
    for node in &mut tree.nodes {
        if owned { node.focused = fm.focused_key() == Some(node.key.as_str()); }
    }
    for (id, role, name, bounds, enabled, focused) in fm.accessible_nodes() {
        let key = fm.target_key(id);
        if let Some(node) = tree.nodes.iter_mut().find(|n| n.key == key) { node.bounds = bounds; }
        else { tree.nodes.push(Node { key: key.into(), role, name: name.into(), bounds, enabled, focused, text: None, parent: None, selected: false, value: None }); }
    }
    tree
}
