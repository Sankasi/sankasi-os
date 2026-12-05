//! BL1639 on the GPU: a `stationary` window does not move while the new workspace slides over the outgoing picture. The slide is drawn
//! in the GPU's final copy; the stationary windows' frames are copied back from the unslid frame over it (the software frame does the
//! same, `shell::capture_screenshot`).
use super::*;
use crate::state::WindowId;
use crate::windows::collection::{self, CollectionBehavior as B};

#[test]
#[serial_test::serial(gpu)]
fn bl1639_the_gpu_slide_leaves_a_stationary_window_in_place_and_slides_a_plain_one() {
    let (w, h) = (960u32, 640u32);
    let mut state = CompositorState::new(OutputConfig { name: "BL1639-gpu".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    state.display_modes.reduced_motion = false;
    state.cursor_position = (-100.0, -100.0);
    layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, 960, 640), 1, 255, 0);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[200, 200, 200, 255]);
    }
    let second = crate::windows::add_workspace(&mut state);
    add_window(&mut state, 71, (80, 140), (300, 220), false);
    add_window(&mut state, 72, (520, 140), (300, 220), false);
    let (plain, fixed) = (WindowId(71), WindowId(72));
    for id in [plain, fixed] {
        crate::windows::set_window_workspace(&mut state, id, Some(second));
    }
    collection::set_bits(&mut state, fixed, B::STATIONARY).unwrap();
    state.motion.active.clear();
    let Some(mut g) = gpu(w, h) else { return };
    // the slide is a 220 ms ease on the motion clock (BL2418): held still here and moved by hand, not by the wall clock
    let clock = crate::windows::motion::freeze_clock();
    g.frame(&state, true, 0).unwrap();
    crate::windows::switch_workspace(&mut state, second);
    assert!(state.workspace_from.is_some(), "the outgoing picture was taken");
    clock.advance(std::time::Duration::from_millis(60));
    assert!(crate::windows::motion::workspace_slide(&state).is_some(), "mid-slide");
    g.force_whole();
    g.frame(&state, true, 0).unwrap();
    let mid = g.read_offscreen().unwrap();
    // the unslid frame: the new workspace once the slide is over
    clock.advance(std::time::Duration::from_millis(300));
    assert!(crate::windows::motion::step_workspace_motion(&mut state), "the 220 ms slide has run");
    crate::windows::settle_workspace_transit(&mut state);
    state.workspace_from = None;
    g.force_whole();
    g.frame(&state, true, 0).unwrap();
    let settled = g.read_offscreen().unwrap();
    let region = |frame: &[u8], id: WindowId| -> Vec<u8> {
        let f = crate::windows::motion::frame_of(&state.windows[&id]);
        let (x, y, rw, rh) = ((f.x + 8) as usize, (f.y + 40) as usize, f.width as usize - 16, f.height as usize - 48);
        (y..y + rh).flat_map(|row| frame[(row * w as usize + x) * 4..(row * w as usize + x + rw) * 4].to_vec()).collect()
    };
    assert_eq!(region(&mid, fixed), region(&settled, fixed), "the stationary window is where it will stand: the GPU slide did not move it");
    assert_ne!(region(&mid, plain), region(&settled, plain), "a plain window is still sliding (the control)");
}
