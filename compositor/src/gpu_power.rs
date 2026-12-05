//! D09: hold the GPU at its top clock while frames are animating.
//!
//! On the owner PC (Vega 8, amdgpu, level "auto") the shader clock sat at 200 MHz until the load had lasted a while, and a
//! 4K whole frame took 17.7 ms (30 fps) instead of the 8-9 ms it takes at full clock. While the compositor draws many
//! frames a second it asks the driver for the top clock (`power_dpm_force_performance_level` = high); three idle seconds
//! later it hands the choice back (auto). The file is root's; the image's udev rule (`image/files/gpu-power/`) makes it
//! writable by the video group. Where it is not writable, or the card is not amdgpu, nothing happens.
//! `SANKASI_GPU_BOOST=0` turns it off.

use std::path::PathBuf;

/// Frames composed in a second that count as animating.
const BUSY_FRAMES: u32 = 20;
/// Quiet seconds before the choice is handed back.
const QUIET_SECONDS: u32 = 3;

/// What to write after a second in which `composed` frames were drawn: Some("high") to boost, Some("auto") to release.
pub fn decide(boosted: bool, quiet: &mut u32, composed: u32) -> Option<&'static str> {
    if composed >= BUSY_FRAMES {
        *quiet = 0;
        return (!boosted).then_some("high");
    }
    if boosted && composed < 3 {
        *quiet += 1;
        if *quiet >= QUIET_SECONDS {
            *quiet = 0;
            return Some("auto");
        }
    } else {
        *quiet = 0;
    }
    None
}

pub struct GpuBoost {
    path: Option<PathBuf>,
    boosted: bool,
    quiet: u32,
}

impl GpuBoost {
    pub fn new() -> Self {
        let off = sankasi_env::var("SANKASI_GPU_BOOST").is_ok_and(|v| v == "0");
        Self {
            path: if off { None } else { find() },
            boosted: false,
            quiet: 0,
        }
    }

    /// Once a second, with the frames composed in it.
    pub fn tick(&mut self, composed: u32) {
        let Some(path) = &self.path else { return };
        if let Some(level) = decide(self.boosted, &mut self.quiet, composed) {
            match std::fs::write(path, level) {
                Ok(()) => {
                    self.boosted = level == "high";
                    eprintln!("D09: GPU performance level {level}");
                }
                Err(e) => {
                    eprintln!("D09: GPU performance level not set ({e}); it is left to the driver");
                    self.path = None;
                }
            }
        }
    }
}

impl Drop for GpuBoost {
    fn drop(&mut self) {
        if self.boosted {
            if let Some(p) = &self.path {
                let _ = std::fs::write(p, "auto");
            }
        }
    }
}

/// The first amdgpu card's level file, when it is writable.
fn find() -> Option<PathBuf> {
    for e in std::fs::read_dir("/sys/class/drm").ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let f = e.path().join("device/power_dpm_force_performance_level");
        if std::fs::OpenOptions::new().write(true).open(&f).is_ok() {
            return Some(f);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boosts_when_busy_and_releases_after_quiet_seconds() {
        let mut quiet = 0;
        assert_eq!(decide(false, &mut quiet, 5), None);
        assert_eq!(decide(false, &mut quiet, 30), Some("high"));
        assert_eq!(decide(true, &mut quiet, 60), None);
        assert_eq!(decide(true, &mut quiet, 0), None);
        assert_eq!(decide(true, &mut quiet, 1), None);
        // a busy second in between starts the count again
        assert_eq!(decide(true, &mut quiet, 25), None);
        assert_eq!(decide(true, &mut quiet, 0), None);
        assert_eq!(decide(true, &mut quiet, 0), None);
        assert_eq!(decide(true, &mut quiet, 2), Some("auto"));
    }
}
