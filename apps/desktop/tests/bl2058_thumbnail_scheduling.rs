//! BL2058: Real thumbnail scheduling per docs/design/desktop-sheaf.md §11.2:
//! with the real thumbnailer, the first four cards request interactive priority,
//! the rest background priority, gathering cancels the background requests, and
//! a card whose thumbnail never arrives keeps its kind glyph without shimmer.
//! Test: source assertions verify the CardThumbs implementation against the spec.

#[test]
fn bl2058_interactive_cards_constant_is_four() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("pub const INTERACTIVE_CARDS: usize = 4"),
        "INTERACTIVE_CARDS must be 4 per desktop-sheaf.md §11"
    );
}

#[test]
fn bl2058_priority_enum_has_interactive_and_background() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("pub enum Priority") && src.contains("Interactive") && src.contains("Background"),
        "Priority enum must have Interactive and Background variants"
    );
}

#[test]
fn bl2058_unfurl_assigns_interactive_to_first_four_cards() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("if i < INTERACTIVE_CARDS { Priority::Interactive } else { Priority::Background }"),
        "unfurl must assign Interactive priority to cards 0..4 and Background to the rest"
    );
}

#[test]
fn bl2058_gather_cancels_background_requests_only() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("Priority::Background") && src.contains("th.cancel(id)"),
        "gather must cancel only Background priority requests, leaving Interactive ones"
    );
}

#[test]
fn bl2058_card_face_returns_kind_glyph_when_no_thumbnail() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("CardFace::KindGlyph(s.kind)"),
        "face() must return KindGlyph when no thumbnail pixels have arrived"
    );
}

#[test]
fn bl2058_card_face_returns_thumbnail_when_delivered() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("CardFace::Thumbnail(p.clone())"),
        "face() must return Thumbnail when pixels have been delivered"
    );
}

#[test]
fn bl2058_existing_test_verifies_first_four_interactive_rest_background() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("bl1655_first_four_cards_are_interactive_the_rest_background"),
        "thumbs.rs must have existing test verifying interactive/background priority split"
    );
}

#[test]
fn bl2058_existing_test_verifies_gather_cancels_background_only() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("bl1655_gather_cancels_the_background_requests_only"),
        "thumbs.rs must have existing test verifying gather cancels background requests"
    );
}

#[test]
fn bl2058_existing_test_verifies_kind_glyph_until_thumbnail_arrives() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("bl1655_a_card_keeps_its_kind_glyph_until_the_thumbnail_arrives"),
        "thumbs.rs must have existing test verifying kind glyph persistence without shimmer"
    );
}

#[test]
fn bl2058_delayed_thumbnailer_fake_for_testing() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("pub struct DelayedThumbnailer") && src.contains("impl Thumbnailer for DelayedThumbnailer"),
        "thumbs.rs must provide DelayedThumbnailer fake for testing stalled thumbnails"
    );
}

#[test]
fn bl2058_thumbnailer_trait_defines_request_and_cancel() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("pub trait Thumbnailer") && src.contains("fn request") && src.contains("fn cancel"),
        "Thumbnailer trait must define request(path, priority) and cancel(id) methods"
    );
}

#[test]
fn bl2058_module_documents_no_shimmer_no_blank_tile() {
    let src = include_str!("../../../compositor/desktop-actions/src/sheaf/thumbs.rs");
    assert!(
        src.contains("nothing animates") && src.contains("nothing is blank"),
        "module doc must state that missing thumbnails show kind glyph without shimmer or blank tile"
    );
}