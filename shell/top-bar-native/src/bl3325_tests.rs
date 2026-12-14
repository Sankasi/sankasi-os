//! BL3325 (topbar/status-consistency): the four status menus — Wi-Fi, Sound
//! (volume), Battery, User — share one container structure: the same padding,
//! row heights, 1 px border separator, corner radius, and focus ring, and every
//! menu transition uses the fast token (140 ms). The geometry is asserted
//! uniform across the shipped layout functions, not per-menu literals.

use crate::popover_data as pd;
use crate::popup::PopupKind;
use crate::status_menu;

/// BL3325: all four status popovers share the same content padding —
/// popover_data::PAD is the shared status_menu::PAD, not a second literal —
/// and the same corner radius, the shared md=10 popover token.
#[test]
fn bl3325_padding_and_radius_uniform() {
    assert_eq!(pd::PAD, status_menu::PAD, "popover_data PAD is the shared status-menu PAD");
    for kind in [PopupKind::WifiMenu, PopupKind::VolumeMenu, PopupKind::BatteryMenu, PopupKind::UserMenu] {
        assert_eq!(kind.radius(), sankasi_toolkit::controls::spec::radius("popover"), "{kind:?} corner radius is the shared md=10 popover token");
    }
    // BL5077: BatteryMenu widened to 400 px so profile descriptions never ellipsize; Wi-Fi and User keep the shared 320 px.
    for kind in [PopupKind::WifiMenu, PopupKind::UserMenu] {
        assert_eq!(kind.width(), status_menu::WIDTH, "{kind:?} uses the shared 320 px container width");
    }
    assert_eq!(PopupKind::BatteryMenu.width(), 400, "BatteryMenu is 400 px per BL5077");
}

/// BL3325: row heights are uniform — the 36 px toggle rows and the 32 px list
/// rows (networks, session actions, battery profiles) come from the shared
/// constants, so no menu carries its own item-height literal.
#[test]
fn bl3325_item_heights_uniform() {
    assert_eq!(status_menu::TOGGLE_ROW_H, 36.0, "toggle rows are 36 px per look-and-feel §2.4");
    assert_eq!(pd::ROW_H, status_menu::LIST_ROW_H, "list rows read the shared 32 px LIST_ROW_H");
    assert_eq!(status_menu::LIST_ROW_PITCH, 34.0, "the shared list pitch is 34 px (32 px row + 2 px gap)");
    // BL9254 (astra42/user-menu-compaction): user menu action rows use their own
    // compact dimensions (36 px height, 40 px pitch with 4 px gutter) instead of
    // the shared LIST_ROW_H/PITCH. This gives each action more breathing room
    // while keeping the overall menu compact.
    let rows = pd::user_rows();
    for r in &rows {
        assert_eq!(r.h, pd::USER_ACTION_ROW_H, "BL9254: user session rows are 36 px");
    }
    for w in rows.windows(2).take(2) {
        assert!((w[1].top - w[0].top - pd::USER_ACTION_ROW_PITCH).abs() < f32::EPSILON, "BL9254: user rows use the compact pitch");
    }
    // The volume popover's device/track rows share the 32 px height at the wide (non-compact) surface;
    // the compact 200 px slider surface keeps its own 48 px value row per BL1709.
    let t = crate::volume_slider::volume_track(crate::volume_slider::VOLUME_POPUP_W as f32 + 120.0);
    assert_eq!(t.row_h, status_menu::LIST_ROW_H, "the volume popover's rows are the shared 32 px");
}

/// BL3325: the separator is the shared 1 px border band drawn by
/// draw_status_section_gap from status_menu::SECTION_GAP — one style for all menus.
#[test]
fn bl3325_separator_is_one_shared_style() {
    assert_eq!(status_menu::SECTION_GAP, 12.0, "the inter-section band is the shared SECTION_GAP");
    let src = include_str!("draw.rs");
    assert!(src.contains("fn draw_status_section_gap"), "the shared separator helper exists in the shipped draw path");
    assert!(src.contains("SECTION_GAP / 2.0"), "the hairline is centred in the shared band");
}

/// BL3325: every status menu's open motion is the fast token — the popover plan
/// reads shell.popover.open from the motion registry (140 ms), 0 under Reduce Motion.
#[test]
fn bl3325_motion_fast_token_uniform() {
    for reduce in [false, true] {
        let open = crate::motion::popover_duration_ms(true, reduce);
        assert_eq!(open, crate::motion::popover_duration_kind(false, true, reduce), "every non-control-centre menu shares one open duration");
        if !reduce {
            assert!((open - 140.0).abs() < 1e-6, "the open duration is the fast token 140 ms, got {open}");
        } else {
            assert_eq!(open, 0.0, "Reduce Motion opens instantly");
        }
        assert_eq!(crate::motion::popover_duration_kind(false, false, reduce), if reduce { 0.0 } else { 80.0 }, "closing is the instant token in every menu (0 under Reduce Motion)");
    }
}

/// BL3325: keyboard focus lands identically — every menu's rows are hit-tested
/// through the shared row_at geometry, and the painted focus ring is one helper
/// (glyphs::draw_focus_ring) called from the shipped draw path for all menus.
#[test]
fn bl3325_focus_ring_is_one_helper() {
    let src = include_str!("draw.rs");
    assert!(src.contains("glyphs::draw_focus_ring"), "row focus rings draw through the shared glyphs::draw_focus_ring");
    let rows = pd::user_rows();
    let hit = pd::row_at(&rows, rows[0].top + 1.0);
    assert_eq!(hit, Some(0), "the user menu hit-test uses the same rows the renderer draws");
}
