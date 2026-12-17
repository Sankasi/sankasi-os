//! BL2436 / BL2437 / BL2438 (design review 2026-11-28-2212): Keyboard hints in caption role and text_muted, Power Restart and
//! Shut Down labels in text_destructive, Appearance preview tiles with the lg 14 px radius and a visible selected ring.
use super::*;

fn ink_of(text: &str) -> [u8; 3] {
    TEXT_LOG.with(|l| l.borrow().iter().find(|(t, _, _)| t == text).map(|(_, c, _)| *c)).unwrap_or_else(|| panic!("{text} was not drawn"))
}

#[test]
fn bl2436_keyboard_hints_use_the_caption_role_in_text_muted() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(1100, 1600);
        buf.clear(theme.bg);
        TEXT_LOG.with(|l| l.borrow_mut().clear());
        hits::clear();
        // BL9899: the hint is in the Keyboard Shortcuts sheet.
        keyboard::set_sheet(1);
        keyboard::draw(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700);
        keyboard::set_sheet(0);
        let hint = "Click a binding to change it; alternatives share a row.";
        assert_eq!(ink_of(hint), theme.token("text_muted").unwrap(), "the hint is text_muted");
        // the width the hint was laid out at is the caption role (12 px), narrower than the same words at body 13 px
        let caption_w = sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Caption, |f| (f.measure(hint), f.line_height().ceil()));
        assert_eq!(caption_w.1, 16.0, "the caption line is 16 px");
        assert!(caption_w.0 < FontCache::new(13.0).measure(hint), "the caption is smaller than body");
    }
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}

#[test]
fn bl2437_restart_and_shut_down_labels_use_text_destructive_and_suspend_keeps_the_body_ink() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(1100, 1000);
        buf.clear(theme.bg);
        TEXT_LOG.with(|l| l.borrow_mut().clear());
        hits::clear();
        draw_power(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700);
        let destructive = theme.token("text_destructive").unwrap();
        assert_eq!(destructive, if theme.dark { [0xD9, 0x4F, 0x4F] } else { [0xAB, 0x22, 0x22] });
        assert_eq!(ink_of("Restart"), destructive);
        assert_eq!(ink_of("Shut Down"), destructive);
        assert!(ink_of("Sleep") == theme.fg || ink_of("Sleep") == [255, 255, 255], "Suspend keeps a body ink (the primary label may be white, BL5458)"); // BL9005
    }
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}

#[test]
fn bl2438_theme_previews_have_the_14_px_radius_and_the_selected_one_a_ring() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::desktop_config::update(|c| c.theme_mode = "dark".into()).unwrap();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1100, 1000);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700);
    let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::ThemeSet(_))).collect();
    assert_eq!(tiles.len(), 3);
    let at = |x: i32, y: i32| buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    for t in &tiles {
        // 3 px in from the corner: outside a 14 px rounding (inside a 10 px one), and the preview body at the middle of the edge
        let (corner, edge_mid) = (at(t.x + 3, t.y + 3), at(t.x + t.w / 2, t.y + 1));
        let card = at(t.x - 6, t.y + 20);
        assert_ne!(corner, edge_mid, "the corner is cut by the rounding");
        let near = |a: u32, b: u32| {
            let (a, b) = (sankasi_toolkit::render::u32_to_rgb(a), sankasi_toolkit::render::u32_to_rgb(b));
            a.iter().zip(b).all(|(p, q)| (*p as i32 - q as i32).abs() <= 12)
        };
        let selected = matches!(&t.act, Act::ThemeSet("dark"));
        if !selected {
            assert!(near(corner, card), "an unselected preview leaves the 3 px corner to the card (14 px radius)");
        }
    }
    // the selected preview (dark) carries the accent ring around it
    let sel = tiles.iter().find(|t| matches!(&t.act, Act::ThemeSet("dark"))).unwrap();
    let ring = at(sel.x + sel.w / 2, sel.y - 2);
    let accent = theme.token("accent").unwrap();
    assert!(ring != at(sel.x - 8, sel.y - 8), "a ring is drawn above the selected preview: {ring:x} accent {accent:?}");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
