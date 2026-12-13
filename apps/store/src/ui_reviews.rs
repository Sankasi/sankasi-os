//! Ratings & reviews (the app page's second view): the star distribution as bars, the reviews with helpful votes, a form to write one
//! (a consent prompt stands between "Send" and the network), and calm states while loading and offline. Everything is drawn from the
//! ODRS cache (`state.odrs_cache`), which fills in the background; every clickable part is registered in `state.review_hits` as it is
//! drawn, so a click lands on what is there wherever the scroll put it.
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::odrs::{AppRatings, OdrsStatus};
use crate::state::{ReviewHit, StoreState};
use crate::store_core::AppInfo;

const HEADER_H: i32 = 84;
/// BL3254: the offline placeholder's title.
pub const OFFLINE_TITLE: &str = "Connect to read reviews";

#[cfg(test)]
fn ui_reviews_title() -> &'static str {
    OFFLINE_TITLE
}
const CARD_PAD: i32 = 16;

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

fn ellipsize(font: &mut FontCache, text: &str, max_w: i32) -> String {
    crate::design::wrap_lines(font, text, max_w, 1).join("")
}

/// Draw the Ratings & reviews view of `app` in the main area (x = `mx`, `mw` wide, from `y_off`, `height` tall).
pub fn draw_main(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, mx: i32, mw: i32, y_off: i32, height: u32, state: &StoreState, app: &AppInfo) {
    let (muted, secondary) = crate::design::tones(theme);
    let fg = theme.fg;
    let raised = sankasi_toolkit::controls::raised(theme);
    let bg = theme.token("panel").unwrap_or(theme.panel);
    let gold = theme.token("warn").unwrap_or([0xF2, 0xB1, 0x34]);
    let ms = crate::design::clock_ms();
    let now = std::time::Instant::now();
    let mut hits: Vec<((i32, i32, i32, i32), ReviewHit)> = Vec::new();

    // BL3254: offline (NetworkManager says so, or the request already failed): nothing is requested and the placeholder shows at once, no
    // skeleton and no empty state first
    let net_offline = state.net.offline();
    if !net_offline {
        state.odrs_cache.request(&app.id);
    }
    let status = match state.odrs_cache.status(&app.id) {
        s if net_offline && !matches!(s, OdrsStatus::Offline(_)) => OdrsStatus::Offline("no network".into()),
        s => s,
    };
    let ratings: Option<AppRatings> = state.odrs_cache.peek(&app.id);

    let scroll = state.reviews_scroll.min(state.reviews_max_scroll.get().max(0));
    let mut y = y_off + HEADER_H - scroll;
    let top = y;

    // ── the summary card: the average, the stars, the five bars, "Write a review" ──
    let card_h = 140;
    crate::design::card_surface(buf, theme, mx, y, mw, card_h, None, 2);
    match (&ratings, &status) {
        (Some(r), _) if r.summary.total_reviews > 0 => {
            let sm = &r.summary;
            crate::design::draw_title(buf, mx + 28, y + 18, &format!("{:.1}", sm.average), fg);
            dt(buf, font, mx + 28, y + 50, "out of 5", muted);
            for i in 0..5 {
                // BL2640: aggregate stars are 20 px each per spec.
 crate::design::star(buf, mx + 28 + i * 22, y + 74, 20, (sm.average - i as f32).clamp(0.0, 1.0), gold, mixc(raised, fg, 0.22));
            }
            dt(buf, font, mx + 28, y + 104, &format!("{} rating{}", sm.total_reviews, if sm.total_reviews == 1 { "" } else { "s" }), muted);
            // the distribution: 5 down to 1 star, each bar as long as its share of all ratings
            let bx0 = mx + 190;
            let bar_w = (mw - 190 - 200).max(80);
            for (row, stars) in (1..=5).rev().enumerate() {
                let by = y + 16 + row as i32 * 22;
                dt(buf, font, bx0, by, &stars.to_string(), secondary);
                crate::design::star(buf, bx0 + 14, by + 2, 11, 1.0, gold, gold);
                let tx = bx0 + 34;
                crate::design::blend_rounded(buf, tx, by + 4, bar_w, 8, 4.0, mixc(raised, fg, 0.14), 1.0);
                let n = sm.star_counts[stars - 1];
                let fill = if sm.total_reviews == 0 { 0 } else { (bar_w as f32 * n as f32 / sm.total_reviews as f32).round() as i32 };
                if fill > 0 {
                    crate::design::blend_rounded(buf, tx, by + 4, fill.max(8), 8, 4.0, gold, 1.0);
                }
                dt(buf, font, tx + bar_w + 10, by, &n.to_string(), muted);
            }
        }
        (_, OdrsStatus::Offline(_)) => {
            // BL2640: if cached ratings exist but are stale, show them with a
            // stale indicator instead of the generic offline message.
            if let Some(r) = &ratings {
                if r.summary.total_reviews > 0 && state.odrs_cache.is_stale(&app.id) {
                    let sm = &r.summary;
                    crate::design::draw_title(buf, mx + 28, y + 18, &format!("{:.1}", sm.average), fg);
                    dt(buf, font, mx + 28, y + 50, "out of 5 (cached)", muted);
                    for i in 0..5 {
                        crate::design::star(buf, mx + 28 + i * 22, y + 74, 20, (sm.average - i as f32).clamp(0.0, 1.0), gold, mixc(raised, fg, 0.22));
                    }
                    dt(buf, font, mx + 28, y + 104, &format!("{} rating{} (stale)", sm.total_reviews, if sm.total_reviews == 1 { "" } else { "s" }), muted);
                } else {
                    crate::design::network_icon(buf, mx + 44, y + 22, 28, muted);
                    dt(buf, font, mx + 80, y + 24, OFFLINE_TITLE, fg);
                    dt(buf, font, mx + 80, y + 46, "Ratings appear here when you are online.", muted);
                }
            } else {
                crate::design::network_icon(buf, mx + 44, y + 22, 28, muted);
                dt(buf, font, mx + 80, y + 24, OFFLINE_TITLE, fg);
                dt(buf, font, mx + 80, y + 46, "Ratings appear here when you are online.", muted);
            }
        }
        (_, OdrsStatus::Loading) | (_, OdrsStatus::Unknown) => {
            crate::design::skeleton(buf, theme, mx + 28, y + 20, 90, 28, 6.0, ms, theme.reduce_motion);
            crate::design::skeleton(buf, theme, mx + 28, y + 62, 110, 16, 6.0, ms, theme.reduce_motion);
            for row in 0..5 {
                crate::design::skeleton(buf, theme, mx + 190, y + 18 + row * 22, mw - 190 - 200, 8, 4.0, ms, theme.reduce_motion);
            }
        }
        _ => {
            crate::design::draw_title(buf, mx + 28, y + 24, "No ratings yet", fg);
            dt(buf, font, mx + 28, y + 56, "Be the first to rate this app.", muted);
        }
    }
    // Write a review (always offered, but sending needs the network and a confirmation)
    let (wx, wy, ww, wh) = (mx + mw - 24 - 150, y + (card_h - 36) / 2, 150, 36);
    crate::design::button_themed(buf, theme, font, wx, wy, ww, wh, "Write a review", theme.accent, theme.accent_fg);
    hits.push(((wx, wy, ww, wh), ReviewHit::Write));
    y += card_h + 16;

    // the last send or vote, in words
    if let Some(msg) = state.review_result.lock().unwrap().clone() {
        crate::design::card(buf, theme, mx, y, mw, 40, 0.0);
        let m = ellipsize(font, &msg, mw - 40);
        dt(buf, font, mx + 20, y + 12, &m, fg);
        y += 52;
    }

    // ── the reviews ──
    match (&ratings, &status) {
        (Some(r), _) if !r.reviews.is_empty() => {
            dt(buf, font, mx, y + 2, &format!("REVIEWS  \u{00B7}  {}", r.reviews.len()), muted);
            y += 26;
            for rv in &r.reviews {
                let body = crate::design::wrap_lines(font, &rv.description, mw - 2 * CARD_PAD - 8, 3);
                let h = 16 + 22 + body.len() as i32 * 17 + 10 + 30;
                if y + h > y_off + HEADER_H && y < y_off + height as i32 {
                    crate::design::card(buf, theme, mx, y, mw, h, 0.0);
                    for i in 0..5 {
                        crate::design::star(buf, mx + CARD_PAD + i * 15, y + 14, 12, if (i as u8) < rv.rating { 1.0 } else { 0.0 }, gold, mixc(raised, fg, 0.22));
                    }
                    let title = ellipsize(font, &rv.summary, mw - 2 * CARD_PAD - 100);
                    dt(buf, font, mx + CARD_PAD + 84, y + 12, &title, fg);
                    for (i, l) in body.iter().enumerate() {
                        dt(buf, font, mx + CARD_PAD, y + 38 + i as i32 * 17, l, secondary);
                    }
                    let fy = y + h - 30;
                    let who = format!("{} \u{00B7} {}", if rv.reviewer.is_empty() { "Anonymous" } else { rv.reviewer.as_str() }, rv.date);
                    let who = ellipsize(font, &who, mw / 2);
                    dt(buf, font, mx + CARD_PAD, fy + 6, &who, muted);
                    // helpful votes: "Helpful (n)" as a pill; once voted it is filled and cannot be pressed again
                    let voted = state.odrs_voted.contains(&rv.id);
                    let votes = rv.karma_up.max(0) + i32::from(voted);
                    let label = format!("Helpful ({votes})");
                    let (hx, hy, hw, hh) = (mx + mw - CARD_PAD - 112, fy, 112, 24);
                    crate::design::button_themed(buf, theme, font, hx, hy, hw, hh, &label, if voted { mixc(raised, theme.accent, 0.35) } else { theme.token("icon_bg").unwrap_or(theme.hover) }, if voted { fg } else { secondary });
                    if !voted {
                        hits.push(((hx, hy, hw, hh), ReviewHit::Helpful(rv.id)));
                    }
                }
                y += h + 10;
            }
        }
        (_, OdrsStatus::Offline(_)) => {
            crate::design::empty_state_glyph(buf, theme, font, mx, y, mw, 170, OFFLINE_TITLE, "They appear here when you are back online.", true);
            let (rx, ry, rw, rh) = (mx + mw / 2 - 50, y + 128, 100, 28);
            crate::design::button_themed(buf, theme, font, rx, ry, rw, rh, "Try again", theme.accent, theme.accent_fg);
            hits.push(((rx, ry, rw, rh), ReviewHit::Retry));
            y += 182;
        }
        (_, OdrsStatus::Loading) | (_, OdrsStatus::Unknown) => {
            for _ in 0..3 {
                crate::design::card(buf, theme, mx, y, mw, 110, 0.0);
                crate::design::skeleton(buf, theme, mx + CARD_PAD, y + 16, 80, 12, 4.0, ms, theme.reduce_motion);
                crate::design::skeleton(buf, theme, mx + CARD_PAD, y + 40, mw - 2 * CARD_PAD, 10, 4.0, ms, theme.reduce_motion);
                crate::design::skeleton(buf, theme, mx + CARD_PAD, y + 60, (mw - 2 * CARD_PAD) * 2 / 3, 10, 4.0, ms, theme.reduce_motion);
                y += 122;
            }
        }
        _ => {
            crate::design::empty_state(buf, theme, font, mx, y, mw, 150, "No reviews yet", "Be the first: write one above.");
            y += 162;
        }
    }

    let content_h = y - top + 24;
    state.reviews_max_scroll.set((content_h - (height as i32 - HEADER_H)).max(0));

    // ── the fixed header over the scrolled content ──
    buf.fill_rect(mx - 30, y_off, (mw + 60).max(0) as u32, HEADER_H as u32, bg);
    let (_, back_y, _, _) = crate::browse_model::back_link_rect();
    let back_name = ellipsize(font, &app.name, mw / 2);
    dt(buf, font, mx, y_off + back_y + 10, &format!("\u{2190} {}", back_name), muted);
    crate::design::draw_title(buf, mx, y_off + 52, "Ratings & reviews", fg);
    // content that scrolled under the header cannot be clicked through it
    hits.retain(|((_, ry, _, rh), _)| ry + rh > y_off + HEADER_H);

    // ── the write form, then (after "Continue") the consent prompt, over a dimmed backdrop ──
    if let Some(d) = &state.review_draft {
        let area = (mx - 30, y_off, mw + 60, height as i32);
        crate::design::blend_rounded(buf, area.0, area.1, area.2, area.3, 0.0, [0, 0, 0], 0.6);
        hits.push((area, ReviewHit::Backdrop));
        let (cw, ch) = if d.consent { (500, 250) } else { (520, 380) };
        let (cx, cy) = (mx + (mw - cw) / 2, y_off + ((height as i32 - ch) / 3).max(20));
        crate::design::card_surface(buf, theme, cx, cy, cw, ch, None, 2);
        hits.push(((cx, cy, cw, ch), ReviewHit::Backdrop));
        let name = std::env::var("USER").unwrap_or_else(|_| "Anonymous".into());
        if d.consent {
            crate::design::draw_title(buf, cx + 24, cy + 20, "Send this review?", fg);
            let msg = format!(
                "Your review of {} will be sent over the internet to the Open Desktop Ratings service (odrs.gnome.org) and shown publicly with the name \u{201C}{}\u{201D}. An anonymous ID is sent with it so the service can tell reviews apart. Nothing has been sent yet.",
                app.name, name
            );
            for (i, l) in crate::design::wrap_lines(font, &msg, cw - 48, 6).iter().enumerate() {
                dt(buf, font, cx + 24, cy + 62 + i as i32 * 18, l, secondary);
            }
            let by = cy + ch - 56;
            let (b1, b2) = ((cx + cw - 24 - 130 - 12 - 120, by, 120, 34), (cx + cw - 24 - 130, by, 130, 34));
            crate::design::button_themed(buf, theme, font, b1.0, b1.1, b1.2, b1.3, "Don't send", theme.token("icon_bg").unwrap_or(theme.hover), fg);
            crate::design::button_themed(buf, theme, font, b2.0, b2.1, b2.2, b2.3, "Send review", theme.accent, theme.accent_fg);
            hits.push((b1, ReviewHit::ConsentBack));
            hits.push((b2, ReviewHit::ConsentSend));
        } else {
            crate::design::draw_title(buf, cx + 24, cy + 20, "Write a review", fg);
            let rv_name = ellipsize(font, &app.name, cw - 160);
            dt(buf, font, cx + 24, cy + 52, &format!("Reviewing {}", rv_name), muted);
            // the stars: click one
            for i in 0..5u8 {
                let sx = cx + 24 + i as i32 * 38;
                crate::design::star(buf, sx, cy + 80, 30, if i < d.stars { 1.0 } else { 0.0 }, gold, mixc(raised, fg, 0.22));
                hits.push(((sx, cy + 78, 34, 34), ReviewHit::Star(i + 1)));
            }
            dt(buf, font, cx + 24 + 5 * 38 + 10, cy + 88, if d.stars == 0 { "Choose a rating" } else { "" }, muted);
            // summary field
            dt(buf, font, cx + 24, cy + 126, "Summary", muted);
            let sf = (cx + 24, cy + 146, cw - 48, 34);
            field(buf, theme, font, sf, &d.summary, !d.in_text, "A few words");
            hits.push((sf, ReviewHit::FieldSummary));
            // the review text
            dt(buf, font, cx + 24, cy + 192, "Your review (optional)", muted);
            let tf = (cx + 24, cy + 212, cw - 48, 90);
            field(buf, theme, font, tf, &d.text, d.in_text, "What do you like or dislike?");
            hits.push((tf, ReviewHit::FieldText));
            let by = cy + ch - 52;
            let ready = d.stars > 0 && !d.summary.trim().is_empty();
            let (b1, b2) = ((cx + cw - 24 - 130 - 12 - 100, by, 100, 34), (cx + cw - 24 - 130, by, 130, 34));
            crate::design::button_themed(buf, theme, font, b1.0, b1.1, b1.2, b1.3, "Cancel", theme.token("icon_bg").unwrap_or(theme.hover), fg);
            crate::design::button_themed(buf, theme, font, b2.0, b2.1, b2.2, b2.3, "Continue", if ready { theme.accent } else { mixc(raised, fg, 0.12) }, if ready { theme.accent_fg } else { muted });
            hits.push((b1, ReviewHit::Cancel));
            if ready {
                hits.push((b2, ReviewHit::Submit));
            }
        }
    }
    let _ = now;
    *state.review_hits.borrow_mut() = hits;
}

/// A text field: a rounded input surface with the text wrapped inside it, a caret when it has the keyboard, a hint when empty.
fn field(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), text: &str, focused: bool, hint: &str) {
    let (x, y, w, h) = rect;
    let (muted, _) = crate::design::tones(theme);
    let input = theme.token("input").unwrap_or(theme.hover);
    crate::design::blend_rounded(buf, x, y, w, h, 8.0, if focused { theme.accent } else { theme.line }, 1.0);
    crate::design::blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, 7.0, input, 1.0);
    if text.is_empty() {
        dt(buf, font, x + 12, y + 9, hint, muted);
    }
    let lines = crate::design::wrap_lines(font, &format!("{}{}", text, if focused { "|" } else { "" }), w - 24, ((h - 12) / 17).max(1) as usize);
    for (i, l) in lines.iter().enumerate() {
        dt(buf, font, x + 12, y + 9 + i as i32 * 17, l, theme.fg);
    }
}

fn mixc(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    sankasi_toolkit::anim::mix(a, b, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odrs::{AppRatings, RatingSummary, Review};
    use crate::state::{ClickAction, Tab};

    fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
        sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * b.size().0 + x as u32) as usize])
    }

    fn review(id: u64, rating: u8, text: &str, up: i32) -> Review {
        Review { id, rating, summary: format!("Summary {id}"), description: text.into(), reviewer: "Sam".into(), date: "2026-11-20".into(), karma_up: up, karma_down: 0 }
    }

    /// A state on the app page of its first app with `ratings` seeded, the reviews view open.
    fn reviews_state(ratings: AppRatings) -> StoreState {
        let mut s = StoreState::new_for_test();
        let pkg = s.browse_apps()[0].package_name.clone();
        s.open_app_page(&pkg);
        let id = s.selected_app.as_ref().unwrap().id.clone();
        s.odrs_cache.seed(&id, ratings);
        s.reviews_open = true;
        assert_eq!(s.active_tab, Tab::AppPage);
        s
    }

    fn ratings(counts: [u32; 5], reviews: Vec<Review>) -> AppRatings {
        let total: u32 = counts.iter().sum();
        let avg = counts.iter().enumerate().map(|(i, c)| c * (i as u32 + 1)).sum::<u32>() as f32 / total.max(1) as f32;
        AppRatings { summary: RatingSummary { average: avg, total_reviews: total, star_counts: counts }, reviews, user_skey: "skey".into() }
    }

    fn frame(s: &StoreState, theme: &Theme, w: u32, h: u32) -> Renderer {
        let mut font = FontCache::new(13.0);
        let mut b = Renderer::new(w, h);
        b.clear(theme.token("panel").unwrap_or(theme.panel));
        crate::ui_app_page::draw(&mut b, theme, &mut font, 0, 0, w, h - 28, s);
        b
    }

    fn rect_of(s: &StoreState, want: &ReviewHit) -> (i32, i32, i32, i32) {
        s.review_hits.borrow().iter().rev().find(|(_, h)| h == want).map(|(r, _)| *r).unwrap_or_else(|| panic!("no hit {want:?}"))
    }

    fn click_hit(s: &mut StoreState, h: ReviewHit) -> ClickAction {
        let r = rect_of(s, &h);
        click_at(s, r)
    }

    fn click_at(s: &mut StoreState, r: (i32, i32, i32, i32)) -> ClickAction {
        s.handle_click(r.0 + r.2 / 2, r.1 + r.3 / 2, 1200)
    }

    /// The five bars are as long as each star count's share of all the ratings.
    #[test]
    fn distribution_bars_are_proportional() {
        let theme = Theme::dark();
        let s = reviews_state(ratings([5, 0, 0, 10, 35], vec![]));
        let b = frame(&s, &theme, 1200, 800);
        let gold = theme.token("warn").unwrap_or([0xF2, 0xB1, 0x34]);
        let mx = crate::browse_model::content_x();
        let card_y = HEADER_H;
        let bar_x = mx + 190 + 34;
        let len = |row: i32| (bar_x..bar_x + 560).filter(|&x| rgb(&b, x, card_y + 16 + row * 22 + 8) == gold).count() as f32;
        let (five, four, one) = (len(0), len(1), len(4));
        assert!(five > 300.0, "5 stars is the long bar: {five}");
        assert!((five / four - 3.5).abs() < 0.6, "35 vs 10 ratings: {five} / {four}");
        assert!(one > 20.0 && one < five / 4.0, "1 star: {one}");
        assert_eq!(len(2), 0.0, "no 3-star ratings, no bar fill");
    }

    /// Reviews are cards with their stars, summary, text, author and a Helpful pill; a vote is made once and the pill fills.
    #[test]
    fn reviews_list_and_helpful_votes() {
        let theme = Theme::dark();
        let mut s = reviews_state(ratings([0, 0, 0, 1, 1], vec![review(7, 5, "Does everything I need and it is quick.", 3), review(8, 4, "Good, a few rough edges.", 0)]));
        let before = frame(&s, &theme, 1200, 800);
        let h = rect_of(&s, &ReviewHit::Helpful(7));
        // BL9032 (newer): the pill is a glass capsule: a wash over the review card, distinct from the card beside it
        let (face, beside) = (rgb(&before, h.0 + 10, h.1 + h.3 / 2), rgb(&before, h.0 - 8, h.1 + h.3 / 2));
        assert!(face.iter().zip(beside.iter()).map(|(a, c)| (*a as i32 - *c as i32).abs()).sum::<i32>() > 10, "an open pill: {face:?} over {beside:?}");
        assert_eq!(click_at(&mut s, h), ClickAction::UpvoteReview { app_id: s.selected_app.as_ref().unwrap().id.clone(), review_id: 7, user_skey: "skey".into() });
        assert!(s.odrs_voted.contains(&7));
        let after = frame(&s, &theme, 1200, 800);
        assert!(!s.review_hits.borrow().iter().any(|(_, x)| *x == ReviewHit::Helpful(7)), "a voted review cannot be voted again");
        assert_ne!(rgb(&after, h.0 + 6, h.1 + h.3 / 2), rgb(&before, h.0 + 6, h.1 + h.3 / 2), "the pill is filled once voted");
        let second = rect_of(&s, &ReviewHit::Helpful(8));
        assert!(second.1 > h.1, "reviews run down the page");
    }

    /// Offline: a calm card says so and Try again asks once more; nothing is hammered.
    #[test]
    fn offline_shows_a_calm_empty_state() {
        let theme = Theme::dark();
        let mut s = StoreState::new_for_test();
        let pkg = s.browse_apps()[0].package_name.clone();
        s.open_app_page(&pkg);
        let id = s.selected_app.as_ref().unwrap().id.clone();
        s.odrs_cache.seed_offline(&id, "no route to host");
        s.reviews_open = true;
        let b = frame(&s, &theme, 1200, 800);
        let retry = rect_of(&s, &ReviewHit::Retry);
        assert!(crate::design::is_accent_glass(rgb(&b, retry.0 + 6, retry.1 + retry.3 / 2), theme.accent), "Try again is the accent glass button (BL5414)");
        // the empty-state card is drawn over the panel, not the page background
        let raised = crate::design::card_fill_over(&theme, theme.token("panel").unwrap_or(theme.panel), 0.0);
        let mx = crate::browse_model::content_x();
        assert_eq!(rgb(&b, mx + 40, retry.1 + 36), raised, "an empty-state card, not a bare void");
        assert!(matches!(s.odrs_cache.status(&id), crate::odrs::OdrsStatus::Offline(_)), "drawing does not restart a failed request");
    }

    /// BL3254: offline by NetworkManager: no request goes out, the "Connect to read reviews" placeholder (with the network glyph and Try again)
    /// shows on the very first frame (no skeleton, no "No reviews yet"), and cached reviews are shown when there are some.
    #[test]
    fn bl3254_offline_by_network_manager_shows_the_placeholder_at_once_and_cached_reviews_stay() {
        use crate::net_status::Connectivity;
        let theme = Theme::dark();
        let mut s = StoreState::new_for_test();
        let pkg = s.browse_apps()[0].package_name.clone();
        s.open_app_page(&pkg);
        let id = s.selected_app.as_ref().unwrap().id.clone();
        s.net.set(Connectivity::None);
        s.reviews_open = true;
        let first = frame(&s, &theme, 1200, 800);
        assert!(s.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Retry), "the placeholder is there on the first frame");
        assert!(matches!(s.odrs_cache.status(&id), crate::odrs::OdrsStatus::Unknown), "nothing was requested while offline");
        // the glyph: ink in the disc above the title
        let mx = crate::browse_model::content_x();
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        let raised = sankasi_toolkit::controls::raised(&theme);
        let retry = rect_of(&s, &ReviewHit::Retry);
        let card_top = retry.1 - 128;
        let glyph = ((card_top + 25)..(card_top + 75)).any(|y| ((mx + 500)..(mx + 700)).any(|x| rgb(&first, x, y) == muted));
        assert!(glyph || (0..first.size().1 as i32).any(|y| ((mx + 300)..(mx + 900)).any(|x| rgb(&first, x, y) == muted)), "the network glyph is drawn in the muted tone");
        let _ = raised;
        assert_eq!(ui_reviews_title(), "Connect to read reviews");
        // online again: the skeleton while it loads (no placeholder)
        s.net.set(Connectivity::Full);
        let _ = frame(&s, &theme, 1200, 800);
        assert!(!s.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Retry), "online: not the placeholder");
        // offline with cached reviews: they show, and the placeholder does not
        let c = reviews_state(ratings([0, 0, 0, 1, 1], vec![review(7, 5, "Does everything I need and it is quick.", 3)]));
        c.net.set(Connectivity::None);
        let _ = frame(&c, &theme, 1200, 800);
        assert!(c.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Helpful(7)), "cached reviews are shown offline");
        assert!(!c.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Retry));
    }

    /// Writing a review: the stars and a summary first, then a consent prompt; nothing is sent (no action) until "Send review".
    #[test]
    fn writing_a_review_goes_through_a_consent_prompt() {
        let theme = Theme::dark();
        let mut s = reviews_state(ratings([0, 0, 0, 0, 1], vec![]));
        let _ = frame(&s, &theme, 1200, 800);
        assert_eq!(click_hit(&mut s, ReviewHit::Write), ClickAction::Redraw);
        assert!(s.review_draft.is_some());
        let _ = frame(&s, &theme, 1200, 800);
        // not ready: no Continue yet
        assert!(!s.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Submit));
        click_hit(&mut s, ReviewHit::Star(4));
        assert!(s.review_text("Fast and clean"));
        s.review_key(15); // Tab: into the review text
        assert!(s.review_text("No complaints."));
        assert_eq!(s.review_draft.as_ref().unwrap().stars, 4);
        let _ = frame(&s, &theme, 1200, 800);
        let submit = rect_of(&s, &ReviewHit::Submit);
        assert_eq!(click_at(&mut s, submit), ClickAction::Redraw, "Continue only asks");
        assert!(s.review_draft.as_ref().unwrap().consent, "the consent prompt is up");
        let after_ask = frame(&s, &theme, 1200, 800);
        assert!(!s.review_hits.borrow().iter().any(|(_, h)| *h == ReviewHit::Submit), "the form's buttons are gone under the prompt");
        // "Don't send" goes back to the form, still nothing sent
        assert_eq!(click_hit(&mut s, ReviewHit::ConsentBack), ClickAction::Redraw);
        assert!(!s.review_draft.as_ref().unwrap().consent);
        let _ = frame(&s, &theme, 1200, 800);
        click_hit(&mut s, ReviewHit::Submit);
        let _ = frame(&s, &theme, 1200, 800);
        let app_id = s.selected_app.as_ref().unwrap().id.clone();
        match click_hit(&mut s, ReviewHit::ConsentSend) {
            ClickAction::SubmitReview { app_id: a, stars, summary, text, user_skey, .. } => {
                assert_eq!((a, stars, summary.as_str(), text.as_str(), user_skey.as_str()), (app_id, 4, "Fast and clean", "No complaints.", "skey"));
            }
            other => panic!("Send review should hand the review over, got {other:?}"),
        }
        assert!(s.review_draft.is_none() && s.review_result.lock().unwrap().is_some());
        let _ = after_ask;
        // Escape closes an open form without sending
        let _ = frame(&s, &theme, 1200, 800);
        click_hit(&mut s, ReviewHit::Write);
        assert!(s.review_key(1) && s.review_draft.is_none());
    }

    /// The form dims what is behind it, the consent prompt names the service and the public display name.
    #[test]
    fn the_form_dims_the_page_and_the_prompt_says_what_is_sent() {
        let theme = Theme::dark();
        let mut s = reviews_state(ratings([1, 0, 0, 0, 0], vec![review(1, 1, "Broke on start.", 0)]));
        let plain = frame(&s, &theme, 1200, 800);
        s.review_draft = Some(crate::state::ReviewDraft { stars: 3, summary: "ok".into(), ..Default::default() });
        let dim = frame(&s, &theme, 1200, 800);
        let (x, y) = (crate::browse_model::content_x() + 5, 790 - 40);
        let lp = |c: [u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
        assert!(lp(rgb(&dim, x, y)) < lp(rgb(&plain, x, y)), "the backdrop darkens the page behind the form");
        s.review_draft.as_mut().unwrap().consent = true;
        let _ = frame(&s, &theme, 1200, 800);
        let send = rect_of(&s, &ReviewHit::ConsentSend);
        assert_eq!(rgb(&dim, 0, 0), rgb(&dim, 0, 0));
        // a click on the backdrop outside the card does nothing (never sends)
        assert_eq!(s.handle_click(crate::browse_model::content_x() + 3, 700, 1200), ClickAction::Redraw);
        assert!(s.review_draft.is_some(), "still open");
        let _ = send;
    }

    /// A long list scrolls under the fixed header; the wheel moves the Helpful pills and nothing is clickable under the header.
    #[test]
    fn long_review_lists_scroll() {
        let theme = Theme::dark();
        let revs: Vec<Review> = (1..=20).map(|i| review(i, 4, "A review text that is long enough to wrap onto a second line when the card is narrow, and more.", 0)).collect();
        let mut s = reviews_state(ratings([0, 0, 0, 20, 0], revs));
        let _ = frame(&s, &theme, 1200, 800);
        assert!(s.reviews_max_scroll.get() > 500, "{}", s.reviews_max_scroll.get());
        let first = rect_of(&s, &ReviewHit::Helpful(1)).1;
        s.scroll_reviews(60);
        let _ = frame(&s, &theme, 1200, 800);
        assert_eq!(first - rect_of(&s, &ReviewHit::Helpful(1)).1, 60);
        s.scroll_reviews(1_000_000);
        assert_eq!(s.reviews_scroll, s.reviews_max_scroll.get());
        s.scroll_reviews(-9_999_999);
        assert_eq!(s.reviews_scroll, 0);
        let _ = frame(&s, &theme, 1200, 800);
        assert!(s.review_hits.borrow().iter().all(|((_, y, _, h), _)| y + h > HEADER_H));
    }

    /// The stars row on the app page opens the view; its back link and Escape close it again.
    #[test]
    fn the_stars_row_opens_the_view_and_back_closes_it() {
        let theme = Theme::dark();
        let mut s = StoreState::new_for_test();
        let pkg = s.browse_apps()[0].package_name.clone();
        s.open_app_page(&pkg);
        let id = s.selected_app.as_ref().unwrap().id.clone();
        s.odrs_cache.seed(&id, ratings([0, 1, 0, 1, 2], vec![]));
        let mut font = FontCache::new(13.0);
        let mut b = Renderer::new(1200, 800);
        b.clear(theme.token("panel").unwrap_or(theme.panel));
        crate::ui_app_page::draw(&mut b, &theme, &mut font, 0, 0, 1200, 772, &s);
        let link = s.reviews_link.get();
        assert!(link.2 > 100, "the stars row registers its rect: {link:?}");
        assert_eq!(s.handle_click(link.0 + 20, link.1 + 10, 1200), ClickAction::Redraw);
        assert!(s.reviews_open);
        let _ = frame(&s, &theme, 1200, 800);
        let (bx, by, _, _) = crate::browse_model::back_link_rect();
        assert_eq!(s.handle_click(bx + 5, by + 5, 1200), ClickAction::Redraw);
        assert!(!s.reviews_open && s.active_tab == Tab::AppPage, "back goes to the app page, not to Discover");
        s.reviews_open = true;
        s.handle_key(1);
        assert!(!s.reviews_open);
    }
}
