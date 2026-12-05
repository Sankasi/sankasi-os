//! BL1844: Region & Language: pick a language and a 24 hour clock through the live pane; the locale file, the previews, the
//! restart notice and the clock key the bar follows.
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;
use crate::region::{self, Field, Sample};

const SAT: Sample = Sample { year: 2026, month: 11, day: 28, weekday: 6, hour: 15, minute: 4 };

#[test]
fn bl1844_picking_en_gb_and_24_hour_writes_the_locale_file_previews_and_the_clock_key() {
    let dir = std::env::temp_dir().join(format!("bl1844-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    region::clear_notice();
    let mut s = open("Region & Language");

    // start: en_US, 12 hour (so choosing 24 hour is a real change)
    crate::system_info::set_use_24h(false).unwrap();
    redraw(&s);
    assert_eq!(region::load().language, "en_US");

    // Language: en_US -> en_GB (the formats move with a new language)
    assert!(click(&mut s, &Act::RegionCycle(Field::Language)));
    let file = std::fs::read_to_string(dir.join("locale.conf")).unwrap();
    assert_eq!(file, "LANG=en_GB.UTF-8\nLC_TIME=en_GB.UTF-8\nLC_NUMERIC=en_GB.UTF-8\nLC_MONETARY=en_GB.UTF-8\nLC_MEASUREMENT=en_GB.UTF-8\n");
    assert_eq!(crate::desktop_config::load().locale, "en_GB.UTF-8", "the session service still gets the language");
    assert!(region::restart_needed(), "a restart notice is shown for the language");

    // Time: 12 -> 24 hour, applied at once to desktop.json for the bar
    redraw(&s);
    assert!(click(&mut s, &Act::RegionCycle(Field::Hours)));
    assert!(crate::system_info::use_24h());
    let json = std::fs::read_to_string(dir.join("sankasi/desktop.json")).unwrap();
    assert!(json.contains("\"clock_format_24h\": true"), "{json}");

    // the previews are those of the choices
    let rows = region::rows(SAT);
    let by = |label: &str| rows.iter().find(|r| r.0 == label).unwrap_or_else(|| panic!("{label}")).clone();
    assert_eq!(by("Language").1, "English (United Kingdom)");
    assert_eq!(by("Date format").2, "28/11/2026  \u{b7}  Saturday 28 November 2026");
    assert_eq!((by("Time").1.as_str(), by("Time").2.as_str()), ("24 hour", "15:04"));
    assert_eq!(by("First day of the week").2, "Weeks start on Monday");
    assert_eq!(by("Numbers").2, "1,234,567.89");
    assert_eq!(by("Currency").2, "\u{a3}1,234.56");
    assert_eq!(by("Measurement").2, "21 \u{b0}C \u{b7} 5 km \u{b7} 70 kg");

    // a single format moves alone: the currency to the next region, the language and the other formats stay
    redraw(&s);
    assert!(click(&mut s, &Act::RegionCycle(Field::Currency)));
    let now = region::load();
    assert_eq!((now.language.as_str(), now.monetary.as_str(), now.numeric.as_str()), ("en_GB", "en_AU", "en_GB"));
    // the file is what the next session reads: LANG and each LC_* named
    let file = std::fs::read_to_string(dir.join("locale.conf")).unwrap();
    assert!(file.contains("LANG=en_GB.UTF-8") && file.contains("LC_MONETARY=en_AU.UTF-8") && file.contains("LC_NUMERIC=en_GB.UTF-8"), "{file}");
    let _ = std::fs::remove_dir_all(&dir);
    region::clear_notice();
}
