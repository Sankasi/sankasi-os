//! One token-sourced elevation stack and multiplicative, cut-out renderer.
use super::ShadowLayers;
use crate::windows::motion::{draw_shadow, FRect, ShadowStyle};

/// The reach of elevation `level` (BL4082: the dark look's geometry, the larger of the two: e4 reaches 28 + 64 down), for sizing damage, padding and allocations.
pub fn geometry(level: u32) -> ShadowLayers {
    layers_for(level, true)
}

/// The e2_l shadow of the status popovers (Power, User, Volume, Wi-Fi): BL4082 (addendum 2) has its own table row, `elevation.levels.2_lifted`.
pub fn layers_for_lifted(dark: bool) -> ShadowLayers {
    // built once per look: the shell asks for it every frame a status popover is up, so nothing is allocated (or leaked) per call
    static LIFTED: std::sync::OnceLock<[ShadowLayers; 2]> = std::sync::OnceLock::new();
    let both = LIFTED.get_or_init(|| {
        let make = |dark: bool| -> ShadowLayers {
            let key = if dark { "a" } else { "a_light" };
            let t = sankasi_ui::theme::tokens();
            let lifted: Vec<(f64, f64, f64)> = t["elevation"]["levels"]["2_lifted"]
                .as_array()
                .expect("the 2_lifted row")
                .iter()
                .filter(|l| l[key].as_f64().unwrap() > 0.0)
                .map(|l| {
                    let (y, blur) = if dark { (l.get("y_dark").unwrap_or(&l["y"]), l.get("blur_dark").unwrap_or(&l["blur"])) } else { (&l["y"], &l["blur"]) };
                    (y.as_f64().unwrap(), blur.as_f64().unwrap(), l[key].as_f64().unwrap())
                })
                .collect();
            Box::leak(lifted.into_boxed_slice())
        };
        [make(true), make(false)]
    });
    both[if dark { 0 } else { 1 }]
}

/// The elevation table (design/tokens.json `elevation.levels`): e0 none, e1..e4 a contact layer and an ambient layer, the
/// alphas of the dark look (`a`) or the light look (`a_light`). Multipliers on the theme's shadow token, spread 0.
pub fn layers_for(level: u32, dark: bool) -> ShadowLayers {
    type Table = Vec<Vec<(f64, f64, f64)>>;
    static LEVELS: std::sync::OnceLock<[Table; 2]> = std::sync::OnceLock::new();
    let both = LEVELS.get_or_init(|| {
        let t = sankasi_ui::theme::tokens();
        let build = |key: &str, dark: bool| -> Table {
            (0..=4)
                .map(|n| {
                    t["elevation"]["levels"][n.to_string()]
                        .as_array()
                        .expect("elevation level must exist")
                        .iter()
                        // BL4082: the dark look's geometry (`y_dark` / `blur_dark`, addendum 2) where the table has it; a layer with alpha 0 is dropped
                        .filter(|l| l[key].as_f64().unwrap() > 0.0)
                        .map(|l| {
                            let (y, blur) = if dark { (l.get("y_dark").unwrap_or(&l["y"]), l.get("blur_dark").unwrap_or(&l["blur"])) } else { (&l["y"], &l["blur"]) };
                            (y.as_f64().unwrap(), blur.as_f64().unwrap(), l[key].as_f64().unwrap())
                        })
                        .collect()
                })
                .collect()
        };
        [build("a", true), build("a_light", false)]
    });
    both[if dark { 0 } else { 1 }]
        .get(level as usize)
        .map(Vec::as_slice)
        .expect("elevation must be e0..e4")
}

/// Physical rectangle/radius, logical elevation scaled by `unit`. Surface
/// interiors are cut out and tint multiplies the backdrop: shadows never glow.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_for(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    rect: FRect,
    radius: f64,
    level: u32,
    dark: bool,
    unit: f64,
    tint: [u8; 3],
    strength: f64,
) {
    let base = layers_for(level, dark);
    let scaled: Vec<_>;
    let layers = if (unit - 1.0).abs() > 1e-6 {
        scaled = base
            .iter()
            .map(|&(y, blur, alpha)| (y * unit, blur * unit, alpha))
            .collect();
        scaled.as_slice()
    } else {
        base
    };
    draw_shadow(
        pixels,
        w,
        h,
        rect,
        ShadowStyle { layers, radius },
        tint,
        1,
        strength,
    );
}

/// BL3981 (design uplift plan, roadmap 1): the new elevation and material tokens in design/tokens.json. `window_catchlight` is deliberately
/// not defined (coordinator ruling: the owner rule bans gloss, glare and specular highlights).
#[cfg(test)]
mod bl3981_tests {
    use super::layers_for;

    fn layers(key: &str, a: &str) -> Vec<(f64, f64, f64)> {
        let t = sankasi_ui::theme::tokens();
        t["elevation"]["levels"][key].as_array().expect("level").iter().map(|l| (l["y"].as_f64().unwrap(), l["blur"].as_f64().unwrap(), l[a].as_f64().unwrap())).collect()
    }

    /// BL3763 (addendum 2): e2_lifted raw token has third layer at α=0; the runtime filters it but this helper reads raw.
    #[test]
    fn bl3981_e2_lifted_has_three_layers_in_dark_and_light() {
        assert_eq!(layers("2_lifted", "a"), vec![(1.0, 2.0, 0.24), (6.0, 14.0, 0.26), (16.0, 32.0, 0.0)]);
        assert_eq!(layers("2_lifted", "a_light"), vec![(1.0, 2.0, 0.22), (6.0, 14.0, 0.18), (16.0, 32.0, 0.10)]);
    }

    /// BL3763 (addendum 2): e4 dark uses y_dark/blur_dark geometry.
    #[test]
    fn bl3981_e4_ambient_is_y24_b56() {
        assert_eq!(layers_for(4, true), &[(2.0, 3.0, 0.30), (28.0, 64.0, 0.42)]);
        assert_eq!(layers_for(4, false), &[(1.0, 2.0, 0.18), (24.0, 56.0, 0.28)]);
        // e2 dark now uses addendum 2 values
        assert_eq!(layers_for(2, true), &[(1.0, 2.0, 0.22), (8.0, 20.0, 0.22)]);
    }

    #[test]
    fn bl3981_bar_material_and_no_catchlight_token() {
        let t = sankasi_ui::theme::tokens();
        let bar = &t["material"]["bar"];
        // BL4916: the bar is on the Liquid Glass class (docs/design/owner-reference/liquid-glass.md): blur 44 dark / 48 light, saturation 1.5 / 1.45, tint 0.32 / 0.38
        assert_eq!(bar["blur"]["dark"].as_f64(), Some(44.0));
        assert_eq!(bar["blur"]["light"].as_f64(), Some(48.0));
        assert_eq!(bar["saturate"]["dark"].as_f64(), Some(1.5));
        assert_eq!(bar["saturate"]["light"].as_f64(), Some(1.45));
        assert_eq!(bar["tint_alpha"]["dark"].as_f64(), Some(0.32));
        assert_eq!(bar["tint_alpha"]["light"].as_f64(), Some(0.38));
        assert!(t["material"]["window_catchlight"].is_null(), "the plan's window highlight token stays undefined: the owner rule bans glare and specular highlights");
    }
}

#[cfg(test)]
mod bl4024_tests {
    use super::*;
    use crate::windows::motion::{shadow_mask, ShadowStyle};

    /// BL3988 (done), rendered: the shadow a status popover really casts (its mask at scale 2) is the e2 shadow strengthened, not the e2 shadow.
    /// The darkest alpha under the lifted stack exceeds e2's, by about the 1.25 factor, and the same four status namespaces get it.
    #[test]
    fn bl3988_the_status_popover_shadow_mask_is_stronger_than_e2_and_the_four_menus_get_it() {
        for dark in [true, false] {
            let e2 = layers_for(2, dark);
            let lifted = layers_for_lifted(dark);
            // (BL3763, addendum 2: the lifted stack of the status popovers has a third layer the plain e2 has not)
            assert!(lifted.len() >= e2.len());
            let peak = |layers: ShadowLayers| {
                let m = shadow_mask(300, 200, ShadowStyle { layers, radius: 12.0 }, 2);
                *m.alpha.iter().max().unwrap() as f32
            };
            let (a, b) = (peak(e2), peak(lifted));
            assert!(b > a, "the lifted shadow is darker than e2 (dark={dark}): {b} vs {a}");
            assert!(b / a > 1.1 && b / a < 1.4, "about 1.25x (dark={dark}): {}", b / a);
            for ns in ["sankasi-battery-menu", "sankasi-user-menu", "sankasi-volume-menu", "sankasi-wifi-menu"] {
                let got = crate::shell::layer_shadow_for(crate::shell::ShellKind::ControlCentre, ns, dark).expect(ns);
                assert_eq!(got, lifted, "{ns} gets the lifted stack");
            }
            let cal = crate::shell::layer_shadow_for(crate::shell::ShellKind::ControlCentre, "sankasi-calendar", dark).unwrap();
            assert_eq!(cal, e2, "the calendar stays on plain e2");
        }
    }
}
