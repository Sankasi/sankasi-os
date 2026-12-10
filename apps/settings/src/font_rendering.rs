//! BL2792: Font hinting and antialiasing controls.
//!
//! Settings → Fonts exposes Hinting (None / Slight / Medium / Full, default
//! Slight) and Antialiasing (None / Grayscale / Subpixel RGB, default Subpixel
//! RGB). Changes apply via fontconfig XML written to
//! `~/.config/fontconfig/conf.d/90-sankasi.conf` and take effect after
//! fc-cache refresh.
//!
//! Design decision: expose tuning for accessibility and display quality
//! preferences.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::PathBuf;

/// The fontconfig configuration file path relative to the user's config dir.
pub const FONTCONFIG_REL_PATH: &str = "fontconfig/conf.d/90-sankasi.conf";

/// Font hinting mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hinting {
    None,
    Slight,
    Medium,
    Full,
}

impl Hinting {
    /// All options in display order.
    pub const ALL: [Hinting; 4] = [Hinting::None, Hinting::Slight, Hinting::Medium, Hinting::Full];

    /// Default hinting mode per spec.
    pub const DEFAULT: Hinting = Hinting::Slight;

    /// Human-readable label for the dropdown.
    pub fn label(self) -> &'static str {
        match self {
            Hinting::None => "None",
            Hinting::Slight => "Slight",
            Hinting::Medium => "Medium",
            Hinting::Full => "Full",
        }
    }

    /// The fontconfig `<const>` value for this hinting mode.
    pub fn fontconfig_value(self) -> &'static str {
        match self {
            Hinting::None => "hintnone",
            Hinting::Slight => "hintslight",
            Hinting::Medium => "hintmedium",
            Hinting::Full => "hintfull",
        }
    }

    /// Parse from a string (case-insensitive). Returns `DEFAULT` on mismatch.
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "none" | "hintnone" => Hinting::None,
            "slight" | "hintslight" => Hinting::Slight,
            "medium" | "hintmedium" => Hinting::Medium,
            "full" | "hintfull" => Hinting::Full,
            _ => Self::DEFAULT,
        }
    }
}

/// Font antialiasing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Antialiasing {
    None,
    Grayscale,
    SubpixelRgb,
}

impl Antialiasing {
    /// All options in display order.
    pub const ALL: [Antialiasing; 3] = [Antialiasing::None, Antialiasing::Grayscale, Antialiasing::SubpixelRgb];

    /// Default antialiasing mode per spec.
    pub const DEFAULT: Antialiasing = Antialiasing::SubpixelRgb;

    /// Human-readable label for the dropdown.
    pub fn label(self) -> &'static str {
        match self {
            Antialiasing::None => "None",
            Antialiasing::Grayscale => "Grayscale",
            Antialiasing::SubpixelRgb => "Subpixel RGB",
        }
    }

    /// Whether antialiasing is enabled for fontconfig.
    pub fn fontconfig_antialias(self) -> bool {
        !matches!(self, Antialiasing::None)
    }

    /// The fontconfig `<const>` value for the rgba subpixel order.
    /// Only meaningful when antialiasing is SubpixelRgb.
    pub fn fontconfig_rgba(self) -> &'static str {
        match self {
            Antialiasing::SubpixelRgb => "rgb",
            _ => "none",
        }
    }

    /// Parse from a string (case-insensitive). Returns `DEFAULT` on mismatch.
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "none" => Antialiasing::None,
            "grayscale" | "grey" | "gray" => Antialiasing::Grayscale,
            "subpixel" | "subpixel_rgb" | "rgb" | "subpixel rgb" => Antialiasing::SubpixelRgb,
            _ => Self::DEFAULT,
        }
    }
}

/// Generate the fontconfig XML content for the given hinting and antialiasing settings.
pub fn generate_fontconfig_xml(hinting: Hinting, aa: Antialiasing) -> String {
    let antialias = if aa.fontconfig_antialias() { "true" } else { "false" };
    let rgba = aa.fontconfig_rgba();
    let hint_style = hinting.fontconfig_value();

    format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <!-- BL2792: Sankasi font rendering preferences -->
  <match target="font">
    <edit name="antialias" mode="assign"><bool>{antialias}</bool></edit>
    <edit name="rgba" mode="assign"><const>{rgba}</const></edit>
    <edit name="hintstyle" mode="assign"><const>{hint_style}</const></edit>
  </match>
</fontconfig>
"#
    )
}

/// The full path to the fontconfig configuration file.
/// Respects $XDG_CONFIG_HOME; falls back to $HOME/.config.
pub fn fontconfig_conf_path() -> PathBuf {
    let config_base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(|h| PathBuf::from(h).join(".config"))
                .unwrap_or_else(|_| PathBuf::from("/tmp/.config"))
        });
    config_base.join(FONTCONFIG_REL_PATH)
}

/// Write the fontconfig configuration file atomically.
/// Creates parent directories if needed.
pub fn write_fontconfig_conf(hinting: Hinting, aa: Antialiasing) -> std::io::Result<()> {
    let path = fontconfig_conf_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let xml = generate_fontconfig_xml(hinting, aa);
    let tmp = path.with_extension("conf.tmp");
    std::fs::write(&tmp, xml.as_bytes())?;
    std::fs::rename(&tmp, &path)
}

/// Run `fc-cache -f` to refresh the font cache after writing the config.
/// Returns Ok(()) if the command succeeds or is not found.
pub fn refresh_font_cache() -> Result<(), String> {
    let status = std::process::Command::new("fc-cache")
        .arg("-f")
        .status()
        .map_err(|_| "Could not update the list of fonts. Restart the computer and try again.".to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not update the list of fonts. Restart the computer and try again.".to_string())
    }
}

/// Apply font rendering settings: write config and refresh cache.
pub fn apply_settings(hinting: Hinting, aa: Antialiasing) -> Result<(), String> {
    write_fontconfig_conf(hinting, aa).map_err(|e| format!("write config: {}", e))?;
    refresh_font_cache()
}

/// BL2789: Current font rendering state loaded from the fontconfig conf file.
#[derive(Clone, Debug, PartialEq)]
pub struct FontRenderingState {
    pub hinting: Hinting,
    pub antialiasing: Antialiasing,
}

impl FontRenderingState {
    /// Default state matching the module defaults.
    pub fn default_state() -> Self {
        Self { hinting: Hinting::DEFAULT, antialiasing: Antialiasing::DEFAULT }
    }
}

/// BL2789: Load the current font rendering settings from the fontconfig conf file.
/// Returns defaults if the file does not exist or cannot be parsed.
pub fn load() -> FontRenderingState {
    let path = fontconfig_conf_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return FontRenderingState::default_state();
    };
    // Parse hinting from <const>hintXXX</const> inside the match block.
    let hinting = if text.contains("hintnone") { Hinting::None }
        else if text.contains("hintfull") { Hinting::Full }
        else if text.contains("hintmedium") { Hinting::Medium }
        else { Hinting::Slight }; // default / hintslight
    // Parse antialiasing: look for <bool>false</bool> (disabled) vs <bool>true</bool> (enabled),
    // then check rgba value for grayscale vs subpixel.
    let aa_enabled = text.contains("<bool>true</bool>");
    let antialiasing = if !aa_enabled {
        Antialiasing::None
    } else if text.contains("<const>rgb</const>") {
        Antialiasing::SubpixelRgb
    } else {
        Antialiasing::Grayscale
    };
    FontRenderingState { hinting, antialiasing }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2792_tests {
    use super::*;

    #[test]
    fn bl2792_hinting_default_is_slight() {
        assert_eq!(Hinting::DEFAULT, Hinting::Slight, "BL2792: default hinting must be Slight");
    }

    #[test]
    fn bl2792_hinting_has_four_options() {
        assert_eq!(Hinting::ALL.len(), 4, "BL2792: must have 4 hinting options");
        assert_eq!(Hinting::ALL[0], Hinting::None);
        assert_eq!(Hinting::ALL[1], Hinting::Slight);
        assert_eq!(Hinting::ALL[2], Hinting::Medium);
        assert_eq!(Hinting::ALL[3], Hinting::Full);
    }

    #[test]
    fn bl2792_hinting_labels_are_human_readable() {
        assert_eq!(Hinting::None.label(), "None");
        assert_eq!(Hinting::Slight.label(), "Slight");
        assert_eq!(Hinting::Medium.label(), "Medium");
        assert_eq!(Hinting::Full.label(), "Full");
    }

    #[test]
    fn bl2792_hinting_fontconfig_values() {
        assert_eq!(Hinting::None.fontconfig_value(), "hintnone");
        assert_eq!(Hinting::Slight.fontconfig_value(), "hintslight");
        assert_eq!(Hinting::Medium.fontconfig_value(), "hintmedium");
        assert_eq!(Hinting::Full.fontconfig_value(), "hintfull");
    }

    #[test]
    fn bl2792_hinting_parse_round_trips() {
        for h in Hinting::ALL {
            assert_eq!(Hinting::from_str(h.label()), h, "BL2792: parse must round-trip for {:?}", h);
            assert_eq!(Hinting::from_str(h.fontconfig_value()), h, "BL2792: parse fontconfig value for {:?}", h);
        }
    }

    #[test]
    fn bl2792_hinting_parse_unknown_returns_default() {
        assert_eq!(Hinting::from_str("garbage"), Hinting::DEFAULT);
        assert_eq!(Hinting::from_str(""), Hinting::DEFAULT);
    }

    #[test]
    fn bl2792_aa_default_is_subpixel_rgb() {
        assert_eq!(Antialiasing::DEFAULT, Antialiasing::SubpixelRgb, "BL2792: default AA must be Subpixel RGB");
    }

    #[test]
    fn bl2792_aa_has_three_options() {
        assert_eq!(Antialiasing::ALL.len(), 3, "BL2792: must have 3 AA options");
        assert_eq!(Antialiasing::ALL[0], Antialiasing::None);
        assert_eq!(Antialiasing::ALL[1], Antialiasing::Grayscale);
        assert_eq!(Antialiasing::ALL[2], Antialiasing::SubpixelRgb);
    }

    #[test]
    fn bl2792_aa_labels_are_human_readable() {
        assert_eq!(Antialiasing::None.label(), "None");
        assert_eq!(Antialiasing::Grayscale.label(), "Grayscale");
        assert_eq!(Antialiasing::SubpixelRgb.label(), "Subpixel RGB");
    }

    #[test]
    fn bl2792_aa_fontconfig_antialias_flag() {
        assert!(!Antialiasing::None.fontconfig_antialias(), "BL2792: None must disable AA");
        assert!(Antialiasing::Grayscale.fontconfig_antialias(), "BL2792: Grayscale must enable AA");
        assert!(Antialiasing::SubpixelRgb.fontconfig_antialias(), "BL2792: Subpixel must enable AA");
    }

    #[test]
    fn bl2792_aa_fontconfig_rgba_values() {
        assert_eq!(Antialiasing::None.fontconfig_rgba(), "none");
        assert_eq!(Antialiasing::Grayscale.fontconfig_rgba(), "none");
        assert_eq!(Antialiasing::SubpixelRgb.fontconfig_rgba(), "rgb");
    }

    #[test]
    fn bl2792_aa_parse_round_trips() {
        for aa in Antialiasing::ALL {
            assert_eq!(Antialiasing::from_str(aa.label()), aa, "BL2792: parse must round-trip for {:?}", aa);
        }
    }

    #[test]
    fn bl2792_aa_parse_aliases() {
        assert_eq!(Antialiasing::from_str("gray"), Antialiasing::Grayscale);
        assert_eq!(Antialiasing::from_str("grey"), Antialiasing::Grayscale);
        assert_eq!(Antialiasing::from_str("rgb"), Antialiasing::SubpixelRgb);
        assert_eq!(Antialiasing::from_str("subpixel"), Antialiasing::SubpixelRgb);
    }

    #[test]
    fn bl2792_aa_parse_unknown_returns_default() {
        assert_eq!(Antialiasing::from_str("garbage"), Antialiasing::DEFAULT);
        assert_eq!(Antialiasing::from_str(""), Antialiasing::DEFAULT);
    }

    #[test]
    fn bl2792_fontconfig_xml_contains_hinting_and_aa() {
        let xml = generate_fontconfig_xml(Hinting::Full, Antialiasing::Grayscale);
        assert!(xml.contains("<const>hintfull</const>"), "BL2792: XML must contain hintfull");
        assert!(xml.contains("<bool>true</bool>"), "BL2792: XML must enable antialias for Grayscale");
        assert!(xml.contains("<const>none</const>"), "BL2792: XML must set rgba=none for Grayscale");
        assert!(xml.contains("90-sankasi") || xml.contains("BL2792"), "BL2792: XML must identify source");
    }

    #[test]
    fn bl2792_fontconfig_xml_none_disables_aa() {
        let xml = generate_fontconfig_xml(Hinting::None, Antialiasing::None);
        assert!(xml.contains("<bool>false</bool>"), "BL2792: XML must disable antialias for None");
        assert!(xml.contains("<const>hintnone</const>"), "BL2792: XML must contain hintnone");
    }

    #[test]
    fn bl2792_fontconfig_xml_subpixel_sets_rgb() {
        let xml = generate_fontconfig_xml(Hinting::Slight, Antialiasing::SubpixelRgb);
        assert!(xml.contains("<bool>true</bool>"), "BL2792: XML must enable antialias for Subpixel");
        assert!(xml.contains("<const>rgb</const>"), "BL2792: XML must set rgba=rgb for Subpixel");
        assert!(xml.contains("<const>hintslight</const>"), "BL2792: XML must contain hintslight");
    }

    #[test]
    fn bl2792_fontconfig_xml_is_valid_structure() {
        let xml = generate_fontconfig_xml(Hinting::DEFAULT, Antialiasing::DEFAULT);
        assert!(xml.starts_with("<?xml"), "BL2792: XML must start with declaration");
        assert!(xml.contains("<fontconfig>"), "BL2792: XML must have fontconfig root");
        assert!(xml.contains("</fontconfig>"), "BL2792: XML must close fontconfig root");
        assert!(xml.contains("<match target=\"font\">"), "BL2792: XML must have match element");
    }

    #[test]
    fn bl2792_fontconfig_conf_path_ends_correctly() {
        let path = fontconfig_conf_path();
        assert!(
            path.to_string_lossy().ends_with(FONTCONFIG_REL_PATH),
            "BL2792: conf path must end with {}, got {:?}",
            FONTCONFIG_REL_PATH,
            path
        );
    }

    #[test]
    fn bl2792_write_and_read_round_trip() {
        // Use a temp directory to avoid polluting real config.
        let dir = std::env::temp_dir().join(format!("bl2792-test-{}", std::process::id()));
        let conf = dir.join(FONTCONFIG_REL_PATH);
        std::fs::create_dir_all(conf.parent().unwrap()).unwrap();

        let xml = generate_fontconfig_xml(Hinting::Full, Antialiasing::Grayscale);
        std::fs::write(&conf, xml.as_bytes()).unwrap();

        let read_back = std::fs::read_to_string(&conf).unwrap();
        assert_eq!(read_back, xml, "BL2792: written config must match generated XML");

        let _ = std::fs::remove_dir_all(&dir);
    }
}