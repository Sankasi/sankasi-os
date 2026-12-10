//! BL4742 (loop7/installer-installer-alongside-allocation, the test laptop Intel light): the alongside screen separates the current capacity from the proposed split —
//! the limits say what the kept system holds now, its minimum to keep, and that the two parts always add up to the same capacity, and the after-legend
//! records its numbers so the diagram, the field, the slider and the resulting sizes agree.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;
use crate::partition_screens::*;
use crate::state::{DetectedOs, DiskInfo, PartitionMode, Step};

fn state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/nvme0n1".into(),
        model: "Samsung SSD 980 PRO 1TB".into(),
        size_bytes: 1_000_000_000_000,
        is_removable: false,
        partitions: vec![],
        is_live_system: false,
        detected_oses: vec![DetectedOs { name: "Windows 11".into(), partition: "/dev/nvme0n1p3".into(), size_bytes: 600 * GIB }],
    }];
    s.selected_disk = Some(0);
    s.step = Step::InstallAlongside;
    s.partition_mode = PartitionMode::Alongside;
    s.select_os(0);
    s
}

fn labels(s: &InstallerState, w: u32, h: u32) -> Vec<String> {
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), s);
    let json: serde_json::Value = serde_json::from_str(&crate::interact::dump_json("x", (0., 0.))).unwrap();
    json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
}

/// The limits separate capacity from the split: the kept system's total is named beside its minimum, and the two parts are said to add up to the same total.
#[test]
fn bl4742_limits_name_the_capacity_and_the_sum() {
    let s = state();
    let l = labels(&s, 1920, 1080);
    // 600 GiB partition: keep at least 300 (hi = orig - 8*GIB? no: keep side minimum is orig - hi), total 600.0 GiB on both lines
    let l0 = l.iter().find(|x| x.contains("must keep at least") && x.contains("Windows 11")).expect("kept-system limit");
    assert!(l0.contains("of its 600.0 GiB"), "the kept minimum is stated against the current capacity: {l0}");
    let l1 = l.iter().find(|x| x.contains("Sankasi OS needs at least")).expect("sankasi minimum");
    assert!(l1.contains("both parts total") && l1.contains("600.0"), "the split is said to sum to the whole capacity: {l1}");
}

/// The after-legend records name and size for both parts, so the diagram, the field and the slider agree on the resulting sizes.
#[test]
fn bl4742_after_legend_records_both_parts_with_sizes() {
    let s = state();
    let l = labels(&s, 1920, 1080);
    let take = s.alongside_original_size() - s.alongside_resize_bytes;
    let after = format!("After \u{b7} Windows 11 {}", crate::state::format_gib(s.alongside_resize_bytes));
    let os = format!("Sankasi OS {}", crate::state::format_gib(take));
    assert!(l.iter().any(|x| *x == after), "kept part recorded with its size: {l:?}");
    assert!(l.iter().any(|x| *x == os), "Sankasi part recorded with its size: {l:?}");
    // the field shows the same number the legend gives Sankasi OS
    assert_eq!(s.alongside_size_text, crate::partition_screens::gib_text(take), "field, slider and legend agree");
}

/// The Now line still names the current state — capacity before any split — distinct from the After legend.
#[test]
fn bl4742_now_line_names_current_capacity() {
    let s = state();
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x.starts_with("Now \u{b7}") && x.contains("600.0 GiB")), "current capacity is on screen, separate from the split: {l:?}");
}

/// BL4814: the two-colour bar is explicitly labelled as the proposed layout, so the meaning of the split is not ambiguous with the Now line above it.
#[test]
fn bl4814_bar_is_labelled_as_the_proposed_layout() {
    let s = state();
    let l = labels(&s, 1920, 1080);
    assert!(l.iter().any(|x| x.contains("Proposed layout")), "BL4814: the bar carries an explicit proposed-layout label: {l:?}");
    // the current capacity is still named separately (Now line), distinct from the proposal
    assert!(l.iter().any(|x| x.starts_with("Now \u{b7}")), "BL4814: the current state stays named alongside the proposal: {l:?}");
}
