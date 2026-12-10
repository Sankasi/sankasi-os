//! BL2825: Live USB boot menu — three options in vertical stack (centred,
//! max-width 480 px): "Try Sankasi OS" (default, accent highlight),
//! "Install Sankasi OS", "Check media integrity"; each option 48 px tall
//! with 8 px gap (space.2); background uses surface token with subtle
//! wallpaper preview at 20% opacity; keyboard selection with Up/Down arrows,
//! Enter confirms; timeout 30 s defaults to Try.
//! Design decision: try-first reduces install anxiety.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Maximum width of the boot menu panel in pixels.
pub const MENU_MAX_WIDTH: u32 = 480;

/// Height of each menu option in pixels.
pub const OPTION_HEIGHT: u32 = 48;

/// Gap between menu options in pixels (space.2).
pub const OPTION_GAP: u32 = 8;

/// Wallpaper preview opacity behind the menu (20%).
pub const WALLPAPER_OPACITY: f32 = 0.20;

/// Timeout in seconds before the default action is taken.
pub const TIMEOUT_SECS: u64 = 30;

/// The three boot menu options in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootOption {
    /// Try Sankasi OS without installing (default).
    Try,
    /// Install Sankasi OS to disk.
    Install,
    /// Verify the live USB media integrity.
    CheckMedia,
}

impl BootOption {
    /// All options in display order.
    pub const ALL: [BootOption; 3] = [BootOption::Try, BootOption::Install, BootOption::CheckMedia];

    /// The display label for this option.
    pub fn label(self) -> &'static str {
        match self {
            BootOption::Try => "Try Sankasi OS",
            BootOption::Install => "Install Sankasi OS",
            BootOption::CheckMedia => "Check media integrity",
        }
    }

    /// Whether this is the default option (highlighted with accent).
    pub fn is_default(self) -> bool {
        matches!(self, BootOption::Try)
    }
}

/// State machine for the boot menu: tracks selected option, elapsed time,
/// and whether the user has interacted (pausing the timeout).
#[derive(Debug, Clone)]
pub struct BootMenu {
    /// Currently selected option index (0 = Try, 1 = Install, 2 = CheckMedia).
    pub selected: usize,
    /// Seconds elapsed since menu appeared.
    pub elapsed_secs: u64,
    /// Whether the user has pressed any key (pauses timeout countdown).
    pub user_interacted: bool,
    /// Whether the menu has been confirmed (Enter pressed or timeout expired).
    pub confirmed: Option<BootOption>,
}

impl BootMenu {
    /// Create a new boot menu with Try selected and timeout running.
    pub fn new() -> Self {
        BootMenu {
            selected: 0,
            elapsed_secs: 0,
            user_interacted: false,
            confirmed: None,
        }
    }

    /// The currently selected option.
    pub fn current_option(&self) -> BootOption {
        BootOption::ALL[self.selected]
    }

    /// Move selection up (wraps to bottom).
    pub fn move_up(&mut self) {
        self.user_interacted = true;
        if self.selected == 0 {
            self.selected = BootOption::ALL.len() - 1;
        } else {
            self.selected -= 1;
        }
    }

    /// Move selection down (wraps to top).
    pub fn move_down(&mut self) {
        self.user_interacted = true;
        self.selected = (self.selected + 1) % BootOption::ALL.len();
    }

    /// Confirm the current selection.
    pub fn confirm(&mut self) -> BootOption {
        let opt = self.current_option();
        self.confirmed = Some(opt);
        opt
    }

    /// Advance the timer by one second. Returns the auto-selected option
    /// if the timeout expired without user interaction, or None otherwise.
    pub fn tick(&mut self) -> Option<BootOption> {
        if self.confirmed.is_some() || self.user_interacted {
            return None;
        }
        self.elapsed_secs += 1;
        if self.elapsed_secs >= TIMEOUT_SECS {
            self.confirmed = Some(BootOption::Try);
            Some(BootOption::Try)
        } else {
            None
        }
    }

    /// Remaining seconds until auto-selection, or None if user interacted
    /// or already confirmed.
    pub fn remaining_secs(&self) -> Option<u64> {
        if self.confirmed.is_some() || self.user_interacted {
            None
        } else {
            Some(TIMEOUT_SECS.saturating_sub(self.elapsed_secs))
        }
    }

    /// Total height of the menu panel including all options and gaps.
    pub fn panel_height() -> u32 {
        let n = BootOption::ALL.len() as u32;
        n * OPTION_HEIGHT + (n - 1) * OPTION_GAP
    }
}

// ---------------------------------------------------------------------------
// BL2825 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2825_tests {
    use super::*;

    /// BL2825: menu starts with Try selected as default.
    #[test]
    fn bl2825_default_is_try() {
        let menu = BootMenu::new();
        assert_eq!(menu.current_option(), BootOption::Try,
            "BL2825: default must be Try Sankasi OS");
        assert_eq!(menu.selected, 0);
        assert!(BootOption::Try.is_default());
        assert!(!BootOption::Install.is_default());
        assert!(!BootOption::CheckMedia.is_default());
    }

    /// BL2825: Down arrow cycles through options in order.
    #[test]
    fn bl2825_down_cycles_through_options() {
        let mut menu = BootMenu::new();
        assert_eq!(menu.current_option(), BootOption::Try);
        menu.move_down();
        assert_eq!(menu.current_option(), BootOption::Install,
            "BL2825: Down from Try must select Install");
        menu.move_down();
        assert_eq!(menu.current_option(), BootOption::CheckMedia,
            "BL2825: Down from Install must select CheckMedia");
        menu.move_down();
        assert_eq!(menu.current_option(), BootOption::Try,
            "BL2825: Down from CheckMedia must wrap to Try");
    }

    /// BL2825: Up arrow cycles through options in reverse order.
    #[test]
    fn bl2825_up_cycles_reverse() {
        let mut menu = BootMenu::new();
        menu.move_up();
        assert_eq!(menu.current_option(), BootOption::CheckMedia,
            "BL2825: Up from Try must wrap to CheckMedia");
        menu.move_up();
        assert_eq!(menu.current_option(), BootOption::Install);
        menu.move_up();
        assert_eq!(menu.current_option(), BootOption::Try);
    }

    /// BL2825: Enter confirms the current selection.
    #[test]
    fn bl2825_enter_confirms_selection() {
        let mut menu = BootMenu::new();
        menu.move_down(); // select Install
        let result = menu.confirm();
        assert_eq!(result, BootOption::Install,
            "BL2825: Enter must confirm the selected option");
        assert_eq!(menu.confirmed, Some(BootOption::Install));
    }

    /// BL2825: timeout at 30 s auto-selects Try when no interaction.
    #[test]
    fn bl2825_timeout_defaults_to_try() {
        let mut menu = BootMenu::new();
        for _ in 0..29 {
            assert!(menu.tick().is_none(), "must not trigger before 30 s");
        }
        let result = menu.tick();
        assert_eq!(result, Some(BootOption::Try),
            "BL2825: timeout at 30 s must auto-select Try");
        assert_eq!(menu.confirmed, Some(BootOption::Try));
    }

    /// BL2825: user interaction pauses the timeout.
    #[test]
    fn bl2825_interaction_pauses_timeout() {
        let mut menu = BootMenu::new();
        for _ in 0..15 {
            menu.tick();
        }
        menu.move_down(); // user interacts
        assert!(menu.user_interacted);
        // Further ticks should not trigger timeout
        for _ in 0..30 {
            assert!(menu.tick().is_none(),
                "BL2825: timeout must not fire after user interaction");
        }
        assert!(menu.remaining_secs().is_none(),
            "BL2825: remaining_secs must be None after interaction");
    }

    /// BL2825: constants match spec values.
    #[test]
    fn bl2825_constants_match_spec() {
        assert_eq!(MENU_MAX_WIDTH, 480, "BL2825: max width must be 480 px");
        assert_eq!(OPTION_HEIGHT, 48, "BL2825: option height must be 48 px");
        assert_eq!(OPTION_GAP, 8, "BL2825: gap must be 8 px (space.2)");
        assert!((WALLPAPER_OPACITY - 0.20).abs() < f32::EPSILON,
            "BL2825: wallpaper opacity must be 20%");
        assert_eq!(TIMEOUT_SECS, 30, "BL2825: timeout must be 30 s");
    }

    /// BL2825: option labels match spec exactly.
    #[test]
    fn bl2825_option_labels_match_spec() {
        assert_eq!(BootOption::Try.label(), "Try Sankasi OS");
        assert_eq!(BootOption::Install.label(), "Install Sankasi OS");
        assert_eq!(BootOption::CheckMedia.label(), "Check media integrity");
    }

    /// BL2825: panel height accounts for all options and gaps.
    #[test]
    fn bl2825_panel_height_correct() {
        // 3 options × 48 px + 2 gaps × 8 px = 144 + 16 = 160
        assert_eq!(BootMenu::panel_height(), 160,
            "BL2825: panel height must be 3×48 + 2×8 = 160 px");
    }

    /// BL2825: remaining_secs counts down correctly.
    #[test]
    fn bl2825_remaining_secs_counts_down() {
        let mut menu = BootMenu::new();
        assert_eq!(menu.remaining_secs(), Some(30));
        menu.tick();
        assert_eq!(menu.remaining_secs(), Some(29));
        for _ in 0..9 { menu.tick(); }
        assert_eq!(menu.remaining_secs(), Some(20));
    }

    /// BL2825: confirmed menu does not tick further.
    #[test]
    fn bl2825_confirmed_menu_does_not_tick() {
        let mut menu = BootMenu::new();
        menu.confirm();
        assert!(menu.tick().is_none(),
            "BL2825: confirmed menu must not auto-select");
        assert!(menu.remaining_secs().is_none());
    }

    /// BL2825: all three options are present in ALL array.
    #[test]
    fn bl2825_all_options_present() {
        assert_eq!(BootOption::ALL.len(), 3);
        assert_eq!(BootOption::ALL[0], BootOption::Try);
        assert_eq!(BootOption::ALL[1], BootOption::Install);
        assert_eq!(BootOption::ALL[2], BootOption::CheckMedia);
    }
}
