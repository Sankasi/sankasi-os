//! BL871: the lock screen draws the company mark, the Sankasi logo (icon theme `sankasi-logo`, #2455F5), above the clock. The
//! symbol is an SVG, so it goes through the sandboxed decode helper (CG6); this test builds the helper as decode_cg6 does, and sets
//! the helper and the icon theme before anything decodes, which is why it is a test file of its own (one process).
use sankasi_compositor::state::{CompositorState, OutputConfig};
use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn helper() -> PathBuf {
    let dir = manifest_dir().join("decode");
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

#[test]
fn the_lock_screen_draws_the_sankasi_symbol_above_the_clock() {
    std::env::set_var("SANKASI_DECODE_HELPER", helper());
    std::env::set_var("SANKASI_ICON_BASE_DIRS", manifest_dir().join("../design/icon-theme"));
    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (800, 600),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    });
    state.active_user = "robin".into();
    let (w, h) = (800u32, 600u32);
    let f = sankasi_compositor::shell::lock_frame(&state, w, h, 1);
    // a 40 px box centred, its top 58 px above the clock's top (cy - 160)
    let (x0, y0) = (400 - 20, 300 - 160 - 58);
    let blue = |x: i32, y: i32| {
        let i = (((y as u32) * w + x as u32) * 4) as usize;
        (f[i] as i32 - 0x24).abs() < 50 && (f[i + 1] as i32 - 0x55).abs() < 50 && (f[i + 2] as i32 - 0xF5).abs() < 50
    };
    let n = (0..40i32).flat_map(|dy| (0..40i32).map(move |dx| (dx, dy))).filter(|(dx, dy)| blue(x0 + dx, y0 + dy)).count();
    assert!(n > 150, "the symbol is drawn above the clock: {n} blue px");
}
