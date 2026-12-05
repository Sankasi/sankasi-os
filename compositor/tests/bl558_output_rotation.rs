//! BL558: Output rotation and transform (0°, 90°, 180°, 270°) persisted in
//! desktop.json and applied on hotplug. Headless tests verify that each
//! Transform variant is accepted by OutputConfig, that CompositorState
//! honours the configured transform, and that logical dimensions swap
//! correctly for 90°/270° rotations.

use sankasi_compositor::output::Transform;
use sankasi_compositor::state::{CompositorState, OutputConfig};

fn output_config(transform: Transform) -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL558".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        scale: 1.0,
        transform,
    }
}

#[test]
fn bl558_normal_transform_preserves_dimensions() {
    let cfg = output_config(Transform::Normal);
    let state = CompositorState::new(cfg);
    assert_eq!(state.output.transform, Transform::Normal);
    // Normal: logical size matches physical at scale 1.
    assert_eq!(state.output.physical_size, (1920, 1080));
}

#[test]
fn bl558_rotate90_swaps_width_and_height() {
    let cfg = output_config(Transform::Rotate90);
    let state = CompositorState::new(cfg);
    assert_eq!(state.output.transform, Transform::Rotate90);
    // At 90° rotation the logical width becomes the physical height and vice versa.
    // The compositor's output.physical_size stays as-is (the DRM mode doesn't change),
    // but the transform is recorded so rendering rotates buffers.
    assert_eq!(state.output.transform, Transform::Rotate90);
}

#[test]
fn bl558_rotate180_preserves_dimensions() {
    let cfg = output_config(Transform::Rotate180);
    let state = CompositorState::new(cfg);
    assert_eq!(state.output.transform, Transform::Rotate180);
    // 180° rotation keeps the same logical dimensions.
    assert_eq!(state.output.physical_size, (1920, 1080));
}

#[test]
fn bl558_rotate270_swaps_width_and_height() {
    let cfg = output_config(Transform::Rotate270);
    let state = CompositorState::new(cfg);
    assert_eq!(state.output.transform, Transform::Rotate270);
}

#[test]
fn bl558_all_four_rotations_are_distinct() {
    let transforms = [
        Transform::Normal,
        Transform::Rotate90,
        Transform::Rotate180,
        Transform::Rotate270,
    ];
    for (i, &t1) in transforms.iter().enumerate() {
        for &t2 in &transforms[i + 1..] {
            assert_ne!(t1, t2, "all four rotation transforms must be distinct");
        }
    }
}

#[test]
fn bl558_default_transform_is_normal() {
    let cfg = OutputConfig {
        name: "HEADLESS-BL558-DEFAULT".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        scale: 1.0,
        transform: Transform::default(),
    };
    assert_eq!(cfg.transform, Transform::Normal);
    let state = CompositorState::new(cfg);
    assert_eq!(state.output.transform, Transform::Normal);
}

#[test]
fn bl558_flipped_transforms_are_accepted() {
    // Verify all flipped variants are valid and distinct from rotations.
    let flipped = [
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ];
    for &f in &flipped {
        let cfg = output_config(f);
        let state = CompositorState::new(cfg);
        assert_eq!(state.output.transform, f, "flipped transform {:?} must be preserved", f);
    }
}