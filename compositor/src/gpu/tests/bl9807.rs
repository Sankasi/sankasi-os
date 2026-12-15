//! BL9807 (PC5 14 Dec 15:35: with the overview open the compositor drew 6 to 9 frames a second, ~115 ms each, and libinput
//! warned "event processing lagging behind by 96ms"): a GPU client committing while the overview is open (the owner's
//! Claude window, ~8 commits a second) had its thumbnail made again on the CPU each time, its 2560x1520 dmabuf read back
//! out of GPU memory and uploaded again. Its new content is now drawn into the thumbnail on the GPU; and the CPU snapshot
//! maps a scale-2 buffer one to one (it showed the window's top-left quarter at twice its size).
use super::*;
use crate::state::{Rect, WindowId};

fn gradient(w: u32, h: u32, band: Option<(u32, u32)>) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            if band.is_some_and(|(a, b)| y >= a && y < b) {
                px.extend_from_slice(&[230, (x % 97) as u8, 40, 255]);
            } else {
                px.extend_from_slice(&[(x / 4) as u8, (y / 4) as u8, 120, 255]);
            }
        }
    }
    px
}

fn state_at_scale_2() -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig { name: "BL9807".into(), physical_size: (1600, 1000), scale: 2.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-100.0, -100.0);
    let id = WindowId(9805);
    let at = Rect { x: 100, y: 80, width: 200, height: 150 };
    crate::windows::add_window(&mut s, id, "BL9807".into(), at, "com.test.bl9807".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.chrome = true;
    ws.focus_t = None;
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.motion.seen.insert(id);
    (s, id)
}

#[test]
fn bl9807_a_the_snapshot_copies_a_scale_2_buffer_one_to_one() {
    let (mut s, id) = state_at_scale_2();
    let (bw, bh) = (400u32, 300u32);
    s.windows.get_mut(&id).unwrap().client_pixels = Some(ClientBufferPixels { width: bw, height: bh, scale: 2, pixels: gradient(bw, bh, None) });
    let look = crate::shell::SsdLook::for_state(&s);
    let ws = &s.windows[&id];
    let snap = crate::windows::motion::snapshot_opacity(ws, 2, &look, 1.0);
    let (place, _) = crate::windows::motion::snapshot_client_place(ws, 2).expect("a scale-2 buffer filling the geometry is placed 1:1");
    assert_eq!((place.width, place.height), (bw, bh));
    for &(bx, by) in &[(20u32, 150u32), (200, 150), (360, 150), (200, 20), (200, 250), (399, 299)] {
        let i = ((((place.y as u32) + by) * snap.width + place.x as u32 + bx) * 4) as usize;
        let got = &snap.pixels[i..i + 3];
        let want = [(bx / 4) as u8, (by / 4) as u8, 120];
        // the bottom corners are cut: the last pixel is checked only where the corner leaves it
        if (bx, by) == (399, 299) && snap.pixels[i + 3] < 255 {
            continue;
        }
        assert_eq!(got, want, "buffer pixel ({bx},{by}) is at its own place in the snapshot");
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl9807_b_a_gpu_client_committing_in_the_overview_is_refreshed_on_the_gpu_as_the_cpu_would_draw_it() {
    let (mut s, id) = state_at_scale_2();
    let Some(mut g) = gpu(1600, 1000) else { return };
    let (bw, bh) = (400u32, 300u32);
    let first = match g.ctx.export_test_dmabuf(bw, bh, &gradient(bw, bh, None)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("BL9807 GPU test skipped: this GL exports no dmabuf ({e})");
            return;
        }
    };
    {
        let ws = s.windows.get_mut(&id).unwrap();
        ws.client_pixels = Some(ClientBufferPixels { width: bw, height: bh, scale: 2, pixels: vec![] });
        ws.client_dmabuf = Some(std::sync::Arc::new(first));
        ws.client_seq = crate::state::next_commit();
    }
    g.frame(&s, true, 0).unwrap();
    crate::shell::overview::open(&mut s);
    assert!(s.overview.is_some());
    if !layers::overview_on_gpu() {
        eprintln!("BL9807 GPU test skipped: the overview is not on the GPU path here");
        return;
    }
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    assert_eq!(g.ov_rebuilds, 1, "opening the overview makes the thumbnail once on the CPU");

    // the client commits a new buffer (a different one, as a client turns its buffers): new content in the middle rows
    let second = g.ctx.export_test_dmabuf(bw, bh, &gradient(bw, bh, Some((60, 240)))).unwrap();
    {
        let ws = s.windows.get_mut(&id).unwrap();
        ws.client_dmabuf = Some(std::sync::Arc::new(second));
        ws.client_prev = ws.client_seq;
        ws.client_seq = crate::state::next_commit();
    }
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    assert_eq!(g.ov_rebuilds, 1, "a commit in the overview is not made again on the CPU");
    assert_eq!(g.ov_gpu_refreshes, 1, "it is drawn into the thumbnail on the GPU");
    let refreshed = g.read_offscreen().unwrap();

    // the reference: the same thumbnail made whole on the CPU
    g.ov_snaps.clear();
    g.force_whole();
    g.frame(&s, true, 0).unwrap();
    assert_eq!(g.ov_rebuilds, 2);
    let reference = g.read_offscreen().unwrap();
    let (mut differ, mut worst) = (0usize, 0u8);
    for (a, b) in refreshed.chunks_exact(4).zip(reference.chunks_exact(4)) {
        let d = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        worst = worst.max(d);
        if d > 3 {
            differ += 1;
        }
    }
    assert_eq!(differ, 0, "the GPU-refreshed overview equals the CPU-made one (worst channel difference {worst})");
    // and the new content is really there: the thumbnail shows the red band
    assert!(refreshed.chunks_exact(4).filter(|p| p[0] > 200 && p[2] < 80).count() > 50, "the committed content shows in the thumbnail");
}
