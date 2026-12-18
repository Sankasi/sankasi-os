//! BL10005 (settings/wallpaper-empty-categories, VERIFY FAIL of the Wallpaper half of BL9993 on PC5, build 00f9b48):
//! "Landscape and Cityscape ... are now empty, 'Show All (0)' above a large blank gap, and 'Your Photos' sits tight
//! under the names of the row above." Wanted: the shipped pictures appear under the right category, or an empty
//! category is hidden.
//!
//! Every test here draws the Wallpaper pane through the shipped path (`SettingsState` -> `crate::draw_frame` ->
//! `panels::draw_wallpaper_focus` -> `panels::wallpaper::draw` -> `draw_macos_wallpaper`) over a fixture directory of
//! pictures of the three kinds.
use super::*;
use sankasi_toolkit::{focus::FocusManager, icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

/// A fixture home with a wallpaper directory of the given pictures (none is a photo).
fn fixture_dir(tag: &str, names: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl10005-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for (i, name) in names.iter().enumerate() {
        // a distinct colour per picture: the thumbnail pixels say which picture a cell holds
        let c = image::Rgb([((30 + i * 37) % 200) as u8, ((60 + i * 71) % 180) as u8, (200 - (i * 13) % 150) as u8]);
        image::RgbImage::from_fn(160, 90, |_, _| c).save(dir.join(name)).unwrap();
    }
    crate::wallpaper_pane::set_page_override(None);
    dir
}

/// The Wallpaper pane drawn through the shipped path.
fn draw_wallpaper(state: &SettingsState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(w, h);
    let mut fm = FocusManager::new();
    crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), state, &mut fm);
    buf
}

fn wallpaper_state() -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(PANELS.iter().position(|p| p.label() == "Wallpaper").expect("the Wallpaper pane"));
    state
}

/// The text the pane drew, in order.
fn texts() -> Vec<(String, i32)> {
    crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, y)| (t.clone(), *y)).collect())
}

/// The shipped pictures: dynamic families, the `sk-` set ("Landscape") and the other shipped set ("Cityscape"),
/// plus two of the person's own.
const SHIPPED: &[&str] = &[
    "dynamic-dusk.png",
    "sk-dusk-dark.png",
    "sk-dawn-light.png",
    "vivid-bridge-light.png",
    "obsidian-light-01.png",
    "liquid-glass-dark.png",
];

#[test]
fn bl10005_the_shipped_pictures_appear_under_their_sections() {
    let dir = fixture_dir("shipped", SHIPPED);
    let state = wallpaper_state();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let _ = draw_wallpaper(&state, 1180, 1400);
    let rows = texts();
    let y_of = |t: &str| rows.iter().find(|(s, _)| s.starts_with(t)).map(|r| r.1)
        .unwrap_or_else(|| panic!("{t:?} is drawn, got {rows:?}"));
    // the shipped pictures sit under the right category: Landscape holds the sk- pictures, Cityscape the others
    let land_entries = crate::wallpaper_pane::entries_in(&[dir.clone()], None);
    let land = crate::wallpaper_pane::mac_sections(&land_entries);
    let (landscape, cityscape) = (&land[2], &land[3]);
    assert_eq!(landscape.0, "Landscape");
    assert_eq!(landscape.1.len(), 2, "the two sk- pictures");
    assert_eq!(cityscape.0, "Cityscape");
    assert_eq!(cityscape.1.len(), 3, "the vivid, obsidian and liquid-glass pictures");
    // every shipped picture is under one of the two sections, none is lost
    let sankasi: usize = landscape.1.len() + cityscape.1.len();
    assert_eq!(sankasi, 5, "every shipped Sankasi picture is listed");
    assert!(y_of("Landscape  Show All (2)") < y_of("Cityscape  Show All (3)"));
    // no heading says (0)
    assert!(!rows.iter().any(|(s, _)| s.contains("(0)")), "no empty category says (0): {rows:?}");
    // every non-empty section shows its heading once, headings in the pane's order and never on one another
    let heading_ys: Vec<i32> = rows.iter()
        .filter(|(s, _)| s.starts_with("Dynamic Wallpapers") || s.starts_with("Your Photos") || s.starts_with("Landscape") || s.starts_with("Cityscape"))
        .map(|(_, y)| *y).collect();
    assert_eq!(heading_ys.len(), 4, "four section headings, each once: {rows:?}");
    assert!(heading_ys.windows(2).all(|w| w[1] > w[0]), "the headings descend the pane: {heading_ys:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl10005_an_empty_category_is_hidden_and_photos_keeps_its_own_line() {
    // Dynamic and Landscape empty (no dynamic- family, no sk- picture); Cityscape holds one; no photos
    let dir = fixture_dir("empty", &["vivid-reef-light.png"]);
    let state = wallpaper_state();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let buf = draw_wallpaper(&state, 900, 1400);
    let rows = texts();
    let has = |t: &str| rows.iter().any(|(s, _)| s.starts_with(t));
    assert!(!has("Dynamic Wallpapers"), "an empty category is hidden: {rows:?}");
    assert!(!has("Landscape"), "an empty category is hidden: {rows:?}");
    assert!(has("Cityscape  Show All (1)"));
    assert!(has("Your Photos"), "Your Photos stays even with no pictures");
    assert!(has("No photos added"));
    assert!(has("Add Photo…"));
    // no blank gap where a hidden category's fixed band used to be: the pane's content ends right under its last
    // drawn line (a section's flow, not a per-section 116 px reservation)
    let last = rows.iter().map(|r| r.1).max().unwrap();
    let content_bottom = crate::panels::raw_content_bottom();
    assert!(content_bottom - last < 120, "no large blank gap under the last section: last text {last}, content {content_bottom}");
    // and the drawing stops there: below the content's last line the page is one flat surface — no thumbnail, no
    // heading, no stray band (sampled in the content's own columns; 0..60 would be the sidebar)
    let (bw, _) = buf.size();
    let at = |y: u32| { let row = (y.min(bw - 1) * bw + 300) as usize; buf.pixels()[row..row + 60].to_vec() };
    let flat = at(content_bottom as u32 + 8);
    let below = (0..40u32).map(|d| at(content_bottom as u32 + 4 + d) == flat).filter(|b| *b).count();
    assert!(below >= 36, "{below}/40 rows under the content are the flat page surface: size {bw} last {last} content_bottom {content_bottom}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl10005_sections_reflow_so_nothing_sits_tight_under_the_row_above() {
    // photos and shipped pictures: each section's heading is at least a heading's height under the previous section's
    // last drawn line
    let dir = fixture_dir("reflow", &["sk-dusk-dark.png", "vivid-reef-light.png", "dynamic-dusk.png"]);
    crate::system_info::set_wallpaper("sk-dusk-dark.png").unwrap();
    let state = wallpaper_state();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let _ = draw_wallpaper(&state, 1180, 1400);
    let rows = texts();
    let heading_ys: Vec<i32> = rows.iter().filter(|(s, _)| s.starts_with("Dynamic Wallpapers") || s.starts_with("Your Photos")
        || s.starts_with("Landscape") || s.starts_with("Cityscape")).map(|r| r.1).collect();
    assert_eq!(heading_ys.len(), 4, "four headings: {rows:?}");
    for w in heading_ys.windows(2) {
        assert!(w[1] - w[0] >= 24 + 1, "the heading {} is under the section above: {heading_ys:?}", w[0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review captures of the fixed pane: the Wallpaper pane over the shipped pictures (`design/wallpapers`, which the
/// shipped path finds in a source checkout), Light and Dark, saved to design/reviews. Run with
/// `SANKASI_SETTINGS_WALLPAPER_CAPTURE=1 cargo test -p sankasi-settings -- bl10005_review_pngs`.
#[test]
fn bl10005_review_pngs() {
    if std::env::var("SANKASI_SETTINGS_WALLPAPER_CAPTURE").is_err() {
        return;
    }
    // a clean config home so the capture is deterministic; the pictures themselves stay the shipped set
    let dir = std::env::temp_dir().join(format!("bl10005-capture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    // no custom directory: the shipped set (design/wallpapers in a source checkout) is what the capture shows
    crate::tenv::remove_var("SANKASI_WALLPAPER_DIR");
    crate::wallpaper_pane::set_page_override(None);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/reviews");
    for (name, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
        let state = wallpaper_state();
        let mut buf = Renderer::new(1280, 1240);
        let mut fm = FocusManager::new();
        crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
        let (w, h) = buf.size();
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for &px in buf.pixels() {
            rgba.extend_from_slice(&[((px >> 16) & 0xFF) as u8, ((px >> 8) & 0xFF) as u8, (px & 0xFF) as u8, 255]);
        }
        let path = out.join(format!("settings-wallpaper-bl10005-{name}.png"));
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgba).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl10005_a_long_section_reserves_only_the_rows_it_drew() {
    // Landscape holds more pictures than one section shows (cols * 2 = 12): the pane draws two rows and the next
    // heading follows those two rows — reserving the count's rows would leave the blank gap BL10005 removes
    // Landscape (the sk- pictures) holds more than one section shows; Cityscape holds one so its heading follows
    let names: Vec<String> = (1..=14).map(|i| format!("sk-dawn-{i:02}.png")).collect();
    let mut names: Vec<&str> = names.iter().map(|s| &s[..]).collect();
    names.push("vivid-reef-01.png");
    let dir = fixture_dir("long", &names);
    let state = wallpaper_state();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    let _ = draw_wallpaper(&state, 1180, 1400);
    let rows = texts();
    let y_of = |t: &str| rows.iter().find(|(s, _)| s.starts_with(t)).map(|r| r.1)
        .unwrap_or_else(|| panic!("{t:?} is drawn, got {rows:?}"));
    // 14 sk- pictures in Landscape: two rows of six are drawn, "Show All (14)" counts all
    assert!(rows.iter().any(|(s, _)| s.starts_with("Landscape  Show All (14)")), "{rows:?}");
    let land = y_of("Landscape");
    let city = y_of("Cityscape  Show All (1)");
    // two drawn rows of six plus the heading: a reserved-but-undrawn third row would push Cityscape 102 px further
    assert!(city - land <= 24 + 2 * crate::panels::wallpaper::THUMB_CELL_H, "Landscape reserves only its two drawn rows: Landscape {land}, Cityscape {city}");
    let _ = std::fs::remove_dir_all(&dir);
}
