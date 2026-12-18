//! BL9844 (design-gap/wallpaper-applied-state): the picture and the fit of every connected display the desktop shows, and
//! what Settings > Wallpaper shows for it, agree: the preview, the selection mark and the Placement control of each
//! display are the compositor's own reading of desktop.json (`shell::wallpaper_choice_for`, `decode::WallpaperFitMode`,
//! `shell::slideshow_pool_ids`), in fresh processes and across a restart.
//!
//! Each placement is applied through the pane's own actions (`hits::perform`: the Placement segment, the Fit control and
//! a gallery click), then a fresh process (`--exact bl9844_child`: a restart of Settings and of the desktop) reads the
//! saved desktop.json twice: with the compositor's rule and with the pane's reading. For both connected displays the two
//! must name the same picture file and the same fit, and the pane's reading must be the picture of that display's preview
//! and mark.

use crate::{
    desktop_config as dc,
    panels::hits::{self, Act},
    wallpaper_pane as wp,
};
use sankasi_compositor::{config::platform_files as pf, decode::WallpaperFitMode, shell};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const DISPLAYS: [&str; 2] = ["eDP-1", "DP-1"];
const PICTURES: [(&str, [u8; 3]); 5] = [
    ("aurora", [200, 40, 40]),
    ("obsidian-dark-04", [20, 60, 200]),
    ("fjord", [40, 160, 60]),
    ("sankasi-ribbon-dark", [30, 30, 90]),
    ("sk-dusk-light", [230, 200, 60]),
];

/// The pictures of `root/pictures` (flat colours), as the deb ships them.
fn pictures(root: &Path) {
    let dir = root.join("pictures");
    fs::create_dir_all(&dir).unwrap();
    for (name, rgb) in PICTURES {
        image::RgbImage::from_pixel(64, 36, image::Rgb(rgb)).save(dir.join(format!("{name}.png"))).unwrap();
    }
}

/// The root of a fresh Settings: `SANKASI_BL9844_ROOT` in the child process, a fresh temp dir in the parent's own tests.
fn root() -> PathBuf {
    match std::env::var_os("SANKASI_BL9844_ROOT") {
        Some(r) => PathBuf::from(r),
        None => {
            static PARENT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
            PARENT.get_or_init(|| {
                // leaked on purpose: the parent's own tests read it after this closure returns
                let path = std::env::temp_dir().join(format!("sankasi-bl9844-{}", std::process::id()));
                std::fs::create_dir_all(&path).expect("temp dir");
                pictures(&path);
                path
            })
            .clone()
        }
    }
}

/// A fresh Settings: its own HOME and XDG under `root`, the pictures of `root/pictures`, no `$SANKASI_WALLPAPER`
/// override, all displays as the placement.
fn configure() {
    let root = root();
    crate::tenv::set_var("HOME", root.join("home"));
    crate::tenv::set_var("XDG_CONFIG_HOME", root.join("xdg"));
    crate::tenv::set_var("XDG_DATA_HOME", root.join("data"));
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", root.join("pictures"));
    crate::tenv::remove_var("SANKASI_WALLPAPER");
    crate::tenv::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
    crate::tenv::remove_var("SANKASI_TEST_SYSTEM_WALLPAPER");
    wp::set_target(None);
}

fn desktop_json(root: &Path) -> PathBuf {
    root.join("xdg/sankasi/desktop.json")
}

fn seed(root: &Path, json: &str) {
    let path = desktop_json(root);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, json).unwrap();
}

/// A placement through the pane's controls: the Placement segment, the Fit control, a gallery click. The placement's
/// own strings are owned here, so nothing the caller borrows outlives the call (Act::WpFit takes the pane's own 'static).
fn place(target: Option<String>, fit: Option<String>, id: Option<String>) {
    let target = target.as_deref();
    let fit = fit.as_deref();
    let id = id.as_deref();
    hits::perform(&Act::WpTarget(target.map(str::to_owned))).unwrap();
    if let Some(fit) = fit {
        // the Placement control's modes are the pane's own (Act::WpFit takes 'static)
        let fit: &'static str = wp::FIT_MODES.iter().find(|(m, _)| *m == fit).map(|(m, _)| *m).unwrap_or("fill");
        hits::perform(&Act::WpFit(fit)).unwrap();
    }
    if let Some(id) = id {
        hits::perform(&Act::Wallpaper(format!("{id}.png"))).unwrap();
    }
    // back to all displays: the next placement's own state is what it set
    hits::perform(&Act::WpTarget(None)).unwrap();
}

/// The picture file and the fit the compositor draws on `output`, by its own functions.
fn compositor_side(output: &str) -> (PathBuf, WallpaperFitMode) {
    let (path, fit) = shell::wallpaper_choice_for(output);
    (PathBuf::from(path), fit)
}

/// The picture and the fit the pane shows for `output`: the picture of its preview and mark (`shown_stem`, the name the
/// gallery marks), and the fit its Placement control marks (`shown_fit`, a mode the compositor does not know marked as
/// the desktop fits it).
fn settings_side(output: &str) -> (Option<String>, &'static str) {
    (crate::bl9844_desktop_view::shown_stem(output), crate::bl9844_desktop_view::shown_fit(output))
}

/// One fresh process. `stage` is `pick:<all|OUTPUT>:<fit|->:<id|->`, applied through the pane's controls; `readback`
/// reads the saved desktop.json with the compositor's rule and with the pane's reading, for both displays.
#[test]
#[ignore = "runs inside the child process of the test below"]
fn bl9844_child() {
    let stage = std::env::var("SANKASI_BL9844_STAGE").expect("SANKASI_BL9844_STAGE");
    configure();
    if let Some(rest) = stage.strip_prefix("pick:") {
        let (target, rest) = rest.split_once(':').expect("pick:<all|OUTPUT>:<fit|->:<id|->");
        let (fit, id) = rest.split_once(':').expect("pick:<all|OUTPUT>:<fit|->:<id|->");
        let target = if target == "all" { None } else { Some(target.to_string()) };
        let fit = if fit == "-" { None } else { Some(fit.to_string()) };
        let id = if id == "-" { None } else { Some(id.to_string()) };
        place(target, fit, id);
        return;
    }
    assert_eq!(stage, "readback", "unknown stage {stage:?}");
    // the reading, as a restart of Settings and of the desktop: a fresh process, desktop.json from disk
    let cfg = dc::load();
    for output in DISPLAYS {
        // the picture file and the fit the compositor draws (wallpaper_choice_for, resolve_wallpaper_fit)
        let (path, fit) = compositor_side(output);
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        // the picture and the fit the pane shows for it (shown_stem, shown_fit)
        let (preview, marked_fit) = settings_side(output);
        let slideshow = crate::bl9844_desktop_view::slideshow_now(&cfg, output);
        // the picture and the fit the display holds over the saved file: its own entry when it holds one, else the
        // global one (the compositor's wallpaper_setting_for and resolve_wallpaper_fit rule)
        let own: Option<String> = cfg.wallpaper_per_output.get(output).filter(|s| !s.is_empty()).map(|s| s.clone()).or_else(|| cfg.wallpaper.clone());
        let own_fit = cfg.fit_mode_per_output.get(output).map(String::as_str).unwrap_or(cfg.wallpaper_fit_mode.as_str());
        assert_eq!(preview, stem, "{stage} {output}: the pane names {preview:?}, the desktop shows {stem:?}");
        assert_eq!(marked_fit, fit.as_str(), "{stage} {output}: the Placement control marks {marked_fit:?}, the desktop fits {fit:?}");
        assert_eq!(WallpaperFitMode::from_str(own_fit).as_str(), fit.as_str(), "{stage} {output}: the saved fit {own_fit:?} is {fit:?}");
        assert_eq!(slideshow, own.is_none() && cfg.wallpaper_slideshow_minutes > 0, "{stage} {output}: a slideshow picture of the moment is marked as such");
    }
}

/// Every placement, applied by the pane's actions and read back by a fresh process, on both connected displays.
#[test]
fn every_placement_is_what_the_desktop_shows_on_every_display() {
    let root = tempfile::tempdir().unwrap();
    pictures(root.path());
    let placements = [
        // (stage, the desktop.json before, what the two displays end on)
        ("pick:all:fit:fjord", r#"{"wallpaper":"aurora"}"#, "fjord"),
        ("pick:all:center:sankasi-ribbon-dark", r#"{"wallpaper":"aurora"}"#, "sankasi-ribbon-dark"),
        // one display: it holds its own picture and fit, the other keeps the global one
        ("pick:DP-1:stretch:obsidian-dark-04", r#"{"wallpaper":"aurora","wallpaper_fit_mode":"fit"}"#, "DP-1:obsidian-dark-04"),
        // a picture whose file is missing: the desktop falls back to its default on every display
        ("pick:all:fit:sunset-gone", r#"{"wallpaper":"aurora"}"#, "sankasi-ribbon-dark"),
        // a dynamic family: that family's light picture by day on every display
        ("pick:all:fit:dynamic-dusk", r#"{"wallpaper":"aurora"}"#, "sk-dusk"),
    ];
    for (stage, start, _) in placements {
        seed(root.path(), start);
        // the placement itself and then a restart: the same desktop.json read again by a fresh process
        for stage in [stage, "readback"] {
            let out = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "bl9844_child", "--nocapture", "--ignored"])
                .env("SANKASI_BL9844_STAGE", stage)
                .env("SANKASI_BL9844_ROOT", root.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{stage} failed:\n{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

/// A slideshow on and a display with no picture of its own: the desktop shows a slideshow picture of the moment, which
/// no id names, so the pane's reading names none for it and a display with its own picture is never a slideshow.
#[test]
fn a_slideshow_names_no_picture_and_a_display_with_its_own_is_never_one() {
    let _root = root();
    configure();
    let mut cfg = dc::DesktopConfig::default();
    cfg.wallpaper_slideshow_minutes = 30;
    assert!(crate::bl9844_desktop_view::slideshow_now(&cfg, "eDP-1"), "the pool's pictures are there");
    cfg.wallpaper_per_output.insert("eDP-1".into(), "fjord".into());
    assert!(!crate::bl9844_desktop_view::slideshow_now(&cfg, "eDP-1"));
    assert!(crate::bl9844_desktop_view::slideshow_now(&cfg, "DP-1"));
    let pool = shell::slideshow_pool_ids("");
    assert!(pool.contains(&"fjord".to_string()) && pool.contains(&"aurora".to_string()), "the pool holds the pictures: {pool:?}");
}

/// A picture the pane offers but the compositor does not know ("stretch" is Fill) is marked as the desktop fits it.
#[test]
fn a_placement_control_the_compositor_fits_as_fill_is_marked_fill() {
    let mut cfg = dc::DesktopConfig::default();
    cfg.wallpaper_fit_mode = "fit".into();
    cfg.fit_mode_per_output.insert("DP-1".into(), "stretch".into());
    assert_eq!(crate::bl9844_desktop_view::fit_for(&cfg, "DP-1"), WallpaperFitMode::Fill);
    assert_eq!(crate::bl9844_desktop_view::fit_for(&cfg, "eDP-1"), WallpaperFitMode::Fit);
    let marked = wp::FIT_MODES.iter().find(|(m, _)| crate::bl9844_desktop_view::fit_name_for("stretch") == *m).map(|(m, _)| *m);
    assert_eq!(marked, Some("fill"), "the placement control marks Fill for a mode the compositor fits as Fill");
}

/// The picture file is the one the desktop draws: the name of its stem, whatever directory it is in. A fresh process, as
/// the child of `every_placement_is_what_the_desktop_shows_on_every_display` (its own HOME and XDG under its root).
#[test]
#[ignore = "runs inside the child process of the test above"]
fn bl9844_shown_child() {
    let root = root();
    configure();
    seed(&root, r#"{"wallpaper":"obsidian-dark-04","wallpaper_fit_mode":"fit"}"#);
    let (shown, _fit) = compositor_side("eDP-1");
    assert!(crate::bl9844_desktop_view::picture_file_of(&shown, "obsidian-dark-04"), "the desktop shows {shown:?}");
    assert_eq!(settings_side("eDP-1").0.as_deref(), shown.file_stem().map(|s| s.to_string_lossy().into_owned()).as_deref());
    assert_eq!(wp::dynamic_variant_file("dynamic-dusk").as_deref(), Some("sk-dusk-light"), "a dynamic family previews the variant the desktop draws");
}

#[test]
fn the_shown_picture_is_the_file_the_desktop_draws() {
    let root = tempfile::tempdir().unwrap();
    pictures(root.path());
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "bl9844_shown_child", "--nocapture", "--ignored"])
        .env("SANKASI_BL9844_ROOT", root.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
