//! BL3132: Music "New Playlist" sheet uses material.sheet (depth-text-glass-rev1.md §2.1)
//! with 360 ms slow slide-up (look-and-feel.md §9); name field auto-focuses; Enter commits
//! and adds the playlist to the sidebar with geometry.quick reorder animation (fluid.md Appendix B).

/// BL3132: MusicUi has new_playlist_name field for the sheet state.
#[test]
fn bl3132_music_ui_has_new_playlist_name_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub new_playlist_name: Option<String>"),
        "BL3132: MusicUi must have new_playlist_name: Option<String> field"
    );
}

/// BL3132: MusicUi has new_playlist_anim_start field for slide-up timing.
#[test]
fn bl3132_music_ui_has_anim_start_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub new_playlist_anim_start: Option<u64>"),
        "BL3132: MusicUi must have new_playlist_anim_start: Option<u64> field"
    );
}

/// BL3132: NEW_PLAYLIST_SHEET_MS is 360 ms (slow token per look-and-feel.md §9).
#[test]
fn bl3132_sheet_duration_is_360ms_slow_token() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const NEW_PLAYLIST_SHEET_MS: u64 = 360"),
        "BL3132: NEW_PLAYLIST_SHEET_MS must be 360 ms (slow token)"
    );
}

/// BL3132: new_playlist_sheet_progress uses standard ease-out curve.
#[test]
fn bl3132_sheet_progress_uses_standard_ease_out() {
    let src = include_str!("../src/ui.rs");
    let start = src.find("pub fn new_playlist_sheet_progress").expect("function must exist");
    let end = src[start..].find("\n}").map(|e| start + e + 1).unwrap_or(src.len());
    let body = &src[start..end];
    assert!(
        body.contains("(1.0 - t).powi(3)"),
        "BL3132: sheet progress must use standard ease-out: 1 - (1-t)^3"
    );
}

/// BL3132: sheet drawing renders "New Playlist" title and name field.
#[test]
fn bl3132_sheet_draws_title_and_name_field() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"New Playlist\"") && src.contains("sheet:name"),
        "BL3132: draw must render 'New Playlist' title and sheet:name hit target"
    );
}

/// BL3132: sheet auto-focuses the name field when animation completes.
#[test]
fn bl3132_sheet_auto_focuses_name_field() {
    let src = include_str!("../src/ui.rs");
    // Find the auto-focus block in the sheet drawing code
    assert!(
        src.contains("pending_focus = Some(\"sheet:name\".into())"),
        "BL3132: sheet must auto-focus sheet:name when animation completes"
    );
}

/// BL3132: activate handler has sheet:open to open the sheet.
#[test]
fn bl3132_activate_handles_sheet_open() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"sheet\" if rest == \"open\"") && src.contains("new_playlist_name = Some(String::new())"),
        "BL3132: activate must handle sheet:open to initialize the sheet"
    );
}

/// BL3132: activate handler has sheet:create that adds playlist and persists.
#[test]
fn bl3132_activate_handles_sheet_create() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"sheet\" if rest == \"create\"") && src.contains("self.playlists.add(trimmed)") && src.contains("playlists.save"),
        "BL3132: activate must handle sheet:create to add and persist the playlist"
    );
}

/// BL3132: key handler commits on Enter when sheet:name is focused.
#[test]
fn bl3132_enter_commits_when_name_focused() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("KEY_ENTER if fk == \"sheet:name\"") && src.contains("activate(\"sheet:create\")"),
        "BL3132: Enter key must commit the playlist when sheet:name is focused"
    );
}

/// BL3132: text_input method appends characters to new_playlist_name.
#[test]
fn bl3132_text_input_appends_to_name() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn text_input(&mut self, s: &str) -> bool") && src.contains("name.push(ch)"),
        "BL3132: text_input must append typed characters to new_playlist_name"
    );
}