//! BEL consumption, notification throttling and frame scheduling for real tabs/panes.
use super::TabManager;
use std::time::{Duration, Instant};
impl TabManager {
    /// Only visible pulses need animation wakeups; background bells notify once.
    pub fn bell_animating(&self) -> bool {
        self.tabs
            .get(self.active)
            .is_some_and(|t| t.state.bell_flash > 0.0)
            || self
                .panes
                .get(self.active)
                .is_some_and(|panes| panes.iter().skip(1).any(|p| p.state.bell_flash > 0.0))
    }

    /// Return the repaint requirement and one notification per eligible tab.
    /// Consume throttled events as well, so quiet tabs cannot re-notify later.
    pub fn advance_bells(&mut self, now: Instant) -> (bool, Vec<String>) {
        let mut redraw = false;
        let mut notifications = Vec::new();
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            let mut pending = std::mem::take(&mut tab.state.bell_pending);
            let mut changed = tab.state.advance_bell_flash(now);
            for pane in self.panes[i].iter_mut().skip(1) {
                pending |= std::mem::take(&mut pane.state.bell_pending);
                changed |= pane.state.advance_bell_flash(now);
            }
            redraw |= i == self.active && changed;
            if pending
                && i != self.active
                && tab.last_bell_notification.is_none_or(|last| {
                    now.saturating_duration_since(last) >= Duration::from_secs(1)
                })
            {
                tab.last_bell_notification = Some(now);
            }
            if pending && i != self.active {
                // BL4109: the tab's `warn` dot (it stays until the tab is activated)
                tab.bell_marker.get_or_insert(now);
            }
            if pending && i != self.active && tab.last_bell_notification == Some(now) {
                notifications.push(tab.title().to_string());
            }
        }
        (redraw, notifications)
    }
}
