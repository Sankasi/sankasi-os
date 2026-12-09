//! BL2226: the canonical elevation scale (docs/design/depth-text-glass.md section 1.1): e0 none; e1..e4 a contact layer and an
//! ambient layer, the alphas of the dark look and of the light look, multipliers on the theme shadow token, never #000000.
use super::{elevation_layers_for, ShadowLayers};

/// (level, dark layers, light layers), each layer (y, blur, alpha), exactly as the design team's table gives them.
/// BL3763 (addendum 2): dark geometry uses y_dark/blur_dark; light unchanged.
const TABLE: [(u32, [(f64, f64, f64); 2], [(f64, f64, f64); 2]); 4] = [
    (1, [(1.0, 2.0, 0.18), (4.0, 12.0, 0.16)], [(1.0, 2.0, 0.10), (2.0, 6.0, 0.08)]),
    (2, [(1.0, 2.0, 0.22), (8.0, 20.0, 0.22)], [(1.0, 2.0, 0.22), (6.0, 14.0, 0.18)]),
    (3, [(1.0, 2.0, 0.26), (14.0, 32.0, 0.30)], [(1.0, 2.0, 0.16), (14.0, 28.0, 0.22)]),
    (4, [(2.0, 3.0, 0.30), (28.0, 64.0, 0.42)], [(1.0, 2.0, 0.18), (24.0, 56.0, 0.28)]),
];

#[test]
fn bl2226_the_compositor_table_holds_every_layer_pair_for_dark_and_light_exactly() {
    assert!(elevation_layers_for(0, true).is_empty() && elevation_layers_for(0, false).is_empty(), "e0 draws nothing");
    for (level, dark, light) in TABLE {
        assert_eq!(elevation_layers_for(level, true), &dark[..], "e{level} dark");
        assert_eq!(elevation_layers_for(level, false), &light[..], "e{level} light");
        // spread 0 and two layers: a tight contact shadow (y 1, blur 2) and a wide ambient one
        let l: ShadowLayers = elevation_layers_for(level, true);
        assert_eq!(l.len(), 2);
        assert!(l[0].1 < l[1].1 && l[0].0 < l[1].0, "e{level}: contact first, ambient second");
    }
}

#[test]
fn bl2226_the_light_look_is_lighter_than_the_dark_one_at_every_level() {
    for (level, dark, light) in TABLE {
        for i in 0..2 {
            // BL3763 (addendum 2): e2 contact α is equal in both looks (0.22); all others are strictly lighter.
            if level == 2 && i == 0 {
                assert!((light[i].2 - dark[i].2).abs() < 0.001, "e2 layer 0: light == dark (both 0.22)");
            } else {
                assert!(light[i].2 < dark[i].2, "e{level} layer {i}: light {} < dark {}", light[i].2, dark[i].2);
            }
        }
    }
}

#[test]
fn bl2226_the_toolkit_consumer_reads_the_same_table() {
    for (level, dark, light) in TABLE {
        for (is_dark, want) in [(true, dark), (false, light)] {
            let got = sankasi_ui::theme::elevation_layers_for(level, is_dark).unwrap();
            let got: Vec<(f64, f64, f64)> = got.iter().map(|l| (l.y as f64, l.blur as f64, (l.a as f64 * 100.0).round() / 100.0)).collect();
            assert_eq!(got, want.to_vec(), "sankasi_ui e{level} dark={is_dark}");
        }
    }
    assert!(sankasi_ui::theme::elevation_layers_for(0, true).unwrap().is_empty());
}

fn walk(v: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>) {
    match v {
        serde_json::Value::Object(o) => {
            for (k, x) in o {
                if k == "color" && path.contains("/shadow/") && (path.starts_with("/theme/") || path.starts_with("/directions/")) {
                    if let Some(s) = x.as_str() {
                        out.push((path.to_string(), s.to_string()));
                    }
                }
                if k == "shadow_tint" && x.is_string() && path.starts_with("/theme/") {
                    out.push((format!("{path}/{k}"), x.as_str().unwrap().to_string()));
                }
                walk(x, &format!("{path}/{k}"), out);
            }
        }
        serde_json::Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| walk(x, &format!("{path}/{i}"), out)),
        _ => {}
    }
}

#[test]
fn bl2226_no_shadow_layer_colour_is_pure_black() {
    let mut colours = vec![];
    walk(sankasi_ui::theme::tokens(), "", &mut colours);
    assert!(colours.len() > 200, "the token walk found the layer colours ({})", colours.len());
    for (path, c) in colours {
        assert!(!c.eq_ignore_ascii_case("#000000") && !c.eq_ignore_ascii_case("#000"), "{path} is {c}: a shadow tints, it is never black");
    }
}

#[test]
fn bl2226_every_per_theme_shadow_follows_the_scale_in_its_own_look() {
    let t = sankasi_ui::theme::tokens();
    for (name, th) in t["theme"].as_object().unwrap() {
        let dark = sankasi_ui::theme::theme_is_dark(name);
        for (level, d, l) in TABLE {
            let want = if dark { d } else { l };
            let got: Vec<(f64, f64, f64)> = th["shadow"][level.to_string()]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| (x["y"].as_f64().unwrap(), x["blur"].as_f64().unwrap(), x["a"].as_f64().unwrap()))
                .collect();
            assert_eq!(got, want.to_vec(), "{name} e{level}");
        }
    }
}

/// The BL1686 (windows) and BL1687 (popovers, bar, launcher) stacks and the constants that carried them are gone from the source.
#[test]
fn bl2226_the_bl1686_and_bl1687_values_are_gone_from_the_source() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    // built from parts so this file does not contain them
    let triple = |y: &str, b: &str, a: &str| format!("({y},{b},{a})");
    let forbidden = [
        triple("32.0", "64.0", "0.30"),
        triple("40.0", "80.0", "0.32"),
        triple("5.0", "12.0", "0.24"),
        triple("16.0", "32.0", "0.22"),
        triple("16.0", "32.0", "0.30"),
        triple("12.0", "24.0", "0.24"),
        ["light_alpha", "_scale"].concat(),
        // BL2347: the BL2226 compatibility wrappers are gone with their callers
        ["ELEVATION", "_E2"].concat(),
        ["ELEVATION", "_E3"].concat(),
        ["TOP_BAR", "_SHADOW"].concat(),
        ["elevation_layers", "("].concat(),
        ["layer_shadow", "("].concat(),
        ["contact_and_ambient", "("].concat(),
        ["shadow_rr", "("].concat(),
        ["#[deprec", "ated(note=\"usethelook-aware"].concat(),
    ];
    let this = std::path::Path::new(file!()).file_name().unwrap().to_owned();
    let mut hits = vec![];
    let mut stack: Vec<std::path::PathBuf> = ["compositor/src", "compositor/tests", "crates", "shell", "apps"].iter().map(|d| root.join(d)).collect();
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name();
            if path.is_dir() {
                if name != "target" && name != ".git" {
                    stack.push(path);
                }
            } else if path.extension().map_or(false, |x| x == "rs") && name != this {
                let text: String = std::fs::read_to_string(&path).unwrap_or_default().split_whitespace().collect();
                for f in &forbidden {
                    if text.contains(f.as_str()) {
                        hits.push(format!("{} has {f}", path.display()));
                    }
                }
            }
        }
    }
    assert!(hits.is_empty(), "BL2226 supersedes the BL1686/BL1687 values: {hits:#?}");
}

/// BL1228: elevation shadows are readable soft contact + ambient, not flat.
/// Renders a menu (e2) shadow onto a uniform backdrop, samples luminance at
/// 2, 6, 14 and 40 px below the surface edge, and asserts graduated darkening
/// consistent with the two-layer spec (contact tight, ambient wide). A flat
/// single-layer shadow would show uniform darkening or a hard edge; the real
/// two-layer profile shows strong darkening near the edge that falls off
/// smoothly into the ambient tail.
#[test]
fn bl1228_menu_shadow_shows_graduated_contact_and_ambient_darkening() {
    use crate::windows::motion::{draw_shadow, FRect, ShadowStyle};

    let (w, h) = (400u32, 300u32);
    let bg: [u8; 3] = [170, 176, 184]; // mid-grey backdrop
    let tint: [u8; 3] = [8, 10, 14]; // dark shadow tint
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for px in pixels.chunks_exact_mut(4) {
        px[0] = bg[2];
        px[1] = bg[1];
        px[2] = bg[0];
        px[3] = 255;
    }

    // Draw an e2 menu shadow: a 200x120 rect centred in the buffer.
    let rect = FRect { x: 100.0, y: 60.0, w: 200.0, h: 120.0 };
    let layers = elevation_layers_for(2, true);
    assert_eq!(layers.len(), 2, "BL1228: e2 must have exactly 2 layers (contact + ambient)");
    draw_shadow(
        &mut pixels,
        w,
        h,
        rect,
        ShadowStyle { layers, radius: 10.0 },
        tint,
        1,
        1.0,
    );

    // Sample luminance at offsets below the bottom edge of the rect.
    // The bottom edge is at y = 60 + 120 = 180.
    let sample_y = |offset: i32| -> u8 {
        let y = (180 + offset) as u32;
        let x = (rect.x as u32) + (rect.w as u32) / 2; // centre horizontally
        if y >= h || x >= w {
            return bg[1]; // out of bounds = backdrop
        }
        let i = ((y * w + x) * 4) as usize;
        pixels[i + 1] // green channel as luminance proxy
    };

    let lum_2 = sample_y(2);
    let lum_6 = sample_y(6);
    let lum_14 = sample_y(14);
    let lum_40 = sample_y(40);

    // Contact layer (blur 2, alpha 0.36) produces strong darkening at 2 px.
    assert!(
        lum_2 < bg[1],
        "BL1228: shadow must darken at 2 px below edge (got {}, bg {})",
        lum_2,
        bg[1]
    );

    // Graduated falloff: darkening decreases with distance (not flat).
    // The contact layer fades by ~6 px; the ambient layer (blur 14) extends further.
    let drop_2 = bg[1] as i32 - lum_2 as i32;
    let drop_6 = bg[1] as i32 - lum_6 as i32;
    let drop_14 = bg[1] as i32 - lum_14 as i32;
    let drop_40 = bg[1] as i32 - lum_40 as i32;

    assert!(
        drop_2 > drop_6,
        "BL1228: contact shadow must be stronger at 2 px than 6 px (drops: {} vs {})",
        drop_2,
        drop_6
    );
    assert!(
        drop_6 > drop_14,
        "BL1228: shadow must continue falling off from 6 to 14 px (drops: {} vs {})",
        drop_6,
        drop_14
    );

    // Ambient tail: still measurable darkening at 14 px (ambient blur 14 reaches here),
    // but nearly gone by 40 px (ambient blur 14 has faded).
    assert!(
        drop_14 > 0,
        "BL1228: ambient shadow must still darken at 14 px (drop={})",
        drop_14
    );
    assert!(
        drop_14 > drop_40,
        "BL1228: ambient tail must fade between 14 and 40 px (drops: {} vs {})",
        drop_14,
        drop_40
    );

    // No halo: luminance at 40 px must be close to backdrop (within 8 levels).
    assert!(
        drop_40 <= 8,
        "BL1228: no halo - luminance at 40 px must be near backdrop (drop={}, max 8)",
        drop_40
    );
}
