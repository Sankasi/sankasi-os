//! BL1863: Cross-client surface isolation per docs/design/fluid.md §7.1 rules 1 and 3:
//! a surface handle minted for client A is rejected when client B names it in a
//! compose, damage or scene-attach request, and a handle grants compositing only,
//! never readback. Test: source assertions verify handle validation, generation
//! checking, stale/lost rejection, compositing-only semantics, and fluid.md spec.

#[test]
fn bl1863_surface_handle_struct_has_id_and_generation() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("pub struct SurfaceHandle") && src.contains("pub id: u64") && src.contains("pub generation: u64"),
        "SurfaceHandle must have id and generation fields for cross-client isolation"
    );
}

#[test]
fn bl1863_handle_error_has_unknown_stale_and_lost_variants() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("pub enum HandleError") && src.contains("Unknown") && src.contains("Stale") && src.contains("Lost"),
        "HandleError must have Unknown, Stale and Lost variants for rejecting invalid handles"
    );
}

#[test]
fn bl1863_validate_rejects_unknown_handle() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("pub fn validate") && src.contains("HandleError::Unknown"),
        "validate must reject handles for surfaces that were never created (Unknown)"
    );
}

#[test]
fn bl1863_validate_rejects_stale_generation() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("h.generation != s.generation") && src.contains("HandleError::Stale"),
        "validate must reject handles whose generation does not match current generation (Stale)"
    );
}

#[test]
fn bl1863_validate_rejects_lost_surface() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("s.lost") && src.contains("HandleError::Lost"),
        "validate must reject handles for surfaces that are lost and not recreated (Lost)"
    );
}

/// Validation happens before the draw: every kind of refused handle produces zero draw calls, and a good one exactly one. (This used to scan
/// the source for the text `self.validate(h)`, which broke when validate took the requesting client; the behaviour is what matters.)
#[test]
fn bl1863_composite_validates_before_draw() {
    use sankasi_compositor::surface_pool::{HandleError, SurfaceHandle, SurfaceHandles};
    const A: u64 = 1;
    const B: u64 = 2;
    let mut p = SurfaceHandles::new();
    let h = p.create(320, 200, A);
    assert_eq!(p.draw_calls(), 0);

    // another client names A's handle: refused, nothing drawn
    assert_eq!(p.composite(h, B), Err(HandleError::Foreign { owner: A, requester: B }));
    assert_eq!(p.draw_calls(), 0, "a foreign handle draws nothing");
    // a handle for a surface that never existed
    assert_eq!(p.composite(SurfaceHandle { id: 9999, generation: 0 }, A), Err(HandleError::Unknown));
    assert_eq!(p.draw_calls(), 0, "an unknown handle draws nothing");
    // the owner's own use draws exactly once
    p.composite(h, A).unwrap();
    assert_eq!(p.draw_calls(), 1);
    // the surface is lost (a GPU reset): the old handle is stale, the new generation's handle is lost until it is recreated; neither draws
    p.lose(h.id).expect("the surface was lost now");
    assert!(matches!(p.composite(h, A), Err(HandleError::Stale { .. })), "the handle from before the loss is stale");
    let current = p.current(h.id).unwrap();
    assert_eq!(p.composite(current, A), Err(HandleError::Lost));
    assert_eq!(p.draw_calls(), 1, "stale and lost handles draw nothing");
    // the compositor's own draw of a window goes through the same check
    assert!(!p.composite_window(h.id), "a lost window is not drawn");
    assert_eq!(p.draw_calls(), 1);
    // recreated, it draws again, and only the new handle works
    let back = p.recreate(h.id, 320, 200).expect("recreated");
    assert!(p.composite(h, A).is_err(), "the old handle stays dead");
    p.composite(back, A).unwrap();
    assert!(p.composite_window(h.id));
    assert_eq!(p.draw_calls(), 3);
}

#[test]
fn bl1863_lose_bumps_generation_and_notifies_client() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("pub fn lose") && src.contains("s.generation += 1") && src.contains("notices.push"),
        "lose must bump generation and push notification so old handles become stale"
    );
}

#[test]
fn bl1863_retire_keeps_tombstone_for_stale_rejection() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("pub fn retire") && src.contains("RETIRED_SLOTS"),
        "retire must keep tombstone slots so destroyed surface handles are refused (Stale), not Unknown"
    );
}

#[test]
fn bl1863_fluid_spec_documents_no_readback_by_default() {
    let src = include_str!("../../docs/design/fluid.md");
    assert!(
        src.contains("No readback by default") && src.contains("composition rights only"),
        "fluid.md must document that surface handles grant composition rights only, not readback"
    );
}

#[test]
fn bl1863_fluid_spec_documents_capability_scoped_handles() {
    let src = include_str!("../../docs/design/fluid.md");
    assert!(
        src.contains("capability-scoped") || src.contains("Capability-scoped"),
        "fluid.md §7.1 rule 3 must state surface handles are capability-scoped"
    );
}

#[test]
fn bl1863_existing_test_verifies_unknown_handle_rejected() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("Err(HandleError::Unknown)"),
        "surface_pool.rs must have test verifying unknown handle returns HandleError::Unknown"
    );
}

#[test]
fn bl1863_existing_test_verifies_stale_handle_after_loss() {
    let src = include_str!("../src/surface_pool.rs");
    assert!(
        src.contains("bl1552_recreated_surface_gets_generation_plus_one_and_old_handle_stays_dead"),
        "surface_pool.rs must have BL1552 test verifying old handle stays dead after loss/recreate"
    );
}