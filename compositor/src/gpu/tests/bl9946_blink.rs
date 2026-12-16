//! BL9946 (owner, PC5): the level display blinked: single frames came out without it while it was up.
use super::*;
use crate::level_osd::Level;

fn commit(s: &mut CompositorState, id: u64, rows: Option<(u32, u32)>, v: u8) {
    let ws = s.windows.get_mut(&crate::state::WindowId(id)).unwrap();
    let cb = ws.client_pixels.as_mut().unwrap();
    let row = cb.width as usize * 4;
    let (a, b) = rows.unwrap_or((0, cb.height));
    for p in cb.pixels[a as usize * row..b as usize * row].chunks_exact_mut(4) {
        p.copy_from_slice(&[v, v, v, 255]);
    }
    ws.client_prev = ws.client_seq;
    ws.client_seq = crate::state::next_commit();
    ws.client_rows = rows;
}

#[test]
#[serial_test::serial(gpu)]
fn bl9946_every_frame_has_the_level_display_while_it_is_up() {
    for display in [false, true] {
        let mut s = state(1280, 800);
        layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, 640, 400), 1, 255, 37);
        add_window(&mut s, 7, (0, 28), (640, 372), true);
        let ctx = GlContext::new(None).unwrap();
        let t = |gl: &glow::Context| OffscreenTarget::new(gl, 1280, 800).unwrap();
        let target = if display {
            Target::Display((0..2).map(|_| (t(&ctx.gl).fb, None)).collect())
        } else {
            Target::Offscreen(t(&ctx.gl))
        };
        let mut g = GpuCompositor::new(ctx, target, (1280, 800), true).unwrap();
        let (x, y, w, h) = crate::shell::osd::pill_rect(1280, 800, 2);
        commit(&mut s, 7, None, 30);
        let mut r = 12345u32;
        let mut rnd = |n: u32| { r = r.wrapping_mul(1103515245).wrapping_add(12345); (r >> 8) % n };
        let mut missing = Vec::new();
        for f in 0..240usize {
            // up at full opacity for all of the run
            if f % 8 == 0 {
                s.volume_osd = None;
                s.show_level_for_key(Level::Volume { percent: 100, muted: false });
            }
            s.volume_osd.as_mut().unwrap().at = std::time::Instant::now() - std::time::Duration::from_millis(400);
            let what = rnd(5);
            let mut full = true;
            match what {
                0 => { let a = rnd(700); commit(&mut s, 7, Some((a, a + 1 + rnd(40))), 30) }
                1 => { s.cursor_position = (rnd(640) as f64, rnd(400) as f64); full = false }
                2 => commit(&mut s, 7, None, 30),
                3 => { let a = rnd(700); commit(&mut s, 7, Some((a, a + 1 + rnd(40))), 30); full = false }
                _ => { s.cursor_position = (300.0 + rnd(40) as f64, 330.0 + rnd(40) as f64) }
            }
            g.frame(&s, full, f % 2).unwrap();
            let px = if display { crate::gpu::last_gpu_frame(1280, 800).unwrap() } else { g.read_offscreen().unwrap() };
            // the bar is full: its middle row holds light segments
            let lit = (x..x + w).filter(|c| px[(((y + h / 2) * 1280 + c) * 4) as usize] > 150).count();
            if lit < 60 {
                missing.push((f, what, lit));
            }
        }
        assert!(missing.is_empty(), "display {display}: {} of 240 frames without it (frame, change, lit): {:?}", missing.len(), &missing[..missing.len().min(12)]);
    }
}
