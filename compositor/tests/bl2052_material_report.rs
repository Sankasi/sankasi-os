//! BL2052: the material report of a headless compositor with a launcher and a popover open: one row each with the expected token and a
//! non-zero blur radius; with Reduce transparency the rows are opaque with reason accessibility; deterministic JSON; and the report
//! travels through the inspect socket to the sk-material-report and sk-scene-dump tools.
use sankasi_compositor::material_report::report;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2052".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() });
    let launcher = Rect { x: 300, y: 80, width: 500, height: 400 };
    let popover = Rect { x: 900, y: 40, width: 280, height: 300 };
    for (id, kind, r, ns) in [(10, ShellKind::Launcher, launcher, "sankasi-launcher"), (11, ShellKind::Launcher, popover, "sankasi-volume-menu")] {
        sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(id), kind, r, 50, 0, None, ns.into());
        sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(id), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: [14u8, 18, 22, 184].repeat((r.width * r.height) as usize) });
    }
    s
}

fn rows(v: &serde_json::Value) -> Vec<&serde_json::Value> {
    v["surfaces"].as_array().unwrap().iter().filter(|r| r["surface"].as_str().unwrap().starts_with("layer:")).collect()
}

#[test]
fn bl2052_a_launcher_and_a_popover_report_their_tokens_and_a_non_zero_blur_radius() {
    let r = report(&state());
    let rows = rows(&r);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["surface"], "layer:sankasi-launcher");
    assert_eq!(rows[1]["surface"], "layer:sankasi-volume-menu");
    for row in &rows {
        assert_eq!(row["token"], "popover");
        assert_eq!(row["blur_class"], "Light");
        assert_eq!(row["cost_class"], 2);
        assert!(row["blur_radius_px"].as_u64().unwrap() > 0, "{row}");
        assert_eq!(row["state"], "glass");
        assert!(row["degradation_reason"].is_null());
    }
}

#[test]
fn bl2052_reduce_transparency_reports_opaque_with_reason_accessibility() {
    let mut s = state();
    s.display_modes.reduced_transparency = true;
    let r = report(&s);
    for row in rows(&r) {
        assert_eq!(row["blur_radius_px"], 0);
        assert_eq!(row["state"], "opaque");
        assert_eq!(row["degradation_reason"], "accessibility");
    }
}

#[test]
fn bl2052_the_output_is_deterministic_json() {
    let a = serde_json::to_string(&report(&state())).unwrap();
    let b = serde_json::to_string(&report(&state())).unwrap();
    assert_eq!(a, b);
}

#[test]
fn bl2052_the_tools_read_the_live_report_and_scene_through_the_inspect_socket() {
    use sankasi_compositor::inspect_socket::{fetch, InspectSocket};
    let dir = std::env::temp_dir().join(format!("bl2052-{}", std::process::id()));
    let sock = InspectSocket::bind_in(&dir).expect("socket");
    let s = state();
    let body = serde_json::json!({ "materials": report(&s), "scene": sankasi_compositor::scene_dump::dump(&s) }).to_string();
    let path = dir.join("compositor.sock");
    let client = std::thread::spawn({ let p = path.clone(); move || fetch(&p).unwrap() });
    for _ in 0..200 {
        if sock.has_pending() { sock.poll(&body); break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let got = client.join().unwrap();
    assert_eq!(got["materials"], report(&s));
    assert_eq!(got["scene"]["surfaces"].as_array().unwrap().len(), 2);
    // and the binaries print the same key
    let again = std::thread::spawn({ let p = path.clone(); move || std::process::Command::new(env!("CARGO_BIN_EXE_sk-material-report")).arg(&p).output().unwrap() });
    for _ in 0..200 {
        if sock.has_pending() { sock.poll(&body); break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let out = again.join().unwrap();
    assert!(out.status.success());
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed, report(&s));
    drop(sock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL2281: each glass row carries the applied tint alpha, saturation, grain alpha, edge_definition alpha and elevation level of its
/// material for the active theme (the depth-text-glass.md values); Reduce transparency shows opaque with none of them.
#[test]
fn bl2281_the_rows_carry_the_applied_table_values_for_the_active_theme() {
    for dark in [true, false] {
        let mut s = state();
        s.windows_dark = dark;
        let r = report(&s);
        let rows = rows(&r);
        let (launcher, volume) = (rows[0], rows[1]);
        assert_eq!(launcher["glass_material"], "launcher");
        assert_eq!(volume["glass_material"], "popover");
        let pick = |dark_v: f64, light_v: f64| serde_json::json!(if dark { dark_v } else { light_v });
        for (row, tint, noise, edge, sat, level) in [(launcher, pick(0.66, 0.72), pick(0.014, 0.012), pick(0.10, 0.14), 0.95, 3), (volume, pick(0.68, 0.74), pick(0.014, 0.012), pick(0.10, 0.14), 0.95, 2)] {
            let a = &row["applied"];
            let near = |v: &serde_json::Value, want: &serde_json::Value| (v.as_f64().unwrap() - want.as_f64().unwrap()).abs() < 1e-6;
            assert!(near(&a["tint_alpha"], &tint), "{row}");
            assert!(near(&a["noise_alpha"], &noise), "{row}");
            assert!(near(&a["edge_definition_alpha"], &edge), "{row}");
            assert!((a["saturation"].as_f64().unwrap() - sat).abs() < 1e-6, "{row}");
            assert_eq!(row["elevation_level"], level);
            assert_eq!(row["tint_clamp"], 0.0);
        }
    }
    let mut s = state();
    s.display_modes.reduced_transparency = true;
    for row in rows(&report(&s)) {
        assert!(row["applied"].is_null(), "opaque: no tint, saturation or grain values: {row}");
        assert_eq!(row["elevation_level"], 0);
    }
}

/// BL9956 (owner/no-glass-menus-and-bodies): the launcher panel and the status popovers are solid `sankasi_ui::material` bodies.
/// Their rows name the material and its opaque RGB, carry no blur, no glass state, no tint and no tint clamp; the top bar's
/// own row keeps its glass.
#[test]
fn bl9956_every_menu_popover_row_is_a_solid_material_with_no_blur_no_tint() {
    for dark in [true, false] {
        let mut s = state();
        s.windows_dark = dark;
        let (w, h) = (300u32, 300u32);
        for (id, kind, ns) in [
            (12u64, ShellKind::Launcher, "sankasi-wifi-menu"),
            (13, ShellKind::ControlCentre, "sankasi-control-centre"),
            (14, ShellKind::Launcher, "sankasi-calendar"),
        ] {
            let r = Rect { x: 100, y: 40, width: w, height: h };
            sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(id), kind, r, 50, 0, None, ns.into());
            sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(id), ClientBufferPixels { width: w, height: h, scale: 1, pixels: [14u8, 18, 22, 184].repeat((w * h) as usize) });
        }
        for row in rows(&report(&s)) {
            let solid = &row["solid_material"];
            let surface = row["surface"].as_str().unwrap();
            assert!(surface != "layer:sankasi-launcher" && surface != "layer:sankasi-volume-menu", "BL9956 only re-reads the new rows");
            assert!(solid["glass"].as_bool() == Some(false), "BL9956 {} must be solid: {row}", row["surface"]);
            assert_eq!(solid["kind"], "material.popover", "{row}");
            let body = solid["body"].as_array().unwrap();
            let want = if dark { [0x2a, 0x2a, 0x2c] } else { [0xff, 0xff, 0xff] };
            assert_eq!([body[0].as_u64().unwrap(), body[1].as_u64().unwrap(), body[2].as_u64().unwrap()], want, "{row}");
            assert_eq!(row["token"], "windowBackground", "{row}");
            assert_eq!(row["blur_class"], "None", "{row}");
            assert_eq!(row["blur_radius_px"], 0, "{row}");
            assert_eq!(row["state"], "opaque", "{row}");
            assert_eq!(row["backdrop_source"], "none", "{row}");
            assert_eq!(row["glass_material"], "material.popover", "{row}");
            assert!(row["applied"].is_null(), "{row}");
            assert_eq!(row["tint_clamp"], 0.0, "{row}");
        }
    }
}
