// SPDX-License-Identifier: Apache-2.0
//! Multi-monitor layout end-to-end tests for the compositor.
//!
//! Validates that OutputManager correctly arranges multiple outputs under
//! all three layout strategies (horizontal stack, vertical stack, mirror),
//! handles hotplug add/remove with primary promotion, resolves pointer
//! coordinates to the correct output, computes total bounds, and renders
//! distinct content per output via virtual output framebuffers.
//!
//! These are headless unit + rendered shot tests — no physical display needed.

use sankasi_compositor::output::virtual_output::{VirtualOutputConfig, VirtualOutputManager};
use sankasi_compositor::output::{
    LayoutStrategy, Mode, OutputId, OutputManager, OutputState, PhysicalProperties,
};

fn make_output(name: &str, w: u32, h: u32) -> OutputState {
    OutputState::new(
        OutputId(name.to_string()),
        name.to_string(),
        Mode::new(w, h, 60),
        PhysicalProperties::default(),
    )
}

// ── Horizontal stack layout ──────────────────────────────────────────

#[test]
fn horizontal_stack_two_outputs_positioned_left_to_right() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("HDMI-1", 2560, 1440));

    let dp = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
    let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();

    assert_eq!(dp.position, (0, 0), "primary output at origin");
    assert_eq!(hdmi.position, (1920, 0), "second output right of primary");
}

#[test]
fn horizontal_stack_three_outputs_cumulative_positions() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));
    mgr.add_output(make_output("C", 1280, 720));

    let a = mgr.outputs.get(&OutputId("A".into())).unwrap();
    let b = mgr.outputs.get(&OutputId("B".into())).unwrap();
    let c = mgr.outputs.get(&OutputId("C".into())).unwrap();

    assert_eq!(a.position, (0, 0));
    assert_eq!(b.position, (1920, 0));
    assert_eq!(c.position, (1920 + 2560, 0));
}

#[test]
fn horizontal_stack_total_bounds_covers_all_outputs() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));

    let (x, y, w, h) = mgr.total_bounds();
    assert_eq!(x, 0);
    assert_eq!(y, 0);
    assert_eq!(w, 1920 + 2560);
    assert_eq!(h, 1440); // max height
}

// ── Vertical stack layout ────────────────────────────────────────────

#[test]
fn vertical_stack_positions_outputs_top_to_bottom() {
    let mut mgr = OutputManager::new();
    mgr.strategy = LayoutStrategy::VerticalStack;
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("HDMI-1", 2560, 1440));
    mgr.relayout();

    let dp = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
    let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();

    assert_eq!(dp.position, (0, 0));
    assert_eq!(hdmi.position, (0, 1080), "second output below primary");
}

#[test]
fn vertical_stack_total_bounds() {
    let mut mgr = OutputManager::new();
    mgr.strategy = LayoutStrategy::VerticalStack;
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));
    mgr.relayout();

    let (x, y, w, h) = mgr.total_bounds();
    assert_eq!(x, 0);
    assert_eq!(y, 0);
    assert_eq!(w, 2560); // max width
    assert_eq!(h, 1080 + 1440);
}

// ── Mirror layout ────────────────────────────────────────────────────

#[test]
fn mirror_layout_all_outputs_at_origin() {
    let mut mgr = OutputManager::new();
    mgr.strategy = LayoutStrategy::Mirror;
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("HDMI-1", 2560, 1440));
    mgr.relayout();

    let dp = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
    let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();

    assert_eq!(dp.position, (0, 0));
    assert_eq!(hdmi.position, (0, 0), "mirror: all outputs share origin");
}

// ── Hotplug: add and remove ──────────────────────────────────────────

#[test]
fn add_third_output_extends_horizontal_layout() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));

    // Add third output — relayout should place it after B
    mgr.add_output(make_output("C", 1280, 720));

    let c = mgr.outputs.get(&OutputId("C".into())).unwrap();
    assert_eq!(c.position, (1920 + 2560, 0));
}

#[test]
fn remove_primary_promotes_next_output() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("HDMI-1", 2560, 1440));

    assert!(mgr.primary().unwrap().primary);
    assert_eq!(mgr.primary().unwrap().name, "DP-1");

    // Remove primary — HDMI-1 should be promoted
    let removed = mgr.remove_output(&OutputId("DP-1".into()));
    assert!(removed.is_some());

    let new_primary = mgr.primary().expect("must have a primary after removal");
    assert_eq!(new_primary.name, "HDMI-1");
    assert!(new_primary.primary);
}

#[test]
fn remove_non_primary_keeps_primary_unchanged() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("HDMI-1", 2560, 1440));

    mgr.remove_output(&OutputId("HDMI-1".into()));

    let primary = mgr.primary().unwrap();
    assert_eq!(primary.name, "DP-1");
    assert!(primary.primary);
}

#[test]
fn remove_last_output_leaves_no_primary() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.remove_output(&OutputId("DP-1".into()));

    assert!(mgr.primary().is_none());
    assert_eq!(mgr.outputs.len(), 0);
}

// ── Pointer-to-output resolution ─────────────────────────────────────

#[test]
fn output_at_resolves_pointer_to_correct_output() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("LEFT", 1920, 1080));
    mgr.add_output(make_output("RIGHT", 2560, 1440));

    // Point inside LEFT output
    let left = mgr.output_at(100, 100).expect("should find LEFT output");
    assert_eq!(left.name, "LEFT");

    // Point inside RIGHT output (starts at x=1920)
    let right = mgr.output_at(2000, 500).expect("should find RIGHT output");
    assert_eq!(right.name, "RIGHT");

    // Point outside all outputs
    assert!(mgr.output_at(5000, 5000).is_none());
}

#[test]
fn output_at_boundary_between_two_outputs() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));

    // Exactly at x=1920 should be in B (A covers [0, 1920))
    let at_boundary = mgr.output_at(1920, 0).expect("boundary belongs to B");
    assert_eq!(at_boundary.name, "B");

    // Last pixel of A
    let last_a = mgr.output_at(1919, 0).expect("last pixel of A");
    assert_eq!(last_a.name, "A");
}

// ── Scale-aware logical dimensions ───────────────────────────────────

#[test]
fn scaled_output_logical_dimensions_affect_layout() {
    let mut mgr = OutputManager::new();
    let mut dp = make_output("DP-1", 3840, 2160);
    dp.set_scale(2.0); // 4K at 2× → 1920 logical width
    mgr.add_output(dp);
    mgr.add_output(make_output("HDMI-1", 1920, 1080));

    let dp_info = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
    assert_eq!(dp_info.logical_width(), 1920, "4K at 2× = 1920 logical");
    assert_eq!(dp_info.logical_height(), 1080);

    let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
    assert_eq!(
        hdmi.position,
        (1920, 0),
        "HDMI placed after DP's logical width"
    );
}

// ── Strategy switching triggers relayout ─────────────────────────────

#[test]
fn switching_strategy_relayouts_all_outputs() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("A", 1920, 1080));
    mgr.add_output(make_output("B", 2560, 1440));

    // Default is horizontal
    assert_eq!(
        mgr.outputs.get(&OutputId("B".into())).unwrap().position,
        (1920, 0)
    );

    // Switch to vertical
    mgr.strategy = LayoutStrategy::VerticalStack;
    mgr.relayout();
    assert_eq!(
        mgr.outputs.get(&OutputId("B".into())).unwrap().position,
        (0, 1080)
    );

    // Switch to mirror
    mgr.strategy = LayoutStrategy::Mirror;
    mgr.relayout();
    assert_eq!(
        mgr.outputs.get(&OutputId("B".into())).unwrap().position,
        (0, 0)
    );
}

// ── Virtual output rendered shot: distinct content per output ────────

#[test]
fn virtual_outputs_render_distinct_framebuffers() {
    let mut vmm = VirtualOutputManager::new();

    let out1 = vmm.create(VirtualOutputConfig::new(1920, 1080, 1.0).with_name("VIRT-1"));
    let out2 = vmm.create(VirtualOutputConfig::new(2560, 1440, 1.0).with_name("VIRT-2"));

    assert_eq!(vmm.count(), 2);
    assert_ne!(out1.id, out2.id, "virtual outputs must have unique IDs");

    // Write distinct pixel data to each output's framebuffer
    let fb1 = vec![0xAA_u8; 1920 * 1080 * 4];
    let fb2 = vec![0xBB_u8; 2560 * 1440 * 4];
    assert!(vmm.write_framebuffer(&out1.id, &fb1));
    assert!(vmm.write_framebuffer(&out2.id, &fb2));

    // Read back and verify distinctness
    let read1 = vmm
        .screenshot(&out1.id)
        .expect("VIRT-1 framebuffer must exist");
    let read2 = vmm
        .screenshot(&out2.id)
        .expect("VIRT-2 framebuffer must exist");

    assert_ne!(read1, read2, "framebuffers must contain distinct content");
    assert_eq!(read1[0], 0xAA);
    assert_eq!(read2[0], 0xBB);
}

#[test]
fn virtual_output_remove_clears_framebuffer() {
    let mut vmm = VirtualOutputManager::new();
    let out = vmm.create(VirtualOutputConfig::new(1920, 1080, 1.0));

    let fb = vec![0xFF_u8; 1920 * 1080 * 4];
    vmm.write_framebuffer(&out.id, &fb);
    assert!(vmm.screenshot(&out.id).is_some());

    vmm.remove(&out.id);
    assert!(
        vmm.screenshot(&out.id).is_none(),
        "framebuffer cleared after remove"
    );
    assert_eq!(vmm.count(), 0);
}

// ── Empty manager edge cases ─────────────────────────────────────────

#[test]
fn empty_manager_has_no_primary_and_zero_bounds() {
    let mgr = OutputManager::new();
    assert!(mgr.primary().is_none());
    assert_eq!(mgr.total_bounds(), (0, 0, 0, 0));
    assert!(mgr.output_at(0, 0).is_none());
}

#[test]
fn single_output_is_primary_and_at_origin() {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("ONLY", 1920, 1080));

    let p = mgr.primary().expect("single output must be primary");
    assert_eq!(p.name, "ONLY");
    assert!(p.primary);
    assert_eq!(p.position, (0, 0));

    let (x, y, w, h) = mgr.total_bounds();
    assert_eq!((x, y, w, h), (0, 0, 1920, 1080));
}
