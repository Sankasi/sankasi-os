//! BL9907 (owner/settings-mac-general-date-time): the Date & Time pane in the capture's cards — a fake timedatectl and
//! systemctl (each call logged), zone tables, a timesyncd drop-in directory — read through the real pointer path.

use super::datetime_mac::{self, Edit};
use super::hits::{self, Act};
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Hit;
use std::os::unix::fs::PermissionsExt;

const W: u32 = 960;

fn script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// The zone tables the pane's picker searches (city and country).
fn zone_tables(dir: &std::path::Path) {
    let zi = dir.join("zoneinfo");
    std::fs::create_dir_all(&zi).unwrap();
    std::fs::write(
        zi.join("iso3166.tab"),
        "US\tUnited States\nGB\tBritain (UK)\nIN\tIndia\n",
    )
    .unwrap();
    std::fs::write(
        zi.join("zone.tab"),
        "US\t+404251-0740023\tAmerica/New_York\nUS\t+314658-0970255\tAmerica/Chicago\nUS\t+314658-0970255\tAmerica/El_Paso\nGB\t+513030-0000731\tEurope/London\nIN\t+2232+08822\tAsia/Kolkata\n",
    )
    .unwrap();
    // the abbreviation the "Time zone" row shows (a version 2 header's last parenthesis)
    let el_paso = zi.join("America").join("El_Paso");
    std::fs::create_dir_all(el_paso.parent().unwrap()).unwrap();
    std::fs::write(el_paso, "# Comment (MST) -> MDT\n").unwrap();
    crate::tenv::set_var("SANKASI_TEST_ZONEINFO_DIR", zi.to_str().unwrap());
}

/// A fixture: timedatectl (NTP on, zone Europe/London), a systemctl without the automatic-timezoned unit, a drop-in
/// directory and a timesyncd server. Returns the directory; remove with `drop`.
struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display();
        let td = script(
            dir.path(),
            "timedatectl",
            &format!(
                r#"#!/bin/sh
D={d}
case "$1" in
  show) case "$2" in
          --property=Timezone) cat $D/tz;;
          --property=NTP|--property=NTPSynchronized) cat $D/ntp;;
          --property=CanNTP) echo yes;;
        esac;;
  show-timesync) echo ntp.example.org;;
  set-ntp) if [ "$2" = true ]; then echo yes > $D/ntp; else echo no > $D/ntp; fi; echo "set-ntp $2" >> $D/log;;
  set-timezone) echo "$2" > $D/tz; echo "set-timezone $2" >> $D/log;;
  set-time) echo "set-time $2" >> $D/log;;
  list-timezones) cat $D/zones;;
esac
"#,
            ),
        );
        crate::tenv::set_var("SANKASI_TEST_SERVICE_TIMEDATECTL", td.to_str().unwrap());
        std::fs::write(dir.path().join("tz"), "Europe/London\n").unwrap();
        std::fs::write(dir.path().join("ntp"), "yes\n").unwrap();
        std::fs::write(
            dir.path().join("zones"),
            "America/Chicago\nAmerica/El_Paso\nAmerica/New_York\nAsia/Kolkata\nEurope/London\nUTC\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("log"), "").unwrap();
        std::fs::create_dir_all(dir.path().join("timesyncd")).unwrap();
        // no timesync clock file: the service has never set the clock ("not yet")
        crate::tenv::set_var("SANKASI_TEST_TIMESYNCD_DIR", dir.path().join("timesyncd").to_str().unwrap());
        crate::tenv::set_var("SANKASI_TEST_TIMESYNC_CLOCK", dir.path().join("timesyncclock").to_str().unwrap());
        zone_tables(dir.path());
        datetime_mac::reset();
        Fixture(dir)
    }

    /// A systemctl: `with_auto` makes automatic-timezoned.service exist (its state in `auto`).
    fn systemctl(&self, with_auto: bool) {
        if !with_auto {
            crate::tenv::remove_var("SANKASI_TEST_SERVICE_SYSTEMCTL");
            return;
        }
        let sc = script(
            self.0.path(),
            "systemctl",
            &format!(
                r#"#!/bin/sh
D={}
case "$1" in
  cat) exit 0;;
  is-enabled) cat $D/auto 2>/dev/null || echo disabled;;
  enable) echo enabled > $D/auto; echo "enable $2 $3" >> $D/log;;
  disable) echo disabled > $D/auto; echo "disable $2 $3" >> $D/log;;
esac
"#,
                self.0.path().display()
            ),
        );
        crate::tenv::set_var("SANKASI_TEST_SERVICE_SYSTEMCTL", sc.to_str().unwrap());
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.path().join("log"))
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for k in [
            "SANKASI_TEST_SERVICE_TIMEDATECTL",
            "SANKASI_TEST_SERVICE_SYSTEMCTL",
            "SANKASI_TEST_TIMESYNCD_DIR",
            "SANKASI_TEST_TIMESYNC_CLOCK",
            "SANKASI_TEST_ZONEINFO_DIR",
        ] {
            crate::tenv::remove_var(k);
        }
    }
}

/// The hits of a drawn pane.
fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

fn hits_of(act: &Act) -> Vec<Hit> {
    hits::all().into_iter().filter(|h| &h.act == act).collect()
}

fn render() -> (sankasi_toolkit::render::Renderer, sankasi_ui::theme::Theme, sankasi_toolkit::text::FontCache) {
    let theme = sankasi_ui::theme::Theme::dark();
    let font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut buf = sankasi_toolkit::render::Renderer::new(W + 40, 2400);
    buf.clear(theme.bg);
    (buf, theme, font)
}

/// BL9907: the three cards in the capture's order, with the capture's labels.
#[test]
fn bl9907_the_capture_cards_and_their_order() {
    let f = Fixture::new();
    let (mut buf, theme, mut font) = render();
    hits::clear();
    datetime_mac::draw(&mut buf, &theme, &mut font, 20, 16, W);
    let texts: Vec<String> = {
        let log = super::TEXT_LOG.with(|l| l.borrow().clone());
        log.into_iter().map(|(t, _, _)| t).collect()
    };
    let at = |s: &str| texts.iter().position(|t| t == s).unwrap_or_else(|| panic!("{s} is not drawn: {texts:?}"));
    let ntp = at("Set time and date automatically");
    let source = at("Source");
    let date = at("Date and time");
    let h24 = at("24-hour time");
    // the row's label carries the capture's words; when the service is missing the pane says so on the same line
    let auto_tz = texts
        .iter()
        .position(|t| t.starts_with("Set time zone automatically using your current location"))
        .unwrap_or_else(|| panic!("the automatic time zone row is not drawn: {texts:?}"));
    let zone = at("Time zone");
    let city = at("Time zone city");
    let help = at("?");
    assert!(ntp < source && source < date && date < h24 && h24 < auto_tz && auto_tz < zone && zone < city && city < help,
        "the capture's order: {ntp} < {source} < {date} < {h24} < {auto_tz} < {zone} < {city} < {help}");
    // the Source row's value is the server in use
    assert!(texts.iter().any(|t| t.starts_with("ntp.example.org")), "the server is shown: {texts:?}");
    // the "Date and time" value is the capture's own format
    assert!(texts.iter().any(|t| t.contains(" at ")), "the date and time line: {texts:?}");
    // the help button is the last thing on the page, at its right
    let help_hit = hits_of(&Act::DateTimeHelp);
    assert_eq!(help_hit.len(), 1, "one help button");
}

/// BL9907: every control of the capture is registered, except the NTP switch when the time service is missing.
#[test]
fn bl9907_every_control_is_registered() {
    let f = Fixture::new();
    let mut s = open("Date & Time");
    let a = acts();
    assert!(a.contains(&Act::Ntp), "the automatic date and time switch");
    assert!(a.contains(&Act::NtpServerEdit), "the Source row's Set… button");
    assert!(a.contains(&Act::DateTimeValue), "the Date and time row");
    assert!(a.contains(&Act::Hour24), "the 24-hour switch");
    assert!(!a.contains(&Act::AutoTimezone), "no service here: a switch that cannot work registers no click target");
    assert!(a.iter().filter(|x| **x == Act::TzSearch).count() >= 2, "Time zone and Time zone city open the picker");
    assert!(a.contains(&Act::DateTimeHelp), "the help button");
    assert!(!a.contains(&Act::ClockFormatPick(0)) && !a.contains(&Act::ClockFormatPick(1)), "the capture has no clock format radios");
    redraw(&s);
}

/// BL9907: the switches and the Set… button drive timedated and the drop-in through the real click path.
#[test]
fn bl9907_the_switches_and_the_source_button_work() {
    let f = Fixture::new();
    let dir = f.path().to_path_buf();
    let mut s = open("Date & Time");
    // Set time and date automatically: off, then on
    assert!(click(&mut s, &Act::Ntp), "the switch is a control");
    assert_eq!(f.log(), ["set-ntp false"]);
    assert!(!crate::system_info::ntp_enabled());
    redraw(&s);
    // with the time service off, Date and time is typed by hand
    assert!(click(&mut s, &Act::DateTimeValue));
    assert_eq!(datetime_mac::edit(), Some(Edit::Date));
    datetime_mac::key(1);
    // the server: the Set… button types it, Return keeps it and writes timesyncd's drop-in
    assert!(click(&mut s, &Act::Ntp));
    assert_eq!(f.log().pop().unwrap(), "set-ntp true");
    redraw(&s);
    assert!(click(&mut s, &Act::NtpServerEdit));
    assert_eq!(datetime_mac::edit(), Some(Edit::Server));
    for _ in 0..32 {
        datetime_mac::key(14);
    }
    for c in "time.example.org".chars() {
        assert!(datetime_mac::typing(c));
    }
    crate::tenv::set_var("SANKASI_TEST_TIMESYNCD_DIR", dir.join("timesyncd").to_str().unwrap());
    datetime_mac::key(28);
    assert_eq!(datetime_mac::edit(), None, "the server is kept");
    assert!(datetime_mac::note().is_some_and(|(_, ok)| ok));
    let dropin = std::fs::read_to_string(dir.join("timesyncd").join("10-sankasi.conf")).unwrap();
    assert_eq!(dropin, "[Time]\nNTP=time.example.org\n", "timesyncd's drop-in");
    // 24-hour time: desktop.json, the top bar's choice
    let before = crate::desktop_config::load().clock_format_24h;
    assert!(click(&mut s, &Act::Hour24));
    assert_eq!(crate::system_info::use_24h(), !before);
    redraw(&s);
    let texts: Vec<String> = super::TEXT_LOG.with(|l| l.borrow().clone()).into_iter().map(|(t, _, _)| t).collect();
    assert!(texts.iter().any(|t| t.contains("time.example.org")), "the Source row shows the server: {texts:?}");
    click(&mut s, &Act::Hour24);
}

/// BL9907: with the zone automatic (the service installed), the Time zone rows are facts and the switch enables the unit.
#[test]
fn bl9907_the_time_zone_card_follows_the_service() {
    let f = Fixture::new();
    let mut s = open("Date & Time");
    // no unit here: the rows open the picker
    let n_open = acts().iter().filter(|a| **a == Act::TzSearch).count();
    assert_eq!(n_open, 3, "the search field and the Time zone / Time zone city rows open the picker: {n_open}");
    // the unit installed, and off
    f.systemctl(true);
    redraw(&s);
    assert!(click(&mut s, &Act::AutoTimezone));
    assert_eq!(f.log(), ["enable --now automatic-timezoned.service"]);
    redraw(&s);
    let a = acts();
    assert!(!a.contains(&Act::TzSearch), "with the zone automatic the picker is gone");
    // on: the unit is enabled
    assert!(click(&mut s, &Act::AutoTimezone), "the switch works once the unit exists");
    assert_eq!(f.log().pop().unwrap(), "disable --now automatic-timezoned.service");
    // the unit's state reads back
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_SYSTEMCTL");
    f.systemctl(true);
    std::fs::write(f.path().join("auto"), "enabled\n").unwrap();
    assert_eq!(crate::system_info::automatic_timezone(), crate::system_info::AutoTimezone::On);
    redraw(&s);
    assert!(!acts().contains(&Act::TzSearch), "on: the zone is the service's, not picked");
    let texts: Vec<String> = super::TEXT_LOG.with(|l| l.borrow().clone()).into_iter().map(|(t, _, _)| t).collect();
    assert!(texts.iter().any(|t| t == "London (Europe)"), "the zone in words, no abbreviation in its file: {texts:?}");
    assert!(texts.iter().any(|t| t == "London, Britain (UK)"), "the city and country: {texts:?}");
}

/// BL9907: with the zone not automatic the picker searches cities and countries and applies the best match.
#[test]
fn bl9907_the_picker_searches_and_applies() {
    let f = Fixture::new();
    let dir = f.path().to_path_buf();
    let mut s = open("Date & Time");
    assert!(click(&mut s, &Act::TzSearch));
    assert!(datetime_mac::search_open());
    // the picker is on screen with the zones around the current one
    let a = acts();
    assert!(a.contains(&Act::Timezone("Asia/Kolkata".into())), "the zones around the current one");
    // type a city
    for c in "Kolk".chars() {
        assert!(datetime_mac::typing(c));
    }
    let results: Vec<Act> = hits_of(&Act::Timezone("Asia/Kolkata".into())).iter().map(|_| Act::Timezone("Asia/Kolkata".into())).collect();
    assert!(!results.is_empty(), "the best match is listed");
    // Return applies the best match
    datetime_mac::key(28);
    assert_eq!(f.log(), ["set-timezone Asia/Kolkata"]);
    assert_eq!(crate::system_info::timezone(), "Asia/Kolkata");
    assert!(!datetime_mac::search_open(), "the picker closes once a zone is chosen");
    redraw(&s);
    // a country search from the row again
    assert!(click(&mut s, &Act::TzSearch));
    for c in "India".chars() {
        datetime_mac::typing(c);
    }
    assert!(click(&mut s, &Act::Timezone("Asia/Kolkata".into())));
    assert_eq!(f.log().pop().unwrap(), "set-timezone Asia/Kolkata");
    assert!(datetime_mac::note().is_some_and(|(m, ok)| ok && m.contains("Time zone set")));
    let _ = dir;
}

/// BL9907: the picker's pages turn with Earlier and Later.
#[test]
fn bl9907_the_picker_pages_turn() {
    let f = Fixture::new();
    let mut s = open("Date & Time");
    click(&mut s, &Act::TzSearch);
    datetime_mac::reset();
    assert_eq!(datetime_mac::tz_page(), 0);
    assert!(hits::perform(&Act::DateTimeTzPage(1)).is_ok());
    assert_eq!(datetime_mac::tz_page(), 1);
    assert!(hits::perform(&Act::DateTimeTzPage(-1)).is_ok());
    assert_eq!(datetime_mac::tz_page(), 0);
}

/// BL9907: the capture's own values — the date line in the 24-hour setting, the zone's abbreviation and city.
#[test]
fn bl9907_the_values_read_as_the_capture_writes_them() {
    let f = Fixture::new();
    let m = |h, mi, s| crate::pane_values::Moment { year: 2026, month: 12, day: 15, hour: h, minute: mi, second: s, weekday: 1, yday: 349, zone: "MST".into(), utc_offset_secs: -25200 };
    crate::system_info::set_use_24h(false).unwrap();
    assert_eq!(datetime_mac::date_and_time_line(&m(5, 51, 16)), "Dec 15, 2026 at 5:51:16 AM", "the capture's wording");
    assert_eq!(datetime_mac::date_and_time_line(&m(0, 5, 0)), "Dec 15, 2026 at 12:05:00 AM");
    assert_eq!(datetime_mac::date_and_time_line(&m(12, 0, 0)), "Dec 15, 2026 at 12:00:00 PM");
    crate::system_info::set_use_24h(true).unwrap();
    assert_eq!(datetime_mac::date_and_time_line(&m(17, 51, 16)), "Dec 15, 2026 at 17:51:16");
    // the abbreviation from a version 2 header; nothing invented for a v1 file
    assert_eq!(datetime_mac::tz_abbreviation("# Compiled by ... (LMT) -0:57:06 - LMT ... (MST) -7:00 - MST\n").as_deref(), Some("MST"));
    assert_eq!(datetime_mac::tz_abbreviation("TZif2\u{0}\u{0}\u{0}\u{0}"), None);
    assert_eq!(datetime_mac::zone_value("America/El_Paso"), "MST");
    assert_eq!(datetime_mac::zone_value("No/Such"), "Such (No)");
    assert_eq!(datetime_mac::zone_city("America/El_Paso"), "El Paso, United States");
    assert_eq!(datetime_mac::zone_city("Europe/London"), "London, Britain (UK)");
    // the Source value: the server, and when it last set the clock
    assert_eq!(datetime_mac::source_value(), "ntp.example.org, not yet");
}

/// BL9907: the pane's help button opens the page's help topic.
#[test]
fn bl9907_help_resolves_to_the_page_topic() {
    let (url, _) = crate::panels::settings_links::resolve_help_url("date-time", &[]);
    assert_eq!(url, "help://category/settings", "the Help app has no date-and-time topic yet: the page's category");
    let f = Fixture::new();
    let mut s = open("Date & Time");
    // the click goes to the real opener; here only that it is the page's action
    assert!(hits::all().iter().any(|h| h.act == Act::DateTimeHelp));
    let _ = s;
}
