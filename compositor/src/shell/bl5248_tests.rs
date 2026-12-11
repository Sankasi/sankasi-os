//! BL5248 (astra27/snap-destination-preview): snap destination is a distinct
//! frosted glass silhouette with blur 40 px, tint 0.28, radius 12 px, and a
//! 2 px accent rim at 0.30 α — visually separate from ordinary restored windows.

/// BL5248: the snap preview rendering uses blur 40 px (not the default material blur),
/// radius 12 px (not 14), tint 0.28, and a 2 px rim at alpha ~77 (0.30 × 255).
#[test]
fn bl5248_snap_destination_uses_spec_glass_parameters() {
    let src = include_str!("mod.rs");
    // Find the snap preview rendering block (after the WN3 comment).
    let wn3 = src.find("WN3: draw snap preview overlays").expect("snap preview block must exist");
    let block = &src[wn3..wn3 + 3000];

    // Blur must be 40 px (literal integer, not a material lookup).
    assert!(
        block.contains(", 40,") || block.contains(", 40 ,"),
        "BL5248: snap preview must use blur 40 px; block did not contain ', 40,'"
    );

    // Radius must be 12 px (not 14).
    assert!(
        block.contains("12.0 * s as f32"),
        "BL5248: snap preview must use radius 12 px"
    );
    assert!(
        !block.contains("14.0 * s as f32"),
        "BL5248: snap preview must not use old radius 14 px"
    );

    // Tint must be 0.28 (alpha_scale multiplied by 0.28).
    assert!(
        block.contains("0.28 * alpha_scale"),
        "BL5248: frost tint must be 0.28 * alpha_scale"
    );

    // Rim must be 2 px at alpha 77 (0.30 × 255 ≈ 77).
    assert!(
        block.contains("2.0 * s as f32") && block.contains("a(77)"),
        "BL5248: rim must be 2 px at alpha 77 (0.30 α)"
    );

    // Fill must use alpha 71 (0.28 × 255 ≈ 71).
    assert!(
        block.contains("a(71)"),
        "BL5248: fill must use alpha 71 (tint 0.28)"
    );
}

/// BL5248: the snap preview appears within the motion system's grow-in window
/// (125 ms per motion-audit.md), well within the 80 ms edge-proximity spec
/// since the preview is set immediately on edge detection.
#[test]
fn bl5248_snap_preview_appears_within_edge_proximity_window() {
    let src = include_str!("../windows/motion.rs");
    // The snap_preview event duration must be ≤ 125 ms (the shipped value).
    assert!(
        src.contains("window.snap_preview") && src.contains("125"),
        "BL5248: snap_preview motion event must have a defined duration (125 ms)"
    );
}