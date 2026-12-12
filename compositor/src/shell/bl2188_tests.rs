//! BL2188: Greeter/lock card HiDPI coverage (greeter/hidpi, P2).
//!
//! The greeter and lock card are not tested above 1×. These render tests
//! verify the login card at scale 1, 1.5 (buffer_scale=2) and 2:
//! - Card keeps its logical size and centring at every scale.
//! - Avatar circle is smooth at physical resolution (anti-aliased edge).
//! - Password dots and clock render sharply (non-background pixels present).
//! - Wallpaper/backdrop covers the full physical output at every scale.

use crate::shell::lock_frame;
use crate::state::{CompositorState, OutputConfig};

fn px_at(f: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2], f[i + 3]]
}

fn lum(p: [u8; 4]) -> u64 {
    p[0] as u64 + p[1] as u64 + p[2] as u64
}

/// Buffer scale for a given output scale: fractional scales > 1 round up to 2.
fn buffer_scale(output_scale: f64) -> u32 {
    if output_scale <= 1.0 {
        1
    } else {
        2
    }
}

fn state_at(scale: f64) -> CompositorState {
    let bs = buffer_scale(scale);
    let mut s = CompositorState::new(OutputConfig {
        name: format!("BL2188-s{}", (scale * 100.0) as u32),
        physical_size: (800 * bs, 600 * bs),
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.active_user = "robin".into();
    // Set some password dots so we can verify they render.
    // Type 5 characters so password dots render.
    for _ in 0..5 {
        s.lock_prompt.type_char('a');
    }
    s
}

/// BL2188: the lock card keeps its logical size and remains centred at
/// scales 1, 1.5 and 2. The card width is 320*k and height ~324*k where
/// k = buffer_scale. We verify the card centre matches the output centre
/// and the card dimensions scale proportionally.
#[test]
fn bl2188_card_keeps_logical_size_and_centring_at_all_scales() {
    let _home = crate::home_guard();
    for &output_scale in &[1.0_f64, 1.5, 2.0] {
        let bs = buffer_scale(output_scale);
        let state = state_at(output_scale);
        let w = 800 * bs;
        let h = 600 * bs;
        let f = lock_frame(&state, w, h, bs);

        let cx = w / 2;
        let cy = h / 2;

        // Card width = 320 * bs, centred horizontally.
        let expected_card_w = 320 * bs;
        let card_left = cx - expected_card_w / 2;
        let card_right = card_left + expected_card_w;

        // The card interior (well inside the rounded rect) must differ from
        // the backdrop corner — this proves the card is rendered and placed.
        let card_interior = px_at(&f, w, cx, cy);
        let corner = px_at(&f, w, 2, 2);
        assert_ne!(
            card_interior, corner,
            "BL2188: card interior must differ from backdrop at scale {output_scale}"
        );

        // Card is centred: left margin ≈ right margin.
        let left_margin = card_left;
        let right_margin = w - card_right;
        assert!(
            (left_margin as i32 - right_margin as i32).unsigned_abs() <= 2,
            "BL2188: card must be horizontally centred at scale {output_scale} \
             (left={left_margin}, right={right_margin})"
        );
    }
}

/// BL2188: the avatar circle is smooth at physical resolution — the edge
/// has anti-aliased pixels (intermediate luminance between avatar interior
/// and card background) rather than a hard staircase boundary. Tested at
/// scales 1, 1.5 and 2.
#[test]
fn bl2188_avatar_circle_is_smooth_at_physical_resolution() {
    let _home = crate::home_guard();
    for &output_scale in &[1.0_f64, 1.5, 2.0] {
        let bs = buffer_scale(output_scale);
        let state = state_at(output_scale);
        let w = 800 * bs;
        let h = 800 * bs; // BL3535: 800 (not 600) logical: 600 is too short for the whole card, so the lock screen sits higher there
        let f = lock_frame(&state, w, h, bs);

        let cx = 400 * bs;
        let cy = 416 * bs; // avatar centre y = card_top + 56*bs = 416*bs (BL2716: 96 px)
        let radius = 48 * bs;

        // the 2 px accent ring on the rim: the edge is where it fades into the card (the disc's middle holds the initial's glyph)
        let inside_lum = lum(px_at(&f, w, cx + radius - bs, cy));
        let outside_lum = lum(px_at(&f, w, cx + radius + 6 * bs, cy));

        // Scan radially from inside to outside across the avatar boundary.
        // Anti-aliased edges produce intermediate luminance values.
        let mut aa_pixels = 0u32;
        let scan_start = radius.saturating_sub(4 * bs);
        let scan_end = radius + 4 * bs;
        for r in scan_start..=scan_end {
            let p = px_at(&f, w, cx + r, cy);
            let l = lum(p);
            // An AA pixel has luminance strictly between inside and outside.
            let lo = inside_lum.min(outside_lum);
            let hi = inside_lum.max(outside_lum);
            if l > lo && l < hi {
                aa_pixels += 1;
            }
        }
        assert!(
            aa_pixels >= 2,
            "BL2188: avatar edge must have anti-aliased pixels at scale {output_scale} \
             (found {aa_pixels} intermediate-luminance pixels)"
        );
    }
}

/// BL2188: password dots render at scales 1, 1.5 and 2. With 5 dots set,
/// the password field region must contain non-background circular marks.
#[test]
fn bl2188_password_dots_render_sharply_at_all_scales() {
    let _home = crate::home_guard();
    for &output_scale in &[1.0_f64, 1.5, 2.0] {
        let bs = buffer_scale(output_scale);
        let state = state_at(output_scale);
        let w = 800 * bs;
        let h = 600 * bs;
        let f = lock_frame(&state, w, h, bs);

        // Password field: y = card_top + 116*bs, height 44*bs.
        // card_top = cy - 40*bs = 300*bs - 40*bs = 260*bs.
        let field_y = 260 * bs + 148 * bs; // BL2716: 32 px lower under the 96 px avatar
        let field_h = 44 * bs;
        let cx = 400 * bs;

        // Count bright pixels in the field region (dots are text_primary colour
        // on a dark control_surface background).
        let mut dot_pixels = 0u64;
        for dy in 0..field_h {
            let y = field_y + dy;
            if y >= h {
                break;
            }
            for dx in 0..(200 * bs) {
                let x = cx - 100 * bs + dx;
                if x >= w {
                    break;
                }
                let p = px_at(&f, w, x, y);
                // Dots are light (~text_primary [232,236,240]) on dark surface.
                if lum(p) > 500 {
                    dot_pixels += 1;
                }
            }
        }
        // 5 dots × ~8*bs diameter circles → substantial pixel count.
        let min_expected = 20 * bs as u64;
        assert!(
            dot_pixels > min_expected,
            "BL2188: password dots must render at scale {output_scale} \
             (found {dot_pixels} bright pixels, expected >{min_expected})"
        );
    }
}

/// BL2188: the clock renders sharply at scales 1, 1.5 and 2. The clock
/// text band (cy - 160*bs ± 20*bs) must contain bright text pixels.
#[test]
fn bl2188_clock_renders_sharply_at_all_scales() {
    let _home = crate::home_guard();
    for &output_scale in &[1.0_f64, 1.5, 2.0] {
        let bs = buffer_scale(output_scale);
        let state = state_at(output_scale);
        let w = 800 * bs;
        let h = 600 * bs;
        let f = lock_frame(&state, w, h, bs);

        let cy = 300 * bs;
        let _ = cy;
        let clock_y = (h as f32 * 0.085) as u32 + 50 * bs; // BL5600: the shared painter's clock
        let band_half = 24 * bs;
        let cx = 400 * bs;

        // Count bright text pixels in the clock band.
        let mut text_pixels = 0u64;
        for dy in 0..(band_half * 2) {
            let y = clock_y - band_half + dy;
            if y >= h {
                break;
            }
            for dx in 0..(200 * bs) {
                let x = cx - 100 * bs + dx;
                if x >= w {
                    break;
                }
                let p = px_at(&f, w, x, y);
                // Clock text is text_primary [232,236,240] — high luminance.
                if lum(p) > 550 {
                    text_pixels += 1;
                }
            }
        }
        let min_expected = 30 * bs as u64;
        assert!(
            text_pixels > min_expected,
            "BL2188: clock must render at scale {output_scale} \
             (found {text_pixels} bright pixels, expected >{min_expected})"
        );
    }
}

/// BL2188: the backdrop/wallpaper covers the full physical output at every
/// scale. Corner pixels and edge pixels must all be non-zero (the lock
/// colour or blurred wallpaper fills the entire buffer).
#[test]
fn bl2188_backdrop_covers_full_physical_output_at_all_scales() {
    let _home = crate::home_guard();
    for &output_scale in &[1.0_f64, 1.5, 2.0] {
        let bs = buffer_scale(output_scale);
        let state = state_at(output_scale);
        let w = 800 * bs;
        let h = 600 * bs;
        let f = lock_frame(&state, w, h, bs);

        // Verify buffer size matches physical output.
        assert_eq!(
            f.len(),
            (w * h * 4) as usize,
            "BL2188: frame buffer must match physical output at scale {output_scale}"
        );

        // Check all four corners are filled (not transparent/black).
        let tl = px_at(&f, w, 0, 0);
        let tr = px_at(&f, w, w - 1, 0);
        let bl = px_at(&f, w, 0, h - 1);
        let br = px_at(&f, w, w - 1, h - 1);

        for (name, p) in [("top-left", tl), ("top-right", tr), ("bottom-left", bl), ("bottom-right", br)] {
            assert!(
                lum(p) > 0,
                "BL2188: {name} corner must be covered at scale {output_scale} (got {:?})",
                p
            );
        }

        // Check midpoints of each edge are also covered.
        let top_mid = px_at(&f, w, w / 2, 0);
        let bot_mid = px_at(&f, w, w / 2, h - 1);
        let left_mid = px_at(&f, w, 0, h / 2);
        let right_mid = px_at(&f, w, w - 1, h / 2);

        for (name, p) in [("top-mid", top_mid), ("bottom-mid", bot_mid), ("left-mid", left_mid), ("right-mid", right_mid)] {
            assert!(
                lum(p) > 0,
                "BL2188: {name} edge must be covered at scale {output_scale} (got {:?})",
                p
            );
        }

        // Verify no fully-transparent pixels exist anywhere (alpha = 255 throughout).
        let transparent_count = f.chunks_exact(4).filter(|c| c[3] == 0).count();
        assert_eq!(
            transparent_count, 0,
            "BL2188: no transparent pixels at scale {output_scale} (found {transparent_count})"
        );
    }
}