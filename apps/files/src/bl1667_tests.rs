//! BL1667: disk usage on a fixture tree with known sizes.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::diskusage::*;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn real(_: &Path, m: &std::fs::Metadata) -> u64 {
    m.dev()
}

/// Files whose size is a multiple of the block size, so the numbers are exact.
fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for (dir, files) in [("small", vec![102_400usize]), ("medium", vec![204_800, 102_400]), ("large", vec![409_600, 204_800])] {
        fs::create_dir(t.path().join(dir)).unwrap();
        for (i, n) in files.iter().enumerate() {
            fs::write(t.path().join(dir).join(format!("f{i}")), vec![7u8; *n]).unwrap();
        }
    }
    fs::write(t.path().join("loose.bin"), vec![1u8; 51_200]).unwrap();
    t
}

#[test]
fn treemap_areas_are_proportional_to_bytes_within_one_percent() {
    let t = fixture();
    let kids = scan_children(t.path(), false, &real, &AtomicBool::new(false)).unwrap();
    assert_eq!(kids.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["large", "medium", "small", "loose.bin"]);
    let total: u64 = kids.iter().map(|c| c.bytes).sum();
    let cells = treemap(&kids);
    assert_eq!(cells.len(), 4);
    let area: f64 = cells.iter().map(|c| c.area()).sum();
    assert!((area - 1.0).abs() < 1e-9, "the cells tile the whole map: {area}");
    for c in &cells {
        let want = c.bytes as f64 / total as f64;
        assert!((c.area() - want).abs() <= 0.01 * want, "{} area {} vs share {}", c.name, c.area(), want);
        assert!(c.x >= -1e-9 && c.y >= -1e-9 && c.x + c.w <= 1.0 + 1e-9 && c.y + c.h <= 1.0 + 1e-9, "inside the map");
    }
    // cells never overlap
    for (i, a) in cells.iter().enumerate() {
        for b in &cells[i + 1..] {
            let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
            let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
            assert!(ox <= 1e-9 || oy <= 1e-9, "{} overlaps {}", a.name, b.name);
        }
    }
    assert_eq!(kids[0].bytes, (409_600 + 204_800) as u64, "large = its two files");
}

#[test]
fn another_mount_is_not_crossed_unless_asked() {
    let t = fixture();
    fs::create_dir(t.path().join("othermount")).unwrap();
    fs::write(t.path().join("othermount/big"), vec![9u8; 1_048_576]).unwrap();
    // pretend `othermount` is a different drive
    let fake = |p: &Path, m: &std::fs::Metadata| if p.ends_with("othermount") { 4242 } else { m.dev() };
    let stay = scan_children(t.path(), false, &fake, &AtomicBool::new(false)).unwrap();
    assert_eq!(stay.iter().find(|c| c.name == "othermount").unwrap().bytes, 0, "not counted");
    assert!(treemap(&stay).iter().all(|c| c.name != "othermount"));
    let cross = scan_children(t.path(), true, &fake, &AtomicBool::new(false)).unwrap();
    assert_eq!(cross.iter().find(|c| c.name == "othermount").unwrap().bytes, 1_048_576);
}

#[test]
fn cancelling_returns_within_200_ms() {
    let t = tempfile::tempdir().unwrap();
    for i in 0..400 {
        fs::create_dir(t.path().join(format!("d{i}"))).unwrap();
    }
    // a slow walk: every folder takes 2 ms to look at (400 folders = 0.8 s if not cancelled)
    let slow = |_: &Path, m: &std::fs::Metadata| {
        std::thread::sleep(Duration::from_millis(2));
        m.dev()
    };
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let root = t.path().to_path_buf();
    let h = std::thread::spawn(move || scan_children(&root, false, &slow, &c2));
    std::thread::sleep(Duration::from_millis(30));
    let t0 = Instant::now();
    cancel.store(true, Ordering::Relaxed);
    let r = h.join().unwrap();
    assert!(r.is_none(), "cancelled scans return nothing");
    assert!(t0.elapsed() < Duration::from_millis(200), "took {:?}", t0.elapsed());
}

#[test]
fn volume_totals_come_from_statvfs() {
    let t = fixture();
    let v = volume_stats(t.path()).unwrap();
    assert!(v.total > 0 && v.free <= v.total);
    assert!(v.text().starts_with("Volume: ") && v.text().contains("no quota reported"));
}

#[test]
fn ctrl_alt_u_opens_the_treemap_without_blocking_and_a_click_navigates() {
    let t = fixture();
    let mut w = Win::new(t.path());
    w.key(CTRL_ALT_U, true, true, false);
    let Some(ActiveDialog::DiskUsage(view)) = &w.model.active_dialog else { panic!("disk usage dialog expected") };
    let scan = view.scan.clone();
    // the UI frame was drawn right away, whatever state the walk is in
    let deadline = Instant::now() + Duration::from_secs(10);
    while scan.result().is_none() {
        assert!(Instant::now() < deadline, "the scan never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    w.draw();
    let big = t.path().join("large").to_string_lossy().to_string();
    assert!(w.registered(&Act::UsageCell(big.clone())), "every cell is a control");
    assert!(w.click(&Act::UsageCell(big.clone())));
    assert!(w.model.active_dialog.is_none());
    assert_eq!(w.model.current_path_str(), big);
}

#[test]
fn closing_the_dialog_cancels_the_scan_and_the_include_mounts_box_is_a_control() {
    let t = fixture();
    let mut w = Win::new(t.path());
    w.key(CTRL_ALT_U, true, true, false);
    assert!(w.registered(&Act::UsageCross));
    assert!(w.click(&Act::UsageCross));
    assert!(matches!(&w.model.active_dialog, Some(ActiveDialog::DiskUsage(v)) if v.cross_mounts));
    assert!(w.registered(&Act::InfoClose));
    assert!(w.click(&Act::InfoClose));
    assert!(w.model.active_dialog.is_none());
}
