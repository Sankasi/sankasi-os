//! BL2507: Terminal profiles store custom palette (16 ANSI + foreground/background/cursor
//! colours) as named presets; switching profile applies instantly without tab restart.
//! Max 16 profiles, stored in $XDG_CONFIG_HOME/sankasi-terminal/profiles.toml.

#[cfg(test)]
mod tests {
    use crate::config::{CustomPalette, ProfileStore, TerminalProfile, MAX_PROFILES};
    use crate::colors;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// Helper: create a CustomPalette with a specific background colour.
    fn custom_with_bg(bg: [u8; 3]) -> CustomPalette {
        let mut cp = CustomPalette::default();
        cp.background = bg;
        cp.foreground = [0xFF, 0xFF, 0xFF];
        cp.cursor = [0xFF, 0xFF, 0xFF];
        // Set all 16 ANSI to reasonable defaults; index 0 = bg, index 15 = fg.
        for i in 0..16 {
            cp.ansi[i] = if i == 0 { bg } else { [0xCC, 0xCC, 0xCC] };
        }
        cp.ansi[15] = [0xFF, 0xFF, 0xFF];
        cp
    }

    /// BL2507: create profile with custom bg #1a1a2e, resolve palette, assert the
    /// background colour matches exactly. This simulates what happens within one
    /// frame when a profile is switched — the palette resolves with custom colours
    /// and the renderer uses them immediately.
    #[test]
    fn bl2507_custom_bg_renders_within_one_frame() {
        let custom_bg: [u8; 3] = [0x1A, 0x1A, 0x2E];
        let custom = custom_with_bg(custom_bg);

        // Resolve palette with custom colours — this is what main.rs does each frame.
        let theme = Theme::dark();
        let palette = colors::resolve_palette_with_custom("system", &theme, Some(&custom));

        // The background colour (index 0) must match the custom value exactly.
        assert_eq!(
            palette.colors[0], custom_bg,
            "BL2507: background pixel must be #1a1a2e after profile switch"
        );

        // Render a small buffer using the resolved palette's background colour.
        let mut buf = Renderer::new(100, 50);
        buf.clear(palette.colors[0]);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(palette.colors[0]);

        // Every pixel in the rendered frame must be the custom background colour.
        for (i, &px) in buf.pixels().iter().enumerate() {
            assert_eq!(
                px, bg_u32,
                "BL2507: pixel {} must be custom bg #1a1a2e, got #{:06x}",
                i, px
            );
        }
    }

    /// BL2507: switching from default to custom profile changes the background
    /// colour in the same resolution call (no tab restart needed).
    #[test]
    fn bl2507_switch_applies_instantly_without_restart() {
        let theme = Theme::dark();

        // Default palette background.
        let default_pal = colors::resolve_palette_with_custom("system", &theme, None);
        let default_bg = default_pal.colors[0];

        // Custom palette background.
        let custom_bg: [u8; 3] = [0x1A, 0x1A, 0x2E];
        let custom = custom_with_bg(custom_bg);
        let custom_pal = colors::resolve_palette_with_custom("system", &theme, Some(&custom));

        // Backgrounds must differ — proving the switch took effect.
        assert_ne!(
            default_bg, custom_pal.colors[0],
            "BL2507: custom profile must produce different bg than default"
        );
        assert_eq!(
            custom_pal.colors[0], custom_bg,
            "BL2507: custom bg must be #1a1a2e"
        );
    }

    /// BL2507: max 16 profiles enforced — adding a 17th returns false.
    #[test]
    fn bl2507_max_16_profiles_enforced() {
        let mut store = ProfileStore::default();
        // Default profile already exists (1). Add 15 more to reach 16.
        for i in 1..MAX_PROFILES {
            assert!(
                store.add(TerminalProfile::new(format!("Profile{}", i))),
                "BL2507: must accept profile {}",
                i
            );
        }
        assert_eq!(store.profiles.len(), MAX_PROFILES);

        // 17th must be rejected.
        assert!(
            !store.add(TerminalProfile::new("Overflow")),
            "BL2507: must reject 17th profile"
        );
        assert_eq!(store.profiles.len(), MAX_PROFILES);
    }

    /// BL2507: custom palette JSON round-trip preserves all 16 ANSI + fg/bg/cursor.
    #[test]
    fn bl2507_custom_palette_json_round_trip() {
        let mut profile = TerminalProfile::new("Custom");
        let mut cp = CustomPalette::default();
        cp.background = [0x1A, 0x1A, 0x2E];
        cp.foreground = [0xE0, 0xE0, 0xE0];
        cp.cursor = [0xFF, 0xAA, 0x00];
        for i in 0..16 {
            cp.ansi[i] = [(i * 16) as u8, (i * 8) as u8, (i * 4) as u8];
        }
        profile.custom_palette = Some(cp);

        let json = profile.to_json();
        let restored = TerminalProfile::from_json(&json).expect("must parse own JSON");

        let rcp = restored.custom_palette.expect("custom_palette must survive round-trip");
        assert_eq!(rcp.background, [0x1A, 0x1A, 0x2E]);
        assert_eq!(rcp.foreground, [0xE0, 0xE0, 0xE0]);
        assert_eq!(rcp.cursor, [0xFF, 0xAA, 0x00]);
        for i in 0..16 {
            assert_eq!(
                rcp.ansi[i],
                [(i * 16) as u8, (i * 8) as u8, (i * 4) as u8],
                "BL2507: ANSI colour {} must survive round-trip",
                i
            );
        }
    }

    /// BL2507: profile without custom_palette serializes without the field.
    #[test]
    fn bl2507_no_custom_palette_omits_field() {
        let profile = TerminalProfile::new("Plain");
        assert!(profile.custom_palette.is_none());
        let json = profile.to_json();
        assert!(
            !json.contains("custom_palette"),
            "BL2507: plain profile must not serialize custom_palette"
        );
    }

    /// BL2507: storage path uses XDG_CONFIG_HOME/sankasi-terminal/profiles.toml.
    #[test]
    fn bl2507_profiles_path_uses_xdg_config_home() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::bl3498_tests::ENV.lock().unwrap_or_else(|e| e.into_inner()); // BL3498: one test at a time owns XDG_CONFIG_HOME
        let old = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", dir.path());

        // Force re-evaluation by calling the internal path function through save/load.
        let mut store = ProfileStore::default();
        let _ = store.save();

        let expected = dir.path().join("sankasi-terminal").join("profiles.toml");
        assert!(
            expected.exists(),
            "BL2507: profiles.toml must be at $XDG_CONFIG_HOME/sankasi-terminal/profiles.toml"
        );

        match old {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }
}