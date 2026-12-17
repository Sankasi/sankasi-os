//! BL9904 (owner/settings-mac-general-storage): the macOS-style storage summary card at the top of the Storage pane.
//!
//! Per the reference (/srv/sankasi/design-review/mac-settings-1215/mac/general-storage.png): one solid card with
//! the volume's name at the left, "used of total used" at the right, a horizontal utilization bar beneath, and a
//! secondary line under the bar. While the filesystems are still being collected the card shows the capture's initial
//! state: a grey dot and "Calculating…" with an unsegmented bar; when the numbers are in, the bar is used and free
//! and the line says how much is free.
//!
//! The capture shows only the first filesystem ("Macintosh HD", one volume), so the card shows the root filesystem,
//! named by its block device's model when the machine says one (the disk's own name, as macOS names the startup disk).
//! The capture has no category cards or cleanup actions of its own, so the row leaves the pane's existing breakdown,
//! cleanup and large files (BL3338) below the card untouched.

use super::hits::{self, Act};
use super::{draw_text, draw_text_right_aligned, note_bottom, note_content_in_fade};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The height of the card's utilization bar.
pub const BAR_H: i32 = 10;
/// The bar's corner radius.
const BAR_R: i32 = 5;
/// The gap between the card's top and the title line, and between the bar and the line beneath it.
const PAD: i32 = 14;

/// The capacity of a filesystem as the card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// The volume's name (the disk's model, the mount's label, or the device).
    pub name: String,
    pub total: u64,
    pub used: u64,
}

/// "472.83 GB" — the capture's own unit and two decimals (a GiB unit with one decimal for small volumes).
pub fn capacity(bytes: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    const GIB: f64 = 1_073_741_824.0;
    let b = bytes as f64;
    if b >= 100.0 * GB {
        format!("{:.2} GB", b / GB)
    } else if b >= GIB {
        format!("{:.1} GiB", b / GIB)
    } else if b >= 1_000_000.0 {
        format!("{:.1} MB", b / 1_000_000.0)
    } else {
        crate::system_info::format_bytes(bytes)
    }
}

/// The line at the right of the title: "472.83 GB of 494.38 GB used".
pub fn used_of_total(v: &Volume) -> String {
    format!("{} of {} used", capacity(v.used), capacity(v.total))
}

/// The block device a mount point is on ("/dev/nvme1n1p2"), from /proc/mounts; the whole device without its partition
/// number ("/dev/nvme0n1", "/dev/sda"). None when /proc/mounts does not name it.
pub fn block_device(mount_point: &str) -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let target = mount_point.trim_end_matches('/');
    let target = if target.is_empty() { "/" } else { target };
    let mut found: Option<String> = None;
    for line in mounts.lines() {
        let mut f = line.split_whitespace();
        let (Some(dev), Some(point)) = (f.next(), f.next()) else { continue };
        let point = point.replace(['\u{010}', '\u{011}'], "/");
        let same = point == target || (target != "/" && point.starts_with(&format!("{target}/")));
        if same {
            found = Some(whole_device(dev));
        }
    }
    found
}

/// The whole block device of a path: a partition's number is dropped ("/dev/nvme0n1p2" -> "/dev/nvme0n1",
/// "/dev/sda2" -> "/dev/sda", "/dev/mmcblk0p1" -> "/dev/mmcblk0"); a loop or a whole device stands.
pub fn whole_device(dev: &str) -> String {
    let name = dev.rsplit('/').next().unwrap_or(dev);
    let cut = if let Some(i) = name.find("mmcblk") {
        // mmcblk0p1: the partition's "p" follows the disk's digits
        name[i + 6..].find('p').map(|k| i + 6 + k)
    } else if let Some(i) = name.find("nvme") {
        name[i + 4..].rfind('p').map(|k| i + 4 + k)
    } else {
        // sda1, vda2: the trailing digits are the partition; a name ending in a letter is the whole disk
        let digits = name.rfind(|c: char| c.is_numeric());
        digits.filter(|d| *d > 0 && name[..*d].chars().all(|c| c.is_alphanumeric()))
    };
    match cut {
        Some(i) if i > 0 && i < name.len() => format!("{}/{}", dev.rsplit_once('/').map_or("dev", |(d, _)| d), &name[..i]),
        _ => dev.to_string(),
    }
}

/// The model the kernel records for a block device (/sys/block/<dev>/device/model), trimmed; None when there is none.
pub fn model_of(whole: &str) -> Option<String> {
    let name = whole.rsplit('/').next()?;
    let dir = std::path::Path::new("/sys/block").join(name);
    let model = std::fs::read_to_string(dir.join("device/model")).or_else(|_| std::fs::read_to_string(dir.join("model"))).ok()?;
    let model = model.trim();
    if model.is_empty() { None } else { Some(model.to_string()) }
}

/// The root filesystem's capacity as the card shows it, named by its disk's model when the machine says one, else by
/// its device's name.
pub fn volume() -> Volume {
    let Some(mount) = root_mount() else {
        return Volume { name: String::new(), total: 0, used: 0 };
    };
    let name = block_device(&mount.mount_point)
        .and_then(|d| model_of(&d))
        .unwrap_or_else(|| mount.label.clone());
    Volume { name, total: mount.total_bytes, used: mount.used_bytes }
}

/// The card's line beneath the bar: "Calculating…" while the filesystems are being collected, else how much is free.
pub fn status_line(calculating: bool, v: &Volume) -> String {
    if calculating {
        return "Calculating…".into();
    }
    if v.total == 0 {
        return "The filesystem's capacity is not available".into();
    }
    let free = v.total.saturating_sub(v.used);
    format!("{} free", capacity(free))
}

/// The root filesystem: the mount of "/" from /proc/mounts (the device's name as its label), with its capacity.
fn root_mount() -> Option<crate::system_info::MountInfo> {
    let mounts = crate::system_info::enumerate_mounts();
    let root = mounts.iter().find(|m| m.mount_point == "/")?;
    Some(crate::system_info::MountInfo {
        mount_point: root.mount_point.clone(),
        fs_type: root.fs_type.clone(),
        total_bytes: root.total_bytes,
        used_bytes: root.used_bytes,
        free_bytes: root.free_bytes,
        label: root.label.clone(),
    })
}

/// BL9956 (owner, 15 Dec: no glass): one solid card — the one central card material (`sankasi_ui::material`).
fn draw_solid_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let dark = theme.dark && !theme.hc;
    let card = sankasi_ui::material::Material::card(dark);
    assert!(!card.is_glass(), "a Settings card is never glass (BL9956)");
    let k = buf.scale_f().max(1.0);
    let r = (sankasi_toolkit::controls::spec::radius("card") * k).round() as u32;
    let (w, h) = (w.max(1), h.max(1));
    if card.shadow {
        let sh = [0u8, 0, 0];
        for i in (1..=5).rev() {
            let grow = ((i * 2) as f32 * k).round() as u32;
            let a = (0.05 * (6 - i) as f32 / 5.0 * 255.0).round() as u8;
            buf.fill_rect_alpha(x - grow as i32, y - grow as i32 / 2 + grow as i32, w + grow * 2, h + grow, sh, a);
        }
    }
    buf.fill_rounded_rect(x, y, w, h, r, card.body);
    note_bottom(y + h as i32);
    note_content_in_fade(y, y + h as i32);
}

/// Draw the storage summary card at (`x`, `y`, `w`); returns the y below it.
///
/// `calculating` is the capture's initial state (the grey dot, "Calculating…" and the unsegmented bar); when the
/// filesystem's numbers are in, the bar is used and free and the line says how much is free.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, calculating: bool) -> i32 {
    let v = volume();
    let lh = font.line_height().ceil() as i32;
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let track = theme.token("surface_variant").unwrap_or(theme.panel);
    let h = PAD + lh + 8 + BAR_H + 8 + lh + PAD;
    draw_solid_card(buf, theme, x, y, w, h as u32);
    // the name at the left, "used of total used" at the right
    let ty = y + PAD;
    let right = x + w as i32 - 14;
    let value = used_of_total(&v);
    let vw = font.measure(&value).ceil() as i32;
    let name = super::fit_row_text(font, &v.name, (right - 12 - vw - (x + 12)).max(40) as u32);
    draw_text(buf, font, x + 12, ty, &name, theme.fg);
    draw_text_right_aligned(buf, font, right, ty, &value, muted);
    // the utilization bar
    let by = ty + lh + 8;
    let bx = x + 12;
    let bw = w.saturating_sub(24) as i32;
    if calculating || v.total == 0 {
        // the capture's initial state: one unsegmented grey bar
        buf.fill_rounded_rect(bx, by, bw.max(0) as u32, BAR_H as u32, BAR_R as u32, track);
    } else {
        let frac = (v.used as f64 / v.total as f64).clamp(0.0, 1.0);
        let used_w = (frac * bw as f64).round() as i32;
        // the whole bar first (the free part), then the used part over it
        buf.fill_rounded_rect(bx, by, bw.max(0) as u32, BAR_H as u32, BAR_R as u32, track);
        if used_w > 0 {
            buf.fill_rounded_rect(bx, by, used_w.max(0) as u32, BAR_H as u32, BAR_R as u32, super::accent_of(theme));
        }
    }
    // the secondary line beneath: the grey dot and "Calculating…", or how much is free
    let ly = by + BAR_H + 8;
    let status = status_line(calculating, &v);
    if calculating {
        let d = 8;
        let grey = theme.token("text_muted").unwrap_or(muted);
        sankasi_toolkit::controls::aa_circle(buf, (bx + d / 2) as f32, (ly + lh / 2) as f32, d as f32 / 2.0, grey);
        draw_text(buf, font, bx + d + 6, ly, &status, muted);
    } else {
        draw_text(buf, font, bx, ly, &status, muted);
    }
    // the card is the row's control: a click opens its mount in Files
    hits::add_keyed(x, y, w, h as u32, Act::StorageSummary, "storage:summary".into());
    y + h as i32
}
