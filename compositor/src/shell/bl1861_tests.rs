//! BL1861 (b): the launcher, a bar popover and the Alt+Tab switcher each get a backdrop blur pass on the GPU renderer at the Full tier,
//! and the Reduced tier (which has no renderer of its own) changes nothing about that. A pass counter on the live GPU frame.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, WindowId};

const W: u32 = 1280;
const H: u32 = 720;

fn scene() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1861".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 4.0, H as f64 - 4.0);
    let wall: Vec<u8> = (0..W * H).flat_map(|i| { let v = if (i % W / 80) % 2 == 0 { 210u8 } else { 30 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1861-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    // the launcher (top left) and a bar popover (top right): translucent premultiplied tint, 72 %
    for (id, ns, r) in [(2u64, "sankasi-launcher", Rect { x: 20, y: 40, width: 420, height: 300 }), (3, "sankasi-volume-menu", Rect { x: 960, y: 40, width: 240, height: 260 })] {
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(id), ShellKind::Launcher, r, 50, 0, None, ns.into());
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(id), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: [14u8, 18, 22, 184].repeat((r.width * r.height) as usize) });
    }
    for id in 1..=2 {
        crate::windows::add_window(&mut s, WindowId(id), format!("W{id}"), Rect { x: 100, y: 400, width: 300, height: 200 }, "org.example.app".into());
    }
    s
}

fn blurs(s: &CompositorState) -> Option<u64> {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let ctx = GlContext::new(None).ok()?;
    let target = OffscreenTarget::new(&ctx.gl, W, H).ok()?;
    let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true).ok()?;
    gpu.frame(s, true, 0).ok()?;
    Some(gpu.blurs)
}

#[test]
fn bl1861_launcher_popover_and_switcher_each_get_the_blur_pass_on_the_gpu() {
    let mut s = scene();
    let Some(base) = blurs(&s) else { eprintln!("BL1861: no EGL context; skipped"); return };
    // the launcher and the popover each blur their backdrop (the windows' own decoration frost counts too, so the floor is two)
    assert!(base >= 2, "launcher and popover blur: {base} passes");
    // without the popover there is exactly one pass fewer: it really is the popover that blurs
    let mut no_popover = scene();
    no_popover.shell_surfaces.remove(&ShellSurfaceId(3));
    assert_eq!(blurs(&no_popover), Some(base - 1), "the popover is one blur pass");
    let mut no_launcher = scene();
    no_launcher.shell_surfaces.remove(&ShellSurfaceId(2));
    assert_eq!(blurs(&no_launcher), Some(base - 1), "the launcher is one blur pass");
    crate::windows::switcher_step(&mut s, false, false);
    assert!(s.switcher.is_some());
    assert_eq!(blurs(&s), Some(base + 1), "the Alt+Tab sheet adds its own pass");
}

#[test]
fn bl1861_the_reduced_tier_does_not_change_what_is_drawn() {
    // the tier is reported state only (Reduced has no renderer): the frame is the same whatever label it carries
    let mut full = scene();
    full.material.tier = "full";
    let mut reduced = scene();
    reduced.material.tier = "reduced";
    assert_eq!(capture_screenshot(&full).unwrap(), capture_screenshot(&reduced).unwrap());
    // only Flat (reduced transparency) draws opaque
    let mut flat = scene();
    flat.display_modes.reduced_transparency = true;
    assert_ne!(capture_screenshot(&flat).unwrap(), capture_screenshot(&full).unwrap());
}
