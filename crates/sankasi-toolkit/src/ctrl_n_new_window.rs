//! BL3412: Ctrl+N opens new window in every app with correct initial state.
//!
//! Files opens new window at home directory; Text Editor opens untitled
//! document; Terminal opens new terminal window; Calendar opens new event
//! editor; Music opens new playlist window. Window enters at slow token
//! (360 ms) per look-and-feel.md §9.

/// BL3412: window open animation duration (`slow` token per look-and-feel.md §9).
pub const NEW_WINDOW_ANIM_MS: u128 = 360;

/// BL3412: keyboard shortcut string for display in menus and help.
pub const SHORTCUT_LABEL: &str = "Ctrl+N";

/// BL3412: key code for 'N' used in shortcut matching.
pub const KEY_N: u32 = 46;

/// BL3412: apps that support Ctrl+N new-window shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppId {
    /// Files: new window at home directory.
    Files,
    /// Text Editor: new untitled document.
    TextEditor,
    /// Terminal: new terminal window.
    Terminal,
    /// Calendar: new event editor.
    Calendar,
    /// Music: new playlist window.
    Music,
}

/// BL3412: initial state for a new window opened via Ctrl+N.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewWindowState {
    /// The app this window belongs to.
    pub app: AppId,
    /// Initial path or resource to open (app-specific).
    pub initial_resource: String,
    /// Whether the window starts in edit/create mode.
    pub edit_mode: bool,
}

impl NewWindowState {
    /// Create the initial state for a Ctrl+N new window in the given app.
    pub fn for_app(app: AppId) -> Self {
        match app {
            AppId::Files => Self {
                app,
                initial_resource: dirs_or_home(),
                edit_mode: false,
            },
            AppId::TextEditor => Self {
                app,
                initial_resource: String::new(), // untitled
                edit_mode: true,
            },
            AppId::Terminal => Self {
                app,
                initial_resource: dirs_or_home(),
                edit_mode: false,
            },
            AppId::Calendar => Self {
                app,
                initial_resource: "new-event".to_string(),
                edit_mode: true,
            },
            AppId::Music => Self {
                app,
                initial_resource: "new-playlist".to_string(),
                edit_mode: true,
            },
        }
    }
}

/// Return the user's home directory as a string, falling back to "/".
fn dirs_or_home() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/".to_string())
}

/// BL3412: check whether a key event matches the Ctrl+N shortcut.
/// `key` is the scancode/keycode, `ctrl` indicates the Control modifier.
pub fn matches_ctrl_n(key: u32, ctrl: bool) -> bool {
    ctrl && key == KEY_N
}

// ---------------------------------------------------------------------------
// BL3412 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3412_tests {
    use super::*;

    /// BL3412: new window animation uses slow token (360 ms).
    #[test]
    fn bl3412_anim_ms_is_slow_token() {
        assert_eq!(
            NEW_WINDOW_ANIM_MS, 360,
            "BL3412: window open must use slow token (360 ms)"
        );
    }

    /// BL3412: shortcut label is "Ctrl+N".
    #[test]
    fn bl3412_shortcut_label() {
        assert_eq!(SHORTCUT_LABEL, "Ctrl+N", "BL3412: label must be Ctrl+N");
    }

    /// BL3412: Files new window opens at home directory.
    #[test]
    fn bl3412_files_opens_at_home() {
        let state = NewWindowState::for_app(AppId::Files);
        assert_eq!(state.app, AppId::Files);
        assert!(
            !state.initial_resource.is_empty(),
            "BL3412: Files must have a non-empty initial path"
        );
        assert!(!state.edit_mode, "BL3412: Files must not start in edit mode");
    }

    /// BL3412: Text Editor new window opens untitled document.
    #[test]
    fn bl3412_text_editor_opens_untitled() {
        let state = NewWindowState::for_app(AppId::TextEditor);
        assert_eq!(state.app, AppId::TextEditor);
        assert!(
            state.initial_resource.is_empty(),
            "BL3412: Text Editor must open untitled (empty resource)"
        );
        assert!(state.edit_mode, "BL3412: Text Editor must start in edit mode");
    }

    /// BL3412: Terminal new window opens at home directory.
    #[test]
    fn bl3412_terminal_opens_at_home() {
        let state = NewWindowState::for_app(AppId::Terminal);
        assert_eq!(state.app, AppId::Terminal);
        assert!(
            !state.initial_resource.is_empty(),
            "BL3412: Terminal must have a non-empty initial path"
        );
        assert!(!state.edit_mode, "BL3412: Terminal must not start in edit mode");
    }

    /// BL3412: Calendar new window opens new event editor.
    #[test]
    fn bl3412_calendar_opens_new_event() {
        let state = NewWindowState::for_app(AppId::Calendar);
        assert_eq!(state.app, AppId::Calendar);
        assert_eq!(
            state.initial_resource, "new-event",
            "BL3412: Calendar must open new event editor"
        );
        assert!(state.edit_mode, "BL3412: Calendar must start in edit mode");
    }

    /// BL3412: Music new window opens new playlist.
    #[test]
    fn bl3412_music_opens_new_playlist() {
        let state = NewWindowState::for_app(AppId::Music);
        assert_eq!(state.app, AppId::Music);
        assert_eq!(
            state.initial_resource, "new-playlist",
            "BL3412: Music must open new playlist window"
        );
        assert!(state.edit_mode, "BL3412: Music must start in edit mode");
    }

    /// BL3412: matches_ctrl_n returns true for Ctrl+N.
    #[test]
    fn bl3412_matches_ctrl_n_positive() {
        assert!(matches_ctrl_n(KEY_N, true), "BL3412: Ctrl+N must match");
    }

    /// BL3412: matches_ctrl_n returns false without Ctrl modifier.
    #[test]
    fn bl3412_matches_ctrl_n_no_ctrl() {
        assert!(!matches_ctrl_n(KEY_N, false), "BL3412: N alone must not match");
    }

    /// BL3412: matches_ctrl_n returns false for wrong key with Ctrl.
    #[test]
    fn bl3412_matches_ctrl_n_wrong_key() {
        assert!(!matches_ctrl_n(30, true), "BL3412: Ctrl+A must not match");
        assert!(!matches_ctrl_n(0, true), "BL3412: Ctrl+null must not match");
    }

    /// BL3412: all five apps produce valid NewWindowState.
    #[test]
    fn bl3412_all_apps_have_valid_state() {
        for app in [AppId::Files, AppId::TextEditor, AppId::Terminal, AppId::Calendar, AppId::Music] {
            let state = NewWindowState::for_app(app);
            assert_eq!(state.app, app, "BL3412: state app must match requested app");
        }
    }

    /// BL3412: Files and Terminal share the same initial resource (home dir).
    #[test]
    fn bl3412_files_and_terminal_share_home() {
        let files = NewWindowState::for_app(AppId::Files);
        let term = NewWindowState::for_app(AppId::Terminal);
        assert_eq!(
            files.initial_resource, term.initial_resource,
            "BL3412: Files and Terminal must both open at home directory"
        );
    }
}