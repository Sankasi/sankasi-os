//! BL2429: Reduce Transparency makes every glass material a solid surface (depth-text-glass.md section 4.4): the top bar, the
//! launcher and a bar popover, drawn over a checkerboard wallpaper by the compositor's frame, show nothing of the wallpaper through them,
//! carry no blur and no grain (every interior pixel is the one tint colour at full alpha), and with the setting off the same surfaces are
//! translucent (the wallpaper's pattern shows through), so the test would notice if the setting did nothing.
use sankasi_compositor::shell;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

const W: u32 = 1280;
const H: u32 = 720;
const TINT: [u8; 3] = [24, 30, 38];

fn scene(reduce: bool) -> (CompositorState, Vec<(&'static str, Rect)>) {
    let mut st = CompositorState::new(OutputConfig { name: "BL2429".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    st.display_modes.reduced_transparency = reduce;
    // the pointer is somewhere that is not over a surface
    st.cursor_position = (1200.0, 690.0);
    let mut layer = |st: &mut CompositorState, id: u64, kind: ShellKind, rect: Rect, z: u32, ns: &str, pixels: Vec<u8>, drawn: bool| {
        sankasi_compositor::layer_shell::register_layer_surface(st, ShellSurfaceId(id), kind, rect, z, 0, None, ns.into());
        let ss = st.shell_surfaces.get_mut(&ShellSurfaceId(id)).unwrap();
        ss.client_drawn = drawn;
        ss.client_pixels = Some(ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels });
    };
    // a wallpaper of 8 px black and white squares: any backdrop that reaches the surfaces shows as a pattern
    let mut wall = vec![255u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let v = if (x / 8 + y / 8) % 2 == 0 { 20 } else { 235 };
            let i = ((y * W + x) * 4) as usize;
            wall[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
    layer(&mut st, 1, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, "wallpaper", wall, true);
    // the glass materials' tint at 70 percent alpha (premultiplied), as the bar, the launcher and the popover commit it
    let glass = |r: Rect| {
        let mut px = vec![0u8; (r.width * r.height * 4) as usize];
        for c in px.chunks_exact_mut(4) {
            let a = 180u32;
            c.copy_from_slice(&[(TINT[0] as u32 * a / 255) as u8, (TINT[1] as u32 * a / 255) as u8, (TINT[2] as u32 * a / 255) as u8, a as u8]);
        }
        px
    };
    let rects = vec![
        ("top bar", Rect { x: 0, y: 0, width: W, height: 32 }),
        ("launcher", Rect { x: 300, y: 120, width: 640, height: 420 }),
        ("popover", Rect { x: 960, y: 40, width: 300, height: 260 }),
    ];
    layer(&mut st, 2, ShellKind::TopBar, rects[0].1, 10, "sankasi-top-bar", glass(rects[0].1), true);
    layer(&mut st, 3, ShellKind::Launcher, rects[1].1, 50, "sankasi-launcher", glass(rects[1].1), true);
    layer(&mut st, 4, ShellKind::Launcher, rects[2].1, 50, "sankasi-calendar", glass(rects[2].1), true);
    (st, rects)
}

/// The distinct colours in the middle of `r` (a margin keeps the edge, shadow and rounded corners out).
fn interior(frame: &[u8], r: Rect) -> std::collections::BTreeSet<[u8; 3]> {
    let m = 6;
    let mut set = std::collections::BTreeSet::new();
    for y in (r.y.max(0) as u32 + m)..((r.y.max(0) as u32 + r.height).saturating_sub(m).min(H)) {
        for x in (r.x as u32 + m)..((r.x as u32 + r.width).saturating_sub(m).min(W)) {
            let i = ((y * W + x) * 4) as usize;
            set.insert([frame[i], frame[i + 1], frame[i + 2]]);
        }
    }
    set
}

#[test]
fn bl2429_with_reduce_transparency_the_bar_launcher_and_popover_are_solid_with_no_blur_or_grain() {
    // off: the wallpaper's two tones reach the viewer through the glass
    let (st, rects) = scene(false);
    let frame = shell::capture_screenshot(&st).unwrap();
    for (name, r) in &rects {
        let colours = interior(&frame, *r);
        assert!(colours.len() > 1, "{name}: translucent glass shows the wallpaper through it ({} colours)", colours.len());
    }
    // on: each is one solid colour, the tint at full alpha
    let (st, rects) = scene(true);
    let frame = shell::capture_screenshot(&st).unwrap();
    for (name, r) in &rects {
        let colours = interior(&frame, *r);
        assert_eq!(colours.len(), 1, "{name}: solid, no blur, no grain, no wallpaper: {colours:?}");
        // (the fixture's premultiplication rounds down, so the tint comes back to within one level)
        let got = colours.iter().next().copied().unwrap();
        assert!((0..3).all(|i| (got[i] as i32 - TINT[i] as i32).abs() <= 1), "{name}: the tint token at alpha 1.0, got {got:?}");
    }
}
