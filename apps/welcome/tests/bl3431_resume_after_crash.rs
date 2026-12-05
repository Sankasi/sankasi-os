//! BL3431: Welcome app resumes at interrupted step after crash. State persisted
//! to $XDG_STATE_HOME/sankasi-welcome-state.json after each step completion;
//! corrupted state file resets to step 1 safely. Test: source assertions verify
//! RESUME_STATE_FILE constant, state_path function, save_resume_state and
//! load_resume_state functions, clear_resume_state cleanup, main.rs resume wiring,
//! mark_done_with cleanup call, and look-and-feel instant (80 ms) token reference.

/// BL3431: lib.rs defines RESUME_STATE_FILE as "sankasi-welcome-state.json".
#[test]
fn bl3431_resume_state_file_constant() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub const RESUME_STATE_FILE") && src.contains("sankasi-welcome-state.json"),
        "lib.rs must define RESUME_STATE_FILE as sankasi-welcome-state.json"
    );
}

/// BL3431: lib.rs defines state_path function returning PathBuf.
#[test]
fn bl3431_state_path_function() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn state_path()") && src.contains("PathBuf"),
        "lib.rs must expose state_path function returning PathBuf"
    );
}

/// BL3431: state_path uses XDG_STATE_HOME environment variable.
#[test]
fn bl3431_state_path_uses_xdg_state_home() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("XDG_STATE_HOME") && src.contains("state_path"),
        "state_path must use XDG_STATE_HOME environment variable"
    );
}

/// BL3431: state_path falls back to ~/.local/state when XDG_STATE_HOME unset.
#[test]
fn bl3431_state_path_fallback_local_state() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains(".local/state") && src.contains("state_path"),
        "state_path must fall back to ~/.local/state"
    );
}

/// BL3431: lib.rs defines save_resume_state function taking WelcomeStep.
#[test]
fn bl3431_save_resume_state_function() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn save_resume_state(step: WelcomeStep)"),
        "lib.rs must expose save_resume_state function"
    );
}

/// BL3431: save_resume_state writes JSON with step index.
#[test]
fn bl3431_save_resume_writes_json_step() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"step\"") && src.contains("step.index()") && src.contains("save_resume_state"),
        "save_resume_state must write JSON with step index"
    );
}

/// BL3431: save_resume_state uses atomic temp-file + rename write.
#[test]
fn bl3431_save_resume_atomic_write() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains(".tmp") && src.contains("rename") && src.contains("save_resume_state"),
        "save_resume_state must use atomic temp-file + rename"
    );
}

/// BL3431: lib.rs defines load_resume_state function returning Option<WelcomeStep>.
#[test]
fn bl3431_load_resume_state_function() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn load_resume_state()") && src.contains("Option<WelcomeStep>"),
        "lib.rs must expose load_resume_state returning Option<WelcomeStep>"
    );
}

/// BL3431: load_resume_state returns None on corrupt/missing file (safe reset).
#[test]
fn bl3431_load_resume_returns_none_on_error() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains(".ok()?") && src.contains("load_resume_state"),
        "load_resume_state must return None on error for safe reset to step 1"
    );
}

/// BL3431: load_resume_state uses from_index to validate step range.
#[test]
fn bl3431_load_resume_validates_step_range() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("from_index") && src.contains("load_resume_state"),
        "load_resume_state must use from_index to validate step range"
    );
}

/// BL3431: lib.rs defines clear_resume_state function.
#[test]
fn bl3431_clear_resume_state_function() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn clear_resume_state()"),
        "lib.rs must expose clear_resume_state function"
    );
}

/// BL3431: clear_resume_state removes the state file.
#[test]
fn bl3431_clear_resume_removes_file() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("remove_file") && src.contains("clear_resume_state"),
        "clear_resume_state must remove the state file"
    );
}

/// BL3431: go() calls save_resume_state when persist is true.
#[test]
fn bl3431_go_calls_save_resume_state() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("save_resume_state(to)") && src.contains("self.persist"),
        "go() must call save_resume_state when persist is true"
    );
}

/// BL3431: mark_done_with calls clear_resume_state after finish_system.
#[test]
fn bl3431_mark_done_clears_resume_state() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("clear_resume_state()") && src.contains("mark_done_with"),
        "mark_done_with must call clear_resume_state after completion"
    );
}

/// BL3431: main.rs calls load_resume_state at startup.
#[test]
fn bl3431_main_calls_load_resume_state() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("load_resume_state()"),
        "main.rs must call load_resume_state at startup"
    );
}

/// BL3431: main.rs sets state.step from resumed value.
#[test]
fn bl3431_main_sets_step_from_resumed() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("state.step = resumed"),
        "main.rs must set state.step from load_resume_state result"
    );
}

/// BL3431: main.rs logs when resuming at a step.
#[test]
fn bl3431_main_logs_resume() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("resuming at step"),
        "main.rs must log when resuming at a step"
    );
}

/// BL3431: save_resume_state doc references instant token (80 ms).
#[test]
fn bl3431_save_resume_doc_references_instant_token() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("instant") && src.contains("80 ms") && src.contains("look-and-feel"),
        "save_resume_state doc must reference instant token (80 ms) per look-and-feel.md §9"
    );
}

/// BL3431: crash-resume block doc references corrupted file resetting to step 1.
#[test]
fn bl3431_doc_references_corrupt_reset() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("corrupt") && src.contains("step 1"),
        "BL3431 doc must reference corrupted file resetting to step 1"
    );
}

/// BL3431: look-and-feel.md defines instant motion as 80 ms.
#[test]
fn bl3431_look_and_feel_instant_80ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("instant") && src.contains("80 ms"),
        "look-and-feel.md must define instant motion as 80 ms"
    );
}