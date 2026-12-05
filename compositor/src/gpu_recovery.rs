//! BL3237: recovery from a GPU reset. The kernel announces a reset of the graphics engine with a DRM uevent (`RESET=1`: i915, amdgpu). The
//! compositor then (1) stops presenting, so the display keeps scanning out the last good framebuffer and never shows a black or half-drawn
//! one, (2) drops the GPU context and every cache that lived in it (they are lost with the reset) and drops the cached frame, (3) recreates the
//! context and composes one whole frame, which it presents. All of it inside the base token, 220 ms (look-and-feel section 9). The state machine
//! here decides; `BackendHandle::note_gpu_reset` and `finish_gpu_recovery` apply it.
//! Needs real hardware: injecting a reset (`echo 1 > /sys/kernel/debug/dri/0/amdgpu_gpu_recover`, i915 `i915_wedged`) and the re-created EGL
//! context on a real device; the tests here inject the uevent and run the headless backend.
use std::time::{Duration, Instant};

/// A reset must be recovered from, with a frame on screen, inside this.
pub const RECOVERY_BUDGET: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Healthy,
    /// detected: nothing is presented, the display keeps the last good frame
    Holding { since: Instant },
    /// the old context and caches are gone; the next presented frame is the first on the new context
    Recreating { since: Instant },
}

#[derive(Debug)]
pub struct GpuRecovery {
    phase: Phase,
    resets: u32,
    last_duration: Option<Duration>,
    held_frames: u32,
}

impl Default for GpuRecovery {
    fn default() -> Self {
        GpuRecovery { phase: Phase::Healthy, resets: 0, last_duration: None, held_frames: 0 }
    }
}

impl GpuRecovery {
    /// A reset was seen at `now`. True when this starts a recovery (a second notice during one changes nothing).
    pub fn on_reset(&mut self, now: Instant) -> bool {
        if !matches!(self.phase, Phase::Healthy) {
            return false;
        }
        self.phase = Phase::Holding { since: now };
        self.resets += 1;
        self.held_frames = 0;
        true
    }

    /// While true, nothing is presented.
    pub fn holding(&self) -> bool {
        matches!(self.phase, Phase::Holding { .. })
    }

    /// Whether a recovery is under way (holding, or waiting for the first frame on the new context).
    pub fn recovering(&self) -> bool {
        !matches!(self.phase, Phase::Healthy)
    }

    /// The pass that held presentation is over and the context is dropped: the next pass may present (the whole frame, on a new context).
    pub fn release(&mut self) {
        if let Phase::Holding { since } = self.phase {
            self.phase = Phase::Recreating { since };
        }
    }

    /// A pass wanted to present while holding: counted, and it is refused.
    pub fn refuse_present(&mut self) {
        if self.holding() {
            self.held_frames += 1;
        }
    }

    /// The context is back and a whole frame was composed and presented at `now`: recovery is over; how long it took.
    pub fn recovered(&mut self, now: Instant) -> Option<Duration> {
        let Phase::Recreating { since } = self.phase else { return None };
        self.phase = Phase::Healthy;
        let d = now.saturating_duration_since(since);
        self.last_duration = Some(d);
        Some(d)
    }

    pub fn resets(&self) -> u32 {
        self.resets
    }

    pub fn last_duration(&self) -> Option<Duration> {
        self.last_duration
    }

    pub fn held_frames(&self) -> u32 {
        self.held_frames
    }

    pub fn within_budget(&self) -> bool {
        self.last_duration.is_some_and(|d| d <= RECOVERY_BUDGET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_holds_presentation_and_recovery_ends_it_inside_the_budget() {
        let mut r = GpuRecovery::default();
        let t = Instant::now();
        assert!(!r.holding());
        assert!(r.on_reset(t));
        assert!(r.holding());
        assert!(!r.on_reset(t + Duration::from_millis(5)), "a second notice during recovery changes nothing");
        r.refuse_present();
        r.refuse_present();
        assert_eq!(r.held_frames(), 2);
        assert_eq!(r.recovered(t + Duration::from_millis(10)), None, "no frame counts while the context is still being dropped");
        r.release();
        assert!(!r.holding() && r.recovering());
        let d = r.recovered(t + Duration::from_millis(90)).unwrap();
        assert_eq!(d, Duration::from_millis(90));
        assert!(!r.holding() && r.within_budget());
        assert_eq!(r.recovered(t + Duration::from_millis(100)), None);
        assert_eq!(r.resets(), 1);
    }

    #[test]
    fn a_slow_recovery_is_over_the_budget() {
        let mut r = GpuRecovery::default();
        let t = Instant::now();
        r.on_reset(t);
        r.release();
        r.recovered(t + Duration::from_millis(400));
        assert!(!r.within_budget());
    }

    /// The headless backend: a reset is injected as the kernel's uevent would, nothing is presented while holding, and the first frame after is a
    /// whole one inside the budget. The frames the display saw never include a blank one (a held pass presents nothing).
    #[test]
    fn bl3237_an_injected_reset_is_recovered_without_presenting_a_blank_frame() {
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig { physical_size: (320, 240), ..Default::default() });
        let mut backend = crate::backend::init_headless(&mut state).unwrap();
        for _ in 0..3 {
            backend.mark_dirty_whole();
            backend.present_frame(&mut state).unwrap();
        }
        let before = backend.frame_count();
        let t = Instant::now();
        assert!(backend.note_gpu_reset(t));
        assert!(!backend.note_gpu_reset(t), "a second notice during recovery");
        // the pass that detects it presents nothing: the display keeps the last good frame
        backend.present_frame(&mut state).unwrap();
        backend.present_frame(&mut state).unwrap();
        assert_eq!(backend.frame_count(), before, "no frame was presented while holding");
        assert_eq!(backend.gpu_recovery().held_frames(), 2);
        assert_eq!(backend.gpu_frame_presented(t), None);
        backend.release_gpu_hold();
        // the next pass composes a whole frame on the new context and presents it
        backend.present_frame(&mut state).unwrap();
        assert!(backend.frame_count() > before, "a frame was presented after the release");
        let d = backend.gpu_frame_presented(t + Duration::from_millis(40)).expect("recovered");
        assert!(d <= RECOVERY_BUDGET);
        assert!(!backend.gpu_recovering());
        assert!(backend.gpu_recovery().within_budget());
    }

    #[test]
    fn bl3237_the_kernels_reset_uevent_is_recognised() {
        use crate::backend::uevent::is_gpu_reset;
        let msg = b"change@/devices/pci0000:00/0000:00:02.0/drm/card0\0ACTION=change\0SUBSYSTEM=drm\0RESET=1\0DEVNAME=dri/card0\0";
        assert!(is_gpu_reset(msg));
        assert!(is_gpu_reset(b"change@/x\0SUBSYSTEM=drm\0GPU_RESET=1\0"));
        assert!(!is_gpu_reset(b"change@/x\0SUBSYSTEM=drm\0HOTPLUG=1\0"), "a connector change is not a reset");
        assert!(!is_gpu_reset(b"change@/x\0SUBSYSTEM=usb\0RESET=1\0"), "other subsystems are not ours");
    }
}
