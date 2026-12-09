//! BL5006 (ux/settings-polish-about): the Updates/Software-Update page polish.
//!
//! 1. An honest empty state: before a check has run this session the Status row
//!    says "Not checked yet", not the button's instruction sentence.
//! 2. One primary action per page: the Software update Check stays primary;
//!    "Open Store updates" is a secondary capsule, not a second accent button.
//! 3. Search finds every control on the page: the About and Updates vocabularies
//!    declare terms for each section, so search lands inside them.
//! 4. Footer clearance: at 1x and in a narrow pane the scroll's content bottom
//!    reaches past the last drawn row.
use super::*;

fn texts() -> Vec<String> {
    TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}

fn draw_updates(w: u32, h: u32) {
    crate::os_update::reset();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    super::draw(&mut buf, &theme, &mut font, 20, 20, w - 40);
}

/// 1: before any check has run, the Status row reads "Not checked yet" — the
/// honest empty state — and never repeats the button's instruction sentence.
#[test]
fn bl5006_the_status_row_is_honest_before_a_check_has_run() {
    draw_updates(760, 900);
    let t = texts();
    assert!(t.iter().any(|x| x == "Not checked yet"), "the idle Status row says Not checked yet: {t:?}");
    assert!(!t.iter().any(|x| x == "Check for available updates."), "the idle Status row never shows the button sentence: {t:?}");
}

/// 2: one primary action per page — "Open Store updates" is not drawn through
/// the primary accent button path; the Software update Check still is.
#[test]
fn bl5006_the_store_shortcut_is_secondary_and_the_check_stays_primary() {
    draw_updates(760, 900);
    let store = hits::all().into_iter().find(|h| h.act == Act::OpenStoreUpdates).expect("the Store shortcut");
    let _ = store;
    let prim = PRIMARY_LOG.with(|l| l.borrow().clone());
    assert!(!prim.iter().any(|(label, _)| label == "Open Store updates"), "Open Store updates is not a primary button: {prim:?}");
    assert!(prim.iter().any(|(label, _)| label == "Check for updates"), "the Software update check stays primary: {prim:?}");
}

/// 3: search finds every control on the page through the declared vocabulary.
#[test]
fn bl5006_search_finds_every_section_of_the_about_and_updates_pages() {
    for (query, want) in [
        ("hostname", "Device Name"),
        ("processor", "Hardware"),
        ("software update", "Check for Updates"),
        ("serial number", "System Report"),
        ("how often", "Automatic update checks"),
        ("not checked", "Update status"),
        ("download", "Software update"),
        ("beta", "Update channel"),
    ] {
        let results = crate::state::SettingsState::search_panels(query);
        assert!(results.iter().any(|r| r.option_match == Some(want)), "{query:?} lands in {want:?}: {results:?}");
    }
}

/// 4: the scroll reaches past the last row in a narrow pane (footer clearance).
#[test]
fn bl5006_the_content_bottom_reaches_past_the_last_control_in_a_narrow_pane() {
    draw_updates(640, 900);
    let last = hits::all().into_iter().map(|h| h.y + h.visual().h as i32).max().unwrap();
    let bottom = content_bottom();
    assert!(bottom >= last, "content_bottom {bottom} reaches past the last control bottom {last}");
}
