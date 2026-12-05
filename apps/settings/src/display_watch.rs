//! Refresh an idle Display pane when the compositor changes its live topology.
use crate::panels::MonInfo;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct DisplayWatch {
    next_poll: Option<Instant>,
    seen: Option<Vec<MonInfo>>,
}

impl DisplayWatch {
    pub(crate) fn poll(&mut self, visible: bool, now: Instant) -> bool {
        if !visible {
            self.next_poll = None;
            self.seen = None;
            return false;
        }
        if self.next_poll.is_some_and(|deadline| now < deadline) {
            return false;
        }
        self.next_poll = Some(now + Duration::from_secs(2));
        let current = crate::panels::monitor_infos();
        let changed = self.seen.as_ref() != Some(&current);
        self.seen = Some(current);
        changed
    }
}
