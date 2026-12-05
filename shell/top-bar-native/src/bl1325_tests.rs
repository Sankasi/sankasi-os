//! BL1325 dimensions are derived from the same rectangles used for hit testing.
use crate::{
    popover_data::{self as pd, HUB_PAD},
    popup::PopupKind,
};
#[test]
fn bl1325_full_hub_is_320_logical_and_ends_after_its_last_content_row() {
    assert_eq!(PopupKind::HubMenu.width(), 320);
    for count in [0, 1, 2, 4, 8, 12] {
        let layout = pd::hub_layout(count, 320.);
        assert!(!layout.launch.is_empty() && !layout.system.is_empty());
        let last = layout.system.last().unwrap();
        assert_eq!(
            layout.height,
            last.y + last.h + HUB_PAD,
            "one bottom padding after actual content"
        );
        assert_eq!(
            PopupKind::HubMenu.height() as f32,
            layout.height,
            "no independent fixed surface tail"
        );
        assert!(
            layout.plus.y + layout.plus.h < layout.divider_1_y
                && layout.divider_1_y < layout.launch_label_y
        );
        assert!(
            layout.launch.last().unwrap().y + layout.launch.last().unwrap().h < layout.divider_2_y
                && layout.divider_2_y < layout.system_label_y
        );
    }
}
