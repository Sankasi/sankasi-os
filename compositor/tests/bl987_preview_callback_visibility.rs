//! Callback visibility is narrower than a switcher's entire MRU list.
use sankasi_compositor::{
    occlusion,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect,
        SessionLockState, WindowId,
    },
    windows,
};
use std::collections::BTreeSet;

fn desktop() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "preview-small".into(),
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    state.outputs.push(OutputInfo {
        id: OutputId(9879),
        config: OutputConfig {
            name: "preview-wide".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            ..Default::default()
        },
        position: (640, 0),
        active: true,
        primary: false,
    });
    state.display_modes.reduced_motion = true;
    let geometry = Rect {
        x: 100,
        y: 100,
        width: 320,
        height: 240,
    };
    for id in 1..=12 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("Preview {id}"),
            geometry,
            "preview".into(),
        );
        let window = state.windows.get_mut(&WindowId(id)).unwrap();
        window.geometry = geometry;
        window.client_pixels = Some(ClientBufferPixels {
            width: 1,
            height: 1,
            scale: 1,
            pixels: vec![40, 80, 120, 255],
        });
        windows::activate(&mut state, WindowId(id));
    }
    state.motion.active.clear();
    state.retained.entering.clear();
    windows::switcher_step(&mut state, false, false);
    assert_eq!(
        state
            .switcher
            .as_ref()
            .unwrap()
            .order
            .iter()
            .map(|id| id.0)
            .collect::<Vec<_>>(),
        (1..=12).rev().collect::<Vec<_>>()
    );
    state
}
fn blocked(state: &CompositorState) -> BTreeSet<u64> {
    occlusion::compute_callback_occluded(state)
        .into_iter()
        .map(|id| id.0)
        .collect()
}

#[test]
fn callback_visibility_uses_the_union_of_rendered_cards_on_active_extended_outputs() {
    let mut state = desktop();
    // The small output displays two compact cards; the wide output four big cards.
    assert_eq!(occlusion::compute_occluded(&state).len(), 11);
    assert_eq!(blocked(&state), (1..=8).collect());
    state.outputs[1].active = false;
    assert_eq!(
        blocked(&state),
        (1..=10).collect(),
        "an inactive output cannot refresh extra previews"
    );
    state.outputs[1].active = true;
    state.mirrored_outputs.insert("preview-wide".into());
    assert_eq!(
        blocked(&state),
        (1..=10).collect(),
        "a mirrored output repeats the primary's two cards"
    );
    state.mirrored_outputs.clear();
    state.outputs[1].config.scale = 1.5;
    assert_eq!(
        blocked(&state),
        (1..=9).collect(),
        "fractional logical dimensions fit three cards, not four"
    );
}

#[test]
fn scrolling_the_switcher_moves_callback_visibility_without_unculling_desktop_windows() {
    let mut state = desktop();
    for _ in 0..9 {
        windows::switcher_step(&mut state, false, false);
    }
    assert_eq!(state.switcher.as_ref().unwrap().index, 10);
    assert_eq!(
        blocked(&state),
        [1, 6, 7, 8, 9, 10, 11].into_iter().collect()
    );
    assert_eq!(
        occlusion::compute_occluded(&state).len(),
        11,
        "normal desktop coverage stays unchanged"
    );
}

#[test]
fn closing_or_locking_the_switcher_restores_normal_callback_occlusion() {
    let mut state = desktop();
    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(
        occlusion::compute_callback_occluded(&state),
        occlusion::compute_occluded(&state)
    );
    state.session_lock_state = SessionLockState::Unlocked;
    windows::switcher_cancel(&mut state);
    assert_eq!(
        occlusion::compute_callback_occluded(&state),
        occlusion::compute_occluded(&state)
    );
}
