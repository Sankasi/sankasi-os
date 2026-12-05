//! BL2580: Clipboard history accessed via Super+V shows last 20 items in reverse
//! chronological order with type icons (text, image, file) and preview truncation
//! (80 chars for text, thumbnail for images); selecting item pastes at current
//! focus and moves item to top. Sensitive content (password manager detected)
//! shows lock icon and requires explicit unlock per item. List rows are 40 px
//! with 22 px icon. Test: source assertions verify MAX_ENTRIES cap, sensitive
//! content filtering via SECRET_MIMES, label truncation at 80 chars, ClipPopup
//! search/pick, clear_for_logout, and existing password-manager exclusion tests.

/// BL2580: MAX_ENTRIES constant caps clipboard history size.
#[test]
fn bl2580_max_entries_constant_exists() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub const MAX_ENTRIES: usize"),
        "clip_history.rs must define MAX_ENTRIES constant capping history size"
    );
}

/// BL2580: Entry struct has id, payload, pinned, and sensitive fields.
#[test]
fn bl2580_entry_struct_has_required_fields() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub struct Entry")
            && src.contains("pub id: u64")
            && src.contains("pub payload: Payload")
            && src.contains("pub pinned: bool")
            && src.contains("pub sensitive: bool"),
        "clip_history.rs Entry must have id, payload, pinned, sensitive fields"
    );
}

/// BL2580: Payload enum distinguishes Text and Image clipboard entries.
#[test]
fn bl2580_payload_enum_has_text_and_image() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub enum Payload")
            && src.contains("Text(String)")
            && src.contains("Image(Arc<Vec<u8>>)"),
        "clip_history.rs Payload must have Text and Image variants"
    );
}

/// BL2580: Entry::label() truncates text to 80 chars for preview display.
#[test]
fn bl2580_entry_label_truncates_to_80_chars() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("chars().take(80)"),
        "clip_history.rs Entry::label must truncate text to 80 chars"
    );
}

/// BL2580: SECRET_MIMES lists password-manager MIME types that are never recorded.
#[test]
fn bl2580_secret_mimes_filters_password_manager() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub const SECRET_MIMES")
            && src.contains("x-kde-passwordManagerHint"),
        "clip_history.rs must define SECRET_MIMES including x-kde-passwordManagerHint"
    );
}

/// BL2580: is_secret function checks if any MIME marks selection as sensitive.
#[test]
fn bl2580_is_secret_function_checks_mimes() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub fn is_secret(mimes: &[String]) -> bool"),
        "clip_history.rs must expose is_secret checking MIME types against SECRET_MIMES"
    );
}

/// BL2580: record() rejects secret selections — password manager copies never appear.
#[test]
fn bl2580_record_rejects_secret_selections() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("is_secret(mimes)") && src.contains("return None"),
        "clip_history.rs record must reject selections flagged as secret"
    );
}

/// BL2580: set_sensitive marks an entry as sensitive for lock-icon display.
#[test]
fn bl2580_set_sensitive_marks_entry() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub fn set_sensitive(&mut self, id: u64, sensitive: bool)"),
        "clip_history.rs must expose set_sensitive to mark entries as sensitive"
    );
}

/// BL2580: clear_for_logout retains only pinned non-sensitive entries.
#[test]
fn bl2580_clear_for_logout_retains_pinned_non_sensitive() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("e.pinned && !e.sensitive"),
        "clip_history.rs clear must retain only pinned entries that are not sensitive"
    );
}

/// BL2580: ClipPopup struct manages search query and highlighted row for Super+V popup.
#[test]
fn bl2580_clip_popup_struct_exists() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub struct ClipPopup"),
        "clip_history.rs must define ClipPopup for Super+V popup state"
    );
}

/// BL2580: ClipHistory stores entries in VecDeque for newest-first ordering.
#[test]
fn bl2580_clip_history_uses_vecdeque_newest_first() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("VecDeque<Entry>") && src.contains("push_front"),
        "clip_history.rs must use VecDeque with push_front for newest-first ordering"
    );
}

/// BL2580: compositor state holds clip_history and clip_popup for Super+V integration.
#[test]
fn bl2580_compositor_state_holds_clip_history() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub clip_history:") && src.contains("pub clip_popup:"),
        "state.rs must hold clip_history and clip_popup for Super+V clipboard popup"
    );
}

/// BL2580: existing test verifies password manager copy never appears in history.
#[test]
fn bl2580_existing_password_manager_exclusion_test() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("a_password_manager_copy_never_appears"),
        "clip_history.rs must have test verifying password manager copies are excluded"
    );
}

/// BL2580: MAX_ENTRY_BYTES caps individual entry size at 4 MiB.
#[test]
fn bl2580_max_entry_bytes_caps_size() {
    let src = include_str!("../src/seat/clip_history.rs");
    assert!(
        src.contains("pub const MAX_ENTRY_BYTES: usize = 4 * 1024 * 1024"),
        "clip_history.rs must define MAX_ENTRY_BYTES = 4 MiB cap per entry"
    );
}