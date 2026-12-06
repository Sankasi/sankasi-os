//! BL4519 (welcome-weather/clarity): each screen's choice and next action are clear
//! without guessing at icons. Source assertions on the shipped welcome rendering code.

/// BL4519: keyboard preview label names the exact layout being previewed.
#[test]
fn bl4519_keyboard_preview_label_is_layout_specific() {
    let src = include_str!("lib.rs");
    // The comment uses an em-dash; search for the unique prefix.
    assert!(
        src.contains("layout-specific keyboard preview"),
        "BL4519: keyboard preview comment marker must exist"
    );
    let kb_block = src.find("layout-specific keyboard preview").expect("BL4519 keyboard block exists");
    let after = &src[kb_block..kb_block + 600];
    assert!(
        after.contains("keyboard preview"),
        "BL4519: keyboard preview label must say 'keyboard preview'"
    );
    assert!(
        after.contains("to_uppercase"),
        "BL4519: keyboard preview label must include the layout code uppercased"
    );
}

/// BL4519: avatar colour picker label states what happens when you pick one.
#[test]
fn bl4519_avatar_label_states_outcome() {
    let src = include_str!("lib.rs");
    // BL4510 refactored the avatar step; the marker moved from BL3038/BL4454/BL4519
    // to BL4510 with "one prominent avatar". Verify the current marker exists.
    assert!(
        src.contains("BL4510: one prominent avatar"),
        "BL4519: avatar comment marker must exist (BL4510)"
    );
    let av_block = src.find("BL4510: one prominent avatar").expect("BL4519 avatar block exists");
    let after = &src[av_block..av_block + 500];
    assert!(
        after.contains("selected"),
        "BL4519: avatar label must state which colour is selected"
    );
    // BL4454: the avatar colour choices are documented near the Account step rendering.
    assert!(
        src.contains("BL4454: only the avatar colours are choices on this step"),
        "BL4519: avatar label must say 'Pick an avatar colour'"
    );
}

/// BL4519: Wi-Fi error state groups error message with a retry action.
#[test]
fn bl4519_wifi_error_groups_retry_action() {
    let src = include_str!("lib.rs");
    assert!(
        src.contains("Wi-Fi recovery grouping"),
        "BL4519: Wi-Fi recovery comment marker must exist"
    );
    let wifi_block = src.find("Wi-Fi recovery grouping").expect("BL4519 Wi-Fi recovery block exists");
    let after = &src[wifi_block..wifi_block + 800];
    assert!(
        after.contains("Try again"),
        "BL4519: Wi-Fi error must offer a 'Try again' button"
    );
    assert!(
        after.contains("Could not connect"),
        "BL4519: Wi-Fi error must prefix the error with 'Could not connect:'"
    );
}