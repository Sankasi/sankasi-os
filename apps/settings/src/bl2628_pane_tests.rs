//! BL2628 on rendered frames: the Printers pane: the 24 px icon, the 8 px status dot (idle: success, printing: accent pulsing on a 1 s
//! cycle, error: danger), the Set Default radio, Remove with its confirmation (not for system printers), Add Printer (CUPS's web
//! interface), and the list following cupsd's D-Bus notifier within 500 ms.
use super::printers::{self, FakeCups, Printer, PrinterState};
use super::panels::{self, hits};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn printer(name: &str, uri: &str, default: bool, state: PrinterState) -> Printer {
    Printer { name: name.into(), description: format!("{name} model"), uri: uri.into(), is_default: default, state }
}

fn install() {
    printers::install_fake(FakeCups::with_printers(vec![
        printer("Office", "ipp://10.0.0.5/ipp/print", true, PrinterState::Idle),
        printer("Plotter", "usb://Plotter/XL", false, PrinterState::Processing),
        printer("Broken", "ipp://10.0.0.9/ipp/print", false, PrinterState::Stopped),
        printer("Sankasi-PDF", "cups-pdf:/", false, PrinterState::Idle),
    ]));
}

fn frame() -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 900);
    buf.clear(theme.bg);
    hits::clear();
    panels::draw_printers(&mut buf, &theme, &mut FontCache::new(13.0), 260, 40, 700);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

#[test]
fn bl2628_the_status_words_are_idle_printing_and_error_and_the_printing_dot_pulses_on_a_one_second_cycle() {
    assert_eq!((PrinterState::Idle.status_label(), PrinterState::Processing.status_label(), PrinterState::Stopped.status_label()), ("Idle", "Printing", "Error"));
    assert_eq!(panels::printing_pulse(0), panels::printing_pulse(1000), "a 1 s cycle");
    assert_eq!(panels::printing_pulse(0), panels::printing_pulse(2000));
    let (hi, lo) = (panels::printing_pulse(0), panels::printing_pulse(500));
    assert!(hi > 0.99 && lo < 0.4 && lo > 0.3, "from full strength down to a third and back: {hi} {lo}");
    assert!((0..1000).step_by(50).all(|t| (0.3..=1.0).contains(&panels::printing_pulse(t))));
    install();
    assert!(printers::any_printing(), "a printing printer keeps the pane animating");
    printers::remove_fake();
}

#[test]
fn bl2628_each_row_has_an_8px_round_status_dot_in_the_right_colour() {
    install();
    let theme = Theme::dark();
    let buf = frame();
    let ok = theme.token("success").unwrap_or([46, 160, 67]);
    let danger = theme.token("danger").unwrap_or([220, 53, 69]);
    // a dot is a round patch of one colour about 8 px across: its 9 x 9 box holds 40 to 56 pixels of it and not the box corner
    let dots = |c: [u8; 3]| -> Vec<(i32, i32)> {
        let mut found = Vec::new();
        for y in 60..800 {
            for x in 260..960 {
                if px(&buf, x, y) != c {
                    continue;
                }
                let n = (-4..=4).flat_map(|dy| (-4..=4).map(move |dx| (dx, dy))).filter(|&(dx, dy)| px(&buf, x + dx, y + dy) == c).count();
                if (36..=60).contains(&n) && px(&buf, x - 4, y - 4) != c && px(&buf, x + 4, y + 4) != c && px(&buf, x, y) == c {
                    found.push((x, y));
                }
            }
        }
        found
    };
    assert!(!dots(ok).is_empty(), "an idle dot in the success colour");
    assert!(!dots(danger).is_empty(), "an error dot in the danger colour");
    printers::remove_fake();
}

#[test]
fn bl2628_set_default_is_a_radio_that_sticks_and_a_system_printer_has_no_remove() {
    install();
    let _ = frame();
    let acts: Vec<hits::Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&hits::Act::PrinterDefault("Plotter".into())) && !acts.contains(&hits::Act::PrinterDefault("Office".into())), "the default has a selected radio; the others offer Set Default");
    assert!(acts.contains(&hits::Act::PrinterRemoveAsk("Office".into())));
    assert!(!acts.contains(&hits::Act::PrinterRemoveAsk("Sankasi-PDF".into())), "the OS's PDF printer is not removable");
    assert!(hits::perform(&hits::Act::PrinterRemoveAsk("Sankasi-PDF".into())).unwrap_err().contains("system printer"));
    assert!(panels::printer_remove_pending().is_none());
    // set default, then the pane reopened still shows it
    hits::perform(&hits::Act::PrinterDefault("Plotter".into())).unwrap();
    let _ = frame();
    let defaults: Vec<String> = printers::list().into_iter().filter(|p| p.is_default).map(|p| p.name).collect();
    assert_eq!(defaults, ["Plotter"]);
    let acts: Vec<hits::Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&hits::Act::PrinterDefault("Office".into())) && !acts.contains(&hits::Act::PrinterDefault("Plotter".into())));
    printers::remove_fake();
}

#[test]
fn bl2628_remove_asks_first_and_cancel_keeps_the_printer() {
    install();
    let _ = frame();
    hits::perform(&hits::Act::PrinterRemoveAsk("Broken".into())).unwrap();
    let _ = frame();
    let acts: Vec<hits::Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&hits::Act::PrinterRemoveConfirm("Broken".into())) && acts.contains(&hits::Act::PrinterRemoveCancel), "the confirmation is up");
    assert!(printers::list().iter().any(|p| p.name == "Broken"), "nothing is removed before the answer");
    hits::perform(&hits::Act::PrinterRemoveCancel).unwrap();
    assert!(printers::list().iter().any(|p| p.name == "Broken"));
    hits::perform(&hits::Act::PrinterRemoveAsk("Broken".into())).unwrap();
    hits::perform(&hits::Act::PrinterRemoveConfirm("Broken".into())).unwrap();
    assert!(!printers::list().iter().any(|p| p.name == "Broken"), "confirmed: gone");
    printers::remove_fake();
}

#[test]
fn bl2628_add_printer_opens_the_cups_web_interface() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let s2 = seen.clone();
    printers::use_opener(move |url| {
        s2.borrow_mut().push(url.to_string());
        Ok(())
    });
    install();
    let _ = frame();
    assert!(hits::all().iter().any(|h| h.act == hits::Act::PrinterAdd), "the Add Printer button");
    hits::perform(&hits::Act::PrinterAdd).unwrap();
    assert_eq!(*seen.borrow(), [printers::CUPS_ADMIN_URL.to_string()]);
    assert!(printers::CUPS_ADMIN_URL.contains(":631/admin"), "CUPS's own page");
    printers::remove_fake();
}

#[test]
fn bl2628_a_burst_of_signals_makes_one_refresh_and_it_is_due_within_150_ms() {
    let mut c = super::printers_watch::Coalescer::default();
    let t0 = Instant::now();
    assert!(!c.take_due(t0));
    c.signal(t0);
    c.signal(t0 + Duration::from_millis(40));
    c.signal(t0 + Duration::from_millis(90));
    assert!(c.pending());
    assert!(!c.take_due(t0 + Duration::from_millis(100)), "still merging");
    assert!(c.take_due(t0 + Duration::from_millis(150)), "one refresh for the whole burst");
    assert!(!c.take_due(t0 + Duration::from_millis(400)) && !c.pending(), "and only one");
    assert!(super::printers_watch::COALESCE < Duration::from_millis(500));
}

#[test]
fn bl2628_cupsds_notifier_over_dbus_refreshes_the_list_within_500_ms() {
    if !crate::dbusmock_harness::venv().join("bin/python").exists() || std::process::Command::new("dbus-send").arg("--version").output().is_err() {
        eprintln!("SKIPPED (no dbusmock venv or dbus-send on this host)");
        return;
    }
    let bus = crate::dbusmock_harness::MockBus::start();
    super::printers_watch::use_bus(Some(bus.address()));
    printers::remove_fake();
    printers::invalidate();
    // the pane has read the list once
    let _ = printers::list();
    assert!(printers::cache_is_filled());
    // the worker is listening once the pane shows
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) {
        super::printers_watch::poll(true, Instant::now());
        std::thread::sleep(Duration::from_millis(20));
        if super::printers_watch::listening() { break; }
    }
    assert!(super::printers_watch::listening(), "the worker has connected and subscribed");
    let _ = printers::list();
    let sent = Instant::now();
    let status = std::process::Command::new("dbus-send")
        .arg(format!("--bus={}", bus.address()))
        .args(["--type=signal", "/org/cups/cupsd/Notifier", "org.cups.cupsd.Notifier.PrinterAdded", "string:Printer Added", "string:printer-name", "string:x"])
        .status()
        .unwrap();
    assert!(status.success());
    let mut refreshed = None;
    while sent.elapsed() < Duration::from_secs(3) {
        if super::printers_watch::poll(true, Instant::now()) {
            refreshed = Some(sent.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let took = refreshed.expect("the signal reached the pane");
    assert!(took < Duration::from_millis(500), "refreshed within 500 ms: {took:?}");
    assert!(!printers::cache_is_filled(), "the next list is read from CUPS again");
}
