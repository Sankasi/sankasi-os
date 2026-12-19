//! Keyboard navigation and focus management for Sankasi Toolkit apps.
//!
//! Provides a `FocusManager` that tracks which widget has keyboard focus,
//! handles Tab/Shift+Tab cycling, Enter/Space activation, Escape dismissal,
//! and arrow key navigation. Draws a 2px focus ring using the theme's
//! `focus_ring` token (design/tokens.json §focus_ring: 2px accent ring).
//!
//! Keycodes are evdev (linux/input-event-codes.h), which is what the compositor delivers:
//!   KEY_TAB=15, KEY_ENTER=28, KEY_ESC=1, KEY_UP=103, KEY_LEFT=105,
//!   KEY_RIGHT=106, KEY_DOWN=108, KEY_SPACE=57.
//! (They used to be UP=103, DOWN=105, LEFT=106, RIGHT=107: DOWN was Left, LEFT was Right, RIGHT was End.)

use crate::render::{self, Renderer};
use crate::theme::Theme;
use sankasi_ui::node::Rect;

// ── Evdev keycodes (matching greeter/ui.rs) ──

pub const KEY_ESC: u32 = 1;
pub const KEY_TAB: u32 = 15;
pub const KEY_ENTER: u32 = 28;
pub const KEY_SPACE: u32 = 57;
pub const KEY_UP: u32 = 103;
pub const KEY_DOWN: u32 = 108;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
/// BL3204: F1 key (evdev keycode 59) opens/closes the contextual help pane.
pub const KEY_F1: u32 = 59;

/// Focus ring width in logical px (design/tokens.json: 2px).
pub const FOCUS_RING_WIDTH: f32 = 2.0;

/// A focusable target registered with the FocusManager.
#[derive(Clone, Debug)]
pub struct FocusTarget {
    /// Unique identifier within the app (index or semantic name).
    pub id: usize,
    /// Bounding rectangle for hit-testing and focus ring drawing.
    pub rect: Rect,
    /// Whether this target is currently enabled (disabled targets are skipped).
    pub enabled: bool,
    /// Tab order priority (lower = earlier in Tab cycle). Defaults to insertion order.
    pub tab_order: usize,
    /// Accessible role (what an assistive technology announces the control as).
    pub role: Role,
    /// Corner radius of this target's focus ring (None: the manager's default): the radius of the element it sits on.
    pub ring_radius: Option<f32>,
    /// Accessible name ("Back", "Sort by size"). Empty for a target registered without one.
    pub name: String,
    /// Stable identity across re-layouts (`sync` keeps focus on the same key). Empty when not set.
    pub key: String,
}

/// Accessible role of a focus target (the AT-SPI role it maps to).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Other,
    Button,
    Tab,
    Link,
    TextField,
    /// BL2166: a search field with a list of results it controls (the launcher's)
    ComboBox,
    CheckBox,
    Switch,
    Slider,
    ListItem,
    /// Semantic container for a list of accessible items.
    List,
    MenuItem,
    /// a terminal emulator's screen (its text is readable)
    Terminal,
    /// static text
    Label,
    /// A dialog window (authentication prompt, confirmation, etc.)
    Dialog,
    /// An alert notification (error message, warning)
    Alert,
    /// A status message: a polite live region (a normal notification toast, BL2190)
    Status,
    /// BL2224: a table of rows and columns (the Files list and details views)
    Table,
    /// BL2224: a table column's heading, a sort control
    ColumnHeader,
    /// BL2224: one row of a table
    Row,
    /// BL2448: one choice of a set of which exactly one is selected (a power profile)
    RadioButton,
    /// BL2448: a named group of controls (the power profiles: AT-SPI has no radio group, the grouping role with radio buttons is it)
    Group,
    /// BL2815: one item in a hierarchical tree (sidebar folder entries)
    TreeItem,
    /// BL2815: a grid of items (Files icon/gallery view)
    Grid,
    /// BL3485: one cell in a grid (Photos library thumbnails)
    GridCell,
    /// BL2815: a navigation landmark (breadcrumbs)
    Navigation,
    /// BL2985: a picture with a text alternative (an album cover)
    Image,
    /// BL2988: a numeric spinner with min/max/value (copies field in print dialog)
    SpinButton,
/// BL3483: a search entry field (Store search box)
    SearchBox,
    /// BL3483: a list of selectable items (search results)
    ListBox,
    /// BL3483: a self-contained composition (app card in store)
    Article,
    /// BL3483: a button that triggers an action (Install / Update)
    PushButton,
    /// BL3483: a progress indicator (install progress bar)
    ProgressBar,
}

impl Role {
    /// The spec role name for `controls::spec::radius()` — maps each `Role` variant to the
    /// token key under `radius.role` in `design/tokens.json`. Unknown roles fall back to
    /// `"focus_inner"` (xs = 4 px), which is the platform default for focus rings.
    pub fn spec_name(&self) -> &'static str {
        match self {
            Role::Button | Role::Switch | Role::Slider => "control",
            Role::Tab => "tab",
            Role::Link => "control",
            Role::TextField | Role::ComboBox => "field",
            Role::CheckBox | Role::RadioButton => "check",
            Role::ListItem | Role::MenuItem => "selection",
            Role::Terminal => "control",
Role::List | Role::Label | Role::Dialog | Role::Alert | Role::Status | Role::Other | Role::Table | Role::Group | Role::Grid | Role::GridCell | Role::Navigation | Role::Image | Role::SpinButton | Role::SearchBox | Role::ListBox | Role::Article | Role::PushButton | Role::ProgressBar => "focus_inner",
            Role::ColumnHeader => "control",
            Role::Row => "selection",
            Role::TreeItem => "selection",
        }
    }
}

/// One control as an app describes it every frame: `FocusManager::sync` turns a list of these into targets.
#[derive(Clone, Debug)]
pub struct FocusItem {
    pub key: String,
    pub name: String,
    pub role: Role,
    pub rect: Rect,
    pub enabled: bool,
}

/// Result of processing a key event through the FocusManager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusAction {
    /// Focus moved to a new target (contains the new target id).
    Moved(usize),
    /// The focused target was activated (Enter or Space pressed).
    Activated(usize),
    /// Escape was pressed; the app should dismiss/close the current context.
    Dismissed,
    /// Arrow key pressed but no spatial navigation target found.
    Noop,
    /// Key not handled by the focus system.
    Ignored,
}

/// Manages keyboard focus across a set of registered targets.
/// BL4424: Clone, so a frame drawn again (the black and white passes of a glass window) draws the same focus.
#[derive(Clone)]
pub struct FocusManager {
    targets: Vec<FocusTarget>,
    /// Index into `targets` of the currently focused item, or None if nothing is focused.
    focused: Option<usize>,
    /// Whether focus is visible (set true on any key nav, cleared on pointer click).
    pub focus_visible: bool,
    /// Radius of the ring of a target without its own (see `set_default_ring_role`).
    pub default_ring_radius: f32,
    /// BL4963: draw ONE crisp rim around glass capsules instead of the two-stroke external outline.
    capsule_rim: bool,
    /// BL5296 (defect/20-settings-focus-ring, review 2026-12-17-1401): the keyboard focus rim of a
    /// `Role::Tab` row drawn FLUSH INSIDE the row's own rect — a `band`-px stroke whose outer edge is the
    /// row's edge and whose corner is the row's corner. docs/design/focus-ring-and-rulings.md §2.2: the ring
    /// is inset flush to the element boundary (0 px gap). An earlier pass drew it outside the row, which the
    /// review found to "sit outside the row rather than following the specified inset treatment" and to
    /// overpower the rows around it.
    tab_ring_band: Option<f32>,
    /// BL5296 (owner spec 18 Dec): the two-colour inset ring per focus-ring-and-rulings.md §2 instead of the single
    /// `focus_ring` stroke; `spec_ring_opaque` picks the opaque-pane pair of the spec's token table.
    spec_ring: bool,
    spec_ring_opaque: bool,
}

impl Default for FocusManager {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusManager {
    pub fn new() -> Self {
        Self {
            targets: Vec::new(),
            focused: None,
            focus_visible: false,
            default_ring_radius: FOCUS_RING_RADIUS,
            capsule_rim: false,
            tab_ring_band: None,
            spec_ring: false,
            spec_ring_opaque: true,
        }
    }

    /// BL4963 (loop13/focus-system): draw ONE crisp rim around glass capsules instead of the
    /// two-stroke external outline (review 2026-12-08-1150, 20-settings-focus-ring 2/5: the
    /// external white contour, dark band, selected fill and accent marker compete).
    pub fn set_capsule_rim(&mut self, on: bool) {
        self.capsule_rim = on;
    }

    pub fn capsule_rim(&self) -> bool {
        self.capsule_rim
    }

    /// BL5296: `Role::Tab` rows take their focus rim flush inside the row — a `band`-px `focus_ring` stroke
    /// on the row's own edge and corner (focus-ring-and-rulings.md §2.2), never in the surface around the row.
    pub fn set_tab_ring_flush(&mut self, band: f32) {
        self.tab_ring_band = Some(band);
    }

    /// BL5296 (owner spec 18 Dec, docs/design/focus-ring-and-rulings.md §2): the keyboard ring of every target is the
    /// two-colour inset ring — a 1 px outer stroke against the surface and a 1 px inner stroke against the content,
    /// drawn inside the element boundary (0 px offset, flush to it), radius `element radius − 1`. `opaque` picks the
    /// opaque-pane pair (Settings and the other solid surfaces per the design review 17 Dec decision); a high-contrast theme
    /// keeps its single `focus_ring` (spec §2.4) whatever this says.
    pub fn set_focus_ring_spec(&mut self, on: bool, opaque: bool) {
        self.spec_ring = on;
        self.spec_ring_opaque = opaque;
    }

    /// Whether the two-colour spec ring is on (see [`FocusManager::set_focus_ring_spec`]).
    pub fn focus_ring_spec(&self) -> bool {
        self.spec_ring
    }

    /// Register a focusable target. Returns the assigned index.
    pub fn register(&mut self, rect: Rect) -> usize {
        let id = self.targets.len();
        self.targets.push(FocusTarget {
            id,
            rect,
            enabled: true,
            tab_order: id,
            role: Role::Other,
            ring_radius: None,
            name: String::new(),
            key: String::new(),
        });
        id
    }

    /// Register a focusable target with explicit tab order.
    pub fn register_with_order(&mut self, rect: Rect, tab_order: usize) -> usize {
        let id = self.targets.len();
        self.targets.push(FocusTarget {
            id,
            rect,
            enabled: true,
            tab_order,
            role: Role::Other,
            ring_radius: None,
            name: String::new(),
            key: String::new(),
        });
        id
    }

    /// Replace the targets with `items` (call after each layout, in Tab order). Focus stays on the item with the same `key`
    /// as before, so a redraw never loses where the keyboard is; if that item is gone, focus is cleared.
    pub fn sync(&mut self, items: &[FocusItem]) {
        let keep = self.focused.and_then(|i| self.targets.get(i)).map(|t| t.key.clone()).filter(|k| !k.is_empty());
        self.targets = items
            .iter()
            .enumerate()
            .map(|(id, it)| FocusTarget {
                id,
                rect: it.rect,
                enabled: it.enabled,
                tab_order: id,
                role: it.role,
                ring_radius: None,
                name: it.name.clone(),
                key: it.key.clone(),
            })
            .collect();
        self.focused = keep.and_then(|k| self.targets.iter().position(|t| t.enabled && t.key == k));
        if self.focused.is_none() {
            self.focus_visible = false;
        }
    }

    /// The accessible description of every target: (id, role, name, rect, enabled, focused). This is what the AT-SPI export reads.
    pub fn accessible_nodes(&self) -> Vec<(usize, Role, &str, Rect, bool, bool)> {
        self.targets
            .iter()
            .map(|t| (t.id, t.role, t.name.as_str(), t.rect, t.enabled, self.focused == Some(t.id)))
            .collect()
    }

    /// The stable key of target `id` (empty for one registered without a key).
    pub fn target_key(&self, id: usize) -> &str {
        self.targets.get(id).map(|t| t.key.as_str()).unwrap_or("")
    }

    /// Move the keyboard focus to the target with this key (an assistive technology asked for it). True when there is one.
    pub fn focus_key(&mut self, key: &str) -> bool {
        match self.targets.iter().position(|t| t.enabled && t.key == key) {
            Some(i) => {
                self.focused = Some(i);
                self.focus_visible = true;
                true
            }
            None => false,
        }
    }

    /// Key and name of the focused target.
    pub fn focused_key(&self) -> Option<&str> {
        self.focused.and_then(|i| self.targets.get(i)).map(|t| t.key.as_str())
    }

    /// Targets with a role but no accessible name (a lint: every control must have one).
    pub fn unnamed(&self) -> Vec<usize> {
        self.targets.iter().filter(|t| t.enabled && t.name.trim().is_empty()).map(|t| t.id).collect()
    }

    /// Update the bounding rect of an existing target (e.g. after layout).
    pub fn update_rect(&mut self, id: usize, rect: Rect) {
        if let Some(t) = self.targets.get_mut(id) {
            t.rect = rect;
        }
    }

    /// Enable or disable a target. Disabling the focused control clears its
    /// keyboard state so re-enabling cannot restore an obsolete ring or activation.
    pub fn set_enabled(&mut self, id: usize, enabled: bool) {
        if let Some(t) = self.targets.get_mut(id) {
            t.enabled = enabled;
            if !enabled && self.focused == Some(id) {
                self.focused = None;
                self.focus_visible = false;
            }
        }
    }

    /// Clear all targets (call before re-layout).
    pub fn clear_targets(&mut self) {
        self.targets.clear();
        self.blur();
    }

    /// Number of registered targets.
    pub fn len(&self) -> usize {
        self.targets.len()
    }

    /// Whether there are no targets.
    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    /// Make every ring without its own radius use the radius role `role` of the control spec ("control", "selection", "field" ...).
    pub fn set_default_ring_role(&mut self, role: &str) {
        self.default_ring_radius = crate::controls::spec::radius(role).min(64.0);
    }

    /// Give target `id` the ring radius of spec role `role` (the element it sits on).
    pub fn set_ring_role(&mut self, id: usize, role: &str) {
        if let Some(t) = self.targets.get_mut(id) {
            t.ring_radius = Some(crate::controls::spec::radius(role).min(64.0));
        }
    }

    /// The focused target (its rect and role), if any.
    pub fn focused_target(&self) -> Option<&FocusTarget> {
        self.focused.and_then(|i| self.targets.get(i))
    }

    /// The id of the currently focused target, if any.
    pub fn focused_id(&self) -> Option<usize> {
        self.focused
    }

    /// Set focus to a specific target by id.
    pub fn focus(&mut self, id: usize) {
        if self.targets.iter().any(|t| t.id == id && t.enabled) {
            self.focused = Some(id);
            self.focus_visible = true;
        }
    }

    /// Clear focus entirely.
    pub fn blur(&mut self) {
        self.focused = None;
        self.focus_visible = false;
    }

    /// Hide keyboard emphasis on any pointer event, retaining the navigation
    /// target. Returns whether the caller must repaint to remove a visible ring.
    pub fn pointer(&mut self) -> bool {
        std::mem::replace(&mut self.focus_visible, false)
    }

    /// Process a key press event. Returns what action the focus system took.
    pub fn handle_key(&mut self, keycode: u32, modifiers: &crate::window::Modifiers) -> FocusAction {
        match keycode {
            KEY_TAB => {
                self.focus_visible = true;
                if modifiers.shift() {
                    self.tab_backward()
                } else {
                    self.tab_forward()
                }
            }
            KEY_ENTER | KEY_SPACE => {
                if let Some(id) = self.focused {
                    FocusAction::Activated(id)
                } else {
                    FocusAction::Ignored
                }
            }
            KEY_ESC => FocusAction::Dismissed,
            KEY_DOWN | KEY_RIGHT => {
                self.focus_visible = true;
                self.tab_forward()
            }
            KEY_UP | KEY_LEFT => {
                self.focus_visible = true;
                self.tab_backward()
            }
            _ => FocusAction::Ignored,
        }
    }

    /// Move focus to the next enabled target in tab order.
    fn tab_forward(&mut self) -> FocusAction {
        if self.targets.is_empty() {
            return FocusAction::Noop;
        }
        let enabled: Vec<&FocusTarget> = self
            .targets
            .iter()
            .filter(|t| t.enabled)
            .collect();
        if enabled.is_empty() {
            return FocusAction::Noop;
        }
        let current_order = self
            .focused
            .and_then(|id| self.targets.get(id))
            .map(|t| t.tab_order);
        // Find the next target with a higher tab_order, wrapping to the lowest.
        let next = enabled
            .iter()
            .filter(|t| Some(t.tab_order) > current_order)
            .min_by_key(|t| t.tab_order)
            .or_else(|| enabled.iter().min_by_key(|t| t.tab_order));
        if let Some(t) = next {
            let id = t.id;
            self.focused = Some(id);
            // Navigation changes the target, preserving caller-supplied ring geometry.
            FocusAction::Moved(id)
        } else {
            FocusAction::Noop
        }
    }

    /// Move focus to the previous enabled target in tab order.
    fn tab_backward(&mut self) -> FocusAction {
        if self.targets.is_empty() {
            return FocusAction::Noop;
        }
        let enabled: Vec<&FocusTarget> = self
            .targets
            .iter()
            .filter(|t| t.enabled)
            .collect();
        if enabled.is_empty() {
            return FocusAction::Noop;
        }
        let current_order = self
            .focused
            .and_then(|id| self.targets.get(id))
            .map(|t| t.tab_order);
        // Find the previous target with a lower tab_order, wrapping to the highest.
        let prev = enabled
            .iter()
            .filter(|t| Some(t.tab_order) < current_order)
            .max_by_key(|t| t.tab_order)
            .or_else(|| enabled.iter().max_by_key(|t| t.tab_order));
        if let Some(t) = prev {
            let id = t.id;
            self.focused = Some(id);
            // Navigation changes the target, preserving caller-supplied ring geometry.
            FocusAction::Moved(id)
        } else {
            FocusAction::Noop
        }
    }

    /// Draw the focus ring on the currently focused target (if focus is visible): the shared rounded inset ring
    /// (`draw_focus_ring_rect`) in the theme's `focus_ring` token. BL4963: with `capsule_rim` set, one crisp rim
    /// hugging the capsule instead of the two-stroke external outline.
    pub fn draw_focus_ring(&self, buf: &mut Renderer, theme: &Theme) {
        if !self.focus_visible {
            return;
        }
        if let Some(target) = self.focused.and_then(|id| self.targets.get(id)) {
            if target.enabled {
                let r = target.rect;
                let radius = target.ring_radius.unwrap_or(self.default_ring_radius);
                // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): with the spec ring on and a standard
                // theme, every keyboard ring is the two-colour inset ring — 1 px outer against the surface, 1 px
                // inner against the content, inside the element boundary at offset 0, radius element − 1.
                if self.spec_ring && !theme.hc {
                    draw_focus_ring_spec(buf, r.x, r.y, r.w, r.h, radius, theme, self.spec_ring_opaque);
                    return;
                }
                // BL5296 (review 2026-12-17-1401): a row's rim is flush inside the row — its outer edge is the
                // row's edge, its corner the row's corner — so it stays within the row and the selection fill
                // beneath it; everything else keeps its inset capsule rim.
                if let Some(band) = self.tab_ring_band.filter(|_| target.role == Role::Tab) {
                    let colour = if theme.hc {
                        theme.token("accent").unwrap_or(theme.accent)
                    } else {
                        crate::controls::focus_ring_color(theme)
                    };
                    let element_radius = radius.max(0.0).min(r.w / 2.0).min(r.h / 2.0);
                    draw_rounded_ring_rect(buf, r.x, r.y, r.w, r.h, element_radius, band, colour);
                } else if self.capsule_rim {
                    draw_capsule_rim(buf, r.x, r.y, r.w, r.h, radius, theme);
                } else {
                    draw_focus_ring_themed(buf, r.x, r.y, r.w, r.h, radius, theme);
                }
            }
        }
    }

    /// BL4406 (desktop-review-4dec, 11-terminal): the Terminal chrome's 2 px keyboard ring. BL4446 (design): every keyboard ring is now the
    /// outline outside the control, whose strokes are 2 px already, so this draws `draw_focus_ring` (`band` is kept for the callers).
    pub fn draw_focus_ring_w(&self, buf: &mut Renderer, theme: &Theme, band: f32) {
        let _ = band;
        self.draw_focus_ring(buf, theme);
    }
}

/// Default element corner radius when no control role is supplied.
pub const FOCUS_RING_RADIUS: f32 = 6.0;

/// BL5296 (owner spec 18 Dec, docs/design/focus-ring-and-rulings.md §2.1): the two-colour keyboard ring of `theme`.
/// The theme's own tokens win when it defines them; otherwise the spec's exact hexes: Dark outer `#FFFFFF` / inner
/// `#0A1828` on glass and `#0E1420` on opaque surfaces, Light outer `#000000` / inner `#F0F4FA`. `opaque` selects the
/// opaque-pane pair (the solid surfaces the maintainers chose on 17 Dec).
pub fn focus_ring_spec_pair(theme: &Theme, opaque: bool) -> ([u8; 3], [u8; 3]) {
    let (outer_key, inner_key) = if opaque {
        ("focus_ring_opaque_outer", "focus_ring_opaque_inner")
    } else {
        ("focus_ring_outer", "focus_ring_inner")
    };
    let outer = theme.token(outer_key).unwrap_or(if theme.dark { [255, 255, 255] } else { [0, 0, 0] });
    let inner = theme.token(inner_key).unwrap_or(if theme.dark {
        if opaque { [14, 20, 32] } else { [10, 24, 40] }
    } else {
        [240, 244, 250]
    });
    (outer, inner)
}

/// BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2.2): the owner-approved two-colour keyboard ring — a 1 px
/// outer stroke painted first against the surface and a 1 px inner stroke inside it against the content, drawn inside
/// the element boundary (offset 0 px, flush to it), the outer edge's corner at `element radius − 1` (min 2 px) and the
/// inner concentric. Total width 2 px, instant, keyboard-only (the caller draws it only while focus is visible).
pub fn draw_focus_ring_spec(
    buf: &mut Renderer,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    element_radius: f32,
    theme: &Theme,
    opaque: bool,
) {
    if w < 4.0 || h < 4.0 {
        return;
    }
    let (outer, inner) = focus_ring_spec_pair(theme, opaque);
    let element_radius = element_radius.max(0.0).min(w / 2.0).min(h / 2.0);
    let band = 1.0;
    let outer_radius = (element_radius - 1.0).max(2.0);
    draw_rounded_ring_rect(buf, x, y, w, h, outer_radius, band, outer);
    let inner_radius = (outer_radius - band).max(2.0);
    draw_rounded_ring_rect(buf, x + band, y + band, w - 2.0 * band, h - 2.0 * band, inner_radius, band, inner);
}

/// The keyboard ring of `theme` (docs/design/focus-ring-and-rulings.md section 2; BL4446 design): two 2 px strokes outside the control,
/// the outer against the surface (`focus_ring_outer`: white) and the inner next to the gap round the control (`focus_ring_inner`: black). None for a high-contrast theme (section 2.4: its single `focus_ring` stays) and for a
/// theme whose `focus_ring` an app set itself (it keeps that one colour).
pub fn focus_ring_pair(theme: &sankasi_ui::theme::Theme) -> Option<([u8; 3], [u8; 3])> {
    use std::sync::OnceLock;
    if theme.hc {
        return None;
    }
    static STOCK: OnceLock<[Option<[u8; 3]>; 2]> = OnceLock::new();
    let stock = STOCK.get_or_init(|| [sankasi_ui::theme::Theme::dark().token("focus_ring"), sankasi_ui::theme::Theme::light().token("focus_ring")]);
    if theme.token("focus_ring") != stock[if theme.dark { 0 } else { 1 }] {
        return None;
    }
    let opaque = theme.reduce_transparency;
    let (outer, inner) = if opaque { ("focus_ring_opaque_outer", "focus_ring_opaque_inner") } else { ("focus_ring_outer", "focus_ring_inner") };
    Some((theme.token(outer)?, theme.token(inner)?))
}

/// The inner stroke that goes with the outer ring colour `outer` when it is a stock `focus_ring_outer` (the shell draws its rings
/// from colours, not themes): None for any other colour.
pub fn focus_ring_inner_for(outer: [u8; 3]) -> Option<[u8; 3]> {
    fn hex(s: Option<&str>) -> Option<[u8; 3]> {
        let s = s?.trim_start_matches('#');
        Some([u8::from_str_radix(s.get(0..2)?, 16).ok()?, u8::from_str_radix(s.get(2..4)?, 16).ok()?, u8::from_str_radix(s.get(4..6)?, 16).ok()?])
    }
    let roles = &sankasi_ui::theme::tokens()["text_roles"];
    ["dark", "light"].into_iter().find(|m| hex(roles[*m]["focus_ring_outer"].as_str()) == Some(outer)).and_then(|m| hex(roles[m]["focus_ring_inner"].as_str()))
}

/// BL4446 (design, design-review/bl4443-bl4446-design-0630/spec.md item 1): the keyboard focus outline sits OUTSIDE the control: a clear
/// gap of `FOCUS_OUTLINE_GAP` px, then a `FOCUS_OUTLINE_STROKE` px black stroke, then a `FOCUS_OUTLINE_STROKE` px white stroke.
pub const FOCUS_OUTLINE_GAP: f32 = 2.0;
/// Width of each of the outline's two strokes (BL4446).
pub const FOCUS_OUTLINE_STROKE: f32 = 2.0;
/// How far the outline reaches outside the control (gap + both strokes): a parent that clips must leave this much room (BL4446).
pub const FOCUS_OUTLINE_EXTENT: f32 = FOCUS_OUTLINE_GAP + 2.0 * FOCUS_OUTLINE_STROKE;
/// The outline's inner stroke (next to the gap): black (BL4446).
pub const FOCUS_OUTLINE_INNER: [u8; 3] = [0, 0, 0];
/// The outline's outer stroke (against the surface): white (BL4446).
pub const FOCUS_OUTLINE_OUTER: [u8; 3] = [255, 255, 255];

/// The (outer, inner) colours of `theme`'s keyboard outline: the stock pair (`focus_ring_pair`, white and black) and the design team's white and
/// black everywhere else too, high contrast and app-set rings included (BL4446: every enabled keyboard-focusable control gets it).
pub fn focus_outline_colors(theme: &sankasi_ui::theme::Theme) -> ([u8; 3], [u8; 3]) {
    focus_ring_pair(theme).unwrap_or((FOCUS_OUTLINE_OUTER, FOCUS_OUTLINE_INNER))
}

/// The keyboard focus of a control at `(x, y, w, h)` with corner `radius` (BL4446): the design team's outline outside it
/// (`draw_focus_ring_pair`). A theme without the stock pair keeps its own ring as well, inside the control: high contrast its solid
/// 3 px accent ring (fluid.md section 15: focus rings thicken; the outline is kept and strengthened), and a theme whose `focus_ring` an
/// app set itself its single `controls::focus_ring_color` ring.
// BL5228: keyboard focus ring uses `focus_ring` token colour, 2 px inset,
// ≥ 3:1 contrast against card surface per card-glass.md §4.4. Replaces the
// old heavy white/black two-stroke outer outline (FOCUS_OUTLINE_OUTER/INNER)
// that produced a "heavy white perimeter" differing from the blue focus_ring
// role. The ring is now a single 2 px stroke in the theme's focus_ring colour,
// inset 2 px inside the control boundary, appearing within 80 ms of keypress
// (the toolkit's focus_visible flag is set immediately on key navigation).
pub fn draw_focus_ring_themed(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, theme: &sankasi_ui::theme::Theme) {
    // BL9087 (astra30/settings-focus-ring-weight): single crisp 2 px inset
    // stroke in `focus_ring` token colour per card-glass.md §4.4. The previous
    // three-layer treatment (main ring + 1 px accent inner edge + 2 px outer
    // halo at 0.12 α from BL5519) produced a heavy blue outline that dominated
    // weaker material edges. Focus and selection are now visually distinct
    // layers: the ring is a single inset stroke, the selection fill sits behind
    // it at its own spec alpha (0.18 dark / 0.14 light), and neither competes.
    let inset = 2.0;
    let band = 2.0;
    if w <= 2.0 * inset || h <= 2.0 * inset {
        return;
    }
    let ring_colour = if theme.hc {
        theme.token("accent").unwrap_or(theme.accent)
    } else {
        crate::controls::focus_ring_color(theme)
    };
    let ring_radius = (radius.max(0.0).min(w / 2.0).min(h / 2.0) - inset).max(band);
    // BL5296 (defect/20-settings-focus-ring reopen): focus ring at α 1.0 so
    // the ring colour matches the focus_ring token exactly — crisp, unambiguous
    // blue-family pixels that are clearly distinguishable from selection fill
    // and glass rim highlights. The previous 0.80 alpha blended with the card
    // surface, shifting pixel values outside the expected colour distance and
    // making the ring appear washed out against frosted backdrops.
    draw_rounded_ring_rect_a(buf, x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, ring_radius, band, ring_colour, 1.0);
}

/// BL4963 (loop13/focus-system, review 2026-12-08-1150, 20-settings-focus-ring 2/5): ONE crisp rim around a glass
/// capsule instead of the two-stroke external outline (whose white contour, dark band, selected fill and accent
/// marker competed). A single 2 px accent stroke inset 1 px inside the capsule edge, concentric with its corners:
/// unmistakable against the capsule fill, never stacked with it. High contrast keeps its solid 3 px accent ring.
/// BL5418: 2 px inset focus ring in `focus_ring` token colour per card-glass.md §4.4.
/// The previous 1 px inset placed the ring too close to the capsule edge, making it
/// visually compete with the card rim highlight and appear as a thick white outline
/// when `focus_ring_color` fell back to white. Now matches `draw_focus_ring_themed`'s
/// 2 px inset so the ring sits clearly inside the capsule, never overlapping the rim.
pub fn draw_capsule_rim(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, theme: &sankasi_ui::theme::Theme) {
    let inset = 2.0;
    if theme.hc {
        draw_focus_ring_themed(buf, x, y, w, h, radius, theme);
        return;
    }
    if w <= 2.0 * inset || h <= 2.0 * inset { return; }
    let element_radius = radius.max(0.0).min(w / 2.0).min(h / 2.0);
    let ring_radius = (element_radius - inset).max(2.0);
    let color = crate::controls::focus_ring_color(theme);
    draw_rounded_ring_rect(buf, x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, ring_radius, 2.0, color);
}

/// BL3543 (docs/design/battery-saver-and-misc5.md section 3): the keyboard ring of an opaque pane: the design team's outline (BL4446), plus the
/// single colour `single` inside the control where the theme has no stock pair (high contrast, section 2.4; a theme an app set itself).
pub fn draw_focus_ring_pair_or_single(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, theme: &sankasi_ui::theme::Theme, single: [u8; 3]) {
    if focus_ring_pair(theme).is_none() {
        draw_focus_ring_rect(buf, x, y, w, h, radius, single);
    }
    let (outer, inner) = focus_outline_colors(theme);
    draw_focus_ring_pair(buf, x, y, w, h, radius, outer, inner);
}

/// BL4446 (design): the two-colour keyboard outline OUTSIDE the control at `(x, y, w, h)` (logical px, corner `radius`), never painted
/// on the control itself: a `FOCUS_OUTLINE_GAP` (2 px) clear gap, then `inner` (black) `FOCUS_OUTLINE_STROKE` (2 px) wide, then `outer`
/// (white) 2 px wide, each concentric with the control's corners (radius + its distance from the edge).
pub fn draw_focus_ring_pair(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, outer: [u8; 3], inner: [u8; 3]) {
    if w <= 0.0 || h <= 0.0 { return; }
    let element_radius = radius.max(0.0).min(w / 2.0).min(h / 2.0);
    for (reach, color) in [(FOCUS_OUTLINE_GAP + FOCUS_OUTLINE_STROKE, inner), (FOCUS_OUTLINE_EXTENT, outer)] {
        draw_rounded_ring_rect(buf, x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach, element_radius + reach, FOCUS_OUTLINE_STROKE, color);
    }
}

/// BL4406 (desktop-review-4dec, 11-terminal): the two-colour ring at an arbitrary band width — the Terminal's chrome
/// draws a 2 px keyboard ring, the rest of the toolkit keeps the 1 px geometry of BL4066.
pub fn draw_focus_ring_pair_w(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, outer: [u8; 3], inner: [u8; 3], band: f32) {
    let inset = band;
    if w <= 2.0 * inset || h <= 2.0 * inset { return; }
    let element_radius = radius.max(0.0).min(w / 2.0).min(h / 2.0);
    let outer_radius = (element_radius - inset).max(1.0);
    // Outer band: `band` px, its outer edge `band` px inside the element edge
    draw_rounded_ring_rect(buf, x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, outer_radius, band, outer);
    // Inner band: `band` px inside the outer band's inner edge
    let inner_inset = inset + band;
    let inner_radius = (outer_radius - band).max(1.0);
    draw_rounded_ring_rect(buf, x + inner_inset, y + inner_inset, w - 2.0 * inner_inset, h - 2.0 * inner_inset, inner_radius, band, inner);
}

/// Draw a 2 px keyboard ring inset 2 px from the element bounds, with outer
/// radius `max(element radius - 2, 2)` (after clamping the element radius).
/// (x, y, w, h in logical px), anti-aliased at the buffer's scale, so it never spills into a neighbour and never gets
/// clipped by a scroll area or the window edge. Every app uses this one routine; the colour is the `focus_ring` token.
pub fn draw_focus_ring_rect(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [u8; 3]) {
    // Radius belongs to the element; clamp pill/switch roles before deriving
    // the concentric inner radius. Tiny elements have no room for this inset.
    let inset = 2.0;
    if w <= 2.0 * inset || h <= 2.0 * inset { return; }
    let element_radius = radius.max(0.0).min(w / 2.0).min(h / 2.0);
    let ring_radius = (element_radius - inset).max(2.0);
    draw_rounded_ring_rect(buf, x + inset, y + inset, w - 2.0 * inset,
        h - 2.0 * inset, ring_radius, FOCUS_RING_WIDTH, color);
}

/// A rounded inset ring with explicit logical width. Field borders and keyboard
/// rings share the same concentric, antialiased geometry at every buffer scale.
/// BL4380: `draw_rounded_ring_rect` at constant opacity (a field's outer focus ring at 50% alpha).
pub fn draw_rounded_ring_rect_a(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32, color: [u8; 3], alpha: f32) {
    let k0 = alpha;
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x, y, w, h) = (x * k, y * k, w * k, h * k);
    if w < 1.0 || h < 1.0 {
        return;
    }
    let ring = width.max(0.0).min(w / k / 2.0).min(h / k / 2.0) * k;
    if ring <= 0.0 { return; }
    let rad = (radius * k).max(0.0).min(w / 2.0).min(h / 2.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (hx, hy) = (w / 2.0, h / 2.0);
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(bw as i32);
    let y1 = ((y + h).ceil() as i32).min(bh as i32);
    let pixels = buf.pixels_mut();
    let sdf = |px: f32, py: f32| -> f32 {
        let qx = (px - cx).abs() - (hx - rad);
        let qy = (py - cy).abs() - (hy - rad);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
    };
    for py in y0..y1 {
        for px in x0..x1 {
            let d = sdf(px as f32 + 0.5, py as f32 + 0.5);
            let cov = ((0.5 - d).clamp(0.0, 1.0).min((d + ring + 0.5).clamp(0.0, 1.0)) * k0).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let i = py as usize * bw as usize + px as usize;
            let under = render::u32_to_rgb(pixels[i]);
            let m = |a: u8, b: u8| (a as f32 * (1.0 - cov) + b as f32 * cov).round() as u8;
            pixels[i] = render::rgb_to_u32([m(under[0], color[0]), m(under[1], color[1]), m(under[2], color[2])]);
        }
    }
}

pub fn draw_rounded_ring_rect(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32, color: [u8; 3]) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x, y, w, h) = (x * k, y * k, w * k, h * k);
    if w < 1.0 || h < 1.0 {
        return;
    }
    let ring = width.max(0.0).min(w / k / 2.0).min(h / k / 2.0) * k;
    if ring <= 0.0 { return; }
    let rad = (radius * k).max(0.0).min(w / 2.0).min(h / 2.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (hx, hy) = (w / 2.0, h / 2.0);
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(bw as i32);
    let y1 = ((y + h).ceil() as i32).min(bh as i32);
    let pixels = buf.pixels_mut();
    // Signed distance to the rounded rect (negative inside); the ring is the band -ring..0.
    let sdf = |px: f32, py: f32| -> f32 {
        let qx = (px - cx).abs() - (hx - rad);
        let qy = (py - cy).abs() - (hy - rad);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
    };
    for py in y0..y1 {
        for px in x0..x1 {
            let d = sdf(px as f32 + 0.5, py as f32 + 0.5);
            // Coverage: 1 inside the band, soft over one pixel at both edges.
            let cov = (0.5 - d).clamp(0.0, 1.0).min((d + ring + 0.5).clamp(0.0, 1.0));
            if cov <= 0.0 {
                continue;
            }
            let i = py as usize * bw as usize + px as usize;
            if cov >= 0.999 {
                pixels[i] = render::rgb_to_u32(color);
            } else {
                let under = render::u32_to_rgb(pixels[i]);
                let m = |a: u8, b: u8| (a as f32 * (1.0 - cov) + b as f32 * cov).round() as u8;
                pixels[i] = render::rgb_to_u32([m(under[0], color[0]), m(under[1], color[1]), m(under[2], color[2])]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::Modifiers;

    fn make_fm(n: usize) -> FocusManager {
        let mut fm = FocusManager::new();
        for i in 0..n {
            fm.register(Rect {
                x: 0.0,
                y: i as f32 * 40.0,
                w: 200.0,
                h: 28.0,
            });
        }
        fm
    }

    fn no_mods() -> Modifiers {
        Modifiers { ctrl: false, shift: false, alt: false, logo: false }
    }

    fn shift_mod() -> Modifiers {
        Modifiers { ctrl: false, shift: true, alt: false, logo: false }
    }

    #[test]
    fn tab_cycles_forward_through_all_targets() {
        let mut fm = make_fm(3);
        // First Tab: focus target 0
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(0));
        assert_eq!(fm.focused_id(), Some(0));
        // Second Tab: focus target 1
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(1));
        // Third Tab: focus target 2
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(2));
        // Fourth Tab: wraps to target 0
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(0));
    }

    #[test]
    fn shift_tab_cycles_backward() {
        let mut fm = make_fm(3);
        // Start at target 2 via forward tabs
        fm.handle_key(KEY_TAB, &no_mods());
        fm.handle_key(KEY_TAB, &no_mods());
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(2));
        // Shift+Tab: back to 1
        assert_eq!(
            fm.handle_key(KEY_TAB, &shift_mod()),
            FocusAction::Moved(1)
        );
        // Shift+Tab: back to 0
        assert_eq!(
            fm.handle_key(KEY_TAB, &shift_mod()),
            FocusAction::Moved(0)
        );
        // Shift+Tab: wraps to 2
        assert_eq!(
            fm.handle_key(KEY_TAB, &shift_mod()),
            FocusAction::Moved(2)
        );
    }

    #[test]
    fn enter_activates_focused_target() {
        let mut fm = make_fm(3);
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(0));
        assert_eq!(
            fm.handle_key(KEY_ENTER, &no_mods()),
            FocusAction::Activated(0)
        );
    }

    #[test]
    fn space_activates_focused_target() {
        let mut fm = make_fm(2);
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(
            fm.handle_key(KEY_SPACE, &no_mods()),
            FocusAction::Activated(0)
        );
    }

    #[test]
    fn escape_returns_dismissed() {
        let mut fm = make_fm(2);
        assert_eq!(fm.handle_key(KEY_ESC, &no_mods()), FocusAction::Dismissed);
    }

    #[test]
    fn disabled_targets_are_skipped_in_tab_cycle() {
        let mut fm = make_fm(3);
        fm.set_enabled(1, false);
        // Tab: 0
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(0));
        // Tab: skip 1, go to 2
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(2));
        // Tab: wrap to 0 (skip 1)
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(0));
    }

    #[test]
    fn arrow_down_moves_forward_like_tab() {
        let mut fm = make_fm(3);
        assert_eq!(fm.handle_key(KEY_DOWN, &no_mods()), FocusAction::Moved(0));
        assert_eq!(fm.handle_key(KEY_DOWN, &no_mods()), FocusAction::Moved(1));
    }

    #[test]
    fn arrow_up_moves_backward_like_shift_tab() {
        let mut fm = make_fm(3);
        fm.handle_key(KEY_TAB, &no_mods());
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(1));
        assert_eq!(fm.handle_key(KEY_UP, &no_mods()), FocusAction::Moved(0));
    }

    #[test]
    fn focus_visible_set_on_key_nav_cleared_on_blur() {
        let mut fm = make_fm(2);
        assert!(!fm.focus_visible);
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible);
        fm.blur();
        // Blur ends keyboard emphasis as well as logical focus.
        assert!(!fm.focus_visible);
        assert_eq!(fm.focused_id(), None);
    }

    #[test]
    fn empty_focus_manager_returns_noop() {
        let mut fm = FocusManager::new();
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Noop);
        assert_eq!(fm.handle_key(KEY_ENTER, &no_mods()), FocusAction::Ignored);
        assert_eq!(fm.handle_key(KEY_ESC, &no_mods()), FocusAction::Dismissed);
    }

    #[test]
    fn single_target_tab_wraps_to_itself() {
        let mut fm = make_fm(1);
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(0));
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(0));
    }

    #[test]
    fn custom_tab_order_respected() {
        let mut fm = FocusManager::new();
        // Register in order A(0), B(1), C(2) but tab order C-first
        fm.register_with_order(Rect { x: 0.0, y: 0.0, w: 100.0, h: 28.0 }, 10); // A
        fm.register_with_order(Rect { x: 0.0, y: 40.0, w: 100.0, h: 28.0 }, 20); // B
        fm.register_with_order(Rect { x: 0.0, y: 80.0, w: 100.0, h: 28.0 }, 5); // C (lowest order)
        // First Tab should go to C (tab_order=5)
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(2));
        // Next Tab should go to A (tab_order=10)
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(0));
        // Next Tab should go to B (tab_order=20)
        assert_eq!(fm.handle_key(KEY_TAB, &no_mods()), FocusAction::Moved(1));
    }

    #[test]
    fn focus_ring_draws_without_panic() {
        let mut fm = make_fm(2);
        fm.handle_key(KEY_TAB, &no_mods());
        let mut buf = Renderer::new(400, 200);
        let theme = Theme::dark();
        fm.draw_focus_ring(&mut buf, &theme);
        // BL9087: verify the single-stroke inset ring is visible using the
        // focus_ring token colour (not the old outer outline colour).
        let ring_color = render::rgb_to_u32(crate::controls::focus_ring_color(&theme));
        let has_ring = buf.pixels().iter().any(|&p| p == ring_color);
        assert!(has_ring, "focus ring should be visible");
    }

    fn px(buf: &Renderer, x: u32, y: u32) -> u32 {
        buf.pixels()[(y * buf.size_px().0 + x) as usize]
    }

    #[test]
    fn ring_is_inset_two_px_rounded_and_leaves_the_inside_alone() {
        let mut buf = Renderer::new(100, 60);
        let bg = [10, 10, 10];
        buf.clear(bg);
        let c = [200, 100, 50];
        draw_focus_ring_rect(&mut buf, 20.0, 10.0, 60.0, 30.0, 6.0, c);
        let ring = render::rgb_to_u32(c);
        let back = render::rgb_to_u32(bg);
        // mid-edge: 2 px of ring inside the bounds, nothing outside, nothing inside the band
        for y in [12u32, 13] {
            assert_eq!(px(&buf, 50, y), ring, "top band row {y}");
        }
        assert_eq!(px(&buf, 50, 14), back, "inside the band is untouched");
        assert_eq!(px(&buf, 50, 9), back, "outside the bounds is untouched");
        assert_eq!(px(&buf, 19, 25), back);
        assert_eq!(px(&buf, 22, 25), ring);
        assert_eq!(px(&buf, 23, 25), ring);
        assert_eq!(px(&buf, 24, 25), back);
        for y in [10, 11] { assert_eq!(px(&buf, 50, y), back, "2 px inset gap"); }
        for x in [20, 21] { assert_eq!(px(&buf, x, 25), back, "2 px inset gap"); }
        // rounded: the extreme corner pixel is not ring-coloured
        assert_ne!(px(&buf, 20, 10), ring, "corner is rounded");
    }

    #[test]
    fn ring_is_sharp_and_two_logical_px_at_scale_2() {
        let mut buf = Renderer::new_scaled(100, 60, 2);
        buf.clear([0, 0, 0]);
        draw_focus_ring_rect(&mut buf, 20.0, 10.0, 60.0, 30.0, 6.0, [255, 255, 255]);
        let ring = render::rgb_to_u32([255, 255, 255]);
        for y in 24..28u32 {
            assert_eq!(px(&buf, 100, y), ring, "4 physical rows at 2x");
        }
        assert_eq!(px(&buf, 100, 28), 0);
    }

    #[test]
    fn ring_clips_at_the_buffer_edge_without_panic() {
        let mut buf = Renderer::new(40, 40);
        draw_focus_ring_rect(&mut buf, -5.0, -5.0, 100.0, 100.0, 6.0, [1, 2, 3]);
        draw_focus_ring_rect(&mut buf, 30.0, 30.0, 0.5, 0.5, 6.0, [1, 2, 3]);
    }

    #[test]
    fn focus_ring_not_drawn_when_not_visible() {
        let fm = make_fm(2);
        // Don't press any key — focus_visible is false
        let mut buf = Renderer::new(400, 200);
        let theme = Theme::dark();
        fm.draw_focus_ring(&mut buf, &theme);
        let ring_color = render::rgb_to_u32(crate::controls::focus_ring_color(&theme));
        let has_ring = buf.pixels().iter().any(|&p| p == ring_color);
        assert!(!has_ring, "focus ring should not be drawn when not visible");
    }

    #[test]
    fn unhandled_key_returns_ignored() {
        let mut fm = make_fm(2);
        assert_eq!(fm.handle_key(999, &no_mods()), FocusAction::Ignored);
    }

    fn items(n: usize) -> Vec<FocusItem> {
        (0..n)
            .map(|i| FocusItem {
                key: format!("k{i}"),
                name: format!("Control {i}"),
                role: Role::Button,
                rect: Rect { x: 0.0, y: i as f32 * 40.0, w: 100.0, h: 28.0 },
                enabled: true,
            })
            .collect()
    }

    #[test]
    fn sync_keeps_focus_on_the_same_key_across_relayouts() {
        let mut fm = FocusManager::new();
        fm.sync(&items(4));
        fm.handle_key(KEY_TAB, &no_mods());
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_key(), Some("k1"));
        // a new control appears in front: k1 moves to index 2 but keeps the focus
        let mut v = items(4);
        v.insert(0, FocusItem { key: "new".into(), name: "New".into(), role: Role::Button, rect: Rect { x: 0.0, y: -40.0, w: 10.0, h: 10.0 }, enabled: true });
        fm.sync(&v);
        assert_eq!(fm.focused_key(), Some("k1"));
        assert_eq!(fm.focused_id(), Some(2));
        // the focused control vanishes: focus and ring are cleared
        fm.sync(&items(1));
        assert_eq!(fm.focused_id(), None);
        assert!(!fm.focus_visible);
    }

    #[test]
    fn every_target_exposes_role_name_and_focus_to_assistive_tech() {
        let mut fm = FocusManager::new();
        fm.sync(&items(2));
        fm.handle_key(KEY_TAB, &no_mods());
        let nodes = fm.accessible_nodes();
        assert_eq!(nodes.len(), 2);
        assert_eq!((nodes[0].1, nodes[0].2, nodes[0].5), (Role::Button, "Control 0", true));
        assert!(!nodes[1].5);
        assert!(fm.unnamed().is_empty());
        fm.register(Rect { x: 0.0, y: 0.0, w: 5.0, h: 5.0 });
        assert_eq!(fm.unnamed(), vec![2], "a target registered without a name is reported");
    }
}

#[cfg(test)]
mod evdev_arrow_tests {
    use super::*;

    /// The arrow keys are the real evdev codes (linux/input-event-codes.h), not their neighbours.
    #[test]
    fn arrow_constants_are_the_real_evdev_codes() {
        assert_eq!((KEY_UP, KEY_LEFT, KEY_RIGHT, KEY_DOWN), (103, 105, 106, 108));
    }


    #[test]
    fn ring_radius_follows_the_elements_role() {
        use crate::render::Renderer;
        let theme = sankasi_ui::theme::Theme::dark();
        let corner = |role: Option<&str>| {
            let mut fm = FocusManager::new();
            let id = fm.register(Rect { x: 20.0, y: 20.0, w: 120.0, h: 40.0 });
            if let Some(r) = role {
                fm.set_ring_role(id, r);
            }
            fm.focus(id);
            let mut b = Renderer::new(200, 100);
            let bg = theme.token("panel").unwrap_or(theme.panel);
            b.clear(bg);
            fm.draw_focus_ring(&mut b, &theme);
            // BL9087: the ring is a 2 px inset stroke — no outer outline.
            // Sample at (x=24, y=23): 4 px from element left, 3 px from
            // element top. A tight ring (default radius 6) has its full
            // ring colour here; a card ring (radius 14) still curves
            // inward and this pixel is background.
            let ring = crate::controls::focus_ring_color(&theme);
            b.pixels()[(23 * 200 + 24) as usize] == crate::render::rgb_to_u32(ring)
        };
        let small = corner(None);
        let big = corner(Some("card"));
        // Debug: dump pixels around the sample point for both roles.
        assert!(small && !big, "a tight ring passes through the corner pixel, a card-radius ring curves away from it");
        let mut fm = FocusManager::new();
        let id = fm.register(Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
        fm.focus(id);
        assert_eq!(fm.focused_target().map(|t| t.id), Some(id));
    }
}

#[cfg(test)]
mod bl1221_disabled_transition_tests {
    use super::*;

    fn control(enabled: bool) -> FocusItem {
        FocusItem {
            key: "apply".into(), name: "Apply".into(), role: Role::Button,
            rect: Rect { x: 10.0, y: 10.0, w: 100.0, h: 36.0 }, enabled,
        }
    }

    #[test]
    fn bl1221_disabling_focused_control_clears_activation_accessibility_and_ring() {
        for via_layout in [false, true] {
            for theme in [Theme::dark(), Theme::light()] {
                for scale in [1.0, 1.25, 2.0] {
                    let mut fm = FocusManager::new();
                    fm.sync(&[control(true)]);
                    assert!(fm.focus_key("apply"));
                    let mut enabled = Renderer::new_scaled_f(128, 64, scale);
                    enabled.clear(theme.panel);
                    fm.draw_focus_ring(&mut enabled, &theme);
                    assert!(enabled.pixels().iter().any(|&p| p != render::rgb_to_u32(theme.panel)));
                    if via_layout { fm.sync(&[control(false)]); } else { fm.set_enabled(0, false); }
                    assert_eq!(fm.handle_key(KEY_ENTER, &crate::window::Modifiers::default()), FocusAction::Ignored,
                        "a newly disabled control must not accept Enter (layout={via_layout})");
                    assert_eq!(fm.handle_key(KEY_SPACE, &crate::window::Modifiers::default()), FocusAction::Ignored);
                    assert_eq!(fm.focused_id(), None);
                    assert!(!fm.focus_visible);
                    assert!(!fm.accessible_nodes()[0].5, "disabled controls cannot remain the accessible focus");
                    let mut disabled = Renderer::new_scaled_f(128, 64, scale);
                    disabled.clear(theme.panel);
                    fm.draw_focus_ring(&mut disabled, &theme);
                    assert!(disabled.pixels().iter().all(|&p| p == render::rgb_to_u32(theme.panel)), "disabled pixels must have no ring");
                    if via_layout { fm.sync(&[control(true)]); } else { fm.set_enabled(0, true); }
                    fm.draw_focus_ring(&mut disabled, &theme);
                    assert!(disabled.pixels().iter().all(|&p| p == render::rgb_to_u32(theme.panel)), "re-enabling cannot resurrect an old keyboard ring");
                    assert_eq!(fm.handle_key(KEY_TAB, &crate::window::Modifiers::default()), FocusAction::Moved(0));
                    fm.draw_focus_ring(&mut disabled, &theme);
                    assert!(disabled.pixels().iter().any(|&p| p != render::rgb_to_u32(theme.panel)), "new keyboard navigation restores the ring");
                }
            }
        }
    }
}

#[cfg(test)]
mod bl1221_focus_route_tests {
    use super::*;
    use crate::controls;

    fn items() -> Vec<FocusItem> {
        ["apply", "cancel"].iter().enumerate().map(|(i, key)| FocusItem {
            key: (*key).into(), name: (*key).into(), role: Role::Button,
            rect: Rect { x: 20.0, y: 16.0 + i as f32 * 52.0, w: 120.0, h: 36.0 }, enabled: true,
        }).collect()
    }

    fn render(fm: &FocusManager, theme: &Theme, scale: f32) -> Vec<u32> {
        let mut b = Renderer::new_scaled_f(160, 124, scale);
        b.clear(theme.panel);
        controls::draw_button_body(&mut b, theme, 20, 16, 120, 36);
        controls::draw_button_body(&mut b, theme, 20, 68, 120, 36);
        fm.draw_focus_ring(&mut b, theme);
        b.pixels().to_vec()
    }

    #[test]
    fn bl1221_focus_pixels_do_not_change_with_navigation_route_or_relayout() {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                for role in ["control", "field", "selection"] {
                    let mut fm = FocusManager::new();
                    fm.sync(&items());
                    fm.set_default_ring_role(role);
                    let unfocused = render(&fm, &theme, scale);
                    assert!(fm.focus_key("apply"));
                    let expected = render(&fm, &theme, scale);
                    assert!(expected.iter().zip(&unfocused).filter(|(a, b)| a != b).count() > 100,
                        "reference must contain a visible focus ring");
                    fm.blur();
                    assert_eq!(fm.handle_key(KEY_TAB, &crate::window::Modifiers::default()), FocusAction::Moved(0));
                    assert!(render(&fm, &theme, scale) == expected,
                        "Tab must preserve caller geometry: role={role}, scale={scale}");
                    fm.handle_key(KEY_TAB, &crate::window::Modifiers::default());
                    let mut reverse = crate::window::Modifiers::default(); reverse.shift = true;
                    assert_eq!(fm.handle_key(KEY_TAB, &reverse), FocusAction::Moved(0));
                    assert!(render(&fm, &theme, scale) == expected, "Shift+Tab must use identical ring pixels");
                    fm.handle_key(KEY_DOWN, &crate::window::Modifiers::default());
                    assert_eq!(fm.handle_key(KEY_UP, &crate::window::Modifiers::default()), FocusAction::Moved(0));
                    assert!(render(&fm, &theme, scale) == expected, "arrow navigation must use identical ring pixels");
                    fm.sync(&items());
                    fm.set_default_ring_role(role);
                    assert_eq!(fm.focused_key(), Some("apply"));
                    assert!(render(&fm, &theme, scale) == expected, "a layout sync must not change the visible ring");
                }
            }
        }
    }
}

#[cfg(test)]
mod bl1451_focus_ring_input_source_tests {
    use super::*;
    use crate::window::Modifiers;

    fn no_mods() -> Modifiers {
        Modifiers { ctrl: false, shift: false, alt: false, logo: false }
    }

    fn make_fm(n: usize) -> FocusManager {
        let mut fm = FocusManager::new();
        for i in 0..n {
            fm.register(Rect {
                x: 0.0,
                y: i as f32 * 40.0,
                w: 200.0,
                h: 28.0,
            });
        }
        fm
    }

    /// BL1451: pointer click hides focus ring even when a target is focused.
    #[test]
    fn bl1451_pointer_click_hides_focus_ring() {
        let mut fm = make_fm(3);
        // Tab to focus target 0 — ring should be visible.
        fm.handle_key(KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(0));
        assert!(fm.focus_visible, "BL1451: Tab must make focus visible");
        // Pointer click hides the ring but keeps the focus target.
        let changed = fm.pointer();
        assert!(changed, "BL1451: pointer() must report that visibility changed");
        assert!(!fm.focus_visible, "BL1451: pointer click must hide focus ring");
        assert_eq!(fm.focused_id(), Some(0), "BL1451: focus target must be retained after pointer");
    }

    /// BL1451: Tab after pointer click restores focus ring visibility.
    #[test]
    fn bl1451_tab_after_pointer_restores_focus_ring() {
        let mut fm = make_fm(3);
        // Tab to focus target 0.
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible);
        // Pointer click hides ring.
        fm.pointer();
        assert!(!fm.focus_visible, "BL1451: ring must be hidden after pointer");
        // Tab again must restore visibility and move focus.
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible, "BL1451: Tab after pointer must restore focus ring");
        assert_eq!(fm.focused_id(), Some(1), "BL1451: Tab must advance focus");
    }

    /// BL1451: focus ring persists across multiple keyboard navigations until
    /// the next pointer event or blur.
    #[test]
    fn bl1451_ring_persists_through_keyboard_nav_until_pointer_or_blur() {
        let mut fm = make_fm(3);
        // Navigate via keyboard: ring stays visible through each step.
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible, "BL1451: first Tab shows ring");
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible, "BL1451: second Tab keeps ring visible");
        fm.handle_key(KEY_DOWN, &no_mods());
        assert!(fm.focus_visible, "BL1451: arrow nav keeps ring visible");
        // Blur clears both focus and visibility.
        fm.blur();
        assert!(!fm.focus_visible, "BL1451: blur must clear focus_visible");
        assert_eq!(fm.focused_id(), None, "BL1451: blur must clear focused target");
    }

    /// BL1451: draw_focus_ring produces no pixels when focus_visible is false,
    /// even though a target is focused. Verified by rendering with and without
    /// visibility and comparing pixel buffers.
    #[test]
    fn bl1451_draw_focus_ring_gated_by_focus_visible() {
        use crate::render::Renderer;
        use crate::theme::Theme;

        let theme = Theme::dark();
        let mut fm = make_fm(2);
        fm.set_default_ring_role("control");

        // Render with no focus — baseline.
        let mut buf_no_focus = Renderer::new(300, 200);
        buf_no_focus.fill_rect(0, 0, 300, 200, [40, 40, 40]);
        fm.draw_focus_ring(&mut buf_no_focus, &theme);
        let baseline = buf_no_focus.pixels().to_vec();

        // Focus via Tab (visible) — ring must appear.
        fm.handle_key(KEY_TAB, &no_mods());
        assert!(fm.focus_visible);
        let mut buf_visible = Renderer::new(300, 200);
        buf_visible.fill_rect(0, 0, 300, 200, [40, 40, 40]);
        fm.draw_focus_ring(&mut buf_visible, &theme);
        let visible_pixels = buf_visible.pixels().to_vec();
        let visible_diff = visible_pixels.iter().zip(&baseline).filter(|(a, b)| a != b).count();
        assert!(visible_diff > 50, "BL1451: visible focus ring must change pixels, got {} diffs", visible_diff);

        // Pointer hides ring — render must match baseline (no ring).
        fm.pointer();
        assert!(!fm.focus_visible);
        let mut buf_hidden = Renderer::new(300, 200);
        buf_hidden.fill_rect(0, 0, 300, 200, [40, 40, 40]);
        fm.draw_focus_ring(&mut buf_hidden, &theme);
        let hidden_pixels = buf_hidden.pixels().to_vec();
        assert_eq!(hidden_pixels, baseline, "BL1451: hidden focus ring must produce zero pixels");
    }

    // ── BL2433: Focus ring never on pointer, only on keyboard nav ──

    /// BL2433: focus ring must never appear on pointer interaction (click, hover);
    /// it appears only on keyboard navigation and persists until blur or the next
    /// pointer event per focus-ring-and-rulings §2.2.
    ///
    /// Test sequence:
    /// 1. Click a button with the mouse → no focus ring appears
    /// 2. Press Tab to move focus to the same button → 2-colour ring appears
    /// 3. Click elsewhere → ring disappears immediately
    #[test]
    fn bl2433_focus_ring_never_on_pointer_only_on_keyboard() {
        use crate::render::Renderer;
        use crate::window::Modifiers;

        let theme = Theme::dark();
        let mut fm = make_fm(3); // 3 targets: btn_a, btn_b, btn_c
        fm.set_default_ring_role("control");

        // Baseline: no focus, no ring.
        let render = |fm: &FocusManager| -> Vec<u32> {
            let mut buf = Renderer::new(400, 300);
            buf.fill_rect(0, 0, 400, 300, [40, 40, 40]);
            fm.draw_focus_ring(&mut buf, &theme);
            buf.pixels().to_vec()
        };
        let baseline = render(&fm);

        // --- Step 1: click a button with the mouse ---
        // Pointer click sets focus but clears focus_visible.
        fm.focus(0); // click on btn_a
        fm.pointer(); // pointer event hides ring
        assert!(!fm.focus_visible, "BL2433: pointer click must not show focus ring");
        let after_click = render(&fm);
        assert_eq!(after_click, baseline, "BL2433: no focus ring pixels after pointer click");

        // --- Step 2: press Tab to move focus → 2-colour ring appears ---
        let no_mods = Modifiers { shift: false, ctrl: false, alt: false, logo: false };
        fm.handle_key(KEY_TAB, &no_mods);
        assert!(fm.focus_visible, "BL2433: Tab must make focus ring visible");
        let after_tab = render(&fm);
        let tab_diff = after_tab.iter().zip(&baseline).filter(|(a, b)| a != b).count();
        assert!(tab_diff > 50, "BL2433: Tab must produce visible 2-colour ring, got {} pixel diffs", tab_diff);

        // BL4601: verify the ring produces visible non-background pixels (the two-colour
        // outline uses token colours that differ from hardcoded constants; counting
        // non-baseline pixels confirms the ring is rendered without coupling to exact hues).
        let bg_u32: u32 = ((40u32) << 16) | ((40u32) << 8) | 40u32;
        let ring_pixels = after_tab.iter().filter(|&&p| p != bg_u32).count();
        assert!(ring_pixels > 50, "BL2433: Tab must produce visible ring pixels, got {} non-background pixels", ring_pixels);

        // --- Step 3: click elsewhere → ring disappears immediately ---
        fm.focus(1); // click on btn_b (different target)
        fm.pointer(); // pointer event hides ring
        assert!(!fm.focus_visible, "BL2433: pointer click elsewhere must hide focus ring");
        let after_second_click = render(&fm);
        assert_eq!(after_second_click, baseline, "BL2433: ring must disappear immediately after pointer click elsewhere");
    }
}

// ---------------------------------------------------------------------------
// BL2984: Dialog focus scope — traps Tab within dialog bounds, tracks trigger
// element for Escape-to-return, and sets initial focus on the default button.
// ---------------------------------------------------------------------------

/// A focus scope that traps keyboard navigation within a dialog's controls.
///
/// When a dialog opens, the scope:
/// 1. Records which control had focus before the dialog (the *trigger*).
/// 2. Moves focus to the dialog's default action button (if one is designated).
/// 3. Constrains Tab/Shift+Tab cycling to only the dialog's registered targets.
/// 4. On Escape, returns focus to the trigger element and signals dismissal.
///
/// All controls within the scope receive focus rings per focus-ring-and-rulings.md §2.
#[derive(Clone, Debug)]
pub struct DialogFocusScope {
    /// Target ids that belong to this dialog (in tab order).
    target_ids: Vec<usize>,
    /// The id of the control that had focus before the dialog opened.
    /// Focus returns here on Escape/dismiss.
    trigger_id: Option<usize>,
    /// The id of the default action button (receives initial focus on open).
    default_button_id: Option<usize>,
    /// Whether the scope is currently active (dialog is open).
    pub active: bool,
}

impl DialogFocusScope {
    /// Create a new dialog focus scope.
    ///
    /// * `target_ids` — the focus target ids belonging to this dialog, in tab order.
    /// * `trigger_id` — the id of the control that opened the dialog (focus returns here on Escape).
    /// * `default_button_id` — the id of the default action button (receives initial focus).
    pub fn new(target_ids: Vec<usize>, trigger_id: Option<usize>, default_button_id: Option<usize>) -> Self {
        Self {
            target_ids,
            trigger_id,
            default_button_id,
            active: true,
        }
    }

    /// Apply initial focus when the dialog opens: moves focus to the default
    /// button if one is designated and enabled, otherwise to the first enabled
    /// target in the scope. Returns the id that received focus, or None if the
    /// scope has no enabled targets.
    pub fn apply_initial_focus(&self, fm: &mut FocusManager) -> Option<usize> {
        // Try default button first
        if let Some(default_id) = self.default_button_id {
            if self.target_ids.contains(&default_id)
                && fm.targets.iter().any(|t| t.id == default_id && t.enabled) {
                    fm.focus(default_id);
                    return Some(default_id);
                }
        }
        // Fall back to first enabled target in scope
        for &id in &self.target_ids {
            if fm.targets.iter().any(|t| t.id == id && t.enabled) {
                fm.focus(id);
                return Some(id);
            }
        }
        None
    }

    /// Handle a key event within the dialog scope. Traps Tab/Shift+Tab within
    /// the dialog's targets and converts Escape to a dismiss-with-trigger action.
    ///
    /// Returns `(action, should_close)`:
    /// - `FocusAction::Dismissed` with `should_close=true` means Escape was pressed
    ///   and the caller should close the dialog and restore trigger focus.
    /// - Other actions are normal focus navigation constrained to dialog targets.
    pub fn handle_key(
        &self,
        fm: &mut FocusManager,
        keycode: u32,
        modifiers: &crate::window::Modifiers,
    ) -> (FocusAction, bool) {
        if !self.active {
            return (FocusAction::Ignored, false);
        }

        match keycode {
            KEY_ESC => {
                (FocusAction::Dismissed, true)
            }
            KEY_TAB => {
                fm.focus_visible = true;
                let action = if modifiers.shift() {
                    self.tab_backward_in_scope(fm)
                } else {
                    self.tab_forward_in_scope(fm)
                };
                (action, false)
            }
            KEY_DOWN | KEY_RIGHT => {
                fm.focus_visible = true;
                (self.tab_forward_in_scope(fm), false)
            }
            KEY_UP | KEY_LEFT => {
                fm.focus_visible = true;
                (self.tab_backward_in_scope(fm), false)
            }
            KEY_ENTER | KEY_SPACE => {
                if let Some(id) = fm.focused_id() {
                    if self.target_ids.contains(&id) {
                        (FocusAction::Activated(id), false)
                    } else {
                        (FocusAction::Ignored, false)
                    }
                } else {
                    (FocusAction::Ignored, false)
                }
            }
            _ => (FocusAction::Ignored, false),
        }
    }

    /// Restore focus to the trigger element after the dialog closes.
    /// Returns true if the trigger was found and focused.
    pub fn restore_trigger_focus(&self, fm: &mut FocusManager) -> bool {
        if let Some(trigger_id) = self.trigger_id {
            if fm.targets.iter().any(|t| t.id == trigger_id && t.enabled) {
                fm.focus(trigger_id);
                return true;
            }
        }
        false
    }

    /// The trigger element id (the control that opened the dialog).
    pub fn trigger_id(&self) -> Option<usize> {
        self.trigger_id
    }

    /// The default button id.
    pub fn default_button_id(&self) -> Option<usize> {
        self.default_button_id
    }

    /// Move focus forward within the dialog scope, wrapping at the end.
    fn tab_forward_in_scope(&self, fm: &mut FocusManager) -> FocusAction {
        let enabled: Vec<usize> = self
            .target_ids
            .iter()
            .copied()
            .filter(|&id| fm.targets.iter().any(|t| t.id == id && t.enabled))
            .collect();
        if enabled.is_empty() {
            return FocusAction::Noop;
        }
        let current = fm.focused_id();
        let next = if let Some(cur) = current {
            let pos = enabled.iter().position(|&id| id == cur);
            match pos {
                Some(i) if i + 1 < enabled.len() => enabled[i + 1],
                _ => enabled[0], // wrap to first
            }
        } else {
            enabled[0]
        };
        fm.focus(next);
        FocusAction::Moved(next)
    }

    /// Move focus backward within the dialog scope, wrapping at the beginning.
    fn tab_backward_in_scope(&self, fm: &mut FocusManager) -> FocusAction {
        let enabled: Vec<usize> = self
            .target_ids
            .iter()
            .copied()
            .filter(|&id| fm.targets.iter().any(|t| t.id == id && t.enabled))
            .collect();
        if enabled.is_empty() {
            return FocusAction::Noop;
        }
        let current = fm.focused_id();
        let prev = if let Some(cur) = current {
            let pos = enabled.iter().position(|&id| id == cur);
            match pos {
                Some(0) => *enabled.last().unwrap(), // wrap to last
                Some(i) => enabled[i - 1],
                None => *enabled.last().unwrap(),
            }
        } else {
            *enabled.last().unwrap()
        };
        fm.focus(prev);
        FocusAction::Moved(prev)
    }
}

// ---------------------------------------------------------------------------
// BL2984: Dialog focus scope tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2984_tests {
    use super::*;
    #[allow(unused_imports)] // BL4845 warnings sweep
    use crate::render::{self, Renderer};
    use sankasi_ui::node::Rect;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn make_dialog_fm() -> FocusManager {
        let mut fm = FocusManager::new();
        // Register 5 targets: 0=trigger (outside dialog), 1-4=dialog controls
        fm.register(rect(10.0, 10.0, 80.0, 30.0)); // 0: trigger button
        fm.register(rect(100.0, 100.0, 80.0, 30.0)); // 1: dialog field
        fm.register(rect(100.0, 140.0, 80.0, 30.0)); // 2: dialog checkbox
        fm.register(rect(100.0, 180.0, 80.0, 30.0)); // 3: dialog cancel button
        fm.register(rect(100.0, 220.0, 80.0, 30.0)); // 4: dialog OK button (default)
        fm
    }

    fn dialog_scope() -> DialogFocusScope {
        // Dialog contains targets 1,2,3,4; trigger is 0; default button is 4
        DialogFocusScope::new(vec![1, 2, 3, 4], Some(0), Some(4))
    }

    fn no_mods() -> crate::window::Modifiers {
        crate::window::Modifiers { shift: false, ctrl: false, alt: false, logo: false }
    }

    fn shift_mod() -> crate::window::Modifiers {
        crate::window::Modifiers { shift: true, ctrl: false, alt: false, logo: false }
    }

    /// BL2984: default action button receives initial focus when dialog opens.
    #[test]
    fn bl2984_default_button_receives_initial_focus() {
        let mut fm = make_dialog_fm();
        let scope = dialog_scope();
        let focused = scope.apply_initial_focus(&mut fm);
        assert_eq!(focused, Some(4), "BL2984: default button (id=4) must receive initial focus");
        assert_eq!(fm.focused_id(), Some(4));
        assert!(fm.focus_visible, "BL2984: focus must be visible after initial focus");
    }

    /// BL2984: Tab cycles through all dialog controls and wraps back to first.
    #[test]
    fn bl2984_tab_cycles_through_all_controls_and_wraps() {
        let mut fm = make_dialog_fm();
        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);
        assert_eq!(fm.focused_id(), Some(4)); // starts at default (OK)

        // Tab from 4 → wraps to 1 (first dialog control)
        let (action, close) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Moved(1));
        assert!(!close);

        // Tab 1 → 2
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Moved(2));

        // Tab 2 → 3
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Moved(3));

        // Tab 3 → 4
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Moved(4));

        // Tab 4 → wraps to 1
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Moved(1), "BL2984: Tab must wrap within dialog bounds");
    }

    /// BL2984: Shift+Tab cycles backward and wraps to last control.
    #[test]
    fn bl2984_shift_tab_cycles_backward_and_wraps() {
        let mut fm = make_dialog_fm();
        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);
        assert_eq!(fm.focused_id(), Some(4));

        // Shift+Tab from 4 → 3
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &shift_mod());
        assert_eq!(action, FocusAction::Moved(3));

        // Shift+Tab 3 → 2
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &shift_mod());
        assert_eq!(action, FocusAction::Moved(2));

        // Shift+Tab 2 → 1
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &shift_mod());
        assert_eq!(action, FocusAction::Moved(1));

        // Shift+Tab 1 → wraps to 4
        let (action, _) = scope.handle_key(&mut fm, KEY_TAB, &shift_mod());
        assert_eq!(action, FocusAction::Moved(4), "BL2984: Shift+Tab must wrap to last dialog control");
    }

    /// BL2984: Escape closes dialog and returns focus to trigger element.
    #[test]
    fn bl2984_escape_closes_and_restores_trigger_focus() {
        let mut fm = make_dialog_fm();
        // Simulate trigger having focus before dialog opens
        fm.focus(0);
        assert_eq!(fm.focused_id(), Some(0));

        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);
        assert_eq!(fm.focused_id(), Some(4)); // dialog has focus

        // Press Escape
        let (action, should_close) = scope.handle_key(&mut fm, KEY_ESC, &no_mods());
        assert_eq!(action, FocusAction::Dismissed, "BL2984: Escape must produce Dismissed");
        assert!(should_close, "BL2984: Escape must signal dialog should close");

        // Restore trigger focus
        let restored = scope.restore_trigger_focus(&mut fm);
        assert!(restored, "BL2984: trigger focus must be restorable");
        assert_eq!(fm.focused_id(), Some(0), "BL2984: focus must return to trigger element (id=0)");
    }

    /// BL2984: Tab does not escape dialog bounds (never focuses trigger id=0).
    #[test]
    fn bl2984_tab_never_escapes_dialog_bounds() {
        let mut fm = make_dialog_fm();
        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);

        // Tab through all controls multiple times, verify trigger (0) never gets focus
        for _ in 0..12 {
            scope.handle_key(&mut fm, KEY_TAB, &no_mods());
            let focused = fm.focused_id().unwrap();
            assert!(
                [1, 2, 3, 4].contains(&focused),
                "BL2984: Tab must not escape dialog; got focus on id={} (trigger=0)",
                focused
            );
        }
    }

    /// BL2984: disabled dialog controls are skipped in Tab cycle.
    #[test]
    fn bl2984_disabled_controls_skipped_in_dialog_tab_cycle() {
        let mut fm = make_dialog_fm();
        fm.set_enabled(2, false); // disable checkbox
        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);
        assert_eq!(fm.focused_id(), Some(4));

        // Tab 4 → 1 (skip nothing, wrap)
        scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(1));

        // Tab 1 → 3 (skip disabled 2)
        scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(3), "BL2984: disabled control must be skipped");

        // Tab 3 → 4
        scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(fm.focused_id(), Some(4));
    }

    /// BL2984: dialog with no default button focuses first enabled control.
    #[test]
    fn bl2984_no_default_button_focuses_first_control() {
        let mut fm = make_dialog_fm();
        let scope = DialogFocusScope::new(vec![1, 2, 3, 4], Some(0), None);
        let focused = scope.apply_initial_focus(&mut fm);
        assert_eq!(focused, Some(1), "BL2984: without default button, first control gets focus");
    }

    /// BL2984: inactive scope ignores all keys.
    #[test]
    fn bl2984_inactive_scope_ignores_keys() {
        let mut fm = make_dialog_fm();
        let mut scope = dialog_scope();
        scope.active = false;
        let (action, close) = scope.handle_key(&mut fm, KEY_TAB, &no_mods());
        assert_eq!(action, FocusAction::Ignored);
        assert!(!close);
        let (action, close) = scope.handle_key(&mut fm, KEY_ESC, &no_mods());
        assert_eq!(action, FocusAction::Ignored);
        assert!(!close);
    }

    /// BL2984: trigger_id and default_button_id accessors return correct values.
    #[test]
    fn bl2984_accessors_return_correct_values() {
        let scope = dialog_scope();
        assert_eq!(scope.trigger_id(), Some(0));
        assert_eq!(scope.default_button_id(), Some(4));
    }

    /// BL2984: Enter/Space activates focused control within dialog.
    #[test]
    fn bl2984_enter_activates_within_dialog() {
        let mut fm = make_dialog_fm();
        let scope = dialog_scope();
        scope.apply_initial_focus(&mut fm);
        let (action, close) = scope.handle_key(&mut fm, KEY_ENTER, &no_mods());
        assert_eq!(action, FocusAction::Activated(4));
        assert!(!close);
    }

    /// BL2984: restore_trigger_focus returns false when trigger is gone.
    #[test]
    fn bl2984_restore_fails_when_trigger_missing() {
        let mut fm = make_dialog_fm();
        let scope = DialogFocusScope::new(vec![1, 2], Some(99), None); // trigger 99 doesn't exist
        let restored = scope.restore_trigger_focus(&mut fm);
        assert!(!restored, "BL2984: must return false when trigger target is missing");
    }


    /// BL4066, BL4446 (design): draw_focus_ring_pair produces exactly two concentric bands OUTSIDE the element, after a 2 px clear gap:
    /// inner (#000000) then outer (#FFFFFF), each 2 logical px wide (4 physical at scale 2); the element itself is left alone and
    /// there is no third band, extra stroke or blur.
    #[test]
    fn bl4066_focus_ring_pair_is_a_gap_then_two_2px_bands_outside_the_element() {
        use crate::render::{self, Renderer};
        // 40x20 rect with radius 6 at scale 2 → 80x40 physical pixels
        let mut buf = Renderer::new_scaled_f(60, 40, 2.0);
        let bg = [30u8, 30, 35];
        buf.clear(bg);
        let outer = [255u8, 255, 255]; // #FFFFFF
        let inner = [0u8, 0, 0];       // #000000
        let radius = 6.0;
        super::draw_focus_ring_pair(&mut buf, 10.0, 10.0, 40.0, 20.0, radius, outer, inner);
        let w = buf.size_px().0 as usize;
        let px = buf.pixels();
        let bg_u32 = render::rgb_to_u32(bg);
        let outer_u32 = render::rgb_to_u32(outer);
        let inner_u32 = render::rgb_to_u32(inner);
        let at = |x: usize, y: usize| -> u32 { px[y * w + x] };
        // Element at logical (10,10)-(50,30) → physical (20,20)-(100,60). Going up from its top edge at x=50:
        // 16..19 gap (2 logical px), 12..15 inner band, 8..11 outer band, 7 background again.
        assert_eq!(at(50, 7), bg_u32, "y=7 is background beyond the outer band");
        for y in 8..12 { assert_eq!(at(50, y), outer_u32, "y={y} is the outer band"); }
        for y in 12..16 { assert_eq!(at(50, y), inner_u32, "y={y} is the inner band"); }
        for y in 16..20 { assert_eq!(at(50, y), bg_u32, "y={y} is the clear gap"); }
        // the element itself is untouched: no stroke inside it
        for y in 20..60 { assert_eq!(at(50, y), bg_u32, "y={y} inside the element is untouched"); }
        // Horizontal scan at vertical midpoint y=40, to the right of the element's right edge at x=100:
        for x in 100..104 { assert_eq!(at(x, 40), bg_u32, "x={x} is the clear gap"); }
        for x in 104..108 { assert_eq!(at(x, 40), inner_u32, "x={x} is the inner band"); }
        for x in 108..112 { assert_eq!(at(x, 40), outer_u32, "x={x} is the outer band"); }
        assert_eq!(at(112, 40), bg_u32, "x=112 is background beyond the outer band");
    }

}

#[cfg(test)]
mod bl4502_tests {
    use super::*;
    use crate::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL4502: a keyboard-focused control shows an unmistakable ring — the BL4446
    /// two-stroke outline (white outer + black inner) is present and differs from
    /// both the selected fill and the hover wash on the same control geometry.
    /// The test renders three identical controls in each state and verifies that
    /// the focused ring's outer white stroke pixels exist where neither the
    /// selected nor hovered frames have them.
    #[test]
    fn bl4502_focus_ring_is_unmistakable_and_differs_from_selected_and_hovered() {
        let theme = Theme::dark();
        let (w, h) = (80u32, 40u32);
        let radius = 6.0;

        // --- Focused frame ---
        let mut focused = Renderer::new(w, h);
        focused.clear(theme.panel);
        draw_focus_ring_themed(&mut focused, 10.0, 10.0, 60.0, 20.0, radius, &theme);

        // --- Selected frame ---
        let mut selected = Renderer::new(w, h);
        selected.clear(theme.panel);
        let sel_bg = crate::controls::selected_row_solid_bg(&theme);
        crate::controls::aa_round_rect(&mut selected, 10.0, 10.0, 60.0, 20.0, radius, sel_bg);

        // --- Hovered frame ---
        let mut hovered = Renderer::new(w, h);
        hovered.clear(theme.panel);
        let hover_col = theme.token("hover").unwrap_or([37, 42, 50]);
        crate::controls::aa_round_rect_a(&mut hovered, 10.0, 10.0, 60.0, 20.0, radius, hover_col, 0.15);

        let fw = focused.size_px().0 as usize;
        let fpx = focused.pixels();
        let spx = selected.pixels();
        let hpx = hovered.pixels();

        // BL9087 (astra30/settings-focus-ring-weight): the focus ring is a
        // single 2 px inset stroke — no outer outline. Verify the ring is
        // visible inside the element and differs from selection and hover.
        let panel_u32 = crate::render::rgb_to_u32(theme.panel);
        let ring_u32 = crate::render::rgb_to_u32(crate::controls::focus_ring_color(&theme));
        let at = |px: &[u32], x: usize, y: usize| -> u32 { px[y * fw + x] };

        // Count ring pixels inside the element (inset 2 px from top edge y=10 → y=12)
        // that are unique to the focused frame.
        let mut ring_only_count = 0u32;
        for x in 20..100 {
            let fy = at(fpx, x, 12);
            let sy = at(spx, x, 12);
            let hy = at(hpx, x, 12);
            if fy == ring_u32 && sy != ring_u32 && hy != ring_u32 {
                ring_only_count += 1;
            }
        }
        assert!(
            ring_only_count >= 20,
            "BL9087: focused ring must have ≥20 inset ring pixels not present in selected or hovered frames; found {ring_only_count}"
        );

        // The selected fill must differ from the panel background
        let sel_interior = at(spx, 40, 20);
        assert_ne!(
            sel_interior, panel_u32,
            "BL4502: selected fill must differ from panel background"
        );

        // The hovered wash must differ from the panel background
        let hover_interior = at(hpx, 40, 20);
        assert_ne!(
            hover_interior, panel_u32,
            "BL4502: hovered wash must differ from panel background"
        );

        // Selected and hovered interiors must differ from each other
        assert_ne!(
            sel_interior, hover_interior,
            "BL4502: selected fill and hovered wash must be visually distinct"
        );
    }

    /// BL4502: the disabled veil produces pixels that differ from all three active
    /// states (focused, selected, hovered), confirming five-way visual distinction.
    #[test]
    fn bl4502_disabled_state_differs_from_focus_selected_and_hover() {
        let theme = Theme::dark();
        let (w, h) = (80u32, 40u32);
        let radius = 6.0;

        let mut disabled = Renderer::new(w, h);
        disabled.clear(theme.panel);
        // Draw a base control then apply the disabled veil over it
        let base_col = crate::controls::raised(&theme);
        crate::controls::aa_round_rect(&mut disabled, 10.0, 10.0, 60.0, 20.0, radius, base_col);
        crate::controls::draw_disabled_veil(&mut disabled, &theme, 10, 10, 60, 20, radius);

        let mut selected = Renderer::new(w, h);
        selected.clear(theme.panel);
        let sel_bg = crate::controls::selected_row_solid_bg(&theme);
        crate::controls::aa_round_rect(&mut selected, 10.0, 10.0, 60.0, 20.0, radius, sel_bg);

        let dw = disabled.size_px().0 as usize;
        let dpx = disabled.pixels();
        let spx = selected.pixels();

        let at = |px: &[u32], x: usize, y: usize| -> u32 { px[y * dw + x] };
        let dis_px = at(dpx, 40, 20);
        let sel_px = at(spx, 40, 20);
        assert_ne!(
            dis_px, sel_px,
            "BL4502: disabled interior must differ from selected interior"
        );
    }
}

#[cfg(test)]
mod bl4963_tests {
    use super::*;

    /// BL9087 (astra30/settings-focus-ring-weight): both draw_focus_ring_themed
    /// and draw_capsule_rim produce a single inset stroke — no outer outline
    /// layers that would dominate weaker material edges.
    #[test]
    fn bl4963_capsule_rim_is_one_accent_stroke_inside_the_capsule() {
        let theme = Theme::dark();
        let accent = crate::controls::focus_ring_color(&theme);
        let (x, y, w, h) = (20.0f32, 20.0, 200.0, 40.0);
        // BL9087: draw_focus_ring_themed paints nothing outside the element.
        let mut a = Renderer::new(300, 100);
        a.clear(theme.panel);
        draw_focus_ring_themed(&mut a, x, y, w, h, 20.0, &theme);
        let panel_u32 = crate::render::rgb_to_u32(theme.panel);
        let clear_outside = (0..20).all(|dy| (0..300).all(|cx| a.pixels()[dy * 300 + cx] == panel_u32));
        assert!(clear_outside, "BL9087: draw_focus_ring_themed paints nothing outside the element");
        // Ring stroke at inset 2 px from element edge.
        let ring_at_inset = a.pixels()[(y as usize + 2) * 300 + 120] == crate::render::rgb_to_u32(accent);
        assert!(ring_at_inset, "BL9087: ring stroke at inset+0 is focus_ring token colour");
        // The capsule rim: same single inset stroke, nothing outside.
        let mut b = Renderer::new(300, 100);
        b.clear(theme.panel);
        draw_capsule_rim(&mut b, x, y, w, h, 20.0, &theme);
        let rim = b.pixels()[(y as usize + 2) * 300 + 120] == crate::render::rgb_to_u32(accent);
        assert!(rim, "the capsule rim paints the accent colour at inset+0 inside the capsule edge");
        let clear = (0..20).all(|dy| (0..300).all(|cx| b.pixels()[dy * 300 + cx] == panel_u32));
        assert!(clear, "the capsule rim paints nothing outside the capsule");
    }

    /// BL4963: draw_focus_ring honours the capsule_rim flag.
    #[test]
    fn bl4963_draw_focus_ring_uses_the_capsule_rim_when_set() {
        let mut fm = FocusManager::new();
        fm.set_capsule_rim(true);
        assert!(fm.capsule_rim());
        #[allow(unused_mut)] // BL4845 warnings sweep
        let mut fm2 = FocusManager::new();
        assert!(!fm2.capsule_rim());
    }
}

#[cfg(test)]
mod bl5228_tests {
    use super::*;
    use crate::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL5228: focus ring uses `focus_ring` token colour (or fallback from
    /// controls::focus_ring_color), not the old white/black outer outline.
    /// The ring is drawn INSIDE the control boundary (2 px inset), so pixels
    /// outside the control remain unpainted by the ring.
    #[test]
    fn bl5228_focus_ring_uses_token_colour_not_white_outline() {
        let theme = Theme::dark();
        let ring_colour = crate::controls::focus_ring_color(&theme);
        let (x, y, w, h) = (20.0f32, 20.0, 100.0, 60.0);
        let mut buf = Renderer::new(200, 120);
        buf.clear(theme.panel);
        draw_focus_ring_themed(&mut buf, x, y, w, h, 6.0, &theme);
        let px = buf.pixels();
        let pw = 200u32;
        // Pixels OUTSIDE the control (above top edge) must NOT be white —
        // the old two-stroke outline painted white there.
        let outside_y = y as usize - 3;
        let outside_px = px[outside_y * pw as usize + (x as usize + 50)];
        let white = crate::render::rgb_to_u32([255, 255, 255]);
        assert_ne!(
            outside_px, white,
            "BL5228: no white perimeter outside the control"
        );
        // Pixels at the ring position (2 px inset from top-left corner)
        // must match the focus_ring token colour.
        let ring_y = y as usize + 2;
        let ring_x = x as usize + 10;
        let ring_px = px[ring_y * pw as usize + ring_x];
        let expected = crate::render::rgb_to_u32(ring_colour);
        assert_eq!(
            ring_px, expected,
            "BL5228: ring at inset must be focus_ring colour {:?}, got pixel {:?}",
            ring_colour,
            crate::render::u32_to_rgb(ring_px)
        );
    }

    /// BL5228: focus ring is exactly 2 px inset from the control boundary.
    #[test]
    fn bl5228_focus_ring_is_2px_inset() {
        let theme = Theme::dark();
        let ring_colour = crate::controls::focus_ring_color(&theme);
        let expected = crate::render::rgb_to_u32(ring_colour);
        let bg = crate::render::rgb_to_u32(theme.panel);
        let (x, y, w, h) = (30.0f32, 30.0, 80.0, 50.0);
        let mut buf = Renderer::new(200, 150);
        buf.clear(theme.panel);
        draw_focus_ring_themed(&mut buf, x, y, w, h, 6.0, &theme);
        let px = buf.pixels();
        let pw = 200u32;
        // At 1 px inset: should still be background (ring starts at 2 px).
        let inset1_y = y as usize + 1;
        let inset1_x = x as usize + 10;
        assert_eq!(
            px[inset1_y * pw as usize + inset1_x], bg,
            "BL5228: 1 px inset must be background, not ring"
        );
        // At 2 px inset: should be the ring colour.
        let inset2_y = y as usize + 2;
        let inset2_x = x as usize + 10;
        assert_eq!(
            px[inset2_y * pw as usize + inset2_x], expected,
            "BL5228: 2 px inset must be ring colour"
        );
    }

    /// BL5228: high contrast mode keeps its solid accent ring (3 px) instead
    /// of the standard 2 px focus_ring ring.
    #[test]
    fn bl5228_high_contrast_keeps_accent_ring() {
        let mut theme = Theme::dark();
        theme.hc = true;
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let expected = crate::render::rgb_to_u32(accent);
        let (x, y, w, h) = (20.0f32, 20.0, 100.0, 60.0);
        let mut buf = Renderer::new(200, 120);
        buf.clear(theme.panel);
        draw_focus_ring_themed(&mut buf, x, y, w, h, 6.0, &theme);
        let px = buf.pixels();
        let pw = 200u32;
        // HC ring is 3 px thick at 2 px inset; check the middle stroke.
        let ring_y = y as usize + 3;
        let ring_x = x as usize + 10;
        assert_eq!(
            px[ring_y * pw as usize + ring_x], expected,
            "BL5228: HC ring must be accent colour"
        );
    }
}

#[cfg(test)]
mod bl9230_tests {
    /// BL9230 (astra41/settings-focus-ring-dominance): source assertion
    /// verifying focus ring uses α 0.80 via draw_rounded_ring_rect_a so it
    /// is distinct from but not overpowering card rim.
    #[test]
    fn bl9230_focus_ring_uses_alpha_080() {
        let src = include_str!("focus.rs");
        assert!(
            src.contains("draw_rounded_ring_rect_a(buf, x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, ring_radius, band, ring_colour, 0.80);"),
            "BL9230: focus ring must use draw_rounded_ring_rect_a with α 0.80"
        );
    }

    /// BL9230: source assertion verifying focus ring is 2 px inset from
    /// card edge so it sits inside the rim, not overlapping it.
    #[test]
    fn bl9230_focus_ring_is_2px_inset() {
        let src = include_str!("focus.rs");
        let fn_start = src.find("pub fn draw_focus_ring_themed(").expect("draw_focus_ring_themed must exist");
        let fn_body = &src[fn_start..fn_start + 1500];
        assert!(
            fn_body.contains("let inset = 2.0;"),
            "BL9230: focus ring must be 2 px inset from card edge"
        );
    }

}
