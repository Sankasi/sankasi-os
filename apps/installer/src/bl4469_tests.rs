//! BL4469 (design loop run of 5 Dec, installer set): the Summary never cuts a value, there is ONE commit point ("Erase and install" in the confirmation after the
//! review; the disk screen only continues), and a dry run's last screen never says the system was installed.

use super::*;
use crate::state::{DiskInfo, PartitionMode, Step};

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
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.hostname = "ann-laptop".into();
    s.user.timezone = "America/Denver".into();
    s.user.keyboard_layout = "us".into();
    s.locale = "en_US.UTF-8".into();
    s
}

fn labels(s: &InstallerState, w: u32, h: u32) -> Vec<String> {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), s);
    let json: serde_json::Value = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
    json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
}

#[test]
fn bl4469_the_summary_shows_every_value_in_full() {
    let mut s = state();
    s.step = Step::Summary;
    s.encrypt = true;
    for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
        let l = labels(&s, w, h);
        for want in ["/dev/nvme0n1", "Samsung SSD 980 PRO 1TB", "Erase the disk", "On (LUKS2)", "America/Denver", "ann-laptop"] {
            assert!(l.iter().any(|x| x == want), "{w}x{h}: {want:?} is drawn whole: {l:?}");
        }
        assert!(l.iter().all(|x| !x.contains('\u{2026}') && !x.ends_with("...")), "{w}x{h}: nothing is cut with an ellipsis");
    }
}

#[test]
fn bl4469_a_long_summary_value_wraps_instead_of_being_cut() {
    let mut s = state();
    s.step = Step::Summary;
    s.disks[0].model = "Samsung Portable Solid State Drive T7 Shield External USB 3.2 Gen 2 Rugged Storage 2TB".into();
    let mut font = FontCache::new(16.0);
    let rows = crate::screens::summary_cards(&s).remove(0).2;
    let one = crate::screens::summary_group_height(&mut font, 480, &[("Model", "Short".to_string())]);
    let long = crate::screens::summary_group_height(&mut font, 480, &rows);
    assert!(long > one + 20 * 2 - 40, "the long model takes more lines ({long} vs {one})");
    let l = labels(&s, 1920, 1080);
    // wrapped, so no single drawn label is the whole value, but together the words are all there
    let joined = l.join(" ");
    assert!(joined.contains("Samsung Portable Solid State Drive") && joined.contains("Rugged Storage 2TB"), "{l:?}");
}

#[test]
fn bl4469_one_commit_point_says_erase_and_install_and_the_disk_screen_only_continues() {
    let mut s = state();
    s.disks[0].detected_oses = vec![crate::state::DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p3".into(), size_bytes: 100 << 30 }];
    s.step = Step::DiskSelect;
    assert_eq!(primary_label(&s), "Continue", "the disk screen with a system on it continues, it does not erase");
    s.step = Step::ConfirmErase;
    assert_eq!(primary_label(&s), "Erase and install", "the one commit");
    s.step = Step::Summary;
    assert_eq!(primary_label(&s), "Erase and install");
    s.partition_mode = PartitionMode::Alongside;
    assert_eq!(primary_label(&s), "Resize and install");
    s.step = Step::ConfirmErase;
    assert_eq!(primary_label(&s), "Resize and install");
    // no other step says Erase
    for step in [Step::Intro, Step::Welcome, Step::Timezone, Step::Network, Step::UserSetup, Step::PartitionMode, Step::LuksPassphrase, Step::Progress, Step::Done] {
        s.step = step;
        assert!(!primary_label(&s).to_lowercase().contains("erase"), "{step:?} says {}", primary_label(&s));
    }
    // the confirmation names the whole disk and the consequence
    let mut c = state();
    c.step = Step::ConfirmErase;
    let l = labels(&c, 1920, 1080);
    assert!(l.iter().any(|x| x.contains("/dev/nvme0n1") && x.contains("Samsung SSD 980 PRO 1TB") && x.contains("cannot be undone")), "{l:?}");
    assert!(!l.iter().any(|x| x == "Erase disk and install"), "the old second wording is gone");
}

#[test]
fn bl4469_a_dry_runs_done_screen_never_says_the_system_was_installed() {
    let mut s = state();
    s.step = Step::Done;
    s.dry_run = true;
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x == "Dry run complete"), "{l:?}");
    assert!(!l.iter().any(|x| x.contains("is installed")), "a dry run does not claim an installation: {l:?}");
    assert_eq!(primary_label(&s), "Close");
    // the button closes the installer, it restarts nothing
    assert_eq!(s.apply_hit(interact::Hit::Reboot), interact::Outcome::Changed);
    assert!(s.quit_requested, "it asks the event loop to close");
    // a real installation still says so and restarts
    let mut r = state();
    r.dry_run = false;
    r.step = Step::Done;
    assert_eq!(primary_label(&r), "Restart now");
    let l = labels(&r, 1920, 1080);
    assert!(l.iter().any(|x| x == "Sankasi OS is installed" || x.contains("is installed")), "{l:?}");
}
