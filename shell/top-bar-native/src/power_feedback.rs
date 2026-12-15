//! BL1259: nonblocking power operations and token-timed, reversible row feedback.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::{
    motion::HighlightTransition,
    state::{HubConfirmAction, State},
};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

pub const PROFILES: [&str; 3] = ["performance", "balanced", "power-saver"];

/// BL1881: the profile the service has confirmed: what the checkmark shows. A choice sits in `Feedback` as pending until the
/// service answers; only success moves this.
pub fn commit_profile(applied: &mut String, choice: usize, result: &Result<(), String>) -> bool {
    match (result, PROFILES.get(choice)) {
        (Ok(()), Some(name)) => {
            *applied = (*name).into();
            true
        }
        _ => false,
    }
}

/// BL1881: the one line a failed change shows on its row: what the service said (after "failed:" and the program name), the first
/// line, short enough for the row.
pub fn reason_text(error: &str) -> String {
    let said = error.rsplit("failed:").next().unwrap_or(error).trim();
    let line = said.lines().next().unwrap_or("").trim();
    // busctl: "Failed to set property ActiveProfile on interface ...: <what the service said>"
    let line = if line.starts_with("Failed to") { line.rsplit(": ").next().unwrap_or(line).trim() } else { line };
    let line = if line.is_empty() { "Could not apply" } else { line };
    if line.chars().count() > 38 {
        format!("{}...", line.chars().take(35).collect::<String>().trim_end())
    } else {
        line.to_string()
    }
}
const HOLD_MS: f64 = 1400.0;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Profile(usize),
    Confirm(HubConfirmAction),
    Run(HubConfirmAction),
}
struct Job {
    operation: Operation,
    row: usize,
    label: String,
    epoch: u64,
    reply: Receiver<Result<(), String>>,
}
struct Message {
    row: usize,
    text: String,
    previous: String,
    started: Instant,
}
#[derive(Default)]
pub struct Feedback {
    pub pressed: Option<usize>,
    job: Option<Job>,
    message: Option<Message>,
    checks: Option<[HighlightTransition; 3]>,
    epoch: u64,
}
#[derive(Default)]
pub struct RowFrame {
    pub pressed: bool,
    pub text: Option<String>,
    pub previous: Option<String>,
    pub alpha: f32,
}
pub struct Completion {
    pub operation: Operation,
    pub result: Result<(), String>,
    pub current_view: bool,
}
impl Feedback {
    /// Capture on down; cancel if release is outside the originating row.
    pub fn pointer(&mut self, pressed: bool, row: Option<usize>) -> Option<usize> {
        if pressed {
            self.pressed = if self.busy() { None } else { row };
            return None;
        }
        let origin = self.pressed.take()?;
        (row == Some(origin) && !self.busy()).then_some(origin)
    }
    /// The profile row whose change is on its way to the power service. BL1881: its row says "Applying..." but the checkmark does
    /// NOT move: it follows `Profiles::applied`, which changes only when the service confirms.
    pub fn pending_profile(&self) -> Option<usize> {
        match self.job.as_ref()?.operation {
            Operation::Profile(i) => Some(i),
            _ => None,
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn dismiss(&mut self) {
        self.pressed = None;
        self.message = None;
        self.epoch += 1;
    }
    pub fn begin(
        &mut self,
        operation: Operation,
        row: usize,
        label: String,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> bool {
        if self.busy() {
            return false;
        }
        let (send, reply) = mpsc::channel();
        self.message = None;
        self.job = Some(Job {
            operation,
            row,
            label,
            epoch: self.epoch,
            reply,
        });
        std::thread::spawn(move || {
            let _ = send.send(work());
        });
        true
    }
    pub fn poll(&mut self, now: Instant) -> Option<Completion> {
        let job = self.job.as_ref()?;
        let result = match job.reply.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Power operation stopped".into()),
        };
        let job = self.job.take().unwrap();
        let current_view = job.epoch == self.epoch;
        if current_view {
            self.message = Some(Message {
                row: job.row,
                previous: job.label,
                text: match &result {
                    Ok(()) => "Applied".into(),
                    // BL1881: the row says why, not just that it failed
                    Err(e) => reason_text(e),
                },
                started: now,
            });
        }
        Some(Completion {
            operation: job.operation,
            result,
            current_view,
        })
    }
    pub fn row(&self, row: usize, now: Instant, reduced: bool) -> RowFrame {
        if let Some(job) = self.job.as_ref().filter(|job| job.row == row) {
            return RowFrame {
                pressed: self.pressed == Some(row),
                text: Some(job.label.clone()),
                alpha: 1.0,
                previous: None,
            };
        }
        let (text, alpha) = self
            .message
            .as_ref()
            .filter(|message| message.row == row)
            .map(|m| {
                (
                    Some(m.text.clone()),
                    message_alpha(
                        now.saturating_duration_since(m.started).as_secs_f64() * 1000.0,
                        reduced,
                    ),
                )
            })
            .unwrap_or((None, 0.0));
        let previous = self
            .message
            .as_ref()
            .filter(|m| {
                m.row == row
                    && !reduced
                    && now.saturating_duration_since(m.started).as_millis()
                        < crate::motion::HOVER_FOCUS_MS as u128
            })
            .map(|m| m.previous.clone());
        RowFrame {
            pressed: self.pressed == Some(row),
            text,
            previous,
            alpha,
        }
    }
    pub fn checks(&mut self, current: &str, now: Instant, reduced: bool) -> [f32; 3] {
        let checks = self.checks.get_or_insert_with(|| {
            std::array::from_fn(|i| HighlightTransition::settled(PROFILES[i] == current, now))
        });
        std::array::from_fn(|i| {
            checks[i].retarget(PROFILES[i] == current, now, reduced);
            checks[i].frame_value(now, reduced) as f32
        })
    }
    pub fn needs_frame(&self, now: Instant, reduced: bool) -> bool {
        self.checks
            .as_ref()
            .is_some_and(|checks| checks.iter().any(|c| c.needs_frame(now, reduced)))
            || (!reduced
                && self.message.as_ref().is_some_and(|m| {
                    let ms = now.saturating_duration_since(m.started).as_secs_f64() * 1000.0;
                    ms < crate::motion::HOVER_FOCUS_MS as f64
                        || (ms >= HOLD_MS && ms < HOLD_MS + crate::motion::HOVER_FOCUS_MS as f64)
                }))
    }
    pub fn expire(&mut self, now: Instant, reduced: bool) -> bool {
        if self.message.as_ref().is_some_and(|m| {
            now.saturating_duration_since(m.started).as_secs_f64() * 1000.0
                >= HOLD_MS
                    + if reduced {
                        0.0
                    } else {
                        crate::motion::HOVER_FOCUS_MS as f64
                    }
        }) {
            self.message = None;
            return true;
        }
        false
    }
}
fn message_alpha(ms: f64, reduced: bool) -> f32 {
    if reduced {
        return if ms < HOLD_MS { 1.0 } else { 0.0 };
    }
    let duration = crate::motion::HOVER_FOCUS_MS as f64;
    (if ms < HOLD_MS {
        crate::motion::standard_ease(ms / duration)
    } else {
        1.0 - crate::motion::standard_ease((ms - HOLD_MS) / duration)
    }) as f32
}
impl State {
    /// The hover level (0..1) of the Network settings capsule: eased over the shell's 140 ms hover duration, instant under
    /// Reduce motion.
    pub(crate) fn network_link_level(&mut self, over: bool, now: Instant) -> f32 {
        let reduced = self.theme.reduce_motion;
        let tr = self.net_link_hover.get_or_insert_with(|| crate::motion::HighlightTransition::settled(over, now));
        tr.retarget(over, now, reduced);
        tr.frame_value(now, reduced) as f32
    }

    /// BL1815: the hover levels (0..1) of the calendar's month buttons, eased over the shell's 140 ms hover duration (instant under
    /// Reduce motion).
    pub(crate) fn calendar_nav_levels(&mut self, now: Instant) -> [f32; 2] {
        let reduced = self.theme.reduce_motion;
        let (pw, _) = self.popup_dims(crate::popup::PopupKind::Calendar);
        let over = if self.pointer_on_popup() { crate::popover_data::cal_nav_over(pw as f32, self.pointer_x as f32, self.pointer_y as f32) } else { None };
        let mut out = [0.0; 2];
        for i in 0..2 {
            let tr = self.cal_nav_hover[i].get_or_insert_with(|| crate::motion::HighlightTransition::settled(over == Some(i), now));
            tr.retarget(over == Some(i), now, reduced);
            out[i] = tr.frame_value(now, reduced) as f32;
        }
        out
    }

    /// BL1815: keep the calendar repainting while a month button's fill eases, and start the fade when the pointer enters or leaves one.
    pub(crate) fn tick_calendar_nav(&mut self, now: Instant) {
        if self.popup_kind() != Some(crate::popup::PopupKind::Calendar) {
            self.cal_nav_hover = [None, None];
            return;
        }
        let (pw, _) = self.popup_dims(crate::popup::PopupKind::Calendar);
        let over = if self.pointer_on_popup() { crate::popover_data::cal_nav_over(pw as f32, self.pointer_x as f32, self.pointer_y as f32) } else { None };
        let reduced = self.theme.reduce_motion;
        for i in 0..2 {
            match self.cal_nav_hover[i].as_ref() {
                Some(tr) if tr.target() != (over == Some(i)) || tr.needs_frame(now, reduced) => self.popup_dirty = true,
                None if over == Some(i) => self.popup_dirty = true,
                _ => {}
            }
        }
    }

    /// Keep the Wi-Fi popover repainting while the capsule fades, and start the fade when the pointer enters or leaves it.
    pub(crate) fn tick_network_link(&mut self, now: Instant) {
        if self.popup_kind() != Some(crate::popup::PopupKind::WifiMenu) {
            self.net_link_hover = None;
            return;
        }
        let link = self.wifi_menu_model().2.link; // BL9858
        let pad = crate::popover_data::PAD;
        let (pw, _) = self.popup_dims(crate::popup::PopupKind::WifiMenu);
        let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
        let over = self.pointer_on_popup() && x >= pad && x < pw as f32 - pad && y >= link.top && y < link.top + link.h;
        let reduced = self.theme.reduce_motion;
        if let Some(tr) = self.net_link_hover.as_mut() {
            if tr.target() != over || tr.needs_frame(now, reduced) {
                self.popup_dirty = true;
            }
        } else if over {
            self.popup_dirty = true;
        }
    }

    /// BL5211: keep the bar repainting while the network button's connected-state
    /// animation (filled white circle ↔ clear glass) eases over 140 ms. The Fade
    /// is retargeted in dbus.rs when connectivity changes; this tick marks the
    /// bar dirty while it animates so frames are produced at 60 Hz.
    pub(crate) fn tick_net_connected(&mut self, now: Instant) {
        let reduced = self.theme.reduce_motion;
        if self.net_connected.animating(now, reduced) {
            self.dirty = true;
        }
    }

    pub(crate) fn start_power_job(
        &mut self,
        operation: Operation,
        row: usize,
        label: String,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        if self.power_feedback.begin(operation, row, label, work) {
            self.popup_dirty = true;
        }
    }
    pub(crate) fn tick_power_feedback(&mut self, now: Instant) {
        if let Some(done) = self.power_feedback.poll(now) {
            self.popup_dirty = true;
            match done.operation {
                Operation::Profile(i) => match done.result {
                    Ok(()) => {
                        commit_profile(&mut self.system.power_profile, i, &Ok(()));
                        crate::debug::log(format!("power profile set to {}", PROFILES[i]));
                        log::info!("BL414: power profile set to {}", PROFILES[i]);
                        self.dirty = true;
                    }
                    Err(e) => crate::debug::log(format!("power profile failed: {e}")),
                },
                Operation::Confirm(action)
                    if done.current_view
                        && self.popup_kind() == Some(crate::popup::PopupKind::BatteryMenu) =>
                {
                    match done.result {
                        Ok(()) => self.close_popup(),
                        Err(e) => {
                            crate::debug::log(format!(
                                "system dialog unavailable ({e}); confirming in the popover"
                            ));
                            self.confirm_action = Some(action);
                            self.popup_selected = 1;
                            self.power_feedback.dismiss();
                        }
                    }
                }
                Operation::Run(_)
                    if done.current_view
                        && self.popup_kind() == Some(crate::popup::PopupKind::BatteryMenu) =>
                {
                    match done.result {
                        Ok(()) => {
                            self.confirm_action = None;
                            self.close_popup();
                        }
                        Err(e) => crate::debug::log(format!("session action failed: {e}")),
                    }
                }
                _ => {}
            }
        }
        let expired = self.power_feedback.expire(now, self.theme.reduce_motion);
        if self.popup_kind() == Some(crate::popup::PopupKind::BatteryMenu)
            && (expired
                || self
                    .power_feedback
                    .needs_frame(now, self.theme.reduce_motion))
        {
            self.popup_dirty = true;
        }
    }
    pub(crate) fn power_pointer(&mut self, pressed: bool) {
        self.pointer_down = pressed;
        let row = if self.pointer_on_popup() {
            let (pw, _) = self.popup_dims(crate::popup::PopupKind::BatteryMenu);
            let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
            if x < crate::popover_data::PAD || x >= pw as f32 - crate::popover_data::PAD {
                None
            } else if self.confirm_action.is_some() {
                crate::popover_data::row_at(&crate::popover_data::confirm_rows(), y).map(|i| i + 7)
            } else {
                // BL9860: the Tahoe battery menu: the energy-mode rows are the pressable rows; a release over the footer
                // opens Settings > Power (the press path swallowed every click, so "Power settings…" never opened)
                let lay = crate::battery_menu::layout(0);
                if !pressed && crate::battery_menu::item_at(&lay, x, y) == Some(crate::battery_menu::MODES.len()) {
                    crate::debug::log("popup click BatteryMenu Battery Settings");
                    self.power_feedback.pointer(false, None);
                    self.close_popup();
                    self.open_settings_pub("power");
                    return;
                }
                crate::battery_menu::item_at(&lay, x, y).filter(|i| *i < crate::battery_menu::MODES.len())
            }
        } else {
            None
        };
        if let Some(origin) = self.power_feedback.pointer(pressed, row) {
            self.popup_selected = if origin >= 7 {
                origin as i32 - 7
            } else {
                origin as i32
            };
            self.activate_selected_popup_row(crate::popup::PopupKind::BatteryMenu, 7);
        }
        self.popup_dirty = true;
    }
}

#[cfg(test)]
#[path = "bl2345_tests.rs"]
mod bl2345_tests;
