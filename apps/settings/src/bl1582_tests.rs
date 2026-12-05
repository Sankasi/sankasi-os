//! BL1582: the pane mark is a named symbol in an enclosure tinted with the pane's declared colour (settings-host.md section 3.4).
use crate::host::declaration::PaneSet;
use crate::host::mark::{self, Kind, MARK_PX};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const TWO_PANES_ONE_SECTION: &str = r#"
[[pane]]
id = "alpha"
roam = ["preference"]
vocabulary = "vocab/display.toml"
symbol = "desktop"
colour = "ok"

[[pane]]
id = "beta"
roam = ["preference"]
vocabulary = "vocab/network.toml"
symbol = "wifi"
colour = "warning"
"#;

fn mark_frame(theme: &Theme, symbol: &str, colour: &str) -> Renderer {
    let mut r = Renderer::new(60, 40);
    r.clear(theme.token("bg").unwrap_or(theme.bg));
    mark::draw(&mut r, theme, 10, 10, symbol, colour);
    r
}

fn px(r: &Renderer, x: i32, y: i32) -> u32 {
    r.pixels()[y as usize * r.size_px().0 as usize + x as usize]
}

#[test]
fn bl1582_two_panes_in_one_section_with_different_colours_get_different_enclosure_fills() {
    for theme in [Theme::dark(), Theme::light()] {
        let set = PaneSet::parse(TWO_PANES_ONE_SECTION).expect("two declared panes");
        let (a, b) = (set.get("alpha").unwrap(), set.get("beta").unwrap());
        let (fa, fb) = (mark_frame(&theme, &a.symbol, &a.colour), mark_frame(&theme, &b.symbol, &b.colour));
        // an enclosure corner area away from the symbol: the declared colour, one per pane
        let probe = (10 + 2, 10 + MARK_PX as i32 / 2);
        let (pa, pb) = (px(&fa, probe.0, probe.1), px(&fb, probe.0, probe.1));
        assert_ne!(pa, pb, "different declared colours must fill the enclosures differently");
        let want = |c: &str| {
            let rgb = mark::enclosure_rgb(&theme, c);
            sankasi_toolkit::render::rgb_to_u32(rgb)
        };
        assert_eq!(pa, want("ok"));
        assert_eq!(pb, want("warning"));
        // the enclosure is rounded: its corner pixel is not the fill
        assert_ne!(px(&fa, 10, 10), pa, "the corner of the enclosure is rounded away");
    }
}

#[test]
fn bl1582_a_pane_declaring_an_icon_file_is_rejected_naming_the_field() {
    let with_icon = TWO_PANES_ONE_SECTION.replace("colour = \"ok\"", "colour = \"ok\"\nicon = \"alpha.svg\"");
    let e = PaneSet::parse(&with_icon).expect_err("an icon file is not part of a declaration");
    assert_eq!(e.field, "icon", "{e:?}");
}

#[test]
fn bl1582_the_mark_is_drawn_from_the_symbol_name_only() {
    let theme = Theme::dark();
    let a = mark_frame(&theme, "desktop", "ok");
    let b = mark_frame(&theme, "wifi", "ok");
    let c = mark_frame(&theme, "desktop", "ok");
    assert_eq!(a.pixels(), c.pixels(), "the same name and colour draw the same mark");
    assert_ne!(a.pixels(), b.pixels(), "another symbol name draws another symbol in the same enclosure");
    assert_eq!(px(&a, 12, 20), px(&b, 12, 20), "and the enclosure is the same colour");
    // the drawing code opens no file of its own: only names and colours go in
    let src = crate::lint::must_not::production(include_str!("host/mark.rs"));
    for forbidden in ["fs::", "File::", "read_to_string", "Path::new", "from_file", "include_bytes"] {
        assert!(!src.contains(forbidden), "mark.rs must draw from names only, found {forbidden}");
    }
}

#[test]
fn bl1582_the_default_colour_shows_the_platform_tile_and_a_declared_colour_the_enclosure() {
    let theme = Theme::dark();
    let mut r = Renderer::new(60, 40);
    assert_eq!(mark::draw(&mut r, &theme, 10, 10, "desktop", "accent"), Kind::Tile);
    assert_eq!(mark::draw(&mut r, &theme, 10, 10, "desktop", "ok"), Kind::Enclosure);
    // every built-in pane draws a mark
    for panel in crate::state::PANELS.iter() {
        let mut r = Renderer::new(60, 40);
        let _ = mark::draw_for(&mut r, &theme, *panel, 10, 10);
    }
}
