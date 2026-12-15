//! BL9803 (PC5 14 Dec 13:08: "CG2: GPU composition failed; the CPU draws from now on error=no texture for layer
//! 0x100000400000021"): a layer whose texture is gone while a cache says it is uploaded is a typed `MissingLayer`, which
//! the backend answers by forgetting the caches and drawing again on the GPU; and a window that still exists never loses
//! its textures to the end-of-frame eviction, while a closed one's are freed.
use super::*;
use crate::state::{Rect, WindowId};

fn desktop(w: u32, h: u32) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig { name: "BL9803".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-100.0, -100.0);
    let bg = ShellSurfaceId(98030);
    crate::layer_shell::register_layer_surface(&mut s, bg, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, String::new());
    crate::layer_shell::set_layer_buffer(&mut s, bg, ClientBufferPixels { width: w, height: h, scale: 1, pixels: [90u8, 100, 120, 255].repeat((w * h) as usize) });
    let id = WindowId(9803);
    let at = Rect { x: 200, y: 150, width: 360, height: 240 };
    crate::windows::add_window(&mut s, id, "BL9803".into(), at, "com.test.bl9803".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.chrome = true;
    ws.focus_t = None;
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: [30u8, 160, 90, 255].repeat((at.width * at.height) as usize) });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.motion.seen.insert(id);
    (s, id)
}

#[test]
#[serial_test::serial(gpu)]
fn bl9803_a_a_lost_layer_is_typed_and_redrawn_on_the_gpu_after_forgetting_the_caches() {
    let (w, h) = (800u32, 600u32);
    let (s, id) = desktop(w, h);
    let mut g = gpu(w, h).expect("BL9803 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    let reference = g.read_offscreen().unwrap();
    let lid = (1u64 << 56) | (id.0 << 2);
    assert!(g.scene.layer_texture(lid | 1).is_ok(), "the decoration's K texture is uploaded");
    // what PC5 hit: the texture goes while `deco` still says the decoration is current
    let keep: std::collections::HashSet<u64> = std::collections::HashSet::new();
    g.scene.retain_layers(&g.ctx.gl, &keep);
    g.force_whole();
    let err = g.frame(&s, true, 0).expect_err("drawing a layer without its texture fails");
    let missing = err.chain().find_map(|c| c.downcast_ref::<MissingLayer>()).copied();
    assert!(missing.is_some(), "the failure is the typed MissingLayer the backend recovers from, not a GPU error: {err:#}");
    // the backend's answer: forget the caches, draw the whole frame again on the GPU
    g.forget_uploads();
    g.frame(&s, true, 0).expect("the GPU draws again once the caches are forgotten");
    let again = g.read_offscreen().unwrap();
    assert_eq!(again.chunks_exact(4).zip(reference.chunks_exact(4)).filter(|(a, b)| a != b).count(), 0, "the same frame as before the loss");
}

#[test]
#[serial_test::serial(gpu)]
fn bl9803_b_a_live_window_keeps_its_textures_and_a_closed_one_frees_them() {
    let (w, h) = (800u32, 600u32);
    let (mut s, id) = desktop(w, h);
    let mut g = gpu(w, h).expect("BL9803 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    let lid = (1u64 << 56) | (id.0 << 2);
    assert!(g.scene.layer_texture(lid).is_ok() && g.scene.layer_texture(lid | 1).is_ok());
    // frames that do not list it (it is on another workspace): its textures stay, so coming back needs no upload the
    // decoration cache would skip
    assert!(crate::windows::move_window_to_workspace(&mut s, id, 1), "moved to workspace 2");
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    g.frame(&s, true, 0).unwrap();
    assert!(g.scene.layer_texture(lid | 1).is_ok(), "a live window's decoration survives the frames that skip it");
    assert!(crate::windows::move_window_to_workspace(&mut s, id, 0), "back on workspace 1");
    s.retained.entering.clear();
    s.retained.exiting.clear();
    g.force_whole();
    g.frame(&s, true, 0).expect("drawn again from the kept textures");
    // closed: its textures go
    crate::windows::remove_window(&mut s, id);
    s.retained.exiting.clear();
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    assert!(g.scene.layer_texture(lid).is_err() && g.scene.layer_texture(lid | 1).is_err(), "a closed window's textures are freed");
}
