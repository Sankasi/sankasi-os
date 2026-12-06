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
    assert!(
        src.contains("Your approximate location") && src.contains("stays on this device"),
        "BL4519: permission body must plainly state data stays on device"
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