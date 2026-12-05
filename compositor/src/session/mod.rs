//! NOTE (31 Oct, coordinator): `logind` does not compile against zbus 4 yet; it sits behind the
//! off-by-default cargo feature `session-dbus` so the compositor builds. Fix them, then turn the feature on by default.
//! Session security module (row 511): PAM authentication, logind session management,
//! polkit agent, lock screen and greeter.
//!
//! Provides:
//! - `pam_auth`: dedicated-thread PAM conversation handler shared by lock screen and greeter
//! - `logind`: session registration, idle detection, inhibitor locks, VT switch coordination
//! - (the polkit agent is not here: it is its own process, apps/polkit-agent, started by image/start-session.sh)
//! - `LockScreen`: engine-drawn lock surface with password field, clock, battery status
//! - `Greeter`: engine-drawn login surface with user list, keyboard layout switch
//!
//! Security guarantees per docs/own-shell/session-security-design.md:
//! - PAM runs in a dedicated thread; compositor event loop receives events via mpsc channel
//! - Password never traverses D-Bus or touches GPU buffers unmasked
//! - Fingerprint prompts from pam_fprintd rendered as icon + message, fallback to password on timeout
//! - Polkit prompts drawn by the shell engine, not external Qt/GTK processes
//! - logind is the authoritative session manager; compositor reports idle and respects inhibitors

pub mod background_activity;
pub mod battery_notify;
pub mod clamshell;
pub mod anr;
pub mod app_crash_notice;
pub mod boot_splash;
pub mod brightness_dim;
pub mod crash_recovery;
pub mod crash_report;
pub mod idle_lock;
pub mod power_key;
pub mod idle_policy;
pub mod power_mgr;
#[cfg(test)]
mod bl2158_tests;
#[cfg(test)]
mod bl3075_tests;
#[cfg(test)]
mod bl3074_tests;
pub mod lock_a11y;
pub mod lock_switch;
pub mod lock_screen;
pub mod lock_notices;
pub mod lock_extras;
pub mod mpris;
/// BL2877: MPRIS2 D-Bus server for sankasi-music player.
pub mod mpris_server;
/// BL2981: Window switcher navigation model with tile hit targets and focus ring.
pub mod bl2981_switcher_nav;
pub mod media_controls_overlay;
pub mod lock_poll;
pub mod user_picker;
#[cfg(feature = "session-dbus")]
pub mod logind;
pub mod pam_auth;
pub mod smartcard;
/// BL3507: the fingerprint glyph's states and the fprintd reader behind them.
pub mod fingerprint;
/// BL2848: the battery saver: the compositor owns it (automatic at 20 percent, the top bar's request), applies its effects and shares its state.
pub mod battery_saver;
pub mod logout_flow;
pub mod restore;
pub mod suspend;

pub use lock_screen::LockScreenController;
#[cfg(feature = "session-dbus")]
#[allow(unused_imports)]
// public API of the session module; the bin does not use every item yet
pub use logind::{InhibitorLock, PowerAction, SessionEvent, SessionManager};
