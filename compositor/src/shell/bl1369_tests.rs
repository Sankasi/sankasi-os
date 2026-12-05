//! BL1369: real default pixels at native 4K and independent per-monitor crops.
use super::*;
use crate::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};
use image::GenericImageView;

pub(crate) struct Environment {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _home: tempfile::TempDir,
}
impl Environment {
    pub(crate) fn new(path: &std::path::Path) -> Self {
        let home = tempfile::tempdir().unwrap();
        let keys = [
            "HOME",
            "XDG_CONFIG_HOME",
            "SANKASI_WALLPAPER",
            sankasi_env::legacy::WALLPAPER_ENV,
        ];
        let saved = keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect();
        std::env::set_var("HOME", home.path());
        std::env::set_var("XDG_CONFIG_HOME", home.path().join("config"));
        // Isolate the catalogue's real default from the test host's /etc choice.
        std::env::set_var("SANKASI_WALLPAPER", path);
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        invalidate_wallpaper_cache();
        Self { saved, _home: home }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        set_clock_minutes_for_tests(None);
        set_clock_epoch_for_tests(None);
        invalidate_wallpaper_cache();
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}
fn output(name: &str, size: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: size,
        scale,
        ..Default::default()
    }
}
fn frame(s: &mut CompositorState, idx: usize) -> Vec<u8> {
    let view = if idx == 0 {
        None
    } else {
        Some(s.enter_output_view(idx).unwrap())
    };
    let pixels = compose_physical(s, s.output.buffer_scale(), false).unwrap();
    if let Some(view) = view {
        s.leave_output_view(view);
    }
    pixels
}
fn reference(source: &image::DynamicImage, w: u32, h: u32) -> Vec<u8> {
    let (sw, sh) = source.dimensions();
    let (cw, ch) = if sw as u64 * h as u64 > sh as u64 * w as u64 {
        (sh * w / h, sh)
    } else {
        (sw, sw * h / w)
    };
    let crop = source.crop_imm((sw - cw) / 2, (sh - ch) / 2, cw, ch);
    image::imageops::resize(
        &crop.to_rgba8(),
        w,
        h,
        image::imageops::FilterType::Triangle,
    )
    .into_raw()
}
fn error(actual: &[u8], expected: &[u8]) -> (f64, u8) {
    assert_eq!(actual.len(), expected.len());
    let mut sum = 0u64;
    let mut max = 0;
    for (i, (&a, &b)) in actual.iter().zip(expected).enumerate() {
        if i % 4 == 3 {
            assert_eq!(a, 255);
            continue;
        }
        let d = a.abs_diff(b);
        sum += d as u64;
        max = max.max(d);
    }
    (sum as f64 / (actual.len() / 4 * 3) as f64, max)
}
fn while_decoder_busy(render: impl FnOnce()) {
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _busy = WP_DECODE.lock().unwrap();
        held_tx.send(()).unwrap();
        // A blocking regression must fail with a timeout, not hang the suite.
        let _ = done_rx.recv_timeout(std::time::Duration::from_millis(1500));
    });
    held_rx.recv().unwrap();
    let start = std::time::Instant::now();
    render();
    let took = start.elapsed();
    let _ = done_tx.send(());
    holder.join().unwrap();
    assert!(
        took < std::time::Duration::from_millis(1000),
        "wallpaper redraw blocked on another decoder: {took:?}"
    );
}

#[test]
fn bl1369_default_4k_fills_each_monitor_and_stays_static_after_cache_eviction() {
    let _home = crate::home_guard();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/wallpapers"));
    let path = crate::config::platform_files::wallpaper_choice(assets, None, None).unwrap();
    let source = image::open(&path).expect("decode actual shipped default");
    assert_eq!(
        source.dimensions(),
        (3840, 2160),
        "native 4K asset required"
    );
    let _environment = Environment::new(&path);
    let helper = if sankasi_env::var_os("SANKASI_DECODE_HELPER").is_some() {
        let status = crate::decode::selftest().expect("configured sandboxed helper must work");
        assert!(status.contains("seccomp=true"));
        Some(status)
    } else {
        None
    };
    let monitors = [
        output("BL1369-4K", (3840, 2160), 2.0),
        output("BL1369-Portrait", (1080, 1920), 1.0),
        output("BL1369-Ultrawide", (2560, 1080), 1.0),
        output("BL1369-Compact", (1280, 1024), 1.0),
    ];
    let mut s = CompositorState::new(monitors[0].clone());
    for (cfg, pos) in monitors
        .iter()
        .skip(1)
        .zip([(1920, 0), (3000, 0), (5560, 0)])
    {
        s.register_secondary_output(cfg.clone(), pos);
    }
    s.cursor_position = (600.0, 400.0);
    add_shell_surface(
        &mut s,
        ShellSurfaceId(1369),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        0,
    );
    set_wallpaper_output(&s.output.name);
    let mut expected = Vec::new();
    let mut records = Vec::new();
    for (idx, cfg) in monitors.iter().enumerate() {
        let (w, h) = cfg.physical_size;
        // Deterministically complete the real pre-warm before the first present.
        decode_wallpaper_for_test(
            path.to_str().unwrap(),
            crate::decode::WallpaperFitMode::Fill,
            w,
            h,
        );
        if idx == 0 {
            render_to_texture(&mut s, ShellSurfaceId(1369)).unwrap();
        }
        let pixels = frame(&mut s, idx);
        let want = reference(&source, w, h);
        let (mean, max) = error(&pixels, &want);
        assert!(
            mean <= 0.6 && max <= 2,
            "initial full-output fill: {} mean={mean} max={max}",
            cfg.name
        );
        if idx == 0 {
            assert!(
                pixels == source.to_rgba8().into_raw(),
                "4K must retain the source detail without upscaling"
            );
        }
        if let Some(dir) = std::env::var_os("BL1369_EVIDENCE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            image::save_buffer(
                std::path::Path::new(&dir).join(format!("{}.png", cfg.name)),
                &pixels,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        records.push(
            serde_json::json!({"output":cfg.name,"size":[w,h],"scale":cfg.scale,
            "fill_mean_byte_error":mean,"fill_max_byte_error":max}),
        );
        expected.push(pixels);
    }
    // Three distinct secondary sizes exceed the two-entry decode cache. A presented image
    // must remain visible after another monitor evicts its decode-cache entry.
    let mut seat = crate::input::InputSeat::new_test(1920, 1080);
    let mut primary_redraws = 0;
    let mut stability_rounds = 0;
    for (minute, epoch, delta) in [
        (0, 0, (40.0, 50.0)),
        (7 * 60, 86400, (1500.0, 200.0)),
        (19 * 60, 365 * 86400, (1300.0, 100.0)),
    ] {
        set_clock_minutes_for_tests(Some(minute));
        set_clock_epoch_for_tests(Some(epoch));
        seat.simulate_pointer_motion(delta.0, delta.1, &mut s);
        assert!(
            !dynamic_wallpaper_due() && !slideshow_due(),
            "default must stay static over time"
        );
        // Decode-ready notifications can dirty the primary while a different
        // output still owns the decoder lock. Its last valid frame must stay.
        while_decoder_busy(|| {
            render_to_texture(&mut s, ShellSurfaceId(1369)).unwrap();
        });
        primary_redraws += 1;
        for idx in 0..monitors.len() {
            let pixels = frame(&mut s, idx);
            let (mean, max) = error(&pixels, &expected[idx]);
            assert!(
                pixels == expected[idx],
                "wallpaper changed after input/time/cache eviction: {} mean={mean} max={max}",
                monitors[idx].name
            );
        }
        stability_rounds += 1;
    }
    if let Some(dir) = std::env::var_os("BL1369_EVIDENCE_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("measured.json"), serde_json::to_vec_pretty(
            &serde_json::json!({"source":path.file_name().unwrap().to_string_lossy(),"source_size":source.dimensions(),
                "helper":helper,"outputs":records,"stable_input_time_rounds":stability_rounds,"primary_busy_redraws":primary_redraws})).unwrap()).unwrap();
    }
}

#[test]
fn bl1369_retained_output_reloads_same_path_resizes_and_releases_disabled_monitors() {
    let _home = crate::home_guard();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wallpaper.png");
    let write = |colour| {
        image::RgbImage::from_pixel(4, 4, image::Rgb(colour))
            .save(&path)
            .unwrap()
    };
    write([24, 55, 81]);
    let _environment = Environment::new(&path);
    let mut s = CompositorState::new(output("BL1369-Life-A", (64, 64), 1.0));
    s.register_secondary_output(output("BL1369-Life-B", (64, 64), 1.0), (64, 0));
    add_shell_surface(
        &mut s,
        ShellSurfaceId(1369),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
        },
        0,
    );
    let warm = |w, h| {
        decode_wallpaper_for_test(
            path.to_str().unwrap(),
            crate::decode::WallpaperFitMode::Fill,
            w,
            h,
        )
    };
    warm(64, 64);
    let first = frame(&mut s, 1);
    assert!(first == [24, 55, 81, 255].repeat(64 * 64));
    // Unrelated desktop.json rewrites invalidate choices, not image contents.
    invalidate_wallpaper_choice();
    warm(16, 16);
    warm(24, 24);
    assert!(
        !secondary_wallpaper_ready("BL1369-Life-B", (64, 64)),
        "decode really was evicted"
    );
    let view = s.enter_output_view(1).unwrap();
    assert!(
        wallpaper_ready(&s),
        "GPU readiness must retain the presented image"
    );
    s.leave_output_view(view);
    assert!(
        frame(&mut s, 1) == first,
        "choice-only reload must preserve still-current pixels"
    );
    // Explicit invalidation must refresh even when the filename is unchanged.
    write([91, 110, 130]);
    invalidate_wallpaper_cache();
    warm(64, 64);
    assert!(
        frame(&mut s, 1) == [91, 110, 130, 255].repeat(64 * 64),
        "same-path file reload stayed stale"
    );
    s.outputs[1].config.physical_size = (80, 48);
    warm(80, 48);
    assert!(
        frame(&mut s, 1) == [91, 110, 130, 255].repeat(80 * 48),
        "resized monitor reused wrong-size pixels"
    );
    assert_eq!(
        s.wallpaper_tiles.lock().unwrap().len(),
        1,
        "one shared image per monitor"
    );
    s.outputs[1].active = false;
    let _ = frame(&mut s, 0);
    assert!(
        s.wallpaper_tiles.lock().unwrap().is_empty(),
        "disabled monitor must release its frame"
    );
}
