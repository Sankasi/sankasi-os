//! BL2730: Layout direction for internationalisation — LTR (default) or RTL.
//!
//! When an RTL locale (Arabic, Hebrew, Farsi, Urdu) is active, settings panes
//! and system dialogs mirror their layout: the navigation sidebar moves to the
//! right, content flows right-to-left, and directional icons flip horizontally.
//! Non-directional icons are unchanged. Text alignment follows the Unicode
//! bidi algorithm (handled by the text shaper, not here).

use std::cell::Cell;

/// The two possible layout directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutDirection {
    /// Left-to-right (default for most locales).
    Ltr,
    /// Right-to-left (Arabic, Hebrew, Farsi, Urdu).
    Rtl,
}

impl LayoutDirection {
    /// Returns true when the direction is RTL.
    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }
}

impl Default for LayoutDirection {
    fn default() -> Self {
        Self::Ltr
    }
}

thread_local! {
    static DIRECTION: Cell<LayoutDirection> = const { Cell::new(LayoutDirection::Ltr) };
}

/// The current layout direction for this thread.
pub fn layout_direction() -> LayoutDirection {
    DIRECTION.with(|d| d.get())
}

/// Set the layout direction for this thread.
pub fn set_layout_direction(dir: LayoutDirection) {
    DIRECTION.with(|d| d.set(dir));
}

/// Well-known RTL locale prefixes (ISO 639-1 language codes).
const RTL_LANGUAGES: &[&str] = &["ar", "he", "fa", "ur"];

/// Detect whether a locale string indicates RTL layout.
///
/// Accepts formats like `"ar"`, `"ar_SA"`, `"ar-SA.UTF-8"`, `"he_IL"`.
/// Returns `LayoutDirection::Rtl` when the language prefix matches one of
/// the known RTL languages, `Ltr` otherwise.
pub fn direction_for_locale(locale: &str) -> LayoutDirection {
    // Extract the language code: everything before `_`, `-`, or `.`.
    let lang = locale
        .split(&['_', '-', '.'][..])
        .next()
        .unwrap_or("")
        .to_lowercase();
    if RTL_LANGUAGES.contains(&lang.as_str()) {
        LayoutDirection::Rtl
    } else {
        LayoutDirection::Ltr
    }
}

/// Mirror an x-coordinate within a container of given width.
///
/// In RTL mode, `mirror_x(x, w)` returns `w - x`; in LTR mode it returns `x`
/// unchanged. This is the fundamental transform for flipping horizontal
/// positions (sidebar origin, icon placement, text anchor).
pub fn mirror_x(x: i32, width: u32) -> i32 {
    if layout_direction().is_rtl() {
        width as i32 - x
    } else {
        x
    }
}

/// Mirror a rectangle's x-origin within a container of given width.
///
/// The returned rect has the same width and height but its x-origin is flipped
/// so that the rect occupies the mirrored position.
pub fn mirror_rect(x: i32, y: i32, w: u32, h: u32, container_w: u32) -> (i32, i32, u32, u32) {
    if layout_direction().is_rtl() {
        (container_w as i32 - x - w as i32, y, w, h)
    } else {
        (x, y, w, h)
    }
}

/// Whether a directional icon should be flipped horizontally.
///
/// Directional icons (back arrows, chevrons, navigation indicators) must be
/// mirrored in RTL. Non-directional icons (settings gear, Wi-Fi, battery)
/// are not. The caller passes `true` for directional icons.
pub fn flip_icon(is_directional: bool) -> bool {
    is_directional && layout_direction().is_rtl()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2730_rtl_locales_detected_correctly() {
        assert_eq!(direction_for_locale("ar"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("ar_SA"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("ar-SA.UTF-8"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("he"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("he_IL"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("fa"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("fa_IR"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("ur"), LayoutDirection::Rtl);
        assert_eq!(direction_for_locale("ur_PK"), LayoutDirection::Rtl);
    }

    #[test]
    fn bl2730_ltr_locales_remain_ltr() {
        assert_eq!(direction_for_locale("en"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale("en_US"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale("fr"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale("de_DE.UTF-8"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale("zh_CN"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale("ja"), LayoutDirection::Ltr);
        assert_eq!(direction_for_locale(""), LayoutDirection::Ltr);
    }

    #[test]
    fn bl2730_mirror_x_flips_in_rtl_and_identity_in_ltr() {
        set_layout_direction(LayoutDirection::Ltr);
        assert_eq!(mirror_x(100, 800), 100);

        set_layout_direction(LayoutDirection::Rtl);
        assert_eq!(mirror_x(100, 800), 700);
        assert_eq!(mirror_x(0, 800), 800);
        assert_eq!(mirror_x(800, 800), 0);

        // Restore default.
        set_layout_direction(LayoutDirection::Ltr);
    }

    #[test]
    fn bl2730_mirror_rect_flips_x_origin_in_rtl() {
        set_layout_direction(LayoutDirection::Rtl);
        let (mx, my, mw, mh) = mirror_rect(0, 10, 240, 600, 800);
        assert_eq!(mx, 560, "sidebar at x=0 in LTR becomes x=560 in RTL for 800px wide");
        assert_eq!(my, 10);
        assert_eq!(mw, 240);
        assert_eq!(mh, 600);

        set_layout_direction(LayoutDirection::Ltr);
        let (lx, ly, lw, lh) = mirror_rect(0, 10, 240, 600, 800);
        assert_eq!(lx, 0);
        assert_eq!(ly, 10);
        assert_eq!(lw, 240);
        assert_eq!(lh, 600);
    }

    #[test]
    fn bl2730_flip_icon_only_for_directional_in_rtl() {
        set_layout_direction(LayoutDirection::Rtl);
        assert!(flip_icon(true), "directional icon must flip in RTL");
        assert!(!flip_icon(false), "non-directional icon must not flip");

        set_layout_direction(LayoutDirection::Ltr);
        assert!(!flip_icon(true), "directional icon must not flip in LTR");
        assert!(!flip_icon(false), "non-directional icon must not flip in LTR");
    }

    #[test]
    fn bl2730_thread_local_direction_isolation() {
        set_layout_direction(LayoutDirection::Ltr);
        assert_eq!(layout_direction(), LayoutDirection::Ltr);

        set_layout_direction(LayoutDirection::Rtl);
        assert_eq!(layout_direction(), LayoutDirection::Rtl);

        // Restore for other tests.
        set_layout_direction(LayoutDirection::Ltr);
        assert_eq!(layout_direction(), LayoutDirection::Ltr);
    }
}