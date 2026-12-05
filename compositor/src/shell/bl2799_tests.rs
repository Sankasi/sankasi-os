//! BL2799: the folder wallpaper slideshow in the compositor: the pictures of a folder (recursively), alphabetical or shuffled, one per period.
use super::*;
use std::path::PathBuf;

fn folder(tag: &str, names: &[&str]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sk-bl2799-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for n in names {
        let p = d.join(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }
    d
}

#[test]
fn the_compositor_picks_the_folders_picture_for_the_period_and_turns_over_after_the_interval() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = folder("choice", &["a.png", "b.png", "c.png"]);
    let mut cfg = crate::config::platform_files::DesktopConfig::default();
    cfg.wallpaper_slideshow_minutes = 1;
    cfg.wallpaper_slideshow_folder = d.to_string_lossy().into_owned();
    cfg.wallpaper_slideshow_order = "alphabetical".into();
    invalidate_wallpaper_choice();
    set_clock_epoch_for_tests(Some(600)); // period 10 of 1 minute: 10 % 3 = 1
    let first = folder_choice(&cfg, "o").unwrap();
    assert!(first.ends_with("b.png"), "{first}");
    assert!(!slideshow_due(), "inside the period");
    set_clock_epoch_for_tests(Some(600 + 59));
    assert!(!slideshow_due(), "59 s on");
    set_clock_epoch_for_tests(Some(600 + 60));
    assert!(slideshow_due(), "60 s on: the period turned and the main loop reloads the wallpaper");
    invalidate_wallpaper_choice();
    let second = folder_choice(&cfg, "o").unwrap();
    assert!(second.ends_with("c.png"), "the next picture after 60 s: {second}");
    // off, no folder, or a picture of the output's own: no folder pick
    let mut off = cfg.clone();
    off.wallpaper_slideshow_minutes = 0;
    assert!(folder_choice(&off, "o").is_none());
    let mut own = cfg.clone();
    own.wallpaper_per_output.insert("o".into(), "sk-x".into());
    assert!(folder_choice(&own, "o").is_none());
    cfg.wallpaper_slideshow_folder.clear();
    assert!(folder_choice(&cfg, "o").is_none());
    // leave the shared clock and period as they were found
    set_clock_epoch_for_tests(None);
    invalidate_wallpaper_choice();
    if let Ok(mut g) = WP_SLIDE.lock() {
        *g = None;
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_shuffled_folder_goes_through_every_picture_once_a_cycle() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = folder("shuffle", &["a.png", "b.png", "c.png", "d.png", "e.png", "sub/f.jpg"]);
    let mut cfg = crate::config::platform_files::DesktopConfig::default();
    cfg.wallpaper_slideshow_minutes = 1;
    cfg.wallpaper_slideshow_folder = d.to_string_lossy().into_owned();
    cfg.wallpaper_slideshow_order = "shuffled".into();
    let mut seen = Vec::new();
    for period in 0..6u64 {
        invalidate_wallpaper_choice();
        set_clock_epoch_for_tests(Some(period * 60));
        seen.push(folder_choice(&cfg, "o").unwrap());
    }
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 6, "six pictures (the subfolder's too), each once: {seen:?}");
    set_clock_epoch_for_tests(None);
    invalidate_wallpaper_choice();
    if let Ok(mut g) = WP_SLIDE.lock() {
        *g = None;
    }
    let _ = std::fs::remove_dir_all(&d);
}
