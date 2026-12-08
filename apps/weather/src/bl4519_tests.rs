//! BL4519 (welcome-weather/clarity): plain location/privacy wording in Weather.
//! Source assertions on the shipped permission dialog rendering code.

/// BL4519: permission dialog heading states what happens plainly.
#[test]
fn bl4519_permission_heading_states_outcome() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("Show weather for where you are?"),
        "BL4519: permission heading must state what happens plainly"
    );
}

/// BL4519: permission dialog body is one clear sentence about privacy.
#[test]
fn bl4519_permission_body_is_plain_privacy_statement() {
    let src = include_str!("ui.rs");
    // BL4830: the body states the actual data flow precisely (no location service
    // wired; the chosen place's coordinates reach the Open-Meteo forecast service).
    assert!(
        src.contains("No location service is connected yet") && src.contains("Open-Meteo forecast service"),
        "BL4519/BL4830: permission body must state what permission enables and what the forecast service receives"
    );
    assert!(
        !src.contains("Only Weather can see it"),
        "BL4830: the absolute promise is gone"
    );
}

/// BL4519: permission buttons describe outcomes not permissions.
#[test]
fn bl4519_permission_buttons_describe_outcomes() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("\"Use my location\""),
        "BL4519: primary button must say 'Use my location' not 'Allow'"
    );
    assert!(
        src.contains("\"Pick a city\""),
        "BL4519: secondary button must say 'Pick a city' not 'Choose manually'"
    );
}