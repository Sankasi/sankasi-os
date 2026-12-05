//! BL1746 (docs/design/scaling-and-splash.md section 1): the offscreen frame a fractional mode is composed into at 2x its logical
//! size before the one downscale to the monitor ("4x the logical framebuffer during composition only").
//!
//! It exists only for an output that is in a fractional mode: allocated by the first frame composed in that mode, kept and reused
//! frame to frame (so a steady 60 Hz costs no allocation), and released the moment the output is back at a whole scale (1x or 2x
//! never hold one) or goes away. One buffer per output, held per compositing thread.

use crate::state::OutputConfig;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static POOL: RefCell<HashMap<String, Vec<u8>>> = RefCell::new(HashMap::new());
}

/// The buffer the next frame of `cfg` is composed into: the one kept from the last frame, or an empty one for the compositor to
/// size. Empty (and nothing kept) for an output that is not in a fractional mode.
pub fn take(cfg: &OutputConfig) -> Vec<u8> {
    if !cfg.is_fractional_scale() {
        release(&cfg.name);
        return Vec::new();
    }
    POOL.with(|p| p.borrow_mut().remove(&cfg.name)).unwrap_or_default()
}

/// Keep `buf`, the frame just composed, for the next frame of the output (only while it is in a fractional mode).
pub fn put(cfg: &OutputConfig, buf: Vec<u8>) {
    if cfg.is_fractional_scale() && !buf.is_empty() {
        POOL.with(|p| p.borrow_mut().insert(cfg.name.clone(), buf));
    }
}

/// Free the output's buffer (it returned to a whole scale, was disabled or unplugged).
pub fn release(name: &str) {
    POOL.with(|p| {
        p.borrow_mut().remove(name);
    });
}

/// Free the buffer of an output that is no longer in a fractional mode.
pub fn sync(cfg: &OutputConfig) {
    if !cfg.is_fractional_scale() {
        release(&cfg.name);
    }
}

/// How many outputs hold a buffer.
pub fn live() -> usize {
    POOL.with(|p| p.borrow().len())
}

/// The bytes the output's kept buffer holds (None when it holds none).
pub fn bytes_of(name: &str) -> Option<usize> {
    POOL.with(|p| p.borrow().get(name).map(|b| b.len()))
}

/// Where the output's kept buffer lives, to tell a reused allocation from a new one (tests).
#[cfg(test)]
pub fn address_of(name: &str) -> Option<usize> {
    POOL.with(|p| p.borrow().get(name).map(|b| b.as_ptr() as usize))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::CompositorState;

    fn state_at(scale: f64) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "BL1746-1".into(), physical_size: (1920, 1080), scale, refresh_hz: 60, ..Default::default() });
        s.cursor_position = (100.0, 100.0);
        s
    }

    fn set_scale(s: &mut CompositorState, scale: f64) {
        s.output.scale = scale;
        if let Some(o) = s.outputs.first_mut() {
            o.config.scale = scale;
        }
    }

    /// One output through 1.0x, a fractional mode and back: the buffer exists only in the fractional mode, at 2 x the logical size,
    /// is the same allocation frame to frame, and is freed afterwards; whole scales never allocate one.
    #[test]
    fn the_offscreen_frame_exists_only_in_a_fractional_mode_and_is_freed_after() {
        release("BL1746-1");
        let mut s = state_at(1.0);
        let shown = |s: &CompositorState| crate::shell::capture_screenshot(s).unwrap().len();
        assert_eq!(shown(&s), 1920 * 1080 * 4);
        assert_eq!(bytes_of("BL1746-1"), None, "1x: never allocated");
        // 1.5x: logical 1280 x 720, composed at 2 x that
        set_scale(&mut s, 1.5);
        assert_eq!(s.output.logical_size(), (1280, 720));
        assert_eq!(shown(&s), 1920 * 1080 * 4, "and still shown at the monitor's size");
        assert_eq!(bytes_of("BL1746-1"), Some(2560 * 1440 * 4), "2 x logical width by 2 x logical height");
        let first = address_of("BL1746-1").unwrap();
        for _ in 0..3 {
            shown(&s);
            assert_eq!(address_of("BL1746-1"), Some(first), "the same allocation every frame");
        }
        assert_eq!(live(), 1);
        // back to 2x: freed, and 2x never holds one
        set_scale(&mut s, 2.0);
        assert_eq!(shown(&s), 1920 * 1080 * 4);
        assert_eq!(bytes_of("BL1746-1"), None, "freed when the output returns to a whole scale");
        assert_eq!(shown(&s), 1920 * 1080 * 4);
        assert_eq!(bytes_of("BL1746-1"), None);
        // and 1x again
        set_scale(&mut s, 1.0);
        shown(&s);
        assert_eq!(live(), 0);
        // fractional once more, then the output goes away
        set_scale(&mut s, 1.25);
        shown(&s);
        assert_eq!(bytes_of("BL1746-1"), Some(3072 * 1728 * 4), "1.25x: logical 1536 x 864, composed at 3072 x 1728");
        release("BL1746-1");
        assert_eq!(live(), 0);
    }

    #[test]
    fn a_buffer_is_kept_only_for_a_fractional_output() {
        let whole = OutputConfig { name: "W".into(), physical_size: (1920, 1080), scale: 2.0, refresh_hz: 60, ..Default::default() };
        put(&whole, vec![1; 16]);
        assert_eq!(live(), 0);
        assert!(take(&whole).is_empty());
        let frac = OutputConfig { scale: 1.5, name: "F".into(), ..whole.clone() };
        put(&frac, vec![1; 16]);
        assert_eq!(bytes_of("F"), Some(16));
        // an output that was fractional and is not any more loses it at the next look
        sync(&OutputConfig { name: "F".into(), scale: 1.0, ..whole });
        assert_eq!(bytes_of("F"), None);
    }
}
