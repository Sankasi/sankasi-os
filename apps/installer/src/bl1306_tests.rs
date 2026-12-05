//! Feed real probed OS names through actual installer painters.
use super::*;
use crate::state::{DetectedOs, DiskInfo};

fn fixture(name: &str) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/test-disk".into(),
        model: "Test Drive".into(),
        size_bytes: 500 << 30,
        is_removable: false,
        partitions: vec!["/dev/test-partition".into()],
        is_live_system: false,
        detected_oses: vec![DetectedOs {
            name: name.into(),
            partition: "/dev/test-partition".into(),
            size_bytes: 400 << 30,
        }],
    }];
    s.selected_disk = Some(0);
    s.partition_mode = PartitionMode::Alongside;
    s.alongside_target_partition = Some("/dev/test-partition".into());
    s.alongside_resize_bytes = 300 << 30;
    s
}
fn frame(s: &InstallerState, theme: &Theme, alongside: bool) -> Renderer {
    let mut buf = Renderer::new(1100, 700);
    buf.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    interact::clear_hits();
    if alongside {
        draw_install_alongside(&mut buf, theme, &mut font, 24, 24, 1052, 650, s);
    } else {
        draw_disk_select(&mut buf, theme, &mut font, 24, 24, 1052, 650, s);
    }
    buf
}
#[test]
fn bl1306_detected_os_names_are_clean_in_real_disk_and_alongside_frames() {
    for theme in [Theme::dark(), Theme::light()] {
        for (case, raw, expected) in [
            ("debian", "Debian GNU/Linux 13", "Debian 13"),
            ("mint", "Linux Mint 22", "Mint 22"),
            ("arch", "ArchLinux", "Arch"),
            ("mixed", "LiNuX", "Existing OS"),
            ("windows", "Windows 11", "Windows 11"),
        ] {
            let actual = fixture(raw);
            let reference = fixture(expected);
            assert_eq!(actual.disks[0].detected_oses[0].display_name(), expected);
            assert_eq!(
                actual.disks[0].detected_oses[0].name, raw,
                "raw detection facts stay intact"
            );
            let partitions = actual.proposed_partitions();
            assert_eq!(partitions[0].0, expected);
            for alongside in [false, true] {
                let actual_frame = frame(&actual, &theme, alongside);
                let reference_frame = frame(&reference, &theme, alongside);
                assert!(
                    actual_frame.pixels() == reference_frame.pixels(),
                    "actual UI must render the cleaned name: {case} alongside={alongside} dark={}",
                    theme.dark
                );
                let empty_frame = frame(&fixture("Different OS"), &theme, alongside);
                assert!(
                    actual_frame.pixels() != empty_frame.pixels(),
                    "the OS label must actually paint visible ink"
                );
                println!("BL1306 case={case} dark={} alongside={alongside} label={expected:?} pixels=770000 reference_differing_pixels=0",theme.dark);
                if let Some(dir) = std::env::var_os("SANKASI_BL1306_EVIDENCE") {
                    std::fs::create_dir_all(&dir).unwrap();
                    let mut rgba = Vec::with_capacity(actual_frame.pixels().len() * 4);
                    for p in actual_frame.pixels() {
                        rgba.extend_from_slice(&[
                            ((p >> 16) & 255) as u8,
                            ((p >> 8) & 255) as u8,
                            (p & 255) as u8,
                            255,
                        ]);
                    }
                    let path = std::path::PathBuf::from(dir).join(format!(
                        "{case}-{}-{}.png",
                        if theme.dark { "dark" } else { "light" },
                        if alongside { "alongside" } else { "disk" }
                    ));
                    let f = std::fs::File::create(path).unwrap();
                    let mut enc = png::Encoder::new(f, 1100, 700);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Eight);
                    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
                }
            }
        }
    }
}

#[test]
fn bl1306_display_labels_preserve_parenthesized_os_identity() {
    for (raw, expected) in [
        ("Windows 11 (OEM)", "Windows 11 (OEM)"),
        ("Debian GNU/Linux (Stable)", "Debian (Stable)"),
        ("Linux ( )", "Existing OS"),
    ] {
        assert_eq!(
            fixture(raw).disks[0].detected_oses[0].display_name(),
            expected
        );
    }
}
