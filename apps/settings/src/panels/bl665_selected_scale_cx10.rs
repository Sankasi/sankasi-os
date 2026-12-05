//! The selected monitor's Looks like row must change that monitor, not the primary (BL665, ported to the cards by BL1523).
use super::*;

#[test]
fn bl665_secondary_selection_scale_click_updates_its_own_live_display_value() {
    looks_like::expand("DP-2", true);
    looks_like::expand("HDMI-A-1", true);
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::fs::create_dir_all(runtime.path().join("sankasi")).unwrap();
    std::fs::write(runtime.path().join("sankasi/outputs.json"), r#"{"outputs":[
      {"name":"HDMI-A-1","physical_w":1920,"physical_h":1080,"refresh_hz":60,"scale":1,"primary":true},
      {"name":"DP-2","physical_w":2560,"physical_h":1440,"refresh_hz":144,"scale":1.25,"position_x":1920}
    ]}"#).unwrap();
    crate::desktop_config::install_fake_output_backend(
        crate::desktop_config::FakeOutputBackend::single_hdmi(),
    );
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_motion = true;
        for scale in [1.0, 1.25, 2.0] {
            let cfg = crate::desktop_config::config_path();
            std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
            std::fs::write(
                &cfg,
                r#"{"display_scale":1.0,"output_scales":{"HDMI-A-1":1.0},"future_key":"keep"}"#,
            )
            .unwrap();
            ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
            crate::display_layout::install_test_positions(vec![("HDMI-A-1".into(),0,0),("DP-2".into(),1920,0)]);
            let mut frame = Renderer::new_scaled_f(1040, 1200, scale);
            let mut font = FontCache::new(13.0);
            let mut state = crate::state::SettingsState::new();
            state.jump_to_panel(0);
            hits::clear();
            draw_display(&mut frame, &theme, &mut font, 272, 48, 720);
            let (x, y, w, h) = ARRANGE.with(|a| {
                let a = a.borrow();
                let info = a.infos.iter().find(|i| i.mon.name == "DP-2").unwrap();
                assert_eq!(info.scale, 1.25);
                a.fit.unwrap().tile(&info.mon)
            });
            assert!(arrange_press(x + w / 2, y + h / 2));
            ARRANGE.with(|a| a.borrow_mut().drag = None);
            hits::clear();
            draw_display(&mut frame, &theme, &mut font, 272, 48, 720);
            // DP-2 is 2560 x 1440: its cards are the five modes of that panel; the first is 2133 x 1200 (scale 1.2)
            let cards: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::LooksLike(n, w, hh) if n == "DP-2" => Some((w, hh)), _ => None }).collect();
            assert_eq!(cards.len(), 5, "the selected monitor draws its own five cards");
            let (cw, ch) = cards[0];
            let (cx, cy) = hits::centre_of(&Act::LooksLike("DP-2".into(), cw, ch)).unwrap();
            state.handle_click(cx, cy);
            assert_eq!(
                crate::desktop_config::output_scale_setting("DP-2"),
                Some(2560.0 / cw as f64),
                "the displayed selected-monitor scale must be the one changed by its row"
            );
            assert_eq!(
                crate::desktop_config::load().display_scale,
                1.0,
                "secondary changes must preserve the primary scale"
            );
            assert_eq!(
                crate::desktop_config::output_scale_setting("HDMI-A-1"),
                Some(1.0)
            );
            let saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(cfg).unwrap()).unwrap();
            assert_eq!(saved["future_key"], "keep");
            assert!(crate::display_layout::pending());
            crate::display_layout::keep().unwrap();
            hits::clear();
            draw_display(&mut frame, &theme, &mut font, 272, 48, 720);
            // after Keep the card is painted selected (the compositor's scale is now that of the chosen mode)
            let want = (2560.0 / cw as f64 * 100.0).round() as u32;
            let heads_now = crate::desktop_config::output_scale_setting("DP-2").unwrap();
            assert!((heads_now * 100.0 - want as f64).abs() < 1.0);
            assert_eq!(looks_like::drawn_outputs().len(), 2, "both monitors keep their rows after the redraw, UI scale={scale}");
        }
    }
    crate::desktop_config::remove_fake_output_backend();
}
