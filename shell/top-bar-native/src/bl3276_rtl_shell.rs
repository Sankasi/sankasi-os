//! BL3276: Arabic locale mirrors entire shell layout — top bar menu right-aligned,
//! launcher dock on right, dialog buttons reversed (Cancel left, Confirm right),
//! text fields use RTL paragraph direction. Layout transition on locale change
//! uses `base` (220 ms) per look-and-feel.md §9.
//!
//! This module wires `sankasi_ui::layout_direction::set_layout_direction` from
//! the current system locale on each frame, so the toolkit's `mirror_x`,
//! `mirror_rect`, and `flip_icon` helpers reflect the active direction.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Layout transition duration for locale/direction changes (look-and-feel.md §9: `base`).
pub const LAYOUT_TRANSITION_MS: u32 = 220;

/// Read the current system locale from `LANG` environment variable or
/// `~/.config/locale.conf` (`LC_ALL` > `LC_MESSAGES` > `LANG`).
/// Returns an empty string when no locale is configured.
pub fn load_locale() -> String {
    // Prefer LANG env var (set by PAM/systemd for the session).
    if let Ok(lang) = std::env::var("LANG") {
        if !lang.is_empty() && lang != "C" && lang != "POSIX" {
            return lang;
        }
    }
    // Fall back to locale.conf in XDG_CONFIG_HOME or ~/.config.
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|c| std::path::Path::new(c).is_absolute())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    let conf_path = config_dir.join("locale.conf");
    let Ok(conf) = std::fs::read_to_string(&conf_path) else {
        return String::new();
    };
    // Priority: LC_ALL > LC_MESSAGES > LANG
    for key in &["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(val) = conf.lines().find_map(|l| l.strip_prefix(&format!("{key}="))) {
            let v = val.trim();
            if !v.is_empty() && v != "C" && v != "POSIX" {
                return v.to_string();
            }
        }
    }
    String::new()
}

/// Apply the current locale's layout direction to the toolkit's thread-local
/// state. Called once per frame in `draw_bar_inner` so direction changes
/// (e.g. Settings > Region & Language) take effect without restart.
///
/// Returns `true` when the direction changed from the previous call (the
/// compositor should start a 220 ms layout transition).
pub fn apply_locale_direction() -> bool {
    use sankasi_ui::layout_direction::{direction_for_locale, layout_direction, set_layout_direction};

    let locale = load_locale();
    let new_dir = direction_for_locale(&locale);
    let old_dir = layout_direction();
    if new_dir != old_dir {
        set_layout_direction(new_dir);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_ui::layout_direction::{direction_for_locale, mirror_x, flip_icon, LayoutDirection};

    /// BL3276: ar_SA locale maps to RTL via direction_for_locale (pure, no global state).
    #[test]
    fn bl3276_arabic_locale_maps_to_rtl() {
        assert_eq!(
            direction_for_locale("ar_SA.UTF-8"),
            LayoutDirection::Rtl,
            "BL3276: ar_SA must map to RTL"
        );
        assert_eq!(
            direction_for_locale("ar-SA"),
            LayoutDirection::Rtl,
            "BL3276: ar-SA must map to RTL"
        );
    }

    /// BL3276: en_US locale maps to LTR via direction_for_locale.
    #[test]
    fn bl3276_english_locale_maps_to_ltr() {
        assert_eq!(
            direction_for_locale("en_US.UTF-8"),
            LayoutDirection::Ltr,
            "BL3276: en_US must map to LTR"
        );
    }

    /// BL3276: he_IL locale maps to RTL via direction_for_locale.
    #[test]
    fn bl3276_hebrew_locale_maps_to_rtl() {
        assert_eq!(
            direction_for_locale("he_IL.UTF-8"),
            LayoutDirection::Rtl,
            "BL3276: he_IL must map to RTL"
        );
    }

    /// BL3276: fa_IR locale maps to RTL via direction_for_locale.
    #[test]
    fn bl3276_farsi_locale_maps_to_rtl() {
        assert_eq!(
            direction_for_locale("fa_IR"),
            LayoutDirection::Rtl,
            "BL3276: fa_IR must map to RTL"
        );
    }

    /// BL3276: ur_PK locale maps to RTL via direction_for_locale.
    #[test]
    fn bl3276_urdu_locale_maps_to_rtl() {
        assert_eq!(
            direction_for_locale("ur_PK"),
            LayoutDirection::Rtl,
            "BL3276: ur_PK must map to RTL"
        );
    }

    /// BL3276: layout transition duration is 220 ms per look-and-feel.md §9.
    #[test]
    fn bl3276_layout_transition_is_220ms() {
        assert_eq!(
            LAYOUT_TRANSITION_MS, 220,
            "BL3276: layout transition must be 220 ms (base token per look-and-feel.md §9)"
        );
    }

    /// BL3276: mirror_x flips coordinates in RTL mode.
    #[test]
    fn bl3276_mirror_x_flips_in_rtl() {
        // mirror_x reads thread-local direction; set explicitly for this test.
        use sankasi_ui::layout_direction::{set_layout_direction, layout_direction};
        let saved = layout_direction();

        set_layout_direction(LayoutDirection::Rtl);
        assert_eq!(mirror_x(100, 800), 700, "BL3276: mirror_x must flip in RTL");
        assert_eq!(mirror_x(0, 800), 800, "BL3276: mirror_x(0) must be width in RTL");

        set_layout_direction(LayoutDirection::Ltr);
        assert_eq!(mirror_x(100, 800), 100, "BL3276: mirror_x must be identity in LTR");

        set_layout_direction(saved);
    }

    /// BL3276: flip_icon returns true for directional icons in RTL mode.
    #[test]
    fn bl3276_flip_icon_true_for_directional_in_rtl() {
        use sankasi_ui::layout_direction::{set_layout_direction, layout_direction};
        let saved = layout_direction();

        set_layout_direction(LayoutDirection::Rtl);
        assert!(flip_icon(true), "BL3276: directional icon must flip in RTL");
        assert!(!flip_icon(false), "BL3276: non-directional icon must not flip in RTL");

        set_layout_direction(LayoutDirection::Ltr);
        assert!(!flip_icon(true), "BL3276: directional icon must not flip in LTR");
        assert!(!flip_icon(false), "BL3276: non-directional icon must not flip in LTR");

        set_layout_direction(saved);
    }

    /// BL3276: apply_locale_direction sets direction from LANG and reports change.
    /// This test mutates global state (LANG env + thread-local direction) so it
    /// runs with --test-threads=1 semantics via explicit save/restore.
    #[test]
    fn bl3276_apply_locale_direction_wires_rtl_from_lang() {
        use sankasi_ui::layout_direction::{set_layout_direction, layout_direction};
        let saved_dir = layout_direction();
        let saved_lang = std::env::var("LANG").ok();

        // Start from LTR, set LANG to Arabic.
        set_layout_direction(LayoutDirection::Ltr);
        std::env::set_var("LANG", "ar_SA.UTF-8");
        let changed = apply_locale_direction();
        assert!(changed, "BL3276: direction must change from LTR to RTL for ar_SA");
        assert_eq!(layout_direction(), LayoutDirection::Rtl);

        // Switch back to English — direction must change back.
        std::env::set_var("LANG", "en_US.UTF-8");
        let changed_back = apply_locale_direction();
        assert!(changed_back, "BL3276: direction must change from RTL to LTR for en_US");
        assert_eq!(layout_direction(), LayoutDirection::Ltr);

        // Restore original state.
        match saved_lang {
            Some(v) => std::env::set_var("LANG", v),
            None => std::env::remove_var("LANG"),
        }
        set_layout_direction(saved_dir);
    }
}