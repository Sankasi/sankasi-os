//! BL1703 (pinned apps keep their own icons, one distinct logged fallback) and BL1704 (the running dot and the focused
//! indicator sit under the icon; nothing is added to the icon's silhouette). Both drive `paint_app_icon`, the painter
//! both of the bar's draw paths call for every app icon.
use super::*;
use crate::app_icons::{bar_icon_names, first_resolved, IconCache};

const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];
const WARN: Rgb = [0xE0, 0xA0, 0x20];
const BAR_H: f32 = 28.0;
const SLOT_W: f32 = 28.0;

fn svg(name: &str, body: &str) -> String {
    let p = std::env::temp_dir().join(format!("bl1703-{}-{name}.svg", std::process::id()));
    std::fs::write(&p, format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{body}</svg>"##)).unwrap();
    p.to_str().unwrap().to_string()
}

fn paint(icons: &mut IconCache, app_id: &str, icon: &str, active: bool, running: bool, attention: bool, scale: f32) -> Pixmap {
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new((SLOT_W * scale) as u32, (BAR_H * scale) as u32).unwrap();
    paint_app_icon(icons, &mut text, ACCENT, WARN, &mut pm, 0.0, 0.0, SLOT_W, BAR_H, app_id, "", icon, active, running, attention, scale);
    pm
}

fn bytes(pm: &Pixmap) -> Vec<u8> {
    pm.data().to_vec()
}

#[test]
fn bl1703_five_pinned_apps_render_five_different_icons_none_the_launcher_glyph() {
    let fixtures = [
        ("org.sankasi.files", svg("files", r##"<rect x="6" y="14" width="52" height="38" rx="6" fill="#e8a317"/>"##)),
        ("org.sankasi.terminal", svg("terminal", r##"<rect x="6" y="8" width="52" height="48" rx="6" fill="#2e7d32"/>"##)),
        ("org.sankasi.settings", svg("settings", r##"<circle cx="32" cy="32" r="24" fill="#757575"/>"##)),
        ("org.sankasi.store", svg("store", r##"<path d="M8 20h48l-4 34H12z" fill="#7b1fa2"/>"##)),
        ("org.sankasi.browser", svg("browser", r##"<circle cx="32" cy="32" r="26" fill="#1e88e5"/>"##)),
    ];
    // the launcher's nine-dot glyph, drawn at the same slot size
    for scale in [1.0f32, 2.0] {
        let mut launcher = Pixmap::new((SLOT_W * scale) as u32, (BAR_H * scale) as u32).unwrap();
        glyphs::draw_bar_glyph(&mut launcher, "grid", SLOT_W / 2.0, BAR_H / 2.0, [0xE0, 0xE0, 0xE0], 1.0, scale);
        let mut icons = IconCache::default();
        let rendered: Vec<Pixmap> = fixtures.iter().map(|(id, path)| paint(&mut icons, id, path, false, false, false, scale)).collect();
        for (i, a) in rendered.iter().enumerate() {
            assert!(crate::app_icons::ink_pixels(a) > 50, "{} draws an icon at {scale}x", fixtures[i].0);
            assert_ne!(bytes(a), bytes(&launcher), "{} must not be the nine-dots launcher glyph", fixtures[i].0);
            for (j, b) in rendered.iter().enumerate().skip(i + 1) {
                assert_ne!(bytes(a), bytes(b), "{} and {} render the same bitmap at {scale}x", fixtures[i].0, fixtures[j].0);
            }
        }
        assert!(icons.missing_logged.is_empty(), "resolved icons log no warning");
    }
    for (_, p) in fixtures { let _ = std::fs::remove_file(p); }
}

#[test]
fn bl1703_a_pin_with_no_icon_value_finds_its_icon_from_the_app_id() {
    // apply_pins gives an empty icon when the launcher list lacks the app; the id alone must still resolve
    let names = bar_icon_names("", "org.sankasi.files");
    assert!(names.contains(&"sankasi-files".to_string()) && names.contains(&"system-file-manager".to_string()), "{names:?}");
    // a fake theme that only knows the Sankasi spelling
    let theme = |n: &str| (n == "sankasi-files").then(|| n.to_string());
    assert_eq!(first_resolved(&bar_icon_names("", "org.sankasi.files"), &theme).as_deref(), Some("sankasi-files"));
    let theme = |n: &str| (n == "utilities-terminal").then(|| n.to_string());
    assert_eq!(first_resolved(&bar_icon_names("", "org.sankasi.terminal"), &theme).as_deref(), Some("utilities-terminal"));
    // the app's own icon value still wins
    let both = |n: &str| matches!(n, "my-icon" | "sankasi-files").then(|| n.to_string());
    assert_eq!(first_resolved(&bar_icon_names("my-icon", "org.sankasi.files"), &both).as_deref(), Some("my-icon"));
}

#[test]
fn bl1703_missing_icon_draws_one_distinct_fallback_and_logs_a_warning_once() {
    let mut icons = IconCache::default();
    let a = paint(&mut icons, "no-such-app-xyzzy", "no-such-icon-xyzzy", false, false, false, 2.0);
    let b = paint(&mut icons, "no-such-app-xyzzy", "no-such-icon-xyzzy", false, false, false, 2.0);
    assert_eq!(bytes(&a), bytes(&b), "the fallback is stable");
    assert_eq!(icons.missing_logged, vec!["no-such-app-xyzzy".to_string()], "one warning for the app, however often it is drawn");
    // the fallback is the accent initial tile, not the theme's grid tile and not the launcher glyph
    let accent_px = a.pixels().iter().filter(|p| p.alpha() == 255 && [p.red(), p.green(), p.blue()] == ACCENT).count();
    assert!(accent_px > 100, "accent tile");
    let mut launcher = Pixmap::new(56, 56).unwrap();
    glyphs::draw_bar_glyph(&mut launcher, "grid", 28.0, 28.0, [0xE0, 0xE0, 0xE0], 1.0, 2.0);
    assert_ne!(bytes(&a), bytes(&launcher));
    // a different unresolved app is distinguishable by its initial and gets its own warning
    let other = paint(&mut icons, "zzz-other", "", false, false, false, 2.0);
    assert_ne!(bytes(&a), bytes(&other));
    assert_eq!(icons.missing_logged.len(), 2);
}

/// Rows of the pixmap above `y` (device px) as bytes.
fn above(pm: &Pixmap, y: u32) -> Vec<u8> {
    let w = pm.width() as usize * 4;
    pm.data()[..y as usize * w].to_vec()
}

fn accent_count(pm: &Pixmap, y0: u32) -> (usize, u32) {
    // (accent pixels at or below y0, widest accent run in any one row)
    let (mut n, mut widest) = (0, 0u32);
    for y in y0..pm.height() {
        let mut row = 0u32;
        for x in 0..pm.width() {
            let p = pm.pixel(x, y).unwrap();
            // BL5253: the running dot is white (the focused bar is still the accent)
            if p.alpha() == 255 && ([p.red(), p.green(), p.blue()] == ACCENT || [p.red(), p.green(), p.blue()] == [255, 255, 255]) {
                n += 1;
                row += 1;
            }
        }
        widest = widest.max(row);
    }
    (n, widest)
}

/// BL1403: with two windows — one focused and one running-but-not-focused —
/// the 2 px accent dot appears only under the non-focused running app; the
/// focused app shows the longer indicator instead. The code checks the
/// `active` flag, not the `running` flag, for the dot.
#[test]
fn bl1403_accent_dot_appears_only_under_the_non_focused_running_app() {
    let art = svg("bl1403", r##"<rect x="4" y="4" width="56" height="56" rx="10" fill="#1565c0"/>"##);
    for scale in [1.0f32, 1.5, 2.0] {
        let mut icons = IconCache::default();
        // App A: focused and running → should show the bar, NOT the dot.
        let focused = paint(&mut icons, "app-a", &art, true, true, false, scale);
        // App B: running but NOT focused → should show the dot, NOT the bar.
        let running = paint(&mut icons, "app-b", &art, false, true, false, scale);
        // App C: neither running nor focused → no indicator at all.
        let idle = paint(&mut icons, "app-c", &art, false, false, false, scale);

        let band = ((BAR_H - 6.0) * scale) as u32;
        let (focused_px, focused_w) = accent_count(&focused, band);
        let (running_px, running_w) = accent_count(&running, band);
        let (idle_px, _) = accent_count(&idle, band);

        assert!(focused_px > 0, "BL1403 @{scale}x: focused app must have an indicator");
        assert!(running_px > 0, "BL1403 @{scale}x: running app must have an indicator");
        assert_eq!(idle_px, 0, "BL1403 @{scale}x: idle app must have no indicator");

        // The focused indicator is a wider bar; the running indicator is a narrow dot.
        assert!(
            focused_w > running_w,
            "BL1403 @{scale}x: focused bar ({focused_w}px) must be wider than running dot ({running_w}px)"
        );
        // The focused indicator has more accent pixels than the dot.
        assert!(
            focused_px > running_px,
            "BL1403 @{scale}x: focused indicator ({focused_px}px) must have more ink than running dot ({running_px}px)"
        );
    }
    let _ = std::fs::remove_file(art);
}

#[test]
fn bl1704_running_and_focused_state_marks_sit_under_the_icon_not_on_it() {
    let art = svg("badge", r##"<rect x="4" y="4" width="56" height="56" rx="10" fill="#c62828"/>"##);
    for scale in [1.0f32, 2.0] {
        let mut icons = IconCache::default();
        let band = ((BAR_H - 6.0) * scale) as u32; // the strip under the icon: the bottom 6 logical px
        for active in [false, true] {
            // icon-only render: the same slot (a focused slot carries its highlight fill) without any state mark
            let mut text = crate::text::TextRenderer::new(13.0);
            let mut icon_only = Pixmap::new((SLOT_W * scale) as u32, (BAR_H * scale) as u32).unwrap();
            draw_app_slot(&mut icons, &mut text, ACCENT, &mut icon_only, 0.0, 0.0, SLOT_W, BAR_H, "app", &art, active, scale);
            let marked = paint(&mut icons, "app", &art, active, true, false, scale);
            // nothing above the strip differs: no badge in the icon's corners (the top-right workspace count is gone)
            assert_eq!(above(&marked, band), above(&icon_only, band), "active={active} @{scale}x: pixels over the icon changed");
            // and the strip itself carries the mark
            assert_ne!(marked.data(), icon_only.data(), "active={active}: a running app shows a mark");
        }
        // the two marks differ: dot (running) versus a longer indicator (focused)
        let running = paint(&mut icons, "app", &art, false, true, false, scale);
        let focused = paint(&mut icons, "app", &art, true, true, false, scale);
        let idle = paint(&mut icons, "app", &art, false, false, false, scale);
        let (dot_px, dot_w) = accent_count(&running, band);
        let (bar_px, bar_w) = accent_count(&focused, band);
        assert!(dot_px > 0 && bar_px > dot_px, "focused indicator is larger than the running dot ({bar_px} vs {dot_px}) @{scale}x");
        assert!(bar_w > dot_w, "focused indicator is longer: {bar_w} vs {dot_w} @{scale}x");
        assert_eq!(accent_count(&idle, band).0, 0, "a not-running app shows no mark");
        // the strips differ between focused and running
        let strip = |pm: &Pixmap| pm.data()[(band as usize * pm.width() as usize * 4)..].to_vec();
        assert_ne!(strip(&running), strip(&focused));
    }
    let _ = std::fs::remove_file(art);
}
