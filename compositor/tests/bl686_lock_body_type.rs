//! BL686: compare real lock-frame glyphs against the platform's 13/18 body type.
use sankasi_compositor::{
    shell::{self, ssd_paint},
    state::{CompositorState, OutputConfig, SessionLockState},
};

#[test]
fn lock_password_and_unlock_are_real_thirteen_pixel_glyphs_on_eighteen_pixel_lines() {
    for scale in [1, 2] {
        let (w, h) = (800 * scale, 600 * scale);
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (w, h),
            scale: scale as f64,
            ..Default::default()
        });
        state.session_lock_state = SessionLockState::Locked;
        state.active_user = "alice".into();
        let actual = shell::lock_frame(&state, w, h, scale);
        let k = scale as f32;
        let cx = w as f32 / 2.0;
        let card_top = h as f32 / 2.0 - 40.0 * k;
        for (label, offset, weight, surface, foreground) in [
            ("Password", 161.0, 500.0, [34, 45, 56, 255], [160, 170, 180]),
            ("Unlock", 221.0, 700.0, [99, 179, 237, 255], [16, 24, 32]),
        ] {
            let mut reference = surface.repeat((w * h) as usize);
            let field_w = 272.0 * k;
            ssd_paint::draw_line(
                &mut reference,
                w,
                h,
                label,
                13.0 * k,
                weight,
                cx - field_w / 2.0,
                field_w,
                card_top + offset * k,
                18.0 * k,
                foreground,
            );
            let mut glyph_pixels = 0;
            for y in (card_top + offset * k) as u32..(card_top + (offset + 18.0) * k) as u32 {
                for x in (cx - 100.0 * k) as u32..(cx + 100.0 * k) as u32 {
                    let index = ((y * w + x) * 4) as usize;
                    let expected = &reference[index..index + 4];
                    glyph_pixels += usize::from(expected != surface);
                    assert_eq!(&actual[index..index + 4], expected,
                        "{label} at {scale}x must use the platform's 13 px glyphs and centered 18 px line, pixel {x},{y}");
                }
            }
            assert!(
                glyph_pixels > 30,
                "the reference must contain actual rasterized text"
            );
        }
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bl686-lock-body-{scale}x.png"));
        image::save_buffer(path, &actual, w, h, image::ColorType::Rgba8).unwrap();
    }
}
