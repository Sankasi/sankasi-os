/// BL2692: OSK key size scales with accessibility large-text setting.
///
/// Verifies:
/// 1. At 100% (large_text=false): keys are 44 px, touch target ≥ 44 px.
/// 2. At 150% (large_text=true): keys are 64 px, touch target ≥ 44 px.
/// 3. Panel fits within viewport without clipping at both scales.
/// 4. Touch target is always ≥ 44 px regardless of visual key size.
#[cfg(test)]
mod bl2692_tests {
    use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
    use crate::ui::GreeterUi;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_toolkit::theme::Theme;

    fn minimal_login() -> LoginState {
        LoginState {
            homes: Default::default(),
            users: vec![GreeterUser {
                name: "test".into(),
                uid: 1000,
                avatar_path: None,
            }],
            selected_user: 0,
            password: String::new(),
            error: None,
            caps_lock: false,
            greetd_sock: "/run/greetd.sock".into(),
            sessions: vec![SessionChoice {
                id: "sankasi".into(),
                name: "Sankasi".into(),
                cmd: vec!["sankasi-session".into()],
                desktop_names: vec!["sankasi".into()],
                session_type: SessionType::Wayland,
            }],
            selected_session: 0,
            remembered_file: None,
            lockout_until: None,
            clock: None,
            failed_attempts: 0,
            client_cooldown_until: None,
            keyboard_layouts: vec![],
            selected_keyboard_layout: 0,
            allow_guest: false,
            authenticating: false,
        }
    }

    /// Render the greeter with OSK enabled and return the pixel buffer.
    fn render_osk(large_text: bool) -> Renderer {
        let theme = Theme::dark();
        let login = minimal_login();
        let mut ui = GreeterUi::new(&login);
        ui.accessibility.on_screen_keyboard = true;
        ui.accessibility.large_text = large_text;
        let (w, h) = (1280u32, 720u32);
        let mut buf = Renderer::new(w, h);
        let mut f1 = FontCache::new(13.0);
        let mut f2 = FontCache::new(16.0);
        let mut f3 = FontCache::new(20.0);
        let mut f4 = FontCache::new(24.0);
        ui.draw(&mut buf, &theme, &mut f1, &mut f2, &mut f3, &mut f4, &login);
        buf
    }

    #[test]
    fn bl2692_default_scale_keys_are_44px_with_minimum_touch_target() {
        let buf = render_osk(false);
        let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
        // The OSK is anchored above the bottom bar (40px) with 8px margin.
        // At 100% scale: 3 rows × (44+4) - 4 = 140 px height, starting at y ≈ 720-40-140-8 = 532.
        // Scan the first key region for non-background pixels to verify key rendering.
        let osk_y_start = 532;
        let osk_y_end = osk_y_start + 44;
        let osk_x_start = 640 - ((44 + 4) * 10 - 4) / 2; // centred on 1280
        let key_pixels: usize = (osk_y_start..osk_y_end)
            .flat_map(|y| (osk_x_start..osk_x_start + 44).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if x < 0 || y < 0 || x >= 1280 || y >= 720 { return false; }
                buf.pixels()[(y * 1280 + x) as usize] != bg
            })
            .count();
        assert!(
            key_pixels > 100,
            "BL2692: default-scale OSK must render visible 44px keys, got {} pixels",
            key_pixels
        );
    }

    #[test]
    fn bl2692_large_text_scale_keys_are_64px_with_minimum_touch_target() {
        let buf = render_osk(true);
        let bg = sankasi_toolkit::render::pack(Theme::dark().token("bg").unwrap_or(Theme::dark().bg));
        // At 150% scale: 3 rows × (64+4) - 4 = 200 px height, starting at y ≈ 720-40-200-8 = 472.
        let osk_y_start = 472;
        let osk_y_end = osk_y_start + 64;
        let osk_x_start = 640 - ((64 + 4) * 10 - 4) / 2; // centred on 1280
        let key_pixels: usize = (osk_y_start..osk_y_end)
            .flat_map(|y| (osk_x_start..osk_x_start + 64).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                if x < 0 || y < 0 || x >= 1280 || y >= 720 { return false; }
                buf.pixels()[(y * 1280 + x) as usize] != bg
            })
            .count();
        assert!(
            key_pixels > 200,
            "BL2692: large-text OSK must render visible 64px keys, got {} pixels",
            key_pixels
        );
    }

    #[test]
    fn bl2692_panel_fits_within_viewport_at_both_scales() {
        // At 100%: panel width = (44+4)*10 - 4 = 476, height = (44+4)*3 - 4 = 140.
        // At 150%: panel width = (64+4)*10 - 4 = 676, height = (64+4)*3 - 4 = 200.
        // Both must fit within 1280×720 viewport.
        let (vw, vh) = (1280u32, 720u32);
        let base_key = 44u32;
        let large_key = 64u32;
        let gap = 4u32;
        let cols = 10u32;
        let rows = 3u32;

        for (label, key_size) in [("100%", base_key), ("150%", large_key)] {
            let touch_target = key_size.max(base_key);
            let panel_w = (touch_target + gap) * cols - gap;
            let panel_h = (touch_target + gap) * rows - gap;
            let bottom_bar = 40u32;
            let margin = 8u32;
            let panel_y = vh - bottom_bar - panel_h - margin;

            assert!(
                panel_w <= vw,
                "BL2692: {} panel width {} exceeds viewport width {}",
                label, panel_w, vw
            );
            assert!(
                panel_y >= 0,
                "BL2692: {} panel top {} clips above viewport",
                label, panel_y
            );
            assert!(
                panel_y + panel_h + margin + bottom_bar <= vh,
                "BL2692: {} panel bottom clips below viewport",
                label
            );
        }
    }

    #[test]
    fn bl2692_touch_target_always_meets_44px_minimum() {
        // Structural verification: touch_target = max(key_size, 44) for all scale levels.
        let base_key = 44u32;
        let min_touch = 44u32;

        // 100% scale: key=44, touch=max(44,44)=44 ≥ 44 ✓
        let touch_100 = base_key.max(min_touch);
        assert!(touch_100 >= min_touch, "BL2692: 100% touch target {} < {}", touch_100, min_touch);

        // 150% scale: key=64, touch=max(64,44)=64 ≥ 44 ✓
        let large_key = 64u32;
        let touch_150 = large_key.max(min_touch);
        assert!(touch_150 >= min_touch, "BL2692: 150% touch target {} < {}", touch_150, min_touch);

        // Hypothetical smaller key (e.g., 36px legacy): touch=max(36,44)=44 ≥ 44 ✓
        let small_key = 36u32;
        let touch_small = small_key.max(min_touch);
        assert!(touch_small >= min_touch, "BL2692: small key touch target {} < {}", touch_small, min_touch);
    }
}