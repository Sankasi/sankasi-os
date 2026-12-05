//! Sankasi OS clock: the logic of world clocks, alarms, timers, the stopwatch and the time zone picker (BL2888 to BL2892). No window
//! code: the app (apps/clock) and the tests drive it.

pub mod alarms;
pub mod stopwatch;
pub mod timers;
pub mod tz_search;
/// BL3315: Timezone picker with fuzzy search, population sorting, and debounce.
pub mod bl3315_timezone_picker;
pub mod worldclock;
