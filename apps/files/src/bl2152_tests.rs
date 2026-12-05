//! BL2152: the Files modified column follows the clock format chosen in Region & Language (desktop.json `clock_format_24h`).
use crate::view::{clock_24h, format_modified};

#[test]
fn bl2152_the_modified_column_follows_the_twelve_or_twentyfour_hour_choice() {
    let dir = std::env::temp_dir().join(format!("bl2152-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sankasi")).unwrap();
    let write = |on: bool| std::fs::write(dir.join("sankasi/desktop.json"), format!("{{\n  \"clock_format_24h\": {on}\n}}")).unwrap();
    crate::view::CONFIG_DIR.with(|d| *d.borrow_mut() = Some(dir.clone()));
    // a file modified a minute ago is "today" unless the test runs in the first minute after midnight
    let now = std::time::SystemTime::now();
    write(true);
    let day24 = format_modified(now);
    assert!(clock_24h());
    std::thread::sleep(std::time::Duration::from_millis(1100)); // the choice is re-read each second
    write(false);
    let day12 = format_modified(now);
    assert!(!clock_24h());
    if day24.starts_with("Today, ") {
        assert!(day24.len() == "Today, 00:00".len() && !day24.contains('M'), "24 hour: {day24}");
        assert!(day12.ends_with(" AM") || day12.ends_with(" PM"), "12 hour: {day12}");
        assert_ne!(day24, day12, "the column changed with the choice");
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write(true);
    assert_eq!(format_modified(now), day24, "reverting restores the 24 hour text");
    crate::view::CONFIG_DIR.with(|d| *d.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}
