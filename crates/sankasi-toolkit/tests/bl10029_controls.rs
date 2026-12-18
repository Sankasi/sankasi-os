use sankasi_toolkit::controls::{self, CHECKBOX};

#[test]
fn bl10029_macos_control_geometry_is_shared() {
    assert_eq!(CHECKBOX, 14);
    assert_eq!(controls::spec::radius("check"), 3.5);
    assert_eq!(controls::spec::radius("button"), 6.0);
    assert_eq!(controls::spec::control_height("default"), 32.0);
}

#[test]
fn bl10029_files_view_switcher_uses_shared_segmented_widget() {
    let src = include_str!("../../../apps/files/src/toolbar.rs");
    assert!(src.contains("draw_macos_segmented"));
    assert!(src.contains("if false && l.modes.1 > 0"), "legacy Files segmented painter is disabled");
}
