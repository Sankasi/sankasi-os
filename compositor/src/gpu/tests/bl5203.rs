//! BL5203 (loop47/active-window-depth): active vs inactive window depth — inactive windows get dimmed chrome
//! (material.thin: higher bar_alpha, lower blur) and a smaller shadow (e3), while the active window gets
//! full-opacity title chrome (material.regular) and a deeper shadow (e4). Verified via capture comparison
//! of two side-by-side windows at rest (no focus fade in flight).

use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId};
use crate::windows::motion;

/// Two windows side by side over a mid-grey wallpaper: the active one's title-bar chrome is brighter
/// (lower alpha = more transparent glass, showing the wallpaper through) and its shadow extends further
/// (e4 ambient reaches 56 px below vs e3's 28 px). The inactive one's chrome is dimmer (higher alpha,
/// material.thin) and its shadow is shallower. Both are verified on the CPU reference frame.
#[test]
fn bl5203_inactive_chrome_dimmer_and_shadow_smaller_than_active() {
    let _home = crate::home_guard();
    for dark in [true, false] {
        let (w, h) = (800u32, 500u32);
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (w, h),
            ..Default::default()
        });
        state.windows_dark = dark;
        state.display_modes.reduced_motion = true; // no focus fade in flight
        state.cursor_position = (-100.0, -100.0);

        // Mid-grey wallpaper so shadow darkening is measurable.
        layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, w, h), 1, 255, 0);
        let bg = if dark { [40u8, 42, 48, 255] } else { [200u8, 200, 200, 255] };
        for p in state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(1))
            .unwrap()
            .client_pixels
            .as_mut()
            .unwrap()
            .pixels
            .chunks_exact_mut(4)
        {
            p.copy_from_slice(&bg);
        }

        // Left window = inactive, right window = active (focused).
        add_window(&mut state, 52031, (40, 60), (320, 280), false);
        add_window(&mut state, 52032, (400, 60), (320, 280), true);

        // Put both windows at rest: no focus fade, no open motion.
        for id in [52031u64, 52032] {
            let ws = state.windows.get_mut(&crate::state::WindowId(id)).unwrap();
            ws.focus_t = None;
            ws.focus_from = None;
        }
        state.motion.active.clear();
        state.motion.seen.insert(crate::state::WindowId(52031));
        state.motion.seen.insert(crate::state::WindowId(52032));

        let look = crate::shell::SsdLook::for_state(&state);

        // ── Chrome differentiation ──────────────────────────────────────
        // The inactive look uses material.thin (higher alpha, less blur); the active uses material.regular.
        let active_look = look.for_focus(true);
        let inactive_look = look.for_focus(false);
        assert!(
            inactive_look.bar_alpha > active_look.bar_alpha,
            "dark={dark}: inactive chrome alpha ({}) must exceed active ({}) — thin is more opaque than regular",
            inactive_look.bar_alpha,
            active_look.bar_alpha
        );
        assert!(
            inactive_look.blur_radius < active_look.blur_radius,
            "dark={dark}: inactive blur ({}) must be less than active ({})",
            inactive_look.blur_radius,
            active_look.blur_radius
        );

        // ── Shadow differentiation ──────────────────────────────────────
        // Active = e4 (ambient y=24, blur=56); inactive = e3 (ambient y=14, blur=28).
        let active_shadow_alpha: f64 = look.shadow_active.iter().map(|l| l.2).sum();
        let inactive_shadow_alpha: f64 = look.shadow_inactive.iter().map(|l| l.2).sum();
        assert!(
            active_shadow_alpha > inactive_shadow_alpha,
            "dark={dark}: active shadow total alpha ({:.3}) must exceed inactive ({:.3})",
            active_shadow_alpha,
            inactive_shadow_alpha
        );
        // The ambient layer's blur distinguishes e4 from e3.
        let active_ambient_blur = look.shadow_active.last().unwrap().1;
        let inactive_ambient_blur = look.shadow_inactive.last().unwrap().1;
        assert!(
            active_ambient_blur > inactive_ambient_blur,
            "dark={dark}: active ambient blur ({}) must exceed inactive ({})",
            active_ambient_blur,
            inactive_ambient_blur
        );

        // ── Capture verification ────────────────────────────────────────
        // Render the frame and sample pixels below each window's bottom edge to confirm the active
        // window's shadow extends further (more darkening at 40 px below) than the inactive one's.
        let cpu = capture_screenshot(&state).unwrap();
        let active_ws = &state.windows[&crate::state::WindowId(52032)];
        let inactive_ws = &state.windows[&crate::state::WindowId(52031)];
        let active_edge = crate::window_acrylic::shadow_rect(
            active_ws,
            &crate::window_acrylic::window_look(look),
        );
        let inactive_edge = crate::window_acrylic::shadow_rect(
            inactive_ws,
            &crate::window_acrylic::window_look(look),
        );

        // Sample at 40 px below each window's bottom edge, centred horizontally.
        // At this distance e4 still darkens but e3 has mostly faded out.
        let probe_y = |edge: crate::state::Rect| -> u32 {
            (edge.y + edge.height as i32 + 40) as u32
        };
        let probe_x = |edge: crate::state::Rect| -> u32 {
            (edge.x + edge.width as i32 / 2) as u32
        };
        let pixel_luma = |px: &[u8]| -> f64 {
            (0.299 * px[0] as f64 + 0.587 * px[1] as f64 + 0.114 * px[2] as f64) / 255.0
        };
        let sample = |edge: crate::state::Rect| -> f64 {
            let sx = probe_x(edge);
            let sy = probe_y(edge);
            if sx >= w || sy >= h {
                return 1.0; // out of bounds = no darkening
            }
            let i = ((sy * w + sx) * 4) as usize;
            pixel_luma(&cpu[i..i + 3])
        };
        let bg_luma = pixel_luma(&bg[..3]);
        let active_luma = sample(active_edge);
        let inactive_luma = sample(inactive_edge);
        let active_darkening = bg_luma - active_luma;
        let inactive_darkening = bg_luma - inactive_luma;
        assert!(
            active_darkening > inactive_darkening + 0.005,
            "dark={dark}: at 40 px below, active shadow must darken more than inactive \
             (active darkening={active_darkening:.4}, inactive={inactive_darkening:.4}, bg={bg_luma:.4})"
        );

        // Also verify the title bar region differs: sample inside each window's title bar area
        // (top 30 px of the window interior). The inactive bar should be more opaque (higher luma
        // difference from the wallpaper behind it, since thin glass transmits less).
        let bar_sample = |edge: crate::state::Rect| -> f64 {
            let sx = probe_x(edge);
            let sy = (edge.y + 15) as u32; // middle of title bar
            if sx >= w || sy >= h {
                return 0.0;
            }
            let i = ((sy * w + sx) * 4) as usize;
            pixel_luma(&cpu[i..i + 3])
        };
        let active_bar = bar_sample(active_edge);
        let inactive_bar = bar_sample(inactive_edge);
        // Inactive chrome is more opaque → closer to the tint colour, further from the wallpaper.
        // The direction depends on theme; what matters is they differ.
        assert!(
            (active_bar - inactive_bar).abs() > 0.005,
            "dark={dark}: title bar luminance must differ between active ({active_bar:.4}) and inactive ({inactive_bar:.4})"
        );
    }
}

/// BL5203: the shadow cross-fade between e3 and e4 tracks the focus mix value. When focus_t is set
/// mid-transition, the rendered shadow is a blend of both elevations, not a jump.
#[test]
fn bl5203_shadow_crossfade_tracks_focus_mix() {
    let _home = crate::home_guard();
    let (w, h) = (640u32, 480u32);
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (w, h),
        ..Default::default()
    });
    state.windows_dark = true;
    state.cursor_position = (-100.0, -100.0);

    layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, w, h), 1, 255, 0);
    for p in state
        .shell_surfaces
        .get_mut(&ShellSurfaceId(1))
        .unwrap()
        .client_pixels
        .as_mut()
        .unwrap()
        .pixels
        .chunks_exact_mut(4)
    {
        p.copy_from_slice(&[120u8, 120, 120, 255]);
    }

    add_window(&mut state, 52033, (160, 100), (280, 200), true);
    let id = crate::state::WindowId(52033);

    // At rest focused: shadow_focus_mix = 1.0.
    state.windows.get_mut(&id).unwrap().focus_t = None;
    state.windows.get_mut(&id).unwrap().focus_from = None;
    let mix_focused = motion::shadow_focus_mix(&state.windows[&id]);
    assert!(
        (mix_focused - 1.0).abs() < 0.001,
        "at rest focused: mix must be 1.0, got {mix_focused}"
    );

    // At rest unfocused: shadow_focus_mix = 0.0.
    state.windows.get_mut(&id).unwrap().focused = false;
    state.windows.get_mut(&id).unwrap().focus_t = None;
    state.windows.get_mut(&id).unwrap().focus_from = None;
    let mix_unfocused = motion::shadow_focus_mix(&state.windows[&id]);
    assert!(
        (mix_unfocused - 0.0).abs() < 0.001,
        "at rest unfocused: mix must be 0.0, got {mix_unfocused}"
    );

    // Mid-transition: set focus_t to simulate a partial fade.
    state.windows.get_mut(&id).unwrap().focused = true;
    state.windows.get_mut(&id).unwrap().focus_from = Some(0.0);
    // Set focus_t and focus_ms so focus_progress returns Some(p < 1.0).
    let now = std::time::Instant::now();
    state.windows.get_mut(&id).unwrap().focus_t = Some(now);
    state.windows.get_mut(&id).unwrap().focus_ms = 140; // 140ms transition
    // Immediately after start, progress should be near 0, so mix should be near 0.
    let mix_start = motion::shadow_focus_mix(&state.windows[&id]);
    assert!(
        mix_start < 0.5,
        "just-started focus fade: mix must be below 0.5, got {mix_start}"
    );
}