use super::*;
#[test]
#[serial_test::serial(gpu)]
fn bl1227_fallback_shader_uses_shared_frost_with_sharp_client_ink() {
    use crate::shell::glass;
    for dark in [true, false] {
        let (w, h) = (128, 64);
        let mut g = gpu(w, h).expect("BL1227 requires measured EGL output");
        let rect = Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        let ink = [18, 21, 25, 184];
        let mut client = ink.repeat((w * h) as usize);
        for y in 10..40 {
            for x in 10..14 {
                let i = ((y * w + x) * 4) as usize;
                client[i..i + 4].copy_from_slice(&[245, 245, 245, 255]);
            }
        }
        g.scene
            .upload_overlay(&g.ctx.gl, &client, w, h, None)
            .unwrap();
        let mut measured = Vec::new();
        for color in [
            [160u8, 160, 160, 255],
            [240, 240, 240, 255],
            [160, 210, 245, 255],
        ] {
            let raw = color.repeat((w * h) as usize);
            g.scene.upload_base(&g.ctx.gl, &raw, w, h, None).unwrap();
            g.scene.upload_blur(&g.ctx.gl, &raw, w, h).unwrap();
            let mut expected = raw.clone();
            glass::prepare_bar_backdrop(&mut expected, dark);
            let target = match &g.target {
                Target::Offscreen(t) => t.fb,
                _ => unreachable!(),
            };
            g.scene
                .draw(
                    &g.ctx.gl,
                    Some(target),
                    &SceneInputs {
                        size: (w, h),
                        cursor: None,
                        overlay: Some(scene::OverlayPlace {
                            rect,
                            blur: Some(rect),
                            material: Some((glass::bar_saturation(), Some(dark))),
                            noise: 0.0,
                            clamp: None,
                        }),
                        adjust: Default::default(),
                    },
                )
                .unwrap();
            let actual = g.read_offscreen().unwrap();
            for (x, y) in [(60, 30), (11, 20)] {
                let i = ((y * w + x) * 4) as usize;
                for c in 0..3 {
                    let alpha = client[i + 3] as u32;
                    let want = (client[i + c] as u32
                        + (expected[i + c] as u32 * (255 - alpha) + 127) / 255)
                        .min(255) as u8;
                    assert!(actual[i+c].abs_diff(want)<=1,"BL1227: fallback frost/foreground differs from the shared CPU material dark={dark}: got={} want={want}",actual[i+c]);
                }
            }
            measured.push(actual[((30 * w + 60) * 4) as usize]);
        }
        assert!(
            measured[1] - measured[0] >= 12,
            "fallback must retain bright transmitted variation"
        );
    }
}
