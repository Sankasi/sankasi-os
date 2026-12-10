//! BL4365 (installer/manual-content-alignment, P2): the partition map, the table rows and the helper text shared one inset — the old rows
//! overhung the card's 24 px inset by 8 px each side (cx-8..cx+cw+16), making the table the widest content of the panel.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::interact::{self, Hit};
use crate::state::{ManualPartitionEntry, Step};

fn drawn(s: &InstallerState, w: u32, h: u32) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, s);
}

fn rect(h: &Hit, w: u32, hh: u32) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..hh as i32).step_by(2) {
        for x in (0..w as i32).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(h) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

fn manual_state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::ManualPartition;
    s.manual_partitions = vec![
        ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: false, label: String::new() },
        ManualPartitionEntry { device: "/dev/vdb2".into(), size_bytes: 8 << 30, filesystem: "swap".into(), mount_point: "swap".into(), format: true, label: String::new() },
    ];
    s
}
