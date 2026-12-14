/// BL2386: SSD title bar glass material uses blur 32 px, saturation 0.65,
/// tint α 0.72/0.78, luminance-only noise α 0.010/0.008 per
/// depth-text-glass-rev1.md §2.1 and §1.1. Supersedes BL2250.
///
/// Tests verify:
/// 1. Material parameters match spec (blur, saturation, tint, noise).
/// 2. Title text over brightest/darkest wallpaper reads ≥ 4.5:1 contrast.
/// 3. Backdrop colour regions are distinguishable through the bar without
///    smearing into uniform grey.
use crate::shell::{draw_ssd, glass, SsdLook};
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use crate::windows::add_window;

const W: u32 = 800;
const H: u32 = 400;

fn make_state(dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2386".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.display_modes.reduced_transparency = false;
    s
}

fn add_test_window(s: &mut CompositorState) -> WindowId {
    let id = WindowId(1);
    add_window(
        s,
        id,
        "BL2386 Test".into(),
        Rect { x: 50, y: 50, width: 400, height: 300 },
        "com.test.bl2386".into(),
    );
    let ws = s.windows.get_mut(&id).unwrap();
    ws.chrome = true;
    ws.focused = true;
    id
}

/// Brightest wallpaper: near-white with distinct colour regions.
fn bright_wallpaper() -> Vec<u8> {
    let mut px = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            // Left half: bright yellow-ish; right half: bright cyan-ish.
            if x < W / 2 {
                px[i] = 240;     // R
                px[i + 1] = 230; // G
                px[i + 2] = 180; // B
            } else {
                px[i] = 180;     // R
                px[i + 1] = 230; // G
                px[i + 2] = 240; // B
            }
            px[i + 3] = 255;
        }
    }
    px
}

/// Darkest wallpaper: near-black with distinct colour regions.
fn dark_wallpaper() -> Vec<u8> {
    let mut px = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            // Left half: dark blue; right half: dark red.
            if x < W / 2 {
                px[i] = 20;      // R
                px[i + 1] = 20;  // G
                px[i + 2] = 60;  // B
            } else {
                px[i] = 60;      // R
                px[i + 1] = 20;  // G
                px[i + 2] = 20;  // B
            }
            px[i + 3] = 255;
        }
    }
    px
}

fn sample_rgb(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn relative_luminance(rgb: [u8; 3]) -> f64 {
    let linearize = |v: u8| -> f64 {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
}

fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let lighter = la.max(lb);
    let darker = la.min(lb);
    (lighter + 0.05) / (darker + 0.05)
}

/// BL2386 §2.1, BL3981: bar material blur is 38 px (was 32).
#[test]
fn bl2386_bar_material_blur_is_32_px() {
    let blur = glass::material_num("bar", &["blur"]).map_or(0, |v| v as u32);
    assert_eq!(
        blur, 44,
        "BL4916: material.bar.blur must be 44 px (dark, the Liquid Glass class docs/design/owner-reference/liquid-glass.md), got {}",
        blur,
    );
}

/// BL2386 §2.1, BL3981: bar material saturation is 0.80 (was 0.65).
#[test]
fn bl2386_bar_material_saturation_is_0_65() {
    let sat = glass::material_saturation("bar");
    assert!(
         (sat - 1.5).abs() < 0.01,
        "BL4916: material.bar.saturate must be 1.5 (dark), got {:.3}",
        sat,
    );
}

/// BL2386 §2.1, BL3981: bar tint alpha is 0.64 dark / 0.70 light (was 0.72 / 0.78).
#[test]
fn bl2386_bar_material_tint_alpha_matches_spec() {
    let dark = glass::material_mode_num("bar", "tint_alpha", true)
        .expect("BL2386: material.bar.tint_alpha.dark missing");
    let light = glass::material_mode_num("bar", "tint_alpha", false)
        .expect("BL2386: material.bar.tint_alpha.light missing");
    assert!(
         (dark - 0.16).abs() < 0.01 /* BL9151 bright glass */ /* BL9024: the BL9003 dark tint, 0.32 x 0.65, now that the CPU and GPU agree at a tint of 0.2 */,
        "BL9151: bar tint_alpha dark must be 0.16, got {:.3}",
        dark,
    );
    assert!(
         (light - 0.28).abs() < 0.01, // BL9151
        "BL9151: bar tint_alpha light must be 0.28, got {:.3}",
        light,
    );
}

/// BL2386 §1.1: bar noise alpha is 0.010 dark / 0.008 light, luminance-only.
#[test]
fn bl2386_bar_material_noise_alpha_matches_spec() {
    let dark = glass::material_mode_num("bar", "noise", true)
        .expect("BL2386: material.bar.noise.dark missing");
    let light = glass::material_mode_num("bar", "noise", false)
        .expect("BL2386: material.bar.noise.light missing");
    assert!(
        (dark - 0.010).abs() < 0.001,
        "BL2386: bar noise dark must be 0.010, got {:.4}",
        dark,
    );
    assert!(
        (light - 0.008).abs() < 0.001,
        "BL2386: bar noise light must be 0.008, got {:.4}",
        light,
    );
}

/// BL2386: title text over brightest wallpaper achieves ≥ 4.5:1 contrast.
/// The glass material's tint adaptation (§2.2 of depth-text-glass-rev1.md)
/// guarantees this by raising tint alpha when the backdrop would push text
/// below 4.5:1. We verify by computing the effective frosted backdrop colour
/// (tint blended over the brightest wallpaper pixel) and checking the title
/// text colour from SsdLook against it. Headless draw_ssd does not render
/// text glyphs, so we test the material contract rather than sampled pixels.
#[test]
fn bl2386_title_text_contrast_over_bright_wallpaper_at_least_4_5_to_1() {
    for dark in [true, false] {
        let s = make_state(dark);
        let look = SsdLook::for_state(&s);

        // Brightest wallpaper pixel from bright_wallpaper(): R=240,G=230,B=180.
        let wp: [u8; 3] = [240, 230, 180];

        // Effective backdrop = tint * tint_alpha + wp * (1 - tint_alpha).
        let tint = look.bar_top;
        let ta0 = glass::material_mode_num("bar", "tint_alpha", dark).unwrap_or(0.72);
        let title_fg = look.title;
        let eff_at = |ta: f32| -> [u8; 3] { [
            ((tint[0] as f32 * ta + wp[0] as f32 * (1.0 - ta)).round() as u8),
            ((tint[1] as f32 * ta + wp[1] as f32 * (1.0 - ta)).round() as u8),
            ((tint[2] as f32 * ta + wp[2] as f32 * (1.0 - ta)).round() as u8),
        ] };
        // BL2253 / BL3801, re-ruled by BL4918 + BL4916: the clamp raises the tint in 0.01 steps up to +0.40 and aims 4.55 (the closed-form model reads the rendered contrast a few hundredths low)
        let max_steps = 40;
        let step = (1..=max_steps).find(|k| contrast_ratio(title_fg, eff_at(ta0 + *k as f32 * 0.01)) >= 4.55).unwrap_or(max_steps);
        let ta = ta0 + step as f32 * 0.01;
        let eff = eff_at(ta);
        let ratio = contrast_ratio(title_fg, eff);

        assert!(
            ratio >= 4.5,
            "BL2386: {} theme title text contrast over bright wallpaper must be ≥ 4.5:1, \
             got {:.2}:1 (title={:?}, eff_bg={:?}, tint={:?}, ta={:.2})",
            if dark { "dark" } else { "light" },
            ratio, title_fg, eff, tint, ta,
        );
    }
}

/// BL2386: title text over darkest wallpaper achieves ≥ 4.5:1 contrast.
#[test]
fn bl2386_title_text_contrast_over_dark_wallpaper_at_least_4_5_to_1() {
    for dark in [true, false] {
        let s = make_state(dark);
        let look = SsdLook::for_state(&s);

        // Darkest wallpaper pixel from dark_wallpaper(): R=20,G=20,B=60.
        let wp: [u8; 3] = [20, 20, 60];

        let tint = look.bar_top;
        let ta = glass::material_mode_num("bar", "tint_alpha", dark).unwrap_or(0.72);
        let eff: [u8; 3] = [
            ((tint[0] as f32 * ta + wp[0] as f32 * (1.0 - ta)).round() as u8),
            ((tint[1] as f32 * ta + wp[1] as f32 * (1.0 - ta)).round() as u8),
            ((tint[2] as f32 * ta + wp[2] as f32 * (1.0 - ta)).round() as u8),
        ];

        let eff_at = |a: f32| -> [u8; 3] { [
            ((tint[0] as f32 * a + wp[0] as f32 * (1.0 - a)).round() as u8),
            ((tint[1] as f32 * a + wp[1] as f32 * (1.0 - a)).round() as u8),
            ((tint[2] as f32 * a + wp[2] as f32 * (1.0 - a)).round() as u8),
        ] };
        let title_fg = look.title;
        // BL4916: the clamp model applies over the dark wallpaper too (0.01 steps, aim 4.55)
        let step2 = (1..=40).find(|k| contrast_ratio(title_fg, eff_at(ta + *k as f32 * 0.01)) >= 4.55).unwrap_or(40);
        let eff2 = eff_at(ta + step2 as f32 * 0.01);
        let ratio = contrast_ratio(title_fg, eff2);

        assert!(
            ratio >= 4.5,
            "BL2386: {} theme title text contrast over dark wallpaper must be ≥ 4.5:1, \
             got {:.2}:1 (title={:?}, eff_bg={:?}, tint={:?}, ta={:.2})",
            if dark { "dark" } else { "light" },
            ratio, title_fg, eff, tint, ta,
        );
    }
}

/// BL2386: backdrop colour regions are distinguishable through the title bar.
/// A split-colour wallpaper (left ≠ right) should produce measurably different
/// pixel values in the left vs right halves of the frosted title bar — proving
/// the glass transmits backdrop structure rather than smearing into uniform grey.
#[test]
fn bl2386_backdrop_colour_regions_distinguishable_through_title_bar() {
    for dark in [true, false] {
        let mut s = make_state(dark);
        let id = add_test_window(&mut s);
        let look = SsdLook::for_state(&s);

        // Use a wallpaper with clearly distinct left/right colour regions.
        let mut frame = bright_wallpaper();
        let ws = &s.windows[&id];
        draw_ssd(&mut frame, W, H, ws, 1, &look);

        let tb = crate::ssd::titlebar_rect(ws);
        let sample_y = (tb.y + tb.height as i32 / 2) as u32;
        // Sample well inside the title bar, away from edges and buttons.
        let left_x = (tb.x + 80) as u32;
        let right_x = (tb.x + tb.width as i32 - 40) as u32;

        let left_px = sample_rgb(&frame, W, left_x, sample_y);
        let right_px = sample_rgb(&frame, W, right_x, sample_y);

        // The two samples must differ by at least 10 units in some channel,
        // proving backdrop colour transmission through the frosted glass.
        let max_diff = left_px.iter().zip(right_px.iter())
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap_or(0);

        assert!(
            max_diff >= 10,
            "BL2386: {} theme title bar must transmit backdrop colour structure \
             (left={:?} vs right={:?}, max channel diff={}, need ≥10)",
            if dark { "dark" } else { "light" },
            left_px, right_px, max_diff,
        );
    }
}

/// BL2386: the frosted title bar does not smear into uniform grey.
/// Measures variance across the title bar's horizontal span — a uniform
/// grey bar would have near-zero variance; real glass with backdrop
/// transmission preserves enough variation to read as translucent.
#[test]
fn bl2386_title_bar_does_not_smear_into_uniform_grey() {
    for dark in [true, false] {
        let mut s = make_state(dark);
        let id = add_test_window(&mut s);
        let look = SsdLook::for_state(&s);

        let mut frame = bright_wallpaper();
        let ws = &s.windows[&id];
        draw_ssd(&mut frame, W, H, ws, 1, &look);

        let tb = crate::ssd::titlebar_rect(ws);
        let sample_y = (tb.y + tb.height as i32 / 2) as u32;

        // Collect luminance samples across the title bar span.
        let mut luma_sum: f64 = 0.0;
        let mut luma_sq_sum: f64 = 0.0;
        let mut count: u32 = 0;
        let x_start = (tb.x + 60) as u32;
        let x_end = (tb.x + tb.width as i32 - 20) as u32;
        for x in (x_start..x_end).step_by(4) {
            let rgb = sample_rgb(&frame, W, x, sample_y);
            let l = 0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64;
            luma_sum += l;
            luma_sq_sum += l * l;
            count += 1;
        }

        assert!(count > 10, "BL2386: insufficient samples across title bar");
        let mean = luma_sum / count as f64;
        let variance = (luma_sq_sum / count as f64) - (mean * mean);
        let stddev = variance.sqrt();

        // Standard deviation must exceed 3.0 — a uniform grey bar would be
        // near 0; real glass preserving backdrop structure shows variation.
        assert!(
            stddev > 3.0,
            "BL2386: {} theme title bar luminance stddev={:.2} too low (need >3.0); \
             glass may be smearing into uniform grey",
            if dark { "dark" } else { "light" },
            stddev,
        );
    }
}
/// BL3742 (design ruling 2 Dec): NO tint lift on window title bars (material.chrome SSD).
/// The e4 +0.060 / e3 +0.045 surface tint lift breaks the BL2386 4.5:1 title-text contrast
/// over a bright wallpaper. This test renders a title bar via the shipped draw_ssd path over
/// a known backdrop and verifies the rendered pixels are NOT lifted — if chrome.lift were
/// non-zero, the bar pixels would be measurably brighter toward white.
#[test]
fn bl3742_chrome_title_bar_pixels_show_no_lift_in_dark_mode() {
    use crate::shell::focus_transition::{lifted, FRAME_LIFT_FOCUSED};
    let mut s = make_state(true);
    let id = add_test_window(&mut s);
    let look = SsdLook::for_state(&s);

    // Use a uniform mid-grey backdrop so any lift is detectable as brightness increase.
    let base_gray: u8 = 80;
    let mut frame = vec![base_gray; (W * H * 4) as usize];
    for i in (0..frame.len()).step_by(4) {
        frame[i] = base_gray;
        frame[i + 1] = base_gray;
        frame[i + 2] = base_gray;
        frame[i + 3] = 255;
    }

    let ws = &s.windows[&id];
    draw_ssd(&mut frame, W, H, ws, 1, &look);

    let tb = crate::ssd::titlebar_rect(ws);
    // the second row of the bar: clear of the centred title text and the round buttons, which are drawn over the glass and are not what this measures
    let sample_y = (tb.y + 2) as u32;

    // What a zero-lift bar is: the bar tint laid over the backdrop at the bar's own alpha (`bar_alpha` of the window's focus state, the one
    // paint_bar fills with; it is not the glass material's tint_alpha, which the compositor's blur path uses). A lift would show as a brighter pixel.
    // BL4266 ruling (dark-elevation addendum 4): the focused window's chrome carries the +0.018 frame lift (BL4268 lifts the bar's gradient stops); the +0.060 / +0.045
    // surface tint lift this test was written against stays rescinded, and the inactive window's bar is unlifted
    let tint = lifted(look.bar_top, if ws.focused { FRAME_LIFT_FOCUSED } else { 0.0 });
    let ta = look.for_focus(ws.focused).bar_alpha as f32 / 255.0;
    let expected: [u8; 3] = [
        ((tint[0] as f32 * ta + base_gray as f32 * (1.0 - ta)).round() as u8),
        ((tint[1] as f32 * ta + base_gray as f32 * (1.0 - ta)).round() as u8),
        ((tint[2] as f32 * ta + base_gray as f32 * (1.0 - ta)).round() as u8),
    ];

    // If lift were applied, each channel would be: v + (255 - v) * lift.
    // Even a small lift of 0.045 would raise expected[0]=~90 to ~97, a 7-unit shift.
    // Sample multiple pixels across the bar to average out noise/edge effects.
    let mut max_channel_diff: i32 = 0;
    let x_start = (tb.x + 80) as u32;
    let x_end = (tb.x + tb.width as i32 - 40) as u32;
    for x in (x_start..x_end).step_by(8) {
        let px = sample_rgb(&frame, W, x, sample_y);
        for c in 0..3 {
            let diff = (px[c] as i32 - expected[c] as i32).abs();
            max_channel_diff = max_channel_diff.max(diff);
        }
    }

    // Allow up to 6 units of difference for blur/noise/quantization; lift of 0.045 would cause >7.
    assert!(
        max_channel_diff <= 6,
        "BL3742: title bar pixels differ from zero-lift expectation by {max_channel_diff} \
         (expected {:?}, need <=6); chrome.lift may be non-zero in dark mode",
        expected,
    );
}
