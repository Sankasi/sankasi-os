//! BL9872: the bar's enlarged icons are drawn in a transparent overlay as wide as the output. Hovering an icon changes the screen where
//! the icon is and nowhere else (a shadow round the whole surface was a dark line from edge to edge under it).
use super::*;
use crate::state::Rect;

#[test]
#[serial_test::serial(gpu)]
fn bl9872_only_the_enlarged_icon_shows_not_the_edge_of_its_overlay() {
    let (w, h, oh) = (640u32, 400u32, 64u32);
    let icon = (300u32, 10u32, 32u32);
    let layer = |s: &mut CompositorState, id, kind, rect: Rect, z, ns: &str, pixels| {
        crate::layer_shell::register_layer_surface(s, ShellSurfaceId(id), kind, rect, z, 0, None, ns.into());
        crate::layer_shell::set_layer_buffer(s, ShellSurfaceId(id), ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels });
    };
    let draw = |hovered: bool| {
        let mut s = CompositorState::new(OutputConfig { name: "BL9872".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
        s.cursor_position = (-50.0, -50.0);
        layer(&mut s, 1, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, "bl9872-plate", [200u8, 205, 210, 255].repeat((w * h) as usize));
        if hovered {
            let px = (0..w * oh).flat_map(|i| {
                let (x, y) = (i % w, i / w);
                if (icon.0..icon.0 + icon.2).contains(&x) && (icon.1..icon.1 + icon.2).contains(&y) { [20, 120, 220, 255] } else { [0; 4] }
            }).collect();
            layer(&mut s, 2, ShellKind::Launcher, Rect { x: 0, y: 0, width: w, height: oh }, 50, "sankasi-dock-tooltip", px);
        }
        let mut g = gpu(w, h).expect("BL9872 needs surfaceless EGL");
        g.frame(&s, true, 0).unwrap();
        (g.read_offscreen().unwrap(), capture_screenshot(&s).unwrap())
    };
    let ((gpu_off, cpu_off), (gpu_on, cpu_on)) = (draw(false), draw(true));
    for (name, off, on) in [("GPU", gpu_off, gpu_on), ("CPU", cpu_off, cpu_on)] {
        let mut inside = 0;
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let d = (0..3).map(|c| off[i + c].abs_diff(on[i + c])).max().unwrap();
                if (icon.0..icon.0 + icon.2).contains(&x) && (icon.1..icon.1 + icon.2).contains(&y) {
                    inside += u32::from(d > 60);
                } else {
                    assert!(d <= 2, "{name}: ({x},{y}) changed by {d} while an icon at {icon:?} is enlarged");
                }
            }
        }
        assert!(inside > icon.2 * icon.2 * 9 / 10, "{name}: the icon is drawn ({inside} px)");
    }
}
