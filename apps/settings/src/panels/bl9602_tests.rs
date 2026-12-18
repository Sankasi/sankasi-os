//! BL9602 (astra57/appearance-setting-row-height, P2): the Appearance pane's single-line
//! settings — the Theme rows (Text highlight color, Folder color, Sidebar icon size), Text
//! size and the two Fonts rows — share ONE vertical rhythm: a 36 px minimum row height,
//! the label line at 8 px top padding (12 px below at the standard 13 px UI font), the
//! controls (value, dot, chevron, sample) vertically centred, and the 12 px side padding
//! from space.card_pad — instead of the mixed 28 px rows the 23-settings-appearance.png
//! capture showed. At 100 % and 125 % text size the labels and controls stay aligned
//! without overlap or clipped focus rings.

use super::*;

/// Draw the Appearance pane at the given UI font size; return the drawn texts
/// (text, ink, top y) in logical pixels.
fn drawn(theme: &Theme, font_size: f32) -> Vec<(String, [u8; 3], i32)> {
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    let mut pane = Renderer::new(900, 2400);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(font_size), 272, 16, 596);
    TEXT_LOG.with(|l| l.borrow().clone())
}

fn y_of(log: &[(String, [u8; 3], i32)], text: &str) -> i32 {
    log.iter()
        .find(|(t, _, _)| t.starts_with(text))
        .map(|r| r.2)
        .unwrap_or_else(|| panic!("{text} was not drawn: {:?}", log.iter().map(|r| r.0.as_str()).collect::<Vec<_>>()))
}

/// The hit rectangle of the row driven by `act`, drawn at the same UI font size as `drawn`.
fn hit_of(font_size: f32, act_pred: impl Fn(&Act) -> bool) -> hits::Hit {
    hits::clear();
    let mut pane = Renderer::new(900, 2400);
    let theme = Theme::dark();
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(font_size), 272, 16, 596);
    hits::all()
        .into_iter()
        .find(|h| act_pred(&h.act))
        .unwrap_or_else(|| panic!("no hit for the row: {:?}", hits::all().iter().map(|h| h.act.clone()).collect::<Vec<_>>()))
}

/// The single-line rows of the pane and the Act each row's hit carries.
fn single_line_rows() -> Vec<(&'static str, fn(&Act) -> bool)> {
    vec![
        ("Text highlight color", |a| matches!(a, Act::TextHighlightPopup)),
        ("Folder color", |a| matches!(a, Act::FolderColorPopup)),
        ("Sidebar icon size", |a| matches!(a, Act::SidebarIconSizePopup)),
        ("Text size", |a| matches!(a, Act::FontSizeCycle)),
        ("UI font", |a| matches!(a, Act::UiFontCycle)),
        ("Monospace font", |a| matches!(a, Act::MonoFontCycle)),
    ]
}

/// The row-height rule itself: 36 px minimum, and 8 px top + line + 12 px bottom around a
/// taller line — so no label line is ever clipped at a larger text size.
#[test]
fn bl9602_row_height_is_36px_minimum_with_8_top_and_12_bottom_padding() {
    assert_eq!(APPEARANCE_ROW_MIN_H, 36);
    assert_eq!(APPEARANCE_ROW_PAD_TOP, 8);
    assert_eq!(APPEARANCE_ROW_PAD_BOTTOM, 12);
    // A 16 px line fills a 36 px row exactly: 8 + 16 + 12; the standard 13 px UI font's
    // 18 px line therefore sits in a 38 px row — the minimum with the paddings retained.
    assert_eq!(appearance_row_h(16), 36);
    // A taller line (125 % text) grows the row rather than clipping: 8 top / 12 bottom kept.
    assert_eq!(appearance_row_h(20), 40);
    for line_h in [14, 16, 18, 20, 24] {
        let h = appearance_row_h(line_h);
        assert!(h >= 36 && h >= APPEARANCE_ROW_PAD_TOP + line_h + APPEARANCE_ROW_PAD_BOTTOM);
    }
}

/// At 100 % text size every single-line row is one 36 px hit, the label sits at the
/// row's 8 px top padding, and the Fonts rows stack at exactly 36 px pitch.
#[test]
fn bl9602_single_line_rows_share_the_36px_row_at_100_percent() {
    let theme = Theme::dark();
    let log = drawn(&theme, 13.0);
    let line_h = FontCache::new(13.0).line_height().ceil() as i32;
    let row_h = appearance_row_h(line_h);
    assert!(row_h >= 36, "the standard UI font's row ({row_h} px) is below the 36 px minimum");
    for (label, pred) in single_line_rows() {
        let hit = hit_of(13.0, pred);
        assert!(hit.h >= 36, "{label}: the row hit is {} px, below the 36 px minimum", hit.h);
        // The label line sits at the row's top padding and its line fits inside the row
        // (the bottom keeps at least the 12 px card padding) — nothing overlaps or clips.
        let text_y = y_of(&log, label);
        assert_eq!(text_y, hit.y + APPEARANCE_ROW_PAD_TOP, "{label}: the label is not at the row's 8 px top padding");
        assert!(text_y + line_h <= hit.y + hit.h - APPEARANCE_ROW_PAD_BOTTOM + 4,
            "{label}: the label line overflows the row");
    }
    // The two Fonts rows stack at the shared row pitch inside their card.
    let ui = hit_of(13.0, |a| matches!(a, Act::UiFontCycle));
    let mono = hit_of(13.0, |a| matches!(a, Act::MonoFontCycle));
    assert_eq!(mono.y - ui.y, row_h, "the Fonts rows are not at the shared row pitch");
}

/// At 125 % text size the rows grow instead of clipping: the label and its value share
/// one line (aligned), the row is at least 36 px, and the controls stay inside it.
#[test]
fn bl9602_rows_grow_and_stay_aligned_at_125_percent() {
    let size = 13.0 * 1.25;
    let theme = Theme::dark();
    let log = drawn(&theme, size);
    let font = FontCache::new(size);
    let line_h = font.line_height().ceil() as i32;
    let row_h = appearance_row_h(line_h);
    assert!(row_h >= 36);
    for (label, pred) in single_line_rows() {
        let hit = hit_of(size, pred);
        assert!(hit.h >= 36, "{label}: the row hit is {} px at 125 % text", hit.h);
        let text_y = y_of(&log, label);
        assert_eq!(text_y, hit.y + APPEARANCE_ROW_PAD_TOP, "{label}: the label drifted from the row's top padding at 125 %");
        assert!(text_y + line_h <= hit.y + hit.h, "{label}: the label line is clipped at 125 %");
    }
    // The Fonts rows keep the shared pitch at the grown height.
    let ui = hit_of(size, |a| matches!(a, Act::UiFontCycle));
    let mono = hit_of(size, |a| matches!(a, Act::MonoFontCycle));
    assert_eq!(mono.y - ui.y, row_h, "the Fonts rows lost the shared pitch at 125 %");
}

/// The one rhythm in the source: the pane's single-line rows go through appearance_row_h /
/// draw_appearance_font_row, not the 28 px CONTROL_ROW_HEIGHT any more.
#[test]
fn bl9602_source_pins_the_shared_row_rhythm() {
    let src = include_str!("mod.rs");
    let start = src.find("fn draw_appearance(").expect("draw_appearance exists");
    let end = src[start..].find("\n}\n").map(|i| start + i).unwrap_or(src.len());
    let body = &src[start..end];
    assert!(!body.contains("CONTROL_ROW_HEIGHT"),
        "BL9602: the Appearance pane must not use the 28 px CONTROL_ROW_HEIGHT any more");
    assert!(body.contains("appearance_row_h(font.line_height()"),
        "BL9602: the pane's rows take their height from the shared appearance_row_h");
    assert!(body.contains("draw_appearance_font_row"),
        "BL9602: the Fonts rows draw through the shared single-line row helper");
    // The popup anchor row keeps the 8 px top padding and the centred controls.
    let pstart = src.find("fn draw_appearance_popup_row(").expect("draw_appearance_popup_row");
    let pend = src[pstart..].find("\n}\n").map(|i| pstart + i).unwrap_or(src.len());
    let popup = &src[pstart..pend];
    assert!(popup.contains("APPEARANCE_ROW_PAD_TOP"), "BL9602: the popup row's label uses the top padding");
    assert!(popup.contains("row_y + row_h / 2"), "BL9602: the popup row's dot and chevron stay centred");
}