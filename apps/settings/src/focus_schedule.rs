//! BL2781: Focus mode scheduling — days-of-week checkboxes plus start/end time
//! pickers; overlapping schedules resolve by most-specific mode winning
//! (Custom > Work > Personal > Do Not Disturb); the active scheduled mode
//! auto-activates at its start time. Design decision: deterministic priority
//! avoids ambiguity.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// BL3582: Wire sankasi-focus crate into the Settings binary so its public API
// is reachable from the shipped binary. The crate defines FocusConfig,
// FocusMode, NotificationBehaviour, builtin_modes() and default_config_path();
// without this wiring the crate has no non-test caller reaching any binary.
// ---------------------------------------------------------------------------

/// Return the built-in focus modes from the sankasi-focus crate.
/// This ensures the crate's public types and functions are linked into the
/// Settings binary, resolving the WIRING-FAIL where nothing outside tests
/// called them.
pub fn builtin_focus_modes() -> Vec<sankasi_focus::FocusMode> {
    sankasi_focus::builtin_modes()
}

/// Return the default focus configuration path from the sankasi-focus crate.
pub fn focus_config_path() -> Option<std::path::PathBuf> {
    sankasi_focus::default_config_path()
}

/// Construct a default FocusConfig using the crate's builtin_modes().
/// Used by the Settings Focus pane to initialize the mode list when no
/// user config exists on disk.
pub fn default_focus_config() -> sankasi_focus::FocusConfig {
    sankasi_focus::FocusConfig::default()
}

/// A focus mode that can be scheduled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FocusMode {
    /// Do Not Disturb — lowest priority (0).
    DoNotDisturb = 0,
    /// Personal — priority 1.
    Personal = 1,
    /// Work — priority 2.
    Work = 2,
    /// Custom — highest priority (3).
    Custom = 3,
}

#[allow(dead_code)]
impl FocusMode {
    /// All modes in ascending priority order.
    pub const ALL: [FocusMode; 4] = [
        FocusMode::DoNotDisturb,
        FocusMode::Personal,
        FocusMode::Work,
        FocusMode::Custom,
    ];

    /// Display label for UI.
    pub fn label(self) -> &'static str {
        match self {
            FocusMode::DoNotDisturb => "Do Not Disturb",
            FocusMode::Personal => "Personal",
            FocusMode::Work => "Work",
            FocusMode::Custom => "Custom",
        }
    }

    /// Numeric priority (higher wins).
    pub fn priority(self) -> u8 {
        self as u8
    }
}

/// Days of the week as a bitmask (bit 0 = Monday, bit 6 = Sunday).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekDays(pub u8);

impl WeekDays {
    #[allow(dead_code)]
    pub const NONE: WeekDays = WeekDays(0);
    pub const ALL: WeekDays = WeekDays(0b0111_1111);
    pub const WEEKDAYS: WeekDays = WeekDays(0b0001_1111); // Mon–Fri (bits 0–4)
    #[allow(dead_code)]
    pub const WEEKENDS: WeekDays = WeekDays(0b0110_0000); // Sat + Sun (bits 5–6)

    /// Create from individual day flags (Mon=bit0 .. Sun=bit6).
    #[allow(dead_code)]
    pub fn from_days(mon: bool, tue: bool, wed: bool, thu: bool, fri: bool, sat: bool, sun: bool) -> Self {
        let mut bits = 0u8;
        if mon { bits |= 1 << 0; }
        if tue { bits |= 1 << 1; }
        if wed { bits |= 1 << 2; }
        if thu { bits |= 1 << 3; }
        if fri { bits |= 1 << 4; }
        if sat { bits |= 1 << 5; }
        if sun { bits |= 1 << 6; }
        WeekDays(bits)
    }

    /// Whether a given weekday (0=Mon .. 6=Sun) is included.
    pub fn includes(self, weekday: u8) -> bool {
        weekday < 7 && (self.0 & (1 << weekday)) != 0
    }

    /// Whether any day is selected.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// A schedule entry for one focus mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusSchedule {
    /// Which focus mode this schedule controls.
    pub mode: FocusMode,
    /// Which days of the week this schedule applies to.
    pub days: WeekDays,
    /// Start time in minutes after midnight (0..1439).
    pub start_minutes: u16,
    /// End time in minutes after midnight (0..1439). Must be > start_minutes
    /// (overnight spans are not supported in v1).
    pub end_minutes: u16,
    /// Whether this schedule entry is enabled.
    pub enabled: bool,
}

impl FocusSchedule {
    /// Whether this schedule is active at the given weekday and time-of-day.
    /// `weekday`: 0=Monday .. 6=Sunday.
    /// `minutes`: minutes after midnight (0..1439).
    pub fn is_active_at(&self, weekday: u8, minutes: u16) -> bool {
        self.enabled
            && !self.days.is_empty()
            && self.days.includes(weekday)
            && minutes >= self.start_minutes
            && minutes < self.end_minutes
    }
}

/// Resolve which focus mode should be active given a set of schedules and a
/// point in time. Returns `None` when no schedule is active. When multiple
/// schedules overlap, the one with the highest priority wins (Custom > Work >
/// Personal > Do Not Disturb).
pub fn resolve_active(schedules: &[FocusSchedule], weekday: u8, minutes: u16) -> Option<FocusMode> {
    schedules
        .iter()
        .filter(|s| s.is_active_at(weekday, minutes))
        .max_by_key(|s| s.mode.priority())
        .map(|s| s.mode)
}

/// Format minutes-after-midnight as "HH:MM".
pub fn fmt_time(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Parse "HH:MM" to minutes after midnight. Returns None on invalid input.
pub fn parse_time(s: &str) -> Option<u16> {
    let (h_str, m_str) = s.split_once(':')?;
    let h: u16 = h_str.parse().ok()?;
    let m: u16 = m_str.parse().ok()?;
    if h < 24 && m < 60 { Some(h * 60 + m) } else { None }
}

// ---------------------------------------------------------------------------
// BL2781 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2781_tests {
    use super::*;

    /// Helper: Friday = weekday 4.
    const FRIDAY: u8 = 4;

    /// Helper: build a Work schedule Mon–Fri 09:00–17:00.
    fn work_schedule() -> FocusSchedule {
        FocusSchedule {
            mode: FocusMode::Work,
            days: WeekDays::WEEKDAYS,
            start_minutes: 9 * 60,  // 540
            end_minutes: 17 * 60,   // 1020
            enabled: true,
        }
    }

    /// Helper: build a Personal schedule daily 18:00–22:00.
    fn personal_schedule() -> FocusSchedule {
        FocusSchedule {
            mode: FocusMode::Personal,
            days: WeekDays::ALL,
            start_minutes: 18 * 60, // 1080
            end_minutes: 22 * 60,   // 1320
            enabled: true,
        }
    }

    /// BL2781: Friday 17:30 — neither Work (ended 17:00) nor Personal (starts 18:00) is active.
    #[test]
    fn bl2781_friday_1730_neither_active() {
        let schedules = vec![work_schedule(), personal_schedule()];
        let minutes = 17 * 60 + 30; // 1050
        let active = resolve_active(&schedules, FRIDAY, minutes);
        assert!(active.is_none(), "BL2781: 17:30 Friday must have no active mode, got {:?}", active);
    }

    /// BL2781: Friday 18:00 — Personal activates (Work ended at 17:00).
    #[test]
    fn bl2781_friday_1800_personal_activates() {
        let schedules = vec![work_schedule(), personal_schedule()];
        let minutes = 18 * 60; // 1080
        let active = resolve_active(&schedules, FRIDAY, minutes);
        assert_eq!(active, Some(FocusMode::Personal), "BL2781: 18:00 Friday must activate Personal");
    }

    /// BL2781: Friday 10:00 — Work is active (within 09:00–17:00).
    #[test]
    fn bl2781_friday_1000_work_active() {
        let schedules = vec![work_schedule(), personal_schedule()];
        let minutes = 10 * 60; // 600
        let active = resolve_active(&schedules, FRIDAY, minutes);
        assert_eq!(active, Some(FocusMode::Work), "BL2781: 10:00 Friday must activate Work");
    }

    /// BL2781: Saturday 10:00 — Work is NOT active (weekdays only), Personal is NOT active (starts 18:00).
    #[test]
    fn bl2781_saturday_1000_neither_active() {
        let saturday: u8 = 5;
        let schedules = vec![work_schedule(), personal_schedule()];
        let minutes = 10 * 60;
        let active = resolve_active(&schedules, saturday, minutes);
        assert!(active.is_none(), "BL2781: Saturday 10:00 must have no active mode");
    }

    /// BL2781: Saturday 19:00 — Personal IS active (daily schedule).
    #[test]
    fn bl2781_saturday_1900_personal_active() {
        let saturday: u8 = 5;
        let schedules = vec![work_schedule(), personal_schedule()];
        let minutes = 19 * 60;
        let active = resolve_active(&schedules, saturday, minutes);
        assert_eq!(active, Some(FocusMode::Personal), "BL2781: Saturday 19:00 must activate Personal");
    }

    /// BL2781: overlapping schedules — higher priority wins (Custom > Work).
    #[test]
    fn bl2781_overlap_higher_priority_wins() {
        let custom = FocusSchedule {
            mode: FocusMode::Custom,
            days: WeekDays::WEEKDAYS,
            start_minutes: 9 * 60,
            end_minutes: 12 * 60,
            enabled: true,
        };
        let schedules = vec![work_schedule(), custom];
        let minutes = 10 * 60; // within both Work and Custom
        let active = resolve_active(&schedules, FRIDAY, minutes);
        assert_eq!(active, Some(FocusMode::Custom), "BL2781: Custom must win over Work when overlapping");
    }

    /// BL2781: disabled schedule is ignored.
    #[test]
    fn bl2781_disabled_schedule_ignored() {
        let mut work = work_schedule();
        work.enabled = false;
        let schedules = vec![work];
        let active = resolve_active(&schedules, FRIDAY, 10 * 60);
        assert!(active.is_none(), "BL2781: disabled schedule must not activate");
    }

    /// BL2781: empty schedules returns None.
    #[test]
    fn bl2781_empty_schedules_returns_none() {
        let active = resolve_active(&[], FRIDAY, 10 * 60);
        assert!(active.is_none(), "BL2781: empty schedules must return None");
    }

    /// BL2781: priority ordering is Custom > Work > Personal > DoNotDisturb.
    #[test]
    fn bl2781_priority_ordering_correct() {
        assert!(FocusMode::Custom.priority() > FocusMode::Work.priority());
        assert!(FocusMode::Work.priority() > FocusMode::Personal.priority());
        assert!(FocusMode::Personal.priority() > FocusMode::DoNotDisturb.priority());
    }

    /// BL2781: WeekDays::WEEKDAYS includes Mon–Fri but not Sat/Sun.
    #[test]
    fn bl2781_weekdays_mask_correct() {
        for d in 0..5 {
            assert!(WeekDays::WEEKDAYS.includes(d), "BL2781: weekday {} must be included", d);
        }
        assert!(!WeekDays::WEEKDAYS.includes(5), "BL2781: Saturday must not be in WEEKDAYS");
        assert!(!WeekDays::WEEKDAYS.includes(6), "BL2781: Sunday must not be in WEEKDAYS");
    }

    /// BL2781: parse_time and fmt_time round-trip correctly.
    #[test]
    fn bl2781_time_parse_format_roundtrip() {
        assert_eq!(parse_time("09:00"), Some(540));
        assert_eq!(parse_time("17:30"), Some(1050));
        assert_eq!(parse_time("23:59"), Some(1439));
        assert_eq!(parse_time("24:00"), None, "BL2781: invalid hour must return None");
        assert_eq!(parse_time("12:60"), None, "BL2781: invalid minute must return None");
        assert_eq!(fmt_time(540), "09:00");
        assert_eq!(fmt_time(1050), "17:30");
        assert_eq!(fmt_time(0), "00:00");
    }

    /// BL2781: boundary — exactly at end_minutes is NOT active (exclusive end).
    #[test]
    fn bl2781_end_boundary_exclusive() {
        let schedules = vec![work_schedule()];
        let active = resolve_active(&schedules, FRIDAY, 17 * 60); // exactly 17:00
        assert!(active.is_none(), "BL2781: exactly at end time must NOT be active (exclusive)");
    }

    /// BL2781: boundary — exactly at start_minutes IS active (inclusive start).
    #[test]
    fn bl2781_start_boundary_inclusive() {
        let schedules = vec![work_schedule()];
        let active = resolve_active(&schedules, FRIDAY, 9 * 60); // exactly 09:00
        assert_eq!(active, Some(FocusMode::Work), "BL2781: exactly at start time must be active");
    }
}