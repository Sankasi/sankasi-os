//! BL3459: Lock screen media card album art resolution handling: art scaled from source to
//! 128×128 px display size using Lanczos resampling; aspect ratio preserved with letterbox
//! fill colour `surface_glass_dark` (per lock-screen.md §4); missing art shows generic music
//! note glyph at same size; art loads asynchronously without blocking card appearance.

/// BL3459: COVER constant is 128.0 (128×128 logical pixels display size).
#[test]
fn bl3459_cover_size_is_128() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("pub const COVER: f32 = 128.0"),
        "BL3459: COVER must be 128.0 for 128×128 display size"
    );
}

/// BL3459: LANCZOS_RADIUS constant exists with standard value 3.
#[test]
fn bl3459_lanczos_radius_is_3() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("pub const LANCZOS_RADIUS: u32 = 3"),
        "BL3459: LANCZOS_RADIUS must be 3 (standard Lanczos filter radius)"
    );
}

/// BL3459: LETTERBOX_FILL_TOKEN references surface_glass_dark per lock-screen.md §4.
#[test]
fn bl3459_letterbox_fill_token_is_surface_glass_dark() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("pub const LETTERBOX_FILL_TOKEN: &str = \"surface_glass_dark\""),
        "BL3459: LETTERBOX_FILL_TOKEN must be surface_glass_dark"
    );
}

/// BL3459: cover art documentation references Lanczos resampling.
#[test]
fn bl3459_cover_doc_references_lanczos() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("Lanczos resampling"),
        "BL3459: COVER documentation must reference Lanczos resampling"
    );
}

/// BL3459: cover art documentation references letterbox fill.
#[test]
fn bl3459_cover_doc_references_letterbox() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("letterbox fill"),
        "BL3459: COVER documentation must reference letterbox fill"
    );
}

/// BL3459: cover art documentation references lock-screen.md §4.
#[test]
fn bl3459_cover_doc_references_lock_screen_spec() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("lock-screen.md §4"),
        "BL3459: COVER documentation must reference lock-screen.md §4"
    );
}

/// BL3459: cover art documentation mentions async loading.
#[test]
fn bl3459_cover_doc_references_async_loading() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("asynchronously"),
        "BL3459: COVER documentation must mention asynchronous loading"
    );
}

/// BL3459: cover art documentation mentions missing art glyph fallback.
#[test]
fn bl3459_cover_doc_references_missing_art_glyph() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("music note glyph") || src.contains("generic") && src.contains("glyph"),
        "BL3459: COVER documentation must mention missing art glyph fallback"
    );
}

/// BL3459: Media struct cover field uses COVER constant for sizing.
#[test]
fn bl3459_media_cover_uses_cover_constant() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("COVER * k, COVER * k"),
        "BL3459: Media cover rect must use COVER constant for both dimensions"
    );
}

/// BL3459: the text sits under the cover art, which is the card's first thing, centred, COVER (128 px) square. BL3455's follow-up laid the card out
/// per docs/design/maps-greeter-lockcard.md 3.2 as one centred column (cover, 8 px, title, 4 px, artist, 4 px, bar, 8 px, buttons), replacing
/// the text-beside-the-cover layout this test used to pin.
#[test]
fn bl3459_layout_text_positioned_after_cover() {
    let src = include_str!("../src/shell/lock_extras_paint.rs");
    assert!(
        src.contains("let cover_rect = (cx - COVER * k / 2.0, y0, COVER * k, COVER * k);"),
        "BL3459: the cover is centred at the top of the card and COVER square"
    );
    assert!(
        src.contains("let title_top = y0 + (COVER + 8.0) * k;"),
        "BL3459: the title starts 8 px under the COVER-high cover"
    );
}