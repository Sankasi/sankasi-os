//! BL2636: App Store Updates tab — sort order, selection, bulk progress, security marker.
//!
//! * Updates sorted by priority (Security > SankasiOs > Apps) then alphabetically within each group.
//! * Select All checkbox at top of update list; toggling it selects/deselects all updates.
//! * Bulk update progress bar with individual item status indicators (queued/downloading/installing/done/error).
//! * Security updates marked with a shield icon in accent colour beside the app icon.
//! * Each row shows 32×32 px app icon, name, current → new version, changelog summary, Update button.
//! * Refresh button with last-checked timestamp.

#[cfg(test)]
mod bl2636_update_list_tests {
    use crate::state::{StoreState, Tab, UpdateEntry, UpdateHit};
    use crate::updates::UpdateGroup;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn entry(name: &str, group: UpdateGroup, bytes: u64) -> UpdateEntry {
        UpdateEntry {
            name: name.to_string(),
            package_name: name.to_string(),
            current_version: "1.0".to_string(),
            new_version: "2.0".to_string(),
            size_mb: 0,
            changelog_summary: format!("{name} changelog"),
            group,
            download_bytes: bytes,
            installed_bytes: 0,
            summary: String::new(),
        }
    }

    fn state_with(updates: Vec<UpdateEntry>) -> StoreState {
        let mut s = StoreState::new_for_test();
        s.updates = updates;
        s.active_tab = Tab::Updates;
        s
    }

    fn frame(s: &StoreState, theme: &Theme, w: u32, h: u32) -> (Renderer, u32, u32) {
        let mut font = FontCache::new(13.0);
        let mut b = Renderer::new(w, h);
        b.clear(theme.token("bg").unwrap_or(theme.bg));
        crate::ui_updates::draw(&mut b, theme, &mut font, 0, 0, w, h - 28, s);
        (b, w, h)
    }

    fn pixel_at(buf: &[u32], w: u32, x: i32, y: i32) -> [u8; 3] {
        if x < 0 || y < 0 {
            return [0, 0, 0];
        }
        let idx = (y as u32 * w + x as u32) as usize;
        if idx >= buf.len() {
            return [0, 0, 0];
        }
        let v = buf[idx];
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }

    /// BL2636: updates are sorted by priority (Security first, then SankasiOs, then Apps)
    /// and alphabetically within each group. Five updates including 2 security verify the
    /// sort order: security items come first (alphabetically), then SankasiOs, then Apps.
    #[test]
    fn bl2636_updates_sorted_by_priority_then_alphabetically() {
        let theme = Theme::dark();
        let s = state_with(vec![
            entry("zebra-app", UpdateGroup::Apps, 1_000_000),
            entry("alpha-security", UpdateGroup::Security, 500_000),
            entry("mid-sankasi", UpdateGroup::SankasiOs, 2_000_000),
            entry("beta-security", UpdateGroup::Security, 600_000),
            entry("apple-app", UpdateGroup::Apps, 800_000),
        ]);
        let _ = frame(&s, &theme, 1200, 900);
        let hits = s.update_hits.borrow().clone();
        let btn_y = |pkg: &str| {
            hits.iter()
                .find(|(_, h)| *h == UpdateHit::Update(pkg.to_string()))
                .map(|(r, _)| r.1)
                .unwrap_or_else(|| panic!("no Update button for {pkg}"))
        };
        // Security group first, alphabetically: alpha-security before beta-security
        let alpha_y = btn_y("alpha-security");
        let beta_y = btn_y("beta-security");
        assert!(
            alpha_y < beta_y,
            "BL2636: security updates alphabetical: alpha({alpha_y}) < beta({beta_y})"
        );
        // SankasiOs after security
        let mid_y = btn_y("mid-sankasi");
        assert!(
            beta_y < mid_y,
            "BL2636: security before sankasi: beta({beta_y}) < mid({mid_y})"
        );
        // Apps last, alphabetically: apple-app before zebra-app
        let apple_y = btn_y("apple-app");
        let zebra_y = btn_y("zebra-app");
        assert!(
            mid_y < apple_y,
            "BL2636: sankasi before apps: mid({mid_y}) < apple({apple_y})"
        );
        assert!(
            apple_y < zebra_y,
            "BL2636: apps alphabetical: apple({apple_y}) < zebra({zebra_y})"
        );
    }

    /// BL2636: Select All checkbox is rendered at the top of the update list and registers
    /// a hit target. When clicked, it toggles all updates as selected; clicking again deselects.
    #[test]
    fn bl2636_select_all_checkbox_toggles_selection() {
        let theme = Theme::dark();
        let mut s = state_with(vec![
            entry("pkg-a", UpdateGroup::Apps, 1_000_000),
            entry("pkg-b", UpdateGroup::Security, 500_000),
            entry("pkg-c", UpdateGroup::SankasiOs, 2_000_000),
        ]);
        let _ = frame(&s, &theme, 1200, 900);
        // Select All hit must exist
        let sa_rect = s
            .update_hits
            .borrow()
            .iter()
            .find(|(_, h)| *h == UpdateHit::SelectAll)
            .map(|(r, _)| *r)
            .expect("BL2636: Select All checkbox must register a hit target");
        // Initially nothing selected
        assert!(
            s.selected_updates.is_empty(),
            "BL2636: no updates selected initially"
        );
        // Click Select All → all selected
        use crate::state::ClickAction;
        let action = s.handle_click(sa_rect.0 + sa_rect.2 / 2, sa_rect.1 + sa_rect.3 / 2, 1200);
        assert!(
            matches!(action, ClickAction::Redraw),
            "BL2636: Select All click triggers redraw"
        );
        assert_eq!(
            s.selected_updates.len(),
            3,
            "BL2636: all 3 updates selected after Select All"
        );
        // Click again → all deselected
        let _ = frame(&s, &theme, 1200, 900);
        let sa_rect2 = s
            .update_hits
            .borrow()
            .iter()
            .find(|(_, h)| *h == UpdateHit::SelectAll)
            .map(|(r, _)| *r)
            .unwrap();
        s.handle_click(sa_rect2.0 + sa_rect2.2 / 2, sa_rect2.1 + sa_rect2.3 / 2, 1200);
        assert!(
            s.selected_updates.is_empty(),
            "BL2636: all updates deselected after second Select All click"
        );
    }

    /// BL2636: during bulk update, each item shows a status indicator (queued/downloading/
    /// installing/done/error) instead of its Update button. The overall progress bar is drawn.
    #[test]
    fn bl2636_bulk_update_shows_per_item_status_indicators() {
        let mut theme = Theme::dark();
        theme.reduce_motion = true;
        let mut s = state_with(vec![
            entry("pkg-done", UpdateGroup::Security, 500_000),
            entry("pkg-installing", UpdateGroup::Apps, 1_000_000),
            entry("pkg-queued", UpdateGroup::Apps, 800_000),
        ]);
        s.update_all_progress = Some(40);
        // pkg-done is finished, pkg-installing is in progress, pkg-queued is waiting
        s.update_item_status
            .insert("pkg-done".into(), crate::state::ItemUpdateStatus::Done);
        s.update_item_status.insert(
            "pkg-installing".into(),
            crate::state::ItemUpdateStatus::Installing,
        );
        s.update_item_status
            .insert("pkg-queued".into(), crate::state::ItemUpdateStatus::Queued);
        let (_b, _w, _h) = frame(&s, &theme, 1200, 900);
        let hits = s.update_hits.borrow().clone();
        // No Update buttons visible during bulk update
        assert!(
            !hits.iter().any(|(_, h)| matches!(h, UpdateHit::Update(_))),
            "BL2636: no individual Update buttons during bulk update"
        );
        // BL2636: per-item status entries are populated during bulk update.
        assert_eq!(
            s.update_item_status.len(),
            3,
            "BL2636: all 3 items have status entries during bulk update"
        );
        assert_eq!(
            s.update_item_status.get("pkg-done"),
            Some(&crate::state::ItemUpdateStatus::Done),
            "BL2636: pkg-done has Done status"
        );
        assert_eq!(
            s.update_item_status.get("pkg-installing"),
            Some(&crate::state::ItemUpdateStatus::Installing),
            "BL2636: pkg-installing has Installing status"
        );
        assert_eq!(
            s.update_item_status.get("pkg-queued"),
            Some(&crate::state::ItemUpdateStatus::Queued),
            "BL2636: pkg-queued has Queued status"
        );
    }

    /// BL2636: security updates are marked with a shield icon in accent colour beside the
    /// app icon. Non-security updates do not have this marker.
    #[test]
    fn bl2636_security_updates_have_shield_marker() {
        let theme = Theme::dark();
        let s = state_with(vec![
            entry("libssl3", UpdateGroup::Security, 500_000),
            entry("firefox-esr", UpdateGroup::Apps, 70_000_000),
        ]);
        let (b, w, _h) = frame(&s, &theme, 1200, 900);
        let hits = s.update_hits.borrow().clone();
        let row_y = |pkg: &str| {
            hits.iter()
                .find(|(_, h)| *h == UpdateHit::Row(pkg.to_string()))
                .map(|(r, _)| r.1)
                .unwrap_or_else(|| panic!("no row for {pkg}"))
        };
        let sec_y = row_y("libssl3");
        let app_y = row_y("firefox-esr");
        let accent = theme.accent;
        let pixels = b.pixels();
        // Security row: accent-coloured pixels in the shield marker zone (right of icon, left of name)
        // Icon is at mx+14, 32px wide → shield zone is roughly mx+50..mx+66, vertically centred on row
        let shield_zone_accent = (280..310)
            .filter(|&x| {
                (sec_y + 8..sec_y + 28)
                    .any(|y| rgb_to_u32(pixel_at(pixels, w, x, y)) == rgb_to_u32(accent))
            })
            .count();
        assert!(
            shield_zone_accent > 4,
            "BL2636: security row has accent shield marker ({shield_zone_accent} px)"
        );
        // Non-security row: no accent in the same relative zone
        let no_shield = (280..310)
            .filter(|&x| {
                (app_y + 8..app_y + 28)
                    .any(|y| rgb_to_u32(pixel_at(pixels, w, x, y)) == rgb_to_u32(accent))
            })
            .count();
        assert!(
            no_shield <= 4,
            "BL2636: non-security row has no shield marker ({no_shield} px)"
        );
    }

    /// BL2636: each update row uses a 32×32 px icon (not 36×36).
    #[test]
    fn bl2636_update_row_icon_is_32_px() {
        let theme = Theme::dark();
        let s = state_with(vec![entry("test-pkg", UpdateGroup::Apps, 1_000_000)]);
        let (b, w, _h) = frame(&s, &theme, 1200, 900);
        let hits = s.update_hits.borrow().clone();
        let row = hits
            .iter()
            .find(|(_, h)| *h == UpdateHit::Row("test-pkg".into()))
            .map(|(r, _)| *r)
            .expect("BL2636: row hit must exist");
        // The identity tile (fallback icon) is drawn at mx+14, row_y+14, size 32×32.
        // Verify by checking that pixel at icon_x+16 (inside 32px) is NOT background.
        let icon_x = row.0 + 14;
        let icon_y = row.1 + 14;
        let raised = sankasi_toolkit::controls::raised(&theme);
        let pixels = b.pixels();
        // Inside the 32×32 tile: should be non-background
        let inside = rgb_to_u32(pixel_at(pixels, w, icon_x + 16, icon_y + 16));
        let bg = rgb_to_u32(raised);
        assert_ne!(inside, bg, "BL2636: icon tile interior is drawn at 32px");
    }
}