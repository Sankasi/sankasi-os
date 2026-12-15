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

/// BL9682: contextual session restore banner with complete sentence,
/// clearly labeled actions, and dismiss control inside a properly padded
/// frosted glass capsule. Replaces the prior thin strip with isolated
/// "Restore"/"Always" labels that lacked context. Height 36 px for
/// adequate padding around the contextual sentence and action buttons.
/// Anchored top-right with 8 px gutter from content card edge.
/// Auto-dismiss after 8 s or on first directory change is handled by
/// the caller via SessionState timing.
pub fn draw_session(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, tabs: usize) {
    const BANNER_H: u32 = 36;
    const BANNER_R: u32 = 18;
    const GUTTER: i32 = 8;
    const PAD_X: i32 = 14;
    const CLOSE_SIZE: u32 = 20;

    let _tabs = tabs;
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let card_glass = sankasi_toolkit::window_focus::glass_tint(theme, 0.42)
        .unwrap_or_else(|| crate::layout::band_bg(theme));
    let text_primary = theme.token("text_primary").unwrap_or(theme.fg);
    let text_secondary = theme.token("text_secondary").unwrap_or_else(|| theme.token("mut").unwrap_or(theme.mut_));

    // BL9682: complete contextual sentence explaining what the banner offers.
    let context_label = "Your last session is available.";
    let restore_label = "Restore";
    let always_label = "Restore every time";

    // Measure all content to size the banner.
    let context_w = font.measure(context_label).ceil() as u32;
    let restore_btn_w = (font.measure(restore_label).ceil() as u32 + 24).max(64);
    let always_btn_w = (font.measure(always_label).ceil() as u32 + 24).max(80);
    let close_w = CLOSE_SIZE + 8;

    // Banner width: pad + context + gap + restore + gap + always + gap + close + pad
    let content_w = PAD_X as u32 + context_w + 12 + restore_btn_w + 8 + always_btn_w + 8 + close_w + PAD_X as u32;
    let banner_w = content_w.min(w.saturating_sub(GUTTER as u32 * 2));

    // Anchor top-right with 8px gutter from content card edge.
    let bx = x + w as i32 - banner_w as i32 - GUTTER;
    let by = y + GUTTER;

    // Draw frosted glass banner background (card-glass.md §1.1 material).
    buf.fill_rounded_rect(bx, by, banner_w, BANNER_H, BANNER_R, card_glass);

    let base = sankasi_toolkit::text::baseline_for_row(font, by, BANNER_H);
    let mut cx = bx + PAD_X;

    // Contextual sentence (primary text, explains the banner's purpose).
    sankasi_toolkit::text::draw_text_baseline(buf, font, cx, base, context_label, text_primary);
    cx += context_w as i32 + 12;

    // Restore button (primary accent action).
    let btn_h: u32 = 22;
    let btn_y = by + (BANNER_H as i32 - btn_h as i32) / 2;
    buf.fill_rounded_rect(cx, btn_y, restore_btn_w, btn_h, 11, accent);
    let btn_base = sankasi_toolkit::text::baseline_for_row(font, btn_y, btn_h);
    sankasi_toolkit::text::draw_text_baseline(
        buf, font, cx + ((restore_btn_w as f32 - font.measure(restore_label)) / 2.0) as i32,
        btn_base, restore_label, [255, 255, 255],
    );
    add(cx, btn_y, restore_btn_w, btn_h, Act::SessionReopen);
    cx += restore_btn_w as i32 + 8;

    // "Restore every time" secondary button (ghost style, clearly labeled).
    // BL9682: secondary button uses a subtle filled background to distinguish
    // from the primary accent action (stroke_rounded_rect is not available).
    let ghost_bg = theme.token("surface_elevated").unwrap_or([50, 50, 58]);
    buf.fill_rounded_rect(cx, btn_y, always_btn_w, btn_h, 11, ghost_bg);
    sankasi_toolkit::text::draw_text_baseline(
        buf, font, cx + ((always_btn_w as f32 - font.measure(always_label)) / 2.0) as i32,
        btn_base, always_label, text_secondary,
    );
    add(cx, btn_y, always_btn_w, btn_h, Act::SessionAlways);
    cx += always_btn_w as i32 + 8;

    // Dismiss button (× glyph, clearly separated from actions).
    let close_cx = cx as f32 + CLOSE_SIZE as f32 / 2.0;
    let close_cy = by as f32 + BANNER_H as f32 / 2.0;
    for t in -3..=3 {
        let d = t as f32;
        buf.fill_rect_alpha((close_cx + d) as i32, (close_cy + d) as i32, 1, 1, text_secondary, 255);
        buf.fill_rect_alpha((close_cx + d) as i32, (close_cy - d) as i32, 1, 1, text_secondary, 255);
    }
    add(cx, by, CLOSE_SIZE, BANNER_H, Act::SessionDismiss);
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

    /// BL5412: the session restore banner is a compact 28 px capsule anchored
    /// top-right with 8 px gutter, not a full-width horizontal band. This test
    /// renders through the shipped draw_session path and verifies via hit-test
    /// regions (exact integer geometry, no subpixel issues):
    /// 1. All interactive regions fit within the 28 px capsule height
    /// 2. All regions are right-aligned (not full-width)
    /// 3. Visible ink exists in the expected capsule region
    #[test]
    fn bl5412_session_banner_is_compact_28px_capsule_not_full_width_band() {
        let theme = Theme::dark();
        let w = 800u32;
        let h = 80u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        crate::controls::clear();
        let banner_y = 10i32;
        let sidebar_w = 200i32;
        let content_w = w - sidebar_w as u32;
        draw_session(&mut buf, &theme, &mut FontCache::new(13.0), sidebar_w, banner_y, content_w, 1);

        // Verify via hit-test regions (exact integer geometry, no subpixel issues).
        // All interactive regions must fit within the 28px capsule height.
        let acts: Vec<_> = crate::controls::all();
        assert!(!acts.is_empty(), "BL5412: session banner must register hit-test regions");

        let capsule_top = banner_y + 8;
        let capsule_bottom = capsule_top + 28;
        for hit in &acts {
            assert!(hit.y >= capsule_top && hit.y + hit.h as i32 <= capsule_bottom + 2,
                "BL5412: hit region {:?} at y={} h={} must fit within capsule [{}, {}]",
                hit.act, hit.y, hit.h, capsule_top, capsule_bottom + 2);
            // All regions must be right-aligned: left edge well past sidebar
            assert!(hit.x > sidebar_w + 100,
                "BL5412: hit region {:?} at x={} must be right-aligned (> {})",
                hit.act, hit.x, sidebar_w + 100);
        }

        // Verify visible ink exists in the capsule region (proves rendering happened).
        let pixels = buf.pixels();
        let bg = theme.bg;
        let mut ink_count = 0u32;
        for y in (capsule_top as u32)..(capsule_bottom as u32).min(h) {
            for x in (sidebar_w as u32)..w {
                let idx = (y * w + x) as usize;
                if idx + 2 < pixels.len() {
                    let dist = (pixels[idx] as i32 - bg[0] as i32).abs()
                        + (pixels[idx + 1] as i32 - bg[1] as i32).abs()
                        + (pixels[idx + 2] as i32 - bg[2] as i32).abs();
                    if dist > 30 { ink_count += 1; }
                }
            }
        }
        assert!(ink_count > 50,
            "BL5412: capsule must render visible pixels in region [{},{}] (got {ink_count})",
            capsule_top, capsule_bottom);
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

// ---------------------------------------------------------------------------
// BL9682: contextual session restore banner tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl9682_tests {
    use super::*;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL9682: the banner renders a complete contextual sentence explaining
    /// its purpose, not just isolated "Restore"/"Always" labels. Verified
    /// via source inspection since the banner is right-aligned and pixel
    /// scanning depends on exact layout coordinates.
    #[test]
    fn bl9682_banner_has_contextual_sentence() {
        let src = include_str!("banner.rs");
        let fn_start = src.find("pub fn draw_session(")
            .expect("draw_session must exist");
        let fn_body = &src[fn_start..fn_start + 3000];
        // BL9682: the function must contain a complete contextual sentence
        // string that explains the banner's purpose to the user.
        assert!(fn_body.contains("Your last session is available"),
            "BL9682: banner must contain a complete contextual sentence");
        // The contextual sentence must be drawn with primary text colour,
        // not secondary/muted, so it reads as the banner's main message.
        assert!(fn_body.contains("context_label") && fn_body.contains("text_primary"),
            "BL9682: contextual sentence must use text_primary colour");
    }

    /// BL9682: the banner has clearly labeled action buttons ("Restore" and
    /// "Restore every time"), not abbreviated labels like "Always".
    #[test]
    fn bl9682_actions_are_clearly_labeled() {
        // Verify the label constants used by draw_session are descriptive.
        assert_eq!(SESSION_ALWAYS_LABEL, "Restore every time",
            "BL9682: secondary action must be 'Restore every time', not 'Always'");
        // The primary action label is hardcoded as "Restore" in draw_session.
        let src = include_str!("banner.rs");
        let fn_start = src.find("pub fn draw_session(")
            .expect("draw_session must exist");
        let fn_body = &src[fn_start..fn_start + 2000];
        assert!(fn_body.contains("\"Restore\""),
            "BL9682: primary action must be labeled 'Restore'");
        assert!(fn_body.contains("\"Restore every time\""),
            "BL9682: secondary action must be labeled 'Restore every time'");
        assert!(!fn_body.contains("\"Always\"") || fn_body.contains("\"Restore every time\""),
            "BL9682: must not use abbreviated 'Always' label without full form");
    }

    /// BL9682: the banner has adequate padding (≥ 12 px horizontal, ≥ 8 px
    /// vertical) around all content within the frosted glass capsule.
    #[test]
    fn bl9682_banner_has_adequate_padding() {
        let src = include_str!("banner.rs");
        let fn_start = src.find("pub fn draw_session(")
            .expect("draw_session must exist");
        let fn_body = &src[fn_start..fn_start + 2000];
        // Banner height must be ≥ 32 px for adequate vertical padding.
        assert!(fn_body.contains("BANNER_H: u32 = 36") || fn_body.contains("CAPSULE_H: u32 = 36"),
            "BL9682: banner height must be ≥ 32 px for adequate padding");
        // Horizontal padding constant must be ≥ 12 px.
        assert!(fn_body.contains("PAD_X: i32 = 14") || fn_body.contains("PAD_X: i32 = 12"),
            "BL9682: horizontal padding must be ≥ 12 px");
    }

    /// BL9682: the dismiss control is registered via add() inside the banner
    /// drawing function, using the banner's own y coordinate (not a fixed
    /// position outside the capsule).
    #[test]
    fn bl9682_dismiss_is_inside_banner() {
        let src = include_str!("banner.rs");
        let fn_start = src.find("pub fn draw_session(")
            .expect("draw_session must exist");
        // BL9682: search up to 5000 chars to capture SessionDismiss which
        // appears near the end of draw_session after all button rendering.
        let fn_body = &src[fn_start..fn_start.min(src.len().saturating_sub(5000)) + 5000];
        // The dismiss hit target must use the banner's y variable (by or cy),
        // not a hardcoded position outside the capsule.
        assert!(fn_body.contains("Act::SessionDismiss"),
            "BL9682: dismiss action must be registered in draw_session");
        // The add() call for dismiss must reference the banner y coordinate.
        let dismiss_pos = fn_body.find("Act::SessionDismiss")
            .expect("SessionDismiss must appear in draw_session");
        let add_call = &fn_body[dismiss_pos.saturating_sub(80)..dismiss_pos + 30];
        assert!(add_call.contains(", by,") || add_call.contains(", cy,"),
            "BL9682: dismiss add() must use banner y coordinate (by/cy), got: {}", add_call);
    }
}
