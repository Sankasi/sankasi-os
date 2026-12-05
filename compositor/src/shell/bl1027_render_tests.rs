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

#[test]
fn bl1027_actual_lock_card_blurs_wallpaper_and_preserves_logical_frost_at_hidpi() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("contrast", false);
    let mut profiles = Vec::new();
    for k in [1, 2] {
        let (w, h) = (960 * k, 800 * k);
        let s = state(k);
        let p = lock_frame(&s, w, h, k);
        let source = cached_wallpaper_pub(w, h).expect("real contrasting wallpaper decoded");
        let row = (400 + 230) * k;
        let profile: Vec<_> = (400..560)
            .map(|x| rgb(&p, w, x * k + k / 2, row)[0])
            .collect();
        let adjacent = profile
            .windows(2)
            .map(|v| v[0].abs_diff(v[1]))
            .max()
            .unwrap();
        assert!(
            adjacent <= 2,
            "fine wallpaper stripes are actually blurred in the glass card: {adjacent}"
        );
        assert!(
            profile.last().unwrap().abs_diff(profile[0]) > 15,
            "broad wallpaper contrast transmits through the panel"
        );
        assert!(
            (400..560).any(|x| rgb(&source, w, x * k, row)[0]
                .abs_diff(rgb(&source, w, (x + 2) * k, row)[0])
                > 40),
            "fixture has genuine high-frequency contrast"
        );
        save(&format!("lock-{k}x"), &p, w, h);
        profiles.push(profile);
    }
    let errors: Vec<_> = profiles[0]
        .iter()
        .zip(&profiles[1])
        .map(|(a, b)| a.abs_diff(*b))
        .collect();
    let mean = errors.iter().map(|&e| e as f64).sum::<f64>() / errors.len() as f64;
    assert!(
        mean <= 1.2 && *errors.iter().max().unwrap() <= 3,
        "same logical blur at 1x/2x; mean={mean}, max={:?}",
        errors.iter().max()
    );
    std::fs::write(std::env::temp_dir().join("bl1027-lock-glass/blur.json"),serde_json::to_vec_pretty(&serde_json::json!({"normalised_profile_1x":profiles[0],"normalised_profile_2x":profiles[1],"mean_absolute_difference":mean})).unwrap()).unwrap();
    // A scale change at the same physical geometry also changes the blur cache key.
    let a = lock_backdrop(960, 800, 1).unwrap();
    let cached = lock_backdrop(960, 800, 1).unwrap();
    assert!(
        Arc::ptr_eq(&a, &cached),
        "unchanged wallpaper and radius reuse the prepared frost"
    );
    let b = lock_backdrop(960, 800, 2).unwrap();
    assert!(
        !Arc::ptr_eq(&a, &b) && a.as_ref() != b.as_ref(),
        "scale participates in cache identity"
    );
    let before = lock_frame(&state(1), 960, 800, 1);
    env.wallpaper("inverse", true);
    let after = lock_frame(&state(1), 960, 800, 1);
    assert!(
        rgb(&before, 960, 410, 630) != rgb(&after, 960, 410, 630),
        "a changed wallpaper reaches the actual glass panel"
    );
}

#[test]
fn bl1027_actual_avatar_diameter_and_sharp_body_glyphs_measure_96_and_13_over_18() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("type", false);
    let mut measures = Vec::new();
    for k in [1, 2] {
        let (w, h) = (960 * k, 800 * k);
        let mut s = state(k);
        let actual = lock_frame(&s, w, h, k);
        let (cx, cy) = (w / 2, h / 2);
        let top = cy as f32 - 40.0 * k as f32;
        // BL2716: the avatar is 96 px, centred 56 px under the card's content top (16 px below the screen's centre)
        let ay = cy + 16 * k;
        let ring: Vec<_> = (cx - 56 * k..cx + 56 * k)
            .filter(|&x| {
                let p = rgb(&actual, w, x, ay);
                p[2] > 100 && p[2] as u16 > p[0] as u16 + 50
            })
            .collect();
        let diameter = ring.last().unwrap() - ring.first().unwrap() + 1;
        assert!(
            (diameter as i32 - 96 * k as i32).abs() <= 1,
            "actual avatar rim spans {diameter} physical px at {k}x"
        );
        for (label, offset, weight, surface, ink) in [
            // BL4387: the placeholder is centred in the 48 px field (2 px lower than in the 44 px one)
            ("Password", 163.0, 500.0, [34, 45, 56, 255], [160, 170, 180]),
            ("Unlock", 221.0, 700.0, [99, 179, 237, 255], [16, 24, 32]),
        ] {
            let mut reference = surface.repeat((w * h) as usize);
            // BL4387: the 296 px field and button
            let fw = 296.0 * k as f32;
            let y = top + offset * k as f32;
            ssd_paint::draw_line(
                &mut reference,
                w,
                h,
                label,
                13.0 * k as f32,
                weight,
                cx as f32 - fw / 2.0,
                fw,
                y,
                18.0 * k as f32,
                ink,
            );
            if label == "Password" {
                // BL4387: the caret at the placeholder's start is part of the expected field
                let kf = k as f32;
                let field = (cx as f32 - 148.0 * kf, top + 148.0 * kf, 296.0 * kf, 48.0 * kf);
                let pw = lock_text_w("Password", 13.0 * kf, 500.0);
                let caret = lock_caret_rect(field, (field.0 + (field.2 - pw) / 2.0 - 3.0 * kf).round(), kf);
                osd::fill_rr(&mut reference, w, h, caret, kf, [232, 236, 240], 1.0);
            }
            let mut rows = Vec::new();
            let mut glyphs = 0;
            for yy in y as u32..(y + 18.0 * k as f32) as u32 {
                for x in cx - 100 * k..cx + 100 * k {
                    let i = ((yy * w + x) * 4) as usize;
                    assert_eq!(
                        &actual[i..i + 4],
                        &reference[i..i + 4],
                        "sharp {label} at {k}x {x},{yy}"
                    );
                    if reference[i..i + 4] != surface {
                        glyphs += 1;
                        rows.push(yy);
                    }
                }
            }
            assert!(glyphs > 30, "actual reference glyphs are present");
            measures.push(serde_json::json!({"scale":k,"label":label,"glyph_ink_height_physical":rows.iter().max().unwrap()-rows.iter().min().unwrap()+1,"avatar_diameter_physical":diameter}));
        }
        let y = top + 272.0 * k as f32;
        let mut reference = actual.clone();
        ssd_paint::draw_line(
            &mut reference,
            w,
            h,
            "Wrong password",
            13.0 * k as f32,
            500.0,
            cx as f32 - 160.0 * k as f32,
            320.0 * k as f32,
            y,
            18.0 * k as f32,
            [255, 116, 121],
        );
        s.lock_prompt.set_message("Wrong password");
        let error = lock_frame(&s, w, h, k);
        let mut changed = 0;
        for yy in y as u32..(y + 18.0 * k as f32) as u32 {
            for x in cx - 120 * k..cx + 120 * k {
                let i = ((yy * w + x) * 4) as usize;
                assert_eq!(
                    &error[i..i + 4],
                    &reference[i..i + 4],
                    "error uses sharp 13/18 type over glass at {k}x"
                );
                changed += usize::from(reference[i..i + 4] != actual[i..i + 4]);
            }
        }
        assert!(changed > 30);
        save(&format!("error-{k}x"), &error, w, h);
    }
    std::fs::write(
        std::env::temp_dir().join("bl1027-lock-glass/type-avatar.json"),
        serde_json::to_vec_pretty(&measures).unwrap(),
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
    let row = (400 + 230) * scale;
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

    // Exact geometry from shell/mod.rs lock_frame at scale=1, w=960, h=800:
    // cx=480, cy=400, card_w=320, card_top=360, card_left=320.
    // field_x0 = card_left + 24 = 344, field_y0 = card_top + 116 + 32 (BL2716's 96 px avatar) = 508,
    // field_w = card_w - 48 = 272, field_h = 44.
    // Badge: the 24 px pill, centred on the field (cy 530), its right end 10 px inside the field's.
    let badge_cx = 582u32;
    let badge_cy = 530u32;

    // Also sample a point clearly outside the badge but still in the
    // password field to confirm the field itself doesn't change.
    // field interior: x ∈ [344..616], y ∈ [508..552]. Pick left-centre.
    let field_cx = 400u32;
    let field_cy = 530u32;

    let pixel = |frame: &[u8], x: u32, y: u32| -> [u8; 4] {
        let idx = ((y * w + x) * 4) as usize;
        [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]]
    };

    let off_badge = pixel(&frame_off, badge_cx, badge_cy);
    let on_badge = pixel(&frame_on, badge_cx, badge_cy);
    let off_field = pixel(&frame_off, field_cx, field_cy);
    let on_field = pixel(&frame_on, field_cx, field_cy);

    // The badge region must differ between caps-off and caps-on frames,
    // proving the indicator is rendered when active.
    assert_ne!(
        off_badge, on_badge,
        "BL1194: caps lock badge pixels must differ when active \
         (off={off_badge:?}, on={on_badge:?})"
    );

    // The field body (outside the badge) must remain identical,
    // confirming only the badge changed, not the entire field.
    assert_eq!(
        off_field, on_field,
        "BL1194: password field body must be unchanged by caps lock state \
         (off={off_field:?}, on={on_field:?})"
    );

    // Verify the badge has visible ink (not just a transparent overlay).
    // The badge uses white text on a semi-transparent white pill, so
    // alpha should be > 0 in the caps-on frame at the badge centre.
    assert!(
        on_badge[3] > 0,
        "BL1194: caps badge must have visible alpha when active (alpha={})",
        on_badge[3]
    );
}


/// BL1859 (shell-micro-visuals 4.1): while Caps Lock is on the lock screen's password field carries a pill of the elevated
/// surface, 24 px high, with the lock icon and "Caps Lock" in words (not colour alone), at both scales; it is gone when it is off.
#[test]
fn bl1859_the_caps_lock_mark_is_a_24px_pill_with_icon_and_words_at_both_scales() {
    let _guard = crate::home_guard();
    let env = Environment::new();
    env.wallpaper("contrast-bl1859", false);
    for scale in [1u32, 2] {
        let (w, h) = (960 * scale, 800 * scale);
        let mut off = state(scale);
        off.lock_prompt.caps_lock = false;
        let mut on = state(scale);
        on.lock_prompt.caps_lock = true;
        let (f_off, f_on) = (lock_frame(&off, w, h, scale), lock_frame(&on, w, h, scale));
        // where the frames differ is the mark
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if f_off[i..i + 3] != f_on[i..i + 3] {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        assert!(x1 > x0, "@{scale}x: caps on draws the mark");
        let (bw, bh) = (x1 - x0, y1 - y0);
        assert!((bh as i32 - 24 * scale as i32).abs() <= 1, "@{scale}x: the pill is 24 px high, got {bh}");
        // the pill's right end is 10 px inside the field's right end (BL4387: the 296 px field, right = centre + 148), its centre line is
        // the field's (BL4387: 48 px high, centre 132 px below the centre line)
        let field_right = w / 2 + 148 * scale;
        assert!(((x1 + 10 * scale) as i32 - field_right as i32).abs() <= 2, "@{scale}x: right end {x1}");
        let cy = h / 2 + 132 * scale;
        assert!(((y0 + y1) as i32 / 2 - cy as i32).abs() <= 1, "@{scale}x: centred on the field");
        // opaque elevated surface, and the lock icon and the words in text_secondary on it
        let surface = hex3(&on.active_theme.colours.surface_alt);
        let px = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [f_on[i], f_on[i + 1], f_on[i + 2]] };
        assert_eq!(px(x1 - 14 * scale, (y0 + y1) / 2), surface, "@{scale}x: the pill is opaque surface.elevated");
        let secondary = [160u8, 170, 180];
        let ink = |from: u32, to: u32| (from..to).flat_map(|x| (y0..y1).map(move |y| (x, y))).filter(|(x, y)| (0..3).all(|c| (px(*x, *y)[c] as i32 - secondary[c] as i32).abs() <= 24)).count();
        let icon_ink = ink(x0 + 6 * scale, x0 + 24 * scale);
        let word_ink = ink(x0 + 28 * scale, x1 - 6 * scale);
        assert!(icon_ink > (10 * scale * scale) as usize, "@{scale}x: the lock icon is drawn ({icon_ink} px)");
        assert!(word_ink > (20 * scale * scale) as usize, "@{scale}x: the words Caps Lock are drawn ({word_ink} px)");
    }
}
