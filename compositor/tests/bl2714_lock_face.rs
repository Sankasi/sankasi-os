//! BL2714: the lock screen's avatar disc shows the account's picture (the default avatar chosen at creation, `~/.face` or the AccountsService
//! icon) and keeps the initial only when there is none. The picture goes through the sandboxed decode helper as the wallpaper does, so
//! this is a test file of its own (one process, the helper set before anything decodes).
use sankasi_compositor::state::{CompositorState, OutputConfig};
use std::path::PathBuf;
use std::process::Command;

const W: u32 = 1280;
const H: u32 = 720;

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

fn state(user: &str) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2714".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal });
    s.active_user = user.into();
    s
}

#[test]
fn the_lock_screen_avatar_is_the_accounts_picture_and_the_initial_when_there_is_none() {
    std::env::set_var("SANKASI_DECODE_HELPER", helper());
    let dir = std::env::temp_dir().join(format!("bl2714-lock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("SANKASI_ACCOUNTS_ICONS", &dir);
    let (cx, cy) = (W / 2, H / 2);
    // the 96 px disc (BL2716) is centred 56 px under the card content's top: 16 px below the screen's centre; a point of it off the middle
    let disc = (cx, cy + 16);
    let probe = (cx - 22, cy + 16 + 10);
    let without = sankasi_compositor::shell::lock_frame(&state("faceuser"), W, H, 1);
    // the picture, as the AccountsService icon of the account
    std::fs::write(dir.join("faceuser"), sankasi_avatars::png_256("lemon").unwrap()).unwrap();
    let with = sankasi_compositor::shell::lock_frame(&state("faceuser"), W, H, 1);
    let want = sankasi_avatars::render_rgba("lemon", 96).unwrap();
    let i = ((probe.1 - (disc.1 - 48)) * 96 + (probe.0 - (disc.0 - 48))) as usize * 4;
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= 24);
    assert!(near(at(&with, probe.0, probe.1), [want[i], want[i + 1], want[i + 2]]), "the disc shows the lemon avatar: {:?} vs {:?}", at(&with, probe.0, probe.1), [want[i], want[i + 1], want[i + 2]]);
    assert!(!near(at(&without, probe.0, probe.1), [want[i], want[i + 1], want[i + 2]]), "without the picture the disc is the plain one");
    assert_ne!(with, without);
    // the picture is cut to the disc: the box's corner is the card, not the picture's corner
    assert_eq!(at(&with, cx - 47, disc.1 - 47), at(&without, cx - 47, disc.1 - 47), "outside the circle nothing of the picture shows");
    // the ring and the rest of the card are as ever
    assert_eq!(at(&with, cx, cy + 120), at(&without, cx, cy + 120));
    let _ = std::fs::remove_dir_all(&dir);
}
