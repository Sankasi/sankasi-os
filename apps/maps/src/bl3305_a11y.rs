//! BL3305: Maps app accessibility — ARIA roles, labels, focus trapping.
//!
//! Map canvas exposes role="application" with aria-roledescription
//! "interactive map"; zoom controls have aria-label "Zoom in"/"Zoom out";
//! search results list uses role="listbox" with aria-activedescendant;
//! location permission prompt is modal with focus trapped. Motion: zoom
//! animation uses base token (220 ms) per look-and-feel.md §9.

// ---------------------------------------------------------------------------
// Constants — ARIA roles and descriptions
// ---------------------------------------------------------------------------

/// ARIA role for the map canvas.
pub const MAP_CANVAS_ROLE: &str = "application";

/// ARIA roledescription for the map canvas (announced by screen readers).
pub const MAP_CANVAS_ROLEDESCRIPTION: &str = "interactive map";

/// ARIA role for the search results list.
pub const RESULTS_LIST_ROLE: &str = "listbox";

/// ARIA role for individual search result items.
pub const RESULT_ITEM_ROLE: &str = "option";

/// ARIA role for the location permission prompt.
pub const PERMISSION_PROMPT_ROLE: &str = "dialog";

/// ARIA modal attribute for the permission prompt.
pub const PERMISSION_PROMPT_MODAL: bool = true;

// ---------------------------------------------------------------------------
// Constants — ARIA labels
// ---------------------------------------------------------------------------

/// ARIA label for the zoom-in button.
pub const ZOOM_IN_LABEL: &str = "Zoom in";

/// ARIA label for the zoom-out button.
pub const ZOOM_OUT_LABEL: &str = "Zoom out";

/// ARIA label for the search input field.
pub const SEARCH_INPUT_LABEL: &str = "Search locations";

/// ARIA label for the location permission allow button.
pub const PERMISSION_ALLOW_LABEL: &str = "Allow location access";

/// ARIA label for the location permission deny button.
pub const PERMISSION_DENY_LABEL: &str = "Deny location access";

/// Live region announcement when a search result is selected.
pub fn result_selected_announcement(place_name: &str) -> String {
    format!("{} selected", place_name)
}

/// Live region announcement when zoom level changes.
pub fn zoom_changed_announcement(zoom_level: f64) -> String {
    format!("Zoom level {:.0}", zoom_level)
}

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Zoom animation duration: base 220 ms per look-and-feel.md §9.
pub const ZOOM_ANIMATION_MS: u64 = 220;

/// Sheet slide-up duration: slow 360 ms per look-and-feel.md §9.
pub const SHEET_ANIMATION_MS: u64 = 360;

/// Focus ring transition: instant 80 ms per look-and-feel.md §9.
pub const FOCUS_RING_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Accessible element descriptors
// ---------------------------------------------------------------------------

/// An accessible element with its ARIA attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibleElement {
    /// Unique identifier for this element (used as aria-activedescendant target).
    pub id: String,
    /// ARIA role.
    pub role: String,
    /// ARIA label (human-readable name).
    pub label: String,
    /// Optional aria-roledescription.
    pub roledescription: Option<String>,
    /// Whether this element is modal (traps focus).
    pub modal: bool,
    /// Whether this element is currently focused/active.
    pub active: bool,
}

impl AccessibleElement {
    /// Create the map canvas accessible element.
    pub fn map_canvas() -> Self {
        Self {
            id: "map-canvas".into(),
            role: MAP_CANVAS_ROLE.into(),
            label: MAP_CANVAS_ROLEDESCRIPTION.into(),
            roledescription: Some(MAP_CANVAS_ROLEDESCRIPTION.into()),
            modal: false,
            active: false,
        }
    }

    /// Create the zoom-in button accessible element.
    pub fn zoom_in() -> Self {
        Self {
            id: "zoom-in".into(),
            role: "button".into(),
            label: ZOOM_IN_LABEL.into(),
            roledescription: None,
            modal: false,
            active: false,
        }
    }

    /// Create the zoom-out button accessible element.
    pub fn zoom_out() -> Self {
        Self {
            id: "zoom-out".into(),
            role: "button".into(),
            label: ZOOM_OUT_LABEL.into(),
            roledescription: None,
            modal: false,
            active: false,
        }
    }

    /// Create the search results listbox accessible element.
    pub fn results_list(active_descendant: Option<&str>) -> Self {
        Self {
            id: format!(
                "results-list{}",
                active_descendant
                    .map(|d| format!("-active-{}", d))
                    .unwrap_or_default()
            ),
            role: RESULTS_LIST_ROLE.into(),
            label: "Search results".into(),
            roledescription: None,
            modal: false,
            active: active_descendant.is_some(),
        }
    }

    /// Create a search result item accessible element.
    pub fn result_item(id: &str, name: &str, is_active: bool) -> Self {
        Self {
            id: format!("result-{}", id),
            role: RESULT_ITEM_ROLE.into(),
            label: name.into(),
            roledescription: None,
            modal: false,
            active: is_active,
        }
    }

    /// Create the location permission prompt accessible element.
    pub fn permission_prompt() -> Self {
        Self {
            id: "location-permission".into(),
            role: PERMISSION_PROMPT_ROLE.into(),
            label: "Location access required".into(),
            roledescription: None,
            modal: PERMISSION_PROMPT_MODAL,
            active: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Focus trap model
// ---------------------------------------------------------------------------

/// Manages focus trapping within a modal dialog. When active, Tab/Shift+Tab
/// cycles through the trapped elements only.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusTrap {
    /// IDs of elements within the trap, in tab order.
    pub elements: Vec<String>,
    /// Index of the currently focused element within `elements`.
    pub focused_index: usize,
    /// Whether the trap is active.
    pub active: bool,
}

impl FocusTrap {
    /// Create an inactive focus trap.
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            focused_index: 0,
            active: false,
        }
    }

    /// Activate the trap with the given focusable element IDs.
    pub fn activate(&mut self, element_ids: Vec<String>) {
        self.elements = element_ids;
        self.focused_index = 0;
        self.active = !self.elements.is_empty();
    }

    /// Deactivate the trap.
    pub fn deactivate(&mut self) {
        self.active = false;
        self.elements.clear();
        self.focused_index = 0;
    }

    /// Move focus to the next element (Tab). Wraps around.
    pub fn next(&mut self) -> Option<&str> {
        if !self.active || self.elements.is_empty() {
            return None;
        }
        self.focused_index = (self.focused_index + 1) % self.elements.len();
        Some(&self.elements[self.focused_index])
    }

    /// Move focus to the previous element (Shift+Tab). Wraps around.
    pub fn prev(&mut self) -> Option<&str> {
        if !self.active || self.elements.is_empty() {
            return None;
        }
        self.focused_index = if self.focused_index == 0 {
            self.elements.len() - 1
        } else {
            self.focused_index - 1
        };
        Some(&self.elements[self.focused_index])
    }

    /// The currently focused element ID.
    pub fn current(&self) -> Option<&str> {
        if self.active {
            self.elements.get(self.focused_index).map(|s| s.as_str())
        } else {
            None
        }
    }
}

impl Default for FocusTrap {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Search results accessibility state
// ---------------------------------------------------------------------------

/// Tracks the accessible state of the search results listbox.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultsA11y {
    /// Result items with their IDs and names.
    pub items: Vec<(String, String)>,
    /// Index of the active (highlighted) result, if any.
    pub active_index: Option<usize>,
}

impl ResultsA11y {
    /// Create an empty results accessibility state.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            active_index: None,
        }
    }

    /// Set the results list.
    pub fn set_results(&mut self, results: Vec<(String, String)>) {
        self.items = results;
        self.active_index = if self.items.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    /// Clear results.
    pub fn clear(&mut self) {
        self.items.clear();
        self.active_index = None;
    }

    /// Move active descendant down (arrow down). Wraps around.
    pub fn move_down(&mut self) -> Option<&str> {
        if self.items.is_empty() {
            return None;
        }
        self.active_index = Some(match self.active_index {
            Some(i) => (i + 1) % self.items.len(),
            None => 0,
        });
        self.active_id()
    }

    /// Move active descendant up (arrow up). Wraps around.
    pub fn move_up(&mut self) -> Option<&str> {
        if self.items.is_empty() {
            return None;
        }
        self.active_index = Some(match self.active_index {
            Some(0) => self.items.len() - 1,
            Some(i) => i - 1,
            None => self.items.len() - 1,
        });
        self.active_id()
    }

    /// The ID of the currently active descendant (for aria-activedescendant).
    pub fn active_id(&self) -> Option<&str> {
        self.active_index
            .and_then(|i| self.items.get(i))
            .map(|(id, _)| id.as_str())
    }

    /// The name of the currently active descendant (for announcements).
    pub fn active_name(&self) -> Option<&str> {
        self.active_index
            .and_then(|i| self.items.get(i))
            .map(|(_, name)| name.as_str())
    }

    /// Build the listbox accessible element with current active descendant.
    pub fn listbox_element(&self) -> AccessibleElement {
        AccessibleElement::results_list(self.active_id())
    }
}

impl Default for ResultsA11y {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3305_tests {
    use super::*;

    // -- ARIA role constants --------------------------------------------

    #[test]
    fn bl3305_map_canvas_role_is_application() {
        assert_eq!(MAP_CANVAS_ROLE, "application");
    }

    #[test]
    fn bl3305_map_canvas_roledescription() {
        assert_eq!(MAP_CANVAS_ROLEDESCRIPTION, "interactive map");
    }

    #[test]
    fn bl3305_results_list_role_is_listbox() {
        assert_eq!(RESULTS_LIST_ROLE, "listbox");
    }

    #[test]
    fn bl3305_result_item_role_is_option() {
        assert_eq!(RESULT_ITEM_ROLE, "option");
    }

    #[test]
    fn bl3305_permission_prompt_role_is_dialog() {
        assert_eq!(PERMISSION_PROMPT_ROLE, "dialog");
    }

    #[test]
    fn bl3305_permission_prompt_is_modal() {
        assert!(PERMISSION_PROMPT_MODAL);
    }

    // -- ARIA label constants -------------------------------------------

    #[test]
    fn bl3305_zoom_in_label() {
        assert_eq!(ZOOM_IN_LABEL, "Zoom in");
    }

    #[test]
    fn bl3305_zoom_out_label() {
        assert_eq!(ZOOM_OUT_LABEL, "Zoom out");
    }

    #[test]
    fn bl3305_search_input_label() {
        assert_eq!(SEARCH_INPUT_LABEL, "Search locations");
    }

    #[test]
    fn bl3305_permission_allow_label() {
        assert_eq!(PERMISSION_ALLOW_LABEL, "Allow location access");
    }

    #[test]
    fn bl3305_permission_deny_label() {
        assert_eq!(PERMISSION_DENY_LABEL, "Deny location access");
    }

    // -- Announcements --------------------------------------------------

    #[test]
    fn bl3305_result_selected_announcement_format() {
        let msg = result_selected_announcement("Tokyo Station");
        assert_eq!(msg, "Tokyo Station selected");
    }

    #[test]
    fn bl3305_zoom_changed_announcement_format() {
        let msg = zoom_changed_announcement(14.0);
        assert_eq!(msg, "Zoom level 14");
    }

    // -- Motion constants -----------------------------------------------

    #[test]
    fn bl3305_zoom_animation_is_base_220ms() {
        assert_eq!(
            ZOOM_ANIMATION_MS, 220,
            "BL3305: zoom must use base (220 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3305_sheet_animation_is_slow_360ms() {
        assert_eq!(SHEET_ANIMATION_MS, 360);
    }

    #[test]
    fn bl3305_focus_ring_is_instant_80ms() {
        assert_eq!(FOCUS_RING_MS, 80);
    }

    // -- AccessibleElement constructors ---------------------------------

    #[test]
    fn bl3305_map_canvas_element() {
        let el = AccessibleElement::map_canvas();
        assert_eq!(el.role, "application");
        assert_eq!(el.roledescription.as_deref(), Some("interactive map"));
        assert!(!el.modal);
    }

    #[test]
    fn bl3305_zoom_in_element() {
        let el = AccessibleElement::zoom_in();
        assert_eq!(el.role, "button");
        assert_eq!(el.label, "Zoom in");
        assert_eq!(el.id, "zoom-in");
    }

    #[test]
    fn bl3305_zoom_out_element() {
        let el = AccessibleElement::zoom_out();
        assert_eq!(el.role, "button");
        assert_eq!(el.label, "Zoom out");
        assert_eq!(el.id, "zoom-out");
    }

    #[test]
    fn bl3305_results_list_element_without_active() {
        let el = AccessibleElement::results_list(None);
        assert_eq!(el.role, "listbox");
        assert!(!el.active);
    }

    #[test]
    fn bl3305_results_list_element_with_active() {
        let el = AccessibleElement::results_list(Some("tokyo"));
        assert_eq!(el.role, "listbox");
        assert!(el.active);
        assert!(el.id.contains("active-tokyo"));
    }

    #[test]
    fn bl3305_result_item_element() {
        let el = AccessibleElement::result_item("tokyo", "Tokyo Station", true);
        assert_eq!(el.role, "option");
        assert_eq!(el.label, "Tokyo Station");
        assert_eq!(el.id, "result-tokyo");
        assert!(el.active);
    }

    #[test]
    fn bl3305_permission_prompt_element() {
        let el = AccessibleElement::permission_prompt();
        assert_eq!(el.role, "dialog");
        assert!(el.modal);
        assert!(el.active);
    }

    // -- FocusTrap ------------------------------------------------------

    #[test]
    fn bl3305_focus_trap_initially_inactive() {
        let trap = FocusTrap::new();
        assert!(!trap.active);
        assert!(trap.current().is_none());
    }

    #[test]
    fn bl3305_focus_trap_activate() {
        let mut trap = FocusTrap::new();
        trap.activate(vec!["allow".into(), "deny".into()]);
        assert!(trap.active);
        assert_eq!(trap.current(), Some("allow"));
    }

    #[test]
    fn bl3305_focus_trap_next_wraps() {
        let mut trap = FocusTrap::new();
        trap.activate(vec!["allow".into(), "deny".into()]);
        assert_eq!(trap.next(), Some("deny"));
        assert_eq!(trap.next(), Some("allow")); // wraps
    }

    #[test]
    fn bl3305_focus_trap_prev_wraps() {
        let mut trap = FocusTrap::new();
        trap.activate(vec!["allow".into(), "deny".into()]);
        assert_eq!(trap.prev(), Some("deny")); // wraps from 0
        assert_eq!(trap.prev(), Some("allow"));
    }

    #[test]
    fn bl3305_focus_trap_deactivate() {
        let mut trap = FocusTrap::new();
        trap.activate(vec!["allow".into()]);
        trap.deactivate();
        assert!(!trap.active);
        assert!(trap.current().is_none());
        assert!(trap.next().is_none());
    }

    #[test]
    fn bl3305_focus_trap_empty_activate() {
        let mut trap = FocusTrap::new();
        trap.activate(vec![]);
        assert!(!trap.active);
    }

    // -- ResultsA11y ----------------------------------------------------

    #[test]
    fn bl3305_results_a11y_set_results() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![
            ("tokyo".into(), "Tokyo Station".into()),
            ("osaka".into(), "Osaka Castle".into()),
        ]);
        assert_eq!(ra.items.len(), 2);
        assert_eq!(ra.active_index, Some(0));
        assert_eq!(ra.active_id(), Some("tokyo"));
    }

    #[test]
    fn bl3305_results_a11y_move_down() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![
            ("a".into(), "A".into()),
            ("b".into(), "B".into()),
            ("c".into(), "C".into()),
        ]);
        assert_eq!(ra.move_down(), Some("b"));
        assert_eq!(ra.move_down(), Some("c"));
        assert_eq!(ra.move_down(), Some("a")); // wraps
    }

    #[test]
    fn bl3305_results_a11y_move_up() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![
            ("a".into(), "A".into()),
            ("b".into(), "B".into()),
        ]);
        assert_eq!(ra.move_up(), Some("b")); // wraps from 0
        assert_eq!(ra.move_up(), Some("a"));
    }

    #[test]
    fn bl3305_results_a11y_clear() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![("x".into(), "X".into())]);
        ra.clear();
        assert!(ra.items.is_empty());
        assert!(ra.active_index.is_none());
        assert!(ra.active_id().is_none());
    }

    #[test]
    fn bl3305_results_a11y_active_name() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![("tokyo".into(), "Tokyo Station".into())]);
        assert_eq!(ra.active_name(), Some("Tokyo Station"));
    }

    #[test]
    fn bl3305_results_a11y_listbox_element() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![("tokyo".into(), "Tokyo".into())]);
        let el = ra.listbox_element();
        assert_eq!(el.role, "listbox");
        assert!(el.active);
    }

    #[test]
    fn bl3305_results_a11y_empty_move_returns_none() {
        let mut ra = ResultsA11y::new();
        assert!(ra.move_down().is_none());
        assert!(ra.move_up().is_none());
    }

    // -- Full workflow: Orca focus map, verify roledescription ----------

    #[test]
    fn bl3305_full_workflow_map_canvas_accessible() {
        let canvas = AccessibleElement::map_canvas();
        assert_eq!(canvas.role, "application");
        assert_eq!(
            canvas.roledescription.as_deref(),
            Some("interactive map"),
            "BL3305: Orca must announce 'interactive map' on focus"
        );
    }

    // -- Full workflow: click zoom in, verify label ---------------------

    #[test]
    fn bl3305_full_workflow_zoom_in_label() {
        let btn = AccessibleElement::zoom_in();
        assert_eq!(btn.label, "Zoom in");
        assert_eq!(btn.role, "button");
    }

    // -- Full workflow: search, navigate results, verify activedescendant

    #[test]
    fn bl3305_full_workflow_search_results_navigation() {
        let mut ra = ResultsA11y::new();
        ra.set_results(vec![
            ("r1".into(), "Tokyo Station".into()),
            ("r2".into(), "Tokyo Tower".into()),
            ("r3".into(), "Tokyo Dome".into()),
        ]);

        // Initial active is first result.
        assert_eq!(ra.active_id(), Some("r1"));
        assert_eq!(ra.active_name(), Some("Tokyo Station"));

        // Arrow down moves to second.
        let id = ra.move_down();
        assert_eq!(id, Some("r2"));

        // Listbox reflects active descendant.
        let lb = ra.listbox_element();
        assert!(lb.id.contains("active-r2"));

        // Announcement for selection.
        let announcement = result_selected_announcement(ra.active_name().unwrap());
        assert_eq!(announcement, "Tokyo Tower selected");
    }

    // -- Full workflow: permission prompt traps focus -------------------

    #[test]
    fn bl3305_full_workflow_permission_focus_trap() {
        let prompt = AccessibleElement::permission_prompt();
        assert!(prompt.modal, "BL3305: permission prompt must be modal");
        assert_eq!(prompt.role, "dialog");

        let mut trap = FocusTrap::new();
        trap.activate(vec!["allow".into(), "deny".into()]);
        assert!(trap.active);

        // Tab cycles through allow → deny → allow.
        assert_eq!(trap.current(), Some("allow"));
        assert_eq!(trap.next(), Some("deny"));
        assert_eq!(trap.next(), Some("allow"));

        // Shift+Tab goes back.
        assert_eq!(trap.prev(), Some("deny"));

        trap.deactivate();
        assert!(!trap.active);
    }
}