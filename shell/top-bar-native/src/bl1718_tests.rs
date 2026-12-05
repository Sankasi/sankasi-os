//! BL1718 / BL1719 / BL1742: the notification centre's cap, scrolling and compact empty state, on the real layout functions.
use crate::popover_data::*;

fn apps(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("App {}", i % 3)).collect()
}

#[test]
fn bl1718_cap_is_seventy_percent_of_the_output_and_sizes_the_popup() {
    let a = apps(30);
    // BL4384: 70 % of the output, never past 720 px
    for (output_h, want) in [(800u32, 560.0f32), (1080, 720.0), (1440, 720.0)] {
        assert_eq!(notif_max_h(output_h), want);
        let mut c = PopupContent::default();
        // BL1829: groups start closed; thirty apps are thirty headers, still taller than the cap
        c.notif_apps = (0..30).map(|i| format!("App {i}")).collect();
        c.notif_cap = Some(notif_max_h(output_h));
        let (_, h) = popup_size(crate::popup::PopupKind::Notifications, false, &c);
        assert_eq!(h as f32, want, "popup surface height at {output_h} px");
        let lay = notif_scroll_layout(&a, want, 0.0);
        assert_eq!(lay.height, want);
        // every row that is listed starts inside the viewport, and nothing is lost: the rest is reachable by scrolling
        for r in &lay.rows {
            if let NotifRow::Item { top, .. } | NotifRow::Group { top, .. } = r {
                assert!(*top < lay.view_bottom, "row at {top} starts below the viewport ({})", lay.view_bottom);
            }
        }
        assert!(lay.max_scroll > 0.0 && lay.hidden == 0);
    }
}

#[test]
fn bl1719_every_retained_notification_is_reachable_and_plus_n_more_only_past_the_limit() {
    let a = apps(40);
    let cap = notif_max_h(1080);
    let first = notif_scroll_layout(&a, cap, 0.0);
    assert_eq!(first.hidden, 0, "no '+N more' while all retained items are reachable");
    let last = notif_scroll_layout(&a, cap, f32::MAX);
    assert_eq!(last.scroll, last.max_scroll);
    let mut seen = std::collections::BTreeSet::new();
    let mut s = 0.0;
    loop {
        for r in &notif_scroll_layout(&a, cap, s).rows {
            if let NotifRow::Item { index, .. } = r { seen.insert(*index); }
        }
        if s >= last.max_scroll { break; }
        s += 40.0;
    }
    assert_eq!(seen.len(), 40, "scrolling reaches every row");
    // past the retained limit the line comes back, and only for the older history
    let many = apps(NOTIF_RETAINED_MAX + 7);
    assert_eq!(notif_scroll_layout(&many, cap, 0.0).hidden, 7);
}

#[test]
fn bl1719_page_home_end_and_arrow_keys_keep_focus_in_view() {
    let a = apps(40);
    let cap = notif_max_h(1080);
    let (s, f) = notif_key_scroll(109, &a, cap, 0.0, None); // Page Down
    assert!(s > 0.0 && f.is_some());
    let (s_end, f_end) = notif_key_scroll(107, &a, cap, s, f); // End
    assert_eq!(s_end, notif_scroll_layout(&a, cap, f32::MAX).max_scroll);
    assert_eq!(f_end, Some(38), "the last displayed row (groups are listed app by app)");
    let (s0, f0) = notif_key_scroll(102, &a, cap, s_end, f_end); // Home
    assert_eq!((s0, f0), (0.0, Some(0)));
    // Down from the first row moves focus down; walking to the bottom scrolls so the focused row is visible
    let (mut s, mut f) = (0.0, None);
    for _ in 0..40 {
        (s, f) = notif_key_scroll(108, &a, cap, s, f);
        let lay = notif_scroll_layout(&a, cap, s);
        assert!(lay.rows.iter().any(|r| matches!(r, NotifRow::Item { index, top } if Some(*index) == f && *top >= lay.list_top - 0.5 && *top + NOTIF_ITEM_H <= lay.view_bottom + 0.5)),
            "focused row {f:?} is fully in view at scroll {s}");
    }
    assert_eq!(f, Some(38));
}

#[test]
fn bl1742_empty_centre_is_exactly_list_top_plus_the_empty_state() {
    let lay = notif_scroll_layout(&[], notif_max_h(1080), 0.0);
    assert_eq!(lay.height, notif_list_top() + NOTIF_EMPTY_H);
    let mut c = PopupContent::default();
    c.notif_cap = Some(notif_max_h(1080));
    let (_, h) = popup_size(crate::popup::PopupKind::Notifications, false, &c);
    assert_eq!(h as f32, (notif_list_top() + NOTIF_EMPTY_H).ceil());
}

#[test]
fn bl1742_active_segment_has_1_5_to_1_contrast_against_the_trough_on_both_themes() {
    use sankasi_ui::theme::{contrast, Theme};
    for theme in [Theme::dark(), Theme::light()] {
        let hover = theme.token("hover").unwrap_or(theme.hover);
        for panel in [theme.token("popover").unwrap_or(theme.bg), theme.bg] {
            // the trough: the muted ink at 10 % over the panel
            let muted = theme.token("mut").unwrap_or(theme.mut_);
            let trough = sankasi_toolkit::anim::mix(panel, muted, 0.10);
            let pill = crate::today_draw::active_segment_fill(hover, trough);
            assert!(contrast(pill, trough) >= 1.5, "pill {pill:?} vs trough {trough:?}: {}", contrast(pill, trough));
        }
    }
}

/// The integration test mirrors these layout numbers; they must stay equal to the real ones.
#[test]
fn bl1718_live_test_constants_mirror_the_real_layout() {
    assert_eq!(crate::today::TAB_SIDE, crate::status_menu::PAD);
    assert_eq!(crate::today::TAB_TOP, crate::status_menu::PAD + 28.0 + crate::status_menu::SECTION_GAP);
    assert_eq!(crate::today::TAB_H, 28.0);
    assert_eq!(NOTIF_EMPTY_H, 126.0);
    let gap = crate::status_menu::SECTION_GAP;
    assert_eq!(notif_list_top(), crate::today::TAB_TOP + crate::today::TAB_H + gap + crate::status_menu::TOGGLE_ROW_H + gap);
}
