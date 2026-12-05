//! BL2816: Settings pane semantic roles and live announcements for screen readers.
//!
//! Category rail uses role="tablist" with aria-selected, toggles use
//! role="switch" with aria-checked, sliders expose aria-valuemin/max/now;
//! changing pointer speed announces "Pointer speed 2.5" via
//! aria-live="assertive"; section headers use role="heading" level 3.

// ---------------------------------------------------------------------------
// Constants — ARIA roles
// ---------------------------------------------------------------------------

/// Role for the category rail container.
pub const ROLE_TABLIST: &str = "tablist";

/// Role for individual category tabs.
pub const ROLE_TAB: &str = "tab";

/// Role for toggle switches.
pub const ROLE_SWITCH: &str = "switch";

/// Role for sliders (pointer speed, volume, brightness).
pub const ROLE_SLIDER: &str = "slider";

/// Role for section headers.
pub const ROLE_HEADING: &str = "heading";

/// Heading level for section headers (level 3 per spec).
pub const SECTION_HEADING_LEVEL: u32 = 3;

// ---------------------------------------------------------------------------
// Constants — aria-live regions
// ---------------------------------------------------------------------------

/// Live region politeness for immediate announcements.
pub const LIVE_ASSERTIVE: &str = "assertive";

/// Live region politeness for non-urgent updates.
pub const LIVE_POLITE: &str = "polite";

// ---------------------------------------------------------------------------
// Constants — slider ranges
// ---------------------------------------------------------------------------

/// Pointer speed minimum value.
pub const POINTER_SPEED_MIN: f64 = 0.5;

/// Pointer speed maximum value.
pub const POINTER_SPEED_MAX: f64 = 5.0;

/// Pointer speed step increment.
pub const POINTER_SPEED_STEP: f64 = 0.1;

// ---------------------------------------------------------------------------
// Semantic node model
// ---------------------------------------------------------------------------

/// A semantic accessibility node with WAI-ARIA attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct SemanticNode {
    /// Unique identifier for this node.
    pub id: String,
    /// WAI-ARIA role.
    pub role: String,
    /// Accessible name (aria-label or visible text).
    pub name: String,
    /// Whether this node is selected (aria-selected for tabs).
    pub selected: bool,
    /// Whether this node is checked (aria-checked for switches).
    pub checked: Option<bool>,
    /// Slider current value (aria-valuenow).
    pub value_now: Option<f64>,
    /// Slider minimum (aria-valuemin).
    pub value_min: Option<f64>,
    /// Slider maximum (aria-valuemax).
    pub value_max: Option<f64>,
    /// Heading level (for role="heading").
    pub heading_level: Option<u32>,
    /// Live region politeness (assertive/polite).
    pub live: Option<String>,
}

impl SemanticNode {
    /// Create a tab node for the category rail.
    pub fn tab(id: impl Into<String>, name: impl Into<String>, selected: bool) -> Self {
        Self {
            id: id.into(),
            role: ROLE_TAB.to_string(),
            name: name.into(),
            selected,
            checked: None,
            value_now: None,
            value_min: None,
            value_max: None,
            heading_level: None,
            live: None,
        }
    }

    /// Create a switch node for toggles.
    pub fn switch(id: impl Into<String>, name: impl Into<String>, checked: bool) -> Self {
        Self {
            id: id.into(),
            role: ROLE_SWITCH.to_string(),
            name: name.into(),
            selected: false,
            checked: Some(checked),
            value_now: None,
            value_min: None,
            value_max: None,
            heading_level: None,
            live: None,
        }
    }

    /// Create a slider node with value range.
    pub fn slider(
        id: impl Into<String>,
        name: impl Into<String>,
        now: f64,
        min: f64,
        max: f64,
    ) -> Self {
        Self {
            id: id.into(),
            role: ROLE_SLIDER.to_string(),
            name: name.into(),
            selected: false,
            checked: None,
            value_now: Some(now),
            value_min: Some(min),
            value_max: Some(max),
            heading_level: None,
            live: None,
        }
    }

    /// Create a section heading node.
    pub fn heading(id: impl Into<String>, name: impl Into<String>, level: u32) -> Self {
        Self {
            id: id.into(),
            role: ROLE_HEADING.to_string(),
            name: name.into(),
            selected: false,
            checked: None,
            value_now: None,
            value_min: None,
            value_max: None,
            heading_level: Some(level),
            live: None,
        }
    }

    /// Format the AT-SPI / screen reader speech output for this node.
    pub fn speech(&self) -> String {
        match self.role.as_str() {
            ROLE_TAB => {
                if self.selected {
                    format!("{}, tab, selected", self.name)
                } else {
                    format!("{}, tab", self.name)
                }
            }
            ROLE_SWITCH => {
                let state = self.checked.map(|c| if c { "on" } else { "off" }).unwrap_or("unknown");
                format!("{}, switch, {}", self.name, state)
            }
            ROLE_SLIDER => {
                if let Some(v) = self.value_now {
                    // Whole numbers render without decimal; fractional values use one decimal.
                    if v.fract() == 0.0 {
                        format!("{}, {}", self.name, v as i64)
                    } else {
                        format!("{}, {:.1}", self.name, v)
                    }
                } else {
                    self.name.clone()
                }
            }
            ROLE_HEADING => {
                let level = self.heading_level.unwrap_or(1);
                format!("{}, heading level {}", self.name, level)
            }
            _ => self.name.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Tablist container
// ---------------------------------------------------------------------------

/// The category rail as a tablist with its child tabs.
#[derive(Clone, Debug)]
pub struct TabList {
    /// Child tab nodes.
    pub tabs: Vec<SemanticNode>,
    /// Index of the currently selected tab.
    pub selected_index: usize,
}

impl TabList {
    /// Create a new tablist from category names.
    pub fn new(categories: &[&str], selected: usize) -> Self {
        let tabs = categories
            .iter()
            .enumerate()
            .map(|(i, name)| SemanticNode::tab(format!("cat-{i}"), *name, i == selected))
            .collect();
        Self {
            tabs,
            selected_index: selected,
        }
    }

    /// Select a tab by index, updating all selected states.
    pub fn select(&mut self, index: usize) {
        if index < self.tabs.len() {
            for (i, tab) in self.tabs.iter_mut().enumerate() {
                tab.selected = i == index;
            }
            self.selected_index = index;
        }
    }

    /// The role attribute for the container element.
    pub fn container_role(&self) -> &'static str {
        ROLE_TABLIST
    }
}

// ---------------------------------------------------------------------------
// Live announcement queue
// ---------------------------------------------------------------------------

/// Queued live region announcements for screen readers.
#[derive(Clone, Debug)]
pub struct LiveAnnouncer {
    /// Pending announcements (most recent last).
    pub queue: Vec<LiveMessage>,
}

/// A single live region announcement.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveMessage {
    /// The spoken text.
    pub text: String,
    /// Politeness level (assertive or polite).
    pub politeness: String,
}

impl LiveAnnouncer {
    pub fn new() -> Self {
        Self { queue: Vec::new() }
    }

    /// Queue an assertive announcement (interrupts current speech).
    pub fn announce_assertive(&mut self, text: impl Into<String>) {
        self.queue.push(LiveMessage {
            text: text.into(),
            politeness: LIVE_ASSERTIVE.to_string(),
        });
    }

    /// Queue a polite announcement (waits for current speech to finish).
    pub fn announce_polite(&mut self, text: impl Into<String>) {
        self.queue.push(LiveMessage {
            text: text.into(),
            politeness: LIVE_POLITE.to_string(),
        });
    }

    /// Drain all pending announcements (consumes them).
    pub fn drain(&mut self) -> Vec<LiveMessage> {
        std::mem::take(&mut self.queue)
    }

    /// Peek at pending announcements without consuming.
    pub fn pending(&self) -> &[LiveMessage] {
        &self.queue
    }

    /// Whether there are pending announcements.
    pub fn has_pending(&self) -> bool {
        !self.queue.is_empty()
    }
}

impl Default for LiveAnnouncer {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Pointer speed control model
// ---------------------------------------------------------------------------

/// Pointer speed slider with live announcement on change.
#[derive(Clone, Debug)]
pub struct PointerSpeedControl {
    /// Current speed value.
    pub value: f64,
    /// The semantic node representing this slider.
    pub node: SemanticNode,
}

impl PointerSpeedControl {
    pub fn new(initial: f64) -> Self {
        Self {
            value: initial.clamp(POINTER_SPEED_MIN, POINTER_SPEED_MAX),
            node: SemanticNode::slider(
                "pointer-speed",
                "Pointer speed",
                initial,
                POINTER_SPEED_MIN,
                POINTER_SPEED_MAX,
            ),
        }
    }

    /// Set a new speed value, returning the announcement text if it changed.
    pub fn set_value(&mut self, new_value: f64) -> Option<String> {
        let clamped = new_value.clamp(POINTER_SPEED_MIN, POINTER_SPEED_MAX);
        if (clamped - self.value).abs() > f64::EPSILON {
            self.value = clamped;
            self.node.value_now = Some(clamped);
            Some(format!("Pointer speed {:.1}", clamped))
        } else {
            None
        }
    }

    /// Increment by one step.
    pub fn increment(&mut self) -> Option<String> {
        self.set_value(self.value + POINTER_SPEED_STEP)
    }

    /// Decrement by one step.
    pub fn decrement(&mut self) -> Option<String> {
        self.set_value(self.value - POINTER_SPEED_STEP)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2816_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2816_tablist_role() {
        assert_eq!(ROLE_TABLIST, "tablist");
    }

    #[test]
    fn bl2816_tab_role() {
        assert_eq!(ROLE_TAB, "tab");
    }

    #[test]
    fn bl2816_switch_role() {
        assert_eq!(ROLE_SWITCH, "switch");
    }

    #[test]
    fn bl2816_slider_role() {
        assert_eq!(ROLE_SLIDER, "slider");
    }

    #[test]
    fn bl2816_heading_role() {
        assert_eq!(ROLE_HEADING, "heading");
    }

    #[test]
    fn bl2816_section_heading_level_is_3() {
        assert_eq!(SECTION_HEADING_LEVEL, 3);
    }

    #[test]
    fn bl2816_live_assertive() {
        assert_eq!(LIVE_ASSERTIVE, "assertive");
    }

    #[test]
    fn bl2816_pointer_speed_range() {
        assert!((POINTER_SPEED_MIN - 0.5).abs() < f64::EPSILON);
        assert!((POINTER_SPEED_MAX - 5.0).abs() < f64::EPSILON);
        assert!((POINTER_SPEED_STEP - 0.1).abs() < f64::EPSILON);
    }

    // -- Tab nodes --------------------------------------------------------

    #[test]
    fn bl2816_tab_node_selected_speech() {
        let node = SemanticNode::tab("mouse", "Mouse", true);
        assert_eq!(node.speech(), "Mouse, tab, selected");
    }

    #[test]
    fn bl2816_tab_node_unselected_speech() {
        let node = SemanticNode::tab("keyboard", "Keyboard", false);
        assert_eq!(node.speech(), "Keyboard, tab");
    }

    // -- Switch nodes -----------------------------------------------------

    #[test]
    fn bl2816_switch_on_speech() {
        let node = SemanticNode::switch("dark-mode", "Dark mode", true);
        assert_eq!(node.speech(), "Dark mode, switch, on");
        assert_eq!(node.checked, Some(true));
    }

    #[test]
    fn bl2816_switch_off_speech() {
        let node = SemanticNode::switch("notifications", "Notifications", false);
        assert_eq!(node.speech(), "Notifications, switch, off");
        assert_eq!(node.checked, Some(false));
    }

    // -- Slider nodes -----------------------------------------------------

    #[test]
    fn bl2816_slider_node_with_value() {
        let node = SemanticNode::slider("brightness", "Brightness", 75.0, 0.0, 100.0);
        assert_eq!(node.value_now, Some(75.0));
        assert_eq!(node.value_min, Some(0.0));
        assert_eq!(node.value_max, Some(100.0));
        assert_eq!(node.speech(), "Brightness, 75");
    }

    #[test]
    fn bl2816_slider_decimal_value_speech() {
        let node = SemanticNode::slider("ptr", "Pointer speed", 2.5, 0.5, 5.0);
        assert_eq!(node.speech(), "Pointer speed, 2.5");
    }

    // -- Heading nodes ----------------------------------------------------

    #[test]
    fn bl2816_heading_level_3_speech() {
        let node = SemanticNode::heading("section-pointer", "Pointer", SECTION_HEADING_LEVEL);
        assert_eq!(node.speech(), "Pointer, heading level 3");
        assert_eq!(node.heading_level, Some(3));
    }

    // -- Tablist container ------------------------------------------------

    #[test]
    fn bl2816_tablist_container_role() {
        let tl = TabList::new(&["Appearance", "Mouse", "Keyboard"], 1);
        assert_eq!(tl.container_role(), ROLE_TABLIST);
    }

    #[test]
    fn bl2816_tablist_initial_selection() {
        let tl = TabList::new(&["Appearance", "Mouse", "Keyboard"], 1);
        assert!(!tl.tabs[0].selected);
        assert!(tl.tabs[1].selected);
        assert!(!tl.tabs[2].selected);
        assert_eq!(tl.selected_index, 1);
    }

    #[test]
    fn bl2816_tablist_select_updates_all() {
        let mut tl = TabList::new(&["A", "B", "C"], 0);
        tl.select(2);
        assert!(!tl.tabs[0].selected);
        assert!(!tl.tabs[1].selected);
        assert!(tl.tabs[2].selected);
        assert_eq!(tl.selected_index, 2);
    }

    #[test]
    fn bl2816_tablist_select_out_of_bounds_ignored() {
        let mut tl = TabList::new(&["A", "B"], 0);
        tl.select(99);
        assert!(tl.tabs[0].selected);
        assert_eq!(tl.selected_index, 0);
    }

    // -- Live announcer ---------------------------------------------------

    #[test]
    fn bl2816_announcer_starts_empty() {
        let a = LiveAnnouncer::new();
        assert!(!a.has_pending());
        assert!(a.pending().is_empty());
    }

    #[test]
    fn bl2816_announcer_assertive_message() {
        let mut a = LiveAnnouncer::new();
        a.announce_assertive("Pointer speed 2.5");
        assert!(a.has_pending());
        assert_eq!(a.pending()[0].text, "Pointer speed 2.5");
        assert_eq!(a.pending()[0].politeness, LIVE_ASSERTIVE);
    }

    #[test]
    fn bl2816_announcer_polite_message() {
        let mut a = LiveAnnouncer::new();
        a.announce_polite("Settings saved");
        assert_eq!(a.pending()[0].politeness, LIVE_POLITE);
    }

    #[test]
    fn bl2816_announcer_drain_clears_queue() {
        let mut a = LiveAnnouncer::new();
        a.announce_assertive("msg1");
        a.announce_polite("msg2");
        let drained = a.drain();
        assert_eq!(drained.len(), 2);
        assert!(!a.has_pending());
    }

    // -- Pointer speed control --------------------------------------------

    #[test]
    fn bl2816_pointer_speed_initial_value() {
        let ctrl = PointerSpeedControl::new(2.5);
        assert!((ctrl.value - 2.5).abs() < f64::EPSILON);
        assert_eq!(ctrl.node.value_now, Some(2.5));
    }

    #[test]
    fn bl2816_pointer_speed_set_returns_announcement() {
        let mut ctrl = PointerSpeedControl::new(1.0);
        let msg = ctrl.set_value(2.5);
        assert_eq!(msg, Some("Pointer speed 2.5".to_string()));
        assert!((ctrl.value - 2.5).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2816_pointer_speed_no_change_no_announcement() {
        let mut ctrl = PointerSpeedControl::new(2.5);
        let msg = ctrl.set_value(2.5);
        assert!(msg.is_none(), "BL2816: no announcement when value unchanged");
    }

    #[test]
    fn bl2816_pointer_speed_clamped_to_range() {
        let mut ctrl = PointerSpeedControl::new(1.0);
        ctrl.set_value(99.0);
        assert!((ctrl.value - POINTER_SPEED_MAX).abs() < f64::EPSILON);
        ctrl.set_value(-10.0);
        assert!((ctrl.value - POINTER_SPEED_MIN).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2816_pointer_speed_increment() {
        let mut ctrl = PointerSpeedControl::new(2.4);
        let msg = ctrl.increment();
        assert_eq!(msg, Some("Pointer speed 2.5".to_string()));
    }

    #[test]
    fn bl2816_pointer_speed_decrement() {
        let mut ctrl = PointerSpeedControl::new(2.6);
        let msg = ctrl.decrement();
        assert_eq!(msg, Some("Pointer speed 2.5".to_string()));
    }

    // -- Full workflow: navigate Mouse tab, adjust slider -----------------

    #[test]
    fn bl2816_full_workflow_mouse_tab_navigation_and_slider() {
        // 1. Build the category rail tablist.
        let mut tablist = TabList::new(
            &["Appearance", "Mouse", "Keyboard", "Sound", "Privacy"],
            0,
        );

        // 2. Navigate to Mouse tab.
        tablist.select(1);
        assert!(tablist.tabs[1].selected);
        assert_eq!(tablist.tabs[1].speech(), "Mouse, tab, selected");

        // 3. Section heading appears.
        let heading = SemanticNode::heading("section-pointer", "Pointer", SECTION_HEADING_LEVEL);
        assert_eq!(heading.speech(), "Pointer, heading level 3");

        // 4. Pointer speed slider at initial value.
        let mut speed = PointerSpeedControl::new(1.0);
        assert_eq!(speed.node.speech(), "Pointer speed, 1");

        // 5. Adjust slider to 2.5.
        let announcement = speed.set_value(2.5);
        assert_eq!(announcement, Some("Pointer speed 2.5".to_string()));

        // 6. Announce via live region.
        let mut announcer = LiveAnnouncer::new();
        if let Some(msg) = announcement {
            announcer.announce_assertive(msg);
        }

        // 7. Verify speech log contains exact phrase.
        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert!(
            messages[0].text.contains("Pointer speed 2.5"),
            "BL2816: speech log must contain 'Pointer speed 2.5', got '{}'",
            messages[0].text
        );
        assert_eq!(messages[0].politeness, LIVE_ASSERTIVE);
    }

    // -- Full workflow: toggle switch announces state ---------------------

    #[test]
    fn bl2816_full_workflow_toggle_switch_announces_state() {
        let mut announcer = LiveAnnouncer::new();

        // Toggle dark mode on.
        let dark_mode = SemanticNode::switch("dark-mode", "Dark mode", true);
        announcer.announce_polite(dark_mode.speech());

        let messages = announcer.drain();
        assert_eq!(messages.len(), 1);
        assert!(
            messages[0].text.contains("Dark mode, switch, on"),
            "BL2816: toggle must announce state"
        );
    }

    // -- Full workflow: multiple slider adjustments -----------------------

    #[test]
    fn bl2816_full_workflow_multiple_slider_adjustments() {
        let mut speed = PointerSpeedControl::new(1.0);
        let mut announcer = LiveAnnouncer::new();

        // Step up three times.
        for _ in 0..3 {
            if let Some(msg) = speed.increment() {
                announcer.announce_assertive(msg);
            }
        }

        let messages = announcer.drain();
        assert_eq!(messages.len(), 3);
        // Final value should be 1.3.
        assert!(
            messages[2].text.contains("Pointer speed 1.3"),
            "BL2816: final announcement must be 1.3, got '{}'",
            messages[2].text
        );
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl2816_empty_tablist() {
        let tl = TabList::new(&[], 0);
        assert!(tl.tabs.is_empty());
        assert_eq!(tl.selected_index, 0);
    }

    #[test]
    fn bl2816_single_tab_always_selected() {
        let tl = TabList::new(&["Only"], 0);
        assert!(tl.tabs[0].selected);
    }
}