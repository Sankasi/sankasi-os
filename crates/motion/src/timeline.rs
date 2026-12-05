//! BL1645: Timelines per docs/design/fluid.md §9.6 — nested tracks with typed
//! keyframes, inspectable (each track exposes its keyframe times), mandatory
//! for any sequence longer than three steps. A timeline is an ordered list of
//! tracks; each track holds a `Keyframes` animation over a typed value and a
//! duration in milliseconds. The timeline's total duration is the sum of its
//! tracks' durations. Sampling at a given time evaluates the correct track
//! and returns the interpolated value.

use crate::keyframe::{CalcMode, Keyframes, Vertex};

/// A single track in a timeline: a keyframe animation over f64 values with
/// a declared duration in milliseconds.
#[derive(Debug, Clone)]
pub struct Track {
    /// Human-readable name for inspection and debugging.
    pub name: String,
    /// The keyframe animation (values are 1D: y-coordinate of each vertex).
    pub keyframes: Keyframes,
    /// Duration of this track in milliseconds.
    pub duration_ms: u64,
}

impl Track {
    /// Create a track from explicit keyframe values and times.
    /// `values` and `times_ms` must have the same length (≥ 2).
    /// Times are relative to the track start (0-based).
    pub fn new(name: &str, values: &[f64], times_ms: &[u64], mode: CalcMode) -> Self {
        assert!(
            values.len() == times_ms.len() && values.len() >= 2,
            "track '{}' needs ≥2 values with matching times",
            name
        );
        let max_t = *times_ms.last().unwrap() as f64;
        assert!(max_t > 0.0, "track '{}' last time must be > 0", name);
        let vertices: Vec<Vertex> = values
            .iter()
            .zip(times_ms.iter())
            .map(|(&v, &t)| Vertex::at([t as f64 / max_t, v]))
            .collect();
        let keyframes = Keyframes::new(vertices, mode);
        Self {
            name: name.to_string(),
            keyframes,
            duration_ms: *times_ms.last().unwrap(),
        }
    }

    /// The keyframe times in milliseconds (inspectable per §9.6).
    pub fn keyframe_times_ms(&self) -> Vec<u64> {
        self.keyframes
            .key_times()
            .iter()
            .map(|&t| (t * self.duration_ms as f64).round() as u64)
            .collect()
    }

    /// Sample this track at `time_ms` (clamped to [0, duration_ms]).
    /// Returns the interpolated f64 value.
    pub fn sample(&self, time_ms: u64) -> f64 {
        let u = if self.duration_ms == 0 {
            1.0
        } else {
            (time_ms.min(self.duration_ms) as f64) / self.duration_ms as f64
        };
        // Keyframes stores values as [normalized_time, value]; value_at
        // returns [_, value]. We extract the y-component.
        self.keyframes.value_at(u)[1]
    }
}

/// A timeline: an ordered sequence of tracks played back-to-back.
/// Total duration is the sum of all track durations.
#[derive(Debug, Clone)]
pub struct Timeline {
pub name: String,
    pub tracks: Vec<Track>,
}

impl Timeline {
    pub fn new(name: &str, tracks: Vec<Track>) -> Self {
        Self {
            name: name.to_string(),
            tracks,
        }
    }

    /// Total duration in milliseconds (sum of all track durations).
    pub fn total_duration_ms(&self) -> u64 {
        self.tracks.iter().map(|t| t.duration_ms).sum()
    }

    /// Sample the timeline at `time_ms`. Finds the correct track and
    /// returns its interpolated value. Clamps to [0, total_duration_ms].
    pub fn sample(&self, time_ms: u64) -> f64 {
        let mut elapsed = 0u64;
        for (i, track) in self.tracks.iter().enumerate() {
            let end = elapsed + track.duration_ms;
            if time_ms < end || i == self.tracks.len() - 1 {
                return track.sample(time_ms.saturating_sub(elapsed));
            }
            elapsed = end;
        }
        // Fallback: last track at end
        self.tracks.last().map(|t| t.sample(t.duration_ms)).unwrap_or(0.0)
    }

    /// All keyframe times across all tracks, offset by each track's start
    /// time. Inspectable per §9.6.
    pub fn all_keyframe_times_ms(&self) -> Vec<u64> {
        let mut offset = 0u64;
        let mut out = Vec::new();
        for track in &self.tracks {
            for kt in track.keyframe_times_ms() {
                out.push(offset + kt);
            }
            offset += track.duration_ms;
        }
        out
    }
}

/// BL1645 lint: a sequence of more than three steps authored with delays
/// (discrete keyframes holding values) must be rejected. Sequences longer
/// than three steps must use timelines so timing is inspectable rather
/// than emergent from delays.
///
/// Returns `Err` with a description if the violation is detected.
pub fn lint_no_delay_sequences_longer_than_three(values: &[f64]) -> Result<(), String> {
    if values.len() <= 3 {
        return Ok(());
    }
    Err(format!(
        "BL1645 lint: a {}-step delay sequence exceeds the 3-step limit; \
         author as a Timeline with inspectable keyframe times instead",
        values.len()
    ))
}

#[cfg(test)]
mod bl1645_tests {
    use super::*;

    /// Helper: build a simple linear track.
    fn linear_track(name: &str, values: &[f64], times_ms: &[u64]) -> Track {
        Track::new(name, values, times_ms, CalcMode::Linear)
    }

    /// BL1645: sampling at every keyframe time returns exactly the keyframe
    /// value (within floating-point tolerance).
    #[test]
    fn bl1645_sample_at_keyframe_times_equals_keyframe_values() {
        let values = [0.0, 0.5, 1.0, 0.75];
        let times = [0, 100, 200, 300];
        let track = linear_track("opacity", &values, &times);

        for (&expected, &t) in values.iter().zip(times.iter()) {
            let got = track.sample(t);
            assert!(
                (got - expected).abs() < 1e-9,
                "BL1645: at t={}ms expected {}, got {}",
                t,
                expected,
                got
            );
        }
    }

    /// BL1645: total duration equals the sum of declared track durations.
    #[test]
    fn bl1645_total_duration_equals_sum_of_tracks() {
let t1 = linear_track("fade_in", &[0.0, 1.0], &[0, 200]);
        let t2 = linear_track("hold", &[1.0, 1.0], &[0, 100]);
        let t3 = linear_track("fade_out", &[1.0, 0.0], &[0, 300]);
        let tl = Timeline::new("notification_arrival", vec![t1, t2, t3]);

        assert_eq!(
            tl.total_duration_ms(),
            600,
            "BL1645: total duration must be 200+100+300=600ms"
        );
    }

    /// BL1645: sampling the timeline at every frame (16ms ≈ 60fps) produces
    /// correct values, including transitions between tracks.
    #[test]
    fn bl1645_timeline_sampled_every_frame_matches_keyframes() {
        let t1 = linear_track("rise", &[0.0, 1.0], &[0, 100]);
        let t2 = linear_track("fall", &[1.0, 0.0], &[0, 100]);
        let tl = Timeline::new("bounce", vec![t1, t2]);

        // At t=0: track1 start → 0.0
        assert!((tl.sample(0) - 0.0).abs() < 1e-9);
        // At t=50: track1 midpoint → 0.5
        assert!((tl.sample(50) - 0.5).abs() < 1e-9);
        // At t=100: track1 end / track2 start → 1.0
        assert!((tl.sample(100) - 1.0).abs() < 1e-9);
        // At t=150: track2 midpoint → 0.5
        assert!((tl.sample(150) - 0.5).abs() < 1e-9);
        // At t=200: track2 end → 0.0
        assert!((tl.sample(200) - 0.0).abs() < 1e-9);

        // Every 16ms frame: value must be within linear interpolation bounds
        for ms in (0..=200).step_by(16) {
            let v = tl.sample(ms);
            assert!(
                (0.0..=1.0).contains(&v),
                "BL1645: frame at {}ms produced out-of-range value {}",
                ms,
                v
            );
        }
    }

/// BL1645: keyframe times are inspectable on each track.
    #[test]
    fn bl1645_track_exposes_keyframe_times() {
        let track = linear_track("slide", &[0.0, 50.0, 100.0], &[0, 150, 300]);
        let times = track.keyframe_times_ms();
        assert_eq!(times, vec![0, 150, 300]);
    }

    /// BL1645: timeline exposes all keyframe times offset by track start.
    #[test]
    fn bl1645_timeline_exposes_all_keyframe_times_offset() {
        let t1 = linear_track("a", &[0.0, 1.0], &[0, 100]);
        let t2 = linear_track("b", &[1.0, 0.0], &[0, 200]);
        let tl = Timeline::new("seq", vec![t1, t2]);
        let all = tl.all_keyframe_times_ms();
        // Track 1: 0, 100; Track 2 offset by 100: 100, 300
        assert_eq!(all, vec![0, 100, 100, 300]);
    }

    /// BL1645: a four-step delay sequence is rejected by the lint.
    #[test]
    fn bl1645_four_step_delay_sequence_is_rejected_by_lint() {
        let result = lint_no_delay_sequences_longer_than_three(&[0.0, 1.0, 0.5, 1.0]);
        assert!(
            result.is_err(),
            "BL1645: 4-step delay sequence must be rejected"
        );
        assert!(
            result.unwrap_err().contains("4-step"),
            "BL1645: error must mention step count"
        );
    }

    /// BL1645: a three-step delay sequence is accepted by the lint.
    #[test]
    fn bl1645_three_step_delay_sequence_is_accepted_by_lint() {
        assert!(
            lint_no_delay_sequences_longer_than_three(&[0.0, 1.0, 0.5]).is_ok(),
            "BL1645: 3-step sequence must be accepted"
        );
    }

    /// BL1645: negative case — sampling beyond total duration clamps to
    /// the last track's final value.
    #[test]
    fn bl1645_sampling_beyond_duration_clamps_to_last_value() {
        let t1 = linear_track("x", &[0.0, 1.0], &[0, 100]);
        let tl = Timeline::new("short", vec![t1]);
        assert!((tl.sample(9999) - 1.0).abs() < 1e-9);
    }
}