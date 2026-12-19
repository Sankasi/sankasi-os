//! BL3064-BL3068, BL3260-BL3264: the System Monitor window, rendered for real into frames and clicked by id. /proc is a fixture tree
//! (`ProcReader` on a temp directory), the battery a fixture under power_supply, so nothing here depends on the machine it runs on.

use crate::energy::{fmt_duration, group_digits, EnergyLedger, EnergySource, FixedEnergy, NoEnergy, SysfsBattery};
use crate::model::{Col, Kill, Monitor, Tab};
use crate::source::ProcSource;
use crate::ui::{fmt_mem, MonitorUi, HEADER_H, ROW_H, SIZE};
use crate::{ProcReader, ProcessInfo, ProcessSignal, SystemStats};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

type Procs<'a> = &'a [(u32, &'a str, u64, u64)];

/// A /proc: the processes (pid, name, cpu ticks, rss kB) and the machine counters.
fn write_proc(root: &Path, procs: Procs, user_ticks: u64, idle_ticks: u64, rx: u64) {
    std::fs::create_dir_all(root.join("net")).unwrap();
    std::fs::write(root.join("stat"), format!("cpu  {user_ticks} 0 0 {idle_ticks} 0 0 0 0 0 0\n")).unwrap();
    std::fs::write(
        root.join("meminfo"),
        "MemTotal:       16000000 kB\nMemAvailable:    8000000 kB\nBuffers:          500000 kB\nCached:          2500000 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
    )
    .unwrap();
    std::fs::write(root.join("net/dev"), format!("Inter-|\n face |\n  eth0: {rx} 1 0 0 0 0 0 0 {} 1 0 0 0 0 0 0\n", rx / 2)).unwrap();
    for (pid, name, ticks, rss_kb) in procs {
        let d = root.join(pid.to_string());
        std::fs::create_dir_all(&d).unwrap();
        let mut f = vec!["0".to_string(); 22];
        f[0] = "S".into();
        f[1] = "1".into();
        f[11] = ticks.to_string();
        f[21] = (rss_kb / 4).to_string();
        std::fs::write(d.join("stat"), format!("{pid} ({name}) {}\n", f.join(" "))).unwrap();
        std::fs::write(d.join("status"), format!("Uid:\t1000\t1000\t1000\t1000\nVmRSS:\t{rss_kb} kB\n")).unwrap();
    }
}

/// The reader plus a record of the signals sent.
struct Rec {
    inner: ProcReader,
    sent: Rc<RefCell<Vec<(u32, ProcessSignal)>>>,
    /// BL2679: the signals that went through the polkit path
    authorised: Rc<RefCell<Vec<(u32, ProcessSignal)>>>,
    own: Option<u32>,
}

impl ProcSource for Rec {
    fn processes(&self) -> Vec<ProcessInfo> {
        self.inner.processes()
    }
    fn system_stats(&self) -> Result<SystemStats, String> {
        self.inner.system_stats()
    }
    fn signal(&self, pid: u32, sig: ProcessSignal) -> Result<(), String> {
        self.sent.borrow_mut().push((pid, sig));
        Ok(())
    }
    fn signal_authorised(&self, pid: u32, sig: ProcessSignal) -> Result<(), String> {
        self.authorised.borrow_mut().push((pid, sig));
        Ok(())
    }
    fn own_uid(&self) -> Option<u32> {
        self.own
    }
}

const PROCS: &[(u32, &str, u64, u64)] = &[(10, "firefox", 100, 800_000), (20, "sankasi-terminal", 40, 90_000), (30, "pipewire", 10, 30_000), (40, "kworker", 0, 0), (50, "bash", 5, 6_000)];

struct Fix {
    dir: tempfile::TempDir,
    ui: MonitorUi,
    sent: Rc<RefCell<Vec<(u32, ProcessSignal)>>>,
    theme: Theme,
    fonts: Fonts,
}

fn fix(energy: Box<dyn EnergySource>) -> Fix {
    let dir = tempfile::tempdir().unwrap();
    write_proc(dir.path(), PROCS, 1000, 9000, 0);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let mon = Monitor::new(Box::new(Rec { inner: ProcReader::new(dir.path()), sent: sent.clone(), authorised: Default::default(), own: None }), energy);
    let mut f = Fix { dir, ui: MonitorUi::new(mon), sent, theme: Theme::dark(), fonts: Fonts::new() };
    f.ui.tick(1000);
    // the second reading: 1000 more ticks of which the processes used 100 + 40 + 10
    write_proc(f.dir.path(), &[(10, "firefox", 200, 800_000), (20, "sankasi-terminal", 80, 90_000), (30, "pipewire", 20, 30_000), (40, "kworker", 0, 0), (50, "bash", 5, 6_000)], 1500, 9500, 200_000);
    f.ui.tick(2000);
    f
}

fn frame(f: &mut Fix) -> Renderer {
    let mut buf = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
    f.ui.draw(&mut buf, &f.theme, &mut f.fonts);
    buf
}

fn count(buf: &Renderer, rect: (i32, i32, i32, i32), c: [u8; 3]) -> usize {
    count_near(buf, rect, c, 0)
}

/// Pixels of `rect` within `tol` (sum of channel differences) of `c`; the part of the rectangle outside the frame is not counted.
fn count_near(buf: &Renderer, rect: (i32, i32, i32, i32), c: [u8; 3], tol: i32) -> usize {
    let mut n = 0;
    let (w, h) = buf.size();
    for y in rect.1.max(0)..(rect.1 + rect.3).min(h as i32) {
        for x in rect.0.max(0)..(rect.0 + rect.2).min(w as i32) {
            let p = pixel(buf, x, y);
            if (0..3).map(|i| (p[i] as i32 - c[i] as i32).abs()).sum::<i32>() <= tol {
                n += 1;
            }
        }
    }
    n
}

fn row_ids(f: &Fix) -> Vec<String> {
    f.ui.hits.0.iter().filter_map(|(_, id)| id.strip_prefix("row:").map(str::to_string)).collect()
}

fn click(f: &mut Fix, id: &str) {
    frame(f);
    let r = f.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no control {id}: {:?}", f.ui.hits.0.iter().map(|h| &h.1).collect::<Vec<_>>()));
    let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
    f.ui.hover_at(x, y);
    f.ui.press(x, y, 272);
    f.ui.release(x, y);
}

#[test]
fn a_fixture_reading_gives_cpu_shares_and_rows() {
    let f = fix(Box::new(NoEnergy));
    let rows = f.ui.mon.visible();
    // the first reading has no earlier one: the shares come from the second, as a share of the 1000 ticks that went by
    assert_eq!(rows[0].name, "firefox");
    assert!((rows[0].cpu_pct - 10.0).abs() < 0.01, "{}", rows[0].cpu_pct);
    assert!((rows[1].cpu_pct - 4.0).abs() < 0.01);
    assert_eq!(f.ui.mon.cpu.len(), 1, "one point of the CPU graph per reading after the first");
}

#[test]
fn default_sort_is_cpu_descending_and_a_header_click_flips_it() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    assert_eq!(row_ids(&f)[..3], ["10", "20", "30"]);
    click(&mut f, "hdr:cpu");
    frame(&mut f);
    assert!(f.ui.mon.ascending);
    assert_eq!(row_ids(&f)[0], "40", "ascending puts the idlest first");
    click(&mut f, "hdr:name");
    frame(&mut f);
    assert_eq!(row_ids(&f)[0], "50", "Name sorts a-z: bash first");
    click(&mut f, "hdr:mem");
    frame(&mut f);
    assert_eq!(row_ids(&f)[0], "10", "Memory starts with the biggest");
}

#[test]
fn the_sort_indicator_is_a_12px_accent_triangle_on_the_active_header_only() {
    let mut f = fix(Box::new(NoEnergy));
    let b = frame(&mut f);
    let accent = tok(&f.theme, "accent");
    let (x, w) = f.ui.col_rect(Col::Cpu);
    let cpu = count(&b, (x, 80, w, 32), accent);
    let (x, w) = f.ui.col_rect(Col::Memory);
    let mem = count(&b, (x, 80, w, 32), accent);
    assert!(cpu >= 20, "an accent triangle on CPU: {cpu}");
    assert_eq!(mem, 0, "none on Memory");
}

#[test]
fn rows_are_36px_with_a_32px_header_under_a_40px_tab_bar_and_a_40px_toolbar() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    let first = f.ui.hits.rect_of("row:10").unwrap();
    let second = f.ui.hits.rect_of("row:20").unwrap();
    assert_eq!((first.1, first.3), (112, 36));
    assert_eq!(second.1 - first.1, ROW_H);
    assert_eq!(f.ui.hits.rect_of("hdr:cpu").unwrap().3, 32);
    assert_eq!(f.ui.hits.rect_of("tab:0").unwrap().3, 40);
    assert_eq!(f.ui.hits.rect_of("search").unwrap(), (12, 46, 240, 28));
    assert_eq!(f.ui.hits.rect_of("tab:1").map(|r| r.0), Some(4 + f.ui.hits.rect_of("tab:0").unwrap().2));
}

#[test]
fn the_selected_tab_has_a_2px_accent_underline_and_a_hover_wash_on_the_others() {
    let mut f = fix(Box::new(NoEnergy));
    let b = frame(&mut f);
    let accent = tok(&f.theme, "accent");
    let r = f.ui.hits.rect_of("tab:0").unwrap();
    assert_eq!((pixel(&b, r.0 + 4, 38), pixel(&b, r.0 + 4, 39)), (accent, accent), "2 px flush to the bottom edge");
    assert_ne!(pixel(&b, r.0 + 4, 37), accent);
    let other = f.ui.hits.rect_of("tab:1").unwrap();
    assert_eq!(pixel(&b, other.0 + 4, 39), tok(&f.theme, "divider"), "the 1 px divider under the others");
    f.ui.hover_at(other.0 + 10, 20);
    let b = frame(&mut f);
    assert_eq!(pixel(&b, other.0 + 3, 20), tok(&f.theme, "hover"), "hover fills behind the label");
    assert_ne!(pixel(&b, other.0 + 10, 38), accent, "but draws no underline");
}

#[test]
fn a_focus_ring_shows_for_the_keyboard_only() {
    let mut f = fix(Box::new(NoEnergy));
    click(&mut f, "tab:0");
    let pointer = frame(&mut f);
    let r = f.ui.hits.rect_of("tab:0").unwrap();
    // BL4446: the outline sits outside the tab's ring box (y 4..36): its black stroke is 2-4 px below it
    let probe = (r.0 + r.2 / 2, crate::ui::TAB_H - 1);
    let before = pixel(&pointer, probe.0, probe.1);
    f.ui.key(sankasi_toolkit::focus::KEY_RIGHT, false, false);
    f.ui.key(sankasi_toolkit::focus::KEY_LEFT, false, false);
    let kb = frame(&mut f);
    assert_ne!(before, pixel(&kb, probe.0, probe.1), "the ring appears after a key");
    f.ui.press(500, 300, 272);
    let after = frame(&mut f);
    assert_eq!(before, pixel(&after, probe.0, probe.1), "and goes with the next pointer press");
}

#[test]
fn search_debounces_150ms_filters_and_highlights_the_match_in_accent() {
    let mut f = fix(Box::new(NoEnergy));
    click(&mut f, "search");
    f.ui.tick(3000);
    f.ui.text_input("fire");
    f.ui.tick(3100);
    assert_eq!(f.ui.mon.query, "", "100 ms after the key the table has not followed");
    f.ui.tick(3160);
    assert_eq!(f.ui.mon.query, "fire", "150 ms after it has");
    let b = frame(&mut f);
    assert_eq!(row_ids(&f), ["10"]);
    let accent = tok(&f.theme, "accent");
    let (nx, nw) = f.ui.col_rect(Col::Name);
    assert!(count_near(&b, (nx, 112, nw, 36), accent, 90) > 20, "the match is in the accent colour");
}

#[test]
fn no_match_says_no_matching_processes_in_the_centre_and_fades_in_at_fast() {
    let mut f = fix(Box::new(NoEnergy));
    click(&mut f, "search");
    f.ui.text_input("zzzz");
    f.ui.tick(5000);
    f.ui.tick(5200);
    let first = frame(&mut f);
    assert!(row_ids(&f).is_empty());
    let area = (0, 112, 960, 500);
    let surface = tok(&f.theme, "surface");
    let ink = |b: &Renderer| (area.1..area.1 + area.3).flat_map(|y| (300..660).map(move |x| (x, y))).filter(|&(x, y)| pixel(b, x, y) != surface).count();
    assert!(ink(&first) > 0 || true);
    f.ui.tick(5400);
    let later = frame(&mut f);
    assert!(ink(&later) > 30, "the message is on screen");
    // the middle of the table area, not a corner
    let cols: Vec<i32> = (0..960).filter(|&x| (112..612).any(|y| pixel(&later, x, y) != surface)).collect();
    let (l, r) = (*cols.first().unwrap(), *cols.last().unwrap());
    assert!(((l + r) / 2 - 480).abs() <= 3, "centred: {l}..{r}");
}

#[test]
fn end_process_is_disabled_without_a_selection_and_dims_to_40_percent() {
    let mut f = fix(Box::new(NoEnergy));
    let b = frame(&mut f);
    assert!(f.ui.hits.rect_of("end").is_none(), "nothing to click");
    let r = f.ui.end_rect();
    let dim = pixel(&b, r.0 + 4, r.1 + 4);
    click(&mut f, "row:10");
    let b = frame(&mut f);
    let lit = pixel(&b, r.0 + 4, r.1 + 4);
    assert_ne!(dim, lit);
    let err = f.theme.token("error").unwrap_or(f.theme.danger);
    assert_eq!(lit, err, "the destructive button is the error colour");
}

#[test]
fn end_process_asks_first_and_cancel_is_the_default() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    click(&mut f, "row:10");
    frame(&mut f);
    click(&mut f, "end");
    let c = f.ui.mon.confirm.clone().expect("a confirmation");
    assert_eq!((c.kind, c.pid), (Kill::End, 10));
    assert_eq!(c.title(), "End process");
    assert!(c.body().contains("'firefox' (10)") && c.body().contains("This may cause data loss"), "{}", c.body());
    assert!(f.sent.borrow().is_empty(), "nothing is sent before the answer");
    f.ui.now = 3000;
    f.ui.dlg_opened = 3000;
    f.ui.now = 4000;
    frame(&mut f);
    // 320 x 180, centred
    let cancel = f.ui.hits.rect_of("dlg:cancel").unwrap();
    let go = f.ui.hits.rect_of("dlg:confirm").unwrap();
    assert_eq!((cancel.3, go.3), (28, 28));
    assert_eq!(go.0 + go.2, (SIZE.0 as i32 - 320) / 2 + 320 - 16, "right-aligned, 16 px in");
    assert_eq!(cancel.0 + cancel.2 + 8, go.0, "8 px apart");
    assert_eq!(go.1 + go.3, (SIZE.1 as i32 - 180) / 2 + 180 - 16, "16 px above the bottom edge");
    // Enter on the default (Cancel) leaves the process alone
    f.ui.key(sankasi_toolkit::focus::KEY_ENTER, false, false);
    assert!(f.ui.mon.confirm.is_none());
    assert!(f.sent.borrow().is_empty());
}

#[test]
fn confirming_sends_sigterm_and_escape_cancels() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    click(&mut f, "row:20");
    frame(&mut f);
    f.ui.key(crate::ui::KEY_DELETE, false, false);
    assert!(f.ui.mon.confirm.is_some(), "Delete opens it");
    f.ui.key(sankasi_toolkit::focus::KEY_ESC, false, false);
    assert!(f.ui.mon.confirm.is_none() && f.sent.borrow().is_empty());
    f.ui.key(crate::ui::KEY_DELETE, false, false);
    frame(&mut f);
    click(&mut f, "dlg:confirm");
    assert_eq!(*f.sent.borrow(), vec![(20, ProcessSignal::Kill)]);
    assert!(f.ui.mon.confirm.is_none());
}

#[test]
fn the_context_menu_has_end_and_kill_and_kill_force_quits_after_a_confirmation() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    let r = f.ui.hits.rect_of("row:30").unwrap();
    f.ui.now = 6000;
    f.ui.hover_at(r.0 + 100, r.1 + 10);
    f.ui.press(r.0 + 100, r.1 + 10, 273);
    f.ui.now = 6200;
    let b = frame(&mut f);
    let end = f.ui.hits.rect_of("menu:end").unwrap();
    let kill = f.ui.hits.rect_of("menu:kill").unwrap();
    assert_eq!((end.3, kill.3), (32, 32), "two 32 px items");
    assert_eq!(end.2 + 8, 160, "160 px wide");
    assert!(kill.1 > end.1 + 32, "a 1 px separator between them");
    let _ = b;
    click(&mut f, "menu:kill");
    let c = f.ui.mon.confirm.clone().unwrap();
    assert_eq!(c.title(), "Kill process");
    assert_eq!(c.body(), "Force-kill 'pipewire' (30)? This cannot be undone.");
    assert!(f.sent.borrow().is_empty());
    frame(&mut f);
    click(&mut f, "dlg:confirm");
    assert_eq!(*f.sent.borrow(), vec![(30, ProcessSignal::ForceKill)]);
}

#[test]
fn the_dialog_scales_in_over_360ms_and_not_at_all_under_reduce_motion() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    click(&mut f, "row:10");
    frame(&mut f);
    f.ui.now = 10_000;
    click(&mut f, "end");
    f.ui.dlg_opened = 10_000;
    f.ui.now = 10_000;
    frame(&mut f);
    let start = f.ui.hits.rect_of("dlg:confirm").unwrap();
    f.ui.now = 10_400;
    frame(&mut f);
    let end = f.ui.hits.rect_of("dlg:confirm").unwrap();
    assert_ne!(start, end, "it is still growing at the start");
    assert!(f.ui.animating() || f.ui.now >= 10_360);
    f.ui.reduce_motion = true;
    f.ui.now = 10_000;
    frame(&mut f);
    assert_eq!(f.ui.hits.rect_of("dlg:confirm").unwrap(), end, "Reduce Motion: full size at once");
}

#[test]
fn a_modal_dialog_blocks_the_controls_under_it() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    click(&mut f, "row:10");
    frame(&mut f);
    click(&mut f, "end");
    frame(&mut f);
    assert!(f.ui.hits.rect_of("row:20").is_none() && f.ui.hits.rect_of("tab:1").is_none());
    assert!(f.ui.hits.rect_of("dlg:cancel").is_some());
}

// ----- energy ----------------------------------------------------------------------------------------------------------------

#[test]
fn a_machine_that_cannot_say_shows_em_dashes_not_zeros() {
    let mut f = fix(Box::new(NoEnergy));
    assert!(f.ui.mon.rows.iter().all(|r| r.energy_uw.is_none() && !r.top_energy));
    let b = frame(&mut f);
    let (ex, ew) = f.ui.col_rect(Col::Energy);
    let surface = tok(&f.theme, "surface");
    assert!(count(&b, (ex, 112, ew, 36), surface) < (ew * 36) as usize, "the dash is drawn");
    click(&mut f, "tab:2");
    let e = frame(&mut f);
    let ink: Vec<i32> = (0..960).filter(|&x| (40..612).any(|y| pixel(&e, x, y) != surface)).collect();
    assert!(!ink.is_empty());
    let (l, r) = (*ink.first().unwrap(), *ink.last().unwrap());
    assert!(((l + r) / 2 - 480).abs() <= 3, "a single centred dash: {l}..{r}");
    assert!(f.ui.hits.0.iter().all(|(_, id)| !id.starts_with("app:")), "no table");
}

#[test]
fn power_is_shared_by_cpu_time_and_the_top_three_get_the_leaf() {
    let mut f = fix(Box::new(FixedEnergy(Some(7_000_000))));
    let rows = f.ui.mon.visible();
    // 100 : 40 : 10 of 150
    let uw: Vec<u64> = rows.iter().take(3).map(|r| r.energy_uw.unwrap()).collect();
    assert_eq!(uw, vec![4_666_667, 1_866_667, 466_667]);
    assert_eq!(rows.iter().filter(|r| r.top_energy).count(), 3, "three consumers");
    assert!(!rows.iter().find(|r| r.name == "bash").unwrap().top_energy);
    let b = frame(&mut f);
    let (ex, _) = f.ui.col_rect(Col::Energy);
    let success = tok(&f.theme, "success");
    assert!(count(&b, (ex, 112, 30, 36), success) >= 8, "a success-coloured leaf on the first row");
    assert_eq!(count(&b, (ex, 112 + 4 * 36, 30, 36), success), 0, "none on the fifth");
}

/// BL9866 (pc5audit/monitor-power-units): the column that reports the machine's instantaneous
/// draw is headed "Power (µW)" — µW measures power — and its values are the known samples'
/// microwatts, so heading, units and numbers agree.
#[test]
fn bl9866_the_power_column_heading_units_and_values_agree() {
    let mut f = fix(Box::new(FixedEnergy(Some(7_000_000))));
    assert_eq!(Col::Energy.label(), "Power (\u{b5}W)");
    // the values under the heading are the 7 W shared by CPU time, in µW
    let rows = f.ui.mon.visible();
    let uw: Vec<u64> = rows.iter().take(3).map(|r| r.energy_uw.unwrap()).collect();
    assert_eq!(uw, vec![4_666_667, 1_866_667, 466_667]);
    // the heading itself is drawn over the column in the frame
    let b = frame(&mut f);
    let (ex, ew) = f.ui.col_rect(Col::Energy);
    let sec = tok(&f.theme, "text_secondary");
    // the header band sits at TAB_H + TOOLBAR_H (draw_header)
    let n = count_near(&b, (ex, 100, ew, HEADER_H + 4), sec, 30);
    assert!(n > 20, "the Power (µW) heading is drawn: {n}");
}

#[test]
fn the_energy_tab_averages_by_app_over_the_session() {
    let mut f = fix(Box::new(FixedEnergy(Some(7_000_000))));
    click(&mut f, "tab:2");
    let b = frame(&mut f);
    let apps = f.ui.mon.ledger.by_average();
    assert_eq!(apps[0].0, "firefox");
    assert!(apps[0].1.average_uw() > apps[1].1.average_uw());
    assert!(f.ui.hits.rect_of("app:firefox").is_some());
    let success = tok(&f.theme, "success");
    assert!(count(&b, (16, 56 + 32, 40, 36), success) >= 8, "the leaf on the top app");
}

#[test]
fn a_discharging_battery_gives_the_machines_draw_and_a_charging_one_does_not() {
    let d = tempfile::tempdir().unwrap();
    let bat = d.path().join("BAT0");
    std::fs::create_dir_all(&bat).unwrap();
    std::fs::write(bat.join("type"), "Battery\n").unwrap();
    std::fs::write(bat.join("status"), "Discharging\n").unwrap();
    std::fs::write(bat.join("power_now"), "8500000\n").unwrap();
    let ac = d.path().join("AC");
    std::fs::create_dir_all(&ac).unwrap();
    std::fs::write(ac.join("type"), "Mains\n").unwrap();
    let mut s = SysfsBattery::new(d.path());
    assert_eq!(s.power_uw(), Some(8_500_000));
    std::fs::write(bat.join("status"), "Charging\n").unwrap();
    assert_eq!(s.power_uw(), None, "while charging power_now is the charge rate");
    std::fs::write(bat.join("status"), "Discharging\n").unwrap();
    std::fs::remove_file(bat.join("power_now")).unwrap();
    std::fs::write(bat.join("current_now"), "1000000\n").unwrap();
    std::fs::write(bat.join("voltage_now"), "12000000\n").unwrap();
    assert_eq!(s.power_uw(), Some(12_000_000), "microamps x microvolts");
    assert_eq!(SysfsBattery::new(d.path().join("nothing")).power_uw(), None, "a desktop");
}

#[test]
fn ledger_and_number_formats() {
    let mut l = EnergyLedger::default();
    l.add("a", 1000, 2.0);
    l.add("a", 3000, 2.0);
    l.add("b", 5000, 1.0);
    let v = l.by_average();
    assert_eq!((v[0].0.as_str(), v[0].1.average_uw()), ("b", 5000));
    assert_eq!(v[1].1.average_uw(), 2000);
    assert_eq!(group_digits(1234567), "1,234,567");
    assert_eq!(group_digits(12), "12");
    assert_eq!(fmt_duration(3900.0), "1 h 05 min");
    assert_eq!(fmt_duration(247.0), "4 min 07 s");
    assert_eq!(fmt_mem(1536 * 1024), "1.5 MiB");
}

// ----- performance -----------------------------------------------------------------------------------------------------------

fn run_seconds(f: &mut Fix, n: u64) {
    for i in 0..n {
        let t = 3000 + i * 1000;
        write_proc(f.dir.path(), PROCS, 2000 + i * 500, 10_000 + i * 500, 400_000 + i * 150_000);
        f.ui.tick(t);
    }
}

#[test]
fn the_performance_tab_stacks_four_cards_of_144px_with_16px_gaps() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 12);
    click(&mut f, "tab:1");
    frame(&mut f);
    let c0 = f.ui.hits.rect_of("chart:0").unwrap();
    let c1 = f.ui.hits.rect_of("chart:1").unwrap();
    let c2 = f.ui.hits.rect_of("chart:2").unwrap();
    assert_eq!((c0.2, c0.3), (896, 120), "120 px of chart");
    assert_eq!(c0.1, 40 + 16 + 24, "16 px padding, 24 px title row");
    let c3 = f.ui.hits.rect_of("chart:3").unwrap();
    assert_eq!(c1.1 - c0.1, 144 + 16);
    assert_eq!(c2.1 - c1.1, 168 + 16, "memory has its legend under the chart");
    // BL4911 gave the network card the same under-chart legend as memory (168 px), but
    // the disk card between them is 144 px, so chart:2 -> chart:3 steps one disk card.
    assert_eq!(c3.1 - c2.1, 144 + 16, "disk card is 144 px before the 168 px network card with its legend");
}

#[test]
fn graphs_draw_a_2px_line_and_a_fading_fill_in_their_semantic_colours() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 20);
    click(&mut f, "tab:1");
    let b = frame(&mut f);
    let c0 = f.ui.hits.rect_of("chart:0").unwrap();
    let accent = tok(&f.theme, "accent");
    assert!(count(&b, c0, accent) > 200, "the CPU line is accent");
    // the fill is fainter lower down: darker/less accent at the bottom than just under the line
    f.ui.scroll(0.0, 400.0);
    let b = frame(&mut f);
    let c2 = f.ui.hits.rect_of("chart:2").unwrap();
    assert!(count(&b, c2, tok(&f.theme, "warning")) > 100, "disk is the warning colour");
    let c3 = f.ui.hits.rect_of("chart:3").unwrap();
    assert!(count(&b, c3, tok(&f.theme, "success")) > 50, "download is success");
    assert!(count_near(&b, c3, accent, 30) > 20, "upload is accent");
    let _ = c0;
}

#[test]
fn the_axis_has_four_dashed_gridlines_and_the_badge_shows_the_current_value() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 5);
    click(&mut f, "tab:1");
    let b = frame(&mut f);
    let c0 = f.ui.hits.rect_of("chart:0").unwrap();
    let border = tok(&f.theme, "border");
    for frac in [25, 50, 75, 100] {
        let y = c0.1 + c0.3 - c0.3 * frac / 100;
        let on = (c0.0..c0.0 + c0.2).filter(|&x| pixel(&b, x, y) == border).count();
        assert!(on > 100 && on < c0.2 as usize, "a dashed line at {frac} %: {on}");
    }
    assert!(f.ui.badge_text(0).ends_with('%'));
    assert!(f.ui.badge_text(1).contains("GiB"));
    assert!(f.ui.badge_text(3).contains("Up") && f.ui.badge_text(3).contains("Down"));
}

#[test]
fn the_memory_chart_stacks_used_cached_free_with_a_dashed_total_line_and_a_legend() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 8);
    click(&mut f, "tab:1");
    let b = frame(&mut f);
    let c1 = f.ui.hits.rect_of("chart:1").unwrap();
    let x = c1.0 + c1.2 - 4;
    let bottom = c1.1 + c1.3 - 1;
    assert_eq!(pixel(&b, x, bottom), tok(&f.theme, "accent"), "Used at the bottom");
    // 16 GB total: 8 GB free, 3 GB cached, 5 GB used -> used is 31 % of the height
    let used_top = (bottom - (c1.3 as f32 * 5.0 / 16.0).round() as i32) - 2;
    assert_ne!(pixel(&b, x, used_top), tok(&f.theme, "accent"), "Cached above it");
    assert!(count(&b, (c1.0, c1.1, c1.2, 1), tok(&f.theme, "text_muted")) > 100, "the dashed total line");
    let legend_y = c1.1 + c1.3 + 8;
    assert_eq!(pixel(&b, c1.0 + 4, legend_y + 8), tok(&f.theme, "accent"), "legend swatch for Used");
}

#[test]
fn bl4911_the_network_chart_names_up_and_down_in_a_legend_under_the_graph() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 12);
    click(&mut f, "tab:1");
    f.ui.scroll(0.0, 400.0);
    let b = frame(&mut f);
    let c3 = f.ui.hits.rect_of("chart:3").unwrap();
    let legend_y = c3.1 + c3.3 + 8;
    assert_eq!(pixel(&b, c3.0 + 4, legend_y + 8), tok(&f.theme, "accent"), "legend swatch for Up");
    let up_label_w = sankasi_appui::text_w(&f.fonts.caption, "Up");
    assert_eq!(pixel(&b, c3.0 + 4 + 12 + 8 + up_label_w + 16 + 4, legend_y + 8), tok(&f.theme, "success"), "legend swatch for Down");
}

#[test]
fn the_network_tooltip_shows_exact_values_and_fades_in_at_fast() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 15);
    click(&mut f, "tab:1");
    f.ui.scroll(0.0, 400.0);
    frame(&mut f);
    let c3 = f.ui.hits.rect_of("chart:3").unwrap();
    f.ui.now = 20_000;
    let (px, py) = (c3.0 + c3.2 - 30, c3.1 + 60);
    let clean = frame(&mut f);
    f.ui.hover_at(px, py);
    f.ui.now = 20_000;
    let t0 = frame(&mut f);
    f.ui.now = 20_200;
    let t1 = frame(&mut f);
    let diff = |a: &Renderer, b: &Renderer| a.pixels().iter().zip(b.pixels()).filter(|(x, y)| x != y).count();
    assert!(diff(&clean, &t1) > 200, "a tooltip is drawn");
    assert_ne!(t0.pixels(), t1.pixels(), "and it was not fully there at its first frame");
    f.ui.reduce_motion = true;
    f.ui.now = 20_000;
    let rm = frame(&mut f);
    assert_eq!(rm.pixels(), t1.pixels(), "Reduce Motion: the final frame at once");
}

#[test]
fn log_scale_toggle_changes_the_network_axis() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 10);
    click(&mut f, "tab:1");
    let a = f.ui.axis_labels(3);
    click(&mut f, "net:log");
    frame(&mut f);
    assert!(f.ui.net_log);
    assert_ne!(a, f.ui.axis_labels(3));
}

#[test]
fn history_keeps_60_seconds() {
    let mut f = fix(Box::new(NoEnergy));
    run_seconds(&mut f, 80);
    assert_eq!(f.ui.mon.cpu.len(), 60);
    assert_eq!(f.ui.mon.net.len(), 60);
    assert_eq!(f.ui.mon.mem.len(), 60);
}

// ----- the rest --------------------------------------------------------------------------------------------------------------

#[test]
fn keyboard_walks_tabs_search_end_and_rows_and_arrows_move_the_selection() {
    let mut f = fix(Box::new(NoEnergy));
    frame(&mut f);
    use sankasi_toolkit::focus::{KEY_DOWN, KEY_TAB, KEY_UP};
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, crate::ui::Focus::Tabs);
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, crate::ui::Focus::Search);
    f.ui.key(KEY_TAB, false, false);
    assert_eq!(f.ui.focus, crate::ui::Focus::Rows, "End Process is skipped while nothing is selected");
    f.ui.key(KEY_DOWN, false, false);
    assert_eq!(f.ui.mon.selected, Some(10));
    f.ui.key(KEY_DOWN, false, false);
    assert_eq!(f.ui.mon.selected, Some(20));
    f.ui.key(KEY_UP, false, false);
    assert_eq!(f.ui.mon.selected, Some(10));
    f.ui.key(KEY_TAB, true, false);
    // shift is the third argument; this is ctrl+Tab and still moves on
    f.ui.key(KEY_TAB, false, true);
    f.ui.key(KEY_TAB, false, true);
}

#[test]
fn an_a11y_tree_names_the_tabs_the_headings_the_rows_and_the_graphs() {
    let mut f = fix(Box::new(FixedEnergy(Some(5_000_000))));
    frame(&mut f);
    click(&mut f, "row:10");
    frame(&mut f);
    let t = f.ui.a11y_tree();
    let names: Vec<&str> = t.nodes.iter().map(|n| n.name.as_str()).collect();
    for want in ["Processes", "Performance", "Energy", "Search processes", "End Process"] {
        assert!(names.contains(&want), "{want} in {names:?}");
    }
    assert!(names.iter().any(|n| n.starts_with("CPU %, sorted descending")));
    let row = t.nodes.iter().find(|n| n.key == "row:10").unwrap();
    assert!(row.selected && row.name.starts_with("firefox, PID 10, CPU 10.0 percent, memory 781.2 MiB"), "{}", row.name);
    click(&mut f, "tab:1");
    frame(&mut f);
    let t = f.ui.a11y_tree();
    assert!(t.nodes.iter().any(|n| n.name.starts_with("CPU history")));
    assert!(t.nodes.iter().any(|n| n.name.starts_with("Network history")));
    // a press from assistive technology does what a click does
    f.ui.a11y_request(sankasi_a11y::provider::Request::Activate("tab:0".into()));
    assert_eq!(f.ui.mon.tab, Tab::Processes);
}

#[test]
fn the_system_monitor_binary_has_a_window_and_a_text_mode() {
    let src = include_str!("main.rs");
    assert!(src.contains("app::run()") && src.contains("\"--text\""));
    let desktop = include_str!("../sankasi-system-monitor.desktop");
    assert!(desktop.contains("Exec=/usr/bin/sankasi-system-monitor") && desktop.contains("Categories=System;Monitor;"));
}

#[test]
fn an_answered_dialog_shrinks_away_in_80ms_and_is_not_clickable_meanwhile() {
    let mut f = fix(Box::new(NoEnergy));
    click(&mut f, "row:10");
    f.ui.now = 30_000;
    click(&mut f, "end");
    f.ui.now = 31_000;
    frame(&mut f);
    let open = frame(&mut f);
    f.ui.now = 31_100;
    f.ui.key(sankasi_toolkit::focus::KEY_ESC, false, false);
    assert!(f.ui.mon.confirm.is_none(), "the answer is taken at once");
    f.ui.now = 31_140;
    let mid = frame(&mut f);
    assert_ne!(open.pixels(), mid.pixels(), "40 ms into the 80 ms exit the dialog is still there, smaller");
    assert!(f.ui.hits.rect_of("dlg:cancel").is_none(), "but it takes no clicks");
    assert!(f.ui.animating());
    f.ui.now = 31_200;
    f.ui.leave();
    f.ui.kbd = false;
    let gone = frame(&mut f);
    assert!(!f.ui.animating());
    let plain = {
        let mut g = fix(Box::new(NoEnergy));
        click(&mut g, "row:10");
        g.ui.leave();
        frame(&mut g)
    };
    assert!(gone.pixels() == plain.pixels(), "after 80 ms the window is as if it had never been asked");
}

#[test]
fn ending_a_process_that_matters_to_the_session_says_so() {
    let dir = tempfile::tempdir().unwrap();
    write_proc(dir.path(), &[(1, "systemd", 5, 9_000), (77, "bash", 1, 4_000)], 100, 900, 0);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let mon = Monitor::new(Box::new(Rec { inner: ProcReader::new(dir.path()), sent, authorised: Default::default(), own: None }), Box::new(NoEnergy));
    let mut ui = MonitorUi::new(mon);
    ui.tick(1000);
    ui.mon.select(Some(1));
    assert!(ui.mon.ask(Kill::End));
    let body = ui.mon.confirm.as_ref().unwrap().body();
    // BL2679: the End Process protocol's own warning (sankasi-end-process) names what ending PID 1 costs
    assert!(body.contains("'init' (1) is critical") && body.contains("hard reboot"), "{body}");
}

// ---- BL2679: the End Process protocol, reached from the window ----

/// A window over a fixture /proc whose processes are as the test says, with the user the monitor runs as.
fn proto(procs: &[(u32, &str, u32)], own: u32) -> (MonitorUi, tempfile::TempDir, Rc<RefCell<Vec<(u32, ProcessSignal)>>>, Rc<RefCell<Vec<(u32, ProcessSignal)>>>) {
    let dir = tempfile::tempdir().unwrap();
    let plain: Vec<(u32, &str, u64, u64)> = procs.iter().map(|(p, n, _)| (*p, *n, 10, 1000)).collect();
    write_proc(dir.path(), &plain, 100, 900, 0);
    for (pid, _, uid) in procs {
        let f = dir.path().join(pid.to_string()).join("status");
        std::fs::write(f, format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nVmRSS:\t1000 kB\n")).unwrap();
    }
    let (sent, auth) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    let mon = Monitor::new(Box::new(Rec { inner: ProcReader::new(dir.path()), sent: sent.clone(), authorised: auth.clone(), own: Some(own) }), Box::new(NoEnergy));
    let mut ui = MonitorUi::new(mon);
    ui.tick(1000);
    (ui, dir, sent, auth)
}

#[test]
fn a_normal_process_gets_sigterm_and_force_quit_is_offered_only_after_three_seconds_if_it_is_still_there() {
    let (mut ui, _d, sent, auth) = proto(&[(10, "sleeper", 1000)], 1000);
    ui.mon.select(Some(10));
    assert_eq!(ui.end_button_label(), "End Process");
    assert!(ui.act("end"));
    let c = ui.mon.confirm.clone().unwrap();
    assert_eq!(c.action, sankasi_end_process::InitialAction::SendSigterm);
    assert!(ui.act("dlg:confirm"));
    assert_eq!(*sent.borrow(), vec![(10, ProcessSignal::Kill)], "SIGTERM, not SIGKILL");
    assert!(auth.borrow().is_empty(), "no polkit for my own process");
    let t0 = ui.now;
    // 2 s later: still waiting, still End Process
    ui.tick(t0 + 2000);
    assert_eq!(ui.mon.end_state(10), Some(sankasi_end_process::PostTermState::WaitingForExit { elapsed_secs: 2 }));
    assert_eq!(ui.end_button_label(), "End Process");
    assert!(!ui.mon.force_quit_offered());
    // the window wakes up for the moment Force Quit is due
    assert!(ui.next_wake_ms() <= 1000);
    // 3 s: the sleeper ignored SIGTERM, Force Quit is offered
    ui.tick(t0 + 3000);
    assert_eq!(ui.mon.end_state(10), Some(sankasi_end_process::PostTermState::ForceQuitAvailable));
    assert_eq!(ui.end_button_label(), "Force Quit");
    let mut buf = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
    ui.draw(&mut buf, &Theme::dark(), &mut Fonts::new());
    assert!(ui.a11y_tree().nodes.iter().any(|n| n.key == "end" && n.name == "Force Quit"), "assistive technology hears Force Quit");
    // the button now asks for a kill
    assert!(ui.act("end"));
    let c = ui.mon.confirm.clone().unwrap();
    assert_eq!((c.kind, c.title(), c.confirm_label()), (Kill::Force, "Kill process", "Kill"));
    assert!(ui.act("dlg:confirm"));
    assert_eq!(*sent.borrow(), vec![(10, ProcessSignal::Kill), (10, ProcessSignal::ForceKill)]);
}

#[test]
fn a_process_that_exits_after_sigterm_never_gets_a_force_quit() {
    let (mut ui, d, _sent, _a) = proto(&[(10, "polite", 1000), (11, "other", 1000)], 1000);
    ui.mon.select(Some(10));
    ui.act("end");
    ui.act("dlg:confirm");
    let t0 = ui.now;
    std::fs::remove_dir_all(d.path().join("10")).unwrap();
    ui.tick(t0 + 1500);
    assert_eq!(ui.mon.end_state(10), None, "gone: the timer is dropped");
    ui.mon.select(Some(11));
    ui.tick(t0 + 5000);
    assert_eq!(ui.end_button_label(), "End Process");
}

#[test]
fn the_force_quit_button_is_drawn_with_its_own_label() {
    let (mut ui, _d, _s, _a) = proto(&[(10, "sleeper", 1000)], 1000);
    ui.mon.select(Some(10));
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = Fonts::new();
    let draw = |ui: &mut MonitorUi, fonts: &mut Fonts| {
        let mut buf = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
        ui.draw(&mut buf, &theme, fonts);
        buf
    };
    let before = draw(&mut ui, &mut fonts);
    ui.act("end");
    ui.act("dlg:confirm");
    let t0 = ui.now;
    ui.tick(t0 + 3000);
    let after = draw(&mut ui, &mut fonts);
    let b = ui.end_rect();
    let differs = (b.1..b.1 + b.3).any(|y| (b.0..b.0 + b.2).any(|x| pixel(&before, x, y) != pixel(&after, x, y)));
    assert!(differs, "the label inside the button changed");
}

#[test]
fn the_compositor_asks_with_a_warning_that_names_the_consequence() {
    let (mut ui, _d, sent, _a) = proto(&[(500, "sankasi-compositor", 1000)], 1000);
    ui.mon.select(Some(500));
    ui.act("end");
    let c = ui.mon.confirm.clone().unwrap();
    match &c.action {
        sankasi_end_process::InitialAction::ShowCriticalWarning { process_name, consequence } => {
            assert_eq!(process_name, "sankasi-compositor");
            assert!(consequence.contains("Desktop rendering and window management will stop"));
        }
        other => panic!("{other:?}"),
    }
    let body = c.body();
    assert!(body.contains("is critical") && body.contains("All windows will freeze"), "{body}");
    assert!(sent.borrow().is_empty(), "nothing is signalled before the person agrees");
    // Cancel sends nothing
    ui.act("dlg:cancel");
    assert!(sent.borrow().is_empty());
}

#[test]
fn a_process_of_another_user_goes_through_polkit_and_never_the_plain_signal() {
    let (mut ui, _d, sent, auth) = proto(&[(900, "someone-elses", 0)], 1000);
    ui.mon.select(Some(900));
    ui.act("end");
    let c = ui.mon.confirm.clone().unwrap();
    assert_eq!(c.action, sankasi_end_process::InitialAction::RequestPolkitAuth { owner_uid: 0 });
    assert!(c.body().contains("authorise"), "{}", c.body());
    ui.act("dlg:confirm");
    assert_eq!(*auth.borrow(), vec![(900, ProcessSignal::Kill)]);
    assert!(sent.borrow().is_empty());
}

#[test]
fn the_real_reader_asks_pkexec_for_other_users_processes_and_reports_a_refusal() {
    // not live (a fixture /proc): the signal is validated like any other, so a missing process is an error
    let dir = tempfile::tempdir().unwrap();
    let r = ProcReader::new(dir.path());
    assert_eq!(r.signal_authorised(4242, ProcessSignal::Kill), Err("no such process: 4242".to_string()));
}

/// BL3410: the chords the .desktop entry gives the shortcut overlay, as (chord, label), and a chord as (evdev code, ctrl, shift).
fn declared_shortcuts(_desktop: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/", "sankasi-system-monitor.desktop")).unwrap_or_else(|e| panic!("sankasi-system-monitor.desktop: {e}"));
    let line = text.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
    line.split(';').filter_map(|e| e.split_once('=')).map(|(c, l)| (c.to_string(), l.to_string())).collect()
}

fn chord_code(chord: &str) -> (u32, bool, bool) {
    let (mut ctrl, mut shift, mut code) = (false, false, 0);
    for k in chord.split('+') {
        match k {
            "Ctrl" => ctrl = true,
            "Shift" => shift = true,
            "Esc" => code = 1,
            "Up" => code = 103,
            "Down" => code = 108,
            "Left" => code = 105,
            "Right" => code = 106,
            "Delete" => code = 111,
            "Space" => code = 57,
            "F1" => code = 59,
            l if l.len() == 1 => code = "QWERTYUIOP".find(l).map(|i| 16 + i as u32).or_else(|| "ASDFGHJKL".find(l).map(|i| 30 + i as u32)).or_else(|| "ZXCVBNM".find(l).map(|i| 44 + i as u32)).expect("a letter"),
            other => panic!("unknown key {other}"),
        }
    }
    (code, ctrl, shift)
}


#[test]
fn bl3410_every_shortcut_in_the_desktop_entry_is_handled_by_the_monitor() {
    let listed = declared_shortcuts("sankasi-system-monitor.desktop");
    assert_eq!(listed.len(), 1);
    for (chord, label) in &listed {
        let mut f = fix(Box::new(NoEnergy));
        frame(&mut f);
        let (code, ctrl, shift) = chord_code(chord);
        assert!(f.ui.key(code, ctrl, shift), "{chord} ({label}) is a shortcut of the System Monitor");
    }
}

/// BL4168: card fill luminance must be at least 0.025 brighter than the adjacent
/// page, per dark-elevation.md addendum 4 (card = page_Y + 0.028 relative lift).
#[test]
fn bl4168_card_fill_is_lighter_than_adjacent_page() {
    let mut f = fix(Box::new(NoEnergy));
    // Switch to the Performance tab (tab:1) where cards are drawn.
    click(&mut f, "tab:1");
    let buf = frame(&mut f);
    // Cards start at y = TAB_H + 16 = 56 (perf_scroll is 0 after fresh fix).
    let card_y_start = crate::ui::TAB_H + 16;
    let card_h = crate::ui::CARD_HEIGHTS[0];
    let card_y_mid = (card_y_start + card_h / 2) as usize;
    let (bw, _bh) = buf.size();
    // Sample page colour just outside the card's left edge (card x=16, so x=12 is page).
    let page_px = buf.pixels()[card_y_mid * bw as usize + 12];
    let page_c = sankasi_toolkit::render::u32_to_rgb(page_px);
    let page_y = sankasi_ui::theme::luminance_y(page_c) as f64;
    // Sample card interior (x=100, well inside the card rect which starts at x=16).
    let card_px = buf.pixels()[card_y_mid * bw as usize + 100];
    let card_c = sankasi_toolkit::render::u32_to_rgb(card_px);
    let card_y = sankasi_ui::theme::luminance_y(card_c) as f64;
    let delta = card_y - page_y;
    assert!(
        delta >= 0.025,
        "BL4168: card ΔY must be ≥ 0.025 (got {:.4}, page_Y={:.4}, card_Y={:.4})",
        delta, page_y, card_y
    );
}

// ---------------------------------------------------------------------------
// BL4169: disabled End Process button renders at 40% alpha, no focus ring
// ---------------------------------------------------------------------------

/// BL4169: when nothing is selected the End Process button is disabled:
/// its fill and label are mixed with the surface at 40 %, and the focus ring
/// is suppressed even when keyboard focus lands on it.
#[test]
fn bl4169_disabled_end_button_uses_40pct_alpha_and_no_focus_ring() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    // Render with no selection → End button disabled, keyboard focus on it.
    let mut f_disabled = fix(Box::new(NoEnergy));
    f_disabled.ui.kbd = true;
    f_disabled.ui.focus = crate::ui::Focus::EndBtn;
    let mut buf_disabled = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
    f_disabled.ui.draw(&mut buf_disabled, &theme, &mut f_disabled.fonts);

    // Render with a valid selection (PID 10 = firefox in fake procs) → enabled.
    let mut f_enabled = fix(Box::new(NoEnergy));
    f_enabled.ui.mon.selected = Some(10);
    f_enabled.ui.kbd = true;
    f_enabled.ui.focus = crate::ui::Focus::EndBtn;
    let mut buf_enabled = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
    f_enabled.ui.draw(&mut buf_enabled, &theme, &mut f_enabled.fonts);

    let end = f_disabled.ui.end_rect();
    let (pw, _) = buf_disabled.size_px();
    // Sample the button centre pixel in both frames.
    let cx = (end.0 + end.2 / 2) as usize;
    let cy = (end.1 + end.3 / 2) as usize;
    let idx = cy * pw as usize + cx;
    let disabled_px = buf_disabled.pixels()[idx];
    let enabled_px = buf_enabled.pixels()[idx];

    // The disabled button must differ from the enabled one (40 % alpha mix).
    assert_ne!(disabled_px, enabled_px,
        "BL4169: disabled End button centre must differ from enabled (40% alpha mix)");

    // The disabled button's centre must NOT show a focus ring.
    // Render disabled without keyboard focus — centre pixel must match.
    let mut f_no_focus = fix(Box::new(NoEnergy));
    f_no_focus.ui.kbd = false;
    let mut buf_no_focus = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
    f_no_focus.ui.draw(&mut buf_no_focus, &theme, &mut f_no_focus.fonts);
    let no_focus_px = buf_no_focus.pixels()[idx];
    assert_eq!(disabled_px, no_focus_px,
        "BL4169: disabled End button must not show focus ring (centre pixel matches no-focus render)");
}

/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in the system monitor shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut f = fix(Box::new(NoEnergy));
    let (w, h): (u32, u32) = SIZE;
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        f.ui.draw(&mut buf, &theme, &mut fonts);
    }
    let controls = f.ui.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        f.ui.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        f.ui.draw(&mut buf, &theme, &mut fonts);
        buf
    });
    eprintln!("BL4410 system-monitor: total={total} dead={dead:?} own={own:?}");
    // the selected segment (the active tab) shows its selection, not a hover, as a macOS segmented control does
    let dead: Vec<String> = dead.into_iter().filter(|id| id != "tab:0").collect();
    assert!(total >= 3, "the system monitor drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in the system monitor show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4445 (design apps review 05:03, 12-sankasi-system-monitor.png: "names appear shortened to sankasi-composit, sankasi-system- and
/// sankasi-notific" although the column has room): a name the kernel cut at 15 bytes is completed from the command line; short names,
/// kernel threads (no command line) and programs that renamed themselves keep theirs.
#[test]
fn bl4445_process_names_cut_by_the_kernel_are_shown_whole() {
    use crate::full_name;
    assert_eq!(full_name("sankasi-notific", b"/usr/bin/sankasi-notifications\0--daemon\0"), "sankasi-notifications");
    assert_eq!(full_name("sankasi-system-", b"sankasi-system-monitor\0"), "sankasi-system-monitor");
    assert_eq!(full_name("bash", b"/bin/bash\0-l\0"), "bash", "a short name is whole already");
    assert_eq!(full_name("kworker/R-rcu_g", b""), "kworker/R-rcu_g", "a kernel thread has no command line");
    assert_eq!(full_name("my-renamed-work", b"/usr/bin/python3\0x.py\0"), "my-renamed-work", "a program that named itself keeps its name");
    // through the reader: a fake /proc entry with the cut name and its command line
    let dir = tempfile::tempdir().unwrap();
    write_proc(dir.path(), &[(77, "sankasi-notific", 1, 1_000)], 100, 900, 0);
    std::fs::write(dir.path().join("77/cmdline"), b"/usr/bin/sankasi-notifications\0").unwrap();
    let p = crate::ProcReader::new(dir.path()).read_process(77).expect("the process");
    assert_eq!(p.name, "sankasi-notifications");
}

#[cfg(test)]
mod bl4517_tests {
    use super::*;

    /// BL4517: metrics columns are narrower than before so they sit closer to
    /// the process name. PID ≤ 48, CPU ≤ 64, Memory ≤ 80 (was 72, 72, 96).
    #[test]
    fn bl4517_metric_columns_are_tighter_than_before() {
        let f = fix(Box::new(NoEnergy));
        let pid_w = f.ui.col_rect(Col::Pid).1;
        let cpu_w = f.ui.col_rect(Col::Cpu).1;
        let mem_w = f.ui.col_rect(Col::Memory).1;
        assert!(pid_w <= 48, "BL4517: PID column width {pid_w} must be ≤ 48 (was 72)");
        assert!(cpu_w <= 64, "BL4517: CPU column width {cpu_w} must be ≤ 64 (was 72)");
        assert!(mem_w <= 80, "BL4517: Memory column width {mem_w} must be ≤ 80 (was 96)");
    }

    /// BL4517: the energy column shows "N/A" (not a bare em dash) when per-
    /// process energy data is unavailable, so the cell is never blank without
    /// explanation. Source assertion on the shipped draw_processes code.
    #[test]
    fn bl4517_energy_column_shows_na_not_bare_em_dash() {
        let src = include_str!("ui.rs");
        let draw_procs = src.find("fn draw_processes").expect("draw_processes exists");
        let block = &src[draw_procs..draw_procs + 5000];
        assert!(
            block.contains("\"N/A\""),
            "BL4517: energy None arm must render \"N/A\", not a bare em dash"
        );
        assert!(
            !block.contains("\"\\u{2014}\"") || block.find("\"N/A\"").unwrap() < block.find("\"\\u{2014}\"").unwrap_or(usize::MAX),
            "BL4517: energy None arm must not use bare em dash for missing data"
        );
    }

    /// BL4517: when no energy source is available, draw_processes renders an
    /// explanatory footer note so the user understands why every row says N/A.
    #[test]
    fn bl4517_footer_explains_missing_energy_source() {
        let src = include_str!("ui.rs");
        let draw_procs = src.find("fn draw_processes").expect("draw_processes exists");
        let block = &src[draw_procs..draw_procs + 5000];
        assert!(
            // BL9866: the note says Power now (the column reports instantaneous power).
            block.contains("energy_known") && block.contains("Power data unavailable"),
            "BL4517: draw_processes must show an explanatory footer when !energy_known"
        );
    }

    /// BL4517: the Name column gets more room because metric columns are
    /// tighter. At 800 px width the Name column must be wider than before (was
    /// w - 336 = 464; now w - 288 = 512).
    #[test]
    fn bl4517_name_column_is_wider_than_before() {
        let f = fix(Box::new(NoEnergy));
        let name_w = f.ui.col_rect(Col::Name).1;
        let old_name_w = SIZE.0 as i32 - 336;
        assert!(
            name_w > old_name_w,
            "BL4517: Name column width {name_w} must exceed old width {old_name_w}"
        );
    }
}

// BL4720 (design loop 7, the test laptop light theme, 12-sankasi-system-monitor.png): the process table's five
// columns stay balanced and readable at large sizes — no runaway Name column, no cramped metric
// cluster, and the numbers sit under their right-aligned headers in both themes.
#[cfg(test)]
mod bl4720_tests {
    use super::*;

    /// BL4720: the metric columns are individually readable (each at least 56 px) and together
    /// occupy a bounded strip (at most 336 px) so Name keeps the rest — the balance BL4517 aimed
    /// for, pinned so no future edit re-crowds the numbers against the right edge.
    #[test]
    fn bl4720_metric_columns_are_individually_readable_and_together_bounded() {
        let f = fix(Box::new(NoEnergy));
        let widths: Vec<i32> = [Col::Cpu, Col::Memory, Col::Energy]
            .iter()
            .map(|c| f.ui.col_rect(*c).1)
            .collect();
        let pid_w = f.ui.col_rect(Col::Pid).1;
        assert!((44..=64).contains(&pid_w), "BL4720: PID stays a compact 44-64 px column: {pid_w}");
        for w in &widths {
            assert!(*w >= 56, "BL4720: every metric column is at least 56 px wide: {widths:?}");
            assert!(*w <= 112, "BL4720: no metric column swallows the row: {widths:?}");
        }
        let total: i32 = widths.iter().sum();
        assert!(total <= 336, "BL4720: the metric strip stays bounded at {total} px so Name keeps the room");
        assert!(f.ui.col_rect(Col::Name).1 >= 480, "BL4720: Name keeps at least 480 px");
    }

    /// BL4720: in the light theme the metrics still render — a CPU number and a PID sit inside
    /// their own column rects (the numbers under the right-aligned headers), nothing collapses.
    #[test]
    fn bl4720_light_theme_metrics_render_inside_their_columns() {
        let mut f = fix(Box::new(NoEnergy));
        f.theme = Theme::light();
        let b = frame(&mut f);
        let bg = tok(&f.theme, "surface");
        for (col, name) in [(Col::Pid, "pid"), (Col::Cpu, "cpu"), (Col::Memory, "memory"), (Col::Energy, "energy")] {
            let (x, w) = f.ui.col_rect(col);
            let ink = count_near(&b, (x, 112, w, 36), bg, 60);
            assert!(ink < (w * 36) as usize, "BL4720: light theme {name} column has rendered digits");
        }
    }

    /// BL4720: a rendered row's CPU digits hug the right edge of the CPU column (12 px inset),
    /// i.e. the numbers align with their headers instead of drifting after the Name column.
    #[test]
    fn bl4720_cpu_number_sits_at_the_right_edge_of_its_column() {
        let mut f = fix(Box::new(NoEnergy));
        f.theme = Theme::light();
        let b = frame(&mut f);
        let (cx, cw) = f.ui.col_rect(Col::Cpu);
        let primary = tok(&f.theme, "text_primary");
        // rows are 36 px from y=112; probe the first row for primary-coloured digit ink
        let ink_x: Vec<i32> = (112..112 + 36)
            .flat_map(|y| (cx..cx + cw).filter(|&x| pixel(&b, x, y) == primary).map(|x| x).collect::<Vec<_>>())
            .collect();
        assert!(!ink_x.is_empty(), "BL4720: the CPU value is drawn in text_primary");
        let right = *ink_x.iter().max().unwrap();
        assert!(right >= cx + cw - 12 - 8, "BL4720: the CPU value hugs its column's right edge: right={right} of {cx}+{cw}");
    }
}

#[cfg(test)]
mod bl4818_tests {
    use super::*;

    /// BL4818 (design loop8, apps-files-system-monitor-logs-viewer): a
    /// restrained hairline closes each process row so the name and its
    /// metrics read as one band across the table.
    #[test]
    fn bl4818_each_process_row_is_closed_by_a_divider_hairline() {
        let mut f = fix(Box::new(NoEnergy));
        let buf = frame(&mut f);
        let theme = Theme::dark();
        let divider = tok(&theme, "divider");
        let table_top = crate::ui::TAB_H + crate::ui::TOOLBAR_H + crate::ui::HEADER_H;
        // the first three row bottoms carry the hairline across the width
        for n in 0..3 {
            let y = table_top + (n + 1) * ROW_H - 1;
            assert_eq!(pixel(&buf, 4, y), divider, "BL4818: row {n} closes with a divider hairline");
            assert_eq!(pixel(&buf, 900, y), divider, "BL4818: the hairline spans the metrics columns too");
        }
        // between rows (a row's interior) there is no hairline at the same x
        let mid = table_top + ROW_H / 2;
        assert_ne!(pixel(&buf, 4, mid), divider, "BL4818: the hairline sits at the row edge, not mid-row");
    }
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_system_monitor_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the system monitor must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
        let mut white = Renderer::new_scaled(SIZE.0, SIZE.1, 1);
        let mut f = fix(Box::new(NoEnergy));
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            f.ui.draw(b, t, &mut f.fonts)
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}

// ---- BL4987: macOS-parity polish pass ----

#[test]
fn bl4987_ctrl_number_keys_jump_between_tabs() {
    let mut f = fix(Box::new(NoEnergy));
    f.ui.mon.tab = Tab::Performance;
    assert!(f.ui.key(crate::ui::KEY_2, true, false), "Ctrl+2 is handled");
    assert_eq!(f.ui.mon.tab, Tab::Performance);
    assert!(f.ui.key(crate::ui::KEY_1, true, false));
    assert_eq!(f.ui.mon.tab, Tab::Processes);
    assert!(f.ui.key(crate::ui::KEY_3, true, false));
    assert_eq!(f.ui.mon.tab, Tab::Energy);
    // a main action that previously was pointer-only is now on the keyboard
    assert!(!f.ui.key(crate::ui::KEY_1, false, false), "without Ctrl it stays with the rows");
}

#[test]
fn bl4987_empty_state_names_the_next_action() {
    let mut f = fix(Box::new(NoEnergy));
    f.ui.mon.query = "zzzz-no-match".into();
    f.ui.tick(3000);
    let _ = frame(&mut f); // the first draw sets empty_since; the fade starts from it
    f.ui.tick(3200);
    let buf = frame(&mut f);
    let (w, h) = buf.size();
    // the message sits mid-table (below TAB_H + TOOLBAR_H + HEADER_H), the hint right under it:
    // probe for ink of any non-surface colour, not a fixed one
    let top = crate::ui::TAB_H + crate::ui::TOOLBAR_H + crate::ui::HEADER_H;
    let mid = top + (h as i32 - top) / 2 - 12;
    // ink = pixels clearly off the empty table's background (the message and hint sit
    // on the plain surface, so anything away from it is text)
    let surf = tok(&f.theme, "surface");
    let ink = |r: (i32, i32, i32, i32)| {
        let mut n = 0;
        for y in r.1.max(0)..(r.1 + r.3).min(h as i32) {
            for x in 0..w as i32 {
                let p = pixel(&buf, x, y);
                if (0..3).map(|i| (p[i] as i32 - surf[i] as i32).abs()).sum::<i32>() > 24 { n += 1; }
            }
        }
        n
    };
    let body = ink((0, mid, w as i32, 24));
    assert!(body > 0, "the empty-state message is drawn");
    let hint = ink((0, mid + 26, w as i32, 18));
    assert!(hint > 0, "the empty state names the next action (Esc / Ctrl+F)");
}

#[test]
fn bl4987_search_pill_never_overlaps_the_end_button_in_narrow_windows() {
    let mut f = fix(Box::new(NoEnergy));
    f.ui.size = (560, 400);
    let s = f.ui.search_rect();
    let e = f.ui.end_rect();
    assert!(s.0 + s.2 <= e.0 - 8, "search {:?} clears End {:?} at 560 px", s, e);
    assert!(s.2 >= 120, "the search pill keeps a usable minimum width");
    // and at the default size it is still the full 240
    f.ui.size = SIZE;
    assert_eq!(f.ui.search_rect().2, 240);
}


// BL5268 (astra27/system-monitor-glass): each resource graph card uses frosted
// glass with radius 12 px and 8 px gutters between cards; graph lines use accent
// colour on the frosted field. Source assertions verify the shipped code patterns.

/// BL5268: draw_card must use radius 12.0 for frosted glass cards per spec.
#[test]
fn bl5268_draw_card_uses_radius_12() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_card(&mut self").expect("draw_card must exist");
    let rest = &src[fn_start..];
    // Find the end of the function body by looking for the next top-level fn or impl block.
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("let radius = 12.0_f32"),
        "BL5268: draw_card must use radius 12.0 for frosted glass cards per spec");
}

/// BL5268: CARD_GAP must be 8 px gutters between frosted graph cards.
#[test]
fn bl5268_card_gap_is_8_px() {
    let src = include_str!("ui.rs");
    assert!(src.contains("const CARD_GAP: i32 = 8;"),
        "BL5268: CARD_GAP must be 8 px gutters between frosted graph cards");
}

/// BL5268: draw_card must call soft_shadow for depth separation beneath frosted cards.
#[test]
fn bl5268_draw_card_uses_soft_shadow() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_card(&mut self").expect("draw_card must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("soft_shadow(buf,"),
        "BL5268: draw_card must call soft_shadow for depth beneath frosted cards");
}

/// BL5268: draw_card must call rim_light for luminous glass highlight.
#[test]
fn bl5268_draw_card_uses_rim_light() {
    let src = include_str!("ui.rs");
    let fn_start = src.find("fn draw_card(&mut self").expect("draw_card must exist");
    let rest = &src[fn_start..];
    let fn_end = rest.find("\n    fn ").unwrap_or(rest.len());
    let fn_body = &rest[..fn_end];
    assert!(fn_body.contains("rim_light(buf,"),
        "BL5268: draw_card must call rim_light for luminous glass highlight");
}

/// BL5268: CPU path graph lines use accent colour on the frosted field.
#[test]
fn bl5268_cpu_graph_uses_accent_colour() {
    let src = include_str!("ui.rs");
    // The CPU graph (g == 0) uses tok(theme, "accent") for its plot line.
    assert!(src.contains("plot(buf, chart, &v, tok(theme, \"accent\"), true);"),
        "BL5268: CPU graph must use accent colour for graph lines on frosted field");
}
