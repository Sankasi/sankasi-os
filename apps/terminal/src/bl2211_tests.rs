//! BL2211: Ctrl+click opens a URL or an OSC 8 hyperlink with the default handler and a `file:line` path in the Text editor; a plain click
//! only selects; the target is shown on hover; `javascript:` and unknown schemes are refused. Through the real pointer routing and fake
//! openers (scripts that record their arguments).
use super::*;
use std::os::unix::fs::PermissionsExt;

const SIZE: (u32, u32) = (1040, 760);

fn fake(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}.args\n", p.display())).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn point(tabs: &TabManager, col: usize) -> (f64, f64) {
    let s = &tabs.active().unwrap().state;
    let (rx, ry, _, _) = tabs.pane_rects_in(SIZE)[0];
    (rx as f64 + (TerminalState::LEFT_INSET_CELLS as f64 + col as f64) * s.cell_w as f64 + 0.5, ry as f64 + s.cell_h as f64 / 2.0)
}

fn run(link: &urls::Link, url_opener: &std::path::Path, editor: &std::path::Path) -> Vec<String> {
    let status = urls::open_command_for(link, url_opener.as_os_str(), editor.as_os_str()).status().unwrap();
    assert!(status.success());
    let which = match link {
        urls::Link::Url(_) | urls::Link::Path(_) => url_opener,
        urls::Link::File { .. } => editor,
    };
    std::fs::read_to_string(format!("{}.args", which.display())).unwrap().lines().map(str::to_string).collect()
}

#[test]
fn bl2211_ctrl_click_opens_urls_and_file_lines_a_plain_click_does_not_and_bad_schemes_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("proj");
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::write(work.join("src/lib.rs"), "fn main() {}\n").unwrap();
    let (opener, editor) = (fake(dir.path(), "xdg-open"), fake(dir.path(), "sankasi-text"));
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, SIZE.0, SIZE.1);
    tabs.new_tab(&config);
    // BL10085 re-derivation: at the 11 px default the config frame's grid is 80
    // columns; re-grid to the window so the one-line fixture is never wrapped.
    tabs.apply_config(&config, SIZE);
    let s = &mut tabs.active_tab_mut().state;
    s.current_cwd = work.to_string_lossy().into_owned();
    // one line: a URL, a path with line and column, a path that does not exist, a javascript: URL, an unknown scheme, an OSC 8 link
    let visible = "https://example.test/x?a=1 src/lib.rs:42:7 nope/missing.rs:3 javascript:alert(1) foo://bar/baz osc8 link";
    let text = "https://example.test/x?a=1 src/lib.rs:42:7 nope/missing.rs:3 javascript:alert(1) foo://bar/baz \x1b]8;;https://osc8.test/p\x1b\\osc8 link\x1b]8;;\x1b\\";
    s.feed_bytes(format!("\x1b[2J\x1b[H{text}").as_bytes());
    s.cursor_visible = false;
    let col = |needle: &str| visible.find(needle).unwrap() + 1;
    let url_x = point(&tabs, col("https://"));
    let file_x = point(&tabs, col("src/lib.rs"));
    let missing_x = point(&tabs, col("nope/"));
    let js_x = point(&tabs, col("javascript"));
    let unknown_x = point(&tabs, col("foo://"));
    let osc_x = point(&tabs, col("osc8"));
    // the hover shows the target
    urls::hover(&mut tabs, SIZE, url_x.0, url_x.1);
    assert_eq!(tabs.active().unwrap().state.hover_target.as_ref().map(|t| t.1.as_str()), Some("https://example.test/x?a=1"));
    urls::hover(&mut tabs, SIZE, file_x.0, file_x.1);
    let want_path = work.join("src/lib.rs").to_string_lossy().into_owned();
    assert_eq!(tabs.active().unwrap().state.hover_target.as_ref().map(|t| t.1.as_str()), Some(format!("{want_path}:42").as_str()), "the file and line");
    assert!(tabs.active().unwrap().state.hovered_url.is_some(), "and the path is underlined as a link");
    urls::hover(&mut tabs, SIZE, missing_x.0, missing_x.1);
    assert!(tabs.active().unwrap().state.hover_target.is_none(), "a path that is not a file is not a link");
    urls::hover(&mut tabs, SIZE, js_x.0, js_x.1);
    assert!(tabs.active().unwrap().state.hover_target.is_none(), "a javascript: link shows no target");
    urls::hover(&mut tabs, SIZE, 700.0, 0.0);
    // a plain click opens nothing
    let mut opened: Vec<urls::Link> = vec![];
    assert!(!urls::press_link(&tabs, SIZE, url_x.0, url_x.1, 0x110, true, false, |l| opened.push(l.clone())));
    assert!(!urls::press_link(&tabs, SIZE, file_x.0, file_x.1, 0x110, true, false, |l| opened.push(l.clone())));
    assert!(opened.is_empty(), "a plain click only selects");
    // Ctrl+click opens
    assert!(urls::press_link(&tabs, SIZE, url_x.0, url_x.1, 0x110, true, true, |l| opened.push(l.clone())));
    assert!(urls::press_link(&tabs, SIZE, file_x.0, file_x.1, 0x110, true, true, |l| opened.push(l.clone())));
    assert!(urls::press_link(&tabs, SIZE, osc_x.0, osc_x.1, 0x110, true, true, |l| opened.push(l.clone())));
    assert_eq!(
        opened,
        vec![
            urls::Link::Url("https://example.test/x?a=1".into()),
            urls::Link::File { path: want_path.clone(), line: 42 },
            urls::Link::Url("https://osc8.test/p".into()),
        ]
    );
    // refused: a missing file, javascript:, an unknown scheme
    for (x, what) in [(missing_x, "a missing file"), (js_x, "javascript:"), (unknown_x, "an unknown scheme")] {
        assert!(!urls::press_link(&tabs, SIZE, x.0, x.1, 0x110, true, true, |l| panic!("{what} must not open: {l:?}")), "{what}");
    }
    // the arguments the real openers receive
    assert_eq!(run(&opened[0], &opener, &editor), ["https://example.test/x?a=1"], "the default handler gets the URL alone");
    assert_eq!(run(&opened[1], &opener, &editor), [want_path.as_str(), "--line", "42"], "the Text editor gets the file and the line");
    assert!(!urls::scheme_allowed("javascript:alert(1)") && !urls::scheme_allowed("data:text/html,x") && !urls::scheme_allowed("foo://bar"));
    assert!(urls::scheme_allowed("https://x.test") && urls::scheme_allowed("mailto:a@b.test") && urls::scheme_allowed("www.example.test"));
}
