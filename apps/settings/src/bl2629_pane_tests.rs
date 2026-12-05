//! BL2629 through the live pane: the four clock formats as radios, the custom strftime pattern with its live preview (300 ms after the
//! last key), the NTP server field (pool.ntp.org by default), and what each writes for the top bar to follow.
use crate::pane_clicks::{click, open, redraw};
use crate::pane_values::ClockFormat;
use crate::panels::datetime;
use crate::panels::hits::{self, Act};
use std::time::{Duration, Instant};

fn json() -> String {
    std::fs::read_to_string(crate::desktop_config::config_path()).unwrap_or_default()
}

fn log() -> Vec<String> {
    datetime::DT_LOG.with(|l| l.borrow().clone())
}

#[test]
fn bl2629_four_radios_choose_the_clock_format_and_write_what_the_bar_reads() {
    datetime::reset();
    let mut s = open("Date & Time");
    let picks: Vec<Act> = hits::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::ClockFormatPick(_))).collect();
    assert_eq!(picks, [Act::ClockFormatPick(0), Act::ClockFormatPick(1), Act::ClockFormatPick(2), Act::ClockFormatPick(3)], "System default, 24-hour, 12-hour AM/PM, Custom");
    assert_eq!(ClockFormat::ALL.map(|f| f.label()), ["System default", "24-hour", "12-hour AM/PM", "Custom"]);
    // 12-hour
    assert!(click(&mut s, &Act::ClockFormatPick(2)));
    assert!(json().contains("\"clock_format\": \"12h\"") && json().contains("\"clock_format_24h\": false"), "{}", json());
    assert_eq!(crate::system_info::clock_format(), ClockFormat::H12);
    redraw(&s);
    assert!(click(&mut s, &Act::ClockFormatPick(1)));
    assert!(json().contains("\"clock_format\": \"24h\"") && json().contains("\"clock_format_24h\": true"), "{}", json());
    // System default follows the locale: en_US is a 12 hour locale, de_DE is not
    for k in ["LANG", "LC_TIME", "LC_ALL"] { crate::tenv::set_var(k, "en_US.UTF-8"); }
    redraw(&s);
    assert!(click(&mut s, &Act::ClockFormatPick(0)));
    assert!(json().contains("\"clock_format\": \"system\"") && json().contains("\"clock_format_24h\": false"), "{}", json());
    for k in ["LANG", "LC_TIME", "LC_ALL"] { crate::tenv::set_var(k, "de_DE.UTF-8"); }
    redraw(&s);
    assert!(click(&mut s, &Act::ClockFormatPick(0)));
    assert!(json().contains("\"clock_format_24h\": true"), "{}", json());
    // the Region & Language hour switch and this pane agree: it makes the explicit 12 or 24 hour choice
    crate::system_info::set_use_24h(false).unwrap();
    assert_eq!(crate::system_info::clock_format(), ClockFormat::H12);
    for k in ["LANG", "LC_TIME", "LC_ALL"] { crate::tenv::remove_var(k); }
}

#[test]
fn bl2629_the_custom_pattern_previews_after_300_ms_and_is_kept_when_valid() {
    datetime::reset();
    let mut s = open("Date & Time");
    assert!(click(&mut s, &Act::ClockFormatPick(3)));
    redraw(&s);
    assert!(hits::all().iter().any(|h| h.act == Act::ClockCustomEdit), "the pattern field");
    assert!(log().iter().any(|l| l.starts_with("preview:")), "and a preview under it");
    // type the row's own example; nothing is recomputed before the 300 ms are up
    assert!(click(&mut s, &Act::ClockCustomEdit));
    for _ in 0..40 {
        datetime::key(14);
    }
    let first_before = datetime::preview_now();
    for c in "%Y-%m-%d %I:%M %p".chars() {
        assert!(datetime::typing(c));
    }
    assert_eq!(datetime::preview_now(), first_before, "the preview waits for the typing to stop");
    assert!(!datetime::tick(Instant::now()), "not yet");
    std::thread::sleep(Duration::from_millis(320));
    assert!(datetime::tick(Instant::now()), "300 ms after the last key it is due");
    let shown = datetime::preview_now().unwrap().expect("a valid pattern previews");
    let now = crate::pane_values::Moment::now();
    assert_eq!(shown.len(), 19, "2026-11-29 02:30 PM: {shown}");
    assert!(shown.starts_with(&format!("{:04}-{:02}-", now.year, now.month)) && (shown.ends_with("AM") || shown.ends_with("PM")), "{shown}");
    // kept for the bar: desktop.json has the pattern and the Custom choice
    assert!(json().contains("\"clock_custom\": \"%Y-%m-%d %I:%M %p\"") && json().contains("\"clock_format\": \"custom\""), "{}", json());
    redraw(&s);
    assert!(log().iter().any(|l| l == &format!("preview:{shown}")), "the pane shows it");
    // a pattern strftime cannot read shows the reason and is not kept
    assert!(click(&mut s, &Act::ClockCustomEdit));
    for _ in 0..40 {
        datetime::key(14);
    }
    for c in "%Q".chars() {
        datetime::typing(c);
    }
    std::thread::sleep(Duration::from_millis(320));
    assert!(datetime::tick(Instant::now()));
    let err = datetime::preview_now().unwrap().unwrap_err();
    assert!(err.contains("%Q"), "{err}");
    assert!(!json().contains("%Q"), "a bad pattern never reaches the bar");
    datetime::key(1);
    datetime::reset();
}

#[test]
fn bl2629_the_ntp_server_defaults_to_pool_ntp_org_and_a_valid_one_is_kept_and_written_for_timesyncd() {
    datetime::reset();
    assert_eq!(crate::system_info::ntp_server(), "pool.ntp.org");
    assert_eq!(crate::pane_values::DEFAULT_NTP_SERVER, "pool.ntp.org");
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("SANKASI_TEST_TIMESYNCD_DIR", dir.path());
    crate::system_info::set_ntp_server("time.example.org").unwrap();
    assert_eq!(crate::system_info::ntp_server(), "time.example.org");
    assert_eq!(std::fs::read_to_string(dir.path().join("10-sankasi.conf")).unwrap(), "[Time]\nNTP=time.example.org\n", "timesyncd's drop-in");
    assert!(json().contains("\"ntp_server\": \"time.example.org\""));
    // a bad name is refused and nothing changes
    let err = crate::system_info::set_ntp_server("not a server!").unwrap_err();
    assert!(err.contains("not a server name"), "{err}");
    assert_eq!(crate::system_info::ntp_server(), "time.example.org");
    // no rights to write the system file: the choice is kept and the refusal says what is needed
    crate::tenv::set_var("SANKASI_TEST_TIMESYNCD_DIR", "/proc/sankasi-no-such/dir");
    let err = crate::system_info::set_ntp_server("time2.example.org").unwrap_err();
    assert!(err.contains("kept"), "{err}");
    assert_eq!(crate::system_info::ntp_server(), "time2.example.org");
    crate::tenv::remove_var("SANKASI_TEST_TIMESYNCD_DIR");
}
