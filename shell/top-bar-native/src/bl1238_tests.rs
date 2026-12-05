/// BL1238: Launcher app icons must be 32 px and long app names must wrap or
/// ellipsize cleanly within the 584 px popup width. Headless tests verify
/// the ICON_PX constant, label wrapping/ellipsizing behaviour, and popup
/// width against spec §2.2.
use super::*;

#[test]
fn bl1238_launcher_icon_size_is_32px() {
    assert_eq!(ICON_PX, 32.0,
        "BL1238: ICON_PX must be exactly 32 px per spec §2.2, got {}", ICON_PX);
}

#[test]
fn bl1238_launcher_popup_width_is_584px() {
    use crate::popup::PopupKind;
    assert_eq!(PopupKind::Launcher.width(), 584,
        "BL1238: launcher popup width must be 584 px per spec §2.2");
}

#[test]
fn bl1238_long_label_wraps_to_two_lines_within_tile_width() {
    // A realistically long app name must wrap into at most 2 lines,
    // each fitting within the tile width (72 px minus padding).
    let (_, tile_w, _) = columns(584.0);
    let max_label_w = tile_w - 4.0; // small inset for visual breathing room

    let measure = |text: &str| -> f32 { text.len() as f32 * 6.5 };
    let long_name = "Sankasi Document Editor";
    let lines = wrap_label(long_name, max_label_w, 2, &measure);

    assert!(lines.len() <= 2,
        "BL1238: long label '{}' must wrap to ≤2 lines, got {} lines: {:?}",
        long_name, lines.len(), lines);
    for line in &lines {
        let w = measure(line);
        assert!(w <= max_label_w + 1.0,
            "BL1238: wrapped line '{}' width {} must fit within tile label area {}",
            line, w, max_label_w);
    }
}

#[test]
fn bl1238_very_long_single_word_ellipsizes_within_tile() {
    // A single word wider than the tile must be ellipsized, not overflow.
    let (_, tile_w, _) = columns(584.0);
    let max_label_w = tile_w - 4.0;

    let measure = |text: &str| -> f32 { text.len() as f32 * 6.5 };
    let long_word = "Superlongapplicationname";
    let result = ellipsize(long_word, max_label_w, &measure);

    let result_w = measure(&result);
    assert!(result_w <= max_label_w + 1.0,
        "BL1238: ellipsized label '{}' width {} must fit within tile label area {}",
        result, result_w, max_label_w);
    assert!(result.ends_with('…') || result.len() < long_word.len(),
        "BL1238: overlong single word must be truncated or ellipsized, got '{}'",
        result);
}

#[test]
fn bl1238_adaptive_wrap_fits_within_tile_at_all_label_sizes() {
    // wrap_label_adaptive tries progressively smaller font sizes to fit
    // a two-line wrap; verify every returned line fits the tile width.
    let (_, tile_w, _) = columns(584.0);
    let max_label_w = tile_w - 4.0;

    let measure = |size: f32, text: &str| -> f32 {
        text.len() as f32 * size * 0.5
    };

    for name in [
        "Files",
        "Terminal",
        "Sankasi Document Editor",
        "GNOME System Monitor",
        "LibreOffice Writer Application",
    ] {
        let (lines, _size) = wrap_label_adaptive(name, max_label_w, &measure);
        assert!(!lines.is_empty(),
            "BL1238: adaptive wrap must produce at least one line for '{}'", name);
        assert!(lines.len() <= 2,
            "BL1238: adaptive wrap for '{}' must produce ≤2 lines, got {}: {:?}",
            name, lines.len(), lines);
        for line in &lines {
            let w = measure(LABEL_SIZES[LABEL_SIZES.len() - 1], line);
            assert!(w <= max_label_w + 1.0,
                "BL1238: adaptive line '{}' for '{}' exceeds tile width {}",
                line, name, max_label_w);
        }
    }
}

#[test]
fn bl1238_icon_fits_within_tile_with_label_below() {
    // The icon (32 px) plus gap plus at least one label line must fit
    // within the 88 px tile height, leaving room for the running dot.
    let min_layout = ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H;
    assert!(min_layout <= TILE_H,
        "BL1238: icon+gap+label ({}) must fit within tile height {}",
        min_layout, TILE_H);

    // With two label lines the layout must still fit.
    let two_line_layout = ICON_TOP + ICON_PX + ICON_GAP + LABEL_LINE_H * 2.0;
    assert!(two_line_layout <= TILE_H,
        "BL1238: icon+gap+2-line label ({}) must fit within tile height {}",
        two_line_layout, TILE_H);
}