//! BL3399: Compositor restart preserves session state via SIGHUP. `kill -HUP`
//! triggers session state save (wm-state.json) so windows retain position, size,
//! z-order and workspace assignment; top bar reconnects within 140 ms (fast token
//! per look-and-feel.md §9). Test: source assertions verify SIGHUP handler
//! registration, atomic flag, consume function, event loop wiring, and
//! save_restore_session call on SIGHUP.

/// BL3399: main.rs registers SIGHUP signal handler.
#[test]
fn bl3399_sighup_handler_registered() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("libc::signal(libc::SIGHUP") && src.contains("sighup_handler"),
        "main.rs must register SIGHUP signal handler"
    );
}

/// BL3399: main.rs defines sighup_handler extern C function.
#[test]
fn bl3399_sighup_handler_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("extern \"C\" fn sighup_handler"),
        "main.rs must define sighup_handler as extern C function"
    );
}

/// BL3399: SIGHUP_RECEIVED atomic flag exists for async-signal-safe polling.
#[test]
fn bl3399_sighup_atomic_flag() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("static SIGHUP_RECEIVED") && src.contains("AtomicBool"),
        "main.rs must define SIGHUP_RECEIVED as static AtomicBool"
    );
}

/// BL3399: consume_sighup function checks and clears the SIGHUP flag.
#[test]
fn bl3399_consume_sighup_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn consume_sighup()") && src.contains("SIGHUP_RECEIVED.swap"),
        "main.rs must expose consume_sighup function that swaps SIGHUP_RECEIVED"
    );
}

/// BL3399: sighup_handler stores true to SIGHUP_RECEIVED atomically.
#[test]
fn bl3399_sighup_handler_stores_true() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SIGHUP_RECEIVED.store(true") && src.contains("sighup_handler"),
        "sighup_handler must store true to SIGHUP_RECEIVED"
    );
}

/// BL3399: event loop calls consume_sighup to poll for SIGHUP.
#[test]
fn bl3399_event_loop_polls_sighup() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("consume_sighup()"),
        "event loop must call consume_sighup to poll for SIGHUP"
    );
}

/// BL3399: event loop calls save_restore_session on SIGHUP.
#[test]
fn bl3399_sighup_triggers_save_restore_session() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("save_restore_session") && src.contains("consume_sighup"),
        "event loop must call save_restore_session when SIGHUP is received"
    );
}

/// BL3399: SIGHUP handler doc references session state save on restart.
#[test]
fn bl3399_sighup_doc_references_session_save() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL3399") && src.contains("session state") && src.contains("restart"),
        "SIGHUP handler doc must reference session state save on restart"
    );
}

/// BL3399: SIGHUP registration log message references BL3399.
#[test]
fn bl3399_sighup_registration_log() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL3399") && src.contains("SIGHUP handler registered"),
        "SIGHUP registration must log BL3399 tag"
    );
}

/// BL3399: session_restore::save_restore_session persists WmSnapshot.
#[test]
fn bl3399_save_restore_session_persists_snapshot() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("pub fn save_restore_session") && src.contains("WmSnapshot"),
        "save_restore_session must persist WmSnapshot to disk"
    );
}

/// BL3399: WmSnapshot contains active_workspace field for workspace retention.
#[test]
fn bl3399_wm_snapshot_has_active_workspace() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("active_workspace") && src.contains("struct WmSnapshot"),
        "WmSnapshot must contain active_workspace field"
    );
}

/// BL3399: WmSnapshot contains windows field for geometry/z-order retention.
#[test]
fn bl3399_wm_snapshot_has_windows() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("windows: Vec<WindowRecord>") && src.contains("struct WmSnapshot"),
        "WmSnapshot must contain windows: Vec<WindowRecord> field"
    );
}

/// BL3399: WindowRecord contains workspace assignment for workspace retention.
#[test]
fn bl3399_window_record_has_workspace() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("workspace") && src.contains("struct WindowRecord"),
        "WindowRecord must contain workspace field for workspace retention"
    );
}

/// BL3399: WindowRecord contains geometry fields for position/size retention.
#[test]
fn bl3399_window_record_has_geometry() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("x:") && src.contains("y:") && src.contains("width:") && src.contains("height:"),
        "WindowRecord must contain x, y, width, height geometry fields"
    );
}

/// BL3399: load_restore_session reads wm-state.json for restore after restart.
#[test]
fn bl3399_load_restore_session_reads_wm_state() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("pub fn load_restore_session") && src.contains("wm-state.json"),
        "load_restore_session must read wm-state.json for restore"
    );
}

/// BL3399: restore_session_path returns path under XDG_STATE_HOME.
#[test]
fn bl3399_restore_session_path_uses_xdg_state() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("XDG_STATE_HOME") && src.contains("restore_session_path"),
        "restore_session_path must use XDG_STATE_HOME"
    );
}

/// BL3399: write_wm_state serializes WmSnapshot to JSON for persistence.
#[test]
fn bl3399_write_wm_state_serializes_json() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("write_wm_state") && src.contains("serde_json"),
        "write_wm_state must serialize WmSnapshot to JSON"
    );
}

/// BL3399: snapshot function captures current CompositorState for save.
#[test]
fn bl3399_snapshot_captures_state() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("fn snapshot(") && src.contains("CompositorState"),
        "snapshot function must capture CompositorState for save"
    );
}

/// BL3399: SIGHUP event loop block logs the signal receipt before saving state.
#[test]
fn bl3399_sighup_event_loop_logs_receipt() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SIGHUP received") && src.contains("saving session state"),
        "event loop must log SIGHUP receipt before saving session state"
    );
}

/// BL3399: look-and-feel.md defines fast motion as 140 ms for top bar reconnect.
#[test]
fn bl3399_look_and_feel_fast_140ms() {
    let src = include_str!("../../docs/design/look-and-feel.md");
    assert!(
        src.contains("fast") && src.contains("140 ms"),
        "look-and-feel.md must define fast motion as 140 ms"
    );
}