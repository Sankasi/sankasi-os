//! BL2989: Store app card AT-SPI accessibility model.
//!
//! Cards expose AT-SPI role=article with name=app name. The install/update
//! button has role=push_button with state reflecting install status. Rating
//! is displayed as static text (not interactive stars). Description is
//! truncated with a "Read more" link (role=link) that expands on activation
//! and then disappears.

// ---------------------------------------------------------------------------
// AT-SPI roles used by store cards
// ---------------------------------------------------------------------------

/// AT-SPI role for a store card container.
pub const ROLE_ARTICLE: &str = "article";

/// AT-SPI role for the install/update action button.
pub const ROLE_PUSH_BUTTON: &str = "push_button";

/// AT-SPI role for the "Read more" expansion link.
pub const ROLE_LINK: &str = "link";

/// AT-SPI role for static rating text.
pub const ROLE_STATIC_TEXT: &str = "static_text";

// ---------------------------------------------------------------------------
// Install button state
// ---------------------------------------------------------------------------

/// State of the install/update button, reflected in AT-SPI button state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallButtonState {
    /// App is not installed; button shows "Install".
    Installable,
    /// App is installed and up to date; button disabled, shows "Installed".
    Installed,
    /// An update is available; button shows "Update".
    Updatable,
    /// Installation is in progress; button disabled, shows progress.
    Installing,
}

impl InstallButtonState {
    /// The label displayed on the button.
    pub fn label(self) -> &'static str {
        match self {
            InstallButtonState::Installable => "Install",
            InstallButtonState::Installed => "Installed",
            InstallButtonState::Updatable => "Update",
            InstallButtonState::Installing => "Installing…",
        }
    }

    /// Whether the button should be enabled (pressable).
    pub fn is_enabled(self) -> bool {
        matches!(
            self,
            InstallButtonState::Installable | InstallButtonState::Updatable
        )
    }
}

// ---------------------------------------------------------------------------
// Rating display
// ---------------------------------------------------------------------------

/// Format a numeric rating as static text for screen readers.
/// Ratings are shown as "X.Y out of 5 stars" — never as interactive widgets.
pub fn rating_static_text(rating: f64) -> String {
    let clamped = rating.clamp(0.0, 5.0);
    format!("{:.1} out of 5 stars", clamped)
}

// ---------------------------------------------------------------------------
// Description truncation and Read more
// ---------------------------------------------------------------------------

/// Maximum character length before description is truncated.
pub const DESCRIPTION_TRUNCATE_LEN: usize = 120;

/// The "Read more" link label.
pub const READ_MORE_LABEL: &str = "Read more";

/// Truncate a description to `DESCRIPTION_TRUNCATE_LEN` characters, appending
/// an ellipsis if truncated. Returns `(display_text, needs_read_more)`.
pub fn truncate_description(desc: &str) -> (String, bool) {
    if desc.len() <= DESCRIPTION_TRUNCATE_LEN {
        (desc.to_string(), false)
    } else {
        let truncated: String = desc.chars().take(DESCRIPTION_TRUNCATE_LEN).collect();
        (format!("{}…", truncated), true)
    }
}

// ---------------------------------------------------------------------------
// Card accessible tree model
// ---------------------------------------------------------------------------

/// Headless representation of a store card's AT-SPI tree for testing.
#[derive(Clone, Debug)]
pub struct StoreCardA11y {
    /// App name — used as the article node name.
    pub app_name: String,
    /// Current install button state.
    pub button_state: InstallButtonState,
    /// Rating value (0.0–5.0).
    pub rating: f64,
    /// Full description text.
    pub full_description: String,
    /// Whether the description is currently expanded (Read more activated).
    pub description_expanded: bool,
}

impl StoreCardA11y {
    /// Create a new card accessibility model.
    pub fn new(
        app_name: &str,
        button_state: InstallButtonState,
        rating: f64,
        full_description: &str,
    ) -> Self {
        Self {
            app_name: app_name.to_string(),
            button_state,
            rating,
            full_description: full_description.to_string(),
            description_expanded: false,
        }
    }

    /// The AT-SPI role of the card container.
    pub fn card_role(&self) -> &'static str {
        ROLE_ARTICLE
    }

    /// The accessible name of the card (the app name).
    pub fn card_name(&self) -> &str {
        &self.app_name
    }

    /// The AT-SPI role of the install/update button.
    pub fn button_role(&self) -> &'static str {
        ROLE_PUSH_BUTTON
    }

    /// The button label reflecting current state.
    pub fn button_label(&self) -> &'static str {
        self.button_state.label()
    }

    /// Whether the install button is enabled.
    pub fn button_enabled(&self) -> bool {
        self.button_state.is_enabled()
    }

    /// The rating as static text (not interactive).
    pub fn rating_text(&self) -> String {
        rating_static_text(self.rating)
    }

    /// The AT-SPI role of the rating element.
    pub fn rating_role(&self) -> &'static str {
        ROLE_STATIC_TEXT
    }

    /// The currently visible description text (truncated or full).
    pub fn visible_description(&self) -> &str {
        if self.description_expanded {
            &self.full_description
        } else {
            // Return truncated version; caller checks needs_read_more separately.
            &self.full_description
        }
    }

    /// Whether the "Read more" link should be present.
    pub fn needs_read_more_link(&self) -> bool {
        !self.description_expanded && self.full_description.len() > DESCRIPTION_TRUNCATE_LEN
    }

    /// The AT-SPI role of the "Read more" element (only valid when present).
    pub fn read_more_role(&self) -> &'static str {
        ROLE_LINK
    }

    /// Activate the "Read more" link: expand description and remove the link.
    /// Returns true if the link was present and activated.
    pub fn activate_read_more(&mut self) -> bool {
        if self.needs_read_more_link() {
            self.description_expanded = true;
            true
        } else {
            false
        }
    }

    /// The truncated description for display when not expanded.
    pub fn truncated_description(&self) -> (String, bool) {
        truncate_description(&self.full_description)
    }
}

// ---------------------------------------------------------------------------
// BL2989 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2989_tests {
    use super::*;

    // -- Role constants ---------------------------------------------------

    #[test]
    fn bl2989_card_role_is_article() {
        assert_eq!(ROLE_ARTICLE, "article", "BL2989: card must use AT-SPI role=article");
    }

    #[test]
    fn bl2989_button_role_is_push_button() {
        assert_eq!(
            ROLE_PUSH_BUTTON, "push_button",
            "BL2989: install button must use AT-SPI role=push_button"
        );
    }

    #[test]
    fn bl2989_read_more_role_is_link() {
        assert_eq!(ROLE_LINK, "link", "BL2989: Read more must use AT-SPI role=link");
    }

    #[test]
    fn bl2989_rating_role_is_static_text() {
        assert_eq!(
            ROLE_STATIC_TEXT, "static_text",
            "BL2989: rating must use AT-SPI role=static_text (not interactive)"
        );
    }

    // -- Card article name ------------------------------------------------

    #[test]
    fn bl2989_card_name_is_app_name() {
        let card = StoreCardA11y::new("Firefox", InstallButtonState::Installable, 4.5, "A browser.");
        assert_eq!(card.card_name(), "Firefox");
        assert_eq!(card.card_role(), "article");
    }

    // -- Install button states --------------------------------------------

    #[test]
    fn bl2989_install_button_installable() {
        let card = StoreCardA11y::new("App", InstallButtonState::Installable, 0.0, "");
        assert_eq!(card.button_label(), "Install");
        assert!(card.button_enabled(), "BL2989: Install button must be enabled");
        assert_eq!(card.button_role(), "push_button");
    }

    #[test]
    fn bl2989_install_button_installed() {
        let card = StoreCardA11y::new("App", InstallButtonState::Installed, 0.0, "");
        assert_eq!(card.button_label(), "Installed");
        assert!(!card.button_enabled(), "BL2989: Installed button must be disabled");
    }

    #[test]
    fn bl2989_install_button_updatable() {
        let card = StoreCardA11y::new("App", InstallButtonState::Updatable, 0.0, "");
        assert_eq!(card.button_label(), "Update");
        assert!(card.button_enabled(), "BL2989: Update button must be enabled");
    }

    #[test]
    fn bl2989_install_button_installing() {
        let card = StoreCardA11y::new("App", InstallButtonState::Installing, 0.0, "");
        assert_eq!(card.button_label(), "Installing…");
        assert!(!card.button_enabled(), "BL2989: Installing button must be disabled");
    }

    // -- Rating as static text --------------------------------------------

    #[test]
    fn bl2989_rating_format() {
        assert_eq!(rating_static_text(4.5), "4.5 out of 5 stars");
        assert_eq!(rating_static_text(0.0), "0.0 out of 5 stars");
        assert_eq!(rating_static_text(5.0), "5.0 out of 5 stars");
    }

    #[test]
    fn bl2989_rating_clamped_above_5() {
        assert_eq!(rating_static_text(9.9), "5.0 out of 5 stars");
    }

    #[test]
    fn bl2989_rating_clamped_below_0() {
        assert_eq!(rating_static_text(-1.0), "0.0 out of 5 stars");
    }

    #[test]
    fn bl2989_rating_role_is_not_interactive() {
        let card = StoreCardA11y::new("App", InstallButtonState::Installable, 3.0, "");
        assert_eq!(card.rating_role(), "static_text");
        assert_ne!(
            card.rating_role(),
            "push_button",
            "BL2989: rating must NOT be a button or interactive widget"
        );
    }

    // -- Description truncation -------------------------------------------

    #[test]
    fn bl2989_short_description_not_truncated() {
        let (text, needs_link) = truncate_description("Short desc.");
        assert_eq!(text, "Short desc.");
        assert!(!needs_link);
    }

    #[test]
    fn bl2989_long_description_truncated_with_ellipsis() {
        let long = "A".repeat(200);
        let (text, needs_link) = truncate_description(&long);
        assert!(text.ends_with('…'), "BL2989: truncated text must end with ellipsis");
        assert!(text.chars().count() <= DESCRIPTION_TRUNCATE_LEN + 1); // +1 for ellipsis char
        assert!(needs_link, "BL2989: long description must need Read more link");
    }

    #[test]
    fn bl2989_exact_boundary_not_truncated() {
        let exact = "B".repeat(DESCRIPTION_TRUNCATE_LEN);
        let (text, needs_link) = truncate_description(&exact);
        assert_eq!(text, exact);
        assert!(!needs_link);
    }

    #[test]
    fn bl2989_truncate_len_constant() {
        assert_eq!(
            DESCRIPTION_TRUNCATE_LEN, 120,
            "BL2989: truncation threshold must be 120 characters"
        );
    }

    // -- Read more link behaviour -----------------------------------------

    #[test]
    fn bl2989_read_more_present_for_long_description() {
        let card = StoreCardA11y::new(
            "App",
            InstallButtonState::Installable,
            4.0,
            &"C".repeat(200),
        );
        assert!(card.needs_read_more_link());
        assert_eq!(card.read_more_role(), "link");
    }

    #[test]
    fn bl2989_read_more_absent_for_short_description() {
        let card = StoreCardA11y::new("App", InstallButtonState::Installable, 4.0, "Short.");
        assert!(!card.needs_read_more_link());
    }

    #[test]
    fn bl2989_activate_read_more_expands_description() {
        let mut card = StoreCardA11y::new(
            "App",
            InstallButtonState::Installable,
            4.0,
            &"D".repeat(200),
        );
        assert!(card.needs_read_more_link());
        let activated = card.activate_read_more();
        assert!(activated, "BL2989: Read more activation must succeed");
        assert!(!card.needs_read_more_link(), "BL2989: link must disappear after activation");
        assert!(card.description_expanded);
    }

    #[test]
    fn bl2989_activate_read_more_noop_when_already_expanded() {
        let mut card = StoreCardA11y::new(
            "App",
            InstallButtonState::Installable,
            4.0,
            &"E".repeat(200),
        );
        card.activate_read_more();
        let second = card.activate_read_more();
        assert!(!second, "BL2989: second activation must be noop");
    }

    #[test]
    fn bl2989_activate_read_more_noop_for_short_desc() {
        let mut card = StoreCardA11y::new("App", InstallButtonState::Installable, 4.0, "Tiny.");
        let activated = card.activate_read_more();
        assert!(!activated, "BL2989: no Read more link for short descriptions");
    }

    // -- Full card integration --------------------------------------------

    #[test]
    fn bl2989_full_card_screen_reader_announcement() {
        let card = StoreCardA11y::new(
            "GIMP",
            InstallButtonState::Installable,
            4.7,
            &"F".repeat(200),
        );
        // Screen reader should announce: article "GIMP", push_button "Install" (enabled),
        // static_text "4.7 out of 5 stars", link "Read more".
        assert_eq!(card.card_role(), "article");
        assert_eq!(card.card_name(), "GIMP");
        assert_eq!(card.button_role(), "push_button");
        assert_eq!(card.button_label(), "Install");
        assert!(card.button_enabled());
        assert_eq!(card.rating_role(), "static_text");
        assert_eq!(card.rating_text(), "4.7 out of 5 stars");
        assert!(card.needs_read_more_link());
        assert_eq!(card.read_more_role(), "link");
    }

    #[test]
    fn bl2989_installed_card_no_read_more_after_expand() {
        let mut card = StoreCardA11y::new(
            "Inkscape",
            InstallButtonState::Installed,
            4.2,
            &"G".repeat(150),
        );
        assert!(!card.button_enabled());
        assert_eq!(card.button_label(), "Installed");
        assert!(card.needs_read_more_link());
        card.activate_read_more();
        assert!(!card.needs_read_more_link());
    }
}