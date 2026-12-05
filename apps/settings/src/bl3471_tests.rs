//! BL3471: `settings://pane/<pane>[#setting-<setting>]` is an alias of the shipped `sankasi-settings://<pane>[/<section>]`.
use crate::host::link::{self, alias_of, canonical, parse, Link, LinkError};

#[test]
fn bl3471_the_alias_maps_onto_the_shipped_scheme() {
    assert_eq!(parse("settings://pane/sound").unwrap(), Link { pane: "sound".into(), section: None });
    assert_eq!(parse("settings://pane/display#setting-night-light").unwrap(), Link { pane: "display".into(), section: Some("night-light".into()) });
    assert_eq!(canonical(&parse("settings://pane/display#setting-brightness").unwrap()), "sankasi-settings://display/brightness");
    assert_eq!(parse("settings://pane/sound").unwrap(), parse("sankasi-settings://sound").unwrap(), "the same place");
    assert_eq!(parse("settings://pane/display#setting-brightness").unwrap(), parse("sankasi-settings://display/brightness").unwrap());
}

#[test]
fn bl3471_a_bad_alias_is_refused_with_a_named_error() {
    assert!(matches!(parse("settings://pane/"), Err(LinkError::Malformed(_))), "no pane");
    assert!(matches!(parse("settings://pane/Sound"), Err(LinkError::Malformed(_))), "not a slug");
    assert!(matches!(parse("settings://pane/sound#frob"), Err(LinkError::Malformed(_))), "the fragment is #setting-<name>");
    assert!(matches!(parse("settings://pane/sound#setting-"), Err(LinkError::Malformed(_))), "an empty setting");
    assert!(matches!(parse("settings://pane/../etc/passwd"), Err(LinkError::ArbitraryContent(_))), "no traversal");
    assert!(matches!(parse("settings://pane/sound?x=1"), Err(LinkError::ArbitraryContent(_))), "no query");
    assert!(matches!(parse("settings://file/etc"), Err(LinkError::ArbitraryContent(_))), "only panes are addressed");
}

#[test]
fn bl3471_the_copy_link_form_parses_back_to_the_place_it_names() {
    let s = alias_of("display", Some("Night Light"));
    assert_eq!(s, "settings://pane/display#setting-night-light");
    assert_eq!(parse(&s).unwrap(), Link { pane: "display".into(), section: Some("night-light".into()) });
    assert_eq!(alias_of("sound", None), "settings://pane/sound");
}

#[test]
fn bl3471_the_desktop_opener_runs_settings_with_either_form_and_both_schemes_are_registered() {
    let args: Vec<String> = ["sankasi-settings", "settings://pane/sound"].iter().map(|s| s.to_string()).collect();
    assert_eq!(link::url_of(&args).as_deref(), Some("settings://pane/sound"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sankasi-settings.desktop");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.lines().any(|l| l.starts_with("MimeType=") && l.contains("x-scheme-handler/settings;") && l.contains("x-scheme-handler/sankasi-settings;")));
    let defaults = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../text/mimeapps.list")).unwrap();
    assert!(defaults.contains("x-scheme-handler/settings=sankasi-settings.desktop") && defaults.contains("x-scheme-handler/sankasi-settings=sankasi-settings.desktop"));
}

#[test]
fn bl3471_an_invalid_settings_uri_is_an_error_and_a_valid_alias_opens_its_pane() {
    let set = crate::host::sidebar::runtime_set();
    let bad: Vec<String> = ["sankasi-settings", "settings://nothing"].iter().map(|s| s.to_string()).collect();
    assert_eq!(link::url_of(&bad).as_deref(), Some("settings://nothing"), "a settings:// argument is the opener's link even when it is wrong");
    assert!(matches!(link::cli_in(set, &bad), Some(Err(_))), "so it is reported, not a silent start");
    let junk: Vec<String> = ["sankasi-settings", "settings://pane/does-not-exist"].iter().map(|s| s.to_string()).collect();
    assert!(matches!(link::cli_in(set, &junk), Some(Err(LinkError::PaneNotInstalled { .. }))), "an unknown pane is a named error");
    let good: Vec<String> = ["sankasi-settings", "settings://pane/sound"].iter().map(|s| s.to_string()).collect();
    match link::cli_in(set, &good) {
        Some(Ok(t)) => assert_eq!(t.pane, "sound"),
        other => panic!("the alias opens the Sound pane: {other:?}"),
    }
}

#[test]
fn bl3473_copy_link_on_a_search_result_makes_a_link_that_opens_that_setting() {
    use crate::panels::hits::{self, Act};
    use crate::state::{SettingsState, PANELS};
    let results = SettingsState::search_panels("mute");
    let hit = results.iter().find(|r| r.option_match.is_some()).expect("a Mute setting");
    let link = link::search_result_link(hit.panel_index, hit.option_match).unwrap();
    assert!(link.starts_with("settings://pane/") && link.contains("#setting-"), "{link}");
    // the click copies it
    let said = hits::perform(&Act::CopySearchLink(hit.panel_index, hit.option_match)).unwrap();
    assert_eq!(said, format!("copied {link}"));
    assert!(crate::panels::search_link_check(hit.panel_index, hit.option_match, std::time::Instant::now()), "the checkmark shows");
    assert!(!crate::panels::search_link_check(hit.panel_index, hit.option_match, std::time::Instant::now() + std::time::Duration::from_secs(3)), "and goes");
    assert!(!crate::panels::search_link_check(hit.panel_index, None, std::time::Instant::now()), "only on its own row");
    // pasting it (xdg-open) opens Settings on that pane with that setting highlighted
    let mut state = SettingsState::new();
    let args: Vec<String> = ["sankasi-settings", link.as_str()].iter().map(|s| s.to_string()).collect();
    let set = crate::host::sidebar::runtime_set();
    match link::cli_in(set, &args) {
        Some(Ok(_)) => link::open_in_set(set, &mut state, link::url_of(&args).as_ref().unwrap()).unwrap(),
        other => panic!("the copied link opens: {other:?}"),
    };
    assert_eq!(PANELS[state.active_panel_index()].label(), PANELS[hit.panel_index].label());
    assert_eq!(state.highlight_option(), hit.option_match, "the setting is the one highlighted");
}
