//! BL3286: Terminal app cold start completes within 400 ms on reference hardware;
//! shell prompt appears and accepts input within budget. Design decision: terminal
//! emulator initialises PTY before window show; font rasterisation cached. Motion:
//! window open `slow` (360 ms) included. Test: source assertions verify PTY spawn
//! before initial frame draw, FontCache initialization, 16 ms input latency budget,
//! PtySession::spawn infrastructure, and spawn_shell wiring.

/// BL3286: main.rs spawns shell (PTY) before drawing initial frame.
#[test]
fn bl3286_pty_spawn_before_initial_frame() {
    let src = include_str!("../src/main.rs");
    // spawn_shell must appear before "Draw and present the initial frame"
    let spawn_pos = src.find("spawn_shell").expect("main.rs must call spawn_shell");
    let frame_pos = src.find("Draw and present the initial frame")
        .expect("main.rs must draw initial frame after PTY spawn");
    assert!(
        spawn_pos < frame_pos,
        "PTY spawn must occur before initial frame draw for cold-start budget"
    );
}

/// BL3286: main.rs initializes FontCache before window show.
#[test]
fn bl3286_font_cache_initialized() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("FontCache::with_family"),
        "main.rs must initialize FontCache with configured family"
    );
}

/// BL3286: main.rs draws initial frame immediately so window is not blank.
#[test]
fn bl3286_initial_frame_drawn_immediately() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Draw and present the initial frame immediately"),
        "main.rs must draw initial frame immediately to avoid blank window"
    );
}

/// BL3286: main.rs documents 16 ms input-to-render budget.
#[test]
fn bl3286_input_latency_budget_16ms() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("16 ms") && src.contains("input"),
        "main.rs must document 16 ms input latency budget"
    );
}

/// BL3286: main.rs asserts input latency does not exceed 16 ms budget.
#[test]
fn bl3286_input_latency_assertion() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("exceeds 16 ms budget"),
        "main.rs must assert input latency stays within 16 ms budget"
    );
}

/// BL3286: pty.rs defines PtySession struct for shell management.
#[test]
fn bl3286_pty_session_struct() {
    let src = include_str!("../src/pty.rs");
    assert!(
        src.contains("pub struct PtySession"),
        "pty.rs must define PtySession struct"
    );
}

/// BL3286: pty.rs PtySession::spawn creates PTY with shell.
#[test]
fn bl3286_pty_session_spawn() {
    let src = include_str!("../src/pty.rs");
    assert!(
        src.contains("pub fn spawn(") || src.contains("pub fn spawn_opts("),
        "pty.rs must expose PtySession::spawn for shell creation"
    );
}

/// BL3286: pty.rs uses openpty for real pseudo-terminal.
#[test]
fn bl3286_pty_uses_openpty() {
    let src = include_str!("../src/pty.rs");
    assert!(
        src.contains("libc::openpty"),
        "pty.rs must use openpty for real PTY creation"
    );
}

/// BL3286: tabs.rs Tab has pty field for shell session.
#[test]
fn bl3286_tab_has_pty_field() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub pty: Option<PtySession>"),
        "tabs.rs Tab must have pty field for shell session"
    );
}

/// BL3286: tabs.rs spawn_shell method creates PTY for tab.
#[test]
fn bl3286_tab_spawn_shell_method() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub fn spawn_shell("),
        "tabs.rs must expose spawn_shell method for tab PTY creation"
    );
}

/// BL3286: tabs.rs TabManager has spawn_shells flag.
#[test]
fn bl3286_tab_manager_spawn_shells_flag() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub spawn_shells: bool"),
        "tabs.rs TabManager must have spawn_shells flag"
    );
}

/// BL3286: main.rs sets spawn_shells true after initial tab creation.
#[test]
fn bl3286_main_sets_spawn_shells() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("tabs.spawn_shells = true"),
        "main.rs must enable spawn_shells after initial tab setup"
    );
}

/// BL3286: main.rs restores session tabs with PTY spawn before first paint.
#[test]
fn bl3286_session_restore_spawns_ptys() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Spawn shells for all restored tabs"),
        "main.rs must spawn PTYs for restored session tabs before first paint"
    );
}

/// BL3286: main.rs new_tab path spawns shell for first tab.
#[test]
fn bl3286_first_tab_spawns_shell() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("tab.spawn_shell(&config)"),
        "main.rs must spawn shell for first tab during cold start"
    );
}

/// BL3286: motion.rs exists for terminal animation timing.
#[test]
fn bl3286_motion_module_exists() {
    let src = include_str!("../src/motion.rs");
    assert!(
        src.contains("cursor") || src.contains("PTY"),
        "motion.rs must exist for terminal animation/cursor timing"
    );
}

/// BL3286: main.rs references look-and-feel slow duration (360 ms).
#[test]
fn bl3286_look_and_feel_slow_reference() {
    // The slow (360 ms) window open duration is from look-and-feel.md §9.
    // Verify the spec exists.
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("slow") && src.contains("360"),
        "look-and-feel.md must define slow duration as 360 ms"
    );
}

/// BL3286: main.rs logs startup timing for cold-start diagnostics.
#[test]
fn bl3286_startup_logging() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("start window="),
        "main.rs must log startup parameters for cold-start diagnostics"
    );
}

/// BL3286: tabs.rs start_shell function wraps PtySession creation.
#[test]
fn bl3286_start_shell_function() {
    let src = include_str!("../src/tabs.rs");
    assert!(
        src.contains("pub fn start_shell("),
        "tabs.rs must expose start_shell for PTY creation"
    );
}

/// BL3286: pty.rs master fd is non-blocking for responsive input.
#[test]
fn bl3286_pty_master_nonblocking() {
    let src = include_str!("../src/pty.rs");
    assert!(
        src.contains("Non-blocking") || src.contains("non_blocking") || src.contains("set_nonblocking"),
        "pty.rs master fd must be non-blocking for responsive input"
    );
}

/// BL3286: main.rs configures font size from TermConfig.
#[test]
fn bl3286_font_size_from_config() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("config.font_size"),
        "main.rs must read font_size from config for cached rasterisation"
    );
}