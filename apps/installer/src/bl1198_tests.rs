use super::*;
use crate::interact::{Hit, Outcome, PointerInput};
const GIB: u64 = 1 << 30;

fn wizard() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![state::DiskInfo {
        device: "/dev/vda".into(),
        model: "Headless dual-boot fixture".into(),
        size_bytes: 80 * GIB,
        is_removable: false,
        is_live_system: false,
        partitions: vec!["/dev/vda1".into()],
        detected_oses: vec![state::DetectedOs {
            name: "Debian".into(),
            partition: "/dev/vda1".into(),
            size_bytes: 64 * GIB,
        }],
    }];
    s.selected_disk = Some(0);
    s.erase_acknowledged = true; // BL3265: a disk with a system needs the I-understand box before Next
    s.step = Step::DiskSelect;
    assert!(s.advance());
    // BL4328: the disk step goes straight to the erase confirmation; Other options leads to the installation type, where a disk with a system defaults to alongside
    s.apply_hit(Hit::GoTo(Step::PartitionMode));
    s.partition_mode = PartitionMode::Alongside;
    s
}

fn paint(s: &InstallerState, scale: f32, dark: bool) -> (Renderer, serde_json::Value) {
    let mut frame = Renderer::new_scaled_f(900, 640, scale);
    draw_frame(
        &mut frame,
        &if dark { Theme::dark() } else { Theme::light() },
        &mut FontCache::new(16.0),
        s,
    );
    let report =
        serde_json::from_str(&interact::dump_json(&format!("{:?}", s.step), (0., 0.))).unwrap();
    (frame, report)
}
fn hit(report: &serde_json::Value, name: &str) -> (i32, i32, u32, u32) {
    let h = report["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["hit"].as_str().unwrap().starts_with(name))
        .unwrap_or_else(|| panic!("missing {name}: {report}"));
    (
        h["x"].as_i64().unwrap() as i32,
        h["y"].as_i64().unwrap() as i32,
        h["w"].as_u64().unwrap() as u32,
        h["h"].as_u64().unwrap() as u32,
    )
}

#[test]
fn bl1198_headless_alongside_option_slider_and_engine_allocation() {
    for scale in [1., 1.25, 2.] {
        for dark in [true, false] {
            let mut s = wizard();
            let (_, report) = paint(&s, scale, dark);
            assert!(report["labels"]
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l == "Install alongside the existing OS"));
            let (x, y, w, h) = hit(&report, "Mode(2)");
            assert!(y + h as i32 <= 568, "alongside option stays above footer");
            let mut pointer = PointerInput::default();
            assert_eq!(
                pointer.button(&mut s, x + w as i32 / 2, y + h as i32 / 2, true),
                Outcome::Changed
            );
            assert_eq!(s.partition_mode, PartitionMode::Alongside);
            assert_eq!(s.apply_hit(Hit::Next), Outcome::Moved);
            assert_eq!(s.step, Step::InstallAlongside);
            let (_, report) = paint(&s, scale, dark);
            let (x, y, _, _) = hit(&report, "Os(0)");
            pointer.button(&mut s, x + 10, y + 10, true);
            let (before, report) = paint(&s, scale, dark);
            let (x, y, w, h) = hit(&report, "Resize {");
            assert!(
                y + h as i32 + 180 < 568,
                "slider and before/after preview fit above footer"
            );
            // BL4364: one allocation summary — the before/after bars carry the numbers,
            // Debian first, then Sankasi OS, all in GiB from the same byte values.
            let labels: Vec<&str> = report["labels"].as_array().unwrap().iter().filter_map(|l| l.as_str()).collect();
            // BL4471: the legend under the one bar: "After · Debian" 32.0 GiB, "Sankasi OS" 32.0 GiB, the numbers right-aligned in their own boxes
            let pos = |t: &str| labels.iter().position(|l| *l == t);
            assert!(pos("Sankasi OS").is_some() && labels.iter().filter(|l| **l == "32.0 GiB").count() >= 2, "the after legend sums the allocation: {labels:?}");
            assert!(labels.iter().any(|l| l.contains("Debian") && l.contains("GiB")), "the other system's number in GiB: {labels:?}");
            assert!(!labels.iter().any(|l| l.contains(" GB")), "no GB values beside GiB ones on the alongside screen: {labels:?}");
            let (d, k) = (pos("After \u{b7} Debian").unwrap(), pos("Sankasi OS").unwrap());
            assert!(d < k, "Debian before Sankasi in the legend: {labels:?}");
            let thumb_x = x + ((w - 20) as f32 * 0.5).round() as i32 + 10;
            let sample = before.pixels()[(before.px(y + 10) as u32 * before.size_px().0
                + before.px(thumb_x) as u32) as usize];
            assert_eq!(
                sample,
                sankasi_toolkit::render::rgb_to_u32([255, 255, 255]),
                "live slider paints the thumb at the selected allocation"
            );
            pointer.button(&mut s, x + w as i32 / 2, y + 10, true);
            assert_eq!(
                pointer.motion(&mut s, x + (w - 20) as i32 * 3 / 4 + 10),
                Outcome::Changed
            );
            let kept = s.alongside_resize_bytes;
            assert!(
                (15 * GIB..=17 * GIB).contains(&kept),
                "three quarters allocated to Sankasi"
            );
            let (after, _) = paint(&s, scale, dark);
            assert_ne!(
                before.pixels(),
                after.pixels(),
                "drag updates rendered allocation and preview"
            );
            pointer.button(&mut s, x, y, false);
            pointer.motion(&mut s, x);
            assert_eq!(s.alongside_resize_bytes, kept, "release ends the drag");
            assert_eq!(s.apply_hit(Hit::Next), Outcome::Moved);
            assert_eq!(s.step, Step::ConfirmErase);
            let cfg = s.to_install_config().unwrap();
            assert_eq!(
                cfg.mode,
                layout::DiskMode::Alongside {
                    part: "/dev/vda1".into(),
                    take_mib: (64 * GIB - kept) >> 20
                }
            );
            // The configuration emitted by the real UI must use the existing preserving engine.
            let mut runner = install::Runner::new(true);
            layout::partition(&mut runner, &cfg).unwrap();
            let log = runner.log();
            let fs = log
                .iter()
                .position(|s| s.contains("resize2fs /dev/vda1"))
                .unwrap();
            let table = log.iter().position(|s| s.contains("sgdisk -d 1")).unwrap();
            assert!(fs < table, "shrink filesystem before partition table");
            assert!(
                !log.iter().any(|s| s.contains("--zap-all")),
                "alongside never wipes the disk"
            );
        }
    }
}

#[test]
fn bl1198_slider_endpoints_keyboard_and_stale_erase_choice() {
    let mut s = wizard();
    s.advance();
    s.select_os(0);
    let (_, report) = paint(&s, 1., true);
    let (x, y, w, _) = hit(&report, "Resize {");
    let mut pointer = PointerInput::default();
    pointer.button(&mut s, x, y + 10, true);
    assert_eq!(s.alongside_resize_bytes, 56 * GIB);
    pointer.motion(&mut s, x + w as i32 + 500);
    assert_eq!(s.alongside_resize_bytes, 8 * GIB);
    s.side(-1);
    assert_eq!(s.alongside_resize_bytes, 8 * GIB);
    s.side(1);
    assert_eq!(s.alongside_resize_bytes, 13 * GIB);
    s.apply_hit(Hit::Mode(0));
    assert!(s.alongside_target_partition.is_none());
    assert_eq!(s.alongside_resize_bytes, 0);
    assert_eq!(s.to_install_config().unwrap().mode, layout::DiskMode::Erase);
    s.step = Step::PartitionMode;
    s.advance();
    assert_eq!(
        s.step,
        Step::ConfirmErase,
        "Erase is explicit even on a disk with an OS"
    );
    s.go_back();
    assert_eq!(
        s.step,
        Step::PartitionMode,
        "erase does not go back into alongside"
    );
}

#[test]
fn bl1198_no_suitable_os_hides_alongside_and_invalid_sizes_cannot_proceed() {
    let mut s = wizard();
    for size in [0, 15 * GIB] {
        s.disks[0].detected_oses[0].size_bytes = size;
        let (_, report) = paint(&s, 1., true);
        assert!(!report["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["hit"] == "Mode(2)"));
        assert_eq!(s.apply_hit(Hit::Mode(2)), Outcome::None);
    }
    let detected = s.disks[0].detected_oses.clone();
    s.disks[0].detected_oses.clear();
    let (_, report) = paint(&s, 1., true);
    assert!(!report["hits"]
        .as_array()
        .unwrap()
        .iter()
        .any(|h| h["hit"] == "Mode(2)"));
    s.disks[0].detected_oses = detected;
    s.disks[0].detected_oses[0].size_bytes = 64 * GIB;
    s.partition_mode = PartitionMode::Alongside;
    s.advance();
    s.select_os(0);
    for invalid in [0, 7 * GIB, 57 * GIB, 100 * GIB] {
        s.alongside_resize_bytes = invalid;
        assert!(!s.advance());
        assert!(s.to_install_config().is_none());
    }
    s.alongside_resize_bytes = 32 * GIB;
    s.encrypt = true;
    assert!(!s.advance());
    assert!(s.to_install_config().is_none());
    s.encrypt = false;
    assert!(s.advance());
}

#[test]
fn bl1198_mode_keys_follow_the_displayed_order_and_alongside_disables_encryption() {
    let mut s = wizard();
    assert_eq!(s.partition_mode, PartitionMode::Alongside);
    s.nav(1);
    assert_eq!(s.partition_mode, PartitionMode::Automatic);
    s.nav(1);
    assert_eq!(s.partition_mode, PartitionMode::Manual);
    s.encrypt = true;
    s.luks_passphrase = "old secret".into();
    s.nav(1);
    assert_eq!(s.partition_mode, PartitionMode::Alongside);
    assert!(!s.encrypt);
    assert!(s.luks_passphrase.is_empty());
    s.toggle_encrypt();
    assert!(!s.encrypt);
}

/// Local review images; never opens a compositor or accesses a disk.
#[test]
#[ignore]
fn bl1198_render_review_pngs() {
    for dark in [true, false] {
        let mut s = wizard();
        for screen in ["choice", "slider", "confirm"] {
            if screen == "slider" {
                s.advance();
                s.select_os(0);
            }
            if screen == "confirm" {
                s.advance();
                s.erase_confirmation = "ERASE".into();
            }
            let (frame, _) = paint(&s, 1., dark);
            let name = format!(
                "/tmp/bl1198-{}-{}.png",
                screen,
                if dark { "dark" } else { "light" }
            );
            let file = std::fs::File::create(name).unwrap();
            let mut encoder = png::Encoder::new(file, 900, 640);
            encoder.set_color(png::ColorType::Rgb);
            let rgb: Vec<u8> = frame
                .pixels()
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                .collect();
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&rgb)
                .unwrap();
        }
    }
}
