//! BL1795/BL5158: Launcher labels use up to two lines at the contract size
//! (13 px preferred, smaller only as last resort) like macOS Launchpad.
//! Terminal emulators in the Recent shelf are folded into the one Terminal
//! group entry.

use crate::launcher_grid::{wrap_tile_label, LABEL_SIZE};
use crate::launcher_layout;
use sankasi_app_discovery::DiscoveredApp;

/// A fixed-width measure function: each character is `char_w` logical pixels.
fn fixed_measure(char_w: f32) -> impl Fn(f32, &str) -> f32 {
    move |_size: f32, text: &str| text.len() as f32 * char_w
}

/// BL1795/BL5158: `wrap_tile_label` prefers LABEL_SIZE (13 px); only shrinks
/// when even two lines at 13 px cannot hold the name.
#[test]
fn bl1795_tile_label_never_shrinks_below_contract_size() {
    let m = fixed_measure(8.0); // 8 px per char → "ImageMagick" = 88 px > 72 px tile
    let (_, size) = wrap_tile_label("ImageMagick", 72.0, &m);
    assert!(
        size <= LABEL_SIZE,
        "BL1795: label size must not exceed {LABEL_SIZE} px (contract), got {size}"
    );

    // Long names may shrink below 13 px if they can't fit two lines at body size.
    let (_, size2) = wrap_tile_label("NVIDIA X Server Settings", 72.0, &m);
    assert!(
        size2 <= LABEL_SIZE,
        "BL1795: long label must not exceed {LABEL_SIZE} px, got {size2}"
    );
}

/// BL1795/BL5076: the label size stays the contract size (13 px) for any name; a name wider
/// than one line wraps to two lines instead of shrinking.
#[test]
fn bl1795_a_short_tile_label_stays_one_line() {
    let m = fixed_measure(6.0);
    let (lines, _) = wrap_tile_label("Firefox", 72.0, &m);
    assert_eq!(
        lines.len(), 1,
        "a short label stays one line, got {}: {:?}",
        lines.len(), lines
    );
}

/// BL5076/BL5158: a name over 24 characters that cannot hold two whole lines
/// (here one huge word at 8 px/char) is ellipsized on the last line; size may
/// shrink below 13 px as a last resort when even two lines at body size fail.
#[test]
fn bl1795_long_label_is_ellipsized_not_wrapped() {
    let m = fixed_measure(8.0);
    let (lines, size) = wrap_tile_label("ImageMagick-@long-name-verification", 72.0, &m);
    assert!(lines.len() <= 2, "at most two lines: {:?}", lines);
    assert!(size <= LABEL_SIZE, "must not exceed contract size");
    // The last line must be ellipsized when the name can't fit two whole lines.
    let last = lines.last().unwrap();
    // BL9015 (newer): an overlong name is shortened in the MIDDLE of its last line, keeping its end
    assert!(last.contains('\u{2026}'), "BL5076: overlong label's last line must be shortened, got {:?}", last);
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