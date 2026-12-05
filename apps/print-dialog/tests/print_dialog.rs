//! BL2471, BL2474: the print dialog's three states (normal, empty, unavailable), Print disabled when no printer is usable, and the keyboard
//! order (docs/design/print-dialog.md sections 3, 4, 6, 7, 8, 9), on the real model against a fake IPP server.
use sankasi_print::dialog::PrintDialog;
use sankasi_print::fake::{printer, serve, FakeCups, Shared};
use sankasi_print_dialog::layout::{layout, Kind, FOOTER_H, HEADER_H, MIN_H, ROW_H, WIDTH};
use sankasi_print_dialog::paint::paint;
use sankasi_print_dialog::view::{DialogView, Focus, Outcome, Screen};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn cups(printers: Vec<sankasi_print::fake::FakePrinter>) -> Shared {
    Arc::new(Mutex::new(FakeCups { printers, ..Default::default() }))
}

fn normal() -> DialogView {
    let c = cups(vec![
        printer("Office_Laser", "Second floor", 3, "na_letter_8.5x11in", 3),
        printer("Studio_Photo", "Studio", 4, "iso_a4_210x297mm", 4),
        printer("Jammed", "Hall", 5, "na_letter_8.5x11in", 3),
    ]);
    DialogView::new(PrintDialog::open(serve(c)))
}

fn empty() -> DialogView {
    DialogView::new(PrintDialog::open(serve(cups(vec![]))))
}

fn unavailable() -> DialogView {
    let c = cups(vec![printer("P", "x", 3, "na_letter_8.5x11in", 3)]);
    c.lock().unwrap().delay = Duration::from_secs(4);
    DialogView::new(PrintDialog::open(serve(c)))
}

fn painted(v: &DialogView) -> (Renderer, sankasi_print_dialog::layout::Frame) {
    let theme = sankasi_ui::theme::Theme::dark();
    let f = layout(v);
    let mut buf = Renderer::new(f.w as u32, f.h as u32);
    let mut font = FontCache::new(13.0);
    let frame = paint(&mut buf, &theme, &mut font, v);
    (buf, frame)
}

fn ink(buf: &Renderer, r: (i32, i32, i32, i32), bg: u32) -> usize {
    let (w, _) = buf.size();
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y as u32 * w + x as u32) as usize] != bg).count()
}

#[test]
fn the_normal_state_has_the_spec_geometry_rows_status_and_settings() {
    let v = normal();
    assert_eq!(v.screen(), Screen::Normal);
    let f = layout(&v);
    assert_eq!(f.w, WIDTH);
    assert_eq!(f.w, 560);
    assert!(f.h >= MIN_H && f.h <= 640, "{}", f.h);
    let rows: Vec<_> = f.items.iter().filter(|i| matches!(i.kind, Kind::Printer(_))).collect();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.rect.3 == ROW_H && r.rect.1 >= HEADER_H && r.role == "radio"));
    // listed by name; the accessible name is "<name>, <location>, <status>"; the first ready printer is chosen (not the stopped one)
    assert_eq!(rows[0].label, "Jammed, Hall, stopped");
    assert_eq!(rows[1].label, "Office_Laser, Second floor, idle");
    assert_eq!(rows[2].label, "Studio_Photo, Studio, printing");
    assert_eq!((rows[0].checked, rows[1].checked, rows[2].checked), (Some(false), Some(true), Some(false)));
    // a stopped printer is listed and not selectable
    assert!(!rows[0].enabled && rows[1].enabled && rows[2].enabled);
    let icons: Vec<&str> = f.items.iter().filter_map(|i| if let Kind::Icon(n) = i.kind { Some(n) } else { None }).collect();
    assert_eq!(icons, ["printer-stopped", "printer-idle", "printer-active"]);
    // the settings: copies, paper, orientation (from the printer: Letter, portrait), page range
    assert_eq!(f.find(Focus::CopiesField).unwrap().label, "Copies: 1");
    assert_eq!(f.find(Focus::Paper).unwrap().label, "Paper size: Letter");
    assert_eq!(f.find(Focus::Portrait).unwrap().checked, Some(true));
    assert_eq!(f.find(Focus::Landscape).unwrap().checked, Some(false));
    assert_eq!(f.find(Focus::RangeAll).unwrap().checked, Some(true));
    assert!(f.find(Focus::RangeField).is_none(), "the range field appears with Range");
    // the footer: Cancel and an enabled Print, 32 px high, 52 px from the bottom
    let (cancel, print) = (f.find(Focus::Cancel).unwrap(), f.find(Focus::Print).unwrap());
    assert!(print.enabled && cancel.enabled);
    assert_eq!((cancel.rect.3, print.rect.3), (32, 32));
    assert!(print.rect.1 >= f.h - FOOTER_H);
    assert_eq!(print.rect.0 + print.rect.2, WIDTH - 20, "right-aligned to the 20 px padding");
    // it draws: the rows and the footer have ink
    let (buf, _) = painted(&v);
    let bg = buf.pixels()[(2 * buf.size().0 + 2) as usize];
    assert!(ink(&buf, rows[1].rect, bg) > 50 && ink(&buf, print.rect, bg) > 200);
}

#[test]
fn selecting_a_printer_follows_its_defaults_and_a_stopped_one_cannot_be_selected() {
    let mut v = normal(); // Jammed (stopped), Office_Laser, Studio_Photo: Office_Laser is chosen
    assert_eq!(v.model.selected, Some(1));
    v.select(2);
    assert_eq!((v.paper.as_str(), v.orientation), ("A4", 4));
    let f = layout(&v);
    assert_eq!(f.find(Focus::Landscape).unwrap().checked, Some(true));
    v.select(0); // stopped
    assert_eq!(v.model.selected, Some(2), "the stopped printer did not take the selection");
    // arrows skip it: down from the last wraps past Jammed to Office_Laser, and up goes back
    v.focus = Some(Focus::Printers);
    v.arrow(true);
    assert_eq!(v.model.selected, Some(1));
    v.arrow(false);
    assert_eq!(v.model.selected, Some(2));
}

#[test]
fn the_empty_state_shows_the_icon_heading_body_and_add_printer_and_print_is_disabled() {
    let v = empty();
    assert_eq!(v.screen(), Screen::Empty);
    let f = layout(&v);
    assert_eq!(f.h, MIN_H);
    let texts = f.texts();
    assert!(texts.contains(&"No printers added") && texts.contains(&"Add a printer to start printing."), "{texts:?}");
    assert!(f.items.iter().any(|i| i.kind == Kind::Icon("printer-add") && i.rect.2 == 48 && i.rect.3 == 48));
    let add = f.find(Focus::AddPrinter).unwrap();
    assert_eq!((add.label.as_str(), add.enabled, add.rect.3), ("Add Printer", true, 32));
    assert!(!f.find(Focus::Print).unwrap().enabled, "Print is present and disabled");
    assert!(f.find(Focus::Cancel).unwrap().enabled);
    assert!(f.items.iter().all(|i| !matches!(i.kind, Kind::Printer(_) | Kind::Stepper | Kind::Combo)), "no list and no settings");
    assert!(!v.print_enabled());
    assert_eq!(v.focus, Some(Focus::AddPrinter), "Add Printer has the focus when the state appears");
    let mut v = v;
    assert_eq!(v.activate(), Outcome::AddPrinter);
    // it draws, Print dimmer than Cancel
    let (buf, f) = painted(&v);
    let bg = buf.pixels()[(2 * buf.size().0 + 2) as usize];
    assert!(ink(&buf, f.find(Focus::AddPrinter).unwrap().rect, bg) > 200);
}

#[test]
fn the_unavailable_state_comes_after_2s_with_retry_and_a_disabled_print() {
    let started = Instant::now();
    let mut v = unavailable();
    assert!(started.elapsed() < Duration::from_millis(2600), "waited {:?}", started.elapsed());
    assert_eq!(v.screen(), Screen::Unavailable);
    let f = layout(&v);
    let texts = f.texts();
    assert!(texts.contains(&"Print service unavailable"), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Could not reach the print service. Check that CUPS is running")), "{texts:?}");
    assert!(f.items.iter().any(|i| i.kind == Kind::Icon("service-unavailable")));
    assert_eq!(f.find(Focus::Retry).unwrap().label, "Retry");
    assert!(!f.find(Focus::Print).unwrap().enabled && f.find(Focus::Cancel).unwrap().enabled);
    assert_eq!(v.focus, Some(Focus::Retry), "Retry has the focus on entry");
    // Retry asks again, with a fresh budget, and no retry happens by itself: still unavailable while CUPS is slow
    let t = Instant::now();
    v.retry();
    assert!(t.elapsed() < Duration::from_millis(2600));
    assert_eq!(v.screen(), Screen::Unavailable);
    assert!(!v.retrying, "the spinner is gone after a failed retry");
    let mut r = unavailable();
    r.retrying = true;
    assert_eq!(layout(&r).find(Focus::Retry).unwrap().label, "Connecting\u{2026}", "the button shows progress while retrying");
}

#[test]
fn print_is_disabled_whenever_no_printer_is_usable_and_enabled_only_for_an_idle_or_printing_one() {
    assert!(normal().print_enabled());
    assert!(!empty().print_enabled());
    assert!(!unavailable().print_enabled());
    // only a stopped printer: listed, nothing selectable, Print disabled, the settings disabled too
    let only_stopped = DialogView::new(PrintDialog::open(serve(cups(vec![printer("Jammed", "Hall", 5, "na_letter_8.5x11in", 3)]))));
    assert_eq!(only_stopped.screen(), Screen::Normal);
    assert!(!only_stopped.print_enabled() && !only_stopped.settings_enabled());
    let f = layout(&only_stopped);
    assert!(!f.find(Focus::Print).unwrap().enabled);
    assert!(!f.find(Focus::CopiesField).unwrap().enabled && !f.find(Focus::Paper).unwrap().enabled && !f.find(Focus::Portrait).unwrap().enabled);
    assert!(!f.items.iter().any(|i| i.kind == Kind::Preview), "no preview without a usable printer");
    // a disabled Print does nothing, even with Enter
    let mut v = only_stopped;
    v.focus = Some(Focus::Print);
    assert_eq!(v.activate(), Outcome::None);
    // an enabled one prints with the choices
    let mut v = normal();
    v.step_copies(2);
    v.set_range_all(false);
    v.range_text = "1-3, 7".into();
    v.focus = Some(Focus::Print);
    assert_eq!(v.activate(), Outcome::Print { printer: "Office_Laser".into(), copies: 3, media: "Letter".into(), orientation_requested: 3, page_range: Some("1-3, 7".into()) });
}

#[test]
fn the_keyboard_order_follows_the_spec_in_every_state() {
    let mut v = normal();
    assert_eq!(
        v.focus_order(),
        [Focus::Close, Focus::Printers, Focus::CopiesMinus, Focus::CopiesField, Focus::CopiesPlus, Focus::Paper, Focus::Portrait, Focus::Landscape, Focus::RangeAll, Focus::RangeRange, Focus::MarginNormal, Focus::MarginNarrow, Focus::MarginWide, Focus::MarginCustom, Focus::PreviewPrev, Focus::PreviewNext, Focus::Cancel, Focus::Print]
    );
    v.set_range_all(false);
    let order = v.focus_order();
    let at = |f: Focus| order.iter().position(|o| *o == f).unwrap();
    assert!(at(Focus::RangeRange) < at(Focus::RangeField) && at(Focus::RangeField) < at(Focus::Cancel), "the range field follows Range, only when Range is chosen");
    // Tab walks it and wraps; Shift+Tab goes back
    let mut v = normal();
    v.focus = Some(Focus::Close);
    let mut walked = vec![Focus::Close];
    for _ in 0..17 {
        v.tab(false);
        walked.push(v.focus.unwrap());
    }
    assert_eq!(walked, normal().focus_order());
    v.tab(false);
    assert_eq!(v.focus, Some(Focus::Close), "wraps");
    v.tab(true);
    assert_eq!(v.focus, Some(Focus::Print));
    // Esc is Cancel whatever has the focus; Enter on Cancel is Cancel
    v.focus = Some(Focus::Paper);
    assert_eq!(v.escape(), Outcome::Cancel);
    v.focus = Some(Focus::Cancel);
    assert_eq!(v.activate(), Outcome::Cancel);
    // empty and unavailable: Close, the one action, Cancel (Print is disabled and skipped)
    assert_eq!(empty().focus_order(), [Focus::Close, Focus::AddPrinter, Focus::Cancel]);
    assert_eq!(unavailable().focus_order(), [Focus::Close, Focus::Retry, Focus::Cancel]);
    let mut e = empty();
    e.focus = Some(Focus::Cancel);
    e.tab(false);
    assert_eq!(e.focus, Some(Focus::Close), "Tab skips the disabled Print");
}

#[test]
fn the_controls_carry_the_spec_roles_for_assistive_technology() {
    let v = normal();
    let f = layout(&v);
    let role = |focus: Focus| f.find(focus).unwrap().role;
    assert_eq!(role(Focus::CopiesField), "spinbutton");
    assert_eq!(role(Focus::Paper), "combobox");
    assert_eq!((role(Focus::Portrait), role(Focus::Landscape), role(Focus::RangeAll)), ("radio", "radio", "radio"));
    assert_eq!(role(Focus::Print), "button");
    assert_eq!(f.items.iter().find(|i| i.kind == Kind::Title).unwrap().label, "Print");
    // BL2996 (b704a65ef) added the page: "Print preview: Letter portrait, page 1 of 10"
    assert!(f.items.iter().find(|i| i.kind == Kind::Preview).unwrap().label.starts_with("Print preview: Letter portrait, page 1 of "));
}

#[test]
fn the_paper_sizes_come_from_the_printers_media_supported_list_with_the_fixed_list_as_fallback() {
    let listed = printer("Wide", "Print room", 3, "iso_a3_297x420mm", 3)
        .with_media_supported(&["iso_a3_297x420mm", "iso_a4_210x297mm", "na_ledger_11x17in", "custom_min_3x5in", "iso_a4_210x297mm"]);
    let plain = printer("Plain", "Desk", 3, "na_letter_8.5x11in", 3);
    let mut v = DialogView::new(PrintDialog::open(serve(cups(vec![listed, plain]))));
    // Plain (no list) sorts after Wide; select each by name
    let at = |v: &DialogView, n: &str| v.model.printers.iter().position(|p| p.name == n).unwrap();
    let wide = at(&v, "Wide");
    v.select(wide);
    assert_eq!(v.paper_sizes(), vec!["A3", "A4", "Tabloid"], "the printer's list: no custom range, no repeat");
    assert_eq!(v.paper, "A3");
    v.choose_paper("Tabloid");
    assert_eq!(v.paper, "Tabloid");
    v.choose_paper("Legal");
    assert_eq!(v.paper, "Tabloid", "a size the printer does not list cannot be chosen");
    let plain = at(&v, "Plain");
    v.select(plain);
    // BL2998 (the A3 dimensions) put A3 into the fixed list
    assert_eq!(v.paper_sizes(), vec!["A4", "A3", "Letter", "Legal", "Executive", "Envelope DL"], "no list: the fixed one");
    v.choose_paper("Legal");
    assert_eq!(v.paper, "Legal");
}
