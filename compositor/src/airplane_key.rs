//! BL9785: the airplane hotkey (evdev 247, KEY_RFKILL: the ASUS keyboard, its N-KEY device and "Asus WMI hotkeys" on PC5).
//!
//! The kernel's rfkill input handler toggles every radio on that key by itself, outside Airplane Mode: no memory of which
//! radios were on, and the bar, Control Centre and Settings (which read Airplane Mode's state file) went on showing it off
//! with the radios blocked. The session takes the key over as desktops do (`RFKILL_IOCTL_NOINPUT` on an open
//! `/dev/rfkill`, held for the session), toggles Airplane Mode through `sankasi_network::airplane` (which lifts the blocks
//! of exactly the radios it blocked, so Wi-Fi reconnects on its own) and shows a HUD pill.

/// `_IO('R', 1)`: while the file that issued it is open, the kernel leaves the rfkill keys to user space.
const RFKILL_IOCTL_NOINPUT: libc::c_ulong = 0x5201;

static HELD: std::sync::OnceLock<Option<std::fs::File>> = std::sync::OnceLock::new();

/// Take the airplane key from the kernel for this session (once). False when /dev/rfkill cannot be opened or refuses.
pub fn take_over() -> bool {
    HELD.get_or_init(|| {
        #[cfg(test)]
        return None;
        #[cfg(not(test))]
        {
            use std::os::fd::AsRawFd;
            let f = std::fs::OpenOptions::new().read(true).write(true).open("/dev/rfkill").ok()?;
            let r = unsafe { libc::ioctl(f.as_raw_fd(), RFKILL_IOCTL_NOINPUT as _) };
            if r != 0 {
                tracing::warn!(err = %std::io::Error::last_os_error(), "BL9785: the kernel keeps the airplane key (RFKILL_IOCTL_NOINPUT refused)");
                return None;
            }
            tracing::info!("BL9785: the session handles the airplane key (kernel rfkill input off)");
            Some(f)
        }
    })
    .is_some()
}

/// What the key does: the Airplane Mode it turns to, from the one now.
pub fn target(on_now: bool) -> bool {
    !on_now
}

/// The airplane key was pressed: toggle Airplane Mode (on a thread: the toggle waits up to 2 s for the radios) and show
/// the pill with the mode it turns to.
pub fn on_key(state: &mut crate::state::CompositorState) {
    let on = target(sankasi_network::airplane::Airplane::system().is_on());
    tracing::info!(on, "BL9785: airplane key");
    // the kernel acted on this press already when the session could not take the key: following it is all that is left
    if take_over() {
        #[cfg(not(test))]
        std::thread::spawn(move || {
            if let Err(e) = sankasi_network::airplane::toggle_system(on) {
                tracing::warn!(on, err = %e, "BL9785: Airplane Mode toggle failed");
            }
        });
    }
    state.show_hud(crate::state::HudKind::Airplane(on));
    state.wayland_dirty = true;
}

#[cfg(test)]
mod tests {
    #[test]
    fn bl9785_the_key_flips_airplane_mode_and_shows_its_pill() {
        assert!(super::target(false));
        assert!(!super::target(true));
        let mut state = crate::state::CompositorState::new(crate::state::OutputConfig::default());
        super::on_key(&mut state);
        let osd = state.hud_osd.as_ref().expect("the pill is up");
        assert!(matches!(osd.kind, crate::state::HudKind::Airplane(_)));
    }
}
