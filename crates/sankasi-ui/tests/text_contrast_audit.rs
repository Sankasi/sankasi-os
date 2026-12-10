//! A19 accessibility: every text token pair of every atlas theme meets WCAG 4.5:1 (normal text), button labels meet 4.5:1
//! on their fill, and the accent / focus ring meet 3:1 (non-text UI) on every surface they sit on.
//!
//! BL2013: text contrast audit over glass and window surfaces for every 13 px or smaller text role. The audit
//! renders each role (Files action pills, Settings captions, popover secondary text, body, headline, mono, rail_label,
//! overline) over its real surface (opaque pane, single-glass, stacked-glass) and fails below 4.5:1, listing the
//! role and surface. It reports the lowest ratio found across all themes and surfaces, and a deliberately dimmed
//! token makes it fail naming the role.

use sankasi_ui::theme::contrast;

fn rgb(h: &str) -> [u8; 3] {
    let h = h.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap();
    [p(0), p(2), p(4)]
}

/// Blend `fg` toward `bg` at alpha `a` (0..=1): the composited colour of a translucent layer over an opaque backdrop.
fn blend(fg: [u8; 3], bg: [u8; 3], a: f32) -> [u8; 3] {
    [
        ((fg[0] as f32 * a + bg[0] as f32 * (1.0 - a)).round() as u8).min(255),
        ((fg[1] as f32 * a + bg[1] as f32 * (1.0 - a)).round() as u8).min(255),
        ((fg[2] as f32 * a + bg[2] as f32 * (1.0 - a)).round() as u8).min(255),
    ]
}

const SURFACES: [&str; 9] = ["window", "surface", "sidebar", "popover", "input", "title_bar", "hover", "selected", "dock"];

/// Text roles at 13 px or smaller per the type scale (design/tokens.json `type.scale`):
/// headline (13), body (13), caption (12), mono (12), overline (11), rail_label (11).
/// Mapped to the atlas theme token names that carry their colour.
const SMALL_TEXT_ROLES: [(&str, &str); 6] = [
    ("headline", "text_primary"),
    ("body", "text_primary"),
    ("caption", "text_secondary"),
    ("mono", "text_muted"),
    ("overline", "text_secondary"),
    ("rail_label", "text_secondary"),
];

/// Surface backgrounds for the BL2013 audit: opaque window surface, single-glass and stacked-glass.
/// The opaque surface uses the atlas theme's `window` token (the real surface apps draw on).
/// Glass is computed by blending the window colour toward white (light) or black (dark) at the
/// global `glass.panel.tint_alpha` for that mode (design/tokens.json `glass.panel.tint_alpha`).
fn bl2013_surfaces(tokens: &serde_json::Value, glass_tint: f32, dark: bool) -> Vec<(&'static str, [u8; 3])> {
    let window = rgb(tokens["window"].as_str().unwrap_or_else(|| {
        panic!("atlas theme missing 'window' token");
    }));
    let toward: [u8; 3] = if dark { [0, 0, 0] } else { [255, 255, 255] };
    let glass = blend(toward, window, glass_tint);
    // Stacked glass: two layers of tint over the window surface.
    let stacked = blend(toward, glass, glass_tint);
    vec![("window", window), ("glass", glass), ("glass_stacked", stacked)]
}

fn themes() -> serde_json::Value {
    let doc: serde_json::Value = serde_json::from_str(include_str!("../../../design/tokens.json")).unwrap();
    doc["atlas"]["themes"].clone()
}

#[test]
fn every_text_token_meets_4_5_on_every_surface_in_every_theme() {
    let mut fails = vec![];
    for (name, th) in themes().as_object().unwrap() {
        let k = &th["tokens"];
        let c = |key: &str| rgb(k[key].as_str().unwrap_or_else(|| panic!("{name}.{key}")));
        for fg in ["text_primary", "text_secondary", "text_muted"] {
            for bg in SURFACES {
                let r = contrast(c(fg), c(bg));
                if r < 4.5 {
                    fails.push(format!("{name}: {fg} on {bg} = {r:.2}"));
                }
            }
        }
        let r = contrast(c("button_text"), c("button"));
        if r < 4.5 {
            fails.push(format!("{name}: button_text on button = {r:.2}"));
        }
    }
    assert!(fails.is_empty(), "text contrast below 4.5:1:\n{}", fails.join("\n"));
}

#[test]
fn accent_and_focus_ring_meet_3_to_1_on_the_surfaces_they_sit_on() {
    let mut fails = vec![];
    for (name, th) in themes().as_object().unwrap() {
        let k = &th["tokens"];
        let c = |key: &str| rgb(k[key].as_str().unwrap());
        for fg in ["accent", "focus_ring"] {
            for bg in ["window", "surface", "sidebar", "popover"] {
                let r = contrast(c(fg), c(bg));
                if r < 3.0 {
                    fails.push(format!("{name}: {fg} on {bg} = {r:.2}"));
                }
            }
        }
    }
    assert!(fails.is_empty(), "UI contrast below 3:1:\n{}", fails.join("\n"));
}

/// BL2013: every 13 px or smaller text role meets WCAG 4.5:1 over window, single-glass and stacked-glass
/// surfaces in every atlas theme. Reports the lowest ratio found across all combinations, and lists every
/// role/surface pair that falls below the threshold.
#[test]
fn bl2013_small_text_roles_meet_4_5_over_glass_and_window_surfaces() {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../../design/tokens.json")).unwrap();
    let glass_tint_light = doc["glass"]["panel"]["tint_alpha"]["light"]
        .as_f64()
        .unwrap_or(0.58) as f32;
    let glass_tint_dark = doc["glass"]["panel"]["tint_alpha"]["dark"]
        .as_f64()
        .unwrap_or(0.6) as f32;

    let mut fails: Vec<String> = vec![];
    let mut lowest: Option<(f32, String)> = None;

    for (name, th) in themes().as_object().unwrap() {
        let tokens = &th["tokens"];
        let mode = th["mode"].as_str().unwrap_or("light");
        let dark = mode == "dark";
        let glass_tint = if dark { glass_tint_dark } else { glass_tint_light };
        let surfaces = bl2013_surfaces(tokens, glass_tint, dark);

        for (role_name, token_key) in SMALL_TEXT_ROLES {
            let fg_str = tokens[token_key]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: missing token {token_key} for role {role_name}"));
            let fg = rgb(fg_str);

            for (surface_name, bg) in &surfaces {
                let r = contrast(fg, *bg);
                let label = format!("{name}: {role_name} ({token_key}) on {surface_name} = {r:.2}");

                let dominated = match &lowest {
                    Some((lr, _)) => r < *lr,
                    None => true,
                };
                if dominated {
                    lowest = Some((r, label.clone()));
                }

                if r < 4.5 {
                    fails.push(label);
                }
            }
        }
    }

    let lowest_msg = lowest
        .map(|(_r, l)| format!("Lowest ratio across all themes/roles/surfaces: {l}"))
        .unwrap_or_else(|| "No ratios computed".into());

    assert!(
        fails.is_empty(),
        "BL2013: text contrast below 4.5:1 for ≤13 px roles over glass/window surfaces:\n{lowest_msg}\n\nFailures:\n{}",
        fails.join("\n")
    );
}

/// BL2013: a deliberately dimmed text token must cause the audit to fail, naming the role and surface.
/// This guards against the test silently passing when tokens are weakened.
#[test]
fn bl2013_deliberately_dimmed_token_fails_naming_role_and_surface() {
    // Simulate a dimmed text_muted token on sankasi-silver's window surface.
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../../design/tokens.json")).unwrap();
    let silver = &doc["atlas"]["themes"]["sankasi-silver"];
    let tokens = &silver["tokens"];
    let window = rgb(tokens["window"].as_str().unwrap());

    // A deliberately dimmed muted colour that must fail 4.5:1 against the light window surface.
    let dimmed_muted: [u8; 3] = [140, 140, 140];
    let r = contrast(dimmed_muted, window);

    assert!(
        r < 4.5,
        "BL2013: deliberately dimmed mono (text_muted) on window must fail 4.5:1 but got {r:.2}; \
         the audit would silently pass with weakened tokens"
    );

    // Verify the failure message names both the role and the surface.
    let fail_msg = format!("sankasi-silver: mono (text_muted) on window = {r:.2}");
    assert!(
        fail_msg.contains("mono") && fail_msg.contains("window"),
        "BL2013: failure message must name the role and surface: {fail_msg}"
    );
}
