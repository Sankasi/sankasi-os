//! BL3922: user menu design — avatar rim radius and identity/command group gap.

use crate::popover_data as pd;

/// BL3922: USER_GROUP_GAP is space.2 (8 px) between identity and command groups.
#[test]
fn bl3922_user_group_gap_is_space_2() {
    assert_eq!(pd::USER_GROUP_GAP, 8.0, "BL3922: USER_GROUP_GAP must be 8.0 (space.2)");
}

/// BL3922: RADIUS_MD is 10 px, matching the popover enclosure radius.
#[test]
fn bl3922_radius_md_is_10() {
    assert_eq!(sankasi_toolkit::anim::RADIUS_MD, 10, "BL3922: RADIUS_MD must be 10 px");
}