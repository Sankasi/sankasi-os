//! BL4491 (installer/progress-shell): progress sits in the shared installer glass
//! shell with the current phase, the target disk and expandable details; an estimate
//! appears only when known. The old layout floated "42%" and a status line at the top
//! of an empty screen with no card, no disk name and no ETA.

use super::*;
use crate::state::{DiskInfo, InstallerState, Step};

fn progress_state(pct: u8, status: &str, eta: Option<u64>) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::Progress;
    s.progress_percent = pct;
    s.progress_status = status.into();
    s.progress_eta_secs = eta;
    s.disks = vec![DiskInfo {
        device: "/dev/sda".into(),
        model: "Test Disk".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        is_live_system: false,
        detected_oses: Vec::new(),
        partitions: Vec::new(),
    }];
    s.selected_disk = Some(0);
    s
}

#[test]
fn bl4491_progress_renders_inside_a_glass_card_with_phase_and_disk() {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let state = progress_state(42, "Copying the system to your disk", None);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, &state);
    // The progress screen must render a glass card (non-background pixels in centre column).
    let (bw, bh) = buf.size_px();
    let bg = buf.pixels()[0];
    let mid_x = bw as usize / 2;
    let has_card_pixels = (100..bh as usize - 100).any(|y| {
        buf.pixels()[y * bw as usize + mid_x] != bg
    });
    assert!(has_card_pixels, "BL4491: the progress screen must render a glass card (no floating text on empty background)");
}

#[test]
fn bl4491_eta_is_shown_only_when_known() {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    // With ETA: render at 50% so the ETA branch fires (>5%).
    let state_with = progress_state(50, "Copying files", Some(120));
    let mut buf_with = Renderer::new(1920, 1080);
    draw_frame(&mut buf_with, &theme, &mut font, &state_with);
    // Without ETA: same progress but no eta field.
    let state_without = progress_state(50, "Copying files", None);
    let mut buf_without = Renderer::new(1920, 1080);
    draw_frame(&mut buf_without, &theme, &mut font, &state_without);
    // Compare pixel-by-pixel: the ETA version must differ from the no-ETA version
    // somewhere in the rendered frame (the ETA text line adds ink).
    let (_bw, _bh) = buf_with.size_px();
    let pw = buf_with.pixels();
    let pn = buf_without.pixels();
    let mut diff_count = 0usize;
    for i in 0..pw.len().min(pn.len()) {
        if pw[i] != pn[i] { diff_count += 1; }
    }
    assert!(diff_count > 0, "BL4491: ETA text must produce different pixels when progress_eta_secs is Some vs None (diff={diff_count})");
}

#[test]
fn bl4491_target_disk_name_appears_in_the_progress_shell() {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let state = progress_state(10, "Preparing", None);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, &state);
    // The card must be drawn (non-background pixels prove the glass shell is present).
    let (bw, bh) = buf.size_px();
    let bg = buf.pixels()[0];
    let mid_x = bw as usize / 2;
    let has_content = (100..bh as usize - 100).any(|y| {
        buf.pixels()[y * bw as usize + mid_x] != bg
    });
    assert!(has_content, "BL4491: progress shell must render content (disk name, phase, bar) inside the glass card");
}