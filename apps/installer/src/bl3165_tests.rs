/// BL3165: Installer disk selection warns when selected disk has existing OS
/// and shows "Erase and Install" danger button instead of standard Next.
/// Per installer-and-notifications.md §1.3–1.4: amber warning banner (48 px,
/// `warning` 12% α bg, 1 px `warning` 40% α border, radius `md`) appears below
/// disk list only when selected disk contains an OS; danger button replaces
/// standard Next in footer with `danger` fill, `accent_fg` label, height 36 px,
/// min-width 140 px.
#[cfg(test)]
mod bl3165_tests {
    use crate::state::{DetectedOs, DiskInfo, InstallerState, Step};
    use crate::{interact, look};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    const W: u32 = 1280;
    const H: u32 = 800;

    /// Helper: create an InstallerState on DiskSelect with one disk that has an OS.
    fn state_with_os_disk() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.step = Step::DiskSelect;
        s.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Test SSD".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/sda1".into(), "/dev/sda2".into()],
            is_live_system: false,
            detected_oses: vec![DetectedOs {
                name: "Windows 11".into(),
                partition: "/dev/sda1".into(),
                size_bytes: 200_000_000_000,
            }],
        }];
        s.selected_disk = Some(0);
        s
    }

    /// Helper: create an InstallerState on DiskSelect with a clean disk (no OS).
    fn state_with_clean_disk() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.step = Step::DiskSelect;
        s.disks = vec![DiskInfo {
            device: "/dev/sdb".into(),
            model: "Clean SSD".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/sdb1".into()],
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        s.selected_disk = Some(0);
        s
    }

    /// Helper: render the full installer frame for a given state.
    fn render_frame(state: &InstallerState) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(W, H);
        let bg = theme.token("panel").unwrap_or(theme.bg);
        buf.clear(bg);
        crate::draw_frame(&mut buf, &theme, &mut font, state);
        buf
    }

    /// BL3165: warning banner renders when selected disk has an existing OS.
    #[test]
    fn bl3165_warning_banner_appears_when_disk_has_os() {
        let state = state_with_os_disk();
        assert!(state.selected_disk_has_os(), "BL3165: fixture must have OS on selected disk");

        let buf = render_frame(&state);

        // The warning banner renders at y = card_h + 12 below the disk list.
        // Scan the bottom portion of the frame for warning-colored pixels (the
        // banner's 40% α border and 12% α bg tint produce warn-blended pixels).
        let mut warn_pixels = 0u32;
        let scan_y_start = 0; // BL4329: no footer bar: the button and the banner sit under the content
        for y in scan_y_start..H as i32 {
            for x in 0..W as i32 {
                let idx = (y as u32 * W + x as u32) as usize;
                if idx >= buf.pixels().len() { continue; }
                let rgb = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[idx]);
                // Warning pixels are amber-toned: R > G > B and R > 150.
                if rgb[0] > 150 && rgb[0] > rgb[1] && rgb[1] > rgb[2] {
                    warn_pixels += 1;
                }
            }
        }
        assert!(
            warn_pixels > 50,
            "BL3165: warning banner must render visible amber pixels when disk has OS, found {}",
            warn_pixels
        );
    }

    /// BL3165: warning banner does NOT render when selected disk has no OS.
    #[test]
    fn bl3165_no_warning_banner_on_clean_disk() {
        let state = state_with_clean_disk();
        assert!(!state.selected_disk_has_os(), "BL3165: fixture must not have OS on selected disk");

        let buf_with_os = render_frame(&state_with_os_disk());
        let buf_clean = render_frame(&state);

        // Count warning-colored pixels in both frames; clean disk should have fewer.
        let count_warn = |buf: &Renderer| -> u32 {
            let mut n = 0u32;
            let scan_y_start = 0; // BL4329: no footer bar: the button and the banner sit under the content
            for y in scan_y_start..H as i32 {
                for x in 0..W as i32 {
                    let idx = (y as u32 * W + x as u32) as usize;
                    if idx >= buf.pixels().len() { continue; }
                    let rgb = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[idx]);
                    if rgb[0] > 150 && rgb[0] > rgb[1] && rgb[1] > rgb[2] {
                        n += 1;
                    }
                }
            }
            n
        };

        let warn_os = count_warn(&buf_with_os);
        let warn_clean = count_warn(&buf_clean);
        assert!(
            warn_os > warn_clean + 30,
            "BL3165: OS disk must have more warning pixels ({}) than clean disk ({})",
            warn_os, warn_clean
        );
    }

    /// BL3165, BL4469: with a system on the disk the footer button only continues (the red "Erase and Install" is now the one confirmation after the review).
    #[test]
    fn bl3165_danger_button_replaces_next_when_disk_has_os() {
        let state = state_with_os_disk();
        assert_eq!(crate::primary_label(&state), "Continue");
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(W, H);
        buf.clear(theme.token("panel").unwrap_or(theme.bg));
        crate::draw_frame(&mut buf, &theme, &mut font, &state);
        let danger = theme.danger;
        let danger_pixels = buf.pixels().iter().filter(|p| { let rgb = sankasi_toolkit::render::u32_to_rgb(**p); rgb[0].abs_diff(danger[0]) < 20 && rgb[1].abs_diff(danger[1]) < 20 && rgb[2].abs_diff(danger[2]) < 20 }).count();
        assert_eq!(danger_pixels, 0, "no danger-coloured button on the disk screen: the confirmation after it is the commit");
    }

    /// BL3165: standard Next button (accent fill) appears when disk has no OS.
    #[test]
    fn bl3165_standard_next_button_on_clean_disk() {
        let state = state_with_clean_disk();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(W, H);
        let bg = theme.token("panel").unwrap_or(theme.bg);
        buf.clear(bg);
        crate::draw_frame(&mut buf, &theme, &mut font, &state);

        // Standard Next uses accent fill. Scan footer for accent-colored pixels.
        let accent = theme.accent;
        let mut accent_pixels = 0u32;
        let footer_y_start = 0; // BL4329: no footer bar: the primary button is centred under the content
        for y in footer_y_start..H as i32 {
            for x in 0..W as i32 {
                let idx = (y as u32 * W + x as u32) as usize;
                if idx >= buf.pixels().len() { continue; }
                let rgb = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[idx]);
                if rgb[0].abs_diff(accent[0]) < 20
                    && rgb[1].abs_diff(accent[1]) < 20
                    && rgb[2].abs_diff(accent[2]) < 20
                {
                    accent_pixels += 1;
                }
            }
        }
        assert!(
            accent_pixels > 100,
            "BL3165: standard Next button must render accent-colored pixels on clean disk, found {}",
            accent_pixels
        );
    }

    /// BL3165: danger button dimensions match spec — height 36 px, min-width 140 px.
    #[test]
    fn bl3165_danger_button_dimensions_match_spec() {
        let mut font = FontCache::new(13.0);
        let w = look::danger_button_w(&mut font, "Erase and Install");
        assert!(
            w >= 140,
            "BL3165: danger button min-width must be ≥140 px, got {}",
            w
        );
    }

    /// BL3165: warning banner height is 48 px per spec.
    #[test]
    fn bl3165_warning_banner_height_is_48() {
        assert_eq!(
            look::DISK_BANNER_H, 48,
            "BL3165: warning banner height must be 48 px"
        );
    }

    /// BL3165: Hit::Next is registered in the footer for both OS and clean disks.
    /// Uses hit_at() to probe the footer region since there is no public hits() getter.
    #[test]
    fn bl3165_next_hit_registered_for_both_states() {
        for (label, state) in [("OS disk", state_with_os_disk()), ("clean disk", state_with_clean_disk())] {
            interact::clear_hits();
            let theme = Theme::dark();
            let mut font = FontCache::new(13.0);
            let mut buf = Renderer::new(W, H);
            let bg = theme.token("panel").unwrap_or(theme.bg);
            buf.clear(bg);
            crate::draw_frame(&mut buf, &theme, &mut font, &state);

            // Probe the footer region (bottom 80 px, right half) for a Next hit.
            let footer_y_start = 0; // BL4329: no footer bar: the primary button is centred under the content
            let mut found_next = false;
            for y in footer_y_start..H as i32 {
                for x in 0..W as i32 {
                    if let Some(hit) = interact::hit_at(x, y) {
                        if matches!(hit, interact::Hit::Next) {
                            found_next = true;
                            break;
                        }
                    }
                }
                if found_next { break; }
            }
            assert!(
                found_next,
                "BL3165: {} must register Hit::Next in footer",
                label
            );
        }
    }
}