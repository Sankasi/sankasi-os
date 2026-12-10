//! BL5027 (slack/installer-type-preselect, P1): the installation-type screen
//! shows Automatic as selected from the start, so Next must advance at once
//! with no click — the visible default is the real model state.

use crate::state::{InstallerState, PartitionMode, Step};

fn disk_fixture(state: &mut InstallerState) {
    state.disks = vec![crate::state::DiskInfo {
        device: "/dev/vda".into(),
        model: "QEMU Target".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        partitions: vec![],
        is_live_system: false,
        detected_oses: vec![],
    }];
    state.selected_disk = Some(0);
}

/// BL5027: the screen's visible default (Automatic) is the model state, and
/// Next advances on the first press with no clicks or key presses.
#[test]
fn bl5027_next_advances_with_the_default_selection_and_no_clicks() {
    let mut state = InstallerState::new(true);
    disk_fixture(&mut state);
    state.step = Step::DiskSelect;

    assert!(state.advance(), "DiskSelect advances to the type screen");
    assert_eq!(state.step, Step::PartitionMode);
    // The default shown on screen (partition_mode == Automatic) is chosen from
    // the start: no error, no second interaction needed.
    assert_eq!(state.partition_mode, PartitionMode::Automatic);
    assert!(state.error_message.is_none(), "the visible default must not produce a refusal");
    assert!(state.advance(), "BL5027: Next advances with the default selection, no clicks first: {:?}", state.error_message);
    assert_eq!(state.step, Step::ConfirmErase);
}

/// BL5027: an explicit choice still wins (BL4736 behaviour preserved).
#[test]
fn bl5027_explicit_choice_is_still_respected() {
    let mut state = InstallerState::new(true);
    disk_fixture(&mut state);
    state.step = Step::PartitionMode;
    state.choose_mode(PartitionMode::Manual);
    assert!(state.advance());
    assert_eq!(state.step, Step::ManualPartition);
}
