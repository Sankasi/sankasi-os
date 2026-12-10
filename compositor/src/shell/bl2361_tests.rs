//! The desktop shows the wallpaper as designed (the test machine review 28 Nov 18:57: the desktop looked 3-4 times darker than fluid-default-dark.png; the
//! capture was in fact obsidian-dark-01 shown undimmed, the old picture chosen by something other than the default). Where nothing is drawn
//! over it, the composited CPU frame equals the wallpaper picture within 2 levels, and with no choice the default resolves to
//! fluid-default-dark whatever else is shipped.
use super::*;
use crate::state::OutputConfig;

fn px(f: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

#[test]
fn bl2361_the_composited_desktop_equals_the_default_wallpaper_where_nothing_is_drawn_over_it() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers/fluid-default-dark.png");
    let (w, h) = (1920u32, 1080u32);
    let _environment = crate::shell::bl1369_tests::Environment::new(&path);
    let mut state = CompositorState::new(OutputConfig { name: "BL2361".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    state.display_modes.reduced_motion = true;
    state.phase = crate::palette::PhaseState::starting_in(crate::palette::Phase::Session);
    state.cursor_position = (-100.0, -100.0);
    state.windows_dark = true;
    state.active_theme.variant = "dark".into();
    let reference = image::open(&path).unwrap().resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
    assert!(crate::shell::cached_wallpaper_pub(w, h).is_some(), "the wallpaper decodes at the output size");
    let frame = crate::shell::capture_without_remote_bar(&state).unwrap();
    // the points the review sampled (the teal form at about 1100,600 among them), away from the bar
    let mut worst = (0, 0u32, 0u32);
    for (fx, fy) in [(0.57, 0.55), (0.3, 0.3), (0.8, 0.7), (0.5, 0.9), (0.2, 0.8), (0.5, 0.5), (0.1, 0.5)] {
        let (x, y) = ((fx * w as f64) as u32, (fy * h as f64) as u32);
        let (a, b) = (px(&frame, w, x, y), reference.get_pixel(x, y).0);
        eprintln!("BL2361 ({x},{y}): composited {a:?} wallpaper {:?}", &b[..3]);
        let d = (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).max().unwrap();
        if d > worst.0 { worst = (d, x, y); }
    }
    assert!(worst.0 <= 2, "the composited desktop differs from the wallpaper by {} levels at ({}, {})", worst.0, worst.1, worst.2);
}

#[test]
fn bl2361_without_a_choice_the_default_is_fluid_default_dark_even_beside_the_older_pictures() {
    use crate::config::platform_files as pf;
    let dir = tempfile::tempdir().unwrap();
    // BL5028: BL4975 (owner) made the sankasi-ribbon pair the default wallpaper,
    // replacing the old Fluid pair (which stays selectable in Settings only).
    for f in ["obsidian-dark-01.png", "obsidian-dark-01.svg", "sk-bloom-dark.png", "fluid-default-dark.png", "fluid-default-light.png", "sankasi-ribbon-dark.png", "sankasi-ribbon-light.png"] {
        std::fs::write(dir.path().join(f), b"x").unwrap();
    }
    let dirs = [dir.path().to_path_buf()];
    for light in [false, true] {
        let got = pf::wallpaper_choice_themed(&dirs, None, None, light).unwrap();
        assert_eq!(got.file_name().unwrap().to_string_lossy(), if light { "sankasi-ribbon-light.png" } else { "sankasi-ribbon-dark.png" });
    }
    // only a choice (desktop.json) or the system file (/etc/sankasi/wallpaper) overrides it, in that order
    assert_eq!(pf::wallpaper_choice_themed(&dirs, Some("obsidian-dark-01"), None, false).unwrap().file_name().unwrap(), "obsidian-dark-01.png");
    assert_eq!(pf::wallpaper_choice_themed(&dirs, None, Some("/etc/x/obsidian-dark-01.png"), false).unwrap(), std::path::PathBuf::from("/etc/x/obsidian-dark-01.png"));
}
