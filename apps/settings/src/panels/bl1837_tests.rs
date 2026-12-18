//! BL1837 (kept by BL9907): the Date & Time pane's system side against a fake timedated (a `timedatectl` that keeps its
//! state in a directory and logs each call). BL9907 drew the pane in macOS's cards (panels/datetime_mac.rs); the actions
//! behind the capture's controls are the same ones tested here.
use super::*;
use crate::pane_clicks::{click, open, redraw};
use std::os::unix::fs::PermissionsExt;

fn script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// A fake timedatectl and zone tables in `dir`; `ntp` is the starting NTP state.
fn fixture(dir: &std::path::Path, ntp: &str) {
    let d = dir.display();
    std::fs::write(dir.join("tz"), "Europe/London\n").unwrap();
    std::fs::write(dir.join("ntp"), format!("{ntp}\n")).unwrap();
    std::fs::write(dir.join("zones"), "America/New_York\nAsia/Kolkata\nAsia/Kolkata_Test\nEurope/London\nUTC\n").unwrap();
    std::fs::write(dir.join("log"), "").unwrap();
    let td = script(
        dir,
        "timedatectl",
        &format!(
            r#"#!/bin/sh
D={d}
case "$1" in
  show) case "$2" in
          --property=Timezone) cat $D/tz;;
          --property=NTP|--property=NTPSynchronized) cat $D/ntp;;
        esac;;
  show-timesync) echo ntp.example.org;;
  set-ntp) if [ "$2" = true ]; then echo yes > $D/ntp; else echo no > $D/ntp; fi; echo "set-ntp $2" >> $D/log;;
  set-timezone) echo "$2" > $D/tz; echo "set-timezone $2" >> $D/log;;
  set-time) echo "set-time $2" >> $D/log;;
  list-timezones) cat $D/zones;;
esac
"#
        ),
    );
    crate::tenv::set_var("SANKASI_TEST_SERVICE_TIMEDATECTL", td.to_str().unwrap());
    // zone tables for the country names
    let zi = dir.join("zoneinfo");
    std::fs::create_dir_all(&zi).unwrap();
    std::fs::write(zi.join("iso3166.tab"), "IN\tIndia\nUS\tUnited States\nGB\tBritain (UK)\n").unwrap();
    std::fs::write(zi.join("zone.tab"), "IN\t+2232+08822\tAsia/Kolkata\nUS\t+404251-0740023\tAmerica/New_York\nGB\t+513030-0000731\tEurope/London\n").unwrap();
    crate::tenv::set_var("SANKASI_TEST_ZONEINFO_DIR", zi.to_str().unwrap());
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_SYSTEMCTL");
    datetime::reset();
    datetime_mac::reset();
}

fn log(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("log")).unwrap().lines().map(String::from).collect()
}

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

#[test]
fn bl1837_the_search_finds_cities_then_countries() {
    let zones: Vec<String> = ["America/New_York", "Asia/Kolkata", "Europe/London", "Europe/Belfast", "UTC"].map(String::from).to_vec();
    let mut countries = std::collections::HashMap::new();
    countries.insert("Asia/Kolkata".to_string(), vec!["India".to_string()]);
    countries.insert("Europe/London".to_string(), vec!["Britain (UK)".to_string()]);
    countries.insert("Europe/Belfast".to_string(), vec!["Britain (UK)".to_string()]);
    let search = |q: &str| crate::system_info::search_timezones_in(q, &zones, &countries);
    assert_eq!(search("Kolk"), ["Asia/Kolkata"], "a city prefix");
    assert_eq!(search("kolkata"), ["Asia/Kolkata"], "case does not matter");
    assert_eq!(search("new york"), ["America/New_York"], "a space finds the underscore");
    assert_eq!(search("India"), ["Asia/Kolkata"], "a country name finds its zone");
    assert_eq!(search("brit"), ["Europe/London", "Europe/Belfast"], "a country with several zones keeps list order");
    assert_eq!(search("lon"), ["Europe/London"]);
    assert!(search("").is_empty() && search("   ").is_empty(), "an empty query matches nothing");
    assert!(search("zzzz").is_empty());
    // a city match comes before a country match
    countries.insert("America/New_York".to_string(), vec!["Londonland".to_string()]);
    assert_eq!(crate::system_info::search_timezones_in("lon", &zones, &countries)[0], "Europe/London");
}

#[test]
fn bl1837_typing_kolk_picks_asia_kolkata_toggles_ntp_and_the_manual_fields_follow() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "yes");
    let mut s = open("Date & Time");
    // NTP is on: the manual date and time are not controls (the capture types them through the Date and time row)
    assert!(!acts().iter().any(|a| matches!(a, Act::DateEdit | Act::TimeEdit)), "no manual fields while NTP is on");
    // the Source row's value shows the server in use (the pane's own value, not a layout log)
    assert!(datetime_mac::source_value().contains("ntp.example.org"), "the server is shown");

    // type-ahead: focus the field, type "Kolk"
    assert!(click(&mut s, &Act::TzSearch));
    s.input_text("Kolk");
    redraw(&s);
    let best = hits::all().into_iter().find_map(|h| if let Act::Timezone(z) = h.act { Some(z) } else { None }).expect("the picker lists matches");
    assert_eq!(best, "Asia/Kolkata", "the best match is listed first: {best}");

    // pick it: timedated is asked to SetTimezone
    assert!(click(&mut s, &Act::Timezone("Asia/Kolkata".into())));
    assert_eq!(log(dir.path()), ["set-timezone Asia/Kolkata"]);
    assert_eq!(crate::system_info::timezone(), "Asia/Kolkata", "the zone now reads back from timedated");
    redraw(&s);

    // NTP off: SetNTP(false), then the manual fields are controls (BL1837's Date and Time rows)
    assert!(click(&mut s, &Act::Ntp));
    assert_eq!(log(dir.path()), ["set-timezone Asia/Kolkata", "set-ntp false"]);
    redraw(&s);
    assert!(hits::perform(&Act::DateEdit).is_ok(), "the manual fields are reachable");
    assert_eq!(datetime_mac::edit(), Some(datetime_mac::Edit::Date), "the Date row's edit opens");
    datetime_mac::key(1);
    assert!(hits::perform(&Act::TimeEdit).is_ok());
    assert_eq!(datetime_mac::edit(), Some(datetime_mac::Edit::Time));

    // edit the time: only a valid one reaches timedated
    datetime_mac::begin(datetime_mac::Edit::Time);
    for c in "25:99".chars() {
        datetime_mac::typing(c);
    }
    datetime_mac::key(28);
    assert_eq!(log(dir.path()).len(), 2, "an impossible time is refused before timedated is asked");
    assert!(datetime_mac::note().is_some_and(|(m, ok)| !ok && m.contains("time")));
    // clear the whole field — it opens on the clock's own time, so a fixed count would leave
    // digits of today's hour in the typed text and the test would pass only near midnight
    for _ in 0..32 {
        datetime_mac::key(14);
    }
    for c in "07:45".chars() {
        datetime_mac::typing(c);
    }
    datetime_mac::key(28);
    let last = log(dir.path()).pop().unwrap();
    assert!(last.starts_with("set-time ") && last.ends_with(" 07:45:00"), "{last}");

    // NTP back on: the fields are not controls again
    redraw(&s);
    assert!(click(&mut s, &Act::Ntp));
    assert_eq!(log(dir.path()).pop().unwrap(), "set-ntp true");
    redraw(&s);
    assert!(!acts().iter().any(|a| matches!(a, Act::DateEdit | Act::TimeEdit)));
}

#[test]
fn bl1837_the_automatic_time_zone_switch_drives_the_geoclue_service_and_hides_the_list() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "yes");
    // no service on this system: the switch is not a control
    let mut s = open("Date & Time");
    assert!(acts().contains(&Act::TzSearch), "without the service the zone is set by hand: the picker stays");
    // a systemctl that has the unit
    let sc = script(
        dir.path(),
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
            dir.path().display()
        ),
    );
    crate::tenv::set_var("SANKASI_TEST_SERVICE_SYSTEMCTL", sc.to_str().unwrap());
    redraw(&s);
    assert!(click(&mut s, &Act::AutoTimezone));
    assert_eq!(log(dir.path()), ["enable --now automatic-timezoned.service"]);
    redraw(&s);
    assert!(!acts().iter().any(|a| matches!(a, Act::TzSearch | Act::Timezone(_))), "with the zone automatic the search and list are gone");
    assert!(click(&mut s, &Act::AutoTimezone));
    assert_eq!(log(dir.path()).pop().unwrap(), "disable --now automatic-timezoned.service");
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_SYSTEMCTL");
}

#[test]
fn bl1837_a_refused_change_says_it_needs_administrator_approval() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "yes");
    // timedatectl that refuses
    let td = script(dir.path(), "timedatectl-refuse", "#!/bin/sh\ncase \"$1\" in show) echo yes;; list-timezones) echo UTC;; *) echo 'Interactive authentication required.' >&2; exit 1;; esac\n");
    crate::tenv::set_var("SANKASI_TEST_SERVICE_TIMEDATECTL", td.to_str().unwrap());
    let mut s = open("Date & Time");
    assert!(click(&mut s, &Act::Ntp));
    let (msg, ok) = datetime_mac::note().expect("a note");
    assert!(!ok && msg.contains("administrator approval"), "{msg}");
}

/// BL4407 (the test laptop: "NTP not supported", the time service was not installed): with timedated reporting CanNTP=no the Automatic date & time switch
/// says what it needs and takes no click; a failed set-ntp is explained in words; with CanNTP=yes (or unreadable) it works as before.
#[test]
fn bl4407_automatic_date_and_time_says_when_the_time_service_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "no");
    // a fake that answers CanNTP from a file
    let d = dir.path().display();
    let td = script(dir.path(), "timedatectl", &format!(r#"#!/bin/sh
D={d}
case "$1" in
  show) case "$2" in
          --property=Timezone) cat $D/tz;;
          --property=NTP|--property=NTPSynchronized) cat $D/ntp;;
          --property=CanNTP) cat $D/canntp;;
        esac;;
  show-timesync) echo ntp.example.org;;
  set-ntp) echo "Failed to set ntp: NTP not supported" >&2; exit 1;;
  list-timezones) cat $D/zones;;
esac
"#));
    crate::tenv::set_var("SANKASI_TEST_SERVICE_TIMEDATECTL", td.to_str().unwrap());
    std::fs::write(dir.path().join("canntp"), "no\n").unwrap();
    assert!(!crate::system_info::can_ntp());
    let s = open("Date & Time");
    assert!(!acts().contains(&Act::Ntp), "no click target for a switch that cannot work");
    assert!(datetime_mac::explain("Failed to set ntp: NTP not supported").contains("systemd-timesyncd"), "timedatectl's words become a sentence about what is missing");
    // the time service is there: the switch is a control again
    std::fs::write(dir.path().join("canntp"), "yes\n").unwrap();
    assert!(crate::system_info::can_ntp());
    redraw(&s);
    assert!(acts().contains(&Act::Ntp));
    // unreadable answer: not taken to mean "cannot"
    std::fs::remove_file(dir.path().join("canntp")).unwrap();
    assert!(crate::system_info::can_ntp());
}
