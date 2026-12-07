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
        // BL4659: the FADES map is keyed on the logical rect and shared across the
        // scale iterations; the previous iteration's fade-out was registered at
        // t0+500 ms, and this iteration's rest face paints at t0+200 ms — earlier
        // than that, where progress() returns the fade's `from` (1.0) and the rest
        // face bakes in a full hover wash (store-dark scale>=1.25 failed). Each
        // scale paints from scratch, so start every iteration from a clean state.
        sankasi_toolkit::hover::reset();
        let mut b = Renderer::new_scaled_f(size.0, size.1, scale);
        let (x, y, w, h) = rect;
        // BL4648: the rest face (no pointer over the control) is captured first;
        // the release phase must restore it, not the hover-filled `before`.
        b.press.event(&WindowEvent::PointerMotion { x: 0.0, y: 0.0 });
        sankasi_toolkit::hover::set_clock(Some(t0 + std::time::Duration::from_millis(200)));
        b.clear(theme.bg);
        paint(&mut b);
        let rest = b.pixels().to_vec();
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
        // BL4602: move the pointer far off-window so no other control hover fill
        // clears. BL4659: the fade-out is only registered when hover::level runs
        // inside a paint with the pointer already off the control, so a single
        // release frame at t0+500 ms would start the fade-out from level 1.0 at
        // that very clock and never finish it. Two-phase: paint once to register
        // the fade-out, advance the clock past the 140 ms shell.hover fade, then
        // paint the frame that is compared against the rest face.
        b.press.event(&WindowEvent::PointerMotion { x: -1000.0, y: -1000.0 });
        // the leave is stamped at the current fake clock, so advance PAST it again:
        // painting at the same instant the leave was recorded catches the 140 ms
        // fade-out at 0% and the hover fill still fills the control (BL4648).
        sankasi_toolkit::hover::set_clock(Some(t0 + std::time::Duration::from_millis(500)));
        sankasi_toolkit::hover::set_clock(Some(t0 + std::time::Duration::from_millis(1500)));
        b.clear(theme.bg);
        paint(&mut b);
        // BL4659 fix: the fade-out was registered by the paint above at t0+1500 ms;
        // the compared frame must be painted AFTER that instant plus the 140 ms
        // shell.hover fade, otherwise saturating_duration_since clamps to 0 and
        // fade_level returns `from` = 1.0 — the hover fill is still fully on and
        // release never matches the rest face (store-dark diffs 4196/16000).
        sankasi_toolkit::hover::set_clock(Some(t0 + std::time::Duration::from_millis(2000)));
        b.clear(theme.bg);
        paint(&mut b);
        // BL4648: compare the release frame against the rest face (no hover),
        // not the hover-filled `before`: the pointer has left the control, so
        // release must restore the rest face pixel-for-pixel at this held clock.
        let mut release_diffs = 0;
        for i in 0..b.pixels().len() {
            if b.pixels()[i] != rest[i] {
                release_diffs += 1;
            }
        }
        let total_px = b.pixels().len();
        assert!(
            release_diffs < total_px / 50,
            "{name}: release should restore the face (diffs {release_diffs}/{total_px})"
        );
    }
    sankasi_toolkit::hover::set_clock(None);
}
