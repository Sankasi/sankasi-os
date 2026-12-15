//! BL9770: the speaker came back MUTED after installs on PC5. The volume and mute keys' handlers run `wpctl` against the
//! session's PipeWire; their reads were stubbed in test builds but their writes were not, so a `cargo test` run on the
//! owner's machine changed the owner's real speaker (one run of the BL2646 test left it at 95 % and muted). Test builds
//! now record the commands instead of running them.
use super::*;
use crate::state::{CompositorState, OutputConfig};

fn calls() -> Vec<String> {
    WPCTL_CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

#[test]
fn bl9770_volume_and_mute_keys_in_tests_never_reach_the_real_sink() {
    let seat = InputSeat::new_test(1280, 720);
    let mut state = CompositorState::new(OutputConfig { physical_size: (1280, 720), scale: 1.0, ..Default::default() });
    state.volume_osd = Some(crate::state::VolumeOsd { at: std::time::Instant::now(), volume: 50, muted: false, drawn: false });
    let _ = calls();
    seat.handle_volume_key(113, &mut state);
    seat.handle_volume_key(115, &mut state);
    seat.handle_mic_mute_key(&mut state);
    assert_eq!(
        calls(),
        vec![
            "set-mute @DEFAULT_AUDIO_SINK@ toggle".to_string(),
            "set-volume @DEFAULT_AUDIO_SINK@ 55%".to_string(),
            "set-mute @DEFAULT_AUDIO_SOURCE@ toggle".to_string(),
        ],
        "the keys still ask for the same changes, recorded instead of run"
    );
}
