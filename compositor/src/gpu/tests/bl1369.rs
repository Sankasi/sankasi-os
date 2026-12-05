//! Actual EGL frames for independent secondary wallpaper readiness and retention.
use super::*;
use crate::{decode::WallpaperFitMode, shell};

#[test]
#[serial_test::serial(gpu)]
fn bl1369_gpu_secondary_updates_after_cold_decode_and_keeps_pixels_after_eviction() {
    let _home = crate::home_guard();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/wallpapers"));
    let path = crate::config::platform_files::wallpaper_choice(assets, None, None).unwrap();
    let _environment = shell::bl1369_tests::Environment::new(&path);
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1369-GPU-A".into(),
        physical_size: (640, 480),
        ..Default::default()
    });
    let (w, h) = (192, 320);
    s.register_secondary_output(
        OutputConfig {
            name: "BL1369-GPU-B".into(),
            physical_size: (w, h),
            ..Default::default()
        },
        (640, 0),
    );
    shell::add_shell_surface(
        &mut s,
        ShellSurfaceId(1369),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        },
        0,
    );
    s.cursor_position = (600.0, 470.0);
    let view = s.enter_output_view(1).unwrap();
    let mut g = gpu(w, h).expect("BL1369 requires real headless EGL");
    // The first background starts asynchronous decode. Decode completion must
    // repaint this monitor without relying on the primary surface being dirty.
    g.frame(&s, true, 0).unwrap();
    shell::decode_wallpaper_for_test(path.to_str().unwrap(), WallpaperFitMode::Fill, w, h);
    let want = shell::compose_below(&s, 1).unwrap();
    g.frame(&s, true, 0).unwrap();
    let ready = g.read_offscreen().unwrap();
    assert!(
        ready == want,
        "secondary GPU background did not update when decode became ready"
    );
    assert!(g.layered_frames >= 2, "must exercise real GPU composition");
    if let Some(dir) = std::env::var_os("BL1369_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            std::path::Path::new(&dir).join("GPU-secondary.png"),
            &ready,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    for size in [(80, 80), (96, 64)] {
        shell::decode_wallpaper_for_test(
            path.to_str().unwrap(),
            WallpaperFitMode::Fill,
            size.0,
            size.1,
        );
    }
    assert!(
        !shell::secondary_wallpaper_ready(&s.output.name, (w, h)),
        "real decode entry must be evicted"
    );
    // A new background upload (e.g. after framebuffer invalidation) must use
    // the monitor's retained pixels, rather than falling back to plain ground.
    g.bg_sig = None;
    g.whole_next = true;
    g.frame(&s, true, 0).unwrap();
    assert!(
        g.read_offscreen().unwrap() == want,
        "GPU recomposition lost wallpaper after decode eviction"
    );
    let dir = tempfile::tempdir().unwrap();
    let replacement = dir.path().join("replacement.png");
    image::RgbImage::from_pixel(4, 4, image::Rgb([52, 72, 101]))
        .save(&replacement)
        .unwrap();
    std::env::set_var("SANKASI_WALLPAPER", &replacement);
    shell::invalidate_wallpaper_cache();
    shell::decode_wallpaper_for_test(replacement.to_str().unwrap(), WallpaperFitMode::Fill, w, h);
    g.frame(&s, true, 0).unwrap();
    assert!(
        g.read_offscreen().unwrap() == [52, 72, 101, 255].repeat((w * h) as usize),
        "secondary GPU background must update when the picture changes"
    );
    s.leave_output_view(view);
}
