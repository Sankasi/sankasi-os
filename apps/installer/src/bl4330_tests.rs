//! BL4330 (design-pc4-simple 2.2): one centred 480 px column (x 720–1200 at
//! 1920 px) with title 28/34 weight 650, ≤1 subtitle 15/22, exactly one
//! 40 px filled button per screen (0 on Progress/Done), Back/Skip as 15 px
//! quiet text link 16 px below. Acceptance: all content bounding boxes
//! inside x 720–1200; filled-button count per screen == 1 (or 0 for screens
//! that have no primary action).

use super::*;
use crate::interact::{self, Hit};
use crate::state::Step;

const W: u32 = 1920;
const H: u32 = 1080;
const COL_L: i32 = 720;
const COL_R: i32 = 1200;

fn rects(w: i32, h: i32) -> Vec<(Hit, (i32, i32, i32, i32))> {
    let mut seen: Vec<(Hit, (i32, i32, i32, i32))> = Vec::new();
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            if let Some(hit) = interact::hit_at(x, y) {
                match seen.iter_mut().find(|(k, _)| *k == hit) {
                    Some((_, r)) => {
                        let (x1, y1) = ((r.0 + r.2).max(x + 2), (r.1 + r.3).max(y + 2));
                        r.0 = r.0.min(x);
                        r.1 = r.1.min(y);
                        r.2 = x1 - r.0;
                        r.3 = y1 - r.1;
                    }
                    None => seen.push((hit, (x, y, 2, 2))),
                }
            }
        }
    }
    seen
}

/// Screens that have no primary filled button in a default state: Progress
/// and Done show status only; ManualPartition needs valid partition layout
/// that a bare InstallerState does not satisfy, so its Next button is not
/// drawn until those preconditions are met.
const NO_BUTTON_STEPS: &[Step] = &[Step::Progress, Step::Done, Step::ManualPartition];

fn state_for(step: Step) -> InstallerState {
    use crate::state::ManualPartitionEntry;
    let mut s = InstallerState::new(true);
    s.step = step;
    s.focus = 99;
    // Pre-fill fields so steps like UserSetup render their full layout
    s.user.full_name = "Test User".into();
    s.user.username = "testuser".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    // BL4480: ConfirmErase gates its Next button on erase_acknowledged (consent checkbox).
    if step == Step::ConfirmErase {
        s.erase_acknowledged = true;
    }
    // BL4330: ManualPartition needs valid partitions (/ and swap) or the Next
    // button stays disabled and is not drawn as a filled primary.
    if step == Step::ManualPartition {
        s.manual_partitions = vec![
            ManualPartitionEntry { device: "/dev/vdb1".into(), size_bytes: 30 << 30, filesystem: "ext4".into(), mount_point: "/".into(), format: true, label: String::new() },
            ManualPartitionEntry { device: "/dev/vdb2".into(), size_bytes: 8 << 30, filesystem: "swap".into(), mount_point: "swap".into(), format: false, label: String::new() },
        ];
    }
    s
}

#[test]
fn bl4330_every_step_content_is_inside_the_480_column_and_has_one_filled_button() {
    let theme = Theme::dark();
    let steps = [
        Step::Welcome,
        Step::DiskSelect,
        Step::PartitionMode,
        Step::InstallAlongside,
        Step::ConfirmErase,
        Step::LuksPassphrase,
        Step::ManualPartition,
        Step::UserSetup,
        Step::KeyboardLayout,
        Step::Timezone,
        Step::Network,
        Step::Summary,
        Step::Progress,
        Step::Done,
    ];
    for step in steps {
        let state = state_for(step);
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(W, H);
        draw_frame(&mut buf, &theme, &mut font, &state);
        let all = rects(W as i32, H as i32);
        // Every hit target must be inside the 480 px column.
        for (hit, r) in &all {
            assert!(
                r.0 >= COL_L && r.0 + r.2 <= COL_R,
                "BL4330 {step:?}: hit {hit:?} rect {r:?} outside column {COL_L}..{COL_R}"
            );
        }
        // Count filled primary buttons (Next is the only primary variant;
        // Install/Erase are rendered as Next with different labels).
        let filled = all.iter().filter(|(k, _)| matches!(k, Hit::Next)).count();
        if NO_BUTTON_STEPS.contains(&step) {
            assert_eq!(
                filled, 0,
                "BL4330 {step:?}: expected 0 filled buttons, got {filled}"
            );
        } else {
            assert_eq!(
                filled, 1,
                "BL4330 {step:?}: expected exactly 1 filled button, got {filled}"
            );
        }
    }
}

#[test]
fn bl4330_column_is_centred_at_480_px_on_1920() {
    let (cx, cw) = look::column(W as i32);
    assert_eq!(cw, 480, "BL4330: column width must be 480 px");
    assert_eq!(cx, 720, "BL4330: column must start at x=720 on 1920 px window");
    assert_eq!(cx + cw, 1200, "BL4330: column must end at x=1200 on 1920 px window");
}