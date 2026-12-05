//! Game Mode module (row 602): fullscreen game session with direct scan-out,
//! frame limiter and engine-drawn performance overlay.
//!
//! ## Contract
//! - Owns: GameModeState transitions, frame timing, overlay rendering logic.
//! - Receives: `&mut CompositorState` from main.rs; input events forwarded by backend.
//! - Must write: `state.game_mode` only through this module's API.
//! - Must NOT: own GPU buffers, render shell surfaces, or drive the event loop.

use crate::state::{CompositorState, FrameCap, GameModeState, WindowId};
use anyhow::{anyhow, Result};
use std::time::Instant;

/// Activate Game Mode for the given fullscreen window.
///
/// The window must already be in fullscreen state. This enables direct scan-out
/// (bypassing compositor compositing for lower latency), optionally sets a frame
/// rate cap, and makes the performance overlay available.
pub fn activate(state: &mut CompositorState, window_id: WindowId) -> Result<()> {
    let ws = state
        .windows
        .get(&window_id)
        .ok_or_else(|| anyhow!("activate: unknown window {:?}", window_id))?;

    if !ws.fullscreen {
        return Err(anyhow!(
            "activate: window {:?} is not fullscreen",
            window_id
        ));
    }

    state.game_mode = GameModeState {
        active: true,
        game_window: Some(window_id),
        frame_cap: FrameCap::Unlimited,
        overlay_visible: false,
        last_frame_time_us: 0,
        current_fps: 0.0,
        ..GameModeState::default()
    };

    tracing::info!(
        "game_mode::activate window={:?} direct_scanout=true",
        window_id
    );
    Ok(())
}

/// R9, S15: whether Game Mode may keep the frame to itself. Never while a bar of the compositor's must be on the screen:
/// a remote session or a recording stays visible and its End or Stop stays there, game or no game.
pub fn holds_the_frame(state: &CompositorState) -> bool {
    state.game_mode.active && !crate::shell::top_bars_up(state)
}

/// BL314: whether the game window's buffer can be scanned out directly on the
/// primary plane, bypassing composition. Returns true when all of:
/// - Game Mode is active and holds the frame (no bars, no consent question)
/// - The game window exists, is fullscreen, and has a committed dmabuf
/// - The dmabuf dimensions match the output mode exactly
/// - The dmabuf uses a linear modifier (tiled buffers cannot be scanned out
///   without GPU detiling, which defeats the purpose of direct scan-out)
/// - No overlay is visible (the performance overlay requires composition)
///
/// BL314: whether *any* fullscreen window (not just Game Mode) has a buffer
/// eligible for direct scan-out on the primary plane. Returns Some(window_id)
/// when all of:
/// - The focused window is fullscreen and has a committed dmabuf
/// - No top bar or consent question is visible (compositor chrome requires composition)
/// - The dmabuf dimensions match the output mode exactly
/// - The dmabuf uses a linear modifier (tiled buffers need GPU detiling)
///
/// This enables direct scan-out outside Game Mode for video players, games
/// that don't activate Game Mode, and any fullscreen client with a matching
/// linear dmabuf. Returns None when composition is required.
pub fn can_fullscreen_direct_scanout(state: &CompositorState) -> Option<crate::state::WindowId> {
    if state.output_is_mirrored(0) { return None; }
    // Compositor chrome (top bar, consent question) requires composition.
    if crate::shell::top_bars_up(state) {
        return None;
    }
    let win_id = state.focused_window?;
    let ws = state.windows.get(&win_id)?;
    if !ws.fullscreen || crate::window_opacity::for_state_window(state, ws) < 1.0 {
        return None;
    }
    let dmabuf = ws.client_dmabuf.as_ref()?;
    let (out_w, out_h) = state.output.physical_size;
    if dmabuf.width != out_w || dmabuf.height != out_h {
        return None;
    }
    if dmabuf.modifier != crate::state::MODIFIER_LINEAR {
        return None;
    }
    Some(win_id)
}

/// When this returns false, the backend falls back to normal GPU/CPU composition.
pub fn can_direct_scanout(state: &CompositorState) -> bool {
    if state.output_is_mirrored(0) { return false; }
    if !holds_the_frame(state) {
        return false;
    }
    if state.game_mode.overlay_visible {
        return false;
    }
    let Some(win_id) = state.game_mode.game_window else {
        return false;
    };
    let Some(ws) = state.windows.get(&win_id) else {
        return false;
    };
    if !ws.fullscreen || crate::window_opacity::for_state_window(state, ws) < 1.0 {
        return false;
    }
    let Some(dmabuf) = &ws.client_dmabuf else {
        return false;
    };
    // Buffer must match output size exactly for full-screen scan-out.
    let (out_w, out_h) = state.output.physical_size;
    if dmabuf.width != out_w || dmabuf.height != out_h {
        return false;
    }
    // Only linear buffers can be scanned out directly; tiled layouts need
    // GPU detiling which requires composition anyway.
    if dmabuf.modifier != crate::state::MODIFIER_LINEAR {
        return false;
    }
    true
}

/// Deactivate Game Mode, restoring normal compositor compositing.
pub fn deactivate(state: &mut CompositorState) {
    if state.game_mode.active {
        tracing::info!(
            "game_mode::deactivate was_window={:?}",
            state.game_mode.game_window
        );
    }
    state.game_mode = GameModeState::default();
}

/// Toggle the performance overlay visibility while Game Mode is active.
pub fn toggle_overlay(state: &mut CompositorState) -> Result<()> {
    if !state.game_mode.active {
        return Err(anyhow!("toggle_overlay: Game Mode is not active"));
    }
    state.game_mode.overlay_visible = !state.game_mode.overlay_visible;
    tracing::debug!(
        "game_mode::toggle_overlay visible={}",
        state.game_mode.overlay_visible
    );
    Ok(())
}

/// Set the frame rate limit in Hz. Pass None to uncap.
pub fn set_frame_limit(state: &mut CompositorState, hz: Option<u32>) -> Result<()> {
    if !state.game_mode.active {
        return Err(anyhow!("set_frame_limit: Game Mode is not active"));
    }
    state.game_mode.frame_cap = match hz {
        Some(h) if h > 0 => FrameCap::Fps(h),
        _ => FrameCap::Unlimited,
    };
    tracing::debug!(
        "game_mode::set_frame_limit cap={:?}",
        state.game_mode.frame_cap
    );
    Ok(())
}

/// Record a frame presentation timestamp and update FPS counter.
/// Called by the backend after each frame is scanned out in Game Mode.
pub fn record_frame(state: &mut CompositorState, frame_duration_us: u64) {
    if !state.game_mode.active {
        return;
    }
    state.game_mode.last_frame_time_us = frame_duration_us;
    if frame_duration_us > 0 {
        state.game_mode.current_fps = 1_000_000.0 / frame_duration_us as f64;
    }
}

/// Check whether enough time has elapsed to present the next frame under the
/// current frame limit. Returns true if the frame should be presented now.
pub fn should_present_frame(state: &GameModeState, last_present: Instant) -> bool {
    if !state.active {
        return true;
    }
    match state.frame_cap {
        FrameCap::Fps(hz) if hz > 0 => {
            let min_interval_us = 1_000_000u64 / hz as u64;
            let elapsed_us = last_present.elapsed().as_micros() as u64;
            elapsed_us >= min_interval_us
        }
        FrameCap::Unlimited => true,
        _ => true,
    }
}

/// Render the performance overlay into the given pixel buffer.
/// In headless mode this draws a simple text-like pattern; in production
/// the engine would render proper glyphs via its text pipeline.
///
/// The overlay is drawn in the top-left corner: 200×80px semi-transparent
/// background with FPS and frame time readouts.
#[allow(dead_code)]
pub fn render_overlay(pixels: &mut [u8], width: u32, height: u32, state: &GameModeState) {
    if !state.overlay_visible || !state.active {
        return;
    }

    let overlay_w = 200u32.min(width);
    let overlay_h = 80u32.min(height);
    let bg: [u8; 4] = [0, 0, 0, 180]; // semi-transparent black

    for y in 0..overlay_h {
        for x in 0..overlay_w {
            let off = ((y * width + x) * 4) as usize;
            if off + 3 < pixels.len() {
                // Alpha-blend over existing content
                let alpha = bg[3] as f32 / 255.0;
                pixels[off] = (bg[0] as f32 * alpha + pixels[off] as f32 * (1.0 - alpha)) as u8;
                pixels[off + 1] =
                    (bg[1] as f32 * alpha + pixels[off + 1] as f32 * (1.0 - alpha)) as u8;
                pixels[off + 2] =
                    (bg[2] as f32 * alpha + pixels[off + 2] as f32 * (1.0 - alpha)) as u8;
                pixels[off + 3] = 255;
            }
        }
    }

    // Draw a bright border around the overlay for visibility in headless tests.
    let border: [u8; 4] = [0, 255, 100, 255];
    for x in 0..overlay_w {
        for y_edge in [0, overlay_h.saturating_sub(1)] {
            let off = ((y_edge * width + x) * 4) as usize;
            if off + 3 < pixels.len() {
                pixels[off..off + 4].copy_from_slice(&border);
            }
        }
    }
    for y in 0..overlay_h {
        for x_edge in [0, overlay_w.saturating_sub(1)] {
            let off = ((y * width + x_edge) * 4) as usize;
            if off + 3 < pixels.len() {
                pixels[off..off + 4].copy_from_slice(&border);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, FrameCap, OutputConfig, Rect};
    use crate::windows;

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn activate_fullscreen_window_succeeds() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            String::new(),
        );
        // Make the window fullscreen
        state.windows.get_mut(&id).unwrap().fullscreen = true;

        assert!(activate(&mut state, id).is_ok());
        assert!(state.game_mode.active);
        assert_eq!(state.game_mode.game_window, Some(id));
        assert!(!state.game_mode.overlay_visible);
    }

    #[test]
    fn activate_non_fullscreen_window_errors() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "NotFullscreen".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let result = activate(&mut state, id);
        assert!(result.is_err());
        assert!(!state.game_mode.active);
    }

    #[test]
    fn activate_unknown_window_errors() {
        let mut state = CompositorState::new(test_output());
        let result = activate(&mut state, WindowId(999));
        assert!(result.is_err());
    }

    #[test]
    fn deactivate_resets_state() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        activate(&mut state, id).unwrap();

        deactivate(&mut state);
        assert!(!state.game_mode.active);
        assert_eq!(state.game_mode.game_window, None);
    }

    #[test]
    fn toggle_overlay_requires_active_game_mode() {
        let mut state = CompositorState::new(test_output());
        assert!(toggle_overlay(&mut state).is_err());
    }

    #[test]
    fn toggle_overlay_flips_visibility() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        activate(&mut state, id).unwrap();

        assert!(!state.game_mode.overlay_visible);
        toggle_overlay(&mut state).unwrap();
        assert!(state.game_mode.overlay_visible);
        toggle_overlay(&mut state).unwrap();
        assert!(!state.game_mode.overlay_visible);
    }

    #[test]
    fn set_frame_limit_requires_active_game_mode() {
        let mut state = CompositorState::new(test_output());
        assert!(set_frame_limit(&mut state, Some(60)).is_err());
    }

    #[test]
    fn set_frame_limit_updates_state() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        activate(&mut state, id).unwrap();

        set_frame_limit(&mut state, Some(144)).unwrap();
        assert_eq!(state.game_mode.frame_cap, FrameCap::Fps(144));

        set_frame_limit(&mut state, None).unwrap();
        assert_eq!(state.game_mode.frame_cap, FrameCap::Unlimited);
    }

    #[test]
    fn record_frame_updates_fps() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        activate(&mut state, id).unwrap();

        // 16666us ≈ 60fps
        record_frame(&mut state, 16666);
        assert_eq!(state.game_mode.last_frame_time_us, 16666);
        assert!((state.game_mode.current_fps - 60.0).abs() < 1.0);
    }

    #[test]
    fn should_present_frame_uncapped_always_true() {
        let state = GameModeState {
            active: true,
            frame_cap: FrameCap::Unlimited,
            ..GameModeState::default()
        };
        assert!(should_present_frame(&state, Instant::now()));
    }

    #[test]
    fn should_present_frame_capped_respects_interval() {
        let state = GameModeState {
            active: true,
            frame_cap: FrameCap::Fps(60),
            ..GameModeState::default()
        };
        // Just presented — should wait
        assert!(!should_present_frame(&state, Instant::now()));
        // Presented long ago — should present
        assert!(should_present_frame(
            &state,
            Instant::now() - std::time::Duration::from_millis(100)
        ));
    }

    #[test]
    fn render_overlay_draws_border_when_visible() {
        let w = 300u32;
        let h = 200u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let state = GameModeState {
            active: true,
            overlay_visible: true,
            ..GameModeState::default()
        };

        render_overlay(&mut pixels, w, h, &state);

        // Top-left pixel should be the green border colour [0, 255, 100, 255]
        assert_eq!(&pixels[0..4], &[0, 255, 100, 255]);
    }

    #[test]
    fn render_overlay_noop_when_hidden() {
        let w = 300u32;
        let h = 200u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let state = GameModeState {
            active: true,
            overlay_visible: false,
            ..GameModeState::default()
        };

        render_overlay(&mut pixels, w, h, &state);

        // All pixels should remain zero
        assert!(pixels.iter().all(|&p| p == 0));
    }

    #[test]
    fn a_remote_session_takes_the_frame_back_from_a_game() {
        let mut state = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (64, 64),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.game_mode.active = true;
        assert!(holds_the_frame(&state));
        state.remote_session = Some(crate::state::RemoteSession {
            who: "x".into(),
            control: false,
        });
        assert!(
            !holds_the_frame(&state),
            "the bar and its End must reach the screen"
        );
    }

    // -----------------------------------------------------------------------
    // BL314: can_direct_scanout headless tests
    // -----------------------------------------------------------------------

    /// Helper: create a fake linear dmabuf matching the output size.
    /// Uses /dev/null as the fd source (headless tests never actually scan out).
    fn fake_linear_dmabuf(w: u32, h: u32) -> std::sync::Arc<crate::state::ClientDmabuf> {
        use std::os::fd::FromRawFd;
        let fd = unsafe {
            std::os::fd::OwnedFd::from_raw_fd(
                libc::open(b"/dev/null\0".as_ptr() as *const libc::c_char, libc::O_RDONLY),
            )
        };
        std::sync::Arc::new(crate::state::ClientDmabuf {
            fd,
            fourcc: crate::state::FOURCC_XRGB8888,
            modifier: crate::state::MODIFIER_LINEAR,
            offset: 0,
            stride: w * 4,
            width: w,
            height: h,
            inode: 0,
        })
    }

    #[test]
    fn bl314_can_direct_scanout_true_when_eligible() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        activate(&mut state, id).unwrap();

        assert!(
            can_direct_scanout(&state),
            "eligible fullscreen window with matching linear dmabuf should allow DSO"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_not_fullscreen() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        // Window is NOT fullscreen
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        activate(&mut state, id).unwrap_err(); // activate requires fullscreen

        // Manually set game mode active to test the predicate directly
        state.game_mode.active = true;
        state.game_mode.game_window = Some(id);

        assert!(
            !can_direct_scanout(&state),
            "non-fullscreen window must not allow DSO"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_no_dmabuf() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        // No client_dmabuf set
        activate(&mut state, id).unwrap();

        assert!(
            !can_direct_scanout(&state),
            "window without dmabuf must not allow DSO"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_size_mismatch() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        // Buffer is 1280x720 but output is 1920x1080
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1280, 720));
        activate(&mut state, id).unwrap();

        assert!(
            !can_direct_scanout(&state),
            "size-mismatched buffer must not allow DSO"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_overlay_visible() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        activate(&mut state, id).unwrap();
        toggle_overlay(&mut state).unwrap(); // make overlay visible

        assert!(
            !can_direct_scanout(&state),
            "visible overlay requires composition; DSO must be disabled"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_game_mode_inactive() {
        let mut state = CompositorState::new(test_output());
        // Game mode is inactive by default
        assert!(
            !can_direct_scanout(&state),
            "inactive game mode must not allow DSO"
        );
    }

    #[test]
    fn bl314_can_direct_scanout_false_when_remote_session_active() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        activate(&mut state, id).unwrap();
        state.remote_session = Some(crate::state::RemoteSession {
            who: "viewer".into(),
            control: false,
        });

        assert!(
            !can_direct_scanout(&state),
            "remote session takes the frame back; DSO must be disabled"
        );
    }

    // BL314: can_fullscreen_direct_scanout tests — non-Game-Mode path.

    #[test]
    fn bl314_fullscreen_dso_returns_window_when_eligible() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Video".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        state.focused_window = Some(id);

        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            Some(id),
            "focused fullscreen window with matching linear dmabuf is eligible"
        );
    }

    #[test]
    fn bl547_opacity_disables_both_scanout_paths_until_restored() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(&mut state, id, "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 }, String::new());
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf = Some(fake_linear_dmabuf(1920, 1080));
        activate(&mut state, id).unwrap();
        state.focused_window = Some(id);
        for (rule, surface, eligible) in [
            (1.0, u32::MAX, true), (0.5, u32::MAX, false),
            (1.0, u32::MAX / 2, false), (1.0, u32::MAX, true),
        ] {
            crate::window_opacity::apply_rules(&mut state, &std::collections::HashMap::from([(String::new(), rule)]));
            // BL2028: a rule changed under a showing window fades (light.fade); the eligibility is asked once it has run
            crate::window_opacity::settle_scene(&mut state);
            crate::window_opacity::set_surface_alpha(&mut state, id, surface as f64 / u32::MAX as f64);
            assert_eq!(can_direct_scanout(&state), eligible);
            assert_eq!(can_fullscreen_direct_scanout(&state), eligible.then_some(id));
        }
    }

    #[test]
    fn bl314_fullscreen_dso_none_when_not_fullscreen() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "App".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        state.focused_window = Some(id);

        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            None,
            "non-fullscreen window is not eligible for direct scan-out"
        );
    }

    #[test]
    fn bl314_fullscreen_dso_none_when_no_focused_window() {
        let state = CompositorState::new(test_output());
        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            None,
            "no focused window means no direct scan-out candidate"
        );
    }

    #[test]
    fn bl314_fullscreen_dso_none_when_size_mismatch() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Video".into(),
            Rect { x: 0, y: 0, width: 1280, height: 720 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        // Buffer is 1280x720 but output is 1920x1080
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1280, 720));
        state.focused_window = Some(id);

        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            None,
            "buffer size must match output exactly for direct scan-out"
        );
    }

    #[test]
    fn bl314_fullscreen_dso_none_when_tiled_modifier() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Game".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        // Non-linear modifier (tiled) cannot be scanned out directly
        let dmabuf = fake_linear_dmabuf(1920, 1080);
        use std::os::fd::AsFd;
        let tiled = std::sync::Arc::new(crate::state::ClientDmabuf {
            fd: dmabuf.fd.as_fd().try_clone_to_owned().unwrap(),
            fourcc: dmabuf.fourcc,
            modifier: 0x0100000000000001u64,
            offset: dmabuf.offset,
            stride: dmabuf.stride,
            width: dmabuf.width,
            height: dmabuf.height,
            inode: dmabuf.inode,
        });
        state.windows.get_mut(&id).unwrap().client_dmabuf = Some(tiled);
        state.focused_window = Some(id);

        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            None,
            "tiled buffers need GPU detiling; not eligible for direct scan-out"
        );
    }

    #[test]
    fn bl314_fullscreen_dso_none_when_top_bar_visible() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        windows::add_window(
            &mut state,
            id,
            "Video".into(),
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().fullscreen = true;
        state.windows.get_mut(&id).unwrap().client_dmabuf =
            Some(fake_linear_dmabuf(1920, 1080));
        state.focused_window = Some(id);
        // Simulate top bar being up (e.g. consent question or remote session bar)
        state.remote_session = Some(crate::state::RemoteSession {
            who: "viewer".into(),
            control: false,
        });

        assert_eq!(
            can_fullscreen_direct_scanout(&state),
            None,
            "compositor chrome requires composition; direct scan-out disabled"
        );
    }
}
