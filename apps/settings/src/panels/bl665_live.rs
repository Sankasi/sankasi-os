//! Real output-management wire events feed the actual Display pane painter.
use super::*;
use std::{
    os::unix::net::UnixStream,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

struct Server {
    changed: bool,
    transform: wayland_server::protocol::wl_output::Transform,
    scales: [f64; 2],
}
impl GlobalDispatch<ZwlrOutputManagerV1, ()> for Server {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrOutputManagerV1>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(resource, ());
        for (name, mut width, mut height, mut refresh, mut x, y) in [
            ("BL665-DP-1", 2560, 1440, 144000, -2048, 80),
            ("BL665-HDMI-2", 1920, 1080, 59940, 0, 0),
        ] {
            let mut scale = state.scales[usize::from(name == "BL665-HDMI-2")];
            if state.changed && name == "BL665-DP-1" {
                width = 1920;
                height = 1080;
                refresh = 120000;
                scale = 1.5;
                x = -1280;
            }
            let head = client
                .create_resource::<ZwlrOutputHeadV1, (), Self>(dh, manager.version(), ())
                .unwrap();
            manager.head(&head);
            head.name(name.into());
            head.enabled(1);
            head.scale(scale);
            head.transform(state.transform);
            head.position(x, y);
            let mode = client
                .create_resource::<ZwlrOutputModeV1, (), Self>(dh, manager.version(), ())
                .unwrap();
            head.mode(&mode);
            mode.size(width, height);
            mode.refresh(refresh);
            head.current_mode(&mode);
        }
        manager.done(17);
    }
}
impl Dispatch<ZwlrOutputManagerV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputManagerV1,
        _: zwlr_output_manager_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
impl Dispatch<ZwlrOutputHeadV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputHeadV1,
        _: zwlr_output_head_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
impl Dispatch<ZwlrOutputModeV1, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwlrOutputModeV1,
        _: zwlr_output_mode_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

fn live_heads() -> Vec<crate::wlr_outputs::WlrHead> {
    live_heads_with_transform(wayland_server::protocol::wl_output::Transform::Normal)
}

fn live_heads_with_transform(
    transform: wayland_server::protocol::wl_output::Transform,
) -> Vec<crate::wlr_outputs::WlrHead> {
    live_heads_config(transform, false)
}

fn live_heads_variant(changed: bool) -> Vec<crate::wlr_outputs::WlrHead> {
    live_heads_config(
        wayland_server::protocol::wl_output::Transform::Normal,
        changed,
    )
}

fn live_heads_config(
    transform: wayland_server::protocol::wl_output::Transform,
    changed: bool,
) -> Vec<crate::wlr_outputs::WlrHead> {
    live_heads_config_scales(transform, changed, [1.25, 1.5])
}

fn live_heads_config_scales(
    transform: wayland_server::protocol::wl_output::Transform,
    changed: bool,
    scales: [f64; 2],
) -> Vec<crate::wlr_outputs::WlrHead> {
    let (server, client) = UnixStream::pair().unwrap();
    let mut display = Display::<Server>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Server, ZwlrOutputManagerV1, ()>(4, ());
    handle
        .insert_client(server, std::sync::Arc::new(()))
        .unwrap();
    let (done, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut state = Server {
            transform,
            changed,
            scales,
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && rx.try_recv().is_err() {
            display.dispatch_clients(&mut state).unwrap();
            display.flush_clients().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let connection = wayland_client::Connection::from_socket(client).unwrap();
    let transaction = crate::wlr_outputs::OutputTransaction::from_connection(connection).unwrap();
    let heads = transaction.heads();
    done.send(()).unwrap();
    worker.join().unwrap();
    heads
}

#[test]
fn bl665_live_heads_override_stale_published_geometry_and_feed_display_controls() {
    // BL1806: the monitors show their five choices (folded, a monitor shows the one in use and a stepper)
    looks_like::expand("BL665-DP-1", true);
    looks_like::expand("BL665-HDMI-2", true);
    let heads = live_heads();
    assert_eq!(heads.len(), 2);
    assert_eq!(
        (
            heads[0].width,
            heads[0].height,
            heads[0].refresh_hz,
            heads[0].scale,
            heads[0].position
        ),
        (2560, 1440, 144, 1.25, (-2048, 80))
    );
    assert_eq!((heads[1].refresh_hz, heads[1].scale), (60, 1.5));
    let published_json = r#"{"outputs":[
      {"name":"BL665-DP-1","physical_w":1280,"physical_h":720,"refresh_hz":60,"scale":1,"position_x":0,"position_y":0,"primary":true,
       "modes":[{"w":2560,"h":1440,"hz":144},{"w":2560,"h":1440,"hz":120},{"w":1280,"h":720,"hz":60}]},
      {"name":"DISCONNECTED","physical_w":1920,"physical_h":1080,"primary":false}
    ]}"#;

    let runtime = tempfile::tempdir().unwrap();
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    std::fs::write(runtime.path().join("sankasi/outputs.json"), published_json).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::desktop_config::with_live_heads_for_test(heads.clone(), || {
        let infos = monitor_infos();
        assert_eq!(
            infos.len(),
            2,
            "a stale disconnected display must disappear"
        );
        assert_eq!(infos[0].res, (2560, 1440));
        assert_eq!(infos[0].refresh_hz, 144);
        assert_eq!(infos[0].scale, 1.25, "live scale must survive logical-geometry calculation");
        assert_eq!(infos[1].scale, 1.5);
        assert_eq!(
            (
                infos[0].mon.x,
                infos[0].mon.y,
                infos[0].mon.w,
                infos[0].mon.h
            ),
            (-2048, 80, 2048, 1152)
        );
        assert_eq!((infos[1].mon.w, infos[1].mon.h), (1280, 720));
        assert_eq!(
            infos[0].rates,
            vec![144, 120],
            "rates must belong to the live resolution"
        );
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let theme = Theme::dark();
            let mut font = FontCache::new(13.0);
            let mut frame = Renderer::new_scaled_f(800, 1100, scale);
            frame.clear(theme.bg);
            hits::clear();
            ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
            draw_display(&mut frame, &theme, &mut font, 16, 16, 760);
            ARRANGE.with(|a| {
                let a = a.borrow();
                assert_eq!(a.infos[0].res, (2560, 1440));
                assert_eq!(a.infos[1].mon.name, "BL665-HDMI-2");
                assert!(a.fit.is_some(), "real monitor tiles must be drawn");
            });
            assert_scale_field(&frame,&theme,"BL665-DP-1",125);
            assert_eq!(hits::all().iter().filter(|h| matches!(h.act,Act::LooksLike(..))).count(), 10,
                "every monitor's five Looks like choices are visible without opening anything (BL1523)");
            let controls = hits::all();
            assert!(controls.iter().any(|h| h.act == Act::Resolution));
            assert!(controls
                .iter()
                .any(|h| h.act == Act::RefreshCycle("BL665-DP-1".into())));
            assert!(
                controls.iter().any(|h| h.act == Act::NightLight),
                "Night Light must be rendered with its control"
            );
            for (act, value) in [
                // BL3086: the label carries the refresh rate
                // BL4390: resolution no longer carries the refresh rate suffix
                (Act::Resolution, "2560\u{d7}1440"),
                (Act::RefreshCycle("BL665-DP-1".into()), "144 Hz"),
            ] {
                let hit = controls.iter().find(|h| h.act == act).unwrap();
                let top = if act == Act::Resolution {
                    hit.y + 0
                } else {
                    hit.y
                };
                let mut expected = Renderer::new_scaled_f(800, 1100, scale);
                expected.clear(theme.bg);
                crate::panels::dd28(
                    &mut expected,
                    &theme,
                    &mut font,
                    hit.x,
                    top,
                    hit.w as i32,
                    value,
                    false,
                    false,
                );
                let stride = frame.size_px().0;
                for py in frame.px(top + 6)..frame.px(top + crate::panels::DISPLAY_ROW_H - 6) {
                    for px in frame.px(hit.x + 6)..frame.px(hit.x + hit.w as i32 - 6) {
                        let idx = (py as u32 * stride + px as u32) as usize;
                        assert_eq!(frame.pixels()[idx], expected.pixels()[idx], "actual Display control must paint the live value {value}, scale={scale}");
                    }
                }
            }
        }
    });
}

#[test]
fn bl665_selecting_a_live_secondary_monitor_updates_actual_display_pixels() {
    // BL1806: the monitors show their five choices (folded, a monitor shows the one in use and a stepper)
    looks_like::expand("BL665-DP-1", true);
    looks_like::expand("BL665-HDMI-2", true);
    let heads = live_heads();
    let runtime = tempfile::tempdir().unwrap();
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    std::fs::write(runtime.path().join("sankasi/outputs.json"),
        r#"{"outputs":[{"name":"BL665-DP-1","physical_w":1280,"physical_h":720,"scale":1,"primary":true}]}"#).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    crate::layout::set_unified(false);
    crate::desktop_config::with_live_heads_for_test(heads.clone(), || {
        for (name, mut theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            // Compare the settled controls using the supported reduced-motion setting.
            theme.reduce_motion = true;
            for scale in [1.0, 1.25, 2.0] {
                ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
                crate::display_layout::install_test_positions(heads.iter().map(|h| (h.name.clone(), h.position.0, h.position.1)).collect());
                let mut state = crate::state::SettingsState::new();
                state.jump_to_panel(0);
                let mut font = FontCache::new(13.0);
                let mut icons = sankasi_toolkit::icons::IconCache::new();
                let mut focus = sankasi_toolkit::focus::FocusManager::new();
                let mut frame = Renderer::new_scaled_f(1280, 1400, scale);
                crate::draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut focus);
                let (x, y, w, h) = ARRANGE.with(|a| {
                    let a = a.borrow();
                    a.fit.unwrap().tile(&a.infos[1].mon)
                });
                assert!(arrange_press(x + w / 2, y + h / 2));
                assert!(arrange_release());
                ARRANGE.with(|a| assert_eq!(a.borrow().sel, 1));
                crate::draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut focus);
                let controls = hits::all();
                let resolution = controls.iter().find(|h| h.act == Act::Resolution).unwrap();
                assert!(controls.iter().any(|h| h.act == Act::NightLight));
                let mut expected = Renderer::new_scaled_f(1280, 1400, scale);
                expected.clear(theme.bg);
                crate::panels::dd28(&mut expected, &theme, &mut font,
                    resolution.x, resolution.y + 0, resolution.w as i32, "1920\u{d7}1080", false, false); // BL4390: resolution without refresh suffix
                let scale_field = scale_field("BL665-HDMI-2");
                let (_sx,sy) = (scale_field.x,scale_field.y);
                let first_y = hits::all().iter().filter(|h| matches!(h.act,Act::LooksLike(..)))
                    .map(|h|h.y).min().unwrap();
                assert_eq!(sy,first_y,"the selected connector must own the first Looks like row");
                assert_scale_field(&frame,&theme,"BL665-HDMI-2",150);
                let stride = frame.size_px().0;
                for (left, top, right, bottom) in [
                    (resolution.x + 6, resolution.y + 0 + 6, resolution.x + resolution.w as i32 - 6, resolution.y + 0 + crate::panels::DISPLAY_ROW_H - 6),
                ] {
                    for py in frame.px(top)..frame.px(bottom) {
                        for px in frame.px(left)..frame.px(right) {
                            let index = (py as u32 * stride + px as u32) as usize;
                            assert_eq!(frame.pixels()[index], expected.pixels()[index],
                                "selected secondary must paint its live 1920×1080 / 150% values: {name} scale={scale} at {px},{py}");
                        }
                    }
                }
                // This head has no published modes: its real refresh is the plain second row.
                let text = "60 Hz";
                let tx = resolution.x + resolution.w as i32 - font.measure(text).ceil() as i32;
                // BL3750: the Refresh Rate row is the third 28 px row (Resolution, Orientation, 8 px gaps)
                let ty = resolution.y + 72 + (28 - font.line_height().ceil() as i32) / 2;
                // The card is a soft gradient (BL4122): sample the actual card pixel left of the
                // value text instead of a computed fill.
                let background = {
                    let (sw, _) = frame.size_px();
                    let i = (frame.px(ty + 10) as u32 * sw + frame.px(resolution.x + 8) as u32) as usize;
                    let p = frame.pixels()[i];
                    [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]
                };
                expected.fill_rect(tx, ty, font.measure(text).ceil() as u32,
                    font.line_height().ceil() as u32, background);
                draw_text(&mut expected, &mut font, tx, ty, text, theme.mut_);
                let mut ink = 0;
                for py in frame.px(ty)..frame.px(ty + font.line_height().ceil() as i32) {
                    for px in frame.px(tx)..frame.px(resolution.x + resolution.w as i32) {
                        let index = (py as u32 * stride + px as u32) as usize;
                        if expected.pixels()[index] == sankasi_toolkit::render::rgb_to_u32(background) { continue; }
                        assert_eq!(frame.pixels()[index], expected.pixels()[index], "live secondary refresh glyph differs");
                        ink += 1;
                    }
                }
                assert!(ink > 20, "the refresh check must observe real glyph pixels");
                let mut other_names:Vec<_> = hits::all().into_iter().filter_map(|h| match h.act {
                    Act::LooksLike(name,..) if name!="BL665-HDMI-2" => Some(name),_=>None}).collect();
                other_names.dedup();
                assert_eq!(other_names,vec!["BL665-DP-1"; 5][..1].to_vec(),
                    "each other monitor has exactly one row of cards");
                let global_scale = crate::desktop_config::load().display_scale;
                // HDMI-2 is 1920 x 1080: its card 0 is Looks like 1600 x 900, scale 1.2
                choose_scale(&mut state,&mut frame,&theme,&mut font,&mut icons,&mut focus,"BL665-HDMI-2",0);
                assert_eq!(crate::desktop_config::output_scale_setting("BL665-HDMI-2"), Some(1.2),
                    "the selected secondary monitor's scale control must target that monitor");
                assert_eq!(crate::desktop_config::load().display_scale, global_scale,
                    "changing the selected secondary must preserve the primary/global scale");
                assert!(crate::display_layout::pending());
                crate::display_layout::keep().unwrap();
                let rgb: Vec<u8> = frame.pixels().iter().flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p)).collect();
                let path = format!("/tmp/pc1-cx9-bl665-secondary-{name}-{scale}.png");
                image::save_buffer(&path, &rgb, frame.size_px().0, frame.size_px().1, image::ColorType::Rgb8).unwrap();
                eprintln!("BL665 actual selected-monitor frame: {path}");
                // The compositor applies connector overrides only to secondary outputs.
                // A legacy entry for the primary must not divert its global Scale control.
                crate::desktop_config::set_output_scale("BL665-DP-1", 1.5).unwrap();
                // DP-1 is 2560 x 1440: its card 0 is the first (smallest desktop) mode of that panel
                choose_scale(&mut state,&mut frame,&theme,&mut font,&mut icons,&mut focus,"BL665-DP-1",0);
                let first = card_of("BL665-DP-1",0);
                assert_eq!(crate::desktop_config::output_scale_setting("BL665-DP-1"), Some(1.5));
                assert!((crate::desktop_config::load().display_scale - 2560.0 / first.0 as f64).abs() < 1e-9,
                    "the other primary row must update the compositor's global scale");
                crate::display_layout::keep().unwrap();
                let (x, y, w, h) = ARRANGE.with(|a| {
                    let a = a.borrow(); a.fit.unwrap().tile(&a.infos[0].mon)
                });
                assert!(arrange_press(x + w / 2, y + h / 2));
                assert!(arrange_release());
                crate::draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut focus);
                choose_scale(&mut state,&mut frame,&theme,&mut font,&mut icons,&mut focus,"BL665-DP-1",1);
                let second = card_of("BL665-DP-1",1);
                assert_eq!(crate::desktop_config::output_scale_setting("BL665-DP-1"), Some(1.5),
                    "primary input must preserve the legacy connector entry and change the global scale");
                assert_eq!(crate::desktop_config::output_scale_setting("BL665-HDMI-2"), Some(1.2));
                assert!((crate::desktop_config::load().display_scale - 2560.0 / second.0 as f64).abs() < 1e-9);
                crate::display_layout::keep().unwrap();
                std::fs::remove_file(crate::desktop_config::config_path()).unwrap();
            }
        }
    });
}

#[test]
fn bl665_live_topology_keeps_exactly_one_primary_when_published_heads_change() {
    let heads = live_heads();
    let published = crate::desktop_config::parse_published_outputs(
        r#"{"outputs":[{"name":"BL665-HDMI-2","physical_w":1920,"physical_h":1080,"primary":true}]}"#,
    );
    let infos = live_monitor_infos(&heads, &published);
    assert_eq!(infos.iter().filter(|i| i.primary).count(), 1);
    assert!(infos[1].primary);
    let infos = live_monitor_infos(&heads, &[]);
    assert!(infos[0].primary);
    assert_eq!(infos.iter().filter(|i| i.primary).count(), 1);
}

#[test]
fn bl665_rotated_live_heads_paint_portrait_tiles_without_changing_mode_or_scale() {
    use wayland_server::protocol::wl_output::Transform;
    let runtime = tempfile::tempdir().unwrap();
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    for (transform, portrait) in [
        (Transform::Normal, false),
        (Transform::_90, true),
        (Transform::_180, false),
        (Transform::_270, true),
        (Transform::Flipped, false),
        (Transform::Flipped90, true),
        (Transform::Flipped180, false),
        (Transform::Flipped270, true),
    ] {
        let heads = live_heads_with_transform(transform);
        crate::desktop_config::with_live_heads_for_test(heads, || {
            let infos = monitor_infos();
            assert_eq!(infos.len(), 2);
            let expected = if portrait { (1152, 2048) } else { (2048, 1152) };
            assert_eq!(
                (infos[0].mon.w, infos[0].mon.h),
                expected,
                "live transform {transform:?} must determine logical arrangement geometry"
            );
            assert_eq!(
                infos[0].res,
                (2560, 1440),
                "rotation preserves the advertised physical mode"
            );
            assert_eq!((infos[0].mon.x, infos[0].mon.y), (-2048, 80));
            assert_eq!(infos[0].refresh_hz, 144);
            assert_eq!(
                (infos[1].mon.w, infos[1].mon.h),
                if portrait { (720, 1280) } else { (1280, 720) }
            );
            for theme in [Theme::dark(), Theme::light()] {
                for scale in [1.0, 1.25, 1.5, 2.0] {
                    let mut font = FontCache::new(13.0);
                    let mut frame = Renderer::new_scaled_f(800, 1100, scale);
                    frame.clear(theme.bg);
                    hits::clear();
                    ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
                    draw_display(&mut frame, &theme, &mut font, 16, 16, 760);
                    let diagram_h = ARRANGE.with(|a| {
                        let a = a.borrow();
                        assert_eq!((a.infos[0].mon.w, a.infos[0].mon.h), expected);
                        a.card_h
                    });
                    let accent = theme.token("accent").unwrap();
                    let width = frame.size_px().0 as usize;
                    let mut bounds = None::<(i32, i32, i32, i32)>;
                    // Observe the selected tile's actual accent perimeter, not
                    // a non-background share or only the cached monitor model.
                    for y in frame.px(16 + section_h())..frame.px(16 + section_h() + diagram_h) {
                        for x in frame.px(16)..frame.px(776) {
                            let pixel = frame.pixels()[y as usize * width + x as usize];
                            let rgb = [
                                ((pixel >> 16) & 255) as u8,
                                ((pixel >> 8) & 255) as u8,
                                (pixel & 255) as u8,
                            ];
                            if rgb.iter().zip(accent).all(|(a, b)| a.abs_diff(b) <= 3) {
                                bounds = Some(match bounds {
                                    None => (x, y, x, y),
                                    Some((x0, y0, x1, y1)) => {
                                        (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
                                    }
                                });
                            }
                        }
                    }
                    let (x0, y0, x1, y1) =
                        bounds.expect("the actual selected monitor perimeter must be painted");
                    assert_eq!(x1 - x0 < y1 - y0, portrait,
                        "the rendered tile must match {transform:?}, dark={}, UI scale={scale}, bounds={bounds:?}", theme.dark);
                    assert!(hits::all().iter().any(|h| h.act == Act::NightLight));
                }
            }
        });
    }
}

#[test]
fn bl665_idle_display_refreshes_live_wire_values_without_input() {
    // BL1806: the monitors show their five choices (folded, a monitor shows the one in use and a stepper)
    looks_like::expand("BL665-DP-1", true);
    looks_like::expand("BL665-HDMI-2", true);
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    std::fs::write(
        runtime.path().join("sankasi/outputs.json"),
        r#"{"outputs":[
        {"name":"BL665-DP-1","physical_w":2560,"physical_h":1440,"primary":true,
         "modes":[{"w":2560,"h":1440,"hz":144},{"w":1920,"h":1080,"hz":120}]}
    ]}"#,
    )
    .unwrap();
    let initial = live_heads();
    let changed = live_heads_variant(true);
    let mut watch = crate::display_watch::DisplayWatch::default();
    let now = Instant::now();
    let mut draw = |heads: Vec<crate::wlr_outputs::WlrHead>, time| {
        crate::desktop_config::with_live_heads_for_test(heads, || {
            let redraw = watch.poll(true, time);
            let mut frame = Renderer::new(800, 1100);
            let theme = Theme::dark();
            frame.clear(theme.bg);
            hits::clear();
            ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
            draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 16, 16, 760);
            (redraw, frame)
        })
    };
    let (redraw, before) = draw(initial.clone(), now);
    assert!(redraw);
    assert!(!draw(changed.clone(), now + Duration::from_millis(1999)).0);
    let (redraw, after) = draw(changed.clone(), now + Duration::from_secs(2));
    assert!(
        redraw,
        "an idle pane must repaint when its live mode changes"
    );
    assert_ne!(before.pixels(), after.pixels());
    ARRANGE.with(|a| {
        let a = a.borrow();
        assert_eq!(a.infos[0].res, (1920, 1080));
        assert_eq!(a.infos[0].refresh_hz, 120);
        assert_eq!((a.infos[0].mon.x, a.infos[0].mon.w), (-1280, 1280));
    });
    for (act, value, offset) in [
        // BL4390: resolution no longer carries the refresh rate suffix
        (Act::Resolution, "1920\u{d7}1080", 0),
        (Act::RefreshCycle("BL665-DP-1".into()), "120 Hz", 0),
    ] {
        let hit = hits::all().into_iter().find(|h| h.act == act).unwrap();
        let mut expected = Renderer::new(800, 1100);
        let theme = Theme::dark();
        expected.clear(theme.bg);
        crate::panels::dd28(
            &mut expected,
            &theme,
            &mut FontCache::new(13.0),
            hit.x,
            hit.y + offset,
            hit.w as i32,
            value,
            false,
            false,
        );
        for y in hit.y + offset + 6..hit.y + offset + crate::panels::DISPLAY_ROW_H - 6 {
            for x in hit.x + 6..hit.x + hit.w as i32 - 6 {
                let i = (y * 800 + x) as usize;
                assert_eq!(
                    after.pixels()[i],
                    expected.pixels()[i],
                    "new wire value {value} must reach painted pixels"
                );
            }
        }
    }
    assert_scale_field(&after,&Theme::dark(),"BL665-DP-1",150);
    assert!(
        !draw(changed.clone(), now + Duration::from_secs(4)).0,
        "unchanged topology must not cause periodic repainting"
    );
    assert!(!watch.poll(false, now + Duration::from_secs(4)));
    crate::desktop_config::with_live_heads_for_test(initial, || {
        assert!(
            watch.poll(true, now + Duration::from_secs(4)),
            "returning to Display must refresh immediately"
        );
    });
}

#[test]
fn bl665_selected_monitor_scale_click_changes_only_its_output_and_waits_for_live_ack() {
    // BL1806: the monitors show their five choices (folded, a monitor shows the one in use and a stepper)
    looks_like::expand("BL665-DP-1", true);
    looks_like::expand("BL665-HDMI-2", true);
    use wayland_server::protocol::wl_output::Transform;
    for primary in [0usize, 1] {
        let home = tempfile::tempdir().unwrap();
        crate::tenv::set_var("HOME", home.path());
        crate::tenv::set_var("XDG_CONFIG_HOME", home.path().join("config"));
        crate::tenv::set_var("XDG_RUNTIME_DIR", home.path().join("runtime"));
        let names = ["BL665-DP-1", "BL665-HDMI-2"];
        let selected = 1 - primary;
        let original_scales = [1.25, 1.5];
        let cfg_path = crate::desktop_config::config_path_for_tests();
        std::fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
        let mut config = serde_json::json!({"display_scale":original_scales[primary],"allow_user_screencopy":true,"output_scales":{}});
        config["output_scales"][names[selected]] = 2.0.into(); // A requested value that the compositor has not applied.
        std::fs::write(&cfg_path, config.to_string()).unwrap();
        let published = serde_json::json!({"outputs":[
            {"name":names[0],"physical_w":2560,"physical_h":1440,"primary":primary==0,"scale":2},
            {"name":names[1],"physical_w":1920,"physical_h":1080,"primary":primary==1,"scale":2}
        ]});
        let runtime = home.path().join("runtime/sankasi");
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("outputs.json"), published.to_string()).unwrap();
        crate::display_layout::install_test_positions(names.iter().map(|name| (name.to_string(), 0, 0)).collect());
        ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
        let mut theme = Theme::dark();
        theme.reduce_motion = true;
        let mut state = crate::state::SettingsState::new();
        let draw = |state: &crate::state::SettingsState| {
            let mut frame = Renderer::new(1100, 1100);
            frame.clear(theme.bg);
            state.draw_active_panel(&mut frame, &theme, &mut FontCache::new(13.0), 260, 16, 760);
            frame
        };
        let heads = live_heads_config_scales(Transform::Normal, false, original_scales);
        crate::desktop_config::with_live_heads_for_test(heads, || {
            let initial = draw(&state);
            assert_scale_field(&initial,&theme,names[selected],if selected==0 {125} else {150});
            let (x, y, w, h) = ARRANGE.with(|a| {
                let a = a.borrow();
                a.fit.unwrap().tile(&a.infos[selected].mon)
            });
            state.pointer_down(x + w / 2, y + h / 2);
            state.pointer_up();
            let frame = draw(&state);
            let selected_field=scale_field(names[selected]);
            let primary_field=scale_field(names[primary]);
            assert!(selected_field.y<primary_field.y,"the selected monitor owns the first field");
            assert_scale_field(&frame,&theme,names[selected],if selected==0 {125} else {150});
            assert_scale_field(&frame,&theme,names[primary],if primary==0 {125} else {150});
            // the default card (native size, scale 1.0) of the selected monitor
            let default_card=card_of(names[selected],2);
            let (cx,cy)=hits::centre_of(&Act::LooksLike(names[selected].into(),default_card.0,default_card.1)).unwrap();
            assert_eq!(hits::at(cx,cy),Some(Act::LooksLike(names[selected].into(),default_card.0,default_card.1)),
                "the selected monitor's cards must target that connector");
            state.pointer_down(cx,cy);state.pointer_up();
            let saved: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
            assert_eq!(
                saved["display_scale"], config["display_scale"],
                "secondary click must not change the primary display"
            );
            assert_eq!(saved["output_scales"][names[selected]], 1.0);
            assert_eq!(saved["allow_user_screencopy"], true);
            let unacknowledged = draw(&state);
            assert_scale_field(&unacknowledged,&theme,names[selected],if selected==0 {125} else {150});
            assert!(crate::display_layout::pending(), "the scale preview needs explicit confirmation");
            crate::display_layout::keep().unwrap();
        });
        let mut applied = original_scales;
        applied[selected] = 1.0;
        let heads = live_heads_config_scales(Transform::Normal, false, applied);
        crate::desktop_config::with_live_heads_for_test(heads, || {
            let frame = draw(&state);
            assert_scale_field(&frame,&theme,names[selected],100);
            let _ = draw(&state);
            let first=card_of(names[primary],0);
            let (px,py)=hits::centre_of(&Act::LooksLike(names[primary].into(),first.0,first.1)).unwrap();
            state.pointer_down(px,py);state.pointer_up();
            let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
            assert!(saved["display_scale"].as_f64().unwrap() > 1.0, "the primary's distinct row still targets the primary when a secondary is selected");
            assert_eq!(saved["display_looks_like"], serde_json::json!([first.0, first.1]));
            assert_eq!(saved["output_scales"][names[selected]], 1.0, "a primary-row click must preserve the selected secondary");
            assert_eq!(saved["allow_user_screencopy"], true);
            assert!(crate::display_layout::pending());
            crate::display_layout::keep().unwrap();
        });
    }
}

/// The first Looks like card of monitor `name` (its hit).
fn scale_field(name:&str) -> hits::Hit {
    hits::all().into_iter().find(|h| matches!(&h.act,Act::LooksLike(n,..) if n==name)).unwrap()
}
/// The `(width, height)` of card `index` (0 to 4) of monitor `name`.
fn card_of(name:&str,index:usize) -> (u32,u32) {
    hits::all().into_iter().filter_map(|h| match h.act { Act::LooksLike(n,w,hh) if n==name => Some((w,hh)), _ => None }).nth(index).unwrap()
}
/// BL1523: the monitor paints the compositor's live scale (percent) as its selected card, or a custom line when it is no mode's.
fn assert_scale_field(frame:&Renderer,theme:&Theme,name:&str,percent:u32) {
    looks_like::assert_paints_scale(frame,theme,name,percent);
}
fn choose_scale(state:&mut crate::state::SettingsState,frame:&mut Renderer,theme:&Theme,font:&mut FontCache,
    icons:&mut sankasi_toolkit::icons::IconCache,focus:&mut sankasi_toolkit::focus::FocusManager,name:&str,card:usize) {
    crate::draw_frame(frame,theme,font,icons,state,focus);
    let (w,h)=card_of(name,card);
    let (x,y)=hits::centre_of(&Act::LooksLike(name.into(),w,h)).unwrap();state.handle_click(x,y);
}

#[test]
fn bl665_custom_live_scale_is_painted_as_a_selected_choice() {
    // BL1806: the monitors show their five choices (folded, a monitor shows the one in use and a stepper)
    looks_like::expand("BL665-DP-1", true);
    looks_like::expand("BL665-HDMI-2", true);
    let root = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", root.path());
    crate::tenv::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    crate::tenv::set_var("XDG_RUNTIME_DIR", root.path().join("runtime"));
    let heads = live_heads_config_scales(
        wayland_server::protocol::wl_output::Transform::Normal,
        false,
        [1.75, 1.5],
    );
    crate::desktop_config::with_live_heads_for_test(heads, || {
        ARRANGE.with(|a| *a.borrow_mut() = ArrangeUi::default());
        let mut theme = Theme::dark();
        theme.reduce_motion = true;
        let mut frame = Renderer::new(800, 1100);
        frame.clear(theme.bg);
        draw_display(&mut frame, &theme, &mut FontCache::new(13.0), 16, 16, 760);
        assert_scale_field(&frame,&theme,"BL665-DP-1",175);
        // 1.75x is none of the five modes: no preset is selected and the custom scale stays visible (it is never
        // shown as the first preset)
        assert!(looks_like::painted_selection(&frame,&theme,"BL665-DP-1").is_empty());
        assert!(looks_like::custom_label("BL665-DP-1").unwrap().contains("1.75"));
    });
}
