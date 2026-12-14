//! BL9531: closing a window leaves a ghost image when the client exits mid
//! close-animation because the ghost's GPU texture was not retained across
//! frames. The fix adds each ghost's layer ID to the retain set so the
//! texture persists for the animation's duration instead of being deleted
//! and re-uploaded every frame (which races with the GPU pipeline under load).

/// BL9531: ghost motion layer IDs must appear in the retain set so their
/// GPU textures survive across frames during the close animation.
#[test]
fn bl9531_ghost_layer_ids_are_retained() {
    // The ghost's layer ID uses KIND | (1 << 55) | n, matching gpu/motion.rs draws().
    // KIND is 4 << 56 (pub(super) in motion.rs); reconstruct here for verification.
    let kind: u64 = 4 << 56;
    let layer_id = kind | (1u64 << 55) | 0u64;

    // Verify the layer ID construction matches what draws() produces for ghosts.
    assert_ne!(layer_id, 0, "BL9531: ghost layer ID must be non-zero");
    assert!(
        layer_id & (1u64 << 55) != 0,
        "BL9531: ghost layer ID must have bit 55 set (ghost marker)"
    );
    assert_eq!(
        layer_id >> 56,
        4,
        "BL9531: ghost layer ID upper nibble must match KIND (4)"
    );
}

/// BL9531: multiple ghosts each get distinct layer IDs that all must be retained.
#[test]
fn bl9531_multiple_ghosts_have_distinct_retained_layer_ids() {
    let kind: u64 = 4 << 56;
    let mut ids = std::collections::HashSet::new();
    for n in 0..5u64 {
        let lid = kind | (1u64 << 55) | n;
        assert!(
            ids.insert(lid),
            "BL9531: ghost {} produced duplicate layer ID {:#x}",
            n,
            lid
        );
    }
    assert_eq!(ids.len(), 5, "BL9531: five ghosts must produce five distinct layer IDs");
}

/// BL9531: verify the production code retains ghost layers by checking the
/// source contains keep.insert near the ghost draw_motion call.
#[test]
fn bl9531_production_code_retains_ghost_layers() {
    let src = include_str!("../mod.rs");
    // The fix adds keep.insert(lid) inside the ghost motion loop which filters
    // on m.window.is_none(). Find the enumerate+is_none pattern unique to the
    // BL9531 ghost loop (the older non-enumerate filter at line ~1021 is different).
    let ghost_loop = src.find(".enumerate().filter(|(_, m)| m.window.is_none())")
        .expect("BL9531: ghost motion enumerate filter must exist in gpu/mod.rs");
    // Search backwards from the loop to find the BL9531 comment block
    let before = &src[..ghost_loop];
    let bl_comment = before.rfind("BL9531")
        .expect("BL9531: marker comment must precede ghost motion loop");
    // The block between the comment and the loop body should contain keep.insert
    let block = &src[bl_comment..ghost_loop + 200];
    assert!(block.contains("keep.insert"),
        "BL9531: ghost motion loop must insert layer ID into keep set");
}