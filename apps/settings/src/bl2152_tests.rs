//! BL2152: what the Region & Language pane writes for the bar's clock and calendar, and for Files' modified column: the 12 or
//! 24 hour key in desktop.json and the first day of the week next to the locale file, each reverting to what it was. The bar
//! and Files read the same files (their own tests, bl2152, read them back).
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;
use crate::region::{self, Field};

#[test]
fn bl2152_hours_and_first_day_are_written_where_the_bar_and_files_read_them_and_revert() {
    let dir = std::env::temp_dir().join(format!("bl2152-set-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    let mut s = open("Region & Language");
    crate::system_info::set_use_24h(true).unwrap();
    redraw(&s);
    let json = || std::fs::read_to_string(dir.join("sankasi/desktop.json")).unwrap();
    assert!(json().contains("\"clock_format_24h\": true"));
    // 24 -> 12 hour
    assert!(click(&mut s, &Act::RegionCycle(Field::Hours)));
    assert!(json().contains("\"clock_format_24h\": false"), "{}", json());
    // first day: step until Saturday, read back from the file the bar reads
    let day = || std::fs::read_to_string(dir.join("first-day-of-week")).ok().map(|t| t.trim().to_string());
    let start = region::first_day();
    let mut seen = vec![start];
    for _ in 0..3 {
        redraw(&s);
        assert!(click(&mut s, &Act::RegionCycle(Field::FirstDay)));
        seen.push(region::first_day());
        assert_eq!(day(), Some(region::first_day().to_string()), "the file holds the choice");
    }
    assert_eq!(seen.last(), seen.first(), "three steps come back around: {seen:?}");
    assert!(seen.contains(&0) && seen.contains(&1) && seen.contains(&6), "Sunday, Monday and Saturday are the choices: {seen:?}");
    // revert the clock
    redraw(&s);
    assert!(click(&mut s, &Act::RegionCycle(Field::Hours)));
    assert!(json().contains("\"clock_format_24h\": true"), "{}", json());
    let _ = std::fs::remove_dir_all(&dir);
}
