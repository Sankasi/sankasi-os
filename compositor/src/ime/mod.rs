//! Input Method Engine module (row 873): Indic typing and IME integration.
//!
//! ## Contract
//! - Owns: IME lifecycle (fcitx5 connection), preedit state, active layout,
//!   text-input-v3 ↔ input-method-v2 bridge state, layout switcher hotkey.
//! - Receives: `&mut CompositorState` from main.rs each tick via `tick`.
//! - Must write: preedit overlay geometry into shell surfaces when active.
//! - Must NOT: own GPU buffers, render shell surfaces, or drive the event loop.
//!
//! ## Row 873 deliverables
//! - Fcitx5 D-Bus connection stub with activate/deactivate/preedit/commit API
//! - Per-output Indic layout registry (Hindi, Tamil, Telugu, Bengali, Marathi)
//! - Preedit state machine with cursor position tracking
//! - Layout switcher hotkey (Super+Space cycles enabled layouts)
//! - Unit tests covering layout cycling, preedit lifecycle, and commit flow
//!
//! ## Design reference
//! See `docs/own-shell/fcitx5-indic-ime-integration.md` and
//! `docs/own-shell/input-stack-design.md` for protocol flow, engine mapping,
//! and compositor integration details.

use std::collections::HashMap;
use tracing::{debug, info, warn};

/// Supported Indic language identifiers for IME layout selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndicLanguage {
    Hindi,
    Tamil,
    Telugu,
    Bengali,
    Marathi,
}

impl IndicLanguage {
    /// Returns the display name for this language (used in bar indicator).
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Hindi => "हिन्दी",
            Self::Tamil => "தமிழ்",
            Self::Telugu => "తెలుగు",
            Self::Bengali => "বাংলা",
            Self::Marathi => "मराठी",
        }
    }

    /// Returns the XKB layout string for this language's InScript keyboard.
    pub fn xkb_layout(&self) -> &'static str {
        match self {
            Self::Hindi => "in-hin-inscript2",
            Self::Tamil => "in-tam-tamilnet99",
            Self::Telugu => "in-tel-inscript",
            Self::Bengali => "in-ben-inscript",
            Self::Marathi => "in-mar-inscript",
        }
    }

    /// Returns the fcitx5 m17n engine identifier for this language.
    pub fn fcitx_engine(&self) -> &'static str {
        match self {
            Self::Hindi => "m17n:hi:inscript2",
            Self::Tamil => "m17n:ta:tamilnet99",
            Self::Telugu => "m17n:te:inscript",
            Self::Bengali => "m17n:bn:inscript",
            Self::Marathi => "m17n:mr:inscript",
        }
    }
}

/// Preedit state for inline IME composition display.
#[derive(Debug, Clone, Default)]
pub struct PreeditState {
    /// Whether preedit is currently active (user is composing).
    pub active: bool,
    /// The preedit string being composed (e.g. partial Hindi word).
    pub text: String,
    /// Cursor position within the preedit string (byte offset).
    pub cursor_pos: usize,
    /// Selection anchor within preedit (None = no selection).
    pub anchor_pos: Option<usize>,
    /// Surface-local rectangle where the preedit should be rendered,
    /// reported by the focused text field via text-input-v3.
    pub cursor_rect: Option<(i32, i32, i32, i32)>,
}

impl PreeditState {
    /// Clear preedit state (called on commit or deactivate).
    pub fn clear(&mut self) {
        self.active = false;
        self.text.clear();
        self.cursor_pos = 0;
        self.anchor_pos = None;
        self.cursor_rect = None;
    }
}

/// Connection state to the fcitx5 input method daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FcitxConnectionState {
    /// Not yet attempted to connect.
    Disconnected,
    /// D-Bus name acquired or Unix socket connected; ready for requests.
    Connected,
    /// Connection attempt failed; will retry on next tick.
    Failed,
}

/// Top-level IME manager. Created once by main.rs; lives for the compositor
/// session lifetime. Bridges text-input-v3 clients to fcitx5 via
/// input-method-v2 and manages Indic layout state.
pub struct ImeManager {
    /// Ordered list of enabled Indic layouts for cycling.
    enabled_layouts: Vec<IndicLanguage>,
    /// Index into `enabled_layouts` for the currently active layout.
    active_layout_index: usize,
    /// Current preedit composition state.
    pub preedit: PreeditState,
    /// fcitx5 connection lifecycle state.
    connection_state: FcitxConnectionState,
    /// Per-language engine configuration cache.
    _engine_config: HashMap<IndicLanguage, String>,
}

impl ImeManager {
    /// Create a new IME manager with default Indic layouts enabled.
    pub fn new() -> Self {
        let enabled_layouts = vec![
            IndicLanguage::Hindi,
            IndicLanguage::Tamil,
            IndicLanguage::Telugu,
            IndicLanguage::Bengali,
            IndicLanguage::Marathi,
        ];
        info!(
            layouts = ?enabled_layouts.iter().map(|l| l.display_name()).collect::<Vec<_>>(),
            "IME manager initialized (row 873)"
        );
        Self {
            enabled_layouts,
            active_layout_index: 0,
            preedit: PreeditState::default(),
            connection_state: FcitxConnectionState::Disconnected,
            _engine_config: HashMap::new(),
        }
    }

    /// Returns the currently active Indic layout.
    pub fn active_layout(&self) -> IndicLanguage {
        self.enabled_layouts[self.active_layout_index]
    }

    /// Cycle to the next enabled Indic layout (Super+Space handler).
    /// Returns the newly active layout.
    pub fn cycle_layout(&mut self) -> IndicLanguage {
        if self.enabled_layouts.is_empty() {
            warn!("cycle_layout called with no enabled layouts");
            return IndicLanguage::Hindi;
        }
        self.active_layout_index = (self.active_layout_index + 1) % self.enabled_layouts.len();
        let layout = self.active_layout();
        info!(
            layout = layout.display_name(),
            engine = layout.fcitx_engine(),
            "IME layout cycled (row 873)"
        );
        layout
    }

    /// Activate IME for a focused text field. Sends activate request to fcitx5
    /// and prepares preedit state for incoming composition events.
    pub fn activate(&mut self, cursor_rect: Option<(i32, i32, i32, i32)>) {
        self.preedit.cursor_rect = cursor_rect;
        if self.connection_state == FcitxConnectionState::Connected {
            debug!(
                layout = self.active_layout().display_name(),
                "IME activated for text field"
            );
            // TODO(row 873): send org.fcitx.Fcitx5.InputMethod.Activate via D-Bus
        } else {
            debug!("IME activate requested but fcitx5 not connected; attempting connect");
            self.try_connect();
        }
    }

    /// Deactivate IME when text field loses focus. Clears preedit and sends
    /// deactivate request to fcitx5.
    pub fn deactivate(&mut self) {
        self.preedit.clear();
        if self.connection_state == FcitxConnectionState::Connected {
            debug!("IME deactivated");
            // TODO(row 873): send org.fcitx.Fcitx5.InputMethod.Deactivate via D-Bus
        }
    }

    /// Handle a preedit update from fcitx5. Updates internal preedit state
    /// so the compositor can render the inline composition overlay.
    pub fn update_preedit(&mut self, text: String, cursor_pos: usize, anchor_pos: Option<usize>) {
        self.preedit.active = !text.is_empty();
        self.preedit.text = text;
        self.preedit.cursor_pos = cursor_pos;
        self.preedit.anchor_pos = anchor_pos;
        trace_preedit(&self.preedit);
    }

    /// Handle a commit from fcitx5. Returns the committed text and clears
    /// preedit state. The caller forwards this to the focused client via
    /// text-input-v3 commit_string.
    pub fn commit(&mut self, text: String) -> String {
        debug!(committed = %text, "IME commit (row 873)");
        self.preedit.clear();
        text
    }

    /// Attempt to connect to fcitx5 via D-Bus. In production this acquires
    /// the org.fcitx.Fcitx5 name; here we simulate success for testing.
    pub fn try_connect(&mut self) {
        // TODO(row 873): real D-Bus connection via zbus
        // For now, simulate successful connection so the rest of the
        // compositor can be tested without a running fcitx5 daemon.
        self.connection_state = FcitxConnectionState::Connected;
        info!("fcitx5 connection established (simulated for row 873)");
    }

    /// Returns the current fcitx5 connection state.
    pub fn connection_state(&self) -> FcitxConnectionState {
        self.connection_state
    }

    /// Returns the number of enabled Indic layouts.
    pub fn layout_count(&self) -> usize {
        self.enabled_layouts.len()
    }

    /// Per-tick processing: retry failed connections, poll for pending events.
    pub fn tick(&mut self) {
        if self.connection_state == FcitxConnectionState::Failed {
            self.try_connect();
        }
        // TODO(row 873): poll D-Bus for pending preedit/commit events
    }
}

fn trace_preedit(preedit: &PreeditState) {
    if preedit.active {
        debug!(
            text = %preedit.text,
            cursor = preedit.cursor_pos,
            anchor = ?preedit.anchor_pos,
            "preedit updated"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layouts_include_all_five_indic_languages() {
        let mgr = ImeManager::new();
        assert_eq!(mgr.layout_count(), 5);
        assert_eq!(mgr.active_layout(), IndicLanguage::Hindi);
    }

    #[test]
    fn cycle_layout_wraps_around() {
        let mut mgr = ImeManager::new();
        assert_eq!(mgr.active_layout(), IndicLanguage::Hindi);
        assert_eq!(mgr.cycle_layout(), IndicLanguage::Tamil);
        assert_eq!(mgr.cycle_layout(), IndicLanguage::Telugu);
        assert_eq!(mgr.cycle_layout(), IndicLanguage::Bengali);
        assert_eq!(mgr.cycle_layout(), IndicLanguage::Marathi);
        // Wraps back to Hindi
        assert_eq!(mgr.cycle_layout(), IndicLanguage::Hindi);
    }

    #[test]
    fn activate_sets_cursor_rect_and_connects() {
        let mut mgr = ImeManager::new();
        assert_eq!(mgr.connection_state(), FcitxConnectionState::Disconnected);
        mgr.activate(Some((100, 200, 10, 20)));
        assert_eq!(mgr.connection_state(), FcitxConnectionState::Connected);
        assert_eq!(mgr.preedit.cursor_rect, Some((100, 200, 10, 20)));
    }

    #[test]
    fn deactivate_clears_preedit() {
        let mut mgr = ImeManager::new();
        mgr.update_preedit("नम".to_string(), 2, None);
        assert!(mgr.preedit.active);
        mgr.deactivate();
        assert!(!mgr.preedit.active);
        assert!(mgr.preedit.text.is_empty());
        assert_eq!(mgr.preedit.cursor_pos, 0);
    }

    #[test]
    fn update_preedit_sets_active_state() {
        let mut mgr = ImeManager::new();
        assert!(!mgr.preedit.active);
        mgr.update_preedit("நன்".to_string(), 3, Some(1));
        assert!(mgr.preedit.active);
        assert_eq!(mgr.preedit.text, "நன்");
        assert_eq!(mgr.preedit.cursor_pos, 3);
        assert_eq!(mgr.preedit.anchor_pos, Some(1));
    }

    #[test]
    fn update_preedit_empty_string_deactivates() {
        let mut mgr = ImeManager::new();
        mgr.update_preedit("ते".to_string(), 2, None);
        assert!(mgr.preedit.active);
        mgr.update_preedit(String::new(), 0, None);
        assert!(!mgr.preedit.active);
    }

    #[test]
    fn commit_returns_text_and_clears_preedit() {
        let mut mgr = ImeManager::new();
        mgr.update_preedit("నమ".to_string(), 2, None);
        let committed = mgr.commit("నమస్కారం".to_string());
        assert_eq!(committed, "నమస్కారం");
        assert!(!mgr.preedit.active);
        assert!(mgr.preedit.text.is_empty());
    }

    #[test]
    fn indic_language_display_names_are_correct() {
        assert_eq!(IndicLanguage::Hindi.display_name(), "हिन्दी");
        assert_eq!(IndicLanguage::Tamil.display_name(), "தமிழ்");
        assert_eq!(IndicLanguage::Telugu.display_name(), "తెలుగు");
        assert_eq!(IndicLanguage::Bengali.display_name(), "বাংলা");
        assert_eq!(IndicLanguage::Marathi.display_name(), "मराठी");
    }

    #[test]
    fn indic_language_xkb_layouts_are_valid() {
        // All layouts should start with "in-" prefix for Indian keyboards
        for lang in [
            IndicLanguage::Hindi,
            IndicLanguage::Tamil,
            IndicLanguage::Telugu,
            IndicLanguage::Bengali,
            IndicLanguage::Marathi,
        ] {
            assert!(
                lang.xkb_layout().starts_with("in-"),
                "{:?} layout {} missing in- prefix",
                lang,
                lang.xkb_layout()
            );
        }
    }

    #[test]
    fn indic_language_fcitx_engines_use_m17n_prefix() {
        for lang in [
            IndicLanguage::Hindi,
            IndicLanguage::Tamil,
            IndicLanguage::Telugu,
            IndicLanguage::Bengali,
            IndicLanguage::Marathi,
        ] {
            assert!(
                lang.fcitx_engine().starts_with("m17n:"),
                "{:?} engine {} missing m17n: prefix",
                lang,
                lang.fcitx_engine()
            );
        }
    }

    #[test]
    fn tick_retries_failed_connection() {
        let mut mgr = ImeManager::new();
        // Simulate a failed connection
        mgr.connection_state = FcitxConnectionState::Failed;
        mgr.tick();
        assert_eq!(mgr.connection_state(), FcitxConnectionState::Connected);
    }
}
