//! BL4231: Settings > Display Identify button shows a feedback caption while the flash is active.
use super::*;

fn head(name: &str, w: u32, h: u32, at: (i32, i32)) -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: name.into(),
        width: w,
        height: h,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: at,
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }
}

fn render_display_pane(flash_active: bool) -> Vec<(String, [u8; 3], i32)> {
    // BL9005 (BL4466/BL5295): a lone display is drawn as a monitor with its caption and has no tile to flash; Identify matters with two
    let heads = vec![head("DP-1", 1920, 1080, (0, 0)), head("DP-2", 1920, 1080, (1920, 0))];
    let positions: Vec<(String, i32, i32)> =
        heads.iter().map(|h| (h.name.clone(), h.position.0, h.position.1)).collect();
    crate::desktop_config::with_live_heads_for_test(heads, || {
        crate::display_layout::install_test_positions(positions);
        let theme = Theme::dark();
        let mut state = SettingsState::new();
        state.set_active_panel(
            crate::state::PANELS.iter().position(|p| p.label() == "Display").unwrap(),
        );
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        panels::ARRANGE.with(|a| *a.borrow_mut() = panels::ArrangeUi::default());
        panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        panels::hits::clear();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        // BL9005: the arrangement is built by the first draw; Identify is pressed on a pane that has been drawn
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        panels::hits::clear();
        if flash_active {
            panels::arrange_flash_start(false);
        }
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        panels::TEXT_LOG.with(|l| l.borrow().clone())
    })
}

#[test]
fn bl4231_identify_caption_appears_during_flash_and_hides_after() {
    // Render with flash active: the caption must appear in TEXT_LOG.
    let flash_log = render_display_pane(true);
    assert!(panels::arrange_flash_pending(), "flash must be pending immediately after start");
    let caption_text = "Showing numbers on each display";
    let has_caption = flash_log.iter().any(|(text, _, _)| text.contains(caption_text));
    assert!(
        has_caption,
        "BL4231: identify caption '{caption_text}' must appear in TEXT_LOG during flash"
    );

    // Wait for flash to expire, then render without it.
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert!(!panels::arrange_flash_pending(), "flash must have expired after 700 ms");
    let no_flash_log = render_display_pane(false);
    let has_caption_after = no_flash_log.iter().any(|(text, _, _)| text.contains(caption_text));
    assert!(
        !has_caption_after,
        "BL4231: identify caption must not appear in TEXT_LOG when flash is inactive"
    );
}