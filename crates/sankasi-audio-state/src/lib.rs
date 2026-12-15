//! BL4976: one shared audio-availability source for the three surfaces that show
//! output state — the top-bar volume popover, the Control Centre's Sound group and
//! Settings > Sound. Each derives availability from its own read of PipeWire
//! (wpctl status: the sink list for the shell, the default sink for Settings),
//! and this crate is the one place that turns that read into the availability
//! verdict and the honest wording every surface shows when no output exists, so
//! one surface can no longer say "no output device" while another draws a slider.

/// The honest words every surface shows when there is no output device.
pub const NO_OUTPUT_DEVICE: &str = "No output device";

/// BL9833: one audio output device as every surface reads it from `wpctl status` —
/// the shared device-state read the shell and Settings both consume, so the Control
/// Centre and Settings > Sound cannot disagree about whether an output exists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WpSink {
    /// PipeWire node ID (e.g. "42").
    pub id: String,
    /// Human-readable device name, status fragments ([vol: ..]) stripped.
    pub name: String,
    /// True if this is the current default output sink.
    pub is_default: bool,
}

/// BL9833: the one parser of `wpctl status` output, shared by the shell (Control
/// Centre, tray panel) and Settings > Sound. Handles both the tree format
/// ("├─ Sinks:") and the flat one ("Sinks:"), strips tree-drawing characters
/// and status fragments, and stops at the next sibling section. A sink line is
/// "* 42. Built-in Audio Analog Stereo [vol: 0.75]" (leading * = default).
pub fn parse_wpctl_sinks(status_text: &str) -> Vec<WpSink> {
    let mut sinks = Vec::new();
    let mut in_sinks = false;
    for line in status_text.lines() {
        let cleaned: String = line.chars().filter(|c| !matches!(c, '├' | '└' | '─' | '│')).collect();
        let trimmed = cleaned.trim();
        let lower = trimmed.to_lowercase();
        // Enter the Audio > Sinks section (first occurrence only).
        if !in_sinks {
            if lower.trim_end_matches(':') == "sinks" {
                in_sinks = true;
            }
            continue;
        }
        // Exit on the next sibling section header.
        if lower.ends_with(':') && !lower.starts_with("sinks") {
            break;
        }
        let is_default = trimmed.starts_with('*');
        let clean = trimmed.trim_start_matches('*').trim();
        if let Some((id_part, rest)) = clean.split_once('.') {
            let id = id_part.trim().to_string();
            if id.parse::<u32>().is_err() {
                continue;
            }
            // strip status fragments: [vol: 0.75], [Vol: ...] etc.
            let name = if let Some(bracket) = rest.rfind('[') {
                rest[..bracket].trim().to_string()
            } else {
                rest.trim().to_string()
            };
            if !id.is_empty() && !name.is_empty() {
                sinks.push(WpSink { id, name, is_default });
            }
        }
    }
    sinks
}

/// Whether the machine has a usable audio output, from one read of the audio state.
/// BL9160 (astra38/bar-volume-discovery-progress): `discovering` is true while
/// the audio subsystem is actively searching for output devices (e.g. Bluetooth
/// pairing scan). The volume popover shows a spinner during this phase instead
/// of the bare Retry button, providing discovery feedback to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioAvailability {
    pub has_output: bool,
    /// True while the audio subsystem is actively searching for output devices.
    /// When true and `has_output` is false, the volume popover shows a spinner
    /// with "Searching…" text instead of the failure state.
    pub discovering: bool,
}

impl AudioAvailability {
    /// The shell's read: how many sinks `wpctl status` lists (0 when PipeWire is gone).
    pub fn from_sink_count(sinks: usize) -> Self {
        Self { has_output: sinks > 0, discovering: false }
    }

    /// Settings' read: whether wpctl status names a default sink.
    pub fn from_default_sink(default_output: Option<&str>) -> Self {
        Self { has_output: default_output.is_some(), discovering: false }
    }

    /// BL9160: construct an availability state representing active device discovery.
    /// Used by the volume popover to show the searching spinner instead of the
    /// bare Retry button while Bluetooth or other audio devices are being scanned.
    pub fn discovering() -> Self {
        Self { has_output: false, discovering: true }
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

    /// BL9833: the one shared parser reads both wpctl status formats the shell and
    /// Settings can encounter, so the Control Centre and Settings > Sound derive
    /// the SAME device list (and thus the same availability verdict) from the same
    /// machine state — neither surface can report "no output" while the other
    /// lists outputs.
    #[test]
    fn bl9833_the_one_parser_reads_tree_and_flat_formats_alike() {
        let tree = "Audio\n├─ Description: PipeWire\n├─ Sinks:\n│  * 42. Built-in Audio Analog Stereo [vol: 0.75]\n│    43. HDMI Audio Output [vol: 0.60]\n├─ Sources:\n│  * 44. Mic\n";
        let flat = "Audio\n  Sinks:\n  * 42. Built-in Audio Analog Stereo [vol: 0.75]\n    43. HDMI Audio Output [vol: 0.60]\n  Sources:\n  * 44. Mic\n";
        let from_tree = parse_wpctl_sinks(tree);
        let from_flat = parse_wpctl_sinks(flat);
        assert_eq!(from_tree, from_flat, "the same machine state must give the same device list in both formats");
        assert_eq!(from_tree.len(), 2, "both sinks found");
        assert_eq!(from_tree[0].id, "42");
        assert!(from_tree[0].is_default);
        assert_eq!(from_tree[0].name, "Built-in Audio Analog Stereo", "status fragment stripped");
        assert_eq!(from_tree[1].id, "43");
        assert!(!from_tree[1].is_default);
        assert_eq!(from_tree[1].name, "HDMI Audio Output");
        // the shell's verdict and Settings' verdict agree for this state
        let shell_verdict = AudioAvailability::from_sink_count(from_tree.len());
        let settings_verdict = AudioAvailability::from_default_sink(from_tree.iter().find(|s| s.is_default).map(|s| s.id.as_str()));
        assert_eq!(shell_verdict.has_output, settings_verdict.has_output);
        assert!(shell_verdict.has_output, "two sinks = outputs exist; no surface may say 'No output device'");
    }

    #[test]
    fn bl9833_empty_sinks_section_gives_no_output_on_both_reads() {
        let tree = "Audio\n├─ Sinks:\n├─ Sources:\n";
        let sinks = parse_wpctl_sinks(tree);
        assert!(sinks.is_empty());
        let shell_verdict = AudioAvailability::from_sink_count(sinks.len());
        let settings_verdict = AudioAvailability::from_default_sink(None);
        assert!(!shell_verdict.has_output && !settings_verdict.has_output);
        assert_eq!(shell_verdict.unavailable_label(), settings_verdict.unavailable_label());
    }
}
