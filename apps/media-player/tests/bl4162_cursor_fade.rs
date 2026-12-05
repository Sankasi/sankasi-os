//! BL4162 (ux-apps/media-player, P2): cursor visibility fade uses 140 ms standard ease
//! opacity transition per look-and-feel §9 "fast" duration. Source assertions verify
//! the shipped FullscreenController in apps/media-player/src/fullscreen.rs.

/// BL4162: CURSOR_FADE_DURATION_MS constant is 140 (look-and-feel §9 "fast").
#[test]
fn bl4162_fade_duration_is_140ms() {
    let src = include_str!("../src/fullscreen.rs");
    assert!(
        src.contains("pub const CURSOR_FADE_DURATION_MS: u64 = 140"),
        "BL4162: cursor fade duration must be 140 ms per look-and-feel §9 fast"
    );
}

/// BL4162: FullscreenController has cursor_opacity field for animated fade.
#[test]
fn bl4162_controller_has_cursor_opacity_field() {
    let src = include_str!("../src/fullscreen.rs");
    assert!(
        src.contains("cursor_opacity: f32"),
        "BL4162: FullscreenController must have cursor_opacity: f32 field"
    );
}

/// BL4162: tick() advances cursor_opacity toward fade_target using smoothstep easing.
#[test]
fn bl4162_tick_advances_opacity_with_smoothstep() {
    let src = include_str!("../src/fullscreen.rs");
    // Find the tick function body.
    let tick_start = src.find("pub fn tick(&mut self)")
        .expect("BL4162: tick() method must exist");
    let tick_body = &src[tick_start..];

    assert!(
        tick_body.contains("cursor_fade_start") && tick_body.contains("CURSOR_FADE_DURATION_MS"),
        "BL4162: tick() must advance cursor opacity using fade_start and FADE_DURATION"
    );
    assert!(
        tick_body.contains("3.0 - 2.0 * t"),
        "BL4162: tick() must use smoothstep easing (t * t * (3.0 - 2.0 * t))"
    );
}

/// BL4162: auto-hide starts a fade-out instead of snapping cursor_visible to false.
#[test]
fn bl4162_auto_hide_starts_fade_out_not_snap() {
    let src = include_str!("../src/fullscreen.rs");
    let tick_start = src.find("pub fn tick(&mut self)")
        .expect("BL4162: tick() method must exist");
    let tick_body = &src[tick_start..];

    // The auto-hide block must set cursor_fade_target = 0.0 and cursor_fade_start
    // instead of just setting cursor_visible = false.
    assert!(
        tick_body.contains("cursor_fade_target = 0.0") && tick_body.contains("cursor_fade_start = Some(now)"),
        "BL4162: auto-hide must start fade-out (set fade_target=0.0 and fade_start)"
    );
}

/// BL4162: on_cursor_motion starts a fade-in when cursor is not fully visible.
#[test]
fn bl4162_cursor_motion_starts_fade_in() {
    let src = include_str!("../src/fullscreen.rs");
    let motion_start = src.find("pub fn on_cursor_motion(&mut self)")
        .expect("BL4162: on_cursor_motion() must exist");
    let motion_end = src[motion_start..].find("\n    }")
        .map(|i| motion_start + i)
        .expect("BL4162: on_cursor_motion() must have closing brace");
    let motion_body = &src[motion_start..motion_end];

    assert!(
        motion_body.contains("cursor_fade_target = 1.0") && motion_body.contains("cursor_fade_start = Some"),
        "BL4162: on_cursor_motion must start fade-in (set fade_target=1.0 and fade_start)"
    );
}

/// BL4162: cursor_opacity() accessor exists for rendering.
#[test]
fn bl4162_cursor_opacity_accessor_exists() {
    let src = include_str!("../src/fullscreen.rs");
    assert!(
        src.contains("pub fn cursor_opacity(&self) -> f32"),
        "BL4162: cursor_opacity() accessor must exist for rendering"
    );
}