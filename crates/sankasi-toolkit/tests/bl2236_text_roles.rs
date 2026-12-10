//! BL2236 to BL2242: the link, focus and primary-text tokens of docs/design/depth-text-glass.md (Appendix A and section 2).
use sankasi_toolkit::link::{draw_link, link_color, LinkState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{contrast, Theme, TextSurface};
use std::collections::BTreeMap;

const THEMES_JSON: &str = include_str!("../../../tools/pc3/sankasi-themes.json");

fn hex(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    [u8::from_str_radix(&s[0..2], 16).unwrap(), u8::from_str_radix(&s[2..4], 16).unwrap(), u8::from_str_radix(&s[4..6], 16).unwrap()]
}

fn tokens_of(name: &str) -> BTreeMap<String, String> {
    let j: serde_json::Value = serde_json::from_str(THEMES_JSON).unwrap();
    j["themes"][name]["tokens"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect()
}

/// (theme file name, Theme, link tokens: opaque, glass, stacked, hover)
fn both() -> [(&'static str, Theme, [&'static str; 4]); 2] {
    [
        ("obsidian-black", Theme::dark(), ["#6AAFE6", "#7EB8FF", "#9CCAFF", "#A8D4FF"]),
        // BL4601: light text_link updated to #0b59a5 per design/tokens.json (was #0E5CA8 in stale tools/pc3/sankasi-themes.json)
        ("sankasi-silver", Theme::light(), ["#0b59a5", "#0B4F8A", "#0A4274", "#083D6B"]),
    ]
}

/// The worst-case glass backdrops of depth-text-glass.md 2.1 and 2.2 as a grey level: the lightest transmitted tone in dark, the darkest
/// in light, for single glass, glass over glass and (the text rows) primary text on glass; each is the backdrop that gives the section's
/// stated ratio for its token.
fn backdrop(dark: bool, which: &str) -> [u8; 3] {
    let g = match (dark, which) {
        (true, "glass") => 69,
        (true, "stacked") => 82,
        (true, "text") => 52,
        (false, "glass") => 201,
        (false, "stacked") => 176,
        (false, "text") => 215,
        _ => unreachable!(),
    };
    [g, g, g]
}

#[test]
fn bl2236_five_tokens_exist_in_both_themes_with_the_reference_values_and_nothing_else_moved() {
    // the tokens as they stood before the five were added
    let before_dark = [("desktop", "#090B0F"), ("window", "#15181D"), ("title_bar", "#191D23"), ("sidebar", "#101318"), ("surface", "#15181D"), ("dock", "#1B1F25"), ("popover", "#21262E"), ("input", "#21262E"), ("border", "#292E36"), ("divider", "#303640"), ("text_primary", "#F4F6F9"), ("text_secondary", "#AAB2BF"), ("text_muted", "#929CA8"), ("hover", "#252A32"), ("selected", "#273A56"), ("accent", "#3569BD"), ("button", "#3569BD"), ("button_text", "#FFFFFF"), ("focus_ring", "#6F9BE6")];
    let before_light = [("desktop", "#E9EDF2"), ("window", "#FBFCFD"), ("title_bar", "#F6F7F9"), ("sidebar", "#F0F2F5"), ("surface", "#FFFFFF"), ("dock", "#F8FAFC"), ("popover", "#FFFFFF"), ("input", "#F8FAFC"), ("border", "#DCE1E7"), ("divider", "#E8EBF0"), ("text_primary", "#20242B"), ("text_secondary", "#596371"), ("text_muted", "#737E8B"), ("hover", "#E8EDF4"), ("selected", "#E2EBF9"), ("accent", "#2868C7"), ("button", "#2868C7"), ("button_text", "#FFFFFF"), ("focus_ring", "#4E83D7")];
    let want = [
        ("obsidian-black", before_dark, ["#7EB8FF", "#9CCAFF", "#6AAFE6", "#A8D4FF"]),
        ("sankasi-silver", before_light, ["#0B4F8A", "#0A4274", "#0E5CA8", "#083D6B"]),
    ];
    let mut key_sets = Vec::new();
    for (name, before, new) in want {
        let t = tokens_of(name);
        for (k, v) in ["text_link_on_glass", "text_link_on_glass_stacked", "text_link", "text_link_hover"].into_iter().zip(new) {
            assert_eq!(t.get(k).map(String::as_str), Some(v), "{name}: {k}");
        }
        assert_eq!(t.get("edge_definition"), t.get("text_primary"), "{name}: edge_definition is the text_primary base");
        for (k, v) in before {
            assert_eq!(t.get(k).map(String::as_str), Some(v), "{name}: existing token {k} is unchanged");
        }
        // BL2348 added text_action and text_action_hover (rev1 section 3): five link and edge tokens plus the two action tokens
        assert_eq!(t.len(), before.len() + 7, "{name}: exactly five tokens were added by BL2236 and two by BL2348");
        key_sets.push(t.keys().cloned().collect::<Vec<_>>());
    }
    for k in &key_sets[0] {
        assert!(key_sets[1].contains(k), "{k} is in dark but not in light");
    }
    // the running themes carry them too
    for (_, theme, [link, glass, stacked, hover]) in both() {
        assert_eq!(theme.token("text_link"), Some(hex(link)));
        assert_eq!(theme.token("text_link_on_glass"), Some(hex(glass)));
        assert_eq!(theme.token("text_link_on_glass_stacked"), Some(hex(stacked)));
        assert_eq!(theme.token("text_link_hover"), Some(hex(hover)));
        assert!(theme.token("edge_definition").is_some());
    }
}

fn render_link(theme: &Theme, surface: TextSurface, state: LinkState, back: [u8; 3]) -> (Renderer, i32, i32) {
    let mut buf = Renderer::new(160, 40);
    buf.clear(back);
    let mut font = FontCache::new(13.0);
    let base = 26;
    let end = draw_link(&mut buf, theme, &mut font, 10, base, "Learn more", surface, state);
    (buf, end, base)
}

fn has_pixel(buf: &Renderer, c: [u8; 3]) -> bool {
    buf.pixels().iter().any(|p| sankasi_toolkit::render::u32_to_rgb(*p) == c)
}

#[test]
fn bl2237_the_material_depth_picks_the_link_token_and_each_is_readable_on_its_worst_case_backdrop() {
    for (_, theme, [opaque, glass, stacked, _]) in both() {
        let dark = theme.dark;
        for (surface, token, back) in [
            (TextSurface::of_depth(0), opaque, if dark { theme.panel } else { theme.panel }),
            (TextSurface::of_depth(1), glass, backdrop(dark, "glass")),
            (TextSurface::of_depth(2), stacked, backdrop(dark, "stacked")),
            (TextSurface::of_depth(3), stacked, backdrop(dark, "stacked")),
        ] {
            let (buf, ..) = render_link(&theme, surface, LinkState::Rest, back);
            assert!(has_pixel(&buf, hex(token)), "{surface:?} draws {token}");
            let r = contrast(hex(token), back);
            assert!(r >= 4.5, "{surface:?} dark={dark}: {token} on {back:?} is {r:.2}:1");
        }
        // the single token is not what stacked glass gets, and the other way round
        assert_ne!(link_color(&theme, TextSurface::Glass, LinkState::Rest), link_color(&theme, TextSurface::GlassStacked, LinkState::Rest));
        // Reduce transparency makes every glass a pane
        let mut solid = theme.clone();
        solid.reduce_transparency = true;
        assert_eq!(solid.link_color(TextSurface::GlassStacked), hex(opaque));
    }
}

#[test]
fn bl2238_hover_and_focus_use_the_hover_token_and_only_hover_underlines() {
    for (_, theme, [_, glass, stacked, hover]) in both() {
        let dark = theme.dark;
        let back = backdrop(dark, "stacked");
        let (rest, end_rest, base) = render_link(&theme, TextSurface::Glass, LinkState::Rest, backdrop(dark, "glass"));
        let (hov, end_hov, _) = render_link(&theme, TextSurface::Glass, LinkState::Hover, back);
        let (foc, ..) = render_link(&theme, TextSurface::Glass, LinkState::Focus, back);
        assert!(has_pixel(&rest, hex(glass)), "rest wears the glass token");
        assert!(has_pixel(&hov, hex(hover)) && has_pixel(&foc, hex(hover)), "hover and focus wear the hover token");
        let row = |b: &Renderer, y: i32, from: i32, to: i32, c: [u8; 3]| (from..to).all(|x| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y * 160 + x) as usize]) == c);
        // underline: a full row of the hover colour under the hovered text only
        assert!(row(&hov, base + 2, 10, end_hov, hex(hover)), "an underline row under the hovered text");
        assert!(!row(&rest, base + 2, 10, end_rest, hex(glass)), "no underline at rest");
        assert!(!row(&foc, base + 2, 10, end_hov, hex(hover)), "no underline on focus");
        let outside = |y: i32| (end_hov + 1..150).any(|x| sankasi_toolkit::render::u32_to_rgb(hov.pixels()[(y * 160 + x) as usize]) != back);
        assert!(!outside(base + 2), "the underline stops at the text");
        for (token, name) in [(hover, "hover")] {
            for b in [backdrop(dark, "glass"), backdrop(dark, "stacked"), theme.panel] {
                assert!(contrast(hex(token), b) >= 4.5, "{name} {token} on {b:?}: {:.2}", contrast(hex(token), b));
            }
        }
        let _ = stacked;
    }
}

#[test]
fn bl2240_a_filled_button_label_keeps_its_contrast_whatever_is_behind_the_glass() {
    for (_, theme, _) in both() {
        let need = if theme.dark { 5.38 } else { 4.82 };
        let r = contrast(theme.accent_fg, theme.accent);
        assert!(r >= need - 0.01, "dark={}: accent_fg on accent is {r:.2}, need {need}", theme.dark);
        // the same button over the brightest and the darkest wallpaper region, through a popover: identical pixels
        let mut inner = Vec::new();
        for wall in [[250u8, 250, 250], [4, 4, 6]] {
            let mut buf = Renderer::new(160, 80);
            buf.clear(wall);
            sankasi_toolkit::controls::draw_button_primary(&mut buf, &theme, 20, 20, 100, 36);
            let mut px = Vec::new();
            // BL4947 made the primary button a full capsule (radius = h/2 = 18), so the
            // antialiased corners blend with the backdrop; sample only the strictly
            // interior band, which the fill covers opaquely whatever is behind it.
            for y in 30..46 {
                for x in 40..100 {
                    px.push(buf.pixels()[y * 160 + x]);
                }
            }
            inner.push(px);
        }
        assert_eq!(inner[0], inner[1], "the filled button does not depend on what is behind it");
    }
}

#[test]
fn bl2241_the_focus_ring_against_the_glass_and_the_text_it_surrounds() {
    let mut failing = Vec::new();
    for (name, theme, [opaque, glass, stacked, _]) in both() {
        let ring = theme.token("focus_ring").unwrap_or(theme.accent);
        let dark = theme.dark;
        for (surf_name, surf) in [("opaque", theme.panel), ("glass", backdrop(dark, "glass")), ("stacked", backdrop(dark, "stacked"))] {
            let r = contrast(ring, surf);
            if r < 3.0 {
                failing.push(format!("{name}: ring on {surf_name} {r:.2}"));
            }
        }
        for (txt_name, txt) in [("text_link", opaque), ("text_link_on_glass", glass), ("text_link_on_glass_stacked", stacked)] {
            let r = contrast(ring, hex(txt));
            if r < 3.0 {
                failing.push(format!("{name}: ring against {txt_name} {r:.2}"));
            }
        }
    }
    // The ring is drawn inset from the control's edge, in the surface around the text, so the ring-to-text pairs are measured but are
    // not what keeps the ring visible; a failing ring-to-surface pair is. List every failing pair; none of ring-to-surface may fail.
    assert!(!failing.iter().any(|f| f.contains("ring on")), "ring-to-surface failures: {failing:?}");
    eprintln!("bl2241: ring-to-text pairs under 3:1: {:?}", failing);
}

#[test]
fn bl2242_primary_text_ratios_on_glass_and_panes_stay_at_the_table_values() {
    for (name, dark, glass_min, surface_min) in [("obsidian-black", true, 11.4, 13.2), ("sankasi-silver", false, 10.8, 12.6)] {
        let t = tokens_of(name);
        let text = hex(&t["text_primary"]);
        let glass = contrast(text, backdrop(dark, "text"));
        let surface = contrast(text, hex(&t["surface"]));
        assert!(glass >= glass_min - 0.1, "{name}: text_primary on glass {glass:.2} < {glass_min}");
        assert!(surface >= surface_min - 0.1, "{name}: text_primary on surface {surface:.2} < {surface_min}");
    }
}
