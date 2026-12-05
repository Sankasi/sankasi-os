//! BL1683: over detailed content the Alt+Tab switcher is a frosted sheet and the workspace behind it is dimmed by the
//! documented scrim, so the overlay does not compete with undimmed content. Measured on the compositor's real frames (the
//! CPU capture and the GPU renderer), against the same scene with the switcher closed.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellSurfaceId, WindowId};

const W: u32 = 960;
const H: u32 = 640;

/// A detailed Files-like backdrop: 2 px text-like stripes in 6 px rows on a mid-grey page.
fn files_window() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let v = if (x / 2 + y / 6) % 2 == 0 { 40u8 } else { 215 };
            pixels.extend_from_slice(&[v, v, v, 255]);
        }
    }
    pixels
}

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

fn mean_luma(frame: &[u8], r: Rect) -> f64 {
    let mut sum = 0.0;
    for y in r.y as u32..r.y as u32 + r.height {
        for x in r.x as u32..r.x as u32 + r.width {
            sum += luma(&frame[((y * W + x) * 4) as usize..][..4]);
        }
    }
    sum / (r.width * r.height) as f64
}

/// Mean absolute horizontal luminance step over a rect: the detail (edge energy) the eye reads there.
fn edge_energy(frame: &[u8], r: Rect) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for y in r.y as u32..r.y as u32 + r.height {
        for x in r.x as u32..r.x as u32 + r.width - 1 {
            sum += (luma(&frame[((y * W + x) * 4) as usize..][..4]) - luma(&frame[((y * W + x + 1) * 4) as usize..][..4])).abs();
            n += 1.0;
        }
    }
    sum / n
}

fn scene(reduced_transparency: bool, switcher_open: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1683".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    state.active_theme = crate::theme::Theme::default();
    state.display_modes.reduced_transparency = reduced_transparency;
    state.display_modes.reduced_motion = true;
    state.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(1), crate::state::ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1683-files-content".into());
    crate::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: files_window() });
    for id in 1..=3 {
        crate::windows::add_window(&mut state, WindowId(id), format!("Files {id}"), Rect { x: 10, y: 50, width: 300, height: 200 }, "org.sankasi.files".into());
        state.windows.get_mut(&WindowId(id)).unwrap().minimized = true;
    }
    // BL2657: adding and minimising the windows starts their open and minimise motion, which plays for a few hundred milliseconds of the
    // real clock and moves pixels where the windows are (they cover the corner this test measures): a frame captured a moment later
    // differed from one captured at once, by an amount that depended on how busy the machine was (the Reduce transparency test failed at
    // 104.0 against 109.3 in a long run and passed in a short one). The scene is steady: no motion is playing.
    state.motion.active.clear();
    state.motion.ghosts.clear();
    if switcher_open {
        crate::windows::switcher_step(&mut state, false, false);
    }
    state
}

/// The sheet's frosted band above its cards and two corners clear of the sheet and its shadow.
fn regions() -> (Rect, [Rect; 2]) {
    let (panel, _, _) = switcher::layout(3, 0, W, H);
    (
        Rect { x: panel.x + 40, y: panel.y + 4, width: panel.width - 80, height: 10 },
        [Rect { x: 4, y: 50, width: 120, height: 40 }, Rect { x: W as i32 - 124, y: H as i32 - 44, width: 120, height: 40 }],
    )
}

fn gpu_frame(state: &CompositorState) -> Option<Vec<u8>> {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let ctx = GlContext::new(None).ok()?;
    let target = OffscreenTarget::new(&ctx.gl, W, H).ok()?;
    let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true).ok()?;
    gpu.frame(state, true, 0).ok()?;
    gpu.read_offscreen()
}

fn assert_frosted_and_scrimmed(label: &str, closed: &[u8], open: &[u8]) {
    let (band, corners) = regions();
    // inside the sheet: at least 70 % of the backdrop's edge energy is gone
    let (before, after) = (edge_energy(closed, band), edge_energy(open, band));
    assert!(before > 40.0, "{label}: the test window is detailed: {before}");
    assert!(after <= before * 0.30, "{label}: edge energy in the sheet fell from {before:.1} to {after:.1}, want a drop of at least 70 %");
    // outside the sheet: darker by the documented scrim, by a measured amount
    for corner in corners {
        let (m0, m1) = (mean_luma(closed, corner), mean_luma(open, corner));
        let (ratio, expected) = (m1 / m0, 1.0 - switcher::SCRIM_ALPHA as f64 / 255.0);
        assert!(m1 < m0 - 5.0, "{label}: the workspace behind is dimmed: {m0:.1} -> {m1:.1}");
        // at full fade (the switcher opened more than 140 ms ago) both frames dim by the documented alpha, within 0.03: the CPU ratio is 0.70
        // (the 0.616 to 0.652 once measured here was the scrim applied twice by the test, BL2592)
        assert!((ratio - expected).abs() < 0.03, "{label}: scrim darkens by the documented alpha at full fade: ratio {ratio:.3}, expected {expected:.3}");
    }
}

#[test]
fn bl1683_switcher_frosts_the_detail_behind_it_and_scrims_the_workspace_on_the_cpu_frame() {
    // BL2592: capture_screenshot goes through compose_frame which already calls
    // scrim_workspace (shell/mod.rs line 4151). Do NOT apply it again — that was
    // the double-dim bug: ratio 0.53 vs expected 0.698 at full fade.
    let closed_state = scene(false, false);
    let closed = capture_screenshot(&closed_state).unwrap();

    // BL2592: backdate opened so compose_frame's internal scrim_workspace sees
    // full fade (switcher_step sets opened = Instant::now(), giving ~0 ms elapsed).
    let mut open_state = scene(false, true);
    open_state.switcher.as_mut().unwrap().opened =
        std::time::Instant::now() - std::time::Duration::from_millis(switcher::SCRIM_FADE_MS as u64 + 50);
    let open = capture_screenshot(&open_state).unwrap();

    assert_frosted_and_scrimmed("cpu", &closed, &open);
}

#[test]
fn bl1683_the_gpu_frame_frosts_and_scrims_the_same_way() {
    // The GPU compositor applies the scrim in its own render pass (gpu/mod.rs
    // line 2016-2019), so gpu_frame already returns a scrimmed frame. Do NOT
    // apply scrim_workspace again — that would double-dim and fail the ratio.
    // (the GPU frame fades the scrim in over 140 ms from the moment the switcher opened, as the CPU frame does: measured at full strength)
    let mut open_scene = scene(false, true);
    open_scene.switcher.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let (Some(closed), Some(open)) = (gpu_frame(&scene(false, false)), gpu_frame(&open_scene)) else {
        eprintln!("BL1683: no EGL context; GPU half skipped");
        return;
    };
    assert_frosted_and_scrimmed("gpu", &closed, &open);
}

#[test]
fn bl1683_reduce_transparency_keeps_an_opaque_sheet_without_scrim() {
    let (band, _corners) = regions();
    let closed_state = scene(true, false);
    let open_state = scene(true, true);
    // BL2592: capture_screenshot already applies scrim_workspace via compose_frame;
    // under Reduce transparency it is a no-op in both places. Do NOT call again.
    let closed = capture_screenshot(&closed_state).unwrap();
    let open = capture_screenshot(&open_state).unwrap();
    // The frosted sheet must still remove backdrop detail (blur is independent of scrim).
    assert!(edge_energy(&open, band) < 2.0, "an opaque sheet shows no backdrop detail");
    // Workspace luminance must remain unchanged (no scrim under Reduce transparency).
    let (m_closed, m_open) = (mean_luma(&closed, Rect { x: 4, y: 40, width: 120, height: 40 }),
                               mean_luma(&open, Rect { x: 4, y: 40, width: 120, height: 40 }));
    assert!((m_closed - m_open).abs() < 5.0,
        "Reduce transparency must skip scrim: closed={m_closed:.1} open={m_open:.1}");
}

// ── BL1732: backdrop scrim fade-in, top-bar exclusion, Reduce transparency skip ──

/// BL1732: the backdrop scrim fades in over 140 ms from switcher open time.
/// At t=0 the scrim alpha is 0 (no dimming); at t≥140 ms it reaches full
/// SCRIM_ALPHA. This test uses scrim_workspace_at with explicit timestamps
/// to verify the workspace luminance transitions from undimmed to fully dimmed.
#[test]
fn bl1732_backdrop_scrim_fades_in_over_140ms() {
    use std::time::{Duration, Instant};

    let mut state = scene(false, true);
    let opened = Instant::now();
    state.switcher.as_mut().unwrap().opened = opened;

    // Frame at t=0: scrim alpha should be ~0 (no dimming).
    let (w, h) = (W as usize, H as usize);
    let mut frame_t0 = vec![128u8; w * h * 4]; // mid-grey workspace
    crate::shell::switcher::scrim_workspace_at(&mut frame_t0, &state, opened);

    // Frame at t=200 ms: scrim should be at full alpha.
    let mut frame_full = vec![128u8; w * h * 4];
    crate::shell::switcher::scrim_workspace_at(
        &mut frame_full,
        &state,
        opened + Duration::from_millis(200),
    );

    // Sample a workspace pixel well below the top bar (y > 44 px).
    let sample_y = 60usize;
    let sample_x = 100usize;
    let idx = (sample_y * w + sample_x) * 4;
    let luma_t0 = frame_t0[idx] as f64;
    let luma_full = frame_full[idx] as f64;

    assert!(
        luma_t0 > luma_full + 2.0,
        "BL1732: workspace at t=0 ({:.1}) must be brighter than at full scrim ({:.1})",
        luma_t0,
        luma_full
    );
}

/// BL1732: the backdrop scrim never covers the top bar region (first 44
/// logical rows). Pixels in the top bar must remain unchanged regardless
/// of scrim fade progress.
#[test]
fn bl1732_scrim_never_covers_top_bar() {
    use std::time::{Duration, Instant};

    let mut state = scene(false, true);
    let opened = Instant::now();
    state.switcher.as_mut().unwrap().opened = opened;

    let (w, h) = (W as usize, H as usize);
    let mut frame = vec![200u8; w * h * 4]; // bright workspace
    // Apply scrim at full fade (t=200 ms).
    crate::shell::switcher::scrim_workspace_at(
        &mut frame,
        &state,
        opened + Duration::from_millis(200),
    );

    // Top bar pixels (y < 44) must remain at original brightness (200).
    for y in 0..44usize {
        let idx = (y * w + 50) * 4;
        assert_eq!(
            frame[idx], 200,
            "BL1732: top bar pixel at y={} must not be dimmed by scrim (got {})",
            y, frame[idx]
        );
    }

    // Workspace pixels below the bar must be dimmed.
    let ws_idx = (60 * w + 50) * 4;
    assert!(
        frame[ws_idx] < 200,
        "BL1732: workspace pixel below top bar must be dimmed (got {})",
        frame[ws_idx]
    );
}

/// BL1732: under Reduce transparency the backdrop scrim is skipped entirely.
/// The workspace luminance must be identical whether the switcher is open or
/// closed (the opaque surface provides contrast without a translucent overlay).
#[test]
fn bl1732_scrim_skipped_under_reduce_transparency() {
    use std::time::{Duration, Instant};

    let mut state = scene(true, true); // reduced_transparency = true
    let opened = Instant::now();
    state.switcher.as_mut().unwrap().opened = opened;

    let (w, h) = (W as usize, H as usize);
    let mut frame = vec![180u8; w * h * 4];
    let original = frame.clone();

    // Apply scrim at full fade — should be a no-op under Reduce transparency.
    crate::shell::switcher::scrim_workspace_at(
        &mut frame,
        &state,
        opened + Duration::from_millis(200),
    );

    assert_eq!(
        frame, original,
        "BL1732: under Reduce transparency, scrim_workspace_at must not modify any pixels"
    );
}
