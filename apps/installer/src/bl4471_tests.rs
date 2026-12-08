//! BL4471 (design loop run of 5 Dec, installer set: Install alongside and Manual partitioning at 2/5; the design team's design,
//! /srv/sankasi/design-review/installer-partitions-20261205-1004/partition-spec.md): both screens are one 480 px column of boxes that never overlap, a
//! long name is cut inside its own box, the size field and the slider say the same, Format or Keep is an explicit choice, and what is missing is said in words.

use super::*;
use crate::interact::Hit;
use crate::partition_screens::*;
use crate::state::{DetectedOs, DiskInfo, ManualPartitionEntry, PartitionMode, Step};

fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 as i32 && b.0 < a.0 + a.2 as i32 && a.1 < b.1 + b.3 as i32 && b.1 < a.1 + a.3 as i32
}
fn inside(inner: Rect, outer: Rect) -> bool {
    inner.0 >= outer.0 && inner.1 >= outer.1 && inner.0 + inner.2 as i32 <= outer.0 + outer.2 as i32 && inner.1 + inner.3 as i32 <= outer.1 + outer.3 as i32
}

fn disk_with(oses: Vec<DetectedOs>) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo { device: "/dev/nvme0n1".into(), model: "Samsung SSD 980 PRO 1TB".into(), size_bytes: 1_000_000_000_000, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: oses }];
    s.selected_disk = Some(0);
    s
}

fn windows() -> DetectedOs {
    DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p3".into(), size_bytes: 600 * GIB }
}

fn part(device: &str, size: u64, fs: &str, mount: &str, format: bool) -> ManualPartitionEntry {
    ManualPartitionEntry { device: device.into(), size_bytes: size, filesystem: fs.into(), mount_point: mount.into(), format, label: String::new() }
}

fn frame(s: &InstallerState, w: u32, h: u32) -> (Renderer, serde_json::Value) {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), s);
    let json = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
    (buf, json)
}

#[test]
fn bl4471_the_alongside_boxes_are_in_the_column_and_never_overlap() {
    for systems in 1..=3 {
        let l = alongside_layout(720, 208, 480, systems);
        let mut all: Vec<(&str, Rect)> = l.pickers.iter().map(|r| ("picker", *r)).collect();
        all.extend([("label", l.label), ("field", l.field), ("error", l.error), ("slider", l.slider), ("now", l.now), ("proposed", l.proposed), ("bar", l.bar), ("legend0", l.legend[0]), ("legend1", l.legend[1]), ("limit0", l.limits[0]), ("limit1", l.limits[1])]);
        for (name, r) in &all {
            assert!(inside(*r, (720, 208, 480, 2000)), "{systems} systems: {name} {r:?} is inside the 480 px column at x 720");
        }
        for (i, (an, a)) in all.iter().enumerate() {
            for (bn, b) in &all[i + 1..] {
                assert!(!overlap(*a, *b), "{systems} systems: {an} {a:?} overlaps {bn} {b:?}");
            }
        }
        assert_eq!(l.field.2, FIELD_W);
        assert_eq!(l.field.3, 40);
    }
}

#[test]
fn bl4471_the_manual_cards_hold_their_text_in_separate_boxes_at_both_sizes() {
    for (avail, n) in [(560, 3usize), (560, 6), (420, 3), (420, 1), (760, 8)] {
        let l = manual_layout(720, 208, 480, avail, n, 0);
        assert!(!l.cards.is_empty());
        for c in &l.cards {
            let parts = [("swatch", c.swatch), ("device", c.device), ("size", c.size), ("fs label", c.fs_label), ("mount label", c.mount_label), ("fs", c.fs), ("mount", c.mount), ("data", c.data_label), ("format", c.format), ("keep", c.keep)];
            for (name, r) in &parts {
                assert!(inside(*r, c.card), "avail {avail}, {n} partitions: {name} {r:?} is inside its card {:?}", c.card);
                assert!(inside(*r, (720, 208, 480, 4000)), "{name} is inside the column");
            }
            for (i, (an, a)) in parts.iter().enumerate() {
                for (bn, b) in &parts[i + 1..] {
                    assert!(!overlap(*a, *b), "avail {avail}: {an} {a:?} overlaps {bn} {b:?}");
                }
            }
            assert!(inside(c.card, l.viewport), "a card shown is whole inside the viewport");
        }
        for w in l.cards.windows(2) {
            assert!(!overlap(w[0].card, w[1].card));
        }
        assert!(!overlap(l.validation[0], l.viewport) && !overlap(l.validation[1], l.viewport) && !overlap(l.validation[0], l.validation[1]));
        assert!(!overlap(l.map, l.viewport));
    }
}

#[test]
fn bl4471_a_long_name_is_cut_inside_its_box_and_a_device_keeps_both_ends() {
    let mut font = FontCache::new(16.0);
    let long = "/dev/mapper/vg0-very-long-logical-volume-name-for-the-home-partition";
    let cut = fit(&mut font, long, 200.0, true);
    assert!(font.measure(&cut) <= 200.0 && cut.contains('\u{2026}'), "{cut}");
    assert!(cut.starts_with("/dev") && cut.ends_with("partition"), "a device path is cut in the middle: {cut}");
    assert_eq!(fit(&mut font, "/dev/nvme0n1p3", 200.0, true), "/dev/nvme0n1p3");
    assert!(fit(&mut font, "Windows 11 Pro for Workstations Insider Preview", 120.0, false).ends_with('\u{2026}'));
}

#[test]
fn bl4471_the_alongside_size_field_and_the_slider_say_the_same() {
    let mut s = disk_with(vec![windows()]);
    s.step = Step::InstallAlongside;
    s.partition_mode = PartitionMode::Alongside;
    s.select_os(0);
    assert_eq!(s.alongside_size_text, "300.0", "half to start with: the field shows what Sankasi OS gets");
    // typing a valid size sets the allocation to the 0.1 GiB
    s.alongside_size_text.clear();
    s.focus = 0;
    s.type_text("250.5");
    assert_eq!(s.alongside_size_error, None);
    assert_eq!(s.alongside_resize_bytes, 600 * GIB - 256_512 * (1 << 20));
    // the slider moves it and the field follows
    let (left, width) = (720, 480u32);
    s.apply_hit(Hit::Resize { left, width });
    s.sync_alongside_size_text();
    assert!(s.alongside_size_text.parse::<f64>().is_ok());
    // below the minimum and above the maximum are refused, kept as typed, and Next stays off
    for (typed, what) in [("2", "at least"), ("599", "or less")] {
        s.alongside_size_text.clear();
        s.type_text(typed);
        let e = s.alongside_size_error.clone().expect("refused");
        assert!(e.contains(what), "{typed}: {e}");
        assert_eq!(s.alongside_size_text, typed, "not clamped");
        assert!(!s.advance(), "Next is off while the size is refused");
    }
    // a good size lets it on
    s.alongside_size_text.clear();
    s.type_text("100");
    assert_eq!(s.alongside_size_error, None);
}

#[test]
fn bl4471_format_and_keep_are_one_explicit_radio_group_per_partition() {
    let mut s = disk_with(vec![]);
    s.step = Step::ManualPartition;
    s.partition_mode = PartitionMode::Manual;
    s.manual_partitions = vec![part("/dev/nvme0n1p1", 512 << 20, "vfat", "/boot/efi", true), part("/dev/nvme0n1p2", 500 * GIB, "ext4", "/", false)];
    let (_, json) = frame(&s, 1920, 1080);
    let hits = json["hits"].as_array().unwrap();
    for i in 0..2 {
        for set in [true, false] {
            let name = format!("PartFormatSet({i}, {set})");
            assert!(hits.iter().any(|h| h["hit"] == name), "{name} is a control");
        }
    }
    s.apply_hit(Hit::PartFormatSet(1, true));
    assert!(s.manual_partitions[1].format);
    s.apply_hit(Hit::PartFormatSet(1, true));
    assert!(s.manual_partitions[1].format, "choosing Format twice stays Format (a radio, not a toggle)");
    s.apply_hit(Hit::PartFormatSet(1, false));
    assert!(!s.manual_partitions[1].format);
}

#[test]
fn bl4471_what_is_missing_is_said_in_words_and_the_whole_screen_fits_at_both_sizes() {
    let mut s = disk_with(vec![]);
    s.step = Step::ManualPartition;
    s.partition_mode = PartitionMode::Manual;
    for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
        s.manual_partitions = vec![part("/dev/nvme0n1p1", 512 << 20, "vfat", "", true), part("/dev/nvme0n1p2", 500 * GIB, "ext4", "", false)];
        let (_, json) = frame(&s, w, h);
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        assert!(labels.contains(&"Assign / to a partition.".to_string()), "{w}x{h}: {labels:?}");
        assert!(labels.contains(&"Assign /boot/efi to a vfat EFI partition.".to_string()), "{w}x{h}");
        s.manual_partitions[0].mount_point = "/boot/efi".into();
        let (_, json) = frame(&s, w, h);
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        assert!(labels.contains(&"Assign / to a partition.".to_string()) && !labels.contains(&"Assign /boot/efi to a vfat EFI partition.".to_string()), "{w}x{h}: only root is missing");
        s.manual_partitions[1].mount_point = "/".into();
        let (_, json) = frame(&s, w, h);
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        assert!(labels.contains(&"Root and EFI partitions are assigned.".to_string()), "{w}x{h}: {labels:?}");
        assert!(s.validate_manual_partitions().is_ok());
        // every hit rectangle of the frame is inside the window
        for hit in json["hits"].as_array().unwrap() {
            let (x, y, hw, hh) = (hit["x"].as_i64().unwrap(), hit["y"].as_i64().unwrap(), hit["w"].as_i64().unwrap(), hit["h"].as_i64().unwrap());
            assert!(x >= 0 && y >= 0 && x + hw <= w as i64 && y + hh <= h as i64, "{w}x{h}: {hit} leaves the window");
        }
    }
    // no partitions: said so
    s.manual_partitions.clear();
    let (_, json) = frame(&s, 1920, 1080);
    let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(labels.contains(&"No partitions found on this disk.".to_string()), "{labels:?}");
}

#[test]
fn bl4471_no_other_system_says_so_and_a_long_system_name_is_cut_in_its_row() {
    let mut s = disk_with(vec![]);
    s.step = Step::InstallAlongside;
    let (_, json) = frame(&s, 1920, 1080);
    let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(labels.contains(&"No other system found.".to_string()), "{labels:?}");
    s.disks[0].detected_oses = vec![DetectedOs { name: "Some Extremely Long Operating System Name With A Version And An Edition Suffix Insider Preview Build".into(), partition: "/dev/mapper/vg0-root-partition-with-a-very-long-name".into(), size_bytes: 600 * GIB }];
    s.select_os(0);
    let (_, json) = frame(&s, 1920, 1080);
    let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(labels.iter().any(|l| l.ends_with('\u{2026}')), "a long name is cut with an ellipsis: {labels:?}");
}
