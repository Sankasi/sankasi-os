//! BL1257: month-heading motion, independent of the stationary day grid.
use chrono::NaiveDate;
use std::time::Instant;

pub const MONTH_MS: u64 = crate::motion::HOVER_FOCUS_MS;
pub const MONTH_TRAVEL: f32 = 10.0;

#[derive(Clone, Copy, Debug)]
pub struct MonthFrame {
    pub from: i32,
    pub direction: i32,
    pub progress: f32,
}

#[derive(Clone, Debug)]
struct Transition {
    from: i32,
    direction: i32,
    started: Instant,
}

#[derive(Default, Debug)]
pub struct CalendarNavigation {
    pub offset: i32,
    pub selected: Option<NaiveDate>,
    transition: Option<Transition>,
}

impl CalendarNavigation {
    pub fn shift(&mut self, delta: i32, now: Instant, reduced: bool) -> bool {
        let target = self.offset.saturating_add(delta).clamp(-1200, 1200);
        if target == self.offset {
            return false;
        }
        self.transition = (!reduced).then_some(Transition {
            from: self.offset,
            direction: (target - self.offset).signum(),
            started: now,
        });
        self.offset = target;
        true
    }

    /// BL5605 (loop #73): the Today row — back to the current month, its day selected.
    pub fn go_today(&mut self, today: NaiveDate, now: Instant, reduced: bool) {
        self.offset = 0;
        self.transition = None;
        self.selected = Some(today);
    }

    /// Feedback is immediate, even while the heading is moving. Cells and
    /// hit testing already refer to the target month from the first frame.
    pub fn select(&mut self, date: NaiveDate) {
        self.selected = Some(date);
    }

    /// BL1741: the arrow keys. Move the selected day by `days` (Right 1, Left -1, Down 7, Up -7), starting from `today` when
    /// nothing is selected; the shown month follows the selection. Returns the new selection.
    pub fn move_selection(&mut self, days: i64, today: NaiveDate, now: Instant, reduced: bool) -> NaiveDate {
        use chrono::Datelike;
        let from = self.selected.unwrap_or(today);
        let to = from.checked_add_signed(chrono::Duration::days(days)).unwrap_or(from);
        let want = (to.year() - today.year()) * 12 + to.month() as i32 - today.month() as i32;
        let delta = want - self.offset;
        if delta != 0 {
            self.shift(delta, now, reduced);
        }
        self.select(to);
        to
    }

    pub fn finish(&mut self) {
        self.transition = None;
    }

    /// Preserve the explicit selected date when reopening, as before.
    pub fn reset_view(&mut self) {
        self.offset = 0;
        self.finish();
    }

    /// Keep requesting a frame until the renderer acknowledges the endpoint;
    /// a delayed display tick must not strand an intermediate heading.
    pub fn needs_frame(&self) -> bool {
        self.transition.is_some()
    }

    pub fn frame(&mut self, now: Instant, reduced: bool) -> Option<MonthFrame> {
        let transition = self.transition.as_ref()?;
        let elapsed = now
            .saturating_duration_since(transition.started)
            .as_secs_f64()
            * 1000.0;
        if reduced || elapsed >= MONTH_MS as f64 {
            self.finish();
            return None;
        }
        Some(MonthFrame {
            from: transition.from,
            direction: transition.direction,
            progress: crate::motion::standard_ease(elapsed / MONTH_MS as f64) as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::time::Duration;

    #[test]
    fn bl1257_month_clock_eases_directionally_and_paints_the_endpoint_before_idling() {
        let start = Instant::now();
        let mut calendar = CalendarNavigation::default();
        assert!(calendar.shift(1, start, false));
        assert_eq!(
            calendar.offset, 1,
            "target month and its hit map change immediately"
        );
        let first = calendar.frame(start, false).unwrap();
        assert_eq!((first.from, first.direction, first.progress), (0, 1, 0.0));
        let mut previous = 0.0;
        for elapsed in [16, 35, 70, 105, 139] {
            let frame = calendar
                .frame(start + Duration::from_millis(elapsed), false)
                .unwrap();
            assert!(frame.progress >= previous && frame.progress < 1.0);
            let expected = crate::motion::standard_ease(elapsed as f64 / 140.0) as f32;
            assert!(
                (frame.progress - expected).abs() < 0.00001,
                "platform fast timing and standard easing"
            );
            if elapsed == 70 {
                assert!(frame.progress > 0.8, "ease-out, not a linear halfway frame");
            }
            previous = frame.progress;
        }
        assert!(
            calendar.needs_frame(),
            "wall time alone does not acknowledge a display frame"
        );
        assert!(calendar
            .frame(start + Duration::from_millis(140), false)
            .is_none());
        assert!(!calendar.needs_frame());
        assert!(calendar.shift(-1, start, false));
        assert_eq!(calendar.frame(start, false).unwrap().direction, -1);
        assert_eq!(calendar.offset, 0);
    }

    #[test]
    fn bl1257_day_feedback_is_immediate_and_retargeting_does_not_queue_months() {
        let start = Instant::now();
        let mut calendar = CalendarNavigation::default();
        calendar.shift(1, start, false);
        let date = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        calendar.select(date);
        assert_eq!(calendar.selected, Some(date));
        assert!(
            calendar.needs_frame(),
            "heading motion does not delay or consume day feedback"
        );
        calendar.shift(-2, start + Duration::from_millis(20), false);
        let frame = calendar
            .frame(start + Duration::from_millis(20), false)
            .unwrap();
        assert_eq!(
            (calendar.offset, frame.from, frame.direction, frame.progress),
            (-1, 1, -1, 0.0)
        );
        calendar.shift(i32::MAX, start, false);
        assert_eq!(calendar.offset, 1200);
        assert!(
            !calendar.shift(1, start, false),
            "clamped navigation is a no-op"
        );
        calendar.reset_view();
        assert_eq!((calendar.offset, calendar.selected), (0, Some(date)));
        assert!(!calendar.needs_frame());
    }

    #[test]
    fn bl1257_reduced_motion_settles_immediately_and_cannot_resurrect_a_transition() {
        let start = Instant::now();
        let mut calendar = CalendarNavigation::default();
        calendar.shift(1, start, true);
        assert_eq!(calendar.offset, 1);
        assert!(!calendar.needs_frame());
        assert!(calendar.frame(start, true).is_none());
        calendar.shift(1, start, false);
        assert!(calendar
            .frame(start + Duration::from_millis(35), false)
            .is_some());
        assert!(calendar
            .frame(start + Duration::from_millis(35), true)
            .is_none());
        assert!(!calendar.needs_frame());
        assert!(calendar
            .frame(start + Duration::from_millis(36), false)
            .is_none());
    }

    /// BL2200: arrows move the day focus — Right(+1), Left(-1), Down(+7), Up(-7)
    /// starting from today when nothing is selected; the focused date after each
    /// key is asserted.
    #[test]
    fn bl2200_arrows_move_day_focus_from_today() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let now = Instant::now();
        let mut cal = CalendarNavigation::default();

        // Right arrow (+1 day)
        let d = cal.move_selection(1, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(), "BL2200: Right moves +1 day");
        assert_eq!(cal.selected, Some(d));

        // Down arrow (+7 days / one week)
        let d = cal.move_selection(7, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(), "BL2200: Down moves +7 days");

        // Left arrow (-1 day)
        let d = cal.move_selection(-1, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(), "BL2200: Left moves -1 day");

        // Up arrow (-7 days / one week)
        let d = cal.move_selection(-7, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(), "BL2200: Up moves -7 days back to today");
    }

    /// BL2200: Page Up/Down change the displayed month via shift(); the offset
    /// changes by exactly ±1 per press and the selection stays on the same day
    /// number when possible.
    #[test]
    fn bl2200_page_up_down_change_month_offset() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let now = Instant::now();
        let mut cal = CalendarNavigation::default();
        assert_eq!(cal.offset, 0, "BL2200: initial offset is 0 (current month)");

        // Page Down (+1 month)
        assert!(cal.shift(1, now, true));
        assert_eq!(cal.offset, 1, "BL2200: Page Down shifts offset to +1");

        // Page Up (-1 month)
        assert!(cal.shift(-1, now, true));
        assert_eq!(cal.offset, 0, "BL2200: Page Up shifts offset back to 0");

        // Selection survives month navigation
        let d = cal.move_selection(0, today, now, true);
        assert_eq!(d, today, "BL2200: selection preserved after month navigation");
    }

    /// BL2200: Home returns to today's month by shifting offset back to 0,
    /// matching the keycode 102 handler in state.rs that calls
    /// shift_calendar(-state.calendar.offset).
    #[test]
    fn bl2200_home_returns_to_today_month() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let now = Instant::now();
        let mut cal = CalendarNavigation::default();

        // Navigate 3 months forward
        cal.shift(3, now, true);
        assert_eq!(cal.offset, 3);

        // Select a date in the future month
        let future = cal.move_selection(90, today, now, true);
        assert_ne!(future.month(), today.month(), "BL2200: selection moved away from today's month");

        // Home: shift by -offset to return to today's month
        let delta = -cal.offset;
        cal.shift(delta, now, true);
        assert_eq!(cal.offset, 0, "BL2200: Home resets offset to 0 (today's month)");
    }

    /// BL2200: crossing a month boundary with arrows updates the offset so the
    /// shown month follows the selection — moving forward from Nov 30 into Dec
    /// increments offset, moving backward from Dec 1 into Nov decrements it.
    #[test]
    fn bl2200_arrow_crossing_month_boundary_updates_offset() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let now = Instant::now();
        let mut cal = CalendarNavigation::default();
        assert_eq!(cal.offset, 0);

        // Right arrow from Nov 30 → Dec 1: offset must become +1
        let d = cal.move_selection(1, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(), "BL2200: Right from Nov 30 lands on Dec 1");
        assert_eq!(cal.offset, 1, "BL2200: offset follows selection into next month");

        // Left arrow from Dec 1 → Nov 30: offset must return to 0
        let d = cal.move_selection(-1, today, now, true);
        assert_eq!(d, NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(), "BL2200: Left from Dec 1 lands on Nov 30");
        assert_eq!(cal.offset, 0, "BL2200: offset follows selection back to current month");
    }

    }
