//! BL9151 (owner P0, 12 Dec): bright, luminous Liquid Glass. The shared bright-glass token set every glass surface
//! reads from `design/tokens.json`: a lighter tint so the wallpaper colour shows through, a luminosity lift toward
//! white (8-14% dark; the light look keeps 0.05, see depth-text-glass.md 4.5), backdrop saturation about 1.9-2.1 dark, and bright specular rims.

use crate::shell::glass::material_mode_num;

const SHELL_GLASS: [&str; 7] = ["bar", "popover", "launcher", "notification", "control_centre", "status_popover", "calendar_popover"];

fn num(name: &str, key: &str, dark: bool) -> f32 {
    material_mode_num(name, key, dark).unwrap_or_else(|| panic!("material.{name}.{key} missing ({})", if dark { "dark" } else { "light" }))
}

#[test]
fn bl9151_shell_glass_tint_is_light_enough_for_the_wallpaper_to_show() {
    for n in SHELL_GLASS {
        assert!(num(n, "tint_alpha", true) <= 0.25, "{n} dark tint {} > 0.25", num(n, "tint_alpha", true));
        assert!(num(n, "tint_alpha", false) <= 0.30, "{n} light tint {} > 0.30", num(n, "tint_alpha", false));
    }
    // Cards stay frosted (denser than the bar) but no longer grey-brown: below the old 0.42/0.48.
    assert!(num("card", "tint_alpha", true) <= 0.32 && num("card", "tint_alpha", false) <= 0.40);
    assert!(num("card", "tint_alpha", true) > num("bar", "tint_alpha", true));
}

#[test]
fn bl9151_luminosity_lift_raises_glass_above_the_wallpaper() {
    // the dark look lifts the popover family, launcher and notifications toward white (8-14 %) instead of darkening the wallpaper
    for n in ["popover", "launcher", "notification", "control_centre", "status_popover", "calendar_popover"] {
        let d = num(n, "lift", true);
        assert!((0.08..=0.14).contains(&d), "{n} dark lift {d} outside 0.08-0.14");
        // the light look keeps a lift but stays under the white veil that breaks the BL9003 chroma floor
        let l = num(n, "lift", false);
        assert!((0.05..0.30).contains(&l), "{n} light lift {l} outside 0.05-0.30");
    }
}

#[test]
fn bl9151_backdrop_saturation_is_raised_to_about_two() {
    let max = sankasi_ui::theme::tokens()["material"]["backdrop"]["saturate_max"].as_f64().unwrap();
    assert!((1.9..=2.1).contains(&max), "backdrop.saturate_max {max}");
    for n in SHELL_GLASS {
        let s = num(n, "saturate", true);
        assert!((1.9..=2.1).contains(&s), "{n} dark saturation {s} outside 1.9-2.1");
        assert!(s as f64 <= max, "{n} saturation {s} above the shared bound {max}");
        assert!(num(n, "saturate", false) >= 1.8, "{n} light saturation below 1.8");
    }
}

#[test]
fn bl9151_specular_rims_are_bright() {
    for n in SHELL_GLASS {
        for dark in [true, false] {
            let r = num(n, "rim_light", dark);
            assert!((0.5..=0.6).contains(&r), "{n} rim {r} outside 0.50-0.60");
        }
    }
    assert!(num("card", "rim_light", true) >= 0.45 && num("card", "rim_light", false) >= 0.45);
}
