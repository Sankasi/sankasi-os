//! BL2031 (docs/design/fluid.md section 4.4): the window model exposes the display's maximum frame rate. A window's frame-rate
//! fields are those of the output it is on (its preferred rate is the output's current refresh, its maximum the output's
//! fastest: a variable-refresh output's range top, else the fastest mode the backend listed, else the refresh itself). They
//! follow the window between outputs, and a change is delivered as a rate renegotiation event so a client can renegotiate its
//! range (`tempo::arbitrate`).

use crate::state::{CompositorState, WindowId};

/// The rates a window can be served at on its output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRates {
    /// the fastest the output can go
    pub max_hz: u32,
    /// the rate the output runs at now
    pub preferred_hz: u32,
}

/// Delivered when the rates of a window changed (it moved to another output, or its output changed mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateRenegotiated {
    pub window: WindowId,
    pub from: Option<FrameRates>,
    pub to: FrameRates,
}

/// The rates of output `index`.
pub fn output_rates(state: &CompositorState, index: usize) -> Option<FrameRates> {
    let out = state.outputs.get(index)?;
    let preferred = out.config.refresh_hz.max(1);
    let max = state.output_max_hz.get(&out.config.name).copied().unwrap_or(preferred).max(preferred);
    Some(FrameRates { max_hz: max, preferred_hz: preferred })
}

/// The rates of the output window `id` is on.
pub fn frame_rates(state: &CompositorState, id: WindowId) -> Option<FrameRates> {
    state.windows.get(&id)?;
    output_rates(state, crate::output_workspaces::window_output(state, id))
}

/// Once a frame: bring every window's recorded rates up to date and queue a [`RateRenegotiated`] for each that changed (a
/// window seen for the first time is recorded without an event: it was never served at anything else).
pub fn track(state: &mut CompositorState) {
    let ids: Vec<WindowId> = state.windows.keys().copied().collect();
    for id in ids {
        let Some(now) = frame_rates(state, id) else { continue };
        match state.window_rates.insert(id, now) {
            Some(before) if before != now => state.rate_events.push(RateRenegotiated { window: id, from: Some(before), to: now }),
            _ => {}
        }
    }
    state.window_rates.retain(|id, _| state.windows.contains_key(id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OutputConfig, Rect};

    fn out(name: &str, hz: u32) -> OutputConfig {
        OutputConfig { name: name.into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: hz, transform: crate::output::Transform::Normal, ..Default::default() }
    }

    #[test]
    fn bl2031_a_window_carries_its_outputs_rates_and_they_follow_it_between_outputs() {
        let mut s = CompositorState::new(out("eDP-1", 60));
        s.register_secondary_output(out("DP-1", 144), (1920, 0));
        let id = WindowId(1);
        crate::windows::add_window(&mut s, id, "w".into(), Rect { x: 200, y: 100, width: 800, height: 600 }, "org.example.rates".into());
        s.windows.get_mut(&id).unwrap().geometry = Rect { x: 200, y: 100, width: 800, height: 600 };
        track(&mut s);
        assert_eq!(s.window_rates[&id], FrameRates { max_hz: 60, preferred_hz: 60 }, "on the 60 Hz output");
        assert!(s.rate_events.is_empty(), "the first sight is not a renegotiation");

        // dragged onto the 144 Hz output: the very next frame's tracking updates the fields and delivers the event
        s.windows.get_mut(&id).unwrap().geometry.x = 1920 + 200;
        s.window_output.remove(&id);
        track(&mut s);
        assert_eq!(s.window_rates[&id], FrameRates { max_hz: 144, preferred_hz: 144 });
        assert_eq!(
            s.rate_events,
            vec![RateRenegotiated { window: id, from: Some(FrameRates { max_hz: 60, preferred_hz: 60 }), to: FrameRates { max_hz: 144, preferred_hz: 144 } }]
        );
        // and back
        s.windows.get_mut(&id).unwrap().geometry.x = 200;
        s.window_output.remove(&id);
        track(&mut s);
        assert_eq!(s.window_rates[&id].preferred_hz, 60);
        assert_eq!(s.rate_events.len(), 2);
        // an output whose fastest mode is above its current one reports it as the maximum
        s.output_max_hz.insert("eDP-1".into(), 120);
        track(&mut s);
        assert_eq!(s.window_rates[&id], FrameRates { max_hz: 120, preferred_hz: 60 });
    }

    #[test]
    fn bl2031_the_live_frame_tick_tracks_the_rates() {
        let mut s = CompositorState::new(out("eDP-1", 60));
        s.register_secondary_output(out("DP-1", 144), (1920, 0));
        let id = WindowId(1);
        crate::windows::add_window(&mut s, id, "w".into(), Rect { x: 1920 + 100, y: 100, width: 400, height: 300 }, "org.example.rates".into());
        s.windows.get_mut(&id).unwrap().geometry = Rect { x: 1920 + 100, y: 100, width: 400, height: 300 };
        s.window_output.remove(&id);
        crate::windows::motion::tick_at(&mut s, std::time::Instant::now());
        assert_eq!(s.window_rates.get(&id).map(|r| r.preferred_hz), Some(144), "tick_at records the window's output rate");
    }
}
