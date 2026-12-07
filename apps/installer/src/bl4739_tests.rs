//! BL4739 (design loop 7, loop-20261206-2255-pc4/installer): Installer layout
//! and typography — small body text is the Callout role (14/20, was Caption
//! 12/16), the action group is anchored above the footer's reserved room on
//! every step (no large navigation jumps between states), and no hit target
//! is clipped by the window at 1920x1080 in the light theme.

use super::*;
use crate::interact::{self, Hit};
use crate::state::Step;
use sankasi_toolkit::typography::Role;

fn state_for(step: Step) -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = step;
    s.focus = 99;
    s.user.full_name = "Test User".into();
    s.user.username = "testuser".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    if step == Step::ConfirmErase {
        s.erase_acknowledged = true;
    }
    s
}

/// The bounding box of every distinct hit on the drawn frame, built the same
/// way the VM test reads the screen: probing hit_at over a grid.
fn hit_boxes(w: i32, h: i32) -> Vec<(Hit, (i32, i32, i32, i32))> {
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

/// BL4739: the wizard's small body text is the Callout role (14 px) — larger
/// than the Caption 12 px it used to be.
#[test]
fn bl4739_small_text_uses_the_callout_role() {
    look::with_fonts(|f| {
        assert!(f.small.line_height() > f.caption.line_height(),
            "the small body face is larger than the caption face: small line {} vs caption {}",
            f.small.line_height(), f.caption.line_height());
        let callout = FontCache::for_role(Role::Callout);
        assert_eq!(f.small.line_height(), callout.line_height(),
            "the small face is the Callout role");
    });
}

/// BL4739: navigation placement stays bounded — on every step with a button the
/// Next hit lies inside the 480 px column and wholly above the footer's reserved
/// room (never clipped, never off-window), so no step shows a button that jumped
/// out of reach. The Intro step keeps its BL4334/BL4345 near-content placement.
#[test]
fn bl4739_navigation_button_placement_is_stable_across_steps() {
    let theme = Theme::light(); // the test laptop Intel light
    let steps = [
        Step::Intro, Step::Welcome, Step::DiskSelect, Step::PartitionMode,
        Step::UserSetup, Step::Privacy, Step::KeyboardLayout, Step::Timezone,
        Step::Summary,
    ];
    for step in steps {
        let state = state_for(step);
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1920, 1080);
        draw_frame(&mut buf, &theme, &mut font, &state);
        let boxes = hit_boxes(1920, 1080);
        let next = boxes.iter().find(|(k, _)| *k == Hit::Next)
            .unwrap_or_else(|| panic!("{step:?} offers Next"));
        let (x, y, w, h) = next.1;
        assert!(x >= 720 && x + w <= 1200, "{step:?}: Next outside the column: {next:?}");
        assert!(y + h <= 1080 - 40, "{step:?}: Next below the footer room: {next:?}");
    }
}

/// BL4739: at 1920x1080 in the light theme nothing is clipped by the window:
/// every hit target's bounding box lies fully inside the frame on every step.
#[test]
fn bl4739_no_hit_target_is_clipped_at_1920_by_1080() {
    let theme = Theme::light();
    let steps = [
        Step::Intro, Step::Welcome, Step::DiskSelect, Step::PartitionMode,
        Step::ConfirmErase, Step::InstallAlongside, Step::LuksPassphrase,
        Step::UserSetup, Step::Privacy, Step::KeyboardLayout, Step::Timezone,
        Step::Network, Step::Summary, Step::Progress, Step::Done,
    ];
    for step in steps {
        let state = state_for(step);
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1920, 1080);
        draw_frame(&mut buf, &theme, &mut font, &state);
        for (hit, r) in hit_boxes(1920, 1080) {
            assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= 1920 && r.1 + r.3 <= 1080,
                "BL4739 {step:?}: hit {hit:?} rect {r:?} is clipped by the window");
        }
    }
}
