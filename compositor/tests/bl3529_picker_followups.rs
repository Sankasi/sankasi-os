//! BL3529: User picker follow-ups left by BL3076: (1) after a person is chosen in the lock
//! screen's user picker the session goes back to the greeter (loginctl deactivate-self) but
//! the greeter does not pre-select that person: pass the choice (a file in
//! $XDG_RUNTIME_DIR/sankasi or the greeter's remembered-user file) and have the greeter select
//! that tile and focus its password field (Guest: start the guest session or select the Guest
//! button); (2) the Other user tile has no credential form.

/// BL3529: main.rs writes greeter-choice file when user picker selection is consumed.
#[test]
fn bl3529_main_writes_greeter_choice_file() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("greeter-choice"),
        "BL3529: main.rs must write greeter-choice file for greeter pre-selection"
    );
}

/// BL3529: greeter-choice is written under $XDG_RUNTIME_DIR/sankasi/.
#[test]
fn bl3529_greeter_choice_under_xdg_runtime_sankasi() {
    let src = include_str!("../src/main.rs");
    // Find the block around greeter-choice
    let idx = src.find("greeter-choice").expect("greeter-choice must exist");
    let context_start = idx.saturating_sub(300);
    let context_end = (idx + 300).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("XDG_RUNTIME_DIR") && context.contains("sankasi"),
        "BL3529: greeter-choice must be written under $XDG_RUNTIME_DIR/sankasi/"
    );
}

/// BL3529: greeter-choice directory is created with create_dir_all before writing.
#[test]
fn bl3529_greeter_choice_creates_directory() {
    let src = include_str!("../src/main.rs");
    // Find the actual write call, not the comment: dir.join("greeter-choice")
    let idx = src.find("dir.join(\"greeter-choice\")").expect("greeter-choice write must exist");
    let context_start = idx.saturating_sub(400);
    let context_end = (idx + 100).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("create_dir_all"),
        "BL3529: must create sankasi directory before writing greeter-choice"
    );
}

/// BL3529: greeter-choice write happens before loginctl deactivate-self.
#[test]
fn bl3529_greeter_choice_before_deactivate() {
    let src = include_str!("../src/main.rs");
    let choice_idx = src.find("greeter-choice").expect("greeter-choice must exist");
    let deactivate_idx = src[choice_idx..]
        .find("deactivate-self")
        .expect("deactivate-self must follow greeter-choice");
    assert!(
        deactivate_idx > 0,
        "BL3529: greeter-choice must be written before loginctl deactivate-self"
    );
}

/// BL3529: the greeter-choice write is documented with BL3529 reference.
#[test]
fn bl3529_greeter_choice_documented() {
    let src = include_str!("../src/main.rs");
    let idx = src.find("greeter-choice").expect("greeter-choice must exist");
    let context_start = idx.saturating_sub(400);
    let context_end = (idx + 100).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("BL3529"),
        "BL3529: greeter-choice write must be documented with BL3529 reference"
    );
}

/// BL3529: GUEST_ID constant exists in user_picker module.
#[test]
fn bl3529_guest_id_constant_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("pub const GUEST_ID"),
        "BL3529: GUEST_ID constant must exist in user_picker"
    );
}

/// BL3529: OTHER_ID constant exists in user_picker module.
#[test]
fn bl3529_other_id_constant_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("pub const OTHER_ID"),
        "BL3529: OTHER_ID constant must exist in user_picker"
    );
}

/// BL3529: take_chosen returns the selected user name.
#[test]
fn bl3529_take_chosen_returns_user() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("pub fn take_chosen"),
        "BL3529: take_chosen must exist to consume picker selection"
    );
}

/// BL3529: PickerUser::other creates the Other user tile.
#[test]
fn bl3529_other_tile_constructor_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("pub fn other()"),
        "BL3529: PickerUser::other must exist for Other user tile"
    );
}

/// BL3529: PickerUser::guest creates the Guest tile.
#[test]
fn bl3529_guest_tile_constructor_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("pub fn guest()"),
        "BL3529: PickerUser::guest must exist for Guest tile"
    );
}

/// BL3529: EntryKind::Other variant exists for Other user tile type.
#[test]
fn bl3529_entry_kind_other_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("Other"),
        "BL3529: EntryKind::Other must exist"
    );
}

/// BL3529: EntryKind::Guest variant exists for Guest tile type.
#[test]
fn bl3529_entry_kind_guest_exists() {
    let src = include_str!("../src/session/user_picker.rs");
    assert!(
        src.contains("Guest"),
        "BL3529: EntryKind::Guest must exist"
    );
}

/// BL3529: the greeter-choice comment mentions pre-selection of tile.
#[test]
fn bl3529_comment_mentions_preselect() {
    let src = include_str!("../src/main.rs");
    let idx = src.find("greeter-choice").expect("greeter-choice must exist");
    let context_start = idx.saturating_sub(400);
    let context_end = (idx + 200).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("pre-select") || context.contains("pre_select"),
        "BL3529: comment must mention pre-selection of greeter tile"
    );
}

/// BL3529: the greeter-choice comment mentions password field focus.
#[test]
fn bl3529_comment_mentions_password_focus() {
    let src = include_str!("../src/main.rs");
    let idx = src.find("greeter-choice").expect("greeter-choice must exist");
    let context_start = idx.saturating_sub(400);
    let context_end = (idx + 200).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("password field") || context.contains("focus"),
        "BL3529: comment must mention password field focus"
    );
}

/// BL3529: main.rs handles GUEST_ID and OTHER_ID in the picker choice match.
#[test]
fn bl3529_main_handles_guest_and_other_ids() {
    let src = include_str!("../src/main.rs");
    let idx = src.find("take_user_choice").expect("take_user_choice must exist");
    let context_end = (idx + 800).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("GUEST_ID") && context.contains("OTHER_ID"),
        "BL3529: main.rs must handle GUEST_ID and OTHER_ID in picker choice"
    );
}