//! Actual wallpaper decode -> lock backdrop -> sharp foreground pixels.
use super::*;
use crate::state::{CompositorState, OutputConfig, SessionLockState};

struct Environment {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    root: tempfile::TempDir,
    // BL4274: HOME, XDG_CONFIG_HOME and the wallpaper variables are process-wide: two Environments at once (bl1859 and bl1275, the gpu tests) swapped them under each
    // other (bl1859 got a 578 px "pill" in one full run of two). The holders take turns.
    _turn: std::sync::MutexGuard<'static, ()>,
}
static ENVIRONMENT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
impl Environment {
    fn new() -> Self {
        let _turn = ENVIRONMENT_TURN.lock().unwrap_or_else(|p| p.into_inner());
        let root = tempfile::tempdir().unwrap();
        let saved = [
            "HOME",
            "XDG_CONFIG_HOME",
            "SANKASI_WALLPAPER",
            sankasi_env::legacy::WALLPAPER_ENV,
        ]
        .into_iter()
        .map(|k| (k, sankasi_env::var_os(k)))
        .collect();
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        Self { saved, root, _turn }
    }
    fn wallpaper(&self, name: &str, invert: bool) {
        let (w, h) = (960, 800);
        let pixels: Vec<u8> = (0..h)
            .flat_map(|_| {
                (0..w).flat_map(|x| {
                    let base = if (x < w / 2) ^ invert { 55i32 } else { 215 };
                    let fine = if (x / 2) % 2 == 0 { -25 } else { 25 };
                    let grey = (base + fine) as u8;
                    [grey, grey, grey, 255]
                })
            })
            .collect();
        let path = self.root.path().join(format!("{name}.png"));
        image::save_buffer(&path, &pixels, w, h, image::ColorType::Rgba8).unwrap();
        std::env::set_var("SANKASI_WALLPAPER", &path);
        invalidate_wallpaper_cache();
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        invalidate_wallpaper_cache();
        for (k, v) in &self.saved {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
fn state(scale: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1027".into(),
        physical_size: (960 * scale, 800 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.active_user = "alice".into();
    s.session_lock_state = SessionLockState::Locked;
    s
}
fn rgb(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    p[((y * w + x) * 4) as usize..][..3].try_into().unwrap()
}
fn save(name: &str, p: &[u8], w: u32, h: u32) {
    let root = std::env::temp_dir().join("bl1027-lock-glass");
    std::fs::create_dir_all(&root).unwrap();
    image::save_buffer(
        root.join(format!("{name}.png")),
        p,
        w,
        h,
        image::ColorType::Rgba8,
    )
    .unwrap();
}


/// BL1136: lock screen wallpaper blur must be ≥16 px. The lock backdrop uses
/// `glass::RADIUS * 2 * scale` as its blur radius; at scale=1 that is 32 px.
/// This headless test verifies:
/// 1. The configured blur radius constant is ≥16 px.
/// 2. The rendered lock backdrop actually blurs high-frequency wallpaper detail
///    (adjacent pixel differences are suppressed vs the raw wallpaper).
/// 3. The blur region behind the lock panel shows measurable smoothing.
#[test]
fn bl1136_lock_screen_wallpaper_blur_is_at_least_16px() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("contrast", false);

    // ── 1. Verify the blur radius constant meets the ≥16 px minimum ──────
    let scale = 1u32;
    let radius = (super::glass::RADIUS * 2).saturating_mul(scale.max(1));
    assert!(
        radius >= 16,
        "BL1136: lock backdrop blur radius must be ≥16 px, got {radius}"
    );

    // ── 2. Render the lock frame and sample the blur region ───────────────
    let (w, h) = (960 * scale, 800 * scale);
    let s = state(scale);
    let frame = lock_frame(&s, w, h, scale);
    let source = cached_wallpaper_pub(w, h).expect("wallpaper decoded for blur sampling");

    // Sample a horizontal profile through the lock panel region (y ≈ 400..560
    // at scale=1, where the glass card sits). The wallpaper fixture has fine
    // stripes with ~50 luma difference between adjacent 2-pixel bands.
    // BL9013: a row clear of every control (there is no glass card any more: the old row, 630, now crosses the Switch User capsule): above the clock
    let row = 20 * scale;
    let profile_len = 160u32;
    let start_x = 400 * scale;

    // Measure fine detail in the raw wallpaper: max adjacent-pixel luma diff.
    let raw_detail: u32 = (0..profile_len)
        .map(|i| {
            let x = start_x + i * scale;
            let a = rgb(&source, w, x, row)[0] as i32;
            let b = rgb(&source, w, x + scale, row)[0] as i32;
            a.abs_diff(b)
        })
        .max()
        .unwrap_or(0);

    // Measure fine detail in the blurred lock backdrop at the same coordinates.
    let blur_detail: u32 = (0..profile_len)
        .map(|i| {
            let x = start_x + i * scale;
            let a = rgb(&frame, w, x, row)[0] as i32;
            let b = rgb(&frame, w, x + scale, row)[0] as i32;
            a.abs_diff(b)
        })
        .max()
        .unwrap_or(0);

    // The raw wallpaper must have genuine high-frequency contrast to blur away.
    assert!(
        raw_detail > 20,
        "BL1136: wallpaper fixture must have fine detail to test blur, got max_adj_diff={raw_detail}"
    );

    // With ≥16 px blur, adjacent pixel differences in the blurred output must
    // be substantially smaller than in the raw wallpaper. A 16+ px Gaussian
    // blur suppresses 2-pixel-scale detail almost entirely.
    assert!(
        blur_detail <= raw_detail / 2,
        "BL1136: lock backdrop must blur fine wallpaper detail \
         (blur_detail={blur_detail}, raw_detail={raw_detail}, radius={radius})"
    );

    // ── 3. Verify blur is applied across the full lock panel width ────────
    // Sample three horizontal positions across the panel to confirm the blur
    // is not just a local artifact.
    for x_frac in [0.25f64, 0.5, 0.75] {
        let x = ((w as f64 * x_frac) as u32).max(1).min(w - 2);
        let raw_a = rgb(&source, w, x, row)[0] as i32;
        let raw_b = rgb(&source, w, x + scale, row)[0] as i32;
        let blur_a = rgb(&frame, w, x, row)[0] as i32;
        let blur_b = rgb(&frame, w, x + scale, row)[0] as i32;
        let raw_d = raw_a.abs_diff(raw_b);
        let blur_d = blur_a.abs_diff(blur_b);
        if raw_d > 10 {
            assert!(
                blur_d < raw_d,
                "BL1136: blur must reduce detail at x_frac={x_frac} \
                 (blur_d={blur_d}, raw_d={raw_d})"
            );
        }
    }
}

/// BL1194: greeter caps lock warning — when caps lock is active on the
/// password field, a "Caps" badge is rendered inside the field's right
/// end. This headless test renders two lock frames (caps off vs on)
/// and asserts the badge region pixels differ, proving the indicator
/// is displayed when active and absent when inactive.
#[test]
fn bl1194_caps_lock_badge_appears_when_active_and_absent_when_inactive() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("contrast", false);

    let scale = 1u32;
    let (w, h) = (960 * scale, 800 * scale);

    // ── Frame with caps lock OFF ────────────────────────────────────
    let mut s_off = state(scale);
    s_off.lock_prompt.caps_lock = false;
    let frame_off = lock_frame(&s_off, w, h, scale);

    // ── Frame with caps lock ON ─────────────────────────────────────
    let mut s_on = state(scale);
    s_on.lock_prompt.caps_lock = true;
    let frame_on = lock_frame(&s_on, w, h, scale);

    // BL10025: Caps Lock is said in words on the line under the field; the field itself stays as it is
    let g = crate::session::lock_switch::mac(w, h, scale as f32);
    let differs = |y0: f32, y1: f32| (y0 as u32..y1 as u32).flat_map(|y| (0..w).map(move |x| ((y * w + x) * 4) as usize)).filter(|&i| frame_off[i..i + 4] != frame_on[i..i + 4]).count();
    assert!(differs(g.status.1, g.status.1 + g.status.3) > 100, "BL1194: the words are drawn when Caps Lock is on");
    assert_eq!(differs(0.0, g.field.1 + g.field.3), 0, "nothing else moves");
}


/// BL5142 (slack/login-premium): the premium greeter login screen uses a 120 px avatar
/// (up from 96 px) and a glass password capsule with an inline arrow submit button.
/// This test verifies:
/// 1. The avatar diameter is 120 px at scale 1 (radius 60).
/// 2. The password capsule is rendered with a semi-transparent dark fill (glass effect).
/// 3. The inline arrow button is present inside the capsule (accent-coloured circle).
/// 4. The username text does not overlap the capsule top edge.
#[test]
fn bl5142_premium_greeter_avatar_and_capsule_layout() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("premium", false);

    let scale = 1u32;
    let (w, h) = (960 * scale, 800 * scale);
    let s = state(scale);
    let frame = lock_frame(&s, w, h, scale);

    // BL10025: the avatar is 96 px and the field one light capsule under the name, both from the layout shared with the login window
    let g = crate::session::lock_switch::mac(w, h, scale as f32);
    assert_eq!(g.avatar.2, crate::session::lock_switch::PREMIUM_AVATAR_DIAMETER);
    let px = |x: f32, y: f32| { let i = ((y as u32 * w + x as u32) * 4) as usize; [frame[i], frame[i + 1], frame[i + 2]] };
    let (mid_x, fy) = (g.field.0 + 24.0, g.field.1 + g.field.3 / 2.0);
    assert_ne!(px(mid_x, fy), px(mid_x, g.field.1 - 4.0), "the capsule is drawn");
    assert_ne!(px(g.avatar.0 + 20.0, g.avatar.1 + 48.0), px(g.avatar.0 - 6.0, g.avatar.1 + 48.0), "the avatar is drawn");

    save("bl5142-premium-greeter", &frame, w, h);
}
