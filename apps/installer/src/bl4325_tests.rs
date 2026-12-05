//! BL4325: the step counter never goes backwards, and the network question is asked once.
use crate::state::{InstallerState, Step};

#[test]
fn bl4325_the_flow_never_goes_backwards_and_has_eight_screens() {
    // BL4328: the screens a person walks through, in order, from a fresh start to the installation
    let mut s = InstallerState::new(true);
    s.disks = vec![crate::state::DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 32 << 30, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }];
    s.selected_disk = Some(0);
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    s.user.keyboard_layout = "us".into();
    let mut seen = vec![s.step];
    for _ in 0..12 {
        if s.step == Step::Progress { break; }
        if s.step == Step::ConfirmErase { s.erase_confirmation = "ERASE".into(); }
        if s.step == Step::Network { s.offline = true; }
        assert!(s.advance(), "stuck at {:?}: {:?}", s.step, s.error_message);
        seen.push(s.step);
    }
    assert_eq!(seen, vec![Step::Intro, Step::Welcome, Step::Timezone, Step::Network, Step::UserSetup, Step::DiskSelect, Step::ConfirmErase, Step::Progress], "BL4457: the time zone follows the language; no Privacy, Keyboard, late Network or Summary screen");
    let mut last = 0;
    for st in &seen {
        let i = crate::look::progress_index(*st);
        assert!(i >= last, "{st:?} is a step back");
        last = i;
    }
}
