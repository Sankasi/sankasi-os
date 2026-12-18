use super::*;
use crate::render::unpack;

/// The toolkit's public painters, from its sources: `module::function`, and the widgets structs.
fn painters() -> Vec<String> {
    let mut all = Vec::new();
    for (module, src) in [
        ("controls", include_str!("controls.rs")),
        ("controls_kit", include_str!("controls_kit.rs")),
        ("controls_skia", include_str!("controls_skia.rs")),
        ("interaction", include_str!("interaction.rs")),
        ("link", include_str!("link.rs")),
    ] {
        for l in src.lines() {
            if let Some(rest) = l.strip_prefix("pub fn draw_") {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                all.push(format!("{module}::draw_{name}"));
            }
        }
    }
    for l in include_str!("widgets.rs").lines() {
        if let Some(rest) = l.strip_prefix("pub struct ") {
            all.push(format!("widgets::{}", rest.chars().take_while(|c| c.is_alphanumeric()).collect::<String>()));
        }
    }
    all
}

#[test]
fn bl10031_every_shared_painter_has_a_gallery_entry() {
    let shown: Vec<&str> = ENTRIES.iter().flat_map(|e| e.paints.iter().copied()).collect();
    let left_out: Vec<&str> = NOT_CONTROLS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
    let all = painters();
    assert!(all.len() > 60, "the sources were read: {}", all.len());
    let missing: Vec<&String> = all.iter().filter(|p| !shown.contains(&p.as_str()) && !left_out.contains(&p.as_str())).collect();
    assert!(missing.is_empty(), "new shared controls need a row in gallery::ENTRIES: {missing:?}");
    for p in shown.iter().chain(&left_out) {
        assert!(all.iter().any(|a| a == p), "{p} is gone from the toolkit: take it out of the gallery");
    }
    // a row really calls what it says it shows
    let src = include_str!("gallery.rs");
    for p in shown {
        let name = p.split("::").last().unwrap();
        assert!(src.contains(&format!("{name}(")), "no row calls {p}");
    }
}

/// One cell of `e` alone on a page 400 x 120, its left edge at 100 and its top at 20.
fn cell(g: &mut Gallery, dark: bool, e: &Entry, look: Look, w: i32) -> Vec<[u8; 3]> {
    let theme = if dark { g.dark.clone() } else { g.light.clone() };
    let mut buf = Renderer::new(400, 120);
    buf.clear(theme.bg);
    (e.paint)(&mut Cell { buf: &mut buf, theme: &theme, font: &mut g.font, look, x: 100, y: 20, w, h: e.h });
    buf.pixels().iter().map(|p| unpack(*p)).collect()
}

#[test]
fn bl10031_every_row_draws_in_each_state_and_theme_inside_its_cell() {
    let mut g = Gallery::new(View::Both);
    for e in ENTRIES {
        for dark in [true, false] {
            let bg = if dark { g.dark.bg } else { g.light.bg };
            for (look, name) in LOOKS {
                let px = cell(&mut g, dark, e, look, CELL_MIN - 14);
                let ink: Vec<(i32, i32)> = (0..px.len() as i32).filter(|i| px[*i as usize] != bg).map(|i| (i % 400, i / 400)).collect();
                assert!(ink.len() > 20, "{} {name} dark={dark} draws nothing", e.name);
                // the ring and the knob's halo may reach 7 px into the gap between two cells
                assert!(ink.iter().all(|p| p.0 >= 93 && p.0 < 100 + CELL_MIN - 14 + 7 && p.1 >= 20 - 1 && p.1 < 20 + e.h + 1), "{} {name} dark={dark} leaves its cell", e.name);
            }
        }
    }
}

#[test]
fn bl10031_focus_and_disabled_look_different_from_normal() {
    let mut g = Gallery::new(View::Both);
    // a scrollbar, a keycap, a heading, a progress bar, a spinner and the sidebar capsule have no focus ring of their own
    let no_focus = ["Scrollbar", "Keycap", "Section and group", "Progress bar", "Spinner", "Sidebar selection"];
    for e in ENTRIES {
        for dark in [true, false] {
            let normal = cell(&mut g, dark, e, Look::Normal, 100);
            assert_ne!(normal, cell(&mut g, dark, e, Look::Disabled, 100), "{} dark={dark}: disabled", e.name);
            if !no_focus.contains(&e.name) {
                assert_ne!(normal, cell(&mut g, dark, e, Look::Focused, 100), "{} dark={dark}: focused", e.name);
            }
        }
    }
}

#[test]
fn bl10031_the_buttons_answer_the_pointer_in_the_gallery_as_in_an_app() {
    let mut g = Gallery::new(View::Both);
    for e in ENTRIES.iter().filter(|e| e.name.ends_with("button") && e.name != "Pop-up button" && e.name != "Radio button") {
        for dark in [true, false] {
            let [normal, hover, pressed] = [Look::Normal, Look::Hover, Look::Pressed].map(|l| cell(&mut g, dark, e, l, 100));
            assert_ne!(normal, hover, "{} dark={dark}: hover", e.name);
            assert_ne!(normal, pressed, "{} dark={dark}: pressed", e.name);
        }
    }
}

#[test]
fn bl10031_the_page_fits_the_tour_screen_and_shows_both_themes_side_by_side() {
    // the content of a maximised window on a 1280 x 800 screen (2560 x 1600 at 2x): 1280 x 716 under the bar and the title bar
    let g = Gallery::new(View::Dark);
    let (blocks, h) = g.layout(1280);
    assert_eq!(blocks.len(), 2, "two columns of rows");
    assert_eq!((blocks[0].entries.start, blocks[0].entries.end, blocks[1].entries.end), (0, blocks[1].entries.start, ENTRIES.len()));
    assert!(blocks.iter().all(|b| b.dark));
    assert!(h + HEADER_H <= 716, "every row is on the capture: {h}");
    let mut g = Gallery::new(View::Both);
    let at = |g: &Gallery, w: i32| g.layout(w).0.iter().map(|b| (b.dark, b.x, b.y, b.entries.len())).collect::<Vec<_>>();
    assert_eq!(at(&g, 1280), [(true, 0, 0, ENTRIES.len()), (false, 640, 0, ENTRIES.len())]);
    let one = g.layout(1280).1;
    assert_eq!(at(&g, 900), [(true, 0, 0, ENTRIES.len()), (false, 0, one, ENTRIES.len())], "no room for two: one under the other");
    let h = g.layout(1400).1;
    g.scroll_by(i32::MAX / 2, 1400, 700);
    assert_eq!(g.scroll, h - (700 - HEADER_H), "the last row can be reached");
    let r = Gallery::view_rect(1400);
    assert!(g.press((r.0 + r.2 - 5) as f64, (r.1 + 5) as f64, 1400));
    assert_eq!((g.view, g.scroll), (View::Light, 0));
}

#[test]
fn bl10031_the_pages_are_painted_in_their_themes() {
    for (view, left, right) in [(View::Both, true, false), (View::Dark, true, true), (View::Light, false, false)] {
        let mut g = Gallery::new(view);
        let mut buf = Renderer::new(1440, 900);
        g.paint(&mut buf, 1440, 900);
        let bg = |dark: bool| if dark { g.dark.bg } else { g.light.bg };
        for (x, dark) in [(3usize, left), (1437, right)] {
            assert_eq!(unpack(buf.pixels()[600 * 1440 + x]), bg(dark), "{view:?} at {x}");
        }
    }
}
