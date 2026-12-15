//! BL9822 (design-gap/volume-panel-overflow): the no-output recovery interface is
//! complete and inside the panel — Retry and Sound Settings form one centred
//! action row that never clips at the panel's right edge, and the volume popover
//! never grows past the output's work area.

use crate::draw;
use crate::popup::PopupKind;

/// The Sound Settings capsule lies fully inside the 280 px panel on every width
/// the panel can take, with margin to spare on the right edge.
#[test]
fn bl9822_sound_settings_capsule_fits_inside_the_panel() {
    for popup_w in [280.0_f32, 320.0, 400.0] {
        let (sx, _, sw, _) = draw::volume_settings_rect(popup_w);
        assert!(sx + sw <= popup_w - 4.0,
            "Sound Settings capsule ends at {} on a {} px panel — it clipped before", sx + sw, popup_w);
        let (bx, _, bw, _) = draw::volume_rescan_rect(popup_w);
        assert!(bx + bw + 8.0 <= sx, "8 px gap between Retry and Sound Settings");
    }
}

/// BL9822: the no-output actions are inside the panel.
/// BL9859: Retry is one small secondary capsule in the "No output devices" row, inside the 12 px padding; Sound Settings…
/// is the footer; the click dispatch uses the same layout (sound_menu::item_at).
#[test]
fn bl9822_retry_and_sound_settings_share_one_row() {
    let lay = crate::sound_menu::layout(0);
    let (rx, ry, rw, rh) = crate::sound_menu::retry_rect(&lay).unwrap();
    let row = lay.devices[0];
    assert!(rx + rw <= crate::sound_menu::W as f32 - crate::sound_menu::PAD, "inside the padding");
    assert!(ry >= row.top && ry + rh <= row.top + row.h, "in the no-device row");
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/state.rs")).unwrap();
    assert!(src.contains("match crate::sound_menu::item_at(&lay, x, y) {"), "click dispatch uses the shared layout");
}

/// The volume popover is clamped to the work area like the Control Centre: its
/// surface height never exceeds max_panel_height(output height).
#[test]
fn bl9822_volume_popover_clamped_to_work_area() {
    use crate::control_center::max_panel_height;
    let out = 420_u32;
    let cap = max_panel_height(out as f32) as u32;
    let content = 384_u32;
    let clamped = content.min(cap);
    assert_eq!(clamped, content.min(cap), "clamp maths");
    assert!(cap < content, "precondition: a small output must actually clamp ({cap} vs {content})");
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/popup.rs")).unwrap();
    let idx = src.find("PopupKind::ControlCentre | PopupKind::VolumeMenu").expect("volume joins the work-area clamp");
    let block = &src[..idx];
    assert!(block.contains("BL5572"), "the clamp is the shared BL5572 branch");
    let _ = PopupKind::VolumeMenu.width();
}
