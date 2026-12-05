//! BL2344: tabs and splits with real shells on PTYs (`cat`, which echoes what it is typed): everything typed reaches the pane that has
//! the keyboard, in order, however the tabs and panes change around it: typing straight after a split goes to the pane that has the keyboard (the old one: a split does not
//! take focus) and not to the new shell, switching tabs and back leaves each pane's text and focus where they were, and closing the new pane returns the keyboard to
//! the surviving pane with its cursor where it was.
use super::*;

fn row0(grid: &[Vec<crate::term::Cell>]) -> String {
    grid.first().map(|r| r.iter().map(|c| c.text()).collect::<String>().trim_end().to_string()).unwrap_or_default()
}

fn tab_text(tm: &TabManager, t: usize) -> String {
    row0(&tm.tabs[t].state.grid)
}

fn pane_text(tm: &TabManager, t: usize, p: usize) -> String {
    row0(&tm.panes[t][p].state.grid)
}

fn until(tm: &mut TabManager, what: &str, mut ok: impl FnMut(&TabManager) -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while std::time::Instant::now() < end {
        tm.poll_output();
        if ok(tm) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    panic!("{what}: not seen in 8 s");
}

#[test]
fn bl2344_typing_reaches_the_focused_pane_in_order_through_splits_tab_switches_and_closing_a_sibling() {
    let mut config = TermConfig::default();
    config.shell = "/bin/cat".into();
    let mut tm = TabManager::new(&config);
    // the harness gives every tab and pane a real shell on a real PTY (spawn_shells is off by default in tests)
    tm.spawn_shells = true;
    tm.new_tab(&config);
    assert_eq!(tm.active, 0);

    // the first pane: typed text appears in it
    assert!(tm.type_text_to_focused_pane("ab"));
    until(&mut tm, "ab in the first pane", |tm| tab_text(tm, 0) == "ab");

    // split and type at once: BL3041 moves the focus to the new pane; the test then puts it back on the first pane, and the characters
    // typed straight after reach that pane, in order, and nothing reaches the new shell
    tm.split_vertical(&config);
    assert_eq!(tm.active_panes[0], 1, "BL3041: the keyboard goes to the new pane");
    tm.focus_pane(0);
    assert!(tm.type_text_to_focused_pane("c"));
    assert!(tm.type_text_to_focused_pane("d"));
    until(&mut tm, "abcd in the first pane", |tm| tab_text(tm, 0) == "abcd");
    assert_eq!(pane_text(&tm, 0, 1), "", "nothing typed during the split reached the new pane");
    let cursor_before = tm.tabs[0].state.cursor;

    // move the keyboard to the new pane: what is typed now goes there, in order, and the first pane is untouched
    tm.focus_next_pane();
    assert_eq!(tm.active_panes[0], 1, "focus is in the new pane");
    assert!(tm.type_text_to_focused_pane("ef"));
    until(&mut tm, "ef in the new pane", |tm| pane_text(tm, 0, 1) == "ef");
    assert_eq!(tab_text(&tm, 0), "abcd");
    assert_eq!(tm.tabs[0].state.cursor, cursor_before, "the first pane's cursor did not move");

    // a second tab, typed into; back to the first: the split pane still has the keyboard and takes the next characters in order
    tm.new_tab(&config);
    assert_eq!(tm.active, 1);
    assert!(tm.type_text_to_focused_pane("xy"));
    until(&mut tm, "xy in the second tab", |tm| tab_text(tm, 1) == "xy");
    tm.switch_to(0);
    assert_eq!(tm.active_panes[0], 1, "the first tab's focus is where it was");
    assert!(tm.type_text_to_focused_pane("gh"));
    until(&mut tm, "gh after the switch", |tm| pane_text(tm, 0, 1) == "efgh");
    assert_eq!(tab_text(&tm, 0), "abcd");
    assert_eq!(tab_text(&tm, 1), "xy", "the other tab did not receive it");

    // close the new pane: the keyboard returns to the surviving pane, its text and cursor as they were
    assert!(tm.close_active_pane());
    assert_eq!(tm.panes[0].len(), 1, "one pane is left");
    assert_eq!(tm.active_panes[0], 0, "focus is in the surviving pane");
    assert_eq!(tab_text(&tm, 0), "abcd");
    assert_eq!(tm.tabs[0].state.cursor, cursor_before, "the cursor cell is preserved");
    assert!(tm.type_text_to_focused_pane("ij"));
    until(&mut tm, "ij in the surviving pane", |tm| tab_text(tm, 0) == "abcdij");
}
