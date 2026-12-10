//! BL1876 (fluid.md section 11.4) and BL1874 (sections 7.2 and 11.4): a glass surface over a static backdrop reuses its blur and runs
//! no pass; when the pixels behind it change, only the change (widened by the blur's reach) is blurred again, and a change that lies
//! outside the surface runs nothing. Measured by the blur pass and blur pixel counters of the CPU frame and by the GPU's blur counter.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
const POPOVER: Rect = Rect { x: 200, y: 100, width: 900, height: 520 };

fn wallpaper(seed: u8) -> Vec<u8> {
    (0..W * H).flat_map(|i| { let v = if (i % W / 60 + seed as u32) % 2 == 0 { 215u8 } else { 35 }; [v, v, v, 255] }).collect()
}

fn scene(reduced_radius_probe: bool) -> CompositorState {
    let _ = reduced_radius_probe;
    let mut s = CompositorState::new(OutputConfig { name: "BL1876".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 4.0, H as f64 - 4.0);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1876-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper(0) });
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::Launcher, POPOVER, 50, 0, None, "sankasi-launcher".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: POPOVER.width, height: POPOVER.height, scale: 1, pixels: [14u8, 18, 22, 184].repeat((POPOVER.width * POPOVER.height) as usize) });
    s
}

fn shoot(s: &CompositorState) -> Vec<u8> {
    capture_screenshot(s).unwrap()
}

fn counters() -> (u64, u64) {
    (glass::blur_passes(), glass::blur_pixels())
}

#[test]
fn bl1876_an_idle_desktop_with_the_launcher_open_blurs_once_then_each_touch_costs_exactly_one_more() {
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    let mut s = scene(false);
    for _ in 0..60 {
        shoot(&s);
    }
    assert_eq!(glass::blur_passes(), 1, "60 idle frames: the first frame blurs, the other 59 reuse it");
    // touch the wallpaper layer under the launcher: exactly one more
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper(1) });
    for _ in 0..5 {
        shoot(&s);
    }
    assert_eq!(glass::blur_passes(), 2, "a new wallpaper costs one more pass, then it is static again");
    // move the launcher: its geometry changed, exactly one more
    crate::shell::update_geometry(&mut s, ShellSurfaceId(2), Rect { x: POPOVER.x + 40, ..POPOVER }).unwrap();
    for _ in 0..5 {
        shoot(&s);
    }
    assert_eq!(glass::blur_passes(), 3, "a moved launcher costs one more pass");
}

#[test]
fn bl1876_the_gpu_renderer_also_blurs_a_static_backdrop_once() {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let Ok(ctx) = GlContext::new(None) else { eprintln!("BL1876: no EGL context; GPU half skipped"); return };
    let Ok(target) = OffscreenTarget::new(&ctx.gl, W, H) else { return };
    let Ok(mut gpu) = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true) else { return };
    let mut s = scene(false);
    for _ in 0..60 {
        gpu.frame(&s, true, 0).unwrap();
    }
    assert_eq!(gpu.blurs, 1, "60 frames over a static backdrop: one GPU blur");
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper(1) });
    for _ in 0..5 {
        gpu.frame(&s, true, 0).unwrap();
    }
    assert_eq!(gpu.blurs, 2, "a changed wallpaper: exactly one more");
    crate::shell::update_geometry(&mut s, ShellSurfaceId(2), Rect { x: POPOVER.x + 40, ..POPOVER }).unwrap();
    for _ in 0..5 {
        gpu.frame(&s, true, 0).unwrap();
    }
    assert_eq!(gpu.blurs, 3, "a moved launcher: exactly one more");
}

/// A window of its own colour under (part of) the popover, and a clock widget (a small opaque layer) beside it.
fn with_window_and_clock(window_x: i32, clock_ink: u8) -> CompositorState {
    let mut s = scene(false);
    crate::windows::add_window(&mut s, WindowId(1), "Files".into(), Rect { x: window_x, y: 300, width: 120, height: 160 }, "org.sankasi.files".into());
    s.motion.active.remove(&WindowId(1));
    s.windows.get_mut(&WindowId(1)).unwrap().chrome = false;
    s.windows.get_mut(&WindowId(1)).unwrap().client_pixels = Some(ClientBufferPixels { width: 120, height: 160, scale: 1, pixels: [180u8, 40, 40, 255].repeat(120 * 160) });
    // the clock: opaque, top right, clear of the popover
    let clock = Rect { x: 1100, y: 40, width: 120, height: 40 };
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(3), ShellKind::TopBar, clock, 20, 0, None, "sankasi-clock".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(3), ClientBufferPixels { width: clock.width, height: clock.height, scale: 1, pixels: [clock_ink, clock_ink, clock_ink, 255].repeat((clock.width * clock.height) as usize) });
    s
}

#[test]
fn bl1874_a_clock_updating_beside_the_popover_runs_no_blur_that_frame() {
    glass::clear_glass_cache();
    let mut s = with_window_and_clock(1150, 10);
    shoot(&s); // the first frame blurs the popover's backdrop
    glass::reset_blur_passes();
    for tick in 0..30u8 {
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(3), ClientBufferPixels { width: 120, height: 40, scale: 1, pixels: [tick * 3 + 20, 60, 60, 255].repeat(120 * 40) });
        shoot(&s);
    }
    assert_eq!(counters(), (0, 0), "a widget beside (not under) the popover costs no blur pass and no blurred pixel");
}

#[test]
fn bl1874_moving_a_window_under_the_popover_blurs_only_the_overlap_and_its_reach() {
    glass::clear_glass_cache();
    // the window starts clear of the popover (x 1150..1270) and moves left into its right edge (x 1040..1160: it overlaps 1040..1100)
    let before = with_window_and_clock(1150, 10);
    shoot(&before);
    glass::reset_blur_passes();
    let after = with_window_and_clock(1040, 10);
    shoot(&after);
    let (passes, pixels) = counters();
    let region = (POPOVER.width * POPOVER.height) as u64;
    assert_eq!(passes, 1, "the backdrop under the popover changed: one blur");
    // the change under the popover is the window's overlap, x 1040..1100 by y 300..460 (60 x 160); the blur reach widens it
    let overlap = 60u64 * 160;
    // the window casts a shadow, which is backdrop change too (the shadow reaches about 64 px): reach = blur support + shadow
    // BL5028: the popover blur comes from the shipped material table (BL4916: 48 dark /
    // 52 light, was the hardcoded 36), so the reach follows material_blur.
    let radius = glass::material_blur("popover");
    let reach = glass::blur_support(radius) as u64 + 64;
    let widened = (60 + 2 * reach) * (160 + 2 * reach);
    assert!(pixels > 0, "something was blurred");
    assert!(pixels >= overlap && pixels <= widened, "blur work {pixels} px covers the overlap {overlap} and stays within it widened by the reach ({widened})");
    // BL5028: with the BL4916 48 px popover blur the widened reach legitimately covers
    // close to half the region, so the old "one third" cut is stale; the bound that
    // still catches a whole-region reblur is the widened bound asserted above plus
    // staying under the full region.
    assert!(pixels < region, "far less than the whole region ({region}): {pixels}");
    // and the result equals what a blur of the whole region would give (the cached image is stitched exactly where it changed)
    glass::clear_glass_cache();
    let fresh = shoot(&after);
    let stitched = {
        glass::clear_glass_cache();
        shoot(&before);
        shoot(&after)
    };
    let worst = fresh.iter().zip(&stitched).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 6, "the stitched blur matches a full blur to within rounding: worst channel difference {worst}");
}
