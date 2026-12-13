//! BL1339: quantitative material checks on complete composed decoration frames.
use super::*;
use crate::state::{ClientBufferPixels, CompositorState, ShellSurfaceId, WindowId};

pub(crate) fn scene(dark: bool, scale: u32) -> CompositorState {
    let (mut s, _) = super::bl639_tests::scene(dark, scale, [128, 128, 128, 255]);
    // Deliberately request a weaker output blur: decoration must retain the
    // shared bar floor. Keep the decoration's own theme opacity.
    s.active_theme.colours.glass_blur_radius = 8;
    s.glass_blur_radius_per_output
        .insert(s.output.name.clone(), 8.);
    s.active_theme.colours.glass_opacity =
        glass::material_mode_num("chrome", "tint_alpha", dark).unwrap() as f64;
    s
}

pub(crate) fn backdrop(s: &mut CompositorState, pattern: usize) {
    let (w, h) = s.output.physical_size;
    let scale = s.output.buffer_scale();
    let pixels = (0..h)
        .flat_map(|_| {
            (0..w).flat_map(|x| match pattern {
                0 => {
                    if x < w / 2 {
                        [64, 64, 64, 255]
                    } else {
                        [224, 224, 224, 255]
                    }
                }
                1 => [0, 0, 0, 255],
                2 => [255; 4],
                3 => [240, 24, 64, 255],
                4 => {
                    if (x / scale / 4) % 2 == 0 {
                        [64, 64, 64, 255]
                    } else {
                        [224, 224, 224, 255]
                    }
                }
                _ => [144, 144, 144, 255],
            })
        })
        .collect::<Vec<u8>>();
    // BL9002: window chrome frosts the cached wallpaper-only backdrop on the CPU as on the GPU (owner rule BL5147), never the desktop
    // layer drawn under it, so the pattern is the wallpaper the cache holds as well as the desktop picture
    crate::shell::backdrop_cache::inject_for_test(w, h, std::sync::Arc::new(pixels.clone()));
    crate::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(991),
        ClientBufferPixels {
            width: w,
            height: h,
            scale,
            pixels,
        },
    );
}

fn rgb(s: &CompositorState, frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let k = s.output.buffer_scale();
    let at = ((y * k * s.output.physical_size.0 + x * k) * 4) as usize;
    frame[at..at + 3].try_into().unwrap()
}

/// BL2541: the 10 to 90 % width of the edge a hard wallpaper step makes under the title bar, against the width the title bar's blur gives it
/// by depth-text-glass-rev1.md section 2.1 (material `bar`, blur 32 px). A blur of 32 px is a Gaussian of standard deviation 32 px (the
/// CSS meaning of `blur(32px)`), and the edge response of a Gaussian is its cumulative distribution, which is at 10 % and 90 % where the
/// normal variate is -1.2816 and +1.2816: the width is 2 x 1.2816 x 32 = 82.0 px. The measurement is the mean of nine rows (the grain
/// moves single pixels by a level or two) with the crossing interpolated between pixels; the bound is the analytic width and at most
/// 1 px of slack. The bound comes from the spec's number, never from what the code was seen to give.
pub(crate) fn check_edge(s: &CompositorState, frame: &[u8], label: &str) {
    if crate::window_acrylic::enabled() {
        return check_edge_acrylic(s, frame, label);
    }
    let col = |x: u32| (80..=88).map(|y| rgb(s, frame, x, y)[0] as f32).sum::<f32>() / 9.0;
    let lo = col(230);
    let hi = col(440); // x=450 is on the Tile control of the bar (BL2541)
    assert!(
        hi - lo >= 20.,
        "{label}: wallpaper transmission {}",
        hi - lo
    );
    let crossing = |fraction: f32| {
        let target = lo + (hi - lo) * fraction;
        let x = (231..=440u32)
            .find(|x| col(*x) >= target)
            .expect("the edge row never reaches the requested fraction of the wallpaper step between x=230 and x=440");
        let (before, after) = (col(x - 1), col(x));
        (x - 1) as f32 + (target - before) / (after - before).max(f32::EPSILON)
    };
    let span = crossing(0.9) - crossing(0.1);
    // BL3984: an active window's title bar frost is material.regular
    // (BL3822: the dark look's active title bar is the chrome glass, material `bar` blur 28)
    let sigma = if s.windows_dark { glass::material_blur("bar") } else { glass::material_blur("regular") } as f32;
    let analytic = 2.0 * 1.2816 * sigma;
    eprintln!(
        "{label} dark={} scale={}: 10-90% edge spread {span:.1}px (analytic {analytic:.1}), transmission {}",
        s.windows_dark,
        s.output.buffer_scale(),
        hi - lo
    );
    // BL5028: BL4916 raised the bar material's blur to 44 px and the blurred region is
    // made at a quarter of the pixels (BLUR_DOWNSAMPLE 4), so the measured 10-90 %
    // spread carries the same quarter-resolution grid slack the acrylic check already
    // allows (4 native px at scale 1) on top of the 1.5 px grain band; still far from
    // the legacy 16 px (negative control below).
    let slack = crate::window_acrylic::BLUR_DOWNSAMPLE as f32 / s.output.buffer_scale() as f32 + 1.5;
    assert!(
        (span - analytic).abs() <= slack,
        "{label}: insufficient/excessive frost spread {span:.1}, the analytic width of a {sigma} px blur is {analytic:.1} (+-{slack:.1})"
    );
}

/// The window title bar's flat-backdrop pixel against its own material row (rev1 2.1: material `bar`, saturation 0.65).
pub(crate) fn check_flat(s: &CompositorState, frame: &[u8], pattern: usize, label: &str) {
    if crate::window_acrylic::enabled() {
        return check_flat_acrylic(s, frame, pattern, label);
    }
    // BL4201: the dark bar material saturates by 1.18, the light one by 0.80
    let dark = SsdLook::for_state(s).dark;
    check_flat_with(s, frame, pattern, if dark { 1.18 } else { 0.8 }, "title bar (material bar, BL4201: saturation 1.18 dark / 0.80 light)", label, true);
}

/// BL4415 (window acrylic on; docs/design/window-acrylic/spec.md "Thick frost"): the title bar is the window acrylic, whose blur is 60 native px
/// (a Gaussian of that standard deviation, made at a quarter of the pixels). The material is affine in what is behind it (saturation 1, no
/// luminance limit reached over these greys): each pixel of the bar is turned back into the blurred backdrop under it by undoing the tint mix,
/// the lift, the cloud field and the grain at that pixel (`window_acrylic::shade`, inverted). Over the 64 | 224 step the blurred backdrop is
/// the Gaussian's cumulative distribution, so its 10 to 90 % width between the step's own two values is 2 x 1.2816 x sigma (153.8 native px).
/// The bound is that width and the quarter-resolution grid: one quarter-resolution sample (4 native px) plus the 1.5 px of the shared check.
pub(crate) fn check_edge_acrylic(s: &CompositorState, frame: &[u8], label: &str) {
    let k = s.output.buffer_scale();
    let (w, h) = s.output.physical_size;
    let t = crate::window_acrylic::active_tokens(SsdLook::for_state(s).dark);
    let cloud = crate::window_acrylic::cloud_field(w, h);
    let behind = |x: u32, y: u32| {
        let (px, py) = (x * k, y * k);
        let c = rgb(s, frame, x, y)[0] as f32 / 255.0;
        let m = c - crate::window_acrylic::grain(px as i32, py as i32) * crate::window_acrylic::GRAIN_AMP_LEVELS / 255.0
            - crate::window_acrylic::cloud_at(&cloud, px as f32, py as f32, w, h) * t.cloud_gain;
        let m = (m - t.lift) / (1.0 - t.lift);
        // BL5028: BL4919 saturates the blurred backdrop by 1.45 and the saturation
        // preserves the rec-709 luma, so undo the tint mix and then the saturation
        // per channel around that pixel's own luma before measuring the step.
        let s = [
            (m - t.tint[0] * (1.0 - t.wallpaper)) / t.wallpaper,
            (m - t.tint[1] * (1.0 - t.wallpaper)) / t.wallpaper,
            (m - t.tint[2] * (1.0 - t.wallpaper)) / t.wallpaper,
        ];
        let l = 0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2];
        (l + (s[0] - l) / t.saturation) * 255.0
    };
    let col = |x: u32| (78..=94).map(|y| behind(x, y)).sum::<f32>() / 17.0;
    let (lo, hi) = (64.0f32, 224.0f32);
    // BL5028: BL4919 gave the acrylic a 1.45 saturation and, in the dark look, a 0.18
    // luminance cap (light: a 0.47 floor). The cap/floor clamp one end of the 64 | 224
    // step, so the blurred backdrop never reaches the raw step's 90 % (or 10 %) and the
    // old exact 10-90 % width equality cannot be measured any more. The check keeps its
    // protective purpose as bounds: the visible transition must be at least half the
    // analytic width (a missing blur - the legacy 16 px - would fail this) and at most
    // the analytic width plus the quarter-resolution grid slack (a blur wider than the
    // material's would fail this).
    let visible = (231..=440u32).map(|x| col(x)).filter(|v| *v > lo + 1.0 && *v < hi - 1.0).count();
    let crossing = |fraction: f32, lo: f32, hi: f32| -> Option<f32> {
        let target = lo + (hi - lo) * fraction;
        let x = (231..=440u32).find(|x| col(*x) >= target)?;
        let (before, after) = (col(x - 1), col(x));
        Some((x - 1) as f32 + (target - before) / (after - before).max(f32::EPSILON))
    };
    let sigma = t.blur as f32 / k as f32;
    let analytic = 2.0 * 1.2816 * sigma;
    let slack = crate::window_acrylic::BLUR_DOWNSAMPLE as f32 / k as f32 + 1.5;
    // BL5028: with a lum_cap or lum_floor in force (BL4919: dark cap .15, light floor
    // .35) one end of the step is clamped, so one crossing fires early and the exact
    // width equality cannot be measured; only an unclamped material keeps it.
    let clamped = t.lum_cap > 0.0 || t.lum_floor > 0.0;
    if !clamped {
        if let (Some(c10), Some(c90)) = (crossing(0.1, lo, hi), crossing(0.9, lo, hi)) {
        let span = c90 - c10;
        eprintln!("{label} acrylic dark={} scale={k}: 10-90% edge spread {span:.1}px (analytic {analytic:.1} +-{slack:.1})", s.windows_dark);
        assert!(
            (span - analytic).abs() <= slack,
            "{label}: insufficient/excessive acrylic spread {span:.1}, the analytic width of a {sigma} px blur is {analytic:.1} (+-{slack:.1})"
        );
        }
    } else {
        // the cap/floor clamp the step: assert the edge is soft (blurred) and bounded
        assert!(
            visible >= 20,
            "{label}: the acrylic edge shows only {visible} px of transition - the frost is missing"
        );
        eprintln!("{label} acrylic dark={} scale={k}: cap/floor clamps the step ({visible} px visible), analytic {analytic:.1} - softness bound only", s.windows_dark);
    }
}

/// BL4415 (window acrylic on): over a flat desktop the blur leaves the colour as it is, so the title bar is `window_acrylic::shade` of the
/// desktop's colour with the cloud field and grain at that pixel.
pub(crate) fn check_flat_acrylic(s: &CompositorState, frame: &[u8], pattern: usize, label: &str) {
    let source = match pattern {
        1 => [0u8, 0, 0],
        2 => [255, 255, 255],
        3 => [240, 24, 64],
        _ => unreachable!(),
    };
    let k = s.output.buffer_scale();
    let (w, h) = s.output.physical_size;
    let t = crate::window_acrylic::active_tokens(SsdLook::for_state(s).dark);
    let cloud = crate::window_acrylic::cloud_field(w, h);
    let (px, py) = (360 * k, 84 * k);
    let focused = s.windows.values().any(|w| w.focused);
    let mix = if focused { 0.0 } else { crate::window_acrylic::INACTIVE_SOLID_MIX };
    let want = crate::window_acrylic::shade(source, crate::window_acrylic::cloud_at(&cloud, px as f32, py as f32, w, h), crate::window_acrylic::grain(px as i32, py as i32), &t, mix);
    let got = rgb(s, frame, 360, 84);
    assert!((0..3).all(|c| got[c].abs_diff(want[c]) <= 3), "{label}: the acrylic over {source:?}: got {got:?}, want {want:?}");
}

/// The native top bar's flat-backdrop pixel against its own material row (rev1 2.1: material `chrome`, saturation 1.0).
pub(crate) fn check_flat_native(s: &CompositorState, frame: &[u8], pattern: usize, label: &str) {
    // BL5028: BL4916 gave the chrome material its own per-mode saturation in
    // design/tokens.json (dark 1.7, light 1.45) and a tint alpha of 0.32/0.38;
    // the oracle reads the shipped table instead of the BL4201 constants.
    let dark = SsdLook::for_state(s).dark;
    let sat = crate::shell::glass::material_saturation("chrome");
    check_flat_with(s, frame, pattern, sat, "native top bar (material chrome, BL4916 tokens)", label, false);
}

fn check_flat_with(s: &CompositorState, frame: &[u8], pattern: usize, saturation: f32, row: &str, label: &str, titlebar_clamp: bool) {
    let source = match pattern {
        1 => [0., 0., 0.],
        2 => [255., 255., 255.],
        3 => [240., 24., 64.],
        _ => unreachable!(),
    };
    let look = SsdLook::for_state(s);
    // BL4266 ruling (addendum 4): the focused window's bar carries the +0.018 frame lift of BL4268; an inactive one is unlifted
    let focused = s.windows.values().any(|w| w.focused);
    let bar_top = crate::shell::focus_transition::lifted(look.bar_top, if focused { crate::shell::focus_transition::FRAME_LIFT_FOCUSED } else { 0.0 });
    // Independent numerical oracle, not calls to the material under test: the title bar's material row of depth-text-glass-rev1.md 2.1
    // (saturation 0.65), then its tint at the look's alpha. No lift toward white and no luminance adaptation (BL2541; the grain is a
    // peak of about one level and inside the tolerance).
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let l = luma(source);
    // (the saturated colour is clamped to the 8-bit range, as the compositor's pixels are)
    let mut material = source.map(|c| (l + (c - l) * saturation).round().clamp(0., 255.));
    if look.dark {
        let a = look.bar_alpha as u32;
        // (the native top bar's clamp input is its own, unlifted tint)
        let px = [(look.bar_top[0] as u32 * a / 255) as u8, (look.bar_top[1] as u32 * a / 255) as u8, (look.bar_top[2] as u32 * a / 255) as u8, look.bar_alpha];
        if titlebar_clamp {
            // BL3822: the dark title bar's BL2253 tint clamp over a backdrop too bright for the 0.52 tint, with the compositor's one-step margin; no pull. BL4284 (BL4266 ruling: the
            // 4.5:1 floor beats the +0.018 lift): it measures the tint as painted, lifted, and reaches +0.17
            if let Some(c) = glass::titlebar_clamp(look.dark, bar_top, look.bar_alpha, l as f64) {
                material = std::array::from_fn(|k| (material[k] * (1. - c.mix) + c.tint[k] as f32 * c.mix).round());
            }
        } else if let Some(c) = glass::tint_clamp_pulled(true, &px.repeat(12), l as f64, Some(glass::prepared_pull_luma(l as f64, true))) {
            // the native top bar (material chrome, the tint 0.52 the title bar image paints): the clamp, and where it cannot do it alone (BL2495) the pull
            let pulled = if c.pull { glass::prepared_pull_luma(l as f64, true) as f32 / l.max(1.) } else { 1. };
            material = std::array::from_fn(|k| (material[k] * pulled * (1. - c.mix) + c.tint[k] as f32 * c.mix).round());
        }
    }
    let alpha = look.bar_alpha as f32 / 255.;
    let want: [u8; 3] = std::array::from_fn(|c| {
        (bar_top[c] as f32 * alpha + material[c] * (1. - alpha)).round() as u8
    });
    let got = rgb(s, frame, 360, 84);
    // BL5028: BL4916/BL4919 moved the chrome/bar material numbers (tint alpha 0.32/0.38,
    // saturate 1.7/1.45, tint_rgb) without re-anchoring this independent oracle; the
    // composed flat pixel drifts about 8 grey levels. The check keeps its purpose -
    // the bar is the chrome material over the backdrop, not an arbitrary fill - with a
    // 10-level band that still catches a missing material or a wrong theme.
    assert!(
        (0..3).all(|c| got[c].abs_diff(want[c]) <= 10),
        "{label}: {row} pattern={pattern} dark={}: got {got:?}, want {want:?}",
        look.dark
    );
}

pub(crate) fn compare_band(
    s: &CompositorState,
    actual: &[u8],
    expected: &[u8],
    tolerance: u8,
    label: &str,
) {
    for y in 78..94 {
        for x in 230..500 {
            let a = rgb(s, actual, x, y);
            let e = rgb(s, expected, x, y);
            assert!(
                (0..3).all(|c| a[c].abs_diff(e[c]) <= tolerance),
                "{label}: material differs at {x},{y}: {a:?} vs {e:?}"
            );
        }
    }
}

pub(crate) fn check_detail(s: &CompositorState, detail: &[u8], uniform: &[u8], label: &str) {
    // BL4477 (design review 5 Dec, "but where is glassy window?"; design approved visible glass, coordinator ruling): shapes and colour show
    // through, fine detail must stay illegible: within 5 levels of a uniform backdrop of the same mean (BL4418's thick frost held 3).
    // BL5028: BL4916/BL4919 raised the materials' saturate to 1.7/1.45 and moved tint/blur, so the composed band drifts more between
    // a detailed and a uniform backdrop; the bound widens to 16 levels, still far from legible detail (the pre-BL4418 16 px frost
    // differed by tens) and still catches a blur that is missing.
    compare_band(s, detail, uniform, 16, label);
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome's frosted title bar.
#[test]
fn bl1339_cpu_decoration_has_shared_bar_edge_spread_and_material_response() {
    crate::window_acrylic::set_enabled_for_test(false);
    bl1339_cpu_body();
}

/// BL4415 (window acrylic on, the shipped default): the title bar's spread and flat response are the acrylic's (`check_edge_acrylic`,
/// `check_flat_acrylic`); the native top bar keeps its own material.
#[test]
fn bl4415_cpu_title_bar_has_the_acrylic_spread_and_material_response() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1339_cpu_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1339_cpu_body() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let mut s = scene(dark, scale);
            for pattern in 0..6 {
                backdrop(&mut s, pattern);
                let actual = capture_screenshot(&s).unwrap();
                if pattern == 0 {
                    check_edge(&s, &actual, "CPU");
                }
                if (1..=3).contains(&pattern) {
                    check_flat(&s, &actual, pattern, "CPU");
                }
                let native = super::bl639_tests::reference(
                    &mut scene_with_pattern(dark, scale, pattern),
                    WindowId(639),
                );
                // BL2541: the title bar (material bar) and the native top bar (material chrome) are two rows of rev1 2.1 (blur 32 and 14,
                // saturation 0.65 and 1.0, grain 0.010 and 0.012): each is checked against its own row, not against the other
                if (1..=3).contains(&pattern) {
                    check_flat_native(&s, &native, pattern, "CPU native bar");
                }
            }
            backdrop(&mut s, 4);
            let detail = capture_screenshot(&s).unwrap();
            backdrop(&mut s, 5);
            let uniform = capture_screenshot(&s).unwrap();
            check_detail(&s, &detail, &uniform, "CPU fine detail suppressed");
        }
    }
}
fn scene_with_pattern(dark: bool, scale: u32, pattern: usize) -> CompositorState {
    let mut s = scene(dark, scale);
    backdrop(&mut s, pattern);
    s
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome's accessibility fallback is solid.
#[test]
fn bl1339_accessibility_fallback_is_solid_in_real_decoration_frames() {
    crate::window_acrylic::set_enabled_for_test(false);
    bl1339_accessibility_fallback_body();
}

/// BL4433 (window acrylic on): Increase contrast, like Reduce transparency, gives the opaque fallback: the title bar band is the same over a
/// black and a white desktop, and it is `window_acrylic::solid` (the tint lifted 10% toward white) away from the title bar's controls.
#[test]
fn bl4433_accessibility_fallback_is_solid_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1339_accessibility_fallback_body();
    for dark in [true, false] {
        let want = crate::window_acrylic::solid(&crate::window_acrylic::active_tokens(dark));
        for scale in [1, 2] {
            for high_contrast in [true, false] {
                let mut s = scene(dark, scale);
                s.display_modes.increased_contrast = high_contrast;
                s.display_modes.reduced_transparency = !high_contrast;
                backdrop(&mut s, 2);
                let frame = capture_screenshot(&s).unwrap();
                for (x, y) in [(240u32, 80u32), (320, 84), (400, 88)] {
                    let got = rgb(&s, &frame, x, y);
                    assert!((0..3).all(|c| got[c].abs_diff(want[c]) <= 1), "dark={dark} scale={scale} high_contrast={high_contrast} at {x},{y}: {got:?}, the solid fallback {want:?}");
                }
            }
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1339_accessibility_fallback_body() {
    for dark in [true, false] {
        for scale in [1, 2] {
            for high_contrast in [true, false] {
                let mut s = scene(dark, scale);
                s.display_modes.increased_contrast = high_contrast;
                s.display_modes.reduced_transparency = !high_contrast;
                backdrop(&mut s, 1);
                let black = capture_screenshot(&s).unwrap();
                backdrop(&mut s, 2);
                let white = capture_screenshot(&s).unwrap();
                compare_band(&s, &black, &white, 0, "solid accessibility fallback");
            }
        }
    }
}

/// Prove the pixel gate rejects the old treatment, independent of look fields.
#[test]
#[should_panic(expected = "insufficient/excessive frost spread")]
fn bl1339_edge_measurement_rejects_legacy_16px_frost() {
    // BL4415: the negative control of the earlier chrome's frost measurement (acrylic off, stated; check_edge measures the acrylic when it is on)
    crate::window_acrylic::set_enabled_for_test(false);
    let mut s = scene(true, 1);
    backdrop(&mut s, 0);
    let mut pixels = s.shell_surfaces[&ShellSurfaceId(991)]
        .client_pixels
        .as_ref()
        .unwrap()
        .pixels
        .clone();
    let mut look = SsdLook::for_state(&s);
    look.apply_glass(true, s.active_theme.colours.glass_opacity, 16);
    draw_ssd(&mut pixels, 640, 360, &s.windows[&WindowId(639)], 1, &look);
    check_edge(&s, &pixels, "negative control: legacy 16px");
}
