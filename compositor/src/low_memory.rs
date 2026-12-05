//! BL3400: low memory degrades gracefully instead of waiting for the kernel's OOM killer. When less than 300 MB are available the compositor
//! (1) tells every registered app to release its caches (Photos and Music drop their thumbnail caches; the BL3289 wire), (2) draws the glass
//! materials flat (blur off, through the reduce-transparency path that safe mode uses; one frame, inside the 80 ms instant token), and (3)
//! tells the person in a notification. Apps stay interactive; nothing is killed. At 400 MB available the effects come back.
use crate::state::CompositorState;
use sankasi_memory_pressure::LowMonitor;

pub const NOTICE_SUMMARY: &str = "Low memory";
pub const NOTICE_BODY: &str = "Blur effects are off and app caches were released to keep things responsive. Close some apps to free memory.";

/// A reading of the available memory: the state's `low_memory` follows it. `Some(true)` when the system just became short, `Some(false)` when
/// it recovered.
pub fn on_reading(state: &mut CompositorState, monitor: &mut LowMonitor, available_kb: u64) -> Option<bool> {
    let change = monitor.update(available_kb);
    if let Some(on) = change {
        state.low_memory = on;
    }
    change
}

/// The side effects of becoming short, off the main loop: the apps are told (as at the critical level) and the person is notified.
pub fn announce() {
    if let Some(dir) = sankasi_memory_pressure::default_dir() {
        std::thread::spawn(move || {
            match sankasi_memory_pressure::broadcast(&dir, sankasi_memory_pressure::Level::Critical) {
                Ok(reports) => {
                    let freed: u64 = reports.iter().filter_map(|r| r.freed).sum();
                    tracing::info!(apps = reports.len(), freed_bytes = freed, "BL3400: low memory, apps told to release their caches");
                }
                Err(e) => tracing::info!(error = %e, "BL3400: low memory, nobody to tell"),
            }
        });
    }
    std::thread::spawn(|| crate::session::power_mgr::notify(NOTICE_SUMMARY, NOTICE_BODY, false));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (800, 600), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() })
    }

    #[test]
    fn bl3400_below_300_mb_the_glass_goes_flat_through_the_reduce_transparency_path_and_comes_back_at_400() {
        let mut s = state();
        let mut mon = LowMonitor::default();
        let mut sync = crate::hang::ModeSync::default();
        assert_eq!(on_reading(&mut s, &mut mon, 900 * 1024), None);
        sync.apply(s.low_memory, &mut s.display_modes.reduced_transparency);
        assert!(!s.low_memory && !s.display_modes.reduced_transparency, "plenty of memory: nothing changes");
        assert_eq!(on_reading(&mut s, &mut mon, 280 * 1024), Some(true));
        sync.apply(s.low_memory, &mut s.display_modes.reduced_transparency);
        assert!(s.low_memory && s.display_modes.reduced_transparency, "blur is off");
        assert_eq!(on_reading(&mut s, &mut mon, 350 * 1024), None, "inside the band: still flat");
        assert!(s.low_memory);
        assert_eq!(on_reading(&mut s, &mut mon, 450 * 1024), Some(false));
        sync.apply(s.low_memory, &mut s.display_modes.reduced_transparency);
        assert!(!s.low_memory && !s.display_modes.reduced_transparency, "the glass comes back");
    }

    #[test]
    fn bl3400_the_persons_own_reduce_transparency_choice_survives_a_low_memory_spell() {
        let mut s = state();
        s.display_modes.reduced_transparency = true;
        let mut mon = LowMonitor::default();
        let mut sync = crate::hang::ModeSync::default();
        on_reading(&mut s, &mut mon, 100 * 1024);
        sync.apply(s.low_memory, &mut s.display_modes.reduced_transparency);
        on_reading(&mut s, &mut mon, 500 * 1024);
        sync.apply(s.low_memory, &mut s.display_modes.reduced_transparency);
        assert!(s.display_modes.reduced_transparency, "their setting is still on");
    }
}
