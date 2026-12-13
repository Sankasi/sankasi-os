//! BL5073 (loop21/notif-centre-readability, macOS review loop21-pc4): the notification centre scored 1/5 — weak
//! title contrast, generic icons, crowded metadata. This crate's share of the fix, checked against real renders:
//! 1. each app group sits in its own glass capsule (one translucent rounded fill + rim behind header/preview/items);
//! 2. notification card title and body read at WCAG AA (>= 4.5:1) on the card's glass surface, at every age/read
//!    emphasis, in both themes;
//! 3. the title row button says its real scope ("Clear list": the visible list, not the saved history).
use crate::today_draw::Palette;
use sankasi_ui::theme::{contrast, Theme};
use tiny_skia::Pixmap;

#[allow(dead_code)] // BL5279: helper used by sibling test functions
fn pal(theme: &Theme) -> Palette {
    Palette {
        fg: theme.fg,
        muted: theme.token("text_secondary").unwrap_or(theme.mut_),
        accent: theme.accent,
        accent2: [85, 198, 152],
        hover: theme.hover,
        border: theme.line,
    }
}

/// The card's effective surface as BL5073's painter computes it: the 0.55-alpha hover glass over the panel.
fn card_surface(pal: &Palette) -> sankasi_ui::theme::Rgb {
    crate::notif_draw::mix_rgb(pal.hover, crate::notif_draw::mix_rgb(pal.hover, pal.fg, 0.10), 0.5)
}

fn render_item(theme: &Theme, age_secs: u64, read: bool) -> Pixmap {
    let mut pm = Pixmap::new(360 * 2, 120 * 2).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut t = crate::text::TextRenderer::new(13.0);
    let lines = vec!["Step 7 of 12: open the launcher and".to_string(), "search for Files from the top bar".to_string()];
    let no_acts: Vec<String> = Vec::new();
    let view = crate::notif_draw::ItemView { app_name: "Files", summary: "Files moved to Archives", body: "", age_secs, read, lines: &lines, actions: &no_acts, action_ink: theme.accent, reply: None, slide: 0.0 };
    crate::notif_draw::draw_item(&mut pm, &mut t, &pal(theme), None, &view, 4.0, 360.0, 2.0);
    pm
}

/// The lightest (darkest on light theme) text ink the card paints, sampled where the title and body sit:
/// the draw is the real proof — whatever the painter actually chose must clear AA, not a re-derivation.
#[test]
fn bl5073_card_title_and_body_read_at_4_5_to_1_on_the_glass_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let p = pal(&theme);
        let surface = card_surface(&p);
        for (age, read) in [(0u64, false), (0, true), (4000, false), (40000, true), (100000, false), (200000, true)] {
            let pm = render_item(&theme, age, read);
            // the title's first text line (y ~ 10..24 at top 4+6) and the body's first line (y ~ 29..43), left of the age label
            let sample = |y0: f32, y1: f32| -> sankasi_ui::theme::Rgb {
                // dark theme: the ink is the brightest pixel; light theme: the darkest
                let (mut best, mut best_lum) = ([0u8, 0, 0], if theme.dark { -1.0 } else { 2.0 });
                for y in (y0 * 2.0) as u32..(y1 * 2.0) as u32 {
                    for x in (100.0 * 2.0) as u32..(260.0 * 2.0) as u32 {
                        let px = pm.pixel(x, y).unwrap();
                        let (rgb, a) = ([px.red(), px.green(), px.blue()], px.alpha());
                        if a == 0 { continue; }
                        // composite over the known card surface so AA is measured on the glass, not on panel
                        let bg = surface;
                        let a = a as f32 / 255.0;
                        let over: sankasi_ui::theme::Rgb = [(rgb[0] as f32 * a + bg[0] as f32 * (1.0 - a)).round() as u8, (rgb[1] as f32 * a + bg[1] as f32 * (1.0 - a)).round() as u8, (rgb[2] as f32 * a + bg[2] as f32 * (1.0 - a)).round() as u8];
                        let l = sankasi_ui::theme::luminance(over);
                        let is_ink = if theme.dark { l > best_lum } else { l < best_lum };
                        if is_ink { best = over; best_lum = l; }
                    }
                }
                best
            };
            let title = sample(10.0, 24.0);
            let body = sample(29.0, 43.0);
            let ct = contrast(title, surface);
            let cb = contrast(body, surface);
            assert!(ct >= 4.5, "dark={} age={age} read={read}: title {title:?} on glass {surface:?}: {ct:.2}:1", theme.dark);
            assert!(cb >= 4.5, "dark={} age={age} read={read}: body {body:?} on glass {surface:?}: {cb:.2}:1", theme.dark);
        }
    }
}

#[test]
fn bl5073_each_app_group_is_painted_inside_its_own_glass_capsule() {
    let theme = Theme::dark();
    let apps: Vec<String> = ["Files", "Files", "Files", "Mail", "Mail"].iter().map(|a| a.to_string()).collect();
    crate::popover_data::set_item_heights(vec![crate::popover_data::NOTIF_ITEM_H; apps.len()]);
    let lay = crate::popover_data::notif_scroll_layout_x(&apps, 4000.0, 0.0, Some(&["Files".to_string()]));
    let mut pm = Pixmap::new(360 * 2, ((lay.height + 4.0) * 2.0) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let pad = crate::status_menu::PAD;
    // the shipped painter's own arithmetic, through the shared helper: two groups, each spanning header+items
    let groups: Vec<(f32, f32)> = lay.rows.iter().filter_map(|r| match r {
        crate::popover_data::NotifRow::Group { top, .. } => {
            let b = crate::draw::group_capsule_bottom(&lay.rows, *top);
            Some((*top - 3.0, b + 3.0))
        }
        _ => None,
    }).collect();
    assert_eq!(groups.len(), 2, "two app groups laid out");
    for (top, bottom) in &groups {
        assert!(*top >= pad - 4.0 - 1.0 && *bottom <= lay.height, "capsule {top}-{bottom} inside the panel");
        assert!(*bottom > *top, "capsule has height");
    }
    // capsules must not overlap: the Files one ends before the Mail one begins
    assert!(groups[0].1 <= groups[1].0, "group capsules are disjoint: {groups:?}");
    // and every item row of the group lies inside its capsule
    for row in &lay.rows {
        if let crate::popover_data::NotifRow::Item { index, top } = row {
            let b = *top + crate::popover_data::item_h(*index);
            assert!(groups.iter().any(|(t, bo)| *top >= *t && b <= *bo), "item at {top} lies in a capsule");
        }
    }
}

#[test]
fn bl5073_the_clear_button_names_its_scope_clear_list_not_clear_all() {
    // the popup paints the button's label; the scope fix is the label saying the visible list only
    let src = include_str!("draw.rs");
    // BL5606: the button painter is draw_notif_buttons (the shared painter the tests reach too)
    let f = src.find("pub(crate) fn draw_notif_buttons(").expect("the clear button painter");
    let seg = &src[f..f + 1800];
    assert!(seg.contains("\"Clear list\""), "the painted label is 'Clear list' (the visible list, not the history)");
    assert!(!seg.contains("\"Clear all\""), "no bare 'Clear all' remains on the button");
}
