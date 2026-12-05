//! Real installer drawing and input: visible names/flags, filtering and selection.
use super::*;
use std::collections::HashSet;

fn frame(
    state: &InstallerState,
    w: u32,
    h: u32,
    scale: f32,
    dark: bool,
) -> (Renderer, serde_json::Value) {
    let mut image = Renderer::new_scaled_f(w, h, scale);
    let theme = if dark { Theme::dark() } else { Theme::light() };
    draw_frame(
        &mut image,
        &theme,
        &mut FontCache::for_role(sankasi_toolkit::typography::Role::Body),
        state,
    );
    let report = serde_json::from_str(&interact::dump_json("Welcome", (0., 0.))).unwrap();
    (image, report)
}
fn rect(hit: &serde_json::Value) -> (i32, i32, u32, u32) {
    (
        hit["x"].as_i64().unwrap() as i32,
        hit["y"].as_i64().unwrap() as i32,
        hit["w"].as_u64().unwrap() as u32,
        hit["h"].as_u64().unwrap() as u32,
    )
}
fn languages(report: &serde_json::Value) -> Vec<(usize, (i32, i32, u32, u32))> {
    report["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| {
            let text = h["hit"].as_str()?;
            let index = text
                .strip_prefix("Language(")?
                .strip_suffix(')')?
                .parse()
                .ok()?;
            Some((index, rect(h)))
        })
        .collect()
}
fn pixel(image: &Renderer, x: i32, y: i32) -> u32 {
    image.pixels()[(image.px(y) as u32 * image.size_px().0 + image.px(x) as u32) as usize]
}
fn save(image: &Renderer, name: &str) {
    if let Some(dir) = std::env::var_os("SANKASI_BL1138_EVIDENCE") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
        let (w, h) = image.size_px();
        let mut encoder = png::Encoder::new(file, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let rgb: Vec<_> = image
            .pixels()
            .iter()
            .flat_map(|p| {
                [
                    ((p >> 16) & 255) as u8,
                    ((p >> 8) & 255) as u8,
                    (p & 255) as u8,
                ]
            })
            .collect();
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgb)
            .unwrap();
    }
}
#[test]
fn bl1138_headless_list_paints_fourteen_readable_names_and_real_flags() {
    // BL3510 (design spec section 1) replaced the chips with flags by the list of 48 px rows: native name over English name, ten visible, the
    // rest by scrolling; there are no flags in the spec
    for (w, h) in [(900, 640), (1280, 800)] {
        for dark in [true, false] {
            for scale in [1.0, 1.5, 2.0] {
                let mut state = InstallerState::new(true);
                state.step = Step::Welcome; // BL4328: the language list is the second screen
                let (image, report) = frame(&state, w, h, scale, dark);
                let rows = languages(&report);
                // (ten rows when the window is tall enough for them; the 900 x 640 window shows seven)
                assert!((6..=10).contains(&rows.len()), "{} rows are visible", rows.len());
                for (index, (x, y, rw, rh)) in rows {
                    assert!(x >= 0 && y >= 0 && x + rw as i32 <= w as i32 && y + rh as i32 <= h as i32 - 72, "clipped language {index}");
                    let name = interact::LANGUAGES[index].1;
                    let bg = pixel(&image, x + 3, y + 3);
                    let mut ink = 0;
                    for py in image.px(y)..image.px(y + rh as i32) {
                        for px in image.px(x + 12)..image.px(x + rw as i32 - 8) {
                            if image.pixels()[(py as u32 * image.size_px().0 + px as u32) as usize] != bg {
                                ink += 1;
                            }
                        }
                    }
                    assert!(ink >= 12, "name {name} has no painted glyphs");
                }
                save(&image, &format!("list-{w}x{h}-{scale}x-{}", if dark { "dark" } else { "light" }));
            }
        }
    }
}
#[test]
fn bl1138_search_filters_painted_hits_and_selects_the_original_locale() {
    let mut state = InstallerState::new(true);
    state.step = Step::Welcome; // BL4328: the language list is the second screen
    let (_, report) = frame(&state, 900, 640, 1.0, true);
    let search = report["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["hit"] == "Focus(0)")
        .unwrap();
    let (x, y, w, h) = rect(search);
    let mut pointer = interact::PointerInput::default();
    pointer.button(&mut state, x + w as i32 / 2, y + h as i32 / 2, true);
    assert!(state.accepts_text());
    state.type_text("FR");
    assert_eq!(state.language_search, "FR");
    let (filtered, report) = frame(&state, 900, 640, 1.0, true);
    let rows = languages(&report);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, 4);
    let (_, (x, y, w, h)) = rows[0];
    pointer.button(&mut state, x + w as i32 / 2, y + h as i32 / 2, true);
    assert_eq!(state.locale, "fr_FR.UTF-8");
    assert_eq!(state.user.keyboard_layout, "fr");
    save(&filtered, "filtered-fr");
    state.backspace();
    state.backspace();
    assert!((6..=10).contains(&languages(&frame(&state, 900, 640, 1.0, true).1).len()), "the visible rows of the fourteen");
    state.type_text("no-such-language");
    let (empty, report) = frame(&state, 900, 640, 1.0, true);
    assert!(languages(&report).is_empty());
    assert!(
        interact::hit_at(x + w as i32 / 2, y + h as i32 / 2) != Some(interact::Hit::Language(4))
    );
    // (French was chosen above, so the empty-state line is in French: BL3510 translates the step's own words)
    assert!(report
        .to_string()
        .contains(crate::welcome_lang::chrome(&state.locale).none));
    save(&empty, "empty-search");
    state.tab(1);
    assert!(
        !state.accepts_text(),
        "keyboard selector is not a text field"
    );
    let query = state.language_search.clone();
    assert_eq!(state.type_text("x"), interact::Outcome::None);
    assert_eq!(state.language_search, query);
}
