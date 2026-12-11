//! BL1520: headless render of the bar's app slots (own colour icons, Debian style) and status glyphs (monochrome).
use super::*;
use crate::app_icons::IconCache;

const FG: Rgb = [0xE0, 0xE0, 0xE0];
const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];

fn svg(name: &str, body: &str) -> String {
    let p = std::env::temp_dir().join(format!("bl1520-{}-{name}.svg", std::process::id()));
    std::fs::write(&p, format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{body}</svg>"##)).unwrap();
    p.to_str().unwrap().to_string()
}

/// (coloured pixels, total drawn pixels): coloured = visibly drawn with a channel spread above 50.
fn colour_stats(pm: &Pixmap) -> (usize, usize) {
    let mut coloured = 0;
    let mut drawn = 0;
    for p in pm.pixels() {
        if p.alpha() < 128 { continue; }
        drawn += 1;
        let c = p.demultiply();
        let (hi, lo) = ([c.red(), c.green(), c.blue()].into_iter().max().unwrap(), [c.red(), c.green(), c.blue()].into_iter().min().unwrap());
        if hi - lo > 50 { coloured += 1; }
    }
    (coloured, drawn)
}

fn slot(icons: &mut IconCache, app_id: &str, icon: &str, scale: f32) -> Pixmap {
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new((40.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    draw_app_slot(icons, &mut text, ACCENT, &mut pm, 6.0, 0.0, 28.0, 28.0, app_id, icon, false, scale);
    pm
}

#[test]
fn bl1520_app_slots_draw_coloured_icons_and_status_icons_stay_monochrome() {
    let files = svg("files", r##"<rect x="6" y="14" width="52" height="38" rx="6" fill="#e8a317"/>"##);
    let terminal = svg("terminal", r##"<rect x="6" y="8" width="52" height="48" rx="6" fill="#2e7d32"/>"##);
    let browser = svg("browser", r##"<circle cx="32" cy="32" r="26" fill="#1e88e5"/>"##);
    let htop = svg("htop", r##"<rect x="8" y="8" width="48" height="48" rx="8" fill="#c62828"/>"##);
    let mut icons = IconCache::default();
    for scale in [1.0f32, 2.0] {
        for (id, path) in [("org.gnome.Nautilus", &files), ("org.gnome.Terminal", &terminal), ("firefox-esr", &browser), ("htop", &htop)] {
            let pm = slot(&mut icons, id, path, scale);
            let (coloured, drawn) = colour_stats(&pm);
            assert!(drawn > 0 && coloured * 10 >= drawn * 9, "{id} @{scale}x: {coloured} coloured of {drawn} drawn pixels");
            // BL4395: visible icon size is now 24 px (was 20); bar button grew from 28 to 32.
            // BL5253: the slot draws a faint glass container behind the icon, so measure the coloured artwork, not every non-clear pixel
            let (mut l, mut t, mut r, mut b) = (u32::MAX, u32::MAX, 0u32, 0u32);
            for y in 0..pm.height() {
                for x in 0..pm.width() {
                    let c = pm.pixel(x, y).unwrap().demultiply();
                    let (hi, lo) = ([c.red(), c.green(), c.blue()].into_iter().max().unwrap(), [c.red(), c.green(), c.blue()].into_iter().min().unwrap());
                    if c.alpha() > 128 && hi - lo > 50 { l = l.min(x); t = t.min(y); r = r.max(x + 1); b = b.max(y + 1); }
                }
            }
            assert_eq!((r - l).max(b - t), (24.0 * scale) as u32, "{id} @{scale}x visible size (BL4395)");
        }
        // the bar's monochrome glyphs for the same apps are grey: the slot is not one of them
        let mut mono = Pixmap::new((40.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        assert!(glyphs::draw_bar_glyph(&mut mono, "folder", 20.0, 14.0, FG, 1.0, scale));
        assert_eq!(colour_stats(&mono).0, 0, "bar glyph for folder is monochrome");

        // status icons stay monochrome symbolic icons
        let mut drawn_status = 0;
        for name in ["bell", "wifi", "volume", "power", "keyboard", "settings"] {
            let mut pm = Pixmap::new((40.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
            if glyphs::draw_bar_glyph(&mut pm, name, 20.0, 14.0, FG, 1.0, scale) {
                let (coloured, drawn) = colour_stats(&pm);
                assert!(drawn > 0 && coloured == 0, "status icon {name} @{scale}x must be monochrome, {coloured} coloured");
                drawn_status += 1;
            }
        }
        assert!(drawn_status >= 3, "status glyphs rendered: {drawn_status}");
    }
    for p in [files, terminal, browser, htop] { let _ = std::fs::remove_file(p); }
}

#[test]
fn bl1520_missing_icon_falls_back_to_theme_executable_then_a_coloured_initial_tile() {
    let mut icons = IconCache::default();
    let pm = slot(&mut icons, "no-such-app-xyzzy", "no-such-icon-xyzzy", 2.0);
    let (coloured, drawn) = colour_stats(&pm);
    assert!(drawn > 0, "a missing icon still draws a slot");
    if sankasi_app_discovery::resolve_icon_for_size("application-x-executable", 20).is_none()
        && sankasi_app_discovery::resolve_icon("application-x-executable").is_none()
    {
        // no theme executable icon: the accent tile with a white initial
        let accent_px = pm.pixels().iter().filter(|p| p.alpha() == 255 && [p.red(), p.green(), p.blue()] == ACCENT).count();
        assert!(accent_px > 100 && coloured > 100, "initial tile is the theme accent");
        assert!(pm.pixels().iter().any(|p| p.alpha() == 255 && [p.red(), p.green(), p.blue()] == [255, 255, 255]), "white initial letter");
    }
}
