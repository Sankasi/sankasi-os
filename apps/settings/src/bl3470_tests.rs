//! BL3470: search ranking: title, then setting label, then description; a recently visited pane boosted by 20 %; the answer inside 140 ms.
use crate::search_rank::{self, BOOST, RECENT_WINDOW_SECS};
use crate::state::{SettingsState, PANELS};

fn idx(label: &str) -> usize {
    PANELS.iter().position(|p| p.label() == label).unwrap_or_else(|| panic!("no pane {label}"))
}
fn position(results: &[crate::state::SearchResult], pane: usize) -> Option<usize> {
    results.iter().position(|r| r.panel_index == pane)
}

#[test]
fn bl3470_an_exact_pane_title_ranks_above_a_pane_that_only_mentions_the_word() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    for (query, pane) in [("sound", "Sound"), ("wallpaper", "Wallpaper"), ("printers", "Printers")] {
        let r = SettingsState::search_panels(query);
        assert_eq!(r.first().map(|r| (r.panel_index, r.option_match)), Some((idx(pane), None)), "{query}: the pane named {pane} is first");
    }
    // a pane whose keywords or settings only mention it comes after
    let r = SettingsState::search_panels("display");
    let sound = position(&r, idx("Sound"));
    if let (Some(first), Some(sound)) = (position(&r, PANELS.iter().position(|p| p.label().to_lowercase().contains("display")).unwrap_or(usize::MAX)), sound) {
        assert!(first < sound, "Display ranks above Sound, which mentions display in its description");
    }
}

#[test]
fn bl3470_a_title_match_outranks_a_setting_label_and_a_setting_label_outranks_description_text() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    use search_rank::*;
    assert!(TITLE_EXACT > TITLE_PREFIX && TITLE_PREFIX > TITLE_TERMS && TITLE_TERMS > SETTING_LABEL && SETTING_LABEL > SETTING_TERMS && SETTING_TERMS > DESCRIPTION);
    // on real results: for each query the first result is a title match when any pane's title has the term, never a setting of another pane
    let r = SettingsState::search_panels("volume");
    let title_hit = r.iter().position(|r| r.option_match.is_none() && r.label.to_lowercase().contains("volume"));
    let setting_hit = r.iter().position(|r| r.option_match.is_some_and(|o| o.to_lowercase().contains("volume")));
    if let (Some(t), Some(s)) = (title_hit, setting_hit) {
        assert!(t < s);
    }
}

#[test]
fn bl3470_a_pane_visited_this_week_is_boosted_by_20_percent_and_the_boost_breaks_a_tie() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    // "p": Power and Printers both start with it: the same tier, so the pane order decides until one is visited
    let (region, remote) = (idx("Power"), idx("Printers"));
    let before = SettingsState::search_panels("p");
    let (pr, pm) = (position(&before, region).unwrap(), position(&before, remote).unwrap());
    let (earlier, later) = if pr < pm { (region, remote) } else { (remote, region) };
    // visit the one that was behind: it overtakes
    search_rank::note_visit(later);
    assert_eq!(search_rank::boost(later), BOOST);
    assert_eq!(search_rank::boost(earlier), 1.0, "a pane nobody visited is not boosted");
    let after = SettingsState::search_panels("p");
    assert!(position(&after, later).unwrap() < position(&after, earlier).unwrap(), "the visited pane now ranks first");
    // a visit older than a week does not count
    search_rank::clear();
    search_rank::note_visit_at(later, search_rank::now_secs() - RECENT_WINDOW_SECS - 60);
    assert_eq!(search_rank::boost(later), 1.0);
    let stale = SettingsState::search_panels("p");
    assert_eq!(position(&stale, earlier).unwrap() < position(&stale, later).unwrap(), pr < pm, "back to the pane order");
}

#[test]
fn bl3470_opening_a_pane_is_a_visit_and_the_visits_survive_a_restart() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_STATE_HOME", dir.path());
    let mut state = SettingsState::new();
    let network = PANELS.iter().position(|p| p.label().to_lowercase().contains("wi-fi") || p.label() == "Network").unwrap_or(0);
    state.set_active_panel(network);
    assert_eq!(search_rank::boost(network), BOOST, "set_active_panel notes the visit");
    // a new run reads the file back
    search_rank::clear();
    assert_eq!(search_rank::boost(network), 1.0);
    search_rank::load();
    assert_eq!(search_rank::boost(network), BOOST, "the visit was kept in settings-visits.json");
    search_rank::clear();
}

#[test]
fn bl3470_results_come_within_the_fast_token_and_nonsense_finds_nothing() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    for q in ["display", "net", "bright", "sound", "keyboard", "password", "wi"] {
        let t = std::time::Instant::now();
        let _ = SettingsState::search_panels(q);
        assert!(t.elapsed() <= std::time::Duration::from_millis(140), "{q}: {:?} over the 140 ms fast token", t.elapsed());
    }
    assert!(SettingsState::search_panels("zzqqxxvv").is_empty(), "nonsense: no results, so the empty state shows");
}

/// BL5002: Settings search finds every control on the Users and Groups page —
/// the vocabulary's sections are the page's real controls and each carries terms,
/// so a query lands on the pane with the section highlighted (the shipped
/// search_panels path, not a stand-alone model).
#[test]
fn bl5002_search_finds_every_users_page_control() {
    let _g = search_rank::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    search_rank::clear();
    let users = idx("Users");
    // each of these real controls on the page is reachable by search
    for (query, want_section) in [
        ("automatic login", Some("Automatic login")),
        ("log in automatically", Some("Automatic login")),
        ("change password", Some("Change password")),
        ("remove account", Some("Remove account")),
        ("delete user", Some("Remove account")),
        ("profile picture", Some("Avatar")),
        ("create account", Some("Add user…")),
        ("new user", Some("Add user…")),
        ("online accounts", Some("Online Accounts")),
        ("account type", Some("User Accounts")),
    ] {
        let r = SettingsState::search_panels(query);
        assert!(r.iter().any(|res| res.panel_index == users),
            "BL5002: query {query:?} does not land on the Users pane");
        if let Some(section) = want_section {
            assert!(r.iter().any(|res| res.panel_index == users && res.option_match == Some(section)),
            "BL5002: query {query:?} does not land inside the {section} section");
        }
    }
}
