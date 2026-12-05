//! BL2761: leaving out what windows above cover (the shadow and the client blit of a window under opaque windows) changes nothing
//! that shows: the frame is the same bytes with and without it, at scale 1 and 2, with frosted title bars.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};

fn state(scale: f64, w: u32, h: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "T".into(), physical_size: (w, h), scale, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.shell_surfaces.clear();
    s
}

fn window(s: &mut CompositorState, id: u64, at: Rect, colour: [u8; 4]) {
    let wid = WindowId(id);
    crate::windows::add_window(s, wid, format!("W{id}"), at, format!("com.test.w{id}"));
    s.motion.active.remove(&wid);
    s.motion.seen.insert(wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = true;
    // a texture, so a wrong skip shows
    let mut px = Vec::with_capacity((at.width * at.height * 4) as usize);
    for y in 0..at.height {
        for x in 0..at.width {
            px.extend_from_slice(&[colour[0].wrapping_add((x % 41) as u8), colour[1].wrapping_add((y % 37) as u8), colour[2], colour[3]]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: px });
    ws.client_seq = crate::state::next_commit();
}

fn render(s: &CompositorState, hide: bool) -> Vec<u8> {
    motion::NO_HIDDEN.with(|f| f.set(!hide));
    let (w, h) = s.output.physical_size;
    let mut px = vec![0u8; (w * h * 4) as usize];
    for p in px.chunks_exact_mut(4) {
        p.copy_from_slice(&[30, 40, 50, 255]);
    }
    motion::draw_windows(&mut px, w, h, s, s.output.buffer_scale(), true);
    motion::NO_HIDDEN.with(|f| f.set(false));
    px
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome, frosted title bars of their own.
#[test]
fn bl2761_leaving_out_what_windows_above_cover_does_not_change_the_frame() {
    crate::window_acrylic::set_enabled_for_test(false);
    bl2761_body();
}

/// BL4434 (window acrylic on, the shipped default): a title bar's acrylic blurs the frame under it as drawn so far; what a window above covers
/// is still left out of the windows below, except where an acrylic pane blurs it, so the frame is the same bytes.
#[test]
fn bl4434_leaving_out_what_windows_above_cover_does_not_change_the_acrylic_frame() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl2761_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl2761_body() {
    for (scale, w, h) in [(1.0, 1280u32, 800u32), (2.0, 2560, 1600)] {
        let mut s = state(scale, w, h);
        // overlapping opaque windows, the lower ones partly under the upper, one wide enough to show its shadow and bar all round
        window(&mut s, 1, Rect { x: 40, y: 60, width: 700, height: 420 }, [200, 80, 60, 255]);
        window(&mut s, 2, Rect { x: 200, y: 140, width: 640, height: 400 }, [60, 160, 90, 255]);
        window(&mut s, 3, Rect { x: 120, y: 260, width: 520, height: 340 }, [70, 90, 200, 255]);
        window(&mut s, 4, Rect { x: 420, y: 100, width: 600, height: 460 }, [220, 200, 60, 255]);
        let with = render(&s, true);
        let without = render(&s, false);
        // and again with it left out: the glass cache the first frame filled must not be what makes the two agree
        let again = render(&s, true);
        assert!(with == again, "scale {scale}: the same frame twice");
        let differing = with.iter().zip(&without).filter(|(a, b)| a != b).count();
        assert_eq!(differing, 0, "scale {scale}: {differing} bytes differ when what windows above cover is left out");
        // the scene is not trivially empty
        assert!(with.chunks_exact(4).any(|p| p[..3] == [200, 80, 60] || (p[0] >= 200 && p[1] < 120)), "the lowest window shows");
    }
}
