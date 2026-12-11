//! BL2626 / BL2629: the values behind the Mouse & Touchpad and Date & Time panes, as plain functions the panes, the compositor and the bar
//! can share and test: the slider ranges and steps, what a pointer speed does to motion, when a touchpad ignores a touch while keys are
//! typed, and the strftime pattern the clock is drawn with (with the live preview and its 300 ms debounce).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ---- BL2626: Mouse & Touchpad ----------------------------------------------------------------------------------------------------

/// Pointer speed: a multiplier on pointer motion, 0.1 to 3.0 in steps of 0.1, 1.0 by default.
pub const POINTER_SPEED: Range = Range { min: 0.1, max: 3.0, step: 0.1, default: 1.0 };
/// Double-click delay in ms: 200 to 800 in steps of 50, 400 by default (the compositor's old fixed value).
pub const DOUBLE_CLICK_MS: Range = Range { min: 200.0, max: 800.0, step: 50.0, default: 400.0 };
/// Touchpad sensitivity: a multiplier on touchpad motion, 0.1 to 3.0 in steps of 0.1, 1.0 by default.
pub const TOUCHPAD_SENSITIVITY: Range = Range { min: 0.1, max: 3.0, step: 0.1, default: 1.0 };

// ---- BL3114: Three-segment stepped sensitivity -----------------------------------------------------------

/// BL3114: touchpad sensitivity segment — Low, Medium or High.
/// Replaces the continuous slider with a three-position stepped control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensitivitySegment {
    Low,
    Medium,
    High,
}

impl SensitivitySegment {
    /// All segments in display order.
    pub const ALL: [SensitivitySegment; 3] = [Self::Low, Self::Medium, Self::High];

    /// The libinput-compatible multiplier each segment maps to.
    pub fn multiplier(self) -> f64 {
        match self {
            Self::Low => 0.5,
            Self::Medium => 1.0,
            Self::High => 2.0,
        }
    }

    /// Human-readable label for the segment.
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    /// Map a legacy continuous sensitivity value to the nearest segment.
    pub fn from_continuous(v: f64) -> Self {
        if v < 0.75 {
            Self::Low
        } else if v < 1.5 {
            Self::Medium
        } else {
            Self::High
        }
    }

    /// Index into `ALL` (0 = Low, 1 = Medium, 2 = High).
    pub fn index(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }

    /// Segment from index (clamped to valid range).
    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(2)]
    }
}

/// BL3114: segment selection snap duration per look-and-feel.md §9 (`instant` token).
pub const SEGMENT_SNAP_MS: u32 = 80;

/// A slider's range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
}

impl Range {
    /// `v` moved to the nearest step inside the range (a non-number gives the default).
    pub fn quantize(&self, v: f64) -> f64 {
        if !v.is_finite() {
            return self.default;
        }
        let v = v.clamp(self.min, self.max);
        let steps = ((v - self.min) / self.step).round();
        // round to the step's own precision so 0.1 steps do not drift (0.30000000000000004)
        let q = self.min + steps * self.step;
        (q * 1000.0).round() / 1000.0
    }

    /// How many positions the slider has.
    pub fn positions(&self) -> usize {
        ((self.max - self.min) / self.step).round() as usize + 1
    }
}

/// The motion after the pointer speed: `(dx, dy)` times `speed`.
pub fn scale_motion(dx: f64, dy: f64, speed: f64) -> (f64, f64) {
    (dx * speed, dy * speed)
}

/// What libinput's own acceleration offset (-1.0 to 1.0, 0 flat) a speed multiplier stands for, for devices that only take that: 1.0 is flat,
/// 3.0 the fastest, 0.1 the slowest.
pub fn libinput_offset(speed: f64) -> f64 {
    let s = POINTER_SPEED.quantize(speed);
    if s >= 1.0 { (s - 1.0) / (POINTER_SPEED.max - 1.0) } else { (s - 1.0) / (1.0 - POINTER_SPEED.min) }
}

/// BL3114: touchpad re-enable delay after typing stops (ms).
pub const DWT_REENABLE_MS: u64 = 300;

/// Disable while typing: the touchpad ignores touches for `hold` after each key press.
/// BL3114: default hold is 300 ms so the touchpad re-enables within 300 ms of lifting hands.
#[derive(Clone, Copy, Debug)]
pub struct TypingGuard {
    pub enabled: bool,
    pub hold: Duration,
    last_key: Option<Instant>,
}

impl TypingGuard {
    pub fn new(enabled: bool) -> Self {
        TypingGuard { enabled, hold: Duration::from_millis(DWT_REENABLE_MS), last_key: None }
    }

    /// A key was pressed at `now`.
    pub fn key(&mut self, now: Instant) {
        self.last_key = Some(now);
    }

    /// Whether a touchpad event at `now` is accepted.
    pub fn touch_allowed(&self, now: Instant) -> bool {
        !self.enabled || self.last_key.is_none_or(|t| now.saturating_duration_since(t) >= self.hold)
    }
}

// ---- BL3379: Mouse acceleration toggle and curve slider ---------------------------------------------------

/// BL3379: acceleration factor slider range — 0.0 to 2.0 in 0.1 steps, default 1.0.
pub const ACCEL_FACTOR: Range = Range { min: 0.0, max: 2.0, step: 0.1, default: 1.0 };

/// BL3379: fast token from look-and-feel.md §9 (140 ms) for cursor preview animation.
pub const ACCEL_PREVIEW_FAST_MS: u64 = 140;

/// BL3379: reference physical movement in pixels for the live preview.
/// Represents a fixed 10 cm physical mouse movement at standard DPI (96 dpi ≈ 378 px).
pub const ACCEL_PREVIEW_PHYSICAL_PX: f64 = 378.0;

/// BL3379: compute the cursor travel distance in pixels for a fixed physical movement,
/// given the current acceleration factor. When acceleration is disabled, factor is ignored
/// and the base pointer speed applies directly.
pub fn accel_preview_cursor_distance(factor: f64, accel_enabled: bool, pointer_speed: f64) -> f64 {
    let effective = if accel_enabled {
        ACCEL_FACTOR.quantize(factor) * pointer_speed
    } else {
        pointer_speed
    };
    ACCEL_PREVIEW_PHYSICAL_PX * effective
}

/// BL3379: libinput acceleration profile name for the toggle.
/// "adaptive" enables the default libinput acceleration curve;
/// "flat" disables acceleration (linear 1:1 mapping).
pub fn accel_profile_name(enabled: bool) -> &'static str {
    if enabled { "adaptive" } else { "flat" }
}

// ---- BL2629: Date & Time format --------------------------------------------------------------------------------------------------

/// The clock format choices of the pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockFormat {
    System,
    H24,
    H12,
    Custom,
}

impl ClockFormat {
    pub const ALL: [ClockFormat; 4] = [ClockFormat::System, ClockFormat::H24, ClockFormat::H12, ClockFormat::Custom];

    pub fn label(self) -> &'static str {
        match self {
            ClockFormat::System => "System default",
            ClockFormat::H24 => "24-hour",
            ClockFormat::H12 => "12-hour AM/PM",
            ClockFormat::Custom => "Custom",
        }
    }

    /// The value stored in desktop.json.
    pub fn id(self) -> &'static str {
        match self {
            ClockFormat::System => "system",
            ClockFormat::H24 => "24h",
            ClockFormat::H12 => "12h",
            ClockFormat::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> ClockFormat {
        ClockFormat::ALL.into_iter().find(|f| f.id() == id).unwrap_or(ClockFormat::System)
    }

    /// The strftime pattern the bar draws the time with. `system` follows the locale (24-hour when the locale has no AM/PM).
    pub fn pattern(self, custom: &str, system_is_24h: bool) -> String {
        match self {
            ClockFormat::System => if system_is_24h { "%H:%M".into() } else { "%I:%M %p".into() },
            ClockFormat::H24 => "%H:%M".into(),
            ClockFormat::H12 => "%I:%M %p".into(),
            ClockFormat::Custom => custom.to_string(),
        }
    }
}

/// The NTP server used when none is set.
pub const DEFAULT_NTP_SERVER: &str = "pool.ntp.org";

/// A host name or address an NTP server field may hold.
pub fn valid_ntp_server(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty() && s.len() <= 253 && s.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !l.starts_with('-') && !l.ends_with('-'))
}

/// The preview waits this long after the last keystroke before it is recomputed.
pub const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(300);

/// The debounce of the live preview: `typed` on every keystroke, `due` asks whether it is time to recompute.
#[derive(Clone, Copy, Debug, Default)]
pub struct Debounce {
    last: Option<Instant>,
}

impl Debounce {
    pub fn typed(&mut self, now: Instant) {
        self.last = Some(now);
    }

    /// True once, 300 ms after the last keystroke.
    pub fn due(&mut self, now: Instant) -> bool {
        match self.last {
            Some(t) if now.saturating_duration_since(t) >= PREVIEW_DEBOUNCE => {
                self.last = None;
                true
            }
            _ => false,
        }
    }
}

/// A moment broken into the parts strftime needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 = Sunday
    pub weekday: u32,
    /// 1-based day of the year
    pub yday: u32,
    pub zone: String,
    pub utc_offset_secs: i32,
}

impl Moment {
    /// The local time of `secs` since the epoch.
    pub fn local(secs: i64) -> Moment {
        let t = secs as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::localtime_r(&t, &mut tm) };
        let zone = if tm.tm_zone.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(tm.tm_zone) }.to_string_lossy().into_owned() };
        Moment { year: tm.tm_year + 1900, month: tm.tm_mon as u32 + 1, day: tm.tm_mday as u32, hour: tm.tm_hour as u32, minute: tm.tm_min as u32, second: tm.tm_sec as u32, weekday: tm.tm_wday as u32, yday: tm.tm_yday as u32 + 1, zone, utc_offset_secs: tm.tm_gmtoff as i32 }
    }

    pub fn now() -> Moment {
        Moment::local(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
    }
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// strftime for the specifiers a clock uses: %Y %y %m %d %e %H %I %M %S %p %P %a %A %b %B %j %Z %z %F %T %R %D and %%.
/// An unknown specifier is an error naming it.
pub fn strftime(pattern: &str, m: &Moment) -> Result<String, String> {
    if pattern.trim().is_empty() {
        return Err("the pattern is empty".into());
    }
    let mut out = String::new();
    let mut it = pattern.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(s) = it.next() else { return Err("the pattern ends in a lone %".into()) };
        let h12 = if m.hour.is_multiple_of(12) { 12 } else { m.hour % 12 };
        match s {
            'Y' => out.push_str(&m.year.to_string()),
            'y' => out.push_str(&format!("{:02}", m.year.rem_euclid(100))),
            'm' => out.push_str(&format!("{:02}", m.month)),
            'd' => out.push_str(&format!("{:02}", m.day)),
            'e' => out.push_str(&format!("{:2}", m.day)),
            'H' => out.push_str(&format!("{:02}", m.hour)),
            'I' => out.push_str(&format!("{h12:02}")),
            'M' => out.push_str(&format!("{:02}", m.minute)),
            'S' => out.push_str(&format!("{:02}", m.second)),
            'p' => out.push_str(if m.hour < 12 { "AM" } else { "PM" }),
            'P' => out.push_str(if m.hour < 12 { "am" } else { "pm" }),
            'a' => out.push_str(&DAYS[m.weekday as usize % 7][..3]),
            'A' => out.push_str(DAYS[m.weekday as usize % 7]),
            'b' => out.push_str(&MONTHS[(m.month as usize + 11) % 12][..3]),
            'B' => out.push_str(MONTHS[(m.month as usize + 11) % 12]),
            'j' => out.push_str(&format!("{:03}", m.yday)),
            'Z' => out.push_str(&m.zone),
            'z' => out.push_str(&format!("{}{:02}{:02}", if m.utc_offset_secs < 0 { '-' } else { '+' }, m.utc_offset_secs.abs() / 3600, m.utc_offset_secs.abs() % 3600 / 60)),
            'F' => out.push_str(&strftime("%Y-%m-%d", m)?),
            'T' => out.push_str(&strftime("%H:%M:%S", m)?),
            'R' => out.push_str(&strftime("%H:%M", m)?),
            'D' => out.push_str(&strftime("%m/%d/%y", m)?),
            '%' => out.push('%'),
            other => return Err(format!("%{other} is not a format this clock knows")),
        }
    }
    Ok(out)
}

/// The preview line under the custom field: the pattern applied to `now`, or what is wrong with it.
pub fn preview(pattern: &str, now: &Moment) -> Result<String, String> {
    strftime(pattern, now)
}

#[cfg(test)]
#[path = "pane_values_tests.rs"]
mod pane_values_tests;
