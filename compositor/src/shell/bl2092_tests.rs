//! BL2092: a live capture of Alt+Tab over two tiled windows: the seam between the tiles, which is sharp on the desktop, is no stronger
//! than 40 % of that inside the switcher's frosted panel, and each card's preview fills most of its tile.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
/// The two tiles' flat contents: far apart in luma, and colours nothing else in the switcher uses.
const LEFT: [u8; 3] = [210, 40, 190];
const RIGHT: [u8; 3] = [230, 220, 60];

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

fn flat(w: u32, h: u32, c: [u8; 3]) -> ClientBufferPixels {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..w * h {
        px.extend([c[0], c[1], c[2], 255]);
    }
    ClientBufferPixels { width: w, height: h, scale: 1, pixels: px }
}

/// Two windows tiled side by side under the top bar, the switcher open over them.
fn two_tiles(switcher_open: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2092".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.active_theme = crate::theme::Theme::default();
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    s.windows.clear();
    for (id, x, c) in [(1u64, 0i32, LEFT), (2, (W / 2) as i32, RIGHT)] {
        crate::windows::add_window(&mut s, WindowId(id), format!("Tile {id}"), Rect { x, y: 28, width: W / 2, height: H - 28 }, format!("org.example.tile{id}"));
        let ws = s.windows.get_mut(&WindowId(id)).unwrap();
        ws.geometry = Rect { x, y: 28, width: W / 2, height: H - 28 };
        ws.focus_t = None;
        ws.client_pixels = Some(flat(W / 2, H - 28, c));
    }
    s.motion.active.clear();
    s.motion.ghosts.clear();
    if switcher_open {
        crate::windows::switcher_step(&mut s, false, false);
    }
    s
}

/// How sharp the seam at x = W/2 is in rows `y0..y1`: the largest luma step between neighbouring pixels within 6 px of it, averaged over the rows.
fn seam(frame: &[u8], y0: u32, y1: u32) -> f64 {
    let mut total = 0.0;
    for y in y0..y1 {
        let mut best: f64 = 0.0;
        for x in W / 2 - 6..W / 2 + 6 {
            let a = luma(&frame[((y * W + x) * 4) as usize..][..4]);
            let b = luma(&frame[((y * W + x + 1) * 4) as usize..][..4]);
            best = best.max((a - b).abs());
        }
        total += best;
    }
    total / (y1 - y0) as f64
}

fn is_colour(p: &[u8], c: [u8; 3]) -> bool {
    // BL3951: a tile that is not selected recedes at 0.70: its preview is the colour at 70 % over the panel behind it
    (0..3).all(|k| (p[k] as i32 - c[k] as i32).abs() < 8) || (0..3).all(|k| (p[k] as i32 - (c[k] as f32 * 0.7 + 12.0) as i32).abs() < 24)
}

fn check(label: &str, closed: &[u8], open: &[u8]) {
    // on the desktop (switcher closed) the seam is as sharp as the colours make it
    let on_desktop = seam(closed, 100, 140);
    assert!(on_desktop > 60.0, "{label}: the two tiles meet in a sharp seam on the desktop: {on_desktop}");
    let (panel, cards, _) = switcher::layout_sizes(&[(switcher::tile_width(W / 2, H - 28), 224); 2], 0, W, H);
    // outside the panel (rows above it) the seam is still there, only dimmed by the scrim
    assert!(panel.y > 150, "the panel leaves room above it: {panel:?}");
    let outside = seam(open, 100, 140);
    // inside the panel, in its frosted band above the cards
    let inside = seam(open, panel.y as u32 + 4, panel.y as u32 + 14);
    eprintln!("BL2092 {label} seam: desktop {on_desktop:.1}, outside the panel {outside:.1}, inside {inside:.1} ({:.0} %)", inside / outside * 100.0);
    assert!(outside > 40.0, "{label}: the workspace behind the panel keeps its seam (dimmed): {outside}");
    assert!(inside <= 0.40 * outside, "{label}: the seam inside the panel ({inside:.1}) is at most 40% of the one outside ({outside:.1})");

    // each preview covers at least 75% of its tile (the well in its card) along width or height
    let m = switcher::test_preview_metrics(H);
    let inset = m.0 as i32;
    for (i, (card, colour)) in cards.iter().zip([LEFT, RIGHT]).enumerate() {
        let well = Rect { x: card.x + inset, y: card.y + inset, width: card.width - 2 * inset as u32, height: card.height - m.0 - (m.2 - m.0 - m.1) };
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in well.y..well.y + well.height as i32 {
            for x in well.x..well.x + well.width as i32 {
                if is_colour(&open[((y as u32 * W + x as u32) * 4) as usize..][..3], colour) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        assert!(x1 >= x0, "{label}: card {i} shows its window's preview");
        let (cw, ch) = ((x1 - x0 + 1) as f32 / well.width as f32, (y1 - y0 + 1) as f32 / well.height as f32);
        assert!(cw >= 0.75 || ch >= 0.75, "{label}: card {i}'s preview covers {:.0}% of the tile's width and {:.0}% of its height", cw * 100.0, ch * 100.0);
    }
}

#[test]
fn bl2092_the_seam_between_two_tiles_fades_inside_the_switcher_panel_and_each_preview_fills_its_tile() {
    let closed = capture_screenshot(&two_tiles(false)).unwrap();
    let open = capture_screenshot(&two_tiles(true)).unwrap();
    check("cpu", &closed, &open);
}

#[test]
fn bl2092_the_gpu_frame_does_the_same() {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let frame = |s: &CompositorState| -> Option<Vec<u8>> {
        let ctx = GlContext::new(None).ok()?;
        let target = OffscreenTarget::new(&ctx.gl, W, H).ok()?;
        let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true).ok()?;
        gpu.frame(s, true, 0).ok()?;
        gpu.read_offscreen()
    };
    let (Some(closed), Some(open)) = (frame(&two_tiles(false)), frame(&two_tiles(true))) else {
        eprintln!("BL2092: no EGL context; GPU half skipped");
        return;
    };
    check("gpu", &closed, &open);
}
