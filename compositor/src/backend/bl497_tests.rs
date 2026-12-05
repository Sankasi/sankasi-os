use super::*;
use std::os::fd::IntoRawFd;

fn output() -> DrmOutput {
    DrmOutput {
        fd: std::fs::File::open("/dev/null").unwrap().into_raw_fd(),
        crtc_id: 2,
        connector_id: 3,
        primary_plane_id: 4,
        atomic_props: Default::default(),
        crtc_active_prop: 0,
        crtc_mode_id_prop: 0,
        conn_crtc_id_prop: 0,
        mode_blob_id: 0,
        saved_mode: Default::default(),
        mode: Default::default(),
        atomic: false,
        page_flip: true,
        page_flip_allowed: true,
        page_flip_failures: 0,
        setcrtc_frames: 0,
        setcrtc_permanently_failed: false,
        flip_pending: false,
        modeset_pending: false,
        buffers: std::array::from_fn(|i| DrmBuffer {
            handle: 0,
            fb_id: 101 + i as u32,
            mmap_offset: 0,
            mapped: std::ptr::null_mut(),
            size: 0,
            pitch: 144,
            width: 32,
            height: 24,
        }),
        gbm_scanout: Vec::new(),
        gpu_presenting: false,
        back_idx: 0,
        queued_slot: None,
        flip_overdue_since: None,
    }
}

#[test]
fn bl497_kms_registration_carries_the_full_explicit_bo_layout_and_selects_the_drawn_target() {
    assert_eq!(std::mem::size_of::<DrmModeFbCmd2>(), 104);
    assert_eq!(
        (DRM_IOCTL_MODE_ADDFB2 >> 16) & 0x3fff,
        104,
        "the old 56-byte ioctl truncated modifier data"
    );
    let mut output = output();
    let mut observers = Vec::new();
    let mut directories = Vec::new();
    for slot in 0..2 {
        let (buffer, dir, observer) = crate::gpu::egl::bl497_tests::fixture_buffer();
        let registered = ScanoutBuffer::register(output.fd, buffer, |fd, cmd| {
            assert!(unsafe { libc::fcntl(fd, libc::F_GETFD) } >= 0);
            assert_eq!(
                (cmd.width, cmd.height, cmd.pixel_format),
                (32, 24, crate::state::FOURCC_XRGB8888)
            );
            assert_eq!(cmd.flags, DRM_MODE_FB_MODIFIERS);
            assert_eq!(cmd.handles, [73, 0, 0, 0]);
            assert_eq!(cmd.pitches, [144, 0, 0, 0]);
            assert_eq!(cmd.offsets, [4096, 0, 0, 0]);
            assert_eq!(cmd.modifier, [0x0300_0000_0000_0020, 0, 0, 0]);
            cmd.fb_id = 301 + slot;
            Ok(())
        })
        .unwrap();
        output.gbm_scanout.push(registered);
        observers.push(observer);
        directories.push(dir);
    }
    assert_eq!(
        [output.framebuffer_id(0), output.framebuffer_id(1)],
        [101, 102],
        "allocation alone must not select an undrawn GBM buffer"
    );
    output.gpu_presenting = true;
    assert_eq!(
        [output.framebuffer_id(0), output.framebuffer_id(1)],
        [301, 302]
    );
    output.back_idx = 1;
    assert_eq!(
        output.framebuffer_id(output.back_idx),
        302,
        "page flips use the rendered GBM slot"
    );
    output.gpu_presenting = false;
    assert_eq!(
        output.framebuffer_id(output.back_idx),
        102,
        "CPU/error/consent fallback selects its actual dumb buffer"
    );
    // Allocations stay alive across GPU fallback until KMS detaches this output.
    for observer in &observers {
        unsafe {
            assert_eq!(
                observer
                    .get::<unsafe extern "C" fn() -> u32>(b"test_live_bos\0")
                    .unwrap()(),
                1
            );
        }
    }
    drop(output);
    for observer in &observers {
        unsafe {
            assert_eq!(
                observer
                    .get::<unsafe extern "C" fn() -> u32>(b"test_live_bos\0")
                    .unwrap()(),
                0
            );
            assert_eq!(
                observer
                    .get::<unsafe extern "C" fn() -> u32>(b"test_live_devices\0")
                    .unwrap()(),
                0
            );
        }
    }
}

#[test]
fn bl497_failed_kms_registration_releases_the_bo_and_device() {
    let (buffer, _dir, observer) = crate::gpu::egl::bl497_tests::fixture_buffer();
    let fd = std::fs::File::open("/dev/null").unwrap();
    let made = ScanoutBuffer::register(fd.as_raw_fd(), buffer, |_, _| {
        Err(std::io::Error::from_raw_os_error(libc::EINVAL))
    });
    assert!(made.is_err());
    unsafe {
        assert_eq!(
            observer
                .get::<unsafe extern "C" fn() -> u32>(b"test_live_bos\0")
                .unwrap()(),
            0
        );
        assert_eq!(
            observer
                .get::<unsafe extern "C" fn() -> u32>(b"test_live_devices\0")
                .unwrap()(),
            0
        );
    }
}

#[test]
#[serial_test::serial]
fn bl497_scanout_remains_explicitly_opt_in_and_never_attempts_an_unvalidated_plane() {
    let old = std::env::var_os("SANKASI_GBM_SCANOUT");
    for (value, expected) in [
        (None, false),
        (Some("0"), false),
        (Some("false"), false),
        (Some("1"), true),
        (Some("true"), true),
        (Some("on"), true),
    ] {
        match value {
            Some(v) => std::env::set_var("SANKASI_GBM_SCANOUT", v),
            None => std::env::remove_var("SANKASI_GBM_SCANOUT"),
        }
        assert_eq!(enabled(), expected);
    }
    match old {
        Some(v) => std::env::set_var("SANKASI_GBM_SCANOUT", v),
        None => std::env::remove_var("SANKASI_GBM_SCANOUT"),
    }
    let mut output = output();
    assert!(gpu(&mut output)
        .err()
        .unwrap()
        .to_string()
        .contains("cannot validate"));
    assert!(output.gbm_scanout.is_empty());
    assert!(!output.gpu_presenting);
}

#[test]
fn bl497_zero_framebuffer_id_cannot_disable_the_plane_as_a_false_success() {
    let (buffer, _dir, observer) = crate::gpu::egl::bl497_tests::fixture_buffer();
    let fd = std::fs::File::open("/dev/null").unwrap();
    let made = ScanoutBuffer::register(fd.as_raw_fd(), buffer, |_, _| Ok(()));
    assert!(made
        .err()
        .unwrap()
        .to_string()
        .contains("no framebuffer ID"));
    unsafe {
        assert_eq!(
            observer
                .get::<unsafe extern "C" fn() -> u32>(b"test_live_bos\0")
                .unwrap()(),
            0
        );
        assert_eq!(
            observer
                .get::<unsafe extern "C" fn() -> u32>(b"test_live_devices\0")
                .unwrap()(),
            0
        );
    }
}


/// BL1792: GBM scan-out is automatic on the proprietary NVIDIA driver (where the dumb-buffer import cannot work), forced
/// either way by the environment, and stays off after a start that died inside an attempt.
#[test]
#[serial_test::serial]
fn bl1792_scanout_policy_is_automatic_on_nvidia_and_respects_the_crash_marker() {
    let old = std::env::var_os("SANKASI_GBM_SCANOUT");
    std::env::remove_var("SANKASI_GBM_SCANOUT");
    assert!(wanted(true, false), "NVIDIA, no earlier crash: scan-out is attempted");
    assert!(!wanted(true, true), "an attempt that never returned is not repeated");
    assert!(!wanted(false, false), "Mesa drivers keep the dumb-buffer path that works for them");
    std::env::set_var("SANKASI_GBM_SCANOUT", "0");
    assert!(!wanted(true, false), "SANKASI_GBM_SCANOUT=0 forces it off");
    std::env::set_var("SANKASI_GBM_SCANOUT", "1");
    assert!(wanted(false, true), "SANKASI_GBM_SCANOUT=1 forces it on");
    match old {
        Some(v) => std::env::set_var("SANKASI_GBM_SCANOUT", v),
        None => std::env::remove_var("SANKASI_GBM_SCANOUT"),
    }
}

#[test]
#[serial_test::serial]
fn bl1792_the_attempt_marker_survives_a_crash_and_is_cleared_on_return() {
    let dir = tempfile::tempdir().unwrap();
    let old = std::env::var_os("XDG_STATE_HOME");
    std::env::set_var("XDG_STATE_HOME", dir.path());
    assert!(!crashed_before());
    mark_attempt();
    assert!(crashed_before(), "a start that dies here finds the marker");
    assert!(attempt_marker().starts_with(dir.path()));
    clear_attempt();
    assert!(!crashed_before());
    match old {
        Some(v) => std::env::set_var("XDG_STATE_HOME", v),
        None => std::env::remove_var("XDG_STATE_HOME"),
    }
}
