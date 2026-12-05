//! BL1588: the live Sound pane gets its microphone capability only when the platform can grant it; without it the
//! microphone volume control is dead and carries the reason, and the pane still loads.
use crate::host::capability::{self, ControlState};
use crate::panels::hits::{self, Act};
use crate::pane_clicks::open;
use crate::sound::{install_fake, remove_fake, FakePipeWire};

#[test]
fn bl1588_sound_pane_microphone_control_follows_the_granted_capability() {
    install_fake(FakePipeWire::new());
    // granted: the slider is a registered control
    capability::set_grantable_for_test(None);
    let _s = open("Sound");
    assert!(hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })), "granted: microphone slider is live");
    // not grantable: the pane still opens and draws, but the microphone slider registers no control
    capability::set_grantable_for_test(Some(&[]));
    let s = open("Sound");
    assert_eq!(s.panel_labels()[s.active_panel_index()], "Sound", "the pane loads without the capability");
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })), "withheld: microphone slider is dead");
    assert!(hits::all().iter().any(|h| matches!(h.act, Act::SoundDevice(_)) || matches!(h.act, Act::Mute)),
        "the rest of the pane keeps working");
    match capability::control_state("sound", "microphone.read") {
        ControlState::Disabled { reason } => assert_eq!(reason, "Needs microphone access, which has not been granted to this pane"),
        other => panic!("{other:?}"),
    }
    capability::set_grantable_for_test(None);
    remove_fake();
}
