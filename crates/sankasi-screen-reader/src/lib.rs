//! BL2816: Screen reader semantic roles and live announcements for Settings.
//!
//! Settings pane provides semantic roles and live announcements:
//! - Category rail uses role="tablist" with aria-selected
//! - Toggles use role="switch" with aria-checked
//! - Sliders expose aria-valuemin/max/now
//! - Changing pointer speed announces "Pointer speed 2.5" via aria-live="assertive"
//! - Section headers use role="heading" level 3

/// Semantic role identifiers matching ARIA/WAI-ARIA conventions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SemanticRole {
    /// Tab list container for category rail navigation.
    TabList,
    /// Individual tab within a tab list.
    Tab,
    /// Toggle switch control (on/off).
    Switch,
    /// Slider control with min/max/current values.
    Slider,
    /// Section heading.
    Heading,
    /// Generic button.
    Button,
    /// Text input field.
    TextField,
}

impl SemanticRole {
    /// The ARIA role string for AT-SPI/screen reader consumption.
    pub fn aria_role(&self) -> &'static str {
        match self {
            SemanticRole::TabList => "tablist",
            SemanticRole::Tab => "tab",
            SemanticRole::Switch => "switch",
            SemanticRole::Slider => "slider",
            SemanticRole::Heading => "heading",
            SemanticRole::Button => "button",
            SemanticRole::TextField => "textbox",
        }
    }
}

/// Heading level for section headers (1-6 per HTML/ARIA spec).
pub const SECTION_HEADING_LEVEL: u32 = 3;

/// Live region politeness levels for announcements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LivePoliteness {
    /// Interrupts current speech immediately (for critical value changes).
    Assertive,
    /// Waits for current speech to finish (for status updates).
    Polite,
}

impl LivePoliteness {
    /// The aria-live attribute value.
    pub fn aria_value(&self) -> &'static str {
        match self {
            LivePoliteness::Assertive => "assertive",
            LivePoliteness::Polite => "polite",
        }
    }
}

/// A live announcement to be spoken by the screen reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveAnnouncement {
    /// The text to announce.
    pub text: String,
    /// How urgently to announce it.
    pub politeness: LivePoliteness,
}

impl LiveAnnouncement {
    /// Create an assertive announcement (interrupts current speech).
    pub fn assertive(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            politeness: LivePoliteness::Assertive,
        }
    }

    /// Create a polite announcement (waits for current speech).
    pub fn polite(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            politeness: LivePoliteness::Polite,
        }
    }
}

/// Format a slider value change announcement.
/// Example: pointer speed slider at 2.5 → "Pointer speed 2.5"
pub fn format_slider_announcement(label: &str, value: f64) -> String {
    // Format with one decimal place, but drop trailing .0 for whole numbers
    if value.fract() == 0.0 {
        format!("{} {}", label, value as i64)
    } else {
        format!("{} {:.1}", label, value)
    }
}

/// Slider accessible properties exposed to screen readers.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderProperties {
    /// Minimum value.
    pub value_min: f64,
    /// Maximum value.
    pub value_max: f64,
    /// Current value.
    pub value_now: f64,
    /// Human-readable label for the slider.
    pub label: String,
}

impl SliderProperties {
    /// Create new slider properties.
    pub fn new(label: impl Into<String>, min: f64, max: f64, current: f64) -> Self {
        Self {
            value_min: min,
            value_max: max,
            value_now: current,
            label: label.into(),
        }
    }

    /// Generate the live announcement for a value change.
    pub fn change_announcement(&self) -> LiveAnnouncement {
        LiveAnnouncement::assertive(format_slider_announcement(&self.label, self.value_now))
    }

    /// Validate that current value is within [min, max].
    pub fn is_valid(&self) -> bool {
        self.value_now >= self.value_min && self.value_now <= self.value_max
    }
}

/// Toggle (switch) accessible state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToggleState {
    /// Whether the toggle is currently on.
    pub checked: bool,
    /// Human-readable label.
    pub label: String,
}

impl ToggleState {
    /// Create a new toggle state.
    pub fn new(label: impl Into<String>, checked: bool) -> Self {
        Self {
            checked,
            label: label.into(),
        }
    }

    /// The aria-checked attribute value.
    pub fn aria_checked(&self) -> &'static str {
        if self.checked { "true" } else { "false" }
    }

    /// Generate the announcement when toggled.
    pub fn toggle_announcement(&self) -> LiveAnnouncement {
        let state = if self.checked { "on" } else { "off" };
        LiveAnnouncement::polite(format!("{}, {}", self.label, state))
    }
}

/// Tab in a category rail (tablist).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabEntry {
    /// Tab identifier/name.
    pub name: String,
    /// Whether this tab is currently selected.
    pub selected: bool,
}

impl TabEntry {
    /// Create a new tab entry.
    pub fn new(name: impl Into<String>, selected: bool) -> Self {
        Self {
            name: name.into(),
            selected,
        }
    }

    /// The aria-selected attribute value.
    pub fn aria_selected(&self) -> &'static str {
        if self.selected { "true" } else { "false" }
    }
}

// ---------------------------------------------------------------------------
// BL2816: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2816_tests {
    use super::*;

    #[test]
    fn bl2816_category_rail_uses_tablist_role() {
        assert_eq!(SemanticRole::TabList.aria_role(), "tablist");
        assert_eq!(SemanticRole::Tab.aria_role(), "tab");
    }

    #[test]
    fn bl2816_toggles_use_switch_role() {
        assert_eq!(SemanticRole::Switch.aria_role(), "switch");
    }

    #[test]
    fn bl2816_sliders_use_slider_role() {
        assert_eq!(SemanticRole::Slider.aria_role(), "slider");
    }

    #[test]
    fn bl2816_section_headers_use_heading_level_3() {
        assert_eq!(SemanticRole::Heading.aria_role(), "heading");
        assert_eq!(SECTION_HEADING_LEVEL, 3, "BL2816: section headers must be level 3");
    }

    #[test]
    fn bl2816_pointer_speed_announcement_exact_phrase() {
        let announcement = format_slider_announcement("Pointer speed", 2.5);
        assert_eq!(
            announcement, "Pointer speed 2.5",
            "BL2816: must produce exact phrase 'Pointer speed 2.5'"
        );
    }

    #[test]
    fn bl2816_slider_announcement_whole_number_no_decimal() {
        let announcement = format_slider_announcement("Volume", 50.0);
        assert_eq!(announcement, "Volume 50", "BL2816: whole numbers should not have .0");
    }

    #[test]
    fn bl2816_slider_announcement_fractional_keeps_one_decimal() {
        let announcement = format_slider_announcement("Brightness", 75.5);
        assert_eq!(announcement, "Brightness 75.5");
    }

    #[test]
    fn bl2816_slider_properties_change_announcement_is_assertive() {
        let slider = SliderProperties::new("Pointer speed", 0.0, 10.0, 2.5);
        let ann = slider.change_announcement();
        assert_eq!(ann.text, "Pointer speed 2.5");
        assert_eq!(ann.politeness, LivePoliteness::Assertive);
        assert_eq!(ann.politeness.aria_value(), "assertive");
    }

    #[test]
    fn bl2816_slider_properties_validation() {
        let valid = SliderProperties::new("Test", 0.0, 10.0, 5.0);
        assert!(valid.is_valid());

        let too_low = SliderProperties::new("Test", 0.0, 10.0, -1.0);
        assert!(!too_low.is_valid());

        let too_high = SliderProperties::new("Test", 0.0, 10.0, 11.0);
        assert!(!too_high.is_valid());

        let at_min = SliderProperties::new("Test", 0.0, 10.0, 0.0);
        assert!(at_min.is_valid());

        let at_max = SliderProperties::new("Test", 0.0, 10.0, 10.0);
        assert!(at_max.is_valid());
    }

    #[test]
    fn bl2816_toggle_state_aria_checked() {
        let on = ToggleState::new("Dark mode", true);
        assert_eq!(on.aria_checked(), "true");
        assert_eq!(on.toggle_announcement().text, "Dark mode, on");

        let off = ToggleState::new("Dark mode", false);
        assert_eq!(off.aria_checked(), "false");
        assert_eq!(off.toggle_announcement().text, "Dark mode, off");
    }

    #[test]
    fn bl2816_toggle_announcement_is_polite() {
        let toggle = ToggleState::new("Wi-Fi", true);
        assert_eq!(toggle.toggle_announcement().politeness, LivePoliteness::Polite);
    }

    #[test]
    fn bl2816_tab_entry_aria_selected() {
        let selected = TabEntry::new("Mouse", true);
        assert_eq!(selected.aria_selected(), "true");

        let unselected = TabEntry::new("Keyboard", false);
        assert_eq!(unselected.aria_selected(), "false");
    }

    #[test]
    fn bl2816_mouse_tab_navigation_and_slider_flow() {
        // Simulate: screen reader navigates to Mouse tab, adjusts pointer speed to 2.5
        let mouse_tab = TabEntry::new("Mouse", true);
        assert_eq!(mouse_tab.aria_selected(), "true");
        assert_eq!(SemanticRole::Tab.aria_role(), "tab");

        // Pointer speed slider at 2.5
        let slider = SliderProperties::new("Pointer speed", 0.0, 10.0, 2.5);
        assert!(slider.is_valid());
        assert_eq!(slider.value_min, 0.0);
        assert_eq!(slider.value_max, 10.0);
        assert_eq!(slider.value_now, 2.5);

        // The announcement must contain the exact phrase
        let ann = slider.change_announcement();
        assert_eq!(ann.text, "Pointer speed 2.5");
        assert_eq!(ann.politeness.aria_value(), "assertive");
    }

    #[test]
    fn bl2816_live_politeness_aria_values() {
        assert_eq!(LivePoliteness::Assertive.aria_value(), "assertive");
        assert_eq!(LivePoliteness::Polite.aria_value(), "polite");
    }

    #[test]
    fn bl2816_all_semantic_roles_have_aria_mapping() {
        let roles = [
            SemanticRole::TabList,
            SemanticRole::Tab,
            SemanticRole::Switch,
            SemanticRole::Slider,
            SemanticRole::Heading,
            SemanticRole::Button,
            SemanticRole::TextField,
        ];
        for role in &roles {
            let aria = role.aria_role();
            assert!(!aria.is_empty(), "BL2816: {:?} must have non-empty aria role", role);
        }
    }
}