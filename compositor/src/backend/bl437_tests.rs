use super::*;
use std::os::fd::IntoRawFd;

// Owned /dev/null descriptors: these fixtures cannot access a GPU. They test
// the actual BackendHandle mode snapshots and presentation recovery flags.
fn output(connector: u32, crtc: u32, width: u16, hz: u32) -> DrmOutput {
    DrmOutput {
        fd: std::fs::File::open("/dev/null").unwrap().into_raw_fd(),
        connector_id: connector,
        crtc_id: crtc,
        primary_plane_id: 0,
        atomic_props: Default::default(),
        crtc_active_prop: 0,
        crtc_mode_id_prop: 0,
        conn_crtc_id_prop: 0,
        mode_blob_id: 0,
        saved_mode: Default::default(),
        mode: DrmModeModeInfo {
            hdisplay: width,
            vdisplay: 240,
            vrefresh: hz,
            clock: width as u32 * 37,
            hsync_start: width + 8,
            hsync_end: width + 16,
            htotal: width + 32,
            vsync_start: 244,
            vsync_end: 248,
            vtotal: 260,
            flags: 5,
            ..Default::default()
        },
        atomic: false,
        page_flip: true,
        page_flip_allowed: true,
        page_flip_failures: 7,
        setcrtc_frames: 90,
        setcrtc_permanently_failed: true,
        flip_pending: true,
        modeset_pending: false,
        buffers: std::array::from_fn(|_| DrmBuffer {
            handle: 0,
            fb_id: 0,
            mmap_offset: 0,
            mapped: std::ptr::null_mut(),
            size: 0,
            pitch: 0,
            width: 0,
            height: 0,
        }),
        back_idx: 0,
        queued_slot: None,
        flip_overdue_since: None,
        gbm_scanout: Vec::new(),
        gpu_presenting: false,
    }
}

#[test]
fn bl437_resume_restores_full_timings_by_connector_and_retries_every_output() {
    let mut state = CompositorState::new(test_config());
    let mut backend = init_headless(&mut state).unwrap();
    backend.drm_outputs = vec![output(11, 21, 320, 75), output(12, 22, 640, 144)];
    let expected: Vec<_> = backend.drm_outputs.iter().map(|o| o.mode).collect();
    let saved = backend.save_sleep_modes();
    for out in &mut backend.drm_outputs {
        out.mode.vrefresh = 60;
        out.mode.clock = 1;
    }
    backend.drm_outputs.swap(0, 1);
    // A new connector has its own current mode, never another monitor's saved timing.
    backend.drm_outputs.push(output(13, 23, 800, 120));
    backend.skip_secondaries = true;
    backend.dirty = false;
    backend.restore_sleep_modes(saved);
    for out in &backend.drm_outputs {
        let reference = match out.connector_id {
            11 => expected[0],
            12 => expected[1],
            _ => output_mode(800, 120),
        };
        assert_eq!(out.mode.clock, reference.clock);
        assert_eq!(out.mode.hdisplay, reference.hdisplay);
        assert_eq!(out.mode.hsync_start, reference.hsync_start);
        assert_eq!(out.mode.hsync_end, reference.hsync_end);
        assert_eq!(out.mode.htotal, reference.htotal);
        assert_eq!(out.mode.vsync_start, reference.vsync_start);
        assert_eq!(out.mode.vsync_end, reference.vsync_end);
        assert_eq!(out.mode.vtotal, reference.vtotal);
        assert_eq!(out.mode.vrefresh, reference.vrefresh);
        assert_eq!(out.mode.flags, reference.flags);
        assert!(
            !out.flip_pending,
            "lost pre-sleep events must not stall resume"
        );
        assert!(
            !out.setcrtc_permanently_failed,
            "resume must retry secondary modesets"
        );
        assert!(out.modeset_pending);
        assert_eq!(out.page_flip_failures, 0);
    }
    assert!(!backend.skip_secondaries);
    assert!(backend.dirty && backend.force_whole);
    assert!(
        !backend.sleep_frame_ready(),
        "no acknowledgement until every output is protected"
    );
    for out in &mut backend.drm_outputs {
        out.modeset_pending = false;
    }
    assert!(backend.sleep_frame_ready());
    backend.protect_sleep_frame();
    assert!(
        !backend.sleep_frame_ready(),
        "a later suspend needs its own confirmed frame"
    );
}
fn output_mode(width: u16, hz: u32) -> DrmModeModeInfo {
    let out = output(0, 0, width, hz);
    out.mode
}
fn test_config() -> crate::state::OutputConfig {
    crate::state::OutputConfig {
        physical_size: (320, 240),
        ..Default::default()
    }
}
