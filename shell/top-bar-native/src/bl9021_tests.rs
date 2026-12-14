//! BL9021 (defect/desktop-bar-loop64-top3): three non-material loop 64 defects on the bar and the notification centre, measured on the production painters in
//! both themes: the idle centre title is a title (not faint branding), "Clear list" is legible on its own destructive fill, and the notification group's
//! disclosure chevron and overflow dots are visible.
use super::*;
use sankasi_ui::theme::{contrast, Theme};

fn rgb_of(p: tiny_skia::PremultipliedColorU8) -> [u8; 3] {
    let p = p.demultiply();
    [p.red(), p.green(), p.blue()]
}

/// The idle "Sankasi OS" title keeps 4.5:1 against the bar's own base and sits within 20 % of the focused title's distance from it.
#[test]
fn bl9021_the_idle_centre_title_is_legible_not_faint() {
    for theme in [Theme::dark(), Theme::light()] {
        let base = theme.token("panel").unwrap_or(theme.panel);
        let idle = centre_title_ink(&theme, false);
        let focused = centre_title_ink(&theme, true);
        assert!(contrast(idle, base) >= 4.5, "dark={}: idle title {idle:?} on {base:?} is {:.2}:1", theme.dark, contrast(idle, base));
        let (ci, cf) = (contrast(idle, base), contrast(focused, base));
        assert!(ci >= cf * 0.8, "dark={}: idle {ci:.2}:1 is within 20 % of focused {cf:.2}:1", theme.dark);
        // and it is rendered: the title paints ink in that colour
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut image = Pixmap::new(200, 28).unwrap();
        draw_centre_title_tr(&mut text, &mut image, 0.0, 0.0, 200.0, 28.0, "Sankasi OS", idle, 1.0);
        assert!(image.pixels().iter().filter(|p| p.alpha() == 255).any(|p| rgb_of(*p) == idle), "dark={}: the title paints its ink", theme.dark);
    }
}

/// "Clear list": the label's strongest pixel holds 4.5:1 against the button's own fill, on a dark and on a light popover.
#[test]
fn bl9021_clear_list_is_legible_on_its_destructive_fill() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let (bx, by, bw, bh) = (20.0f32, 10.0, 120.0, 30.0);
            let mut pm = Pixmap::new((200.0 * scale) as u32, (60.0 * scale) as u32).unwrap();
            let panel = if theme.dark { [24u8, 26, 32] } else { [244, 246, 250] };
            pm.fill(tiny_skia::Color::from_rgba8(panel[0], panel[1], panel[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            draw_notif_buttons(&mut pm, &mut text, &theme, Some(((bx, by, bw, bh), false)), ((20.0, 100.0, 0.0, 0.0), ""), scale, false);
            // the fill: a pixel at the button's left inside, clear of the label
            let fill = rgb_of(pm.pixel(((bx + 8.0) * scale) as u32, ((by + bh / 2.0) * scale) as u32).unwrap());
            let mut best = 0.0f32;
            for y in (by * scale) as u32..((by + bh) * scale) as u32 {
                for x in ((bx + 20.0) * scale) as u32..((bx + bw - 20.0) * scale) as u32 {
                    best = best.max(contrast(rgb_of(pm.pixel(x, y).unwrap()), fill));
                }
            }
            assert!(best >= 4.5, "dark={} {scale}x: Clear list ink vs its fill {fill:?} is {best:.2}:1", theme.dark);
        }
    }
}

/// The notification group's chevron and overflow dots hold 4.5:1 against the card at 2x.
#[test]
fn bl9021_the_notification_group_chevron_and_dots_are_visible() {
    for theme in [Theme::dark(), Theme::light()] {
        let scale = 2.0f32;
        let pw = crate::popup::PopupKind::Notifications.width() as f32;
        let pad = crate::status_menu::PAD;
        let top = 8.0f32;
        let mut pm = Pixmap::new((pw * scale) as u32, ((top + crate::popover_data::NOTIF_GROUP_H + 4.0) * scale) as u32).unwrap();
        let panel = if theme.dark { [24u8, 26, 32] } else { [244, 246, 250] };
        pm.fill(tiny_skia::Color::from_rgba8(panel[0], panel[1], panel[2], 255));
        let mut t = crate::text::TextRenderer::new(13.0);
        let v = GroupRowView { app: "Tour", count: 50, expanded: false, top, icon: None, summary: None, unread: 0, age_secs: 0 };
        draw_notif_group_row(&mut pm, &mut t, &theme, false, pw, pad, &v, (theme.fg, theme.token("text_secondary").unwrap_or(theme.mut_), theme.hover, theme.accent), scale);
        let best = |cx: f32, cy: f32| -> f32 {
            let mut b = 0.0f32;
            for y in ((cy - 8.0) * scale) as u32..((cy + 8.0) * scale) as u32 {
                for x in ((cx - 8.0) * scale) as u32..((cx + 8.0) * scale) as u32 {
                    b = b.max(contrast(rgb_of(pm.pixel(x, y).unwrap()), panel));
                }
            }
            b
        };
        let h = crate::popover_data::NOTIF_GROUP_H;
        let chevron = best(pad + 10.0, top + h / 2.0);
        let (ox, oy, ow, oh) = crate::popover_data::notif_group_overflow_rect(pw, top);
        let dots = best(ox + ow / 2.0, oy + oh / 2.0);
        assert!(chevron >= 4.5, "dark={}: the chevron holds {chevron:.2}:1", theme.dark);
        assert!(dots >= 4.5, "dark={}: the overflow dots hold {dots:.2}:1", theme.dark);
    }
}
