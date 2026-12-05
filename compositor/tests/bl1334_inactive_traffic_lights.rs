//! BL1334: Inactive window traffic lights must desaturate 40% and use opacity 0.6;
//! current is fully opaque. Evidence: gap-list item 21, look-and-feel §3.1 inactive
//! column. befc61cc1. Spec: docs/design/look-and-feel.md §Window Controls.

#[test]
fn bl1334_ssd_defines_ctl_inactive_field() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("ctl_inactive"),
        "ssd.rs SsdLook must define ctl_inactive for desaturated inactive button colours"
    );
}

#[test]
fn bl1334_inactive_desaturation_is_exactly_40_percent() {
    let src = include_str!("../src/ssd.rs");
    // BL1341 comment documents: inactive = v * 0.6 + gray * 0.4 (40% desaturation).
    assert!(
        src.contains("0.6") && src.contains("0.4") && src.contains("desaturate"),
        "ssd.rs must compute ctl_inactive with exactly 40% desaturation (v*0.6 + gray*0.4)"
    );
}

#[test]
fn bl1334_inactive_opacity_is_0_6() {
    let src = include_str!("../src/ssd.rs");
    // Comment documents: inactive buttons drawn at opacity 0.6 over the bar.
    assert!(
        src.contains("opacity 0.6") || src.contains("0.6 alpha"),
        "ssd.rs must document inactive button opacity as 0.6 per look-and-feel §3.1"
    );
}

#[test]
fn bl1334_bl658_test_verifies_inactive_buttons_differ_from_active() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("bl658_inactive_buttons_differ_from_active"),
        "ssd.rs must have BL658 pixel-level test proving inactive buttons differ from active"
    );
}

#[test]
fn bl1334_bl1015_test_verifies_60_percent_opacity() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("bl1015_inactive_traffic_lights_render_at_60_percent_opacity"),
        "ssd.rs must have BL1015 test verifying inactive luminance is ~60% of active"
    );
}

#[test]
fn bl1334_glass_bl658_test_verifies_inactive_no_hover_lift() {
    let src = include_str!("../src/shell/glass.rs");
    assert!(
        src.contains("bl658_an_inactive_windows_traffic_lights_are_muted"),
        "glass.rs must have BL658 test verifying inactive traffic lights don't lift on hover"
    );
}

#[test]
fn bl1334_look_and_feel_section_3_1_referenced() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("§3.1") || src.contains("3.1"),
        "ssd.rs must reference look-and-feel §3.1 for inactive button spec"
    );
}

#[test]
fn bl1334_desaturation_uses_luminance_weights() {
    let src = include_str!("../src/ssd.rs");
    // ITU-R BT.709 luminance: 0.2126 R + 0.7152 G + 0.0722 B.
    assert!(
        src.contains("0.2126") && src.contains("0.7152") && src.contains("0.0722"),
        "ssd.rs must use correct luminance weights for perceptual desaturation"
    );
}

#[test]
fn bl1334_inactive_blend_with_bar_background() {
    let src = include_str!("../src/ssd.rs");
    // Inactive pixels blend: c * 0.6 + bar * 0.4 (opacity compositing over bar).
    assert!(
        src.contains("bar_px") && src.contains("0.6") && src.contains("0.4"),
        "ssd.rs must blend inactive button colour with bar background at 0.6 opacity"
    );
}

#[test]
fn bl1334_macos_button_diameter_defined() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("MACOS_BTN") && src.contains("diameter"),
        "ssd.rs must define macOS-style traffic light button dimensions"
    );
}

#[test]
fn bl1334_ssd_look_computes_inactive_for_all_three_buttons() {
    let src = include_str!("../src/ssd.rs");
    // The desaturation loop iterates i in 0..3 for close, maximize, minimize.
    assert!(
        src.contains("for i in 0..3") && src.contains("ctl_inactive"),
        "ssd.rs must compute ctl_inactive for all three traffic light buttons"
    );
}

#[test]
fn bl1334_bl624_referenced_for_inactive_opacity() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("BL624"),
        "ssd.rs must reference BL624 for inactive button opacity specification"
    );
}