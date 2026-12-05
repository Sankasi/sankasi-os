//! Real Settings actions, durable file replacement, and fresh compositor reads.
use crate::{
    desktop_config as dc,
    panels::hits::{self, Act},
};
use sankasi_compositor::{config::platform_files as pf, shell};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

const PICTURES: [(&str, [u8; 3]); 3] = [
    ("bl1370-global", [36, 87, 143]),
    ("bl1370-private", [132, 62, 105]),
    ("bl1370-final", [53, 124, 78]),
];

fn configure() -> PathBuf {
    let root = PathBuf::from(std::env::var_os("SANKASI_BL1370_ROOT").unwrap());
    crate::tenv::set_var("HOME", root.join("home"));
    crate::tenv::set_var("XDG_CONFIG_HOME", root.join("xdg"));
    root
}

/// The sandboxed decoder as the deb builds it (compositor/decode, release), for a machine that has no
/// /usr/libexec/sankasi/sankasi-decode installed (BL1625): the child sessions are pointed at it with SANKASI_DECODE_HELPER.
fn decode_helper() -> PathBuf {
    static HELPER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    HELPER
        .get_or_init(|| {
            if let Some(p) = sankasi_env::var_os("SANKASI_DECODE_HELPER").filter(|p| !p.is_empty()) {
                return PathBuf::from(p);
            }
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../compositor/decode");
            let target = std::env::temp_dir().join(format!("sankasi-bl1370-decode-{}", std::process::id()));
            let status = Command::new(env!("CARGO"))
                .args(["build", "--quiet", "--release", "--bin", "sankasi-decode", "--target-dir"])
                .arg(&target)
                .current_dir(&dir)
                .env_remove("CARGO_TARGET_DIR")
                .status()
                .expect("run cargo");
            assert!(status.success(), "cargo build sankasi-decode");
            target.join("release").join("sankasi-decode")
        })
        .clone()
}

fn action(target: Option<&str>, id: &str) {
    hits::perform(&Act::WpTarget(target.map(str::to_owned))).unwrap();
    hits::perform(&Act::Wallpaper(format!("{id}.png"))).unwrap();
}

fn raster(root: &Path, stage: &str, global_only: bool) {
    // Real library decoder is out of process, including JSON parsing. No
    // test-only in-process compositor decoder or injected wallpaper cache.
    let status = sankasi_compositor::decode::selftest().expect("sandboxed decoder is required");
    assert!(status.contains("seccomp=true"), "{status}");
    let cfg = pf::load_desktop_settings();
    let expected_global = if global_only {
        PICTURES[2].0
    } else {
        PICTURES[0].0
    };
    assert_eq!(cfg.wallpaper.as_deref(), Some(expected_global));
    assert_eq!(cfg.wallpaper_slideshow_minutes, 0);
    use sankasi_compositor::state::{
        CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
    };
    let monitors = [("HDMI-A-1", 128, 96), ("DP-1", 96, 128), ("DP-2", 160, 90)];
    let output = |name: &str, w, h| OutputConfig {
        name: name.into(),
        physical_size: (w, h),
        scale: 1.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output(monitors[0].0, 128, 96));
    state.register_secondary_output(output("DP-1", 96, 128), (128, 0));
    state.register_secondary_output(output("DP-2", 160, 90), (224, 0));
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1370),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 128,
            height: 96,
        },
        0,
    );
    for (idx, (name, w, h)) in monitors.into_iter().enumerate() {
        let (id, rgb) = if !global_only && name == "DP-1" {
            PICTURES[1]
        } else if global_only {
            PICTURES[2]
        } else {
            PICTURES[0]
        };
        shell::set_wallpaper_output(name);
        let (path, _) = shell::wallpaper_choice_for(name);
        assert_eq!(
            Path::new(&path),
            root.join("pictures").join(format!("{id}.png"))
        );
        let decoded = shell::cached_wallpaper_pub(w, h).expect("actual decoded wallpaper pixels");
        assert_eq!(decoded.len(), (w * h * 4) as usize);
        let view = if idx == 0 {
            None
        } else {
            Some(state.enter_output_view(idx).unwrap())
        };
        if idx == 0 {
            shell::render_to_texture(&mut state, ShellSurfaceId(1370)).unwrap();
        }
        let pixels = shell::compose_below(&state, 1).expect("actual per-monitor background frame");
        if let Some(view) = view {
            state.leave_output_view(view);
        }
        assert_eq!(pixels.len(), (w * h * 4) as usize);
        for p in pixels.chunks_exact(4) {
            assert_eq!(p, [rgb[0], rgb[1], rgb[2], 255]);
        }
        println!(
            "BL1370 stage={stage} output={name} size={w}x{h} rgb={rgb:?} pixels={}",
            w * h
        );
        if let Some(dir) = std::env::var_os("SANKASI_BL1370_EVIDENCE") {
            fs::create_dir_all(&dir).unwrap();
            image::save_buffer(
                PathBuf::from(dir).join(format!("{stage}-{name}.png")),
                &pixels,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

#[test]
fn bl1370_child_session() {
    let Ok(stage) = std::env::var("SANKASI_BL1370_STAGE") else {
        return;
    };
    let root = configure();
    match stage.as_str() {
        "settings-pick" => {
            let path = dc::config_path_for_tests();
            let before = fs::read(&path).unwrap();
            let mut held = fs::File::open(&path).unwrap();
            // Watch the same XDG file Settings writes, with no desktop signal.
            assert!(!shell::desktop_json_changed());
            action(None, PICTURES[0].0);
            assert!(
                shell::desktop_json_changed(),
                "XDG wallpaper changes must be observed"
            );
            let mut old = Vec::new();
            held.read_to_end(&mut old).unwrap();
            assert_eq!(
                old, before,
                "save must atomically replace, never truncate a reader's inode"
            );
            action(Some("DP-1"), PICTURES[1].0);
            let mut cfg = dc::load();
            cfg.clock_format_24h = false;
            dc::save(&cfg).unwrap();
            raster(&root, &stage, false);
        }
        "logout" | "reboot" => raster(&root, &stage, false),
        "settings-all" => {
            action(None, PICTURES[2].0);
            assert!(dc::load().wallpaper_per_output.is_empty());
            raster(&root, &stage, true);
        }
        "reboot-all" => raster(&root, &stage, true),
        _ => panic!("unknown test stage"),
    }
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(dc::config_path_for_tests()).unwrap()).unwrap();
    assert_eq!(value["future_compositor_key"], "preserved");
}

#[test]
fn bl1370_settings_wallpapers_survive_fresh_logout_and_reboot_processes_on_every_monitor() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("xdg/sankasi");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("desktop.json"),r#"{"wallpaper":"old", "wallpaper_per_output":{"DP-2":"stale"}, "wallpaper_slideshow_minutes":30, "future_compositor_key":"preserved"}"#).unwrap();
    let pictures = root.path().join("pictures");
    fs::create_dir_all(&pictures).unwrap();
    for (name, rgb) in PICTURES {
        image::save_buffer(
            pictures.join(format!("{name}.png")),
            &[rgb[0], rgb[1], rgb[2], 255].repeat(32 * 24),
            32,
            24,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    for stage in [
        "settings-pick",
        "logout",
        "reboot",
        "settings-all",
        "reboot-all",
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bl1370_tests::bl1370_child_session",
                "--nocapture",
            ])
            .env("SANKASI_DECODE_HELPER", decode_helper())
            .env("SANKASI_BL1370_STAGE", stage)
            .env("SANKASI_BL1370_ROOT", root.path())
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("xdg"))
            .env("SANKASI_WALLPAPER_DIR", &pictures)
            .env_remove("SANKASI_WALLPAPER")
            .env_remove(sankasi_env::legacy::WALLPAPER_ENV)
            .output()
            .unwrap();
        print!("{}", String::from_utf8_lossy(&output.stdout));
        assert!(
            output.status.success(),
            "fresh {stage} failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn bl1370_legacy_wallpaper_setters_apply_to_every_monitor() {
    for setter in [
        dc::set_wallpaper as fn(&str) -> Result<(), String>,
        crate::system_info::set_wallpaper,
    ] {
        let mut cfg = dc::DesktopConfig::default();
        cfg.wallpaper_slideshow_minutes = 30;
        cfg.wallpaper_per_output
            .insert("DP-1".into(), "stale".into());
        dc::save(&cfg).unwrap();
        setter("bl1370-final.png").unwrap();
        let restored = dc::load();
        assert_eq!(restored.wallpaper.as_deref(), Some("bl1370-final"));
        assert!(restored.wallpaper_per_output.is_empty());
        assert_eq!(restored.wallpaper_slideshow_minutes, 0);
    }
}
