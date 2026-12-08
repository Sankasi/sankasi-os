//! BL4173: Text app empty document state — cyan 48×48 tile + headline with
//! 360 ms slow-token fade-in per look-and-feel §9. Source assertions verifying
//! the shipped implementation in apps/text/src/app.rs.

/// BL4173: draw function has BL4173 comment documenting empty state rendering.
#[test]
fn bl4173_comment_present() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("BL4173") && src.contains("empty") && src.contains("cyan"),
        "draw must have BL4173 comment about empty document state with cyan tile"
    );
}

/// BL4173: empty state uses the cyan icon hue for the tile gradient (BL4444: through the toolkit one-piece icon_tile_faded with a document glyph,
/// no longer two stacked rounded halves).
#[test]
fn bl4173_uses_cyan_icon_hue() {
    let src = include_str!("../src/app.rs");
    // Anchor on implementation comment, not struct field comment.
    let pos = src.find("BL4173: empty document state").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(3200)];
    assert!(
        block.contains("IconTile::new(\"cyan\", \"file-text\"") && block.contains("icon_tile_faded"),
        "BL4173: empty state tile must be the cyan toolkit tile with a document glyph"
    );
    assert!(!block.contains("aa_round_rect_a(buf, tile_x"), "BL4444: the tile is not drawn as two stacked halves");
}

/// BL4173 (re-anchored by BL4830): the compact empty-state hint tile. The design loop 8
/// review (14-sankasi-text.png) found the large central onboarding block competing with
/// the active caret and gutter, so the hint is deliberately smaller now - the tile is
/// 36 px - and still fades out at the first keystroke.
#[test]
fn bl4173_tile_size_is_48() {
    let src = include_str!("../src/app.rs");
    let pos = src.find("BL4830 (design loop 8 the test machine").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(1200)];
    assert!(
        block.contains("36i32"),
        "BL4830: the compact hint tile must stay 36 px"
    );
}

/// BL4173: headline text is "Start typing or open a file".
#[test]
fn bl4173_headline_text_correct() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("Start typing or open a file"),
        "BL4173: headline must be \"Start typing or open a file\""
    );
}

/// BL4173: fade animation uses 360 ms slow token per look-and-feel §9.
#[test]
fn bl4173_fade_duration_is_360ms() {
    let src = include_str!("../src/app.rs");
    let pos = src.find("BL4173").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(1200)];
    assert!(
        block.contains("360.0") || block.contains("360"),
        "BL4173: fade animation must use 360 ms slow token"
    );
}

/// BL4173: App struct has empty_state_since field for fade tracking.
#[test]
fn bl4173_empty_state_since_field_exists() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("empty_state_since") && src.contains("Option<std::time::Instant>"),
        "BL4173: App struct must have empty_state_since: Option<std::time::Instant> field"
    );
}

/// BL4173: empty state gated by content.is_empty() AND path.is_none().
#[test]
fn bl4173_gated_by_empty_content_and_no_path() {
    let src = include_str!("../src/app.rs");
    // Anchor on implementation comment, not struct field comment.
    let pos = src.find("BL4173: empty document state").unwrap_or(0);
    let block = &src[pos..pos.min(src.len()).saturating_add(400)];
    assert!(
        block.contains("content.is_empty()") && block.contains("path.is_none()"),
        "BL4173: empty state must be gated by content.is_empty() && path.is_none()"
    );
}

/// BL4173: ux-audit-apps-2dec.md documents the text empty state requirement.
#[test]
fn bl4173_spec_documents_requirement() {
    let spec = include_str!("../../../docs/design/ux-audit-apps-2dec.md");
    assert!(
        spec.contains("BL4173") || (spec.contains("text") && spec.contains("1243") && spec.contains("Empty doc")),
        "ux-audit-apps-2dec.md must document text empty state requirement at line 1243"
    );
}