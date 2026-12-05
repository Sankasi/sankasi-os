//! BL1795: Launcher labels must keep the §2.2 contract size (13 px, one line,
//! ellipsis at tile width) instead of shrinking or wrapping. Terminal emulators
//! in the Recent shelf must be folded into the one Terminal group entry.

use crate::launcher_grid::{wrap_tile_label, LABEL_SIZE};
use crate::launcher_layout;
use sankasi_app_discovery::DiscoveredApp;

/// A fixed-width measure function: each character is `char_w` logical pixels.
fn fixed_measure(char_w: f32) -> impl Fn(f32, &str) -> f32 {
    move |_size: f32, text: &str| text.len() as f32 * char_w
}

/// BL1795: `wrap_tile_label` always returns LABEL_SIZE (13 px), never a
/// smaller font, regardless of how long the name is.
#[test]
fn bl1795_tile_label_never_shrinks_below_contract_size() {
    let m = fixed_measure(8.0); // 8 px per char → "ImageMagick" = 88 px > 72 px tile
    let (_, size) = wrap_tile_label("ImageMagick", 72.0, &m);
    assert_eq!(
        size, LABEL_SIZE,
        "BL1795: label size must be {LABEL_SIZE} px (contract), got {size}"
    );

    // Even a very long name must stay at contract size.
    let (_, size2) = wrap_tile_label("NVIDIA X Server Settings", 72.0, &m);
    assert_eq!(
        size2, LABEL_SIZE,
        "BL1795: long label must still be {LABEL_SIZE} px, got {size2}"
    );
}

/// BL1795: `wrap_tile_label` always returns exactly one line, never two.
#[test]
fn bl1795_tile_label_is_always_one_line() {
    let m = fixed_measure(8.0);
    let (lines, _) = wrap_tile_label("Firefox", 72.0, &m);
    assert_eq!(
        lines.len(), 1,
        "BL1795: label must be one line, got {} lines: {:?}",
        lines.len(), lines
    );

    // A name with spaces that would previously wrap to two lines.
    let (lines2, _) = wrap_tile_label("NVIDIA X Server", 72.0, &m);
    assert_eq!(
        lines2.len(), 1,
        "BL1795: multi-word label must still be one line, got {} lines: {:?}",
        lines2.len(), lines2
    );
}

/// BL1795: a name wider than the tile is ellipsized, not wrapped or shrunk.
#[test]
fn bl1795_long_label_is_ellipsized_not_wrapped() {
    let m = fixed_measure(8.0); // 8 px/char, tile = 72 px → max ~9 chars including …
    let (lines, size) = wrap_tile_label("ImageMagick", 72.0, &m);
    assert_eq!(lines.len(), 1, "must be one line");
    assert_eq!(size, LABEL_SIZE, "must be contract size");
    assert!(
        lines[0].ends_with('\u{2026}'),
        "BL1795: overlong label must end with ellipsis, got {:?}",
        lines[0]
    );
    assert!(
        lines[0].len() < "ImageMagick".len(),
        "BL1795: ellipsized label must be shorter than original"
    );
}

/// BL1795: a name that fits within the tile width is returned unchanged
/// (no ellipsis added).
#[test]
fn bl1795_short_label_is_unchanged() {
    let m = fixed_measure(6.0); // 6 px/char → "Files" = 30 px < 72 px
    let (lines, size) = wrap_tile_label("Files", 72.0, &m);
    assert_eq!(lines, vec!["Files"], "short label must be unchanged");
    assert_eq!(size, LABEL_SIZE, "must be contract size");
}

/// BL1795: every terminal emulator in the Recent shelf is folded into the
/// one Terminal group entry (the primary terminal), not listed separately.
#[test]
fn bl1795_recents_fold_all_terminal_emulators_into_terminal_group() {
    let apps = vec![
        DiscoveredApp {
            app_id: "sankasi-terminal".into(),
            name: "Terminal".into(),
            generic_name: None,
            exec: "sankasi-terminal".into(),
            icon: String::new(),
            actions: vec![],
            categories: vec!["TerminalEmulator".into()],
        },
        DiscoveredApp {
            app_id: "debian-xterm".into(),
            name: "XTerm".into(),
            generic_name: None,
            exec: "xterm".into(),
            icon: String::new(),
            actions: vec![],
            categories: vec!["TerminalEmulator".into()],
        },
        DiscoveredApp {
            app_id: "firefox-esr".into(),
            name: "Firefox ESR".into(),
            generic_name: None,
            exec: "firefox-esr".into(),
            icon: String::new(),
            actions: vec![],
            categories: vec!["WebBrowser".into()],
        },
    ];

    // Recents list has XTerm, Firefox, and Terminal in that order.
    let recents = vec![
        apps[1].clone(), // XTerm
        apps[2].clone(), // Firefox
        apps[0].clone(), // Terminal
    ];

    let deduped = launcher_layout::dedupe_recents(recents, &apps);

    // XTerm must be replaced by the primary terminal (sankasi-terminal).
    let terminal_count = deduped.iter().filter(|a| {
        a.categories.iter().any(|c| c == "TerminalEmulator")
    }).count();
    assert_eq!(
        terminal_count, 1,
        "BL1795: recents must have exactly one terminal entry (the group primary), \
         got {terminal_count}: {:?}",
        deduped.iter().map(|a| &a.name).collect::<Vec<_>>()
    );

    // The single terminal entry must be the primary (sankasi-terminal).
    let term_entry = deduped.iter().find(|a| {
        a.categories.iter().any(|c| c == "TerminalEmulator")
    }).unwrap();
    assert_eq!(
        term_entry.app_id, "sankasi-terminal",
        "BL1795: terminal entry in recents must be the primary (sankasi-terminal), \
         got {}",
        term_entry.app_id
    );

    // Firefox must still be present.
    assert!(
        deduped.iter().any(|a| a.app_id == "firefox-esr"),
        "BL1795: non-terminal apps must remain in recents"
    );
}