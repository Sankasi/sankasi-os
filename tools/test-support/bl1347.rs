//! Native application paint fixture: pointer events -> production app painter -> pixels.
use sankasi_toolkit::{
    render::{rgb_to_u32, Renderer},
    window::WindowEvent,
    Theme,
};
pub fn exercise(
    name: &str,
    theme: &Theme,
    rect: (i32, i32, i32, i32),
    size: (u32, u32),
    mut paint: impl FnMut(&mut Renderer),
) {
    // BL4410: the controls fade their hover in over 140 ms; the face before the press and after the release are compared at one held moment
    // of the hover clock, so the press is what differs, not how far a hover fade has run in between.
    // BL4227 triage: the clock must be advanced past the 140 ms fade before painting, otherwise
    // st.hovered stays false and no hover fill paints (the toolbar test saw 0 selected pixels).
    let t0 = std::time::Instant::now();
    sankasi_toolkit::hover::set_clock(Some(t0));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut b = Renderer::new_scaled_f(size.0, size.1, scale);
        let (x, y, w, h) = rect;
        b.press.event(&WindowEvent::PointerMotion {
            x: (x + w / 2) as f64,
            y: (y + h / 2) as f64,
        });
        // Advance the hover clock past the 140 ms shell.hover fade so the hover fill is fully on.
        sankasi_toolkit::hover::set_clock(Some(t0 + std::time::Duration::from_millis(200)));
        b.clear(theme.bg);
        paint(&mut b);
        let before = b.pixels().to_vec();
        b.press.event(&WindowEvent::PointerButton {
            button: 0x110,
            pressed: true,
        });
        b.clear(theme.bg);
        paint(&mut b);
        // BL4227 triage: BL4410 replaced the old selected-token press feedback with
        // hover::control_fill, which paints the `hover` token at wash alpha (not an
        // opaque `selected` fill). Assert on changed pixels (the hover fill differs
        // from the rest state) rather than matching a specific token colour.
        let bg = rgb_to_u32(theme.bg);
        let mut changed = 0;
        let mut non_bg = 0;
        let mut total = 0;
        for py in b.px(y + 2)..b.px(y + h - 2) {
            for px in b.px(x + 2)..b.px(x + w - 2) {
                let n = py as usize * b.size_px().0 as usize + px as usize;
                changed += usize::from(b.pixels()[n] != before[n]);
                non_bg += usize::from(b.pixels()[n] != bg);
                total += 1;
            }
        }
        assert!(
            changed > total / 8 && non_bg > total / 4,
            "{name} scale={scale}: hover fill changed {changed}/{total}, non-bg {non_bg}/{total}"
        );
        println!("BL1347 {name} scale={scale} changed={changed}/{total} non_bg={non_bg}/{total}");
        if let Some(dir) = std::env::var_os("SANKASI_BL1347_EVIDENCE") {
            use std::io::Write;
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut f = std::fs::File::create(dir.join(format!("{name}-{scale}x.ppm"))).unwrap();
            let (w, h) = b.size_px();
            write!(f, "P6\n{w} {h}\n255\n").unwrap();
            let bytes: Vec<u8> = b
                .pixels()
                .iter()
                .flat_map(|p| {
                    [
                        ((p >> 16) & 255) as u8,
                        ((p >> 8) & 255) as u8,
                        (p & 255) as u8,
                    ]
                })
                .collect();
            f.write_all(&bytes).unwrap();
        }
        b.press.event(&WindowEvent::PointerButton {
            button: 0x110,
            pressed: false,
        });
        b.clear(theme.bg);
        paint(&mut b);
        assert_eq!(b.pixels(), before, "{name}: release restores the real face");
    }
    sankasi_toolkit::hover::set_clock(None);
}
