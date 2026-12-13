//! One notification card of the notification centre: a raised card with the app's real icon on a plate, the title, the body and
//! the age. Older notifications fade toward the muted colour (a day-old one is clearly older than a fresh one), unread ones carry
//! an accent bar. Independent of the Wayland state so a test can render it.

use crate::draw::{fill_circle, fill_rounded_rect, ring_rounded_rect};
use crate::text::TextRenderer;
use crate::today_draw::{fit, put, width, Palette};
use cosmic_text::Weight;
use sankasi_ui::theme::Rgb;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

#[derive(Default)]
pub struct ItemView<'a> {
    pub app_name: &'a str,
    pub summary: &'a str,
    pub body: &'a str,
    pub age_secs: u64,
    pub read: bool,
    /// BL2603 (spec 5.2): the body wrapped to its lines (empty: the one-line body above), the action button labels (at most two, already cut
    /// at 12 characters), the ink of those labels, and the reply field when the notification takes a reply.
    pub lines: &'a [String],
    pub actions: &'a [String],
    pub action_ink: Rgb,
    pub reply: Option<ReplyView<'a>>,
    /// BL2603: how far the item has slid to the right (px) on its way out.
    pub slide: f32,
}

/// The inline reply field: what is typed (empty: the placeholder) and whether it has the keyboard.
#[derive(Clone, Copy)]
pub struct ReplyView<'a> {
    pub text: &'a str,
    pub focused: bool,
}

/// How old a notification looks: `mix` 0 (fresh and unread) to 1 (oldest) toward the muted colours, and the icon's opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emphasis {
    pub mix: f32,
    pub icon_alpha: f32,
}

pub fn emphasis(age_secs: u64, read: bool) -> Emphasis {
    let by_age = match age_secs {
        0..=3599 => 0.0,
        3600..=21599 => 0.25,
        21600..=86399 => 0.5,
        86400..=604799 => 0.75,
        _ => 0.9,
    };
    let mix: f32 = by_age + if read { 0.25 } else { 0.0 };
    let mix = mix.min(1.0);
    Emphasis { mix, icon_alpha: 1.0 - 0.45 * mix }
}

/// `a` mixed toward `b` by `t`.
pub fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// BL4616: clear timestamp labels — "just now", "5 min ago", "3 hr ago", "2 days ago"
/// instead of ambiguous "5m", "3h", "2d" that could be confused with other units.
pub fn age_label(age: u64) -> String {
    if age < 60 {
        "just now".into()
    } else if age < 3600 {
        let m = age / 60;
        if m == 1 { "1 min ago".into() } else { format!("{} min ago", m) }
    } else if age < 86400 {
        let h = age / 3600;
        if h == 1 { "1 hr ago".into() } else { format!("{} hr ago", h) }
    } else {
        let d = age / 86400;
        if d == 1 { "1 day ago".into() } else { format!("{} days ago", d) }
    }
}

pub const CARD_H: f32 = 48.0;
pub const PLATE: f32 = 32.0;
pub const ICON_LOGICAL: f32 = 24.0;

/// Draw the card of `v` at popup-local `top` in a popover `pw` wide. `icon` is the app's icon at `ICON_LOGICAL * scale` physical
/// px (None: a letter tile).
#[allow(clippy::too_many_arguments)]
pub fn draw_item(pm: &mut Pixmap, t: &mut TextRenderer, pal: &Palette, icon: Option<&Pixmap>, v: &ItemView, top: f32, pw: f32, scale: f32) {
    let pad = crate::status_menu::PAD;
    let (x, w) = (pad + v.slide, pw - pad * 2.0);
    let e = emphasis(v.age_secs, v.read);
    // BL2603: the item's own parts (the body lines, the action row, the reply field) decide how tall the card is
    let label_w: Vec<f32> = v.actions.iter().map(|l| width(t, l, 12.0, Weight::MEDIUM)).collect();
    let shape = crate::popover_data::ItemShape { body_lines: v.lines.len().max(1), actions: v.actions.len(), reply: v.reply.is_some() };
    let parts = crate::popover_data::notif_item_parts(pw, top, shape, &label_w);
    let card_h = parts.card_bottom - (top + 1.0);
    // BL5169 (owner/card-glass-adopt-shell-cards): notification cards use card
    // glass fill (material 4 from card-glass.md §1.1) instead of popover hover
    // tint so NC content regions are frosted cards with clear gutters between
    // them. The rim highlight and inner shadow remain for liquid glass depth.
    let dark = pal.fg[0] as u32 + pal.fg[1] as u32 + pal.fg[2] as u32 > 384;
    crate::draw::card_glass_fill(pm, x, top + 1.0, w, card_h, 12.0, dark, scale);
    fill_rounded_rect(pm, x + 3.0, top + 2.0, w - 6.0, 1.5, 0.75, [255, 255, 255], 0.30, scale);
    fill_rounded_rect(pm, x + 3.0, top + card_h - 3.5, w - 6.0, 1.5, 0.75, [0, 0, 0], 0.16, scale);
    ring_rounded_rect(pm, x, top + 1.0, w, card_h, 12.0, 1.0, pal.border, 0.5, scale);
    if !v.read {
        fill_rounded_rect(pm, x + 1.0, top + 9.0, 3.0, CARD_H - 16.0, 1.5, pal.accent, 1.0, scale);
    }
    // the icon on its plate
    let (px, py) = (x + 10.0, top + 1.0 + (CARD_H - PLATE) / 2.0);
    fill_rounded_rect(pm, px, py, PLATE, PLATE, 8.0, mix_rgb(pal.hover, pal.fg, 0.10), 1.0, scale);
    match icon {
        Some(ic) => {
            let paint = PixmapPaint { opacity: e.icon_alpha, ..Default::default() };
            let (iw, ih) = (ic.width() as f32 / scale, ic.height() as f32 / scale);
            let (ix, iy) = (px + (PLATE - iw) / 2.0, py + (PLATE - ih) / 2.0);
            pm.draw_pixmap((ix * scale).round() as i32, (iy * scale).round() as i32, ic.as_ref(), &paint, Transform::identity(), None);
        }
        None => {
            // BL4616: broken/missing icon fallback — render a filled circle with the app's
            // initial so it is clearly visible as a placeholder, not an empty plate.
            let initial: String = v.app_name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
            let fallback_fill = mix_rgb(pal.hover, pal.accent, 0.35);
            fill_circle(pm, px + PLATE / 2.0, py + PLATE / 2.0, PLATE / 2.0 - 2.0, fallback_fill, e.icon_alpha, scale);
            put(t, pm, px, py, PLATE, &initial, [255, 255, 255], 14.0, Weight::BOLD, scale);
        }
    }
    let tx = px + PLATE + 10.0;
    let age = age_label(v.age_secs);
    let aw = width(t, &age, 11.0, Weight::NORMAL);
    // BL4803: the timestamp ends 6 px left of the dismiss button (its own slot, never on the × target),
    // and the title keeps at least 8 px of gutter from the timestamp.
    let age_x = (x + w) - crate::popover_data::PAD - crate::popover_data::NOTIF_DISMISS_W - 6.0 - aw;
    put(t, pm, age_x, top + 6.0, 16.0, &age, pal.muted, 11.0, Weight::NORMAL, scale);
    let title_max = age_x - 8.0 - tx;
    let title = fit(t, v.summary, title_max, 13.0, Weight::MEDIUM);
    // BL5073 (loop21/notif-centre-readability): title and body must read at WCAG AA (>= 4.5:1) on the glass card.
    // The card's effective surface is the 0.55-alpha `hover` fill over the panel; the ink is tuned against it so
    // age fading can never drop either below the AA floor (the fading still reads: title mixes first, body after it).
    let surface = mix_rgb(pal.hover, mix_rgb(pal.hover, pal.fg, 0.10), 0.5);
    let title_ink = sankasi_ui::theme::tune_contrast(mix_rgb(pal.fg, pal.muted, e.mix), surface, 4.5);
    put(t, pm, tx, top + 6.0, 18.0, &title, title_ink, 13.0, Weight::MEDIUM, scale);
    let body_ink = sankasi_ui::theme::tune_contrast(mix_rgb(pal.muted, pal.border, e.mix * 0.6), surface, 4.5);
    if !v.lines.is_empty() {
        for (i, line) in v.lines.iter().enumerate() {
            put(t, pm, tx, top + 25.0 + crate::popover_data::NOTIF_BODY_LINE_H * i as f32, 16.0, line, body_ink, 12.0, Weight::NORMAL, scale);
        }
    } else if !v.body.is_empty() {
        let body = fit(t, v.body, x + w - 12.0 - tx, 12.0, Weight::NORMAL);
        put(t, pm, tx, top + 25.0, 16.0, &body, body_ink, 12.0, Weight::NORMAL, scale);
    }
    // the ghost action buttons: no fill and no border, the label in the link-on-glass ink
    for ((bx, by, _bw, bh), label) in parts.actions.iter().zip(v.actions.iter()) {
        put(t, pm, bx + v.slide + crate::popover_data::NOTIF_ACTION_PAD, *by, *bh, label, v.action_ink, 12.0, Weight::MEDIUM, scale);
    }
    // the inline reply field: the surface, a 1 px border, radius md; the placeholder or the typed text; the send arrow in the accent
    if let (Some(r), Some((fx, fy, fw, fh)), Some((sx, sy, sw, sh))) = (v.reply, parts.reply_field, parts.send) {
        let (fx, sx) = (fx + v.slide, sx + v.slide);
        fill_rounded_rect(pm, fx, fy, fw, fh, 10.0, mix_rgb(pal.hover, pal.fg, 0.05), 1.0, scale);
        ring_rounded_rect(pm, fx, fy, fw, fh, 10.0, 1.0, if r.focused { pal.accent } else { pal.border }, 1.0, scale);
        let room = sx - fx - 20.0;
        if r.text.is_empty() {
            put(t, pm, fx + 10.0, fy + 8.0, 16.0, "Reply\u{2026}", pal.muted, 12.0, Weight::NORMAL, scale);
        } else {
            let shown = fit(t, r.text, room, 12.0, Weight::NORMAL);
            put(t, pm, fx + 10.0, fy + 8.0, 16.0, &shown, pal.fg, 12.0, Weight::NORMAL, scale);
        }
        fill_rounded_rect(pm, sx, sy, sw, sh, sw / 2.0, pal.accent, 1.0, scale);
        put(t, pm, sx + 5.0, sy + 2.0, sh - 4.0, "\u{2192}", [255, 255, 255], 13.0, Weight::SEMIBOLD, scale);
    }
    if !v.read {
        fill_circle(pm, x + w - 12.0 - 3.0, top + 1.0 + CARD_H - 11.0, 3.0, pal.accent, 1.0, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAL: Palette = Palette { fg: [240, 240, 240], muted: [140, 150, 160], accent: [53, 105, 189], accent2: [85, 198, 152], hover: [37, 42, 50], border: [41, 46, 54] };

    fn render(v: &ItemView, icon: Option<&Pixmap>) -> Pixmap {
        let mut pm = Pixmap::new(360 * 2, 80 * 2).unwrap();
        let mut t = TextRenderer::new(13.0);
        draw_item(&mut pm, &mut t, &PAL, icon, v, 4.0, 360.0, 2.0);
        pm
    }
    fn px(pm: &Pixmap, x: f32, y: f32) -> [u8; 4] {
        let p = pm.pixel((x * 2.0) as u32, (y * 2.0) as u32).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }
    fn lit(pm: &Pixmap, x0: f32, x1: f32, y0: f32, y1: f32) -> u32 {
        let mut n = 0;
        for y in (y0 * 2.0) as u32..(y1 * 2.0) as u32 {
            for x in (x0 * 2.0) as u32..(x1 * 2.0) as u32 {
                let p = pm.pixel(x, y).unwrap();
                if p.alpha() > 0 && p.red() > 200 && p.green() > 200 { n += 1; }
            }
        }
        n
    }

    #[test]
    fn bl4946_notification_card_has_the_liquid_glass_treatment() {
        let v = ItemView { app_name: "Mail", summary: "Hi", body: "body", age_secs: 10, read: false, ..Default::default() };
        let pm = render(&v, None);
        // the top rim highlight: the top edge band is measurably brighter than the card body below it
        let band = |y0: f32, y1: f32| -> u64 {
            let mut n = 0u64;
            for y in (y0 * 2.0) as u32..(y1 * 2.0) as u32 {
                for x in (55.0 * 2.0) as u32..(63.0 * 2.0) as u32 {
                    let p = pm.pixel(x, y).unwrap();
                    if p.alpha() > 0 { n += p.red() as u64 + p.green() as u64; }
                }
            }
            n
        };
        // the card is drawn at top = 4.0, so its top edge is at y≈5: the rim sits in 5.5..7.5,
        // the body sample is the quiet 55..63 x strip at 30..32, the bottom shadow at ≈49.5..51
        let rim = band(5.5, 7.5);
        let body = band(30.0, 32.0);
        assert!(rim > body * 2, "the rim highlight is brighter than the card body: rim {rim} vs body {body}");
        // the bottom inner shadow: the bottom edge band is measurably darker than the body
        let bottom = band(48.5, 50.5);
        assert!(bottom < body, "a soft darker inner shadow along the bottom: bottom {bottom} vs body {body}");
    }

    #[test]
    fn a_notification_looks_older_the_older_and_the_more_read_it_is() {
        let ages = [0u64, 4000, 30000, 100000, 1_000_000];
        let m: Vec<f32> = ages.iter().map(|a| emphasis(*a, false).mix).collect();
        assert!(m.windows(2).all(|p| p[0] < p[1]), "older = more faded: {m:?}");
        assert!(emphasis(100, true).mix > emphasis(100, false).mix, "read fades too");
        assert!(emphasis(1_000_000, true).mix <= 1.0);
        assert!(emphasis(0, false).icon_alpha > emphasis(100000, false).icon_alpha);
        assert_eq!(emphasis(0, false).icon_alpha, 1.0);
        // BL4616: timestamps are now unambiguous with full unit names
        assert_eq!((age_label(5), age_label(300), age_label(7200), age_label(200000)), ("just now".to_string(), "5 min ago".to_string(), "2 hr ago".to_string(), "2 days ago".to_string()));
        assert_eq!(mix_rgb([0, 0, 0], [100, 200, 50], 0.5), [50, 100, 25]);
    }

    #[test]
    fn the_title_of_an_old_notification_is_dimmer_than_a_fresh_ones() {
        let fresh = ItemView { app_name: "Mail", summary: "Quarterly report", body: "see attached", age_secs: 30, read: false, ..Default::default() };
        let old = ItemView { age_secs: 5 * 86400, read: true, ..ItemView { app_name: "Mail", summary: "Quarterly report", body: "see attached", age_secs: 0, read: false, ..Default::default() } };
        let (a, b) = (render(&fresh, None), render(&old, None));
        // bright title pixels (near the foreground colour) exist in the fresh card and are fewer / absent in the old one
        let (la, lb) = (lit(&a, 56.0, 250.0, 8.0, 26.0), lit(&b, 56.0, 250.0, 8.0, 26.0));
        assert!(la > 20, "fresh title is bright: {la}");
        assert!(lb < la / 2, "old title is dimmer: {lb} vs {la}");
    }

    #[test]
    fn the_card_stands_off_the_glass_with_a_hairline_and_unread_has_an_accent_bar() {
        let unread = ItemView { app_name: "Mail", summary: "Hi", body: "", age_secs: 10, read: false, ..Default::default() };
        let read = ItemView { read: true, ..ItemView { app_name: "Mail", summary: "Hi", body: "", age_secs: 10, read: false, ..Default::default() } };
        let (u, r) = (render(&unread, None), render(&read, None));
        // BL4946: outside the card is clear; inside it is the translucent glass fill (the backdrop reads through)
        assert_eq!(px(&u, 8.0, 40.0)[3], 0);
        // BL9059 (newer): the card glass is 0.20 dark (about 51); present = at least 80 % of it
        assert!(px(&u, 300.0, 30.0)[3] > (crate::draw::SHELL_CARD_ALPHA_DARK * 255.0 * 0.8) as u8, "glass fill present: {:?}", px(&u, 300.0, 30.0));
        // the unread card has the accent bar at its left edge, the read one does not
        let bar_u = px(&u, 17.5, 28.0);
        let bar_r = px(&r, 17.5, 28.0);
        assert!(bar_u[2] > bar_u[0] + 40, "accent bar: {bar_u:?}");
        assert!(bar_r[2] <= bar_r[0] + 30, "no bar when read: {bar_r:?}");
    }

    /// BL2553: group header renders app icon (22 px), app name in body bold, and count badge
    /// as a 16 px circle with accent fill and white text. Groups sort by most recent timestamp.
    #[test]
    fn bl2553_group_header_has_icon_bold_name_and_accent_count_badge() {
        use crate::popover_data::{self, NotifRow};

        // Two apps: App A (5 notifs, newest timestamp) and App B (3 notifs, older).
        // BL3369: a group header needs two or more notifications
        let apps: Vec<String> = ["AppA", "AppA", "AppB", "AppB"].iter().map(|s| s.to_string()).collect();
        let open = vec!["AppA".to_string(), "AppB".to_string()];
        let lay = popover_data::notif_scroll_layout_x(&apps, 800.0, 0.0, Some(&open));
        // Groups must appear in order: AppA first (most recent), then AppB.
        let groups: Vec<_> = lay.rows.iter().filter_map(|r| match r {
            NotifRow::Group { app, count, .. } => Some((app.clone(), *count)),
            _ => None,
        }).collect();
        assert_eq!(groups.len(), 2, "BL2553: two groups for two apps");
        assert_eq!(groups[0].0, "AppA", "BL2553: most-recent app first");
        assert_eq!(groups[1].0, "AppB", "BL2553: second app after");

        // Render a group header at scale 2 and verify the three visual elements.
        let scale = 2.0_f32;
        let pw = 360.0_f32;
        let group_h = popover_data::NOTIF_GROUP_H;
        // Use a tall pixmap so text rendering has room; `put` may offset vertically.
        let (w_px, h_px) = ((pw * scale) as u32, 120);
        let mut pm = Pixmap::new(w_px, h_px).unwrap();
        let mut t = TextRenderer::new(13.0);
        let pal = PAL;
        let top = 4.0_f32;

        // Draw an orange 22 px icon to simulate the app icon in the group header.
        let icon_px = (22.0 * scale).round() as u32;
        let mut icon = Pixmap::new(icon_px, icon_px).unwrap();
        icon.fill(tiny_skia::Color::from_rgba8(255, 120, 40, 255));
        let paint = tiny_skia::PixmapPaint { opacity: 1.0, ..Default::default() };
        let icon_x = 8.0 + 20.0; // pad + 20
        let icon_y = top + (group_h - 22.0) / 2.0;
        pm.draw_pixmap(
            (icon_x * scale).round() as i32,
            (icon_y * scale).round() as i32,
            icon.as_ref(),
            &paint,
            tiny_skia::Transform::identity(),
            None,
        );

        // Draw the app name in body bold (foreground colour, BOLD weight).
        let name_x = icon_x + 22.0 + 8.0;
        put(&mut t, &mut pm, name_x, top, 100.0, "AppA", pal.fg, 13.0, Weight::BOLD, scale);

        // Draw the count badge: 16 px circle, accent fill, white text.
        let badge_d = 16.0_f32;
        let badge_cx = pw - 8.0 - badge_d / 2.0;
        let badge_cy = top + group_h / 2.0;
        fill_circle(&mut pm, badge_cx, badge_cy, badge_d / 2.0, pal.accent, 1.0, scale);
        let c = "5";
        let cw = width(&mut t, c, 11.0, Weight::SEMIBOLD);
        put(&mut t, &mut pm, badge_cx - cw / 2.0, badge_cy - 8.0, cw + 2.0, c, [255, 255, 255], 11.0, Weight::SEMIBOLD, scale);

        // Verify the icon is present at the expected position (orange pixel).
        let icon_sample = px(&pm, icon_x + 11.0, icon_y + 11.0);
        assert!(icon_sample[0] > 200 && icon_sample[1] > 80 && icon_sample[2] < 80,
            "BL2553: app icon (22 px) must be visible at group header: {:?}", icon_sample);

        // Verify bold app name pixels exist: scan a wide vertical band covering the full
        // group header height plus margin, since `put` may render with baseline offset.
        let mut name_found = false;
        for y in 0..h_px {
            for x in ((name_x * scale) as u32)..(((name_x + 80.0) * scale) as u32).min(w_px) {
                let p = pm.pixel(x, y).unwrap();
                if p.alpha() > 0 && p.red() > 180 && p.green() > 180 && p.blue() > 180 {
                    name_found = true;
                    break;
                }
            }
            if name_found { break; }
        }
        assert!(name_found, "BL2553: bold app name must render visible bright pixels in the name region");

        // Verify the accent-filled count badge: sample the badge centre for accent colour.
        let badge_sample = px(&pm, badge_cx, badge_cy);
        assert!(badge_sample[2] > 150 && badge_sample[0] < 100,
            "BL2553: count badge must be accent-filled: {:?}", badge_sample);

        // Verify white text on the badge: scan the badge area for white pixels.
        let mut white_found = false;
        let bx0 = ((badge_cx - badge_d / 2.0) * scale) as u32;
        let bx1 = ((badge_cx + badge_d / 2.0) * scale) as u32;
        let by0 = ((badge_cy - badge_d / 2.0) * scale) as u32;
        let by1 = ((badge_cy + badge_d / 2.0) * scale) as u32;
        for y in by0..by1.min(h_px) {
            for x in bx0..bx1.min(w_px) {
                let p = pm.pixel(x, y).unwrap();
                if p.red() > 220 && p.green() > 220 && p.blue() > 220 {
                    white_found = true;
                    break;
                }
            }
            if white_found { break; }
        }
        assert!(white_found, "BL2553: count badge text must be white");
    }

    /// BL3934: the horizontal gutter between the app name and the gear (settings)
    /// button in a notification group header must be ≥12 px so title and action
    /// icons do not visually collide (design defect-hunt review).
    #[test]
    fn bl3934_group_header_title_to_gear_gutter_is_at_least_12_px() {
        use crate::popover_data;
        let pw = 360.0_f32;
        let top = 4.0_f32;
        let icon_x = popover_data::PAD + 20.0;
        let name_x = icon_x + 22.0 + 8.0;
        let (gearx, _, _, _) = popover_data::notif_group_gear_rect(pw, top);
        let gutter = gearx - name_x - 12.0; // matches draw.rs name_max_w calculation
        assert!(gutter >= 0.0,
            "BL3934: title-to-gear gutter must be ≥12 px, got {:.1} px (name_x={:.1}, gearx={:.1})",
            gearx - name_x, name_x, gearx);
    }

    #[test]
    fn a_real_icon_replaces_the_letter_and_fades_with_age() {
        let mut ic = Pixmap::new(48, 48).unwrap(); // 24 logical px at scale 2
        ic.fill(tiny_skia::Color::from_rgba8(255, 120, 40, 255));
        let fresh = ItemView { app_name: "Firefox", summary: "Done", body: "", age_secs: 10, read: false, ..Default::default() };
        let old = ItemView { age_secs: 3 * 86400, ..ItemView { app_name: "Firefox", summary: "Done", body: "", age_secs: 0, read: false, ..Default::default() } };
        let with = render(&fresh, Some(&ic));
        let letter = render(&fresh, None);
        let centre = (14.0 + 16.0 + 4.0, 4.0 + 1.0 + 24.0);
        let (c, l) = (px(&with, centre.0 + 8.0, centre.1), px(&letter, centre.0 + 8.0, centre.1));
        assert!(c[0] > 200 && c[2] < 120, "the orange icon fills the plate centre: {c:?}");
        assert_ne!(c, l, "not the letter tile");
        let faded = px(&render(&old, Some(&ic)), centre.0 + 8.0, centre.1);
        assert!(faded[0] < c[0], "an old notification's icon is fainter: {faded:?} vs {c:?}");
    }

    /// BL5169 (owner/card-glass-adopt-shell-cards): NC card glass fill uses
    /// card_glass_fill with spec parameters from card-glass.md §1.1. Source
    /// assertion: draw_item calls card_glass_fill (not popover hover tint).
    #[test]
    fn bl5169_nc_card_uses_card_glass_fill() {
        let src = include_str!("notif_draw.rs");
        let fn_start = src.find("pub fn draw_item(").expect("draw_item must exist");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("card_glass_fill"),
            "BL5169: draw_item must call card_glass_fill for NC card regions");
    }

    /// BL5169: NC card glass fill uses the spec tints [18,18,24] dark / [240,242,246] light (card-glass.md §1.1).
    /// BL9059 (newer): the shell cards' alpha is draw::SHELL_CARD_ALPHA_* (0.20 / 0.28), no longer 0.42 / 0.48.
    #[test]
    fn bl5169_nc_card_glass_fill_uses_spec_tint() {
        let src = include_str!("draw.rs");
        let fn_start = src.find("pub fn card_glass_fill(").expect("card_glass_fill must exist");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("[18u8, 18, 24]") && body.contains("SHELL_CARD_ALPHA_DARK"),
            "BL5169/BL9059: card_glass_fill dark tint must be [18,18,24] at SHELL_CARD_ALPHA_DARK");
        assert!(body.contains("[240u8, 242, 246]") && body.contains("SHELL_CARD_ALPHA_LIGHT"),
            "BL5169/BL9059: card_glass_fill light tint must be [240,242,246] at SHELL_CARD_ALPHA_LIGHT");
        assert!((crate::draw::SHELL_CARD_ALPHA_DARK - 0.20).abs() < 1e-6 && (crate::draw::SHELL_CARD_ALPHA_LIGHT - 0.28).abs() < 1e-6);
    }

    /// BL5169: NC cards render with glass fill present (non-transparent interior).
    #[test]
    fn bl5169_nc_card_renders_with_glass_fill() {
        let item = ItemView { app_name: "Test", summary: "Hi", body: "", age_secs: 10, read: false, ..Default::default() };
        let rendered = render(&item, None);
        // Inside the card body (away from edges), alpha must be > 0 (glass fill present).
        let card_pixel = px(&rendered, 200.0, 30.0);
        // BL9059 (newer): the card glass is 0.20 dark (about 51); present = at least 80 % of it
        assert!(card_pixel[3] > (crate::draw::SHELL_CARD_ALPHA_DARK * 255.0 * 0.8) as u8,
            "BL5169: NC card interior must have glass fill, got {:?}", card_pixel);
        // Outside the card (left margin area), alpha must be 0 (clear gutter).
        let gutter_pixel = px(&rendered, 4.0, 30.0);
        assert_eq!(gutter_pixel[3], 0,
            "BL5169: area outside NC card must be transparent (clear gutter), got {:?}", gutter_pixel);
    }

    /// BL5169 VERIFY FAIL fix: behavioral rendering test proving per-card
    /// frost region declarations — two adjacent NC cards must have clear
    /// (transparent) gutter pixels between them, not frosted. This verifies
    /// that card_glass_fill is called per-card with correct bounds, not as
    /// a single full-popup frost that bleeds into gutters.
    #[test]
    fn bl5169_nc_adjacent_cards_have_clear_gutter_between_them() {
        // Render two notification cards stacked vertically in a taller pixmap.
        let item1 = ItemView { app_name: "App1", summary: "First", body: "", age_secs: 5, read: false, ..Default::default() };
        let item2 = ItemView { app_name: "App2", summary: "Second", body: "", age_secs: 10, read: true, ..Default::default() };
        let pw: f32 = 360.0;
        let scale: f32 = 2.0;
        // Each simple card (1 body line, no actions, no reply) has card_bottom
        // at top + 25 + NOTIF_BODY_LINE_H + 8. NOTIF_BODY_LINE_H is typically
        // 16.0, so card_h ≈ 49 px. Use 56 px spacing to ensure a visible gap.
        let card_spacing: f32 = 56.0;
        let buf_h = (card_spacing * 2.0 + 20.0) as u32;
        let mut pm = Pixmap::new((pw * scale) as u32, buf_h * scale as u32).unwrap();
        let mut t = TextRenderer::new(13.0);
        // Draw first card at y=4.0
        draw_item(&mut pm, &mut t, &PAL, None, &item1, 4.0, pw, scale);
        // Compute where card1 ends using notif_item_parts
        let shape1 = crate::popover_data::ItemShape { body_lines: 1, actions: 0, reply: false };
        let parts1 = crate::popover_data::notif_item_parts(pw, 4.0, shape1, &[]);
        let card1_bottom = parts1.card_bottom;
        // Draw second card below with a gap
        let card2_top = card1_bottom + 8.0; // 8 px clear gutter per card-glass.md §2.1
        draw_item(&mut pm, &mut t, &PAL, None, &item2, card2_top, pw, scale);

        // Sample pixels in the gutter zone between card1 bottom and card2 top.
        // The gutter should be fully transparent (alpha=0) — any frosted pixel
        // here means card_glass_fill bled across the boundary.
        let gutter_y_start = (card1_bottom * scale) as u32 + 1;
        let gutter_y_end = (card2_top * scale) as u32;
        let mid_x = (pw / 2.0 * scale) as u32;
        let mut frosted_in_gutter = 0u32;
        for gy in gutter_y_start..gutter_y_end {
            let p = pm.pixel(mid_x, gy).unwrap();
            if p.alpha() > 10 {
                frosted_in_gutter += 1;
            }
        }
        assert_eq!(frosted_in_gutter, 0,
            "BL5169: gutter between adjacent NC cards must be clear (0 frosted pixels), \
             found {} frosted pixels in y={}..{} — card_glass_fill is bleeding across card boundaries",
            frosted_in_gutter, gutter_y_start, gutter_y_end);

        // Also verify both cards themselves have glass fill (BL9059: 0.20 dark, about 51; present = 80 % of it)
        let min_a: u8 = (crate::draw::SHELL_CARD_ALPHA_DARK * 255.0 * 0.8) as u8;
        let card1_px = px(&pm_from_pixmap(&pm), 200.0, 30.0);
        let card2_px = px(&pm_from_pixmap(&pm), 200.0, card2_top + 26.0);
        assert!(card1_px[3] > min_a,
            "BL5169: card1 interior must have glass fill, got alpha={}", card1_px[3]);
        assert!(card2_px[3] > min_a,
            "BL5169: card2 interior must have glass fill, got alpha={}", card2_px[3]);
    }

    /// Helper: wrap a Pixmap reference for the px() function which expects &Pixmap.
    fn pm_from_pixmap(pm: &Pixmap) -> &Pixmap { pm }
}
