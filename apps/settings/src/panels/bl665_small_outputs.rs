//! Real published modes must not disappear merely because a connector is small.
use super::*;

#[test]
fn bl665_small_published_outputs_remain_visible_and_selectable() {
    let runtime = tempfile::tempdir().unwrap();
    let state = runtime.path().join("sankasi");
    std::fs::create_dir_all(&state).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::fs::write(state.join("outputs.json"), r#"{"outputs":[
      {"name":"HDMI-A-1","physical_w":1920,"physical_h":1080,"refresh_hz":60,"scale":1,"primary":true},
      {"name":"DSI-1","physical_w":480,"physical_h":800,"refresh_hz":75,"scale":1.25,"position_x":1920,"modes":[{"w":480,"h":800,"hz":75}]},
      {"name":"initializing","physical_w":0,"physical_h":0,"scale":1}
    ]}"#).unwrap();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
            let mut frame = Renderer::new_scaled_f(960, 1000, scale);
            let mut font = FontCache::new(13.0);
            frame.clear(theme.bg);
            draw_display(&mut frame, &theme, &mut font, 272, 48, 640);
            let (x, y, w, h) = ARRANGE.with(|a| {
                let a = a.borrow();
                assert_eq!(a.infos.len(), 2, "render both real outputs and exclude the zero-size placeholder");
                let small = &a.infos[1];
                assert_eq!(small.mon.name, "DSI-1");
                assert_eq!(small.res, (480, 800));
                assert_eq!(small.refresh_hz, 75);
                assert_eq!(small.scale, 1.25, "use this connector’s published scale, not the primary output fallback");
                assert_eq!((small.mon.w, small.mon.h), (384, 640));
                a.fit.unwrap().tile(&small.mon)
            });
            assert!(w > 10 && h > 10, "the real small output needs a visible tile");
            assert!(arrange_press(x + w / 2, y + h / 2), "its rendered tile must be selectable");
            ARRANGE.with(|a| {
                let mut a = a.borrow_mut();
                assert_eq!(a.sel, 1);
                a.drag = None;
            });
            frame.clear(theme.bg);
            draw_display(&mut frame, &theme, &mut font, 272, 48, 640);
            ARRANGE.with(|a| assert_eq!(a.borrow().infos[a.borrow().sel].res, (480, 800)));
            if scale == 1.0 {
                let path = std::env::temp_dir().join(format!("dev-bl665-{}-{}.png", std::process::id(), theme.bg[0]));
                let pixels: Vec<u8> = frame.pixels().iter().flat_map(|&pixel| sankasi_toolkit::render::u32_to_rgb(pixel)).collect();
                image::save_buffer(&path, &pixels, 960, 1000, image::ColorType::Rgb8).unwrap();
                eprintln!("BL665 review {}", path.display());
            }
        }
    }
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}
