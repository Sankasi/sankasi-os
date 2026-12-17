//! BL9904 (owner/settings-mac-general-storage): the Storage pane's top card — the macOS storage summary.
//!
//! Through the real `draw_storage`: the card is the first thing on the pane, with the volume's name at the left and the
//! used and total capacity at the right; while the filesystems are still being collected it shows the capture's initial
//! state (the grey dot, "Calculating…" and the unsegmented bar), and once the numbers are in the bar is used and free
//! and the line says how much is free. The card is solid (no vibrancy region). The pane's BL3338 breakdown, cleanup
//! and large files stay below it.

use crate::panels::hits::{self, Act};
use crate::panels::Panel;
use crate::panels::storage_summary::{self, Volume};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const X: i32 = 20;
const Y: i32 = 20;
const W: u32 = 700;

/// Draw the pane once (fresh hits and text log); returns the drawn texts, the actions and the vibrancy regions.
fn frame(calculating: bool) -> (Vec<String>, Vec<Act>, Vec<(i32, i32, u32, u32, u32)>) {
    if calculating {
        std::env::set_var("SANKASI_STORAGE_CALCULATING", "1");
    } else {
        std::env::remove_var("SANKASI_STORAGE_CALCULATING");
    }
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 6000);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    crate::panels::reset_content_bottom();
    crate::panels::draw_storage_for_test(&mut buf, &theme, &mut font, X, Y, W);
    let texts = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    let regions = crate::panels::drain_card_regions();
    std::env::remove_var("SANKASI_STORAGE_CALCULATING");
    (texts, acts, regions)
}

fn pixel(x: i32, y: i32, calculating: bool) -> [u8; 3] {
    if calculating {
        std::env::set_var("SANKASI_STORAGE_CALCULATING", "1");
    } else {
        std::env::remove_var("SANKASI_STORAGE_CALCULATING");
    }
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 6000);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::draw_storage_for_test(&mut buf, &theme, &mut font, X, Y, W);
    std::env::remove_var("SANKASI_STORAGE_CALCULATING");
    let p = buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().copied().zip(b).all(|(x, y)| (x as i32 - y as i32).abs() <= 12)
}

/// BL9904: the card is solid — the pane registers no vibrancy region for it (BL9956, the owner's no-glass rule).
#[test]
fn the_summary_card_is_solid_no_glass() {
    let (_, _, regions) = frame(false);
    assert!(regions.is_empty(), "the Storage pane registered {} vibrancy regions; its card is solid (BL9956)", regions.len());
}

/// BL9904: the pane's BL3338 breakdown, cleanup and large files stay below the summary card.
#[test]
fn the_legacy_breakdown_stays_below_the_card() {
    let (_, acts, _) = frame(true);
    for want in [Act::StorageCleanCache, Act::StorageDetail(0)] {
        let at = acts.iter().position(|a| std::mem::discriminant(a) == std::mem::discriminant(&want));
        assert!(at.is_some(), "the pane lost {want:?}");
        let card = acts.iter().position(|a| *a == Act::StorageSummary).expect("the summary card");
        assert!(card < at.unwrap(), "{want:?} is above the summary card");
    }
}

/// BL9904: the capacity is written as the capture writes it: two decimals in GB for a disk-sized volume.
#[test]
fn the_capacity_reads_as_the_capture_writes_it() {
    let gb = 1_000_000_000f64;
    assert_eq!(storage_summary::capacity((472.83 * gb) as u64), "472.83 GB");
    assert_eq!(storage_summary::capacity((494.38 * gb) as u64), "494.38 GB");
    let v = Volume { name: "Macintosh HD".into(), total: (494.38 * gb) as u64, used: (472.83 * gb) as u64 };
    assert_eq!(storage_summary::used_of_total(&v), "472.83 GB of 494.38 GB used");
    // a small volume keeps a GiB unit
    assert_eq!(storage_summary::capacity(512 * 1024 * 1024), "536.9 MB");
}

/// BL9904: a partition's path names its whole disk ("/dev/nvme0n1p2", "/dev/sda2", "/dev/mmcblk0p1").
#[test]
fn a_partition_names_its_whole_disk() {
    assert_eq!(storage_summary::whole_device("/dev/nvme0n1p2"), "/dev/nvme0n1");
    assert_eq!(storage_summary::whole_device("/dev/nvme0n1"), "/dev/nvme0n1");
    assert_eq!(storage_summary::whole_device("/dev/sda2"), "/dev/sda");
    assert_eq!(storage_summary::whole_device("/dev/sda"), "/dev/sda");
    assert_eq!(storage_summary::whole_device("/dev/mmcblk0p1"), "/dev/mmcblk0");
    assert_eq!(storage_summary::whole_device("/dev/mmcblk0"), "/dev/mmcblk0");
}

/// BL9904: the summary card's accessible name is the volume and what it holds.
#[test]
fn the_summary_card_is_named() {
    let v = storage_summary::volume();
    let (role, name) = crate::a11y_tree::describe(&Act::StorageSummary);
    assert!(matches!(role, sankasi_toolkit::focus::Role::Button), "{role:?}");
    if v.total > 0 {
        assert!(name.starts_with(&v.name) && name.contains(&storage_summary::capacity(v.total)), "{name}");
    }
}

