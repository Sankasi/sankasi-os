//! Sankasi OS calendar: the logic of events, recurrence, conflicts, reminders and .ics import (BL2884 to BL2887). No window code: the
//! app (apps/calendar) and the tests drive it.

pub mod caldav;
pub mod bl3145_caldav_add;
/// BL3164: Calendar keyboard navigation — arrow keys, Ctrl+N, Enter/Escape, focus ring.
pub mod bl3164_keyboard_nav;
#[cfg(test)]
mod bl3312_tests;
pub mod event;
pub mod ics;
pub mod invitations;
pub mod reminders;
pub mod store;
/// BL3313: timezone-aware event display — UTC storage, display conversion, all-day stability.
pub mod timezone;

/// The minutes before an event a reminder may be set to.
pub const REMINDER_OFFSETS: [u32; 4] = [5, 15, 30, 60];

pub use event::{End, Event, Exception, Freq, Local, Occurrence, Recurrence};
pub use store::{Change, Scope, Store, StoreError};
pub use timezone::{convert_for_display, is_all_day, local_to_utc, tz_change_toast, utc_to_local, TzOffset, TZ_TOAST_MS};
