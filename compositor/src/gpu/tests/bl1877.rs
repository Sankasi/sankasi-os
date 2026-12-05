//! BL1877: the damage of a moving window holds its shadow (the active elevation token) at the old and the new place, so no shadow
//! remnant stays behind; an update of only the window interior does not repaint the shadow margin.
use super::*;
use crate::state::{Rect, WindowId};

fn shadow_rect(s: &CompositorState, id: WindowId) -> Rect {
    let ws = &s.windows[&id];
    let look = crate::shell::SsdLook::for_state(s);
    let f = crate::ssd::edge_rect(ws);
    let style = crate::windows::motion::ShadowStyle::of(ws, &look);
    let (mx, my, mw, mh) = crate::windows::motion::shadow_extent(f.width, f.height, style, 1);
    Rect { x: f.x + mx, y: f.y + my, width: mw, height: mh }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1877_a_window_move_damages_old_and_new_shadow_and_an_interior_update_leaves_the_margin() {
    let (w, h) = (1280u32, 800u32);
    let mut s = CompositorState::new(OutputConfig { name: "BL1877".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = false;
    s.cursor_position = (-100.0, -100.0);
    let bg = ShellSurfaceId(18770);
    crate::layer_shell::register_layer_surface(&mut s, bg, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, String::new());
    crate::layer_shell::set_layer_buffer(&mut s, bg, ClientBufferPixels { width: w, height: h, scale: 1, pixels: [90u8, 100, 120, 255].repeat((w * h) as usize) });
    let id = WindowId(1877);
    let at = Rect { x: 400, y: 300, width: 360, height: 240 };
    crate::windows::add_window(&mut s, id, "BL1877".into(), at, "com.test.bl1877".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.chrome = true;
    ws.focus_t = None;
    let mut pixels = Vec::new();
    for y in 0..at.height {
        for x in 0..at.width {
            pixels.extend_from_slice(&[(x % 173 + 40) as u8, (y % 151 + 50) as u8, 137, 255]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.motion.seen.insert(id);
    let mut g = gpu(w, h).expect("BL1877 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    g.frame(&s, true, 0).unwrap();

    // move 40 px
    let old_shadow = shadow_rect(&s, id);
    s.windows.get_mut(&id).unwrap().geometry.x += 40;
    let new_shadow = shadow_rect(&s, id);
    assert_eq!(new_shadow.x - old_shadow.x, 40);
    assert!(old_shadow.width > at.width + 20, "the active token gives the window a real shadow margin");
    g.frame(&s, true, 0).unwrap();
    let regions = g.last_damage.clone().expect("a move has bounded damage");
    let bound = regions.iter().copied().reduce(damage::bounding).unwrap();
    assert!(damage::contains(&bound, &old_shadow), "damage {bound:?} holds the old shadow {old_shadow:?}");
    assert!(damage::contains(&bound, &new_shadow), "damage {bound:?} holds the new shadow {new_shadow:?}");
    let actual = g.read_offscreen().unwrap();
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    let reference = g.read_offscreen().unwrap();
    assert_eq!(actual.chunks_exact(4).zip(reference.chunks_exact(4)).filter(|(a, b)| a != b).count(), 0, "no shadow remnant: the partial frame equals a whole render");

    // interior-only update: rows 100..120 of the client change
    let frame = crate::ssd::edge_rect(&s.windows[&id]);
    let shadow = shadow_rect(&s, id);
    let ws = s.windows.get_mut(&id).unwrap();
    let cb = ws.client_pixels.as_mut().unwrap();
    let row = (cb.width * 4) as usize;
    for p in cb.pixels[100 * row..120 * row].chunks_exact_mut(4) {
        p.copy_from_slice(&[250, 20, 20, 255]);
    }
    ws.client_prev = ws.client_seq;
    ws.client_seq = crate::state::next_commit();
    ws.client_rows = Some((100, 120));
    g.frame(&s, true, 0).unwrap();
    let regions = g.last_damage.clone().expect("an interior update has bounded damage");
    assert!(!regions.is_empty());
    let bound = regions.iter().copied().reduce(damage::bounding).unwrap();
    assert!(damage::contains(&frame, &bound), "interior damage {bound:?} stays inside the window frame {frame:?}");
    assert!(shadow.width > frame.width, "and the shadow margin is outside it");
}
