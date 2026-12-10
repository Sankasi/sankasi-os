//! The Trash view's header strip: "Trash - N items" and the Empty Trash button. Shown only while the window is in the
//! Trash folder; the button opens the confirmation sheet (never erases by itself).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::controls::{add, Act};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// BL4400: the restoration offer is a dismissible 48 px banner (desktop-review-4dec.md).
pub const HEIGHT: i32 = 36; // BL4513: compact banner (was 48)
const BTN_W: u32 = 112;
const BTN_H: u32 = 26;
/// FX8 danger (#D76E7B).
const DANGER: [u8; 3] = [0xD7, 0x6E, 0x7B];

pub fn height(show: bool) -> i32 {
    if show { HEIGHT } else { 0 }
}

/// "Trash - 3 items" / "Trash is empty".
pub fn title(count: usize) -> String {
    match count {
        0 => "Trash is empty".to_string(),
        1 => "Trash \u{b7} 1 item".to_string(),
        n => format!("Trash \u{b7} {n} items"),
    }
}

/// What the Trash does with items (FX10: retention is stated, not implied).
pub fn note() -> &'static str {
    "Items stay here until you empty the Trash"
}

/// BL1846: the note under the title: it names the retention rule in force.
pub fn rule_note() -> String {
    crate::trash_service::load().note()
}

/// Draw the strip at (x, y, w) and register the Empty Trash control (only when there is something to erase).
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, count: usize, selected: bool) {
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let input = crate::layout::input_fill(theme, surface);
    buf.fill_rect(x, y, w, HEIGHT as u32, crate::layout::band_bg(theme));
    // BL3963: removed bottom-edge divider; spacing alone separates banner from content below.
    let base = sankasi_toolkit::text::baseline_for_row(font, y, HEIGHT as u32);
    let t = title(count);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 16, base, &t, theme.fg);
    let _tw = font.measure(&t).ceil() as i32;
    let (bx, by) = (x + w as i32 - 12 - BTN_W as i32, y + (HEIGHT - BTN_H as i32) / 2);
    let on = count > 0;
    buf.fill_rounded_rect(bx, by, BTN_W, BTN_H, 13, if on { DANGER } else { input });
    let label = "Empty Trash";
    let lw = font.measure(label);
    let base = sankasi_toolkit::text::baseline_for_row(font, by, BTN_H);
    sankasi_toolkit::text::draw_text_baseline(buf, font, bx + ((BTN_W as f32 - lw) / 2.0) as i32, base, label, if on { [255, 255, 255] } else { muted });
    if on {
        add(bx, by, BTN_W, BTN_H, Act::TrashEmpty);
    }
    // BL1845: Restore (what is selected) and Restore all as quiet text controls
    // beside the danger action (BL4936: text, not filled pills, keeps the band calm).
    let quiet = |buf: &mut Renderer, font: &mut FontCache, bx: i32, label: &str, on: bool, act: Act| {
        let lw = font.measure(label).ceil() as i32;
        let base = sankasi_toolkit::text::baseline_for_row(font, by, BTN_H);
        let colour = if on { theme.fg } else { muted };
        sankasi_toolkit::text::draw_text_baseline(buf, font, bx, base, label, colour);
        if on {
            add(bx - 4, by, (lw + 8) as u32, BTN_H as u32, act);
        }
    };
    quiet(buf, font, bx - 8 - BTN_W as i32, "Restore all", count > 0, Act::TrashRestoreAll);
    quiet(buf, font, bx - 8 - BTN_W as i32 - 16 - font.measure("Restore all").ceil() as i32 - 8, "Restore", selected && count > 0, Act::TrashRestore);
}

/// BL1765: the inline "sign in again" strip for a location whose provider sign-in expired.
pub fn draw_auth(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, message: &str) {
    let _surface = theme.token("surface").unwrap_or(theme.bg);
    buf.fill_rect(x, y, w, HEIGHT as u32, crate::layout::band_bg(theme));
    // BL3963: removed bottom-edge divider; spacing alone separates auth banner from content.
    let base = sankasi_toolkit::text::baseline_for_row(font, y, HEIGHT as u32);
    let (bx, by) = (x + w as i32 - 12 - BTN_W as i32, y + (HEIGHT - BTN_H as i32) / 2);
    let max = (bx - x - 36).max(40);
    let mut text = format!("\u{26A0} {message}");
    while font.measure(&text) > max as f32 && text.chars().count() > 8 {
        text.pop();
    }
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 16, base, &text, DANGER);
    buf.fill_rounded_rect(bx, by, BTN_W, BTN_H, 13, theme.token("accent").unwrap_or([53, 105, 189]));
    let label = "Sign in again";
    let lw = font.measure(label);
    let base = sankasi_toolkit::text::baseline_for_row(font, by, BTN_H);
    sankasi_toolkit::text::draw_text_baseline(buf, font, bx + ((BTN_W as f32 - lw) / 2.0) as i32, base, label, [255, 255, 255]);
    add(bx, by, BTN_W, BTN_H, Act::SignInAgain);
}

/// BL1917: the persistent Root mode banner.
pub fn draw_root(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, text: &str) {
    let warn = theme.token("warn").unwrap_or(theme.warn);
    buf.fill_rect(x, y, w, HEIGHT as u32, sankasi_toolkit::anim::mix(theme.token("surface").unwrap_or(theme.bg), warn, 0.18));
    // BL3963: removed bottom-edge divider; spacing alone separates root banner from content.
    let base = sankasi_toolkit::text::baseline_for_row(font, y, HEIGHT as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 16, base, &format!("\u{26A0} {text}"), theme.fg);
}

/// BL4425: the session offer's pill inside its 48 px band: 8 px in from the sides, 4 px from the top and the bottom (so the band meets the toolbar and its
/// divider with no seam), `sm` radius.
pub const PILL_RADIUS: u32 = 6;
pub fn session_pill(x: i32, y: i32, w: u32) -> (i32, i32, u32, u32) {
    (x + 8, y + 4, w.saturating_sub(16), (HEIGHT - 8) as u32)
}

/// BL4458 (design core review: "Restore your last tab?" ran behind "Restore" at tiled widths): where the offer's parts sit for a band `w` wide. The pill is as wide as
/// what it says; when the window is too narrow for all of it, parts go in this order until it fits: "Restore every time" becomes "Always", the question goes, then
/// "Always" goes (Restore and the close button always stay). Nothing is ever drawn outside the pill, and the pill never leaves the band.
#[derive(Clone, Debug)]
pub struct SessionLayout {
    /// the pill: x, y, w, h
    pub pill: (i32, i32, u32, u32),
    /// the question: its x and text (None when the window is too narrow for it)
    pub question: Option<(i32, String)>,
    /// Restore: x, w
    pub restore: (i32, u32),
    /// the remembered Restore: x, w and its label (None at the narrowest)
    pub every: Option<(i32, u32, String)>,
    /// BL4795: the restore-preference switch: x, w (None only at the very narrowest, after
    /// the question and the label have both given up)
    pub switch: Option<(i32, u32)>,
    /// the close button: x, w
    pub close: (i32, u32),
}

pub fn session_layout(font: &mut FontCache, x: i32, y: i32, w: u32) -> SessionLayout {
    let question = "Restore your last tab?";
    let restore_w = (font.measure("Restore").ceil() as u32 + 28).max(80);
    let close_w = BTN_H;
    let (px, py, full_w, ph) = session_pill(x, y, w);
    let qw = font.measure(question).ceil() as u32;
    // (shows the question, the every-time label)
    let options: [(bool, Option<&str>); 5] = [
        (true, Some(SESSION_ALWAYS_LABEL)),
        (true, Some("Always")),
        (false, Some(SESSION_ALWAYS_LABEL)),
        (false, Some("Always")),
        (false, None),
    ];
    // BL4795: the restore-preference switch (design B5: 40 x 22 px) follows the
    // every-time label; it gives up only after the label has.
    const SWITCH_W: u32 = 40;
    let mut chosen = options[options.len() - 1];
    let mut content = 0;
    for opt in options {
        let every_w = opt.1.map(|l| font.measure(l).ceil() as u32 + 28);
        let c = if opt.0 { 16 + qw + 16 } else { 8 } + restore_w
            + every_w.map(|e| 8 + e).unwrap_or(0)
            + every_w.map(|_| 8 + SWITCH_W).unwrap_or(0)
            + 8 + close_w + 8;
        chosen = opt;
        content = c;
        if c <= full_w {
            break;
        }
    }
    let pw = content.min(full_w);
    let mut bx = px + if chosen.0 { 16 + qw as i32 + 16 } else { 8 };
    let question_at = chosen.0.then(|| (px + 16, question.to_string()));
    let restore = (bx, restore_w);
    bx += restore_w as i32 + 8;
    let every = chosen.1.map(|l| {
        let ew = font.measure(l).ceil() as u32 + 28;
        let e = (bx, ew, l.to_string());
        bx += ew as i32 + 8;
        e
    });
    // BL4795: the switch sits beside the label; both stand or fall together.
    let switch = every.as_ref().map(|_| {
        let s = (bx, SWITCH_W);
        bx += SWITCH_W as i32 + 8;
        s
    });
    SessionLayout { pill: (px, py, pw, ph), question: question_at, restore, every, switch, close: (bx, close_w) }
}

/// BL1909: the offer to reopen the last session. BL4449: a compact pill: the question, Restore, Restore every time, and a close button.
pub fn draw_session(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, tabs: usize) {
    // BL4425 (design 4 Dec 17:39: "the opaque recovery band interrupts material continuity"; coordinator): the offer keeps BL4400's 48 px and its three
    // actions, on the toolbar's own band (the glass tint on the acrylic, not an opaque surface).
    // BL5061: the face is the band itself - the inset accent pill is gone.
    let band = sankasi_toolkit::window_focus::glass_tint(theme, 0.22).unwrap_or_else(|| crate::layout::band_bg(theme));
    buf.fill_rect(x, y, w, HEIGHT as u32, band);
    let _tabs = tabs; // BL4400: the banner reads "Restore your last tab?" whatever the tab count
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    // BL4449 (design apps review: "Make restoration a compact, dismissible prompt; clarify the relationship between Restore and Always
    // reopen"): the pill is as wide as what it says, not the whole window: the question, Restore (primary), "Restore every time" (the
    // same action, remembered), and a close button that dismisses. BL4458: and it fits whatever the width (session_layout)
    let l = session_layout(font, x, y, w);
    // BL5061 (review 1110 proposal 6: restoration controls read as a competing
    // horizontal band beneath a crowded toolbar): the offer keeps BL4425's band
    // placement but drops the inset accent pill face - the parts sit directly on
    // the toolbar band, one quieter chrome layer.
    let _ = (accent, PILL_RADIUS);
    // BL3963: removed bottom-edge divider; spacing alone separates session banner from content.
    let base = sankasi_toolkit::text::baseline_for_row(font, y, HEIGHT as u32);
    if let Some((qx, q)) = &l.question {
        sankasi_toolkit::text::draw_text_baseline(buf, font, *qx, base, q, theme.fg);
    }
    let by = y + (HEIGHT - BTN_H as i32) / 2;
    let b = sankasi_toolkit::text::baseline_for_row(font, by, BTN_H);
    // Restore: the primary action
    let (rx, restore_w) = l.restore;
    buf.fill_rounded_rect(rx, by, restore_w, BTN_H, 13, accent);
    sankasi_toolkit::text::draw_text_baseline(buf, font, rx + ((restore_w as f32 - font.measure("Restore")) / 2.0) as i32, b, "Restore", [255, 255, 255]);
    add(rx, by, restore_w, BTN_H, Act::SessionReopen);
    // BL4728: restore-banner hierarchy — Restore stays the primary accent
    // action; "Restore every time" is secondary text (muted), so the two
    // restore actions no longer compete.
    if let Some((ex, every_w, every)) = &l.every {
        let secondary_c = theme.token("text_secondary").unwrap_or_else(|| theme.token("mut").unwrap_or(theme.mut_));
        sankasi_toolkit::text::draw_text_baseline(buf, font, ex + 14, b, every, secondary_c);
        add(*ex, by, *every_w, BTN_H, Act::SessionAlways);
        // BL4795: the preference itself is an explicit, keyboard-operable switch
        // (design B5: 40 x 22 px track, 18 px knob at x 11 off / 29 on), showing the
        // remembered always_restore choice; clicking or pressing it toggles the
        // preference alone (Act::SessionPrefToggle).
        if let Some((sx, sw)) = l.switch {
            let dark = theme.dark;
            let on = crate::session::load().1;
            let ky = y + (HEIGHT - 22) / 2;
            let track = sankasi_toolkit::standard::switch_track(on, true, dark);
            buf.fill_rounded_rect(sx, ky, sw, 22, 11, track);
            let kx = sx + sankasi_toolkit::standard::switch_knob_x(on) - 9;
            let knob = sankasi_toolkit::standard::switch_knob(on, true, dark);
            buf.fill_rounded_rect(kx, ky + 2, 18, 18, 9, knob);
            add(sx, ky, sw, 22, Act::SessionPrefToggle(on));
        }
    }
    // the close button: dismisses the offer
    let (bx, close_w) = l.close;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let (cx, cy) = (bx as f32 + close_w as f32 / 2.0, by as f32 + BTN_H as f32 / 2.0);
    for t in -4..=4 {
        let d = t as f32;
        buf.fill_rect_alpha((cx + d) as i32, (cy + d) as i32, 2, 2, muted, 255);
        buf.fill_rect_alpha((cx + d) as i32, (cy - d) as i32, 2, 2, muted, 255);
    }
    add(bx, by, close_w, BTN_H, Act::SessionDismiss);
}

/// BL4449: the quiet companion of Restore: the same action, remembered for every launch.
pub const SESSION_ALWAYS_LABEL: &str = "Restore every time";

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4425 (design 4 Dec 17:39: "the opaque recovery band interrupts material continuity"): the session offer keeps BL4400's 36 px band on the toolbar's own band.
    /// BL5061 (review 1110 proposal 6: the restoration controls read as a competing
    /// horizontal band): the inset accent pill face is gone - the offer's parts sit
    /// directly on the toolbar band, one quieter chrome layer.
    #[test]
    fn bl5061_the_session_offer_sits_directly_on_the_toolbar_band() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(700, 80);
        buf.clear(theme.bg);
        crate::controls::clear();
        draw_session(&mut buf, &theme, &mut FontCache::new(13.0), 10, 10, 600, 1);
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 700 + x) as usize]);
        let band = crate::layout::band_bg(&theme);
        assert_eq!(HEIGHT, 36, "BL4513: compact banner is 36 px");
        // the whole band face is the toolbar band colour: left of the text, above
        // where the pill used to start, and at the side inset - no accent pill face
        assert_eq!(at(22, 10 + 18), band, "left of the question is the band, not a pill face");
        assert_eq!(at(16, 10 + 18), band, "the old 8 px side inset is band too");
        assert_eq!(at(24, 10 + 1), band, "4 px below the top is band");
    }

    /// BL4449 (design apps review: "Make restoration a compact, dismissible prompt; clarify the relationship between Restore and Always
    /// reopen"): the pill is as wide as its content (not the window), Restore comes first, "Restore every time" names what Always reopen
    /// did, and a close button dismisses.
    #[test]
    fn bl4449_the_restore_offer_is_a_compact_dismissible_pill() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(1400, 80);
        buf.clear(theme.bg);
        crate::controls::clear();
        draw_session(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, 1400, 1);
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 1400 + x) as usize]);
        let band = crate::layout::band_bg(&theme);
        assert_eq!(at(1300, 24), band, "the pill does not run across the window");
        let acts: Vec<(Act, i32)> = crate::controls::all().into_iter().map(|h| (h.act, h.x)).collect();
        let x_of = |a: Act| acts.iter().find(|h| h.0 == a).map(|h| h.1).unwrap();
        assert!(x_of(Act::SessionReopen) < x_of(Act::SessionAlways) && x_of(Act::SessionAlways) < x_of(Act::SessionDismiss), "Restore, Restore every time, close");
        assert_eq!(SESSION_ALWAYS_LABEL, "Restore every time");
    }

    #[test]
    fn titles_count_the_items() {
        assert_eq!(title(0), "Trash is empty");
        assert_eq!(title(1), "Trash \u{b7} 1 item");
        assert_eq!(title(7), "Trash \u{b7} 7 items");
    }

    #[test]
    fn the_retention_rule_is_stated() {
        assert!(note().contains("until you empty the Trash"));
    }

    #[test]
    fn strip_height_only_in_the_trash() {
        assert_eq!(height(false), 0);
        assert_eq!(height(true), HEIGHT);
    }
}


/// BL3963, BL4024: none of the four banners paints a divider along its bottom edge: painted at scale 1 and 2, the banner's last row is its fill, the
/// same as the row above it (the BL3963 tests read banner.rs for the absence of a fill_rect call).
#[cfg(test)]
mod bl4024_tests {
    use super::*;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};

    #[test]
    fn bl3963_the_banners_bottom_row_is_fill_not_a_divider() {
        let theme = Theme::dark();
        for scale in [1u32, 2] {
            let mut font = FontCache::new(13.0);
            type Painter = Box<dyn Fn(&mut Renderer, &mut FontCache)>;
            let painters: Vec<(&str, Painter)> = vec![
                ("trash", Box::new(|b, f| draw(b, &Theme::dark(), f, 10, 10, 600, 3, false))),
                ("auth", Box::new(|b, f| draw_auth(b, &Theme::dark(), f, 10, 10, 600, "Authentication needed"))),
                ("root", Box::new(|b, f| draw_root(b, &Theme::dark(), f, 10, 10, 600, "Running as root"))),
                ("session", Box::new(|b, f| draw_session(b, &Theme::dark(), f, 10, 10, 600, 2))),
            ];
            for (name, paint) in painters {
                let mut buf = Renderer::new_scaled(640, 80, scale);
                buf.clear(theme.bg);
                paint(&mut buf, &mut font);
                let (w, _) = buf.size_px();
                let px = |x: i32, y: i32| u32_to_rgb(buf.pixels()[(y as usize) * w as usize + x as usize]);
                // a column clear of the text and buttons: just inside the banner's left edge
                let x = (14 * scale) as i32;
                let last = ((10 + HEIGHT) * scale as i32) - 1;
                assert_eq!(px(x, last), px(x, last - 2 * scale as i32), "{name} at {scale}x: the bottom row is the fill, not a divider");
                assert_ne!(px(x, last), theme.bg, "{name}: the banner itself is painted");
            }
        }
    }
}
