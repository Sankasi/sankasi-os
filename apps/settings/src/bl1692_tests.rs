//! BL1692: the Wallpaper pane's "In use" badge, preview and name follow the file the desktop really shows.
use crate::{
    desktop_config as dc,
    panels::hits::{self, Act},
    wallpaper_pane as wp,
};
use std::{fs, path::{Path, PathBuf}, process::Command};

const AURORA: [u8; 3] = [200, 40, 40];
const OBSIDIAN: [u8; 3] = [20, 60, 200];

fn pictures(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    // BL5086: the no-choice fallback is the compositor's themed default
    // (sankasi-ribbon-dark), so the fixture ships it like the compositor's dirs do.
    for (name, rgb) in [("aurora", AURORA), ("obsidian-dark-04", OBSIDIAN), ("fjord", [40, 160, 60]), ("sankasi-ribbon-dark", [30, 30, 90])] {
        image::RgbImage::from_pixel(64, 36, image::Rgb(rgb)).save(dir.join(format!("{name}.png"))).unwrap();
    }
}

fn configure(root: &Path) {
    crate::tenv::set_var("HOME", root.join("home"));
    crate::tenv::set_var("XDG_CONFIG_HOME", root.join("xdg"));
    crate::tenv::set_var("XDG_DATA_HOME", root.join("data"));
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", root.join("pictures"));
    crate::tenv::remove_var("SANKASI_WALLPAPER");
    crate::tenv::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
    wp::set_page_override(None);
}

fn set_global(wallpaper: Option<&str>) {
    let path = dc::config_path_for_tests();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let json = match wallpaper {
        Some(w) => format!(r#"{{"wallpaper": "{w}"}}"#),
        None => "{}".to_string(),
    };
    fs::write(path, json).unwrap();
}

/// The gallery tile of `file` as pixels (badge included), drawn by the real pane.
fn tile_pixels(file: &str) -> Vec<u32> {
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = FontCache::new(13.0);
    // BL9034: the pane scrolls and the gallery lies below both columns: draw into a frame tall enough for it
    let mut frame = Renderer::new(900, 3000);
    frame.clear(theme.bg);
    hits::clear();
    crate::panels::draw_wallpaper_focus(&mut frame, &theme, &mut font, 272, 60, 596, 0);
    let tile = hits::all().into_iter().find(|h| h.act == Act::Wallpaper(file.to_string())).expect("the gallery shows the picture");
    let (w, _) = frame.size_px();
    let mut out = Vec::new();
    for y in tile.y..tile.y + 40 {
        for x in tile.x..tile.x + tile.w {
            out.push(frame.pixels()[(y as u32 * w + x as u32) as usize]);
        }
    }
    out
}

fn fresh() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    pictures(&root.path().join("pictures"));
    configure(root.path());
    root
}

#[test]
fn the_applied_picture_is_what_the_compositor_resolves_not_the_stored_preference() {
    let root = fresh();
    // BL5086: nothing stored - the compositor's themed default (sankasi-ribbon-dark) is what the desktop shows
    set_global(None);
    assert_eq!(wp::applied_id(&dc::load(), &None).as_deref(), Some("sankasi-ribbon-dark"));
    // a stored id whose file is missing: the desktop falls back to the themed default, the pane must too
    set_global(Some("sunset-gone"));
    assert_eq!(wp::applied_id(&dc::load(), &None).as_deref(), Some("sankasi-ribbon-dark"));
    // a stored id that exists
    set_global(Some("obsidian-dark-04"));
    assert_eq!(wp::applied_id(&dc::load(), &None).as_deref(), Some("obsidian-dark-04"));
    // the system's own picture is what the desktop shows while the person has chosen nothing that resolves
    set_global(Some("sunset-gone"));
    let system = root.path().join("pictures").join("fjord.png");
    crate::tenv::set_var("SANKASI_TEST_SYSTEM_WALLPAPER", system.to_str().unwrap());
    assert_eq!(wp::applied_id(&dc::load(), &None).as_deref(), Some("fjord"));
    crate::tenv::remove_var("SANKASI_TEST_SYSTEM_WALLPAPER");
    // a display's own choice
    set_global(Some("aurora"));
    let mut cfg = dc::load();
    cfg.wallpaper_per_output.insert("DP-1".into(), "obsidian-dark-04".into());
    assert_eq!(wp::applied_id(&cfg, &Some("DP-1".into())).as_deref(), Some("obsidian-dark-04"));
    assert_eq!(wp::applied_id(&cfg, &Some("HDMI-1".into())).as_deref(), Some("aurora"));
}

/// The mismatch fixture: desktop.json says Aurora, but the desktop shows Obsidian (an override, as a pinned image would be).
/// The badge is on Obsidian only; with the preference and the applied file agreeing, it moves to Aurora.
#[test]
fn a_mismatch_shows_no_in_use_badge_on_the_wrong_item() {
    let root = fresh();
    set_global(Some("aurora"));
    let obsidian = root.path().join("pictures").join("obsidian-dark-04.png");
    crate::tenv::set_var("SANKASI_WALLPAPER", obsidian.to_str().unwrap());
    let (aurora_mismatch, obsidian_mismatch) = (tile_pixels("aurora.png"), tile_pixels("obsidian-dark-04.png"));
    crate::tenv::remove_var("SANKASI_WALLPAPER");
    let (aurora_agree, obsidian_agree) = (tile_pixels("aurora.png"), tile_pixels("obsidian-dark-04.png"));
    assert_ne!(aurora_mismatch, aurora_agree, "Aurora carries the badge only while it is the applied file");
    assert_ne!(obsidian_mismatch, obsidian_agree, "Obsidian carries the badge while the desktop shows it");
}

/// Select Aurora through the real action, then read back what a fresh compositor resolves from the files Settings wrote:
/// the preview, the badge's picture and the compositor's applied file are one and the same.
#[test]
fn selecting_aurora_is_what_the_compositor_applies_and_the_preview_shows() {
    let root = tempfile::tempdir().unwrap();
    pictures(&root.path().join("pictures"));
    for stage in ["select", "readback"] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bl1692_tests::bl1692_child_session", "--nocapture", "--ignored"])
            .env("SANKASI_BL1692_STAGE", stage)
            .env("SANKASI_BL1692_ROOT", root.path())
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("xdg"))
            .env("XDG_DATA_HOME", root.path().join("data"))
            .env("SANKASI_WALLPAPER_DIR", root.path().join("pictures"))
            .env_remove("SANKASI_WALLPAPER")
            .env_remove(sankasi_env::legacy::WALLPAPER_ENV)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child {stage} failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
#[ignore = "runs inside the child process of the test above"]
fn bl1692_child_session() {
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    let root = PathBuf::from(std::env::var_os("SANKASI_BL1692_ROOT").unwrap());
    configure(&root);
    let stage = std::env::var("SANKASI_BL1692_STAGE").unwrap();
    if stage == "select" {
        set_global(Some("obsidian-dark-04"));
        hits::perform(&Act::Wallpaper("aurora.png".into())).unwrap();
        return;
    }
    // a fresh process: the compositor's own resolution of the output (desktop.json from disk, the directories)
    let (applied, _fit) = sankasi_compositor::shell::wallpaper_choice_for("");
    let applied = PathBuf::from(applied);
    assert_eq!(applied.file_stem().unwrap(), "aurora", "the compositor applies Aurora: {applied:?}");
    assert_eq!(wp::applied_id(&dc::load(), &None).as_deref(), Some("aurora"), "the pane reads the same file");
    // the desktop's pixel (the applied file's) and the pane's preview pixel
    let desktop = image::open(&applied).unwrap().to_rgb8().get_pixel(5, 5).0;
    assert_eq!(desktop, AURORA);
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1000);
    frame.clear(theme.bg);
    hits::clear();
    crate::panels::draw_wallpaper_focus(&mut frame, &theme, &mut font, 272, 60, 596, 0);
    let (w, _) = frame.size_px();
    // lower left of the preview card's picture: clear of the stub bar and the stub window
    let col_w = (596i32 * 25 / 100).clamp(140, 220); // BL9005 (BL5523): the preview card is right of the collection column
    let (px, py) = (272 + col_w + 16 + 4 + 12, 60 + 4 + 20 + 60);
    let preview = sankasi_toolkit::render::u32_to_rgb(frame.pixels()[(py as u32 * w + px as u32) as usize]);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 6);
    assert!(near(preview, desktop), "the preview shows the desktop's picture: {preview:?} vs {desktop:?}");
}
