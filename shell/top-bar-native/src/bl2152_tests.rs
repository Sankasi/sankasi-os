//! BL2152: Settings > Region & Language reaches the bar: the 12 or 24 hour choice changes the clock text, and the first day of
//! the week reorders the calendar's headings and the grid.
use crate::bar::{clock_text, ClockFormat};
use crate::popover_data as pd;
use crate::state::{load_clock_format, load_first_day};
use chrono::TimeZone;

#[test]
fn bl2152_region_choices_change_the_clock_text_and_the_calendar_order_and_revert() {
    let dir = std::env::temp_dir().join(format!("bl2152-bar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sankasi")).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    let at = chrono::Local.with_ymd_and_hms(2026, 11, 26, 14, 30, 0).unwrap();
    // as Settings writes them for en_GB: 24 hour, Monday first
    std::fs::write(dir.join("sankasi/desktop.json"), "{\n  \"clock_format_24h\": true\n}").unwrap();
    std::fs::write(dir.join("locale.conf"), "LANG=en_GB.UTF-8\nLC_TIME=en_GB.UTF-8\n").unwrap();
    let apply = || {
        pd::set_first_day(load_first_day());
        (clock_text(&at, load_clock_format()), pd::weekday_labels(), pd::month_shape(2026, 11))
    };
    let (clock24, heads24, shape24) = apply();
    // BL4399/BL5144: clock format changed from 'Wed DD Mon' to 'Month DD'
    // BL5144: default clock mode is TimeOnly — time only, no date
 assert_eq!(clock24, "14:30");
    assert_eq!(heads24, ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"], "Monday first for en_GB");
    assert_eq!(shape24, (6, 30), "1 November 2026 is a Sunday: the last column of a Monday-first week");
    // switch the region to en_US: 12 hour, Sunday first
    std::fs::write(dir.join("sankasi/desktop.json"), "{\n  \"clock_format_24h\": false\n}").unwrap();
    std::fs::write(dir.join("locale.conf"), "LANG=en_US.UTF-8\nLC_TIME=en_US.UTF-8\n").unwrap();
    let (clock12, heads12, shape12) = apply();
    assert_eq!(load_clock_format(), ClockFormat::Twelve);
    // BL4399/BL5144: clock format changed from 'Wed DD Mon' to 'Month DD'
    // BL5144: default clock mode is TimeOnly — time only, no date
 assert_eq!(clock12, "2:30 PM");
    assert_eq!(heads12, ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]);
    assert_eq!(shape12, (0, 30));
    // the person's own first day wins over the region's
    std::fs::write(dir.join("first-day-of-week"), "6").unwrap();
    let (_, heads_sat, shape_sat) = apply();
    assert_eq!(heads_sat, ["Sa", "Su", "Mo", "Tu", "We", "Th", "Fr"]);
    assert_eq!(shape_sat, (1, 30));
    // revert restores the first state
    std::fs::remove_file(dir.join("first-day-of-week")).unwrap();
    std::fs::write(dir.join("sankasi/desktop.json"), "{\n  \"clock_format_24h\": true\n}").unwrap();
    std::fs::write(dir.join("locale.conf"), "LANG=en_GB.UTF-8\nLC_TIME=en_GB.UTF-8\n").unwrap();
    assert_eq!(apply(), (clock24, heads24, shape24));
    pd::set_first_day(0);
    std::env::remove_var("XDG_CONFIG_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}
