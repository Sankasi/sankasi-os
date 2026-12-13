//! BL9003: the glass body keeps the wallpaper's colour. Over a saturated teal and a saturated coral wallpaper, the body of every
//! glass material (the backdrop as the compositor prepares it, then the material's neutral tint at its alpha) is measured for chroma
//! (max - min of the channels) against the chroma of the blurred backdrop itself.
use super::glass;

fn chroma(c: [f64; 3]) -> f64 {
    c.iter().cloned().fold(f64::MIN, f64::max) - c.iter().cloned().fold(f64::MAX, f64::min)
}

/// Body colour of material `name` over a flat `backdrop`: prepare (saturation, lift, adaptation, no clamp) then the material's tint.
fn body(name: &str, dark: bool, backdrop: [u8; 3]) -> [f64; 3] {
    let w = 16u32;
    let mut px: Vec<u8> = (0..w * w).flat_map(|_| [backdrop[0], backdrop[1], backdrop[2], 255]).collect();
    glass::prepare_material_backdrop(&mut px, w, dark, name, None);
    let under = [px[0] as f64, px[1] as f64, px[2] as f64];
    let alpha = glass::material_mode_num(name, "tint_alpha", dark).unwrap_or(0.4) as f64;
    let tint = if dark { glass::material_tint_rgb(name).unwrap_or([16, 16, 22]) } else { [246, 247, 249] };
    std::array::from_fn(|i| under[i] * (1.0 - alpha) + tint[i] as f64 * alpha)
}

pub(crate) const MATERIALS: [&str; 5] = ["bar", "popover", "launcher", "regular", "sidebar"];

/// Prints the table the BL9003 report quotes (run with --nocapture) and holds the 60 % floor.
#[test]
fn bl9003_glass_body_chroma_over_a_teal_and_a_coral_wallpaper() {
    let mut worst = f64::MAX;
    for (what, wall) in [("teal", [0u8, 150, 160]), ("coral", [255u8, 112, 96])] {
        for dark in [true, false] {
            for name in MATERIALS {
                let c = body(name, dark, wall);
                let ratio = chroma(c) / chroma([wall[0] as f64, wall[1] as f64, wall[2] as f64]);
                eprintln!("BL9003 chroma {what} {} {name}: body {:.0} of backdrop {:.0} = {:.0}%", if dark { "dark " } else { "light" }, chroma(c), chroma([wall[0] as f64, wall[1] as f64, wall[2] as f64]), ratio * 100.0);
                // BL9019: the dark window sidebar (tint 0.40, saturation 1.8) is held to the 60 % floor like every other material
                worst = worst.min(ratio);
            }
        }
    }
    eprintln!("BL9003 worst body chroma ratio {:.0}%", worst * 100.0);
    // the owner: the glass shows the wallpaper's colour, not a grey sheet: at least 60 % of the backdrop chroma in the body of every material, both looks
    assert!(worst >= 0.60, "BL9003: the worst glass body keeps only {:.0} % of the backdrop chroma", worst * 100.0);
}

/// The light regular window body at tint `alpha` over a flat `wall`, as the runtime frames it: the BL2253 tint clamp (raise capped at
/// +0.10, BL5603, and the pull when that is short) judged on the darkest backdrop, the material's preparation, then the tint.
fn light_regular_body(alpha: f64, wall: [u8; 3]) -> [u8; 3] {
    let w = 16u32;
    let tint = [246u8, 247, 249];
    let a8 = (alpha * 255.0).round() as u8;
    let client: Vec<u8> = (0..w * w).flat_map(|_| [(tint[0] as f64 * alpha).round() as u8, (tint[1] as f64 * alpha).round() as u8, (tint[2] as f64 * alpha).round() as u8, a8]).collect();
    let extreme = 0.2126 * wall[0] as f64 + 0.7152 * wall[1] as f64 + 0.0722 * wall[2] as f64;
    let clamp = glass::tint_clamp_pulled(false, &client, extreme, Some(glass::prepared_pull_luma(extreme, false)));
    let mut px: Vec<u8> = (0..w * w).flat_map(|_| [wall[0], wall[1], wall[2], 255]).collect();
    glass::prepare_material_backdrop(&mut px, w, false, "regular", clamp.as_ref());
    std::array::from_fn(|i| (px[i] as f64 * (1.0 - alpha) + tint[i] as f64 * alpha).round() as u8)
}

/// BL9062 (light-theme glass, loop 73): the light regular window tint 0.45 -> 0.38 lifts its body chroma from 62 % to 70 % (the BL9003 table
/// above); text on it keeps 4.5:1 through the clamp and the glass-ink shadow (`contrast_under_shadow`, the BL9003 measure) over a black,
/// a navy, a teal, a coral and a white wallpaper.
#[test]
fn bl9062_light_regular_body_keeps_4_5_to_1_at_the_lower_tint() {
    let theme = sankasi_ui::theme::Theme::light();
    let ink = theme.token("text_primary").unwrap_or(theme.fg);
    let alpha = glass::material_mode_num("regular", "tint_alpha", false).unwrap() as f64;
    assert!((alpha - 0.38).abs() < 1e-6, "BL9062: the light regular tint is 0.38, got {alpha}");
    let mut worst = f64::MAX;
    for (what, wall) in [("black", [0u8, 0, 0]), ("navy", [18, 28, 80]), ("teal", [0, 150, 160]), ("coral", [255, 112, 96]), ("white", [255, 255, 255])] {
        let (before, now) = (light_regular_body(0.45, wall), light_regular_body(alpha, wall));
        let (cb, cn) = (glass::contrast_under_shadow(ink, before), glass::contrast_under_shadow(ink, now));
        eprintln!("BL9062 light regular over {what}: tint 0.45 body {before:?} {cb:.2}:1, tint {alpha} body {now:?} {cn:.2}:1");
        worst = worst.min(cn);
    }
    assert!(worst >= 4.5, "BL9062: text on the light regular body falls to {worst:.2}:1");
}
