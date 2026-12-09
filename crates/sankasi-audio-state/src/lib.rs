//! BL4976: one shared audio-availability source for the three surfaces that show
//! output state — the top-bar volume popover, the Control Centre's Sound group and
//! Settings > Sound. Each derives availability from its own read of PipeWire
//! (wpctl status: the sink list for the shell, the default sink for Settings),
//! and this crate is the one place that turns that read into the availability
//! verdict and the honest wording every surface shows when no output exists, so
//! one surface can no longer say "no output device" while another draws a slider.

/// The honest words every surface shows when there is no output device.
pub const NO_OUTPUT_DEVICE: &str = "No output device";

/// Whether the machine has a usable audio output, from one read of the audio state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioAvailability {
    pub has_output: bool,
}

impl AudioAvailability {
    /// The shell's read: how many sinks `wpctl status` lists (0 when PipeWire is gone).
    pub fn from_sink_count(sinks: usize) -> Self {
        Self { has_output: sinks > 0 }
    }

    /// Settings' read: whether wpctl status names a default sink.
    pub fn from_default_sink(default_output: Option<&str>) -> Self {
        Self { has_output: default_output.is_some() }
    }

    /// `None` when audio is available (each surface then shows its own normal
    /// controls); `Some(NO_OUTPUT_DEVICE)` when it is not, as the honest state
    /// every surface shows in place of its controls.
    pub fn unavailable_label(&self) -> Option<&'static str> {
        (!self.has_output).then_some(NO_OUTPUT_DEVICE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sink_count_zero_is_unavailable() {
        let a = AudioAvailability::from_sink_count(0);
        assert!(!a.has_output);
        assert_eq!(a.unavailable_label(), Some(NO_OUTPUT_DEVICE));
        let a = AudioAvailability::from_sink_count(2);
        assert!(a.has_output);
        assert_eq!(a.unavailable_label(), None);
    }

    #[test]
    fn missing_default_sink_is_unavailable() {
        let a = AudioAvailability::from_default_sink(None);
        assert_eq!(a.unavailable_label(), Some(NO_OUTPUT_DEVICE));
        let a = AudioAvailability::from_default_sink(Some("42"));
        assert!(a.has_output);
        assert_eq!(a.unavailable_label(), None);
    }

    #[test]
    fn the_two_reads_agree_for_the_same_machine_state() {
        // one shared verdict: whatever surface reads the state, the same
        // machine state gives the same availability and the same wording
        let none = AudioAvailability::from_sink_count(0);
        assert_eq!(none.unavailable_label(), AudioAvailability::from_default_sink(None).unavailable_label());
        let some = AudioAvailability::from_sink_count(1);
        assert_eq!(some.unavailable_label(), AudioAvailability::from_default_sink(Some("42")).unavailable_label());
    }
}
