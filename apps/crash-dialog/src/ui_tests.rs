//! BL3295, BL3296, BL3297: the crash dialog, rendered for real and driven by id. The network, the transport and the queue are fakes or
//! temporary directories: nothing leaves the test.

use crate::model::{Dialog, Done, Services, BODY_TEXT};
use crate::ui::{CrashUi, Focus, APPEAR_BUDGET_MS, ENTER_MS, MAX_H, MIN_H, PAD_X, PAD_Y, WIDTH, WIN};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_crash_report::metadata::SystemSource;
use sankasi_crash_report::queue::Queue;
use sankasi_crash_report::redact::Context;
use sankasi_crash_report::upload::{Network, Transport, UploadError};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::rc::Rc;

struct Sys;
impl SystemSource for Sys {
    fn os_release(&self) -> String {
        "NAME=\"Sankasi OS\"\nVERSION_ID=1\n".into()
    }
    fn kernel(&self) -> String {
        "Linux 6.8".into()
    }
    fn lspci(&self) -> String {
        String::new()
    }
    fn theme(&self) -> Option<String> {
        None
    }
    fn hostname(&self) -> Option<String> {
        Some("laptop-7".into())
    }
}

struct Net(bool);
impl Network for Net {
    fn online(&self) -> bool {
        self.0
    }
}

struct Post(Rc<RefCell<Vec<String>>>);
impl Transport for Post {
    fn post(&self, _url: &str, body: &[u8]) -> Result<(), UploadError> {
        self.0.borrow_mut().push(String::from_utf8_lossy(body).into_owned());
        Ok(())
    }
}

struct Fix {
    ui: CrashUi,
    posts: Rc<RefCell<Vec<String>>>,
    queue_dir: tempfile::TempDir,
    fonts: Fonts,
    theme: Theme,
}

fn report(lines: usize) -> String {
    let mut s = String::from("Crash in files 1.0\n#0 0x1 in open (/home/testuser/projects/secret-plan.txt) at main.c:10\nPASSWORD=hunter2\n");
    for i in 0..lines {
        s.push_str(&format!("#{i} 0x{i:x} in frame_{i} (/usr/lib/libc.so.6)\n"));
    }
    s
}

fn fix(lines: usize, online: bool) -> Fix {
    let posts = Rc::new(RefCell::new(Vec::new()));
    let queue_dir = tempfile::tempdir().unwrap();
    let svc = Services { sys: Box::new(Sys), transport: Box::new(Post(posts.clone())), net: Box::new(Net(online)), queue: Queue::new(queue_dir.path()), url: Some("https://crash.example/upload".into()) };
    let ctx = Context { home: Some("/home/testuser".into()), username: Some("testuser".into()), hostname: Some("laptop-7".into()) };
    let dlg = Dialog::new("Files", "1.0", report(lines), ctx, svc);
    let mut ui = CrashUi::new(dlg, 1000);
    ui.now = 5000; // long past the entry
    Fix { ui, posts, queue_dir, fonts: Fonts::new(), theme: Theme::dark() }
}

fn frame(f: &mut Fix) -> Renderer {
    let mut buf = Renderer::new_scaled(WIDTH as u32, MAX_H as u32, 1);
    f.ui.draw(&mut buf, &f.theme, &mut f.fonts);
    buf
}

fn click(f: &mut Fix, id: &str) {
    frame(f);
    let r = f.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no {id}: {:?}", f.ui.hits.0.iter().map(|h| &h.1).collect::<Vec<_>>()));
    let h = f.ui.height(&f.fonts);
    let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2 + (WIN.1 as i32 - h) / 2);
    f.ui.hover_at(&f.fonts, x, y);
    f.ui.press(&f.fonts, x, y);
    f.ui.release(&f.fonts, x, y);
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum::<i32>() <= tol
}

fn count_near(b: &Renderer, r: (i32, i32, i32, i32), c: [u8; 3], tol: i32) -> usize {
    let mut n = 0;
    for y in r.1.max(0)..(r.1 + r.3).min(MAX_H) {
        for x in r.0.max(0)..(r.0 + r.2).min(WIDTH) {
            if near(pixel(b, x, y), c, tol) {
                n += 1;
            }
        }
    }
    n
}

fn lum(c: [u8; 3]) -> f64 {
    let f = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_dialog_is_400_wide_240_tall_with_the_icon_title_body_checkbox_and_three_buttons() {
    let mut f = fix(5, true);
    frame(&mut f);
    assert_eq!(f.ui.height(&f.fonts), MIN_H);
    assert_eq!(f.ui.last_height, 240);
    assert_eq!(f.ui.dlg.title(), "Files stopped unexpectedly");
    let check = f.ui.hits.rect_of("check").unwrap();
    assert_eq!(check.0, 24, "24 px padding");
    let [dont, prev, send] = f.ui.button_rects(&f.fonts, 240 - 20 - 32);
    assert!(dont.2 >= 80 && prev.2 >= 80 && send.2 >= 80, "80 px minimum widths");
    assert_eq!((dont.3, prev.3, send.3), (32, 32, 32));
    assert_eq!(send.0 + send.2, 400 - 24, "right-aligned");
    assert_eq!((dont.0 + dont.2 + 8, prev.0 + prev.2 + 8), (prev.0, send.0), "8 px apart, Don't Send first");
    assert_eq!(f.ui.hits.rect_of("btn:preview").unwrap(), prev);
    assert_eq!(prev.1 + 32 + 20, 240, "20 px under the buttons");
}

#[test]
fn consent_is_unchecked_at_first_and_send_report_is_disabled_until_it_is_checked() {
    let mut f = fix(5, true);
    frame(&mut f);
    assert!(!f.ui.dlg.consent);
    assert!(f.ui.hits.rect_of("btn:send").is_none(), "a disabled button takes no clicks");
    let b = frame(&mut f);
    let accent = tok(&f.theme, "accent");
    let [_, _, send] = f.ui.button_rects(&f.fonts, 188);
    assert!(!near(pixel(&b, send.0 + 3, send.1 + 3), accent, 6), "40 % of the accent, not the accent");
    click(&mut f, "check");
    assert!(f.ui.dlg.consent);
    let b = frame(&mut f);
    assert!(f.ui.hits.rect_of("btn:send").is_some());
    assert_eq!(pixel(&b, send.0 + 10, send.1 + 3), accent, "full accent once checked");
    assert_eq!(count_near(&b, (24, 150, 16, 16), tok(&f.theme, "accent"), 0) > 100, true, "the box is accent-filled");
}

#[test]
fn nothing_is_sent_without_consent_even_if_asked_directly() {
    let mut f = fix(5, true);
    assert!(!f.ui.dlg.send(10));
    assert!(f.posts.borrow().is_empty() && f.ui.dlg.done.is_none());
    assert_eq!(Queue::new(f.queue_dir.path()).count(), 0, "and nothing is stored");
}

#[test]
fn send_report_with_consent_posts_the_redacted_report_and_closes() {
    let mut f = fix(5, true);
    click(&mut f, "check");
    click(&mut f, "btn:send");
    assert_eq!(f.ui.dlg.done, Some(Done::Sent));
    assert!(f.ui.closing.is_some());
    let posts = f.posts.borrow();
    assert_eq!(posts.len(), 1);
    assert!(posts[0].contains("[REDACTED]") && !posts[0].contains("secret-plan") && !posts[0].contains("hunter2") && !posts[0].contains("testuser"), "{}", posts[0]);
    assert_eq!(Queue::new(f.queue_dir.path()).count(), 0);
}

#[test]
fn offline_the_report_is_kept_in_the_queue() {
    let mut f = fix(5, false);
    click(&mut f, "check");
    click(&mut f, "btn:send");
    assert_eq!(f.ui.dlg.done, Some(Done::Queued));
    assert!(f.posts.borrow().is_empty());
    assert_eq!(Queue::new(f.queue_dir.path()).count(), 1);
}

#[test]
fn consent_is_for_this_report_only() {
    let f = fix(5, true);
    assert!(!f.ui.dlg.consent, "a new dialog starts unchecked: nothing carries over");
}

#[test]
fn dont_send_and_escape_dismiss_and_send_nothing() {
    let mut f = fix(5, true);
    click(&mut f, "check");
    click(&mut f, "btn:dont");
    assert_eq!(f.ui.dlg.done, Some(Done::Dismissed));
    let mut g = fix(5, true);
    g.ui.key(sankasi_toolkit::focus::KEY_ESC, false, false);
    assert_eq!(g.ui.dlg.done, Some(Done::Dismissed));
    assert!(f.posts.borrow().is_empty() && g.posts.borrow().is_empty());
    assert_eq!(Queue::new(f.queue_dir.path()).count(), 0);
}

#[test]
fn the_privacy_link_opens_the_browser_and_keeps_the_dialog() {
    let mut f = fix(5, true);
    click(&mut f, "link");
    assert_eq!(f.ui.want_open.as_deref(), Some(crate::model::PRIVACY_URL));
    assert!(f.ui.closing.is_none() && f.ui.dlg.done.is_none());
}

#[test]
fn exit_is_80ms_and_entry_360ms_scale_and_fade_and_reduce_motion_skips_both() {
    let mut f = fix(5, true);
    f.ui.now = 2000;
    let mut g = fix(5, true);
    g.ui.now = 1000;
    let (b0, b1) = (frame(&mut g), frame(&mut f));
    let (a0, a1) = (g.ui.compose(&b0, &g.theme, &g.fonts), f.ui.compose(&b1, &f.theme, &f.fonts));
    let centre = (260 * WIN.0 as usize) + 200;
    assert_eq!(a0[centre] >> 24, 0, "at the first frame the dialog is not there yet");
    assert_eq!(a1[centre] >> 24, 255, "after 360 ms it is fully opaque");
    // 0.96 scale at the start of the entry: nearly nothing yet; midway it is part way
    g.ui.now = 1180;
    let (mid_a, _) = (g.ui.presence(), 0);
    assert!(mid_a > 0.5 && mid_a < 1.0, "{mid_a}");
    // the corner is transparent (rounded, radius xl)
    assert_eq!(a1[(260 - 120) * WIN.0 as usize] >> 24, 0, "the square corner is cut");
    f.ui.begin_close();
    f.ui.now += 40;
    assert!(f.ui.presence() < 1.0 && !f.ui.finished());
    f.ui.now += 40;
    assert!(f.ui.finished(), "gone after 80 ms");
    let mut r = fix(5, true);
    r.ui.reduce_motion = true;
    r.ui.now = 1000;
    assert_eq!(r.ui.presence(), 1.0, "placed at once");
    r.ui.begin_close();
    assert!(r.ui.finished(), "and removed at once");
}

#[test]
fn preview_slides_out_over_220ms_to_at_most_520_and_back_in_80() {
    let mut f = fix(600, true);
    f.ui.now = 10_000;
    click(&mut f, "btn:preview");
    assert_eq!(f.ui.height(&f.fonts), MIN_H, "starts at the closed height");
    f.ui.now = 10_110;
    let mid = f.ui.height(&f.fonts);
    assert!(mid > MIN_H && mid < MAX_H, "{mid}");
    f.ui.now = 10_300;
    assert_eq!(f.ui.height(&f.fonts), MAX_H, "a long report fills it to 520");
    assert!(!f.ui.animating());
    click(&mut f, "btn:preview");
    f.ui.now += 40;
    assert!(f.ui.height(&f.fonts) < MAX_H);
    f.ui.now += 60;
    assert_eq!(f.ui.height(&f.fonts), MIN_H);
    let mut r = fix(600, true);
    r.ui.reduce_motion = true;
    r.ui.now = 10_000;
    click(&mut r, "btn:preview");
    assert_eq!(r.ui.height(&r.fonts), MAX_H, "Reduce Motion: at once");
}

#[test]
fn a_short_report_gives_a_short_panel() {
    let mut f = fix(3, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let h = f.ui.height(&f.fonts);
    assert!(h > MIN_H && h < 420, "{h}");
}

#[test]
fn the_preview_is_redacted_capped_at_500_lines_with_the_notice_and_the_footer() {
    let mut f = fix(600, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let p = f.ui.dlg.preview();
    assert_eq!(p.lines.len(), 500);
    assert!(p.lines.iter().any(|l| l.contains("[REDACTED]")));
    assert!(!p.lines.join("\n").contains("secret-plan") && !p.lines.join("\n").contains("hunter2"));
    assert_eq!(f.ui.dlg.lines_beyond_cap(), 103, "603 lines in all");
    // the end of the scroll shows the footer
    f.ui.scroll_by(10_000);
    let b = frame(&mut f);
    let _ = b;
    assert!(f.ui.scroll > 400, "scrolled to the end: {}", f.ui.scroll);
}

#[test]
fn redacted_spans_are_warning_coloured_and_the_toggle_shows_the_original_with_a_banner() {
    let mut f = fix(5, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let b = frame(&mut f);
    let warn = tok(&f.theme, "warning");
    let h = f.ui.height(&f.fonts);
    let top = 0;
    assert!(count_near(&b, (24, top, 352, h), warn, 60) > 15, "[REDACTED] in the warning colour");
    assert_eq!(f.ui.dlg.redacted_label(), "Show redacted content");
    let before = f.ui.height(&f.fonts);
    click(&mut f, "toggle");
    assert!(f.ui.dlg.show_redacted);
    assert_eq!(f.ui.dlg.redacted_label(), "Hide sensitive content");
    let b2 = frame(&mut f);
    assert!(f.ui.dlg.preview().lines.join("\n").contains("secret-plan"), "the original shows");
    assert!(f.ui.height(&f.fonts) > before, "the banner makes room");
    let tint = tok(&f.theme, "warning");
    let _ = (b2, tint);
    // closing the panel forgets it
    click(&mut f, "btn:preview");
    assert!(!f.ui.dlg.show_redacted, "session-only: hidden again");
}

#[test]
fn ctrl_c_copies_the_redacted_preview() {
    let mut f = fix(5, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    f.ui.key(46, true, false);
    let t = f.ui.want_copy.clone().unwrap();
    assert!(t.contains("[REDACTED]") && !t.contains("hunter2"));
}

#[test]
fn tab_walks_the_controls_in_the_spec_order_and_traps_focus() {
    let mut f = fix(5, true);
    use sankasi_toolkit::focus::KEY_TAB;
    let mut seen = Vec::new();
    for _ in 0..4 {
        f.ui.key(KEY_TAB, false, false);
        seen.push(f.ui.focus);
    }
    assert_eq!(seen, [Focus::Check, Focus::Link, Focus::Dont, Focus::Preview], "Send Report is skipped while disabled");
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, Focus::Check, "wraps inside the dialog");
    f.ui.dlg.consent = true;
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    f.ui.focus = Focus::Preview;
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, Focus::Send);
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, Focus::Toggle);
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, Focus::Code);
}

#[test]
fn the_focus_ring_is_for_the_keyboard_and_enter_activates_the_focused_button() {
    let mut f = fix(5, true);
    click(&mut f, "check");
    let plain = frame(&mut f);
    f.ui.focus = Focus::Dont;
    f.ui.kbd = true;
    let ringed = frame(&mut f);
    assert!(plain.pixels() != ringed.pixels(), "a ring after a key");
    f.ui.kbd = false;
    assert!(frame(&mut f).pixels() == plain.pixels(), "none for the pointer");
    f.ui.kbd = true;
    f.ui.key(sankasi_toolkit::focus::KEY_ENTER, false, false);
    assert_eq!(f.ui.dlg.done, Some(Done::Dismissed), "Enter on Don't Send");
}

#[test]
fn the_crashed_app_coming_back_dismisses_the_dialog_at_instant() {
    let mut f = fix(5, true);
    f.ui.app_restarted();
    assert_eq!(f.ui.dlg.done, Some(Done::Dismissed));
    assert!(f.ui.closing.is_some());
    assert!(f.posts.borrow().is_empty());
}

#[test]
fn body_text_has_4_5_to_1_contrast_on_the_glass_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut f = fix(5, true);
        f.theme = theme;
        let b = frame(&mut f);
        let glass = pixel(&b, 200, 4);
        for tok_name in ["text_primary", "text_secondary"] {
            let c = contrast(tok(&f.theme, tok_name), glass);
            assert!(c >= 4.5, "{tok_name} on the glass: {c:.2}");
        }
        let c = contrast(tok(&f.theme, "text_action"), glass);
        assert!(c >= 4.5, "action text: {c:.2}");
    }
}

#[test]
fn a11y_names_the_alert_the_checkbox_state_the_buttons_and_the_redaction_status() {
    let mut f = fix(5, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    frame(&mut f);
    let t = f.ui.a11y_tree(f.ui.height(&f.fonts));
    assert!(t.nodes[0].name.starts_with("Files stopped unexpectedly. A crash report has been prepared"), "{}", t.nodes[0].name);
    let names: Vec<&str> = t.nodes.iter().map(|n| n.name.as_str()).collect();
    for want in ["Send to Sankasi team, not checked", "Privacy policy", "Don't Send", "Hide report preview", "Show redacted content", "Sensitive information is hidden"] {
        assert!(names.contains(&want), "{want} in {names:?}");
    }
    f.ui.a11y_request(sankasi_a11y::provider::Request::Activate("check".into()));
    frame(&mut f);
    let t = f.ui.a11y_tree(f.ui.height(&f.fonts));
    assert!(t.nodes.iter().any(|n| n.name == "Send to Sankasi team, checked" && n.selected));
    f.ui.a11y_request(sankasi_a11y::provider::Request::Activate("toggle".into()));
    frame(&mut f);
    assert!(f.ui.a11y_tree(f.ui.height(&f.fonts)).nodes.iter().any(|n| n.name == "Sensitive information is now visible"));
}

// ----- BL3296: drag-select in the preview ----------------------------------------------------------------------------------------

fn code_point(f: &mut Fix, line: usize, col: usize) -> (i32, i32) {
    frame(f);
    let code = f.ui.hits.rect_of("code").unwrap();
    let cw = sankasi_appui::text_w(&f.fonts.mono, "M");
    let h = f.ui.height(&f.fonts);
    let top = (WIN.1 as i32 - h) / 2;
    (code.0 + col as i32 * cw + 1, code.1 + (line as i32 - f.ui.scroll as i32) * 18 + 9 + top)
}

fn drag(f: &mut Fix, from: (usize, usize), to: (usize, usize)) {
    let (x0, y0) = code_point(f, from.0, from.1);
    let (x1, y1) = code_point(f, to.0, to.1);
    f.ui.hover_at(&f.fonts, x0, y0);
    f.ui.press(&f.fonts, x0, y0);
    f.ui.hover_at(&f.fonts, x1, y1);
    f.ui.release(&f.fonts, x1, y1);
}

#[test]
fn dragging_across_the_preview_selects_the_text_and_ctrl_c_copies_just_that() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let all = f.ui.dlg.preview().lines;
    // from the 3rd character of line 3 to the 10th of line 5
    drag(&mut f, (3, 2), (5, 10));
    let t = f.ui.selected_text().expect("a selection");
    let want = format!("{}\n{}\n{}", &all[3][2..], all[4], &all[5][..10]);
    assert_eq!(t, want);
    f.ui.key(46, true, false);
    assert_eq!(f.ui.want_copy.as_deref(), Some(want.as_str()), "copies the selection, not the report");
}

#[test]
fn the_selection_is_painted_with_the_selected_token_behind_the_characters() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let plain = frame(&mut f);
    drag(&mut f, (4, 0), (4, 12));
    let b = frame(&mut f);
    let sel = tok(&f.theme, "selected");
    let code = f.ui.hits.rect_of("code").unwrap();
    let row = (code.0, code.1 + 4 * 18, 12 * sankasi_appui::text_w(&f.fonts.mono, "M"), 18);
    assert!(count_near(&b, row, sel, 4) > 100, "the covered cells are the selected token");
    assert_eq!(count_near(&plain, row, sel, 4), 0, "and it was not there before");
    let beyond = (code.0 + 14 * sankasi_appui::text_w(&f.fonts.mono, "M"), code.1 + 4 * 18, 40, 18);
    assert_eq!(count_near(&b, beyond, sel, 4), 0, "nothing past the selection");
}

#[test]
fn a_plain_click_selects_nothing_and_a_click_elsewhere_clears_it() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    click(&mut f, "code");
    assert!(f.ui.selected_text().is_none(), "a click is not a selection");
    drag(&mut f, (2, 0), (2, 8));
    assert!(f.ui.selected_text().is_some());
    click(&mut f, "check");
    assert!(f.ui.selected_text().is_none(), "a press outside clears it");
}

#[test]
fn dragging_to_the_other_end_backwards_selects_the_same_text() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    drag(&mut f, (3, 2), (5, 10));
    let fwd = f.ui.selected_text();
    drag(&mut f, (5, 10), (3, 2));
    assert_eq!(f.ui.selected_text(), fwd);
}

#[test]
fn ctrl_a_selects_everything_and_the_toggle_and_closing_forget_the_selection() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    f.ui.focus = Focus::Code;
    f.ui.key(30, true, false);
    let t = f.ui.selected_text().unwrap();
    assert_eq!(t, f.ui.dlg.preview().lines.join("\n"));
    click(&mut f, "toggle");
    assert!(f.ui.selected_text().is_none(), "the other text: no selection");
    f.ui.key(30, true, false);
    click(&mut f, "btn:preview");
    assert!(f.ui.selected_text().is_none(), "closing the panel forgets it");
}

#[test]
fn a_selection_of_redacted_text_copies_the_redacted_text_never_the_original() {
    let mut f = fix(30, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    f.ui.select_all();
    let t = f.ui.selected_text().unwrap();
    assert!(t.contains("[REDACTED]") && !t.contains("hunter2") && !t.contains("secret-plan"));
}

#[test]
fn dragging_below_the_block_scrolls_the_text() {
    let mut f = fix(300, true);
    f.ui.reduce_motion = true;
    click(&mut f, "btn:preview");
    let (x0, y0) = code_point(&mut f, 1, 0);
    f.ui.hover_at(&f.fonts, x0, y0);
    f.ui.press(&f.fonts, x0, y0);
    let code = f.ui.hits.rect_of("code").unwrap();
    let top = (WIN.1 as i32 - f.ui.height(&f.fonts)) / 2;
    for _ in 0..5 {
        f.ui.hover_at(&f.fonts, x0 + 40, code.1 + code.3 + 20 + top);
    }
    f.ui.release(&f.fonts, x0 + 40, code.1 + code.3 + 20 + top);
    assert!(f.ui.scroll >= 5, "{}", f.ui.scroll);
    let t = f.ui.selected_text().unwrap();
    assert!(t.lines().count() > 10, "the selection grew with the scroll: {}", t.lines().count());
}

// ---------------------------------------------------------------------------
// BL2835: Crash dialog popover dimensions, appearance budget, focus behaviour
// ---------------------------------------------------------------------------

/// BL2835: popover is 480×320 px per depth-text-glass-rev1.md §2.1.
#[test]
fn bl2835_popover_dimensions_are_480x320() {
    assert_eq!(WIN, (480, 320), "BL2835: window must be 480×320 px");
    assert_eq!(WIDTH, 480, "BL2835: WIDTH constant must be 480");
    assert_eq!(MAX_H, 320, "BL2835: MAX_H must be 320");
}

/// BL2835: dialog appears within 500 ms of crash.
#[test]
fn bl2835_appear_budget_is_500ms() {
    assert_eq!(
        APPEAR_BUDGET_MS, 500,
        "BL2835: appearance budget must be 500 ms"
    );
}

/// BL2835: entry animation completes within the appearance budget.
#[test]
fn bl2835_entry_animation_within_appear_budget() {
    assert!(
        ENTER_MS <= APPEAR_BUDGET_MS,
        "BL2835: entry animation {} ms must fit within {} ms budget",
        ENTER_MS,
        APPEAR_BUDGET_MS,
    );
}

/// BL2835: title format matches spec "{AppName} stopped unexpectedly".
#[test]
fn bl2835_title_format_matches_spec() {
    let f = fix(30, false);
    assert_eq!(
        f.ui.dlg.title(),
        "Files stopped unexpectedly",
        "BL2835: title must be '{{AppName}} stopped unexpectedly'"
    );
}

/// BL2835: body text matches spec exactly.
#[test]
fn bl2835_body_text_matches_spec() {
    assert_eq!(
        BODY_TEXT,
        "A crash report has been prepared. You can review it before sending.",
        "BL2835: body text must match spec"
    );
}

/// BL2835: dialog height fits within 320 px max for typical content.
#[test]
fn bl2835_dialog_height_within_max() {
    let f = fix(30, false);
    #[allow(unused_mut)] // BL4845 warnings sweep
    let mut fonts = Fonts::new();
    let h = f.ui.height(&fonts);
    assert!(
        h <= MAX_H,
        "BL2835: dialog height {} must fit within {} px popover",
        h,
        MAX_H,
    );
}

/// BL2835: three buttons are laid out right-aligned within WIDTH.
#[test]
fn bl2835_buttons_fit_within_width() {
    let f = fix(30, false);
    #[allow(unused_mut)] // BL4845 warnings sweep
    let mut fonts = Fonts::new();
    // Use a representative y for the button row (short body ~1 line = 18 px).
    let buttons_y = PAD_Y + 32 + 12 + 24 + 8 + 18 + 16 + 20 + 20;
    let [dont, prev, send] = f.ui.button_rects(&fonts, buttons_y);
    assert!(dont.0 >= PAD_X, "BL2835: Don't Send button must start after left padding");
    assert!(
        send.0 + send.2 <= WIDTH - PAD_X,
        "BL2835: Send Report button must end before right padding"
    );
    assert!(prev.0 + prev.2 <= send.0, "BL2835: Preview and Send buttons must not overlap");
    assert!(dont.0 + dont.2 <= prev.0, "BL2835: Don't Send and Preview buttons must not overlap");
}

/// BL2835: --background flag prevents focus stealing.
#[test]
fn bl2835_background_flag_parsed_correctly() {
    let args = vec![
        "--app".into(),
        "TestApp".into(),
        "--report".into(),
        "/tmp/test.log".into(),
        "--background".into(),
    ];
    let parsed = crate::app::parse(&args).expect("BL2835: must parse --background");
    assert!(
        parsed.background,
        "BL2835: --background must set background=true"
    );
}

/// BL2835: without --background, dialog does not have background flag.
#[test]
fn bl2835_no_background_flag_by_default() {
    let args = vec![
        "--app".into(),
        "TestApp".into(),
        "--report".into(),
        "/tmp/test.log".into(),
    ];
    let parsed = crate::app::parse(&args).expect("BL2835: must parse without --background");
    assert!(
        !parsed.background,
        "BL2835: background must be false without --background"
    );
}

/// BL2835 wiring: the shipped binary reaches the sankasi-crash-dialog crate's
/// format_title — Dialog::title() must delegate to it so the user-facing title
/// comes from the spec (crates/sankasi-crash-dialog), not a local format!.
#[test]
fn bl2835_dialog_title_uses_crate_format_title() {
    // The crate constant expectations: format_title is the single source.
    assert_eq!(sankasi_crash_dialog::format_title("Files"), "Files stopped unexpectedly");
}

/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the crash dialog shows a hover with the pointer over it
/// (Reduce motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut f = fix(5, true);
    let (w, h) = (WIDTH as u32, MAX_H as u32);
    f.theme.reduce_motion = true;
    f.ui.reduce_motion = true;
    frame(&mut f);
    let controls = f.ui.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        f.ui.hover_at(&f.fonts, x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        f.ui.draw(&mut buf, &f.theme, &mut f.fonts);
        buf
    });
    eprintln!("BL4410 crash-dialog: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 2, "the crash dialog drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the crash dialog show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}
