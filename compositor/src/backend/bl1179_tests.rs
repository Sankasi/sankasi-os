//! Headless hotplug finalization using real gamma ioctl payloads, never a DRM device.
use super::*;
use crate::colour::DisplayAdjust;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Device {
    sizes: HashMap<u32, u32>,
    writes: Vec<(u32, [Vec<u16>; 3])>,
    fail_set: bool,
}
thread_local! { static DEVICE: RefCell<Option<Device>> = const { RefCell::new(None) }; }
struct Guard;
impl Guard {
    fn new() -> Self {
        DEVICE.with(|d| *d.borrow_mut() = Some(Device::default()));
        Self
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        DEVICE.with(|d| *d.borrow_mut() = None);
    }
}

/// Only the invalid fixture FD is intercepted, and only on the test thread.
/// The ramp pointers are copied while their production-owned vectors are live.
pub(super) unsafe fn gamma_ioctl(
    fd: RawFd,
    req: libc::c_ulong,
    arg: *mut libc::c_void,
) -> Option<libc::c_int> {
    if fd != -1 {
        return None;
    }
    DEVICE.with(|d| {
        let mut d = d.borrow_mut();
        let dev = d.as_mut()?;
        if req == DRM_IOCTL_MODE_GETCRTC {
            let crtc = &mut *(arg as *mut DrmModeCrtc);
            crtc.gamma_size = *dev.sizes.get(&crtc.crtc_id).unwrap_or(&0);
            Some(0)
        } else if req == DRM_IOCTL_MODE_SETGAMMA {
            if dev.fail_set {
                return Some(-1);
            }
            let lut = &*(arg as *const DrmModeCrtcLut);
            assert_eq!(Some(&lut.gamma_size), dev.sizes.get(&lut.crtc_id));
            let copy =
                |p| std::slice::from_raw_parts(p as *const u16, lut.gamma_size as usize).to_vec();
            dev.writes.push((
                lut.crtc_id,
                [copy(lut.red), copy(lut.green), copy(lut.blue)],
            ));
            Some(0)
        } else {
            panic!("unexpected gamma ioctl {req}")
        }
    })
}
fn output(crtc: u32, size: u32) -> DrmOutput {
    DEVICE.with(|d| {
        d.borrow_mut().as_mut().unwrap().sizes.insert(crtc, size);
    });
    let buffer = || DrmBuffer {
        handle: 0,
        fb_id: 0,
        mmap_offset: 0,
        mapped: std::ptr::null_mut(),
        size: 0,
        pitch: 0,
        width: 0,
        height: 0,
    };
    DrmOutput {
        fd: -1,
        crtc_id: crtc,
        connector_id: crtc + 100,
        primary_plane_id: 0,
        atomic_props: Default::default(),
        crtc_active_prop: 0,
        crtc_mode_id_prop: 0,
        conn_crtc_id_prop: 0,
        mode_blob_id: 0,
        saved_mode: Default::default(),
        mode: Default::default(),
        atomic: false,
        page_flip: false,
        page_flip_allowed: false,
        page_flip_failures: 0,
        setcrtc_frames: 0,
        setcrtc_permanently_failed: false,
        flip_pending: false,
        modeset_pending: false,
        buffers: [buffer(), buffer()],
        gbm_scanout: vec![],
        gpu_presenting: false,
        back_idx: 0,
        queued_slot: None,
        flip_overdue_since: None,
    }
}
fn backend() -> BackendHandle {
    init_headless(&mut CompositorState::new(
        crate::state::OutputConfig::default(),
    ))
    .unwrap()
}
fn writes() -> Vec<(u32, [Vec<u16>; 3])> {
    DEVICE.with(|d| d.borrow().as_ref().unwrap().writes.clone())
}
fn disconnect(b: &mut BackendHandle, index: usize) {
    // Same removal as hotplug_poll: destroy the output and its CRTC resources,
    // then remove its connector entry. No old gamma-sized vector is retained.
    b.drm_outputs.remove(index);
    b.hotplug.names.remove(index);
}
fn adjustment(brightness: f32, night: bool) -> DisplayAdjust {
    let cfg = crate::config::platform_files::DesktopConfig {
        display_brightness: brightness,
        night_light_temperature: Some(3600.0),
        night_light_strength: 1.0,
        ..Default::default()
    };
    crate::night_light::adjust(&cfg, if night { 1.0 } else { 0.0 })
}

#[test]
fn bl1179_hotplug_restores_actual_gamma_before_returning_the_new_output() {
    let _guard = Guard::new();
    for night in [false, true] {
        let mut b = backend();
        b.attach_drm_output("eDP-1".into(), output(10, 256));
        b.attach_drm_output("HDMI-A-1".into(), output(20, 256));
        let adj = adjustment(0.43, night);
        assert_eq!(b.set_display_adjust(&adj), 2);
        let original = writes().last().unwrap().1.clone();
        assert_ne!(original, DisplayAdjust::default().gamma_ramps(256));
        for (crtc, size) in [(21, 256), (22, 1024), (23, 64)] {
            disconnect(&mut b, 1);
            let before = writes().len();
            // Exact production hotplug finalization, before Added is emitted.
            b.attach_drm_output("HDMI-A-1".into(), output(crtc, size));
            let after = writes();
            assert_eq!(
                after.len(),
                before + 1,
                "reconnect must program gamma immediately, without waiting for the 30s fallback"
            );
            let (target, ramp) = after.last().unwrap();
            assert_eq!(
                *target, crtc,
                "program the new CRTC, not its former index/id"
            );
            assert_eq!(*ramp, adj.gamma_ramps(size as usize));
            if size == 256 {
                assert_eq!(
                    *ramp, original,
                    "same-size reconnect preserves every gamma entry"
                );
            }
            assert!(ramp.iter().all(|c| c.windows(2).all(|p| p[1] >= p[0])));
            assert_eq!(b.drm_outputs.len(), 2);
            println!(
                "BL1179 reconnect night={night} crtc={crtc} size={size} endpoints={:?}",
                ramp.each_ref().map(|c| *c.last().unwrap())
            );
        }
    }
}
#[test]
fn bl1179_settings_changed_while_disconnected_and_identity_are_not_lost() {
    let _guard = Guard::new();
    let mut b = backend();
    for (i, adj) in [
        adjustment(0.2, false),
        adjustment(0.75, true),
        DisplayAdjust::default(),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(b.drm_outputs.is_empty());
        assert_eq!(
            b.set_display_adjust(&adj),
            0,
            "retain requested settings even without attached outputs"
        );
        let before = writes().len();
        b.attach_drm_output("DP-2".into(), output(30 + i as u32, 512));
        let after = writes();
        assert_eq!(after.len(), before + 1);
        assert_eq!(after.last().unwrap().1, adj.gamma_ramps(512));
        disconnect(&mut b, 0);
    }
}
#[test]
fn bl1179_failed_or_unsupported_old_crtc_does_not_discard_desired_brightness() {
    let _guard = Guard::new();
    let mut b = backend();
    b.attach_drm_output("DP-1".into(), output(40, 0));
    let adj = adjustment(0.6, true);
    assert_eq!(b.set_display_adjust(&adj), 0);
    disconnect(&mut b, 0);
    b.attach_drm_output("DP-1".into(), output(41, 256));
    assert_eq!(writes().last().unwrap().1, adj.gamma_ramps(256));
    DEVICE.with(|d| d.borrow_mut().as_mut().unwrap().fail_set = true);
    let changed = adjustment(0.35, false);
    assert_eq!(b.set_display_adjust(&changed), 0);
    disconnect(&mut b, 0);
    DEVICE.with(|d| d.borrow_mut().as_mut().unwrap().fail_set = false);
    b.attach_drm_output("DP-1".into(), output(42, 1024));
    assert_eq!(writes().last().unwrap().1, changed.gamma_ramps(1024));
}

#[test]
fn bl1179_retained_primary_reconnect_restores_gamma_without_a_new_drm_object() {
    let _guard = Guard::new();
    let mut b = backend();
    b.attach_drm_output("eDP-1".into(), output(50, 256));
    b.attach_drm_output("HDMI-A-1".into(), output(51, 512));
    let adj = adjustment(0.47, true);
    assert_eq!(b.set_display_adjust(&adj), 2);
    let connected = b.hotplug.names.clone();
    let count = writes().len();
    b.restore_reconnected_gamma(&connected);
    assert_eq!(
        writes().len(),
        count,
        "stable probes do not repeat gamma ioctls"
    );
    b.restore_reconnected_gamma(&["HDMI-A-1".into()]);
    assert_eq!(writes().len(), count);
    b.restore_reconnected_gamma(&connected);
    assert_eq!(writes().len(), count + 1);
    assert_eq!(writes().last().unwrap(), &(50, adj.gamma_ramps(256)));
    assert_eq!(b.drm_outputs.len(), 2, "primary object remains retained");
    b.restore_reconnected_gamma(&[]);
    assert_eq!(b.drm_outputs.len(), 2, "empty probe never destroys outputs");
    b.restore_reconnected_gamma(&connected);
    assert_eq!(
        writes().len(),
        count + 3,
        "both returning connectors get current gamma"
    );
    assert_eq!(writes().last().unwrap(), &(51, adj.gamma_ramps(512)));
    b.restore_reconnected_gamma(&connected);
    assert_eq!(writes().len(), count + 3);
}
