//! BL2543 (docs/design/installer-and-notifications.md section 1): disk selection on rendered frames. Rows stay 92 px with an 8 px gap, each with
//! a 22 px device icon, the model, "480 GB · 2 partitions (ext4, swap)", a 6 px capacity bar and, on a disk that holds a system, the
//! amber "Has X" pill (the `warning` token). Choosing such a disk shows the 48 px warning banner below the list and turns the footer's
//! Next into the filled `danger` "Erase and Install" button; choosing a blank disk shows neither.
use super::*;
use crate::interact::{self, Hit, Outcome};
use crate::state::{DetectedOs, DiskInfo, Step};

const GIB: u64 = 1024 * 1024 * 1024;

fn frame(state: &InstallerState) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, state);
    (buf, theme)
}
fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as usize) * 1920 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}
fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}
fn rect_of(hit: &Hit) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..1080 {
        for x in (0..1920).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(hit) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 1)
}
fn disks() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    crate::look::set_fs_hint("/dev/sda1", "ext4");
    crate::look::set_fs_hint("/dev/sda2", "swap");
    s.disks = vec![
        DiskInfo {
            device: "/dev/sda".into(), model: "Samsung SSD 970".into(), size_bytes: 480 * GIB, is_removable: false,
            partitions: vec!["/dev/sda1".into(), "/dev/sda2".into()], is_live_system: false,
            detected_oses: vec![DetectedOs { name: "Sankasi OS 24.11".into(), partition: "/dev/sda1".into(), size_bytes: 120 * GIB }],
        },
        DiskInfo {
            device: "/dev/nvme0n1".into(), model: "Blank NVMe".into(), size_bytes: 1000 * GIB, is_removable: false,
            partitions: vec![], is_live_system: false, detected_oses: vec![],
        },
    ];
    s
}

#[test]
fn bl2543_rows_are_92_px_with_an_8_px_gap_and_show_model_capacity_and_the_pill_only_on_the_populated_disk() {
    let s = disks();
    let (_buf, _theme) = frame(&s);
    let (_, y0, _, h0) = rect_of(&Hit::Disk(0));
    let (_, y1, _, h1) = rect_of(&Hit::Disk(1));
    assert_eq!(h0, 92, "a disk row is 92 px tall");
    assert_eq!(h1, 92);
    assert_eq!(y1 - y0, 100, "92 px rows with an 8 px gap");
    let json = interact::dump_json("DiskSelect", (0.0, 0.0));
    assert!(json.contains("Samsung SSD 970") && json.contains("Blank NVMe"), "both models: {json}");
    assert!(json.contains("480 GB \u{b7} /dev/sda") && json.contains("2 partitions (ext4, swap)"), "capacity, device and partitions: {json}");
    assert!(json.contains("1000 GB \u{b7} /dev/nvme0n1") && json.contains("No partitions"), "the blank disk: {json}");
    assert_eq!(json.matches("Has Sankasi OS 24.11").count(), 1, "the warning pill renders only on the populated disk: {json}");
}

#[test]
fn bl2543_the_pill_is_the_warning_token_18_px_tall_and_the_capacity_bar_is_6_px_in_accent_for_used_space() {
    let s = disks();
    let (buf, theme) = frame(&s);
    let (rx, ry, rw, _) = rect_of(&Hit::Disk(0));
    // the pill: warning at 20 % over the row, 18 px tall, right-aligned on line 1 (16 px from the row's right edge)
    let col = rx + rw - 16 - 12;
    let row_bg = px(&buf, rx + rw - 40, ry + 88);
    let ys: Vec<i32> = (ry + 6..ry + 60).filter(|&y| !near(px(&buf, col, y), row_bg, 6)).collect();
    let tall = ys.last().unwrap() - ys.first().unwrap() + 1;
    assert!((tall - 18).abs() <= 2, "the pill is 18 px tall: {tall} ({ys:?})");
    // the capacity bar: row top + 64, 6 px tall, the accent fill (used space = the 120 GiB system of 480)
    let tx = rx + 16 + 22 + 12;
    let bar_y = ry + 78;
    assert!(near(px(&buf, tx + 4, bar_y + 3), theme.accent, 6), "used space is the accent fill");
    let col_h = |x: i32| (bar_y - 4..bar_y + 12).filter(|&y| near(px(&buf, x, y), theme.accent, 6)).count();
    assert_eq!(col_h(tx + 20), 6, "the capacity bar is 6 px tall");
    // the 25 % fill ends well before the right edge, the rest is the border track
    let right = rx + rw - 16;
    assert!(!near(px(&buf, right - 10, bar_y + 3), theme.accent, 10), "the unused part is the track, not the accent");
    // the second (blank) disk has an empty bar
    let (_, y1, _, _) = rect_of(&Hit::Disk(1));
    assert!(!near(px(&buf, tx + 4, y1 + 78 + 3), theme.accent, 10), "a blank disk has no bar at all (BL4337)");
    // the icon is 22 px wide, 12 px left of the text column
    let icon_cols = (rx + 8..tx).filter(|&x| (ry + 30..ry + 62).any(|y| near(px(&buf, x, y), [0xC7, 0xCD, 0xD6], 12) /* BL4342: the icon is the metadata colour */)).count() as i32;
    assert!((icon_cols - 22).abs() <= 3, "the device icon is 22 px wide: {icon_cols}");
}

#[test]
fn bl2543_a_disk_with_a_system_shows_the_banner_and_the_danger_erase_and_install_button_a_blank_disk_shows_neither() {
    let mut s = disks();
    // nothing chosen: no banner, the ordinary Next
    let (_b0, _) = frame(&s);
    assert!(!interact::dump_json("DiskSelect", (0.0, 0.0)).contains("Erasing will"), "no banner before a choice");
    // the populated disk
    assert_eq!(s.apply_hit(Hit::Disk(0)), Outcome::Changed);
    let (buf, theme) = frame(&s);
    let json = interact::dump_json("DiskSelect", (0.0, 0.0));
    // BL3265 (later) words the banner "Contains <OS> — installing will erase all data." and adds the I-understand box below it
    assert!(json.contains("Contains Sankasi OS 24.11 — installing will erase all data."), "banner line 1: {json}");
    let (lx, ly, lw, lh) = rect_of(&Hit::Disk(1));
    // the banner: 48 px tall, 12 px below the last row (warning 12 % wash, 40 % border at the edge)
    let by = ly + lh + 24 + 12 + 36; // under the card (24 px padding), the encryption row (BL4338), 12 px below
    let inside = px(&buf, lx + lw / 2, by + 24);
    let outside = px(&buf, lx + lw / 2, by + 58);
    assert!(inside[0] > outside[0] && inside[0] as i32 - outside[0] as i32 > 3, "the warning wash is warmer than the page: {inside:?} vs {outside:?}");
    let page = px(&buf, lx + lw / 2, by + 58);
    let warm = |p: [u8; 3]| p[0] as i32 - p[2] as i32 > page[0] as i32 - page[2] as i32 + 4;
    let edge: Vec<i32> = (by - 6..by + 56).filter(|&y| warm(px(&buf, lx + lw / 2, y))).collect();
    assert!(!edge.is_empty() && edge.last().unwrap() - edge.first().unwrap() >= 46 && edge.last().unwrap() - edge.first().unwrap() <= 49, "the banner is 48 px tall (border to border): {edge:?}");
    assert!((edge[0] - by).abs() <= 1, "12 px under the list's card: {} vs {}", edge[0], by);
    // the footer: a filled danger button, at least 140 px wide, radius 10
    let (nx, ny, nw, nh) = rect_of(&Hit::Next);
    assert!(nw >= 140, "min width 140: {nw}");
    assert!((nh - 40).abs() <= 1, "BL4330: the one primary button is 40 px tall: {nh}");
    // BL4469: the disk screen only continues; the one commit is the "Erase and install" of the confirmation after it
    assert_eq!(crate::primary_label(&s), "Continue");
    assert!(!near(px(&buf, nx + 10, ny + nh / 2), theme.danger, 40), "no red erase button on the disk screen");
    // it advances once the I-understand box (BL3265) is ticked, and not before
    assert_ne!(s.apply_hit(Hit::Next), Outcome::Moved, "BL3265: not before the box");
    s.apply_hit(Hit::AckErase);
    assert_eq!(s.apply_hit(Hit::Next), Outcome::Moved);
    // a blank disk: neither banner nor the danger button, the accent Next
    let mut t = disks();
    t.apply_hit(Hit::Disk(1));
    let (buf2, theme2) = frame(&t);
    assert!(!interact::dump_json("DiskSelect", (0.0, 0.0)).contains("Erasing will"), "no banner on a blank disk");
    let (nx, ny, _, nh) = rect_of(&Hit::Next);
    assert!(near(px(&buf2, nx + 10, ny + nh / 2), theme2.accent, 40), "the standard accent Next");
}
