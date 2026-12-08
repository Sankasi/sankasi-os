//! BL4746 (design loop 7, installer, the test laptop light): the completion screen is one heading on one flat icon, the dry run says exactly what happened once, the target is
//! named like a person would read it, and the progress screen keeps the user informed (powered-on note plus the step log as accessible optional details).

use super::*;
use crate::state::{DiskInfo, Step, StepLogStatus};

fn state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/nvme0n1".into(),
        model: "Samsung SSD 980 PRO 1TB".into(),
        size_bytes: 1_000_000_000_000,
        is_removable: false,
        partitions: vec![],
        is_live_system: false,
        detected_oses: vec![],
    }];
    s.selected_disk = Some(0);
    s.user.username = "ann".into();
    s
}

fn labels(s: &InstallerState, w: u32, h: u32) -> Vec<String> {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), s);
    let json: serde_json::Value = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
    json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
}

/// Exactly one completion heading: the card's. The header never adds a second one, dry run or not.
#[test]
fn bl4746_one_completion_heading() {
    for dry in [true, false] {
        let mut s = state();
        s.step = Step::Done;
        s.dry_run = dry;
        let l = labels(&s, 1920, 1080);
        let headings = l.iter().filter(|x| *x == "Dry run complete" || x.contains("is installed")).count();
        assert_eq!(headings, 1, "dry_run={dry}: exactly one completion heading, got {headings}: {l:?}");
        if dry {
            assert!(l.iter().any(|x| x == "Dry run complete"), "{l:?}");
            // accurate dry-run messaging, said once: the file was untouched, nothing more
            let notes = l.iter().filter(|x| x.contains("Nothing was written")).count();
            assert_eq!(notes, 1, "dry run says it once: {l:?}");
        } else {
            assert!(l.iter().any(|x| x.contains("Sankasi OS is installed")), "{l:?}");
        }
    }
}

/// The target is named like a person would read it — the model label (BL4318), not a device node — on progress and Done.
#[test]
fn bl4746_friendly_target_name() {
    let mut s = state();
    s.step = Step::Progress;
    s.progress_status = "Installing…".into();
    s.progress_percent = 40;
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x.contains("Target:") && x.contains("Samsung SSD 980 PRO 1TB")), "{l:?}");
    assert!(!l.iter().any(|x| x.contains("/dev/nvme0n1") && x.starts_with("Target:")), "{l:?}");

    s.step = Step::Done;
    s.dry_run = true;
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x.starts_with("Disk: Samsung SSD 980 PRO 1TB")), "{l:?}");
}

/// The progress screen keeps the user informed: a powered-on note and the step log as accessible optional details.
#[test]
fn bl4746_progress_shows_powered_on_note_and_step_details() {
    let mut s = state();
    s.step = Step::Progress;
    s.progress_status = "Installing…".into();
    s.progress_percent = 30;
    s.install_steps = vec![
        crate::state::InstallStepLog { name: "Partition disk".into(), status: StepLogStatus::Done },
        crate::state::InstallStepLog { name: "Copy system".into(), status: StepLogStatus::Running },
        crate::state::InstallStepLog { name: "Install bootloader".into(), status: StepLogStatus::Pending },
    ];
    // BL4834: the technical step log now lives behind the Details toggle
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x == "Keep the computer powered on."), "{l:?}");
    assert!(l.iter().any(|x| x == "Details"), "BL4834: the collapsed card offers Details: {l:?}");
    assert!(!l.iter().any(|x| x.starts_with("Partition disk")), "BL4834: the collapsed card hides the step log: {l:?}");
    s.show_log = true;
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x.starts_with("Partition disk")), "done steps are listed once expanded: {l:?}");
    assert!(l.iter().any(|x| x.starts_with("Copy system") && x.contains("running")), "{l:?}");
    assert!(l.iter().any(|x| x.starts_with("Install bootloader") && x.contains("waiting")), "{l:?}");
}

/// One flat success icon: check_badge is a filled disc with a tick — no outer ring.
#[test]
fn bl4746_flat_success_badge_no_outer_ring() {
    let src = std::fs::read_to_string("src/look.rs").unwrap();
    let fnc = src.split("pub fn check_badge").nth(1).unwrap();
    let body = &fnc[..fnc.find("\n}").unwrap()];
    assert!(!body.contains("ring("), "BL4746: the badge is flat, no outer ring: {body}");
    assert!(body.contains("tick("), "the tick stays: {body}");
}

/// The celebration sparkles are gone from the Done screen; the look.rs helper test covers the hero's own rules.
#[test]
fn bl4746_done_screen_has_no_sparkles() {
    let src = std::fs::read_to_string("src/main.rs").unwrap();
    let fnc = src.split("fn draw_done").nth(1).unwrap();
    let body = &fnc[..fnc.find("\n}").unwrap()];
    assert!(!body.contains("sparkles"), "BL4746: the done card is one card with one icon: {body}");
}
