//! BL524: real parser/history, Preferences propagation, and isolated RSS tests.
use crate::{
    config::TermConfig,
    prefs_dialog::{DialogKey, Field, PrefsDialog, ROWS},
    scrollback::Scrollback,
    tabs::TabManager,
    term::{Cell, TerminalState},
};

fn history(t: &TerminalState) -> Vec<String> {
    t.scrollback
        .iter()
        .map(|line| line.text().trim_end().to_string())
        .collect()
}
#[test]
fn bl524_ring_wrap_keeps_exact_newest_lines_and_can_be_disabled() {
    let mut t = TerminalState::new(20, 1, 3);
    for i in 0..20 {
        t.feed_bytes(format!("line-{i}\r\n").as_bytes());
    }
    assert_eq!(history(&t), ["line-17", "line-18", "line-19"]);
    t.set_scrollback_limit(1);
    assert_eq!(history(&t), ["line-19"]);
    t.set_scrollback_limit(4);
    for i in 20..24 {
        t.feed_bytes(format!("line-{i}\r\n").as_bytes());
    }
    assert_eq!(history(&t), ["line-20", "line-21", "line-22", "line-23"]);
    t.set_scrollback_limit(0);
    t.feed_bytes(b"not retained\r\n");
    assert!(t.scrollback.is_empty());
}
#[test]
fn bl524_compact_rows_preserve_unicode_styles_blanks_and_hyperlinks_after_wrap() {
    let mut ring = Scrollback::new(2);
    ring.push_back(vec![Cell::default()]);
    ring.push_back(vec![Cell::default()]);
    let cells = vec![
        Cell {
            ch: '界',
            fg: Some([12, 34, 56]),
            bold: true,
            hyperlink_url: Some("https://example.test/界".to_string().into()),
            ..Cell::default()
        },
        Cell {
            ch: ' ',
            bg: Some([21, 43, 65]),
            ..Cell::default()
        },
        Cell {
            ch: '🦀',
            ..Cell::default()
        },
        Cell::default(),
    ];
    ring.push_back(cells.clone());
    let decoded: Vec<_> = ring.get(1).unwrap().iter().collect();
    assert_eq!(decoded.len(), cells.len());
    for (actual, original) in decoded.iter().zip(&cells) {
        assert_eq!(
            (
                actual.ch,
                actual.fg,
                actual.bg,
                actual.bold,
                actual.hyperlink_url.as_deref()
            ),
            (
                original.ch,
                original.fg,
                original.bg,
                original.bold,
                original.hyperlink_url.as_deref()
            )
        );
    }
    assert_eq!(ring.get(1).unwrap().text(), "界 🦀 ");
    // VT output exercises encoding style resets at the real grid-to-history boundary.
    let mut t = TerminalState::new(20, 1, 2);
    t.feed_bytes(b"\x1b[1;31mR\x1b[0mN\x1b]8;;https://example.test\x1b\\L\x1b]8;;\x1b\\ \r\n");
    let row: Vec<_> = t.scrollback.get(0).unwrap().iter().collect();
    assert_eq!(row[0].ch, 'R');
    assert!(row[0].bold);
    assert!(row[0].fg.is_some());
    assert_eq!(row[1].ch, 'N');
    assert!(!row[1].bold);
    assert_eq!(row[1].fg, None);
    assert_eq!(
        row[2].hyperlink_url.as_deref(),
        Some("https://example.test")
    );
    assert_eq!(row[3].hyperlink_url.as_deref(), None);
}
#[test]
fn bl524_grapheme_suffixes_and_continuation_cells_survive_history_encoding() {
    let mut t = TerminalState::new(24, 1, 2);
    let text = "e\u{301}界👩\u{200d}💻";
    t.feed_bytes(text.as_bytes());
    let original = t.grid[0].clone();
    let visible: String = original.iter().map(Cell::text).collect();
    assert_eq!(visible.trim_end(), text);
    t.newline();
    let line = t.scrollback.get(0).unwrap();
    assert_eq!(line.text(), visible);
    let decoded: Vec<_> = line.iter().collect();
    assert_eq!(decoded.len(), original.len());
    for (actual, expected) in decoded.iter().zip(&original) {
        assert_eq!(actual.text(), expected.text());
        assert_eq!(actual.suffix.as_deref(), expected.suffix.as_deref());
        assert_eq!(actual.continuation, expected.continuation);
    }
    assert!(t.all_text().contains(text));
    assert!(t.scrollback.retained_bytes() > 0);
}

#[test]
fn bl524_reducing_limit_releases_storage_and_repairs_scrolled_search() {
    let mut t = TerminalState::new(32, 2, 1000);
    for i in 0..1010 {
        t.feed_line(&format!("needle-{i}"));
    }
    t.scroll_offset = t.scrollback.len();
    t.start_search();
    for c in "needle".chars() {
        t.search_push(c);
    }
    t.search_next();
    let before = t.scrollback.retained_bytes();
    t.set_scrollback_limit(100);
    assert_eq!(t.scrollback.len(), 100);
    assert!(
        t.scrollback.retained_bytes() < before / 2,
        "evicted allocations must be released"
    );
    assert!(t.scroll_offset <= 100);
    assert_eq!(t.search_match_index, None);
    assert_eq!(
        t.search_total_matches, 101,
        "100 retained rows and one visible nonblank row"
    );
    t.search_next();
    assert!(t.has_search_match());
    assert!(t.all_text().contains("needle-1009"));
    assert!(!t.all_text().contains("needle-0\n"));
}
#[test]
fn bl524_preferences_change_reaches_inactive_tabs_and_split_panes_immediately() {
    let mut config = TermConfig::default();
    assert_eq!(config.scrollback_lines, 10_000);
    let mut tabs = TabManager::new(&config);
    for _ in 0..2 {
        tabs.new_tab(&config);
        tabs.split_vertical(&config);
        for p in 0..tabs.active_pane_count() {
            tabs.focus_pane(p);
            if p == 0 {
                for i in 0..800 {
                    tabs.active_tab_mut().feed_line(&format!("row-{i}"));
                }
            } else {
                for i in 0..800 {
                    tabs.active_pane_mut()
                        .unwrap()
                        .state
                        .feed_line(&format!("pane-{i}"));
                }
            }
        }
    }
    let mut prefs = PrefsDialog::default();
    prefs.open(&config);
    prefs.selected = ROWS.iter().position(|r| r.2 == Field::Scrollback).unwrap();
    for _ in 0..30 {
        prefs.key(105, false, false, false);
    }
    assert_eq!(prefs.value_text(Field::Scrollback), "100");
    config = prefs.working.clone();
    tabs.apply_config(&config, (1180, 760));
    for i in 0..2 {
        tabs.switch_to(i);
        assert_eq!(tabs.active_tab_mut().state.scrollback.len(), 100);
        assert_eq!(tabs.active_pane(1).unwrap().state.scrollback.len(), 100);
        assert_eq!(tabs.active_pane(1).unwrap().state.max_scrollback, 100);
        tabs.active_tab_mut().feed_line("next row");
        assert_eq!(tabs.active_tab_mut().state.scrollback.len(), 100);
    }
    assert_eq!(prefs.key(28, false, false, false), DialogKey::Apply);
    let restored = TermConfig::from_json(&config.to_json()).unwrap();
    assert_eq!(restored.scrollback_lines, 100);
}

#[cfg(target_os = "linux")]
fn rss_bytes() -> usize {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
    let resident = statm
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    assert!(page > 0);
    resident * page as usize
}
#[test]
#[cfg(target_os = "linux")]
fn bl524_memory_at_max_scrollback_is_isolated_and_plateaus_after_wrap() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "bl524_tests::bl524_memory_child", "--nocapture"])
        .env("SANKASI_BL524_MEMORY_CHILD", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(
        report.contains("BL524_MEMORY"),
        "child must actually measure memory: {report}"
    );
    eprintln!("{report}");
}
#[test]
#[cfg(target_os = "linux")]
fn bl524_memory_child() {
    if std::env::var_os("SANKASI_BL524_MEMORY_CHILD").is_none() {
        return;
    }
    let baseline = rss_bytes();
    let mut t = TerminalState::new(147, 40, 100_000);
    let line = "x".repeat(78);
    for _ in 0..100_040 {
        t.feed_line(&line);
    }
    assert_eq!(t.scrollback.len(), 100_000);
    let retained = t.scrollback.retained_bytes();
    let full = rss_bytes();
    assert!(
        retained < 96 * 1024 * 1024,
        "retained history is {retained} bytes"
    );
    assert!(
        full.saturating_sub(baseline) < 128 * 1024 * 1024,
        "RSS growth: baseline={baseline}, full={full}"
    );
    for _ in 0..200_000 {
        t.feed_line(&line);
    }
    let wrapped = rss_bytes();
    assert_eq!(t.scrollback.len(), 100_000);
    assert_eq!(
        t.scrollback.retained_bytes(),
        retained,
        "no capacity growth after saturation"
    );
    assert!(
        wrapped <= full + 16 * 1024 * 1024,
        "RSS must plateau: full={full}, wrapped={wrapped}"
    );
    t.set_scrollback_limit(100);
    assert!(
        t.scrollback.retained_bytes() < 256 * 1024,
        "lowering Preferences must release retained storage"
    );
    println!("BL524_MEMORY baseline={baseline} full={full} wrapped={wrapped} retained={retained} reduced={}",t.scrollback.retained_bytes());
}
