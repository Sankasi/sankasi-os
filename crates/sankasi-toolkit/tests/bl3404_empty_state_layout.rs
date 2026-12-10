//! BL3404: Empty states across apps share layout: centred icon 64×64 px
//! (text_tertiary), headline 20 px w600 (text_primary) 16 px below, body 13 px
//! (text_secondary) 8 px below, optional action button 36 px tall 24 px below;
//! all use slow token (360 ms) fade-in per look-and-feel.md §9. Test: source
//! assertions verify shared constants in toolkit anim.rs and their usage in
//! Files home.rs, Music ui.rs, and Photos browse.rs.

/// BL3404: anim.rs defines EMPTY_ICON_PX as 64.
#[test]
fn bl3404_empty_icon_px_is_64() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_ICON_PX: u32 = 64"),
        "anim.rs must define EMPTY_ICON_PX as 64"
    );
}

/// BL3404: anim.rs defines EMPTY_ICON_TO_HEADLINE as 16.
#[test]
fn bl3404_empty_icon_to_headline_is_16() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_ICON_TO_HEADLINE: i32 = 16"),
        "anim.rs must define EMPTY_ICON_TO_HEADLINE as 16"
    );
}

/// BL3404: anim.rs defines EMPTY_HEADLINE_PX as 20.
#[test]
fn bl3404_empty_headline_px_is_20() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_HEADLINE_PX: i32 = 20"),
        "anim.rs must define EMPTY_HEADLINE_PX as 20"
    );
}

/// BL3404: anim.rs defines EMPTY_HEADLINE_TO_BODY as 8.
#[test]
fn bl3404_empty_headline_to_body_is_8() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_HEADLINE_TO_BODY: i32 = 8"),
        "anim.rs must define EMPTY_HEADLINE_TO_BODY as 8"
    );
}

/// BL3404: anim.rs defines EMPTY_BODY_PX as 13.
#[test]
fn bl3404_empty_body_px_is_13() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_BODY_PX: i32 = 13"),
        "anim.rs must define EMPTY_BODY_PX as 13"
    );
}

/// BL3404: anim.rs defines EMPTY_BODY_TO_BUTTON as 24.
#[test]
fn bl3404_empty_body_to_button_is_24() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_BODY_TO_BUTTON: i32 = 24"),
        "anim.rs must define EMPTY_BODY_TO_BUTTON as 24"
    );
}

/// BL3404: anim.rs defines EMPTY_BUTTON_H as 36.
#[test]
fn bl3404_empty_button_h_is_36() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_BUTTON_H: i32 = 36"),
        "anim.rs must define EMPTY_BUTTON_H as 36"
    );
}

/// BL3404: anim.rs defines EMPTY_FADE_MS as 360 (slow token).
#[test]
fn bl3404_empty_fade_ms_is_360() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pub const EMPTY_FADE_MS: u128 = 360"),
        "anim.rs must define EMPTY_FADE_MS as 360"
    );
}

/// BL3404: anim.rs EMPTY_FADE_MS doc references slow token per look-and-feel §9.
#[test]
fn bl3404_empty_fade_doc_references_slow_token() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("slow") && src.contains("360 ms") && src.contains("look-and-feel"),
        "EMPTY_FADE_MS doc must reference slow token (360 ms) per look-and-feel.md §9"
    );
}

/// BL3404: anim.rs empty-state constants doc references pixel-aligned within 2 px.
#[test]
fn bl3404_constants_doc_references_pixel_alignment() {
    let src = include_str!("../src/anim.rs");
    assert!(
        src.contains("pixel-aligned") && src.contains("2 px"),
        "empty-state constants doc must reference pixel-aligned within 2 px"
    );
}

/// BL3404: Files home.rs uses EMPTY_ICON_PX constant.
#[test]
fn bl3404_files_uses_empty_icon_px() {
    let src = include_str!("../../../apps/files/src/home.rs");
    assert!(
        src.contains("EMPTY_ICON_PX"),
        "Files home.rs must use EMPTY_ICON_PX constant"
    );
}

/// BL3404: Files home.rs uses EMPTY_ICON_TO_HEADLINE constant.
#[test]
fn bl3404_files_uses_empty_icon_to_headline() {
    let src = include_str!("../../../apps/files/src/home.rs");
    assert!(
        src.contains("EMPTY_ICON_TO_HEADLINE"),
        "Files home.rs must use EMPTY_ICON_TO_HEADLINE constant"
    );
}

/// BL3404: Files home.rs uses EMPTY_HEADLINE_PX constant.
#[test]
fn bl3404_files_uses_empty_headline_px() {
    let src = include_str!("../../../apps/files/src/home.rs");
    assert!(
        src.contains("EMPTY_HEADLINE_PX"),
        "Files home.rs must use EMPTY_HEADLINE_PX constant"
    );
}

/// BL3404: Files home.rs uses EMPTY_BUTTON_H constant.
#[test]
fn bl3404_files_uses_empty_button_h() {
    let src = include_str!("../../../apps/files/src/home.rs");
    assert!(
        src.contains("EMPTY_BUTTON_H"),
        "Files home.rs must use EMPTY_BUTTON_H constant"
    );
}

/// BL3404: Music ui.rs draw_empty uses EMPTY_ICON_PX constant.
#[test]
fn bl3404_music_uses_empty_icon_px() {
    let src = include_str!("../../../apps/music/src/ui.rs");
    assert!(
        src.contains("EMPTY_ICON_PX"),
        "Music ui.rs must use EMPTY_ICON_PX constant"
    );
}

/// BL3404: Music ui.rs draw_empty uses EMPTY_BUTTON_H constant.
#[test]
fn bl3404_music_uses_empty_button_h() {
    let src = include_str!("../../../apps/music/src/ui.rs");
    assert!(
        src.contains("EMPTY_BUTTON_H"),
        "Music ui.rs must use EMPTY_BUTTON_H constant"
    );
}

/// BL3404: Music ui.rs draw_empty colours its empty-state icon. BL4748
/// replaced the hand-drawn tinted glyph (which took text_tertiary) with the
/// shared icon_tile primitive in the app icon's own rose family, so the pin
/// follows the shipped draw_empty path.
#[test]
fn bl3404_music_uses_text_tertiary_for_icon() {
    let src = include_str!("../../../apps/music/src/ui.rs");
    assert!(
        src.contains("draw_empty")
            && src.contains("IconTile::new(\"rose\", \"music\", EMPTY_ICON_PX")
            && src.contains("EMPTY_ICON_PX"),
        "Music draw_empty must draw its icon through the shared icon_tile"
    );
}

/// BL3404: Photos browse.rs draw_empty_place uses EMPTY_ICON_PX constant.
#[test]
fn bl3404_photos_uses_empty_icon_px() {
    let src = include_str!("../../../apps/photos/src/ui/browse.rs");
    assert!(
        src.contains("EMPTY_ICON_PX"),
        "Photos browse.rs must use EMPTY_ICON_PX constant"
    );
}

/// BL3404: Photos browse.rs draw_empty_place uses EMPTY_BUTTON_H constant.
#[test]
fn bl3404_photos_uses_empty_button_h() {
    let src = include_str!("../../../apps/photos/src/ui/browse.rs");
    assert!(
        src.contains("EMPTY_BUTTON_H"),
        "Photos browse.rs must use EMPTY_BUTTON_H constant"
    );
}

/// BL3404: look-and-feel.md defines slow motion as 360 ms.
#[test]
fn bl3404_look_and_feel_slow_360ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("slow") && src.contains("360 ms"),
        "look-and-feel.md must define slow motion as 360 ms"
    );
}