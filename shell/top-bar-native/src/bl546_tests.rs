//! BL546: the coordinator's Clear all click must hit the control that is painted.
use crate::popover_data as pd;

#[test]
fn bl546_clear_all_hit_matches_every_painted_pixel() {
    for width in [320.0, 360.0, 480.0] {
        // The native renderer paints a 72x24 button, 16px from the right edge.
        let (left, top, w, h) = (width - 88.0, pd::PAD + 2.0, 72, 24);
        for y in 0..h {
            for x in 0..w {
                assert!(
                    pd::notif_clear_all_hit(width, left + x as f32 + 0.5, top + y as f32 + 0.5),
                    "painted clear button is not clickable at {x},{y}"
                );
            }
        }
        assert!(
            !pd::notif_clear_all_hit(width, width - 16.0, top + 12.0),
            "unpainted margin must not clear history"
        );
    }
}

#[test]
fn bl546_painted_clear_button_is_not_intercepted_by_today_tab() {
    use crate::today::Tab;
    for width in [320.0, 360.0, 480.0] {
        let (left, top, w, h) = pd::notif_clear_all_rect(width);
        for y in 0..h as u32 {
            for x in 0..w as u32 {
                let (x, y) = (left + x as f32 + 0.5, top + y as f32 + 0.5);
                assert!(pd::notif_clear_all_hit(width, x, y));
                assert_eq!(
                    pd::notif_tab_hit(width, x, y, Tab::Notifications, true),
                    None
                );
            }
        }
        let x = left + w / 2.0;
        let y = top + h / 2.0;
        assert_eq!(
            pd::notif_tab_hit(width, x, y, Tab::Notifications, false),
            None // The absent Clear all control is in the header, outside the tabs.
        );
        assert_eq!(
            pd::notif_tab_hit(width, x, y, Tab::Today, true),
            None // Today likewise leaves the Clear all header position inactive.
        );
    }
    let width = crate::popup::PopupKind::Notifications.width() as f32;
    let y = crate::today::TAB_TOP + 14.0;
    let today_label_center = crate::today::TAB_SIDE + 0.75 * (width - 2.0 * crate::today::TAB_SIDE);
    assert_eq!(
        pd::notif_tab_hit(width, today_label_center, y, Tab::Notifications, true),
        Some(Tab::Today)
    );
}
