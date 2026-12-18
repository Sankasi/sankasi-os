//! BL10028: Settings actions use the shared semantic button widget.

#[test]
fn settings_actions_have_at_most_one_accent_default_and_sound_actions_are_push() {
    let src = include_str!("mod.rs");
    let sound = &src[src.find("let test_y = apps_y").expect("Sound action block")..];
    let sound = &sound[..sound.find("note_bottom(test_y").unwrap_or(sound.len())];
    assert!(sound.contains("draw_button_body"), "Test Sound must use the shared grey push button");
    assert!(!sound.contains("aa_round_rect(buf"), "Sound actions must not hand-draw accent buttons");
    let defaults = src.matches("draw_button_primary").count();
    assert!(defaults <= 1, "a Settings pane must expose at most one default button, found {defaults}");
    assert!(src.contains("ButtonRole::Secondary"), "Settings actions must use shared button semantics");
}
