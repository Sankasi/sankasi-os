//! BL2704: a lock-screen notification card shows its app's own icon (the desktop entry's `Icon=`, an SVG of the icon theme, decoded by the
//! sandboxed helper as BL871 does) and an initial tile when the app has none. A test file of its own: one process, the helper and the icon
//! directories set before anything decodes.
use sankasi_compositor::session::lock_notices::{LockNotice, LockPolicy};
use sankasi_compositor::shell::lock_extras_paint;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use std::path::PathBuf;
use std::process::Command;

const W: u32 = 1920;
const H: u32 = 1080;

fn helper() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("decode");
    let st = Command::new(env!("CARGO"))
        .args(["build", "-j", "8", "--quiet", "--release", "--bin", "sankasi-decode", "--target-dir"])
        .arg(dir.join("target"))
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo");
    assert!(st.success(), "cargo build sankasi-decode");
    dir.join("target").join("release").join("sankasi-decode")
}

fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}
fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= t)
}
fn notice(app: &str) -> LockNotice {
    LockNotice { app: app.into(), summary: format!("{app} summary"), body: "the body".into(), sensitive: false, time: 0 }
}

#[test]
fn a_card_shows_its_apps_own_icon_and_an_initial_tile_when_there_is_none() {
    std::env::set_var("SANKASI_DECODE_HELPER", helper());
    let dir = std::env::temp_dir().join(format!("bl2704-{}", std::process::id()));
    let svg_dir = dir.join("Sankasi/scalable/apps");
    std::fs::create_dir_all(&svg_dir).unwrap();
    std::fs::write(svg_dir.join("bl2704-chat.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><rect width="24" height="24" fill="#E02020"/></svg>"##).unwrap();
    std::env::set_var("SANKASI_ICON_BASE_DIRS", &dir);
    lock_extras_paint::set_apps_for_tests(Some(vec![
        ("com.example.chat".to_string(), "Chat".to_string(), "bl2704-chat".to_string(), "chat".to_string()),
        ("plain".to_string(), "Plain".to_string(), "bl2704-missing".to_string(), "plain".to_string()),
    ]));
    let mut s = CompositorState::new(OutputConfig { name: "BL2704".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal });
    s.active_user = "ann".into();
    s.lock_policy = LockPolicy::Show;
    s.lock_notices = vec![notice("Chat"), notice("Plain"), notice("Stranger")];
    let f = sankasi_compositor::shell::lock_frame(&s, W, H, 1);
    let cards = lock_extras_paint::layout(&s, W, H, 1.0).cards;
    let centre = |c: (f32, f32, f32, f32)| (c.0 as u32 + 24, (c.1 + 24.0) as u32);
    let red = [0xE0, 0x20, 0x20];
    let (x, y) = centre(cards[0]);
    assert!(near(at(&f, x, y), red, 20), "Chat's own icon is drawn: {:?}", at(&f, x, y));
    for i in [1usize, 2] {
        let (x, y) = centre(cards[i]);
        assert!(!near(at(&f, x, y), red, 60), "card {i} falls back to the initial tile: {:?}", at(&f, x, y));
    }
    // a redacted card keeps the app's icon and name
    s.lock_policy = LockPolicy::HideContent;
    let f2 = sankasi_compositor::shell::lock_frame(&s, W, H, 1);
    let (x, y) = centre(lock_extras_paint::layout(&s, W, H, 1.0).cards[0]);
    assert!(near(at(&f2, x, y), red, 20), "a redacted card shows the app icon too");
    lock_extras_paint::set_apps_for_tests(None);
    let _ = std::fs::remove_dir_all(&dir);
}
