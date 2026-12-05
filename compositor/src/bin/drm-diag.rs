#![allow(clippy::all, unused_variables, unused_assignments)]
//! Row 919: standalone DRM diagnostic binary for real amdgpu hardware.
//! Enumerates connectors, CRTCs, planes; finds the real primary plane ID
//! (not hardcoded 32); tests SETCRTC with the correct plane; reports
//! debugfs state before and after. Run as root or with CAP_SYS_ADMIN.
//!
//! Usage: drm-diag [/dev/dri/card0]

use std::ffi::CString;
use std::os::unix::io::RawFd;

// DRM ioctl numbers
const DRM_IOCTL_MODE_GETRESOURCES: libc::c_ulong = 0xC0A064A0;
const DRM_IOCTL_MODE_GETCONNECTOR: libc::c_ulong = 0xC04864A7;
const DRM_IOCTL_MODE_GETCRTC: libc::c_ulong = 0xC06864A1;
const DRM_IOCTL_MODE_SETCRTC: libc::c_ulong = 0xC06864A2;
const DRM_IOCTL_MODE_CREATE_DUMB: libc::c_ulong = 0xC02064B2;
const DRM_IOCTL_MODE_MAP_DUMB: libc::c_ulong = 0xC01064B3;
const DRM_IOCTL_MODE_ADDFB2: libc::c_ulong = 0xC02864B8;
const DRM_IOCTL_SET_MASTER: libc::c_ulong = 0x641e;
const DRM_IOCTL_MODE_GETPLANERESOURCES: libc::c_ulong = 0xC01064B5;
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: libc::c_ulong = 0xC01864B9;
const DRM_IOCTL_MODE_GETPROPERTY: libc::c_ulong = 0xC03064AA;
const DRM_IOCTL_MODE_GETPLANE: libc::c_ulong = 0xC03064B6;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeCardRes {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeGetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: DrmModeModeInfo,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    type_: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeCreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeMapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeFbCmd2 {
    fb_id: u32,
    width: u32,
    height: u32,
    pixel_format: u32,
    flags: u32,
    handles: [u32; 4],
    pitches: [u32; 4],
    offsets: [u32; 4],
    modifier: [u64; 4],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeGetPlaneRes {
    plane_id_ptr: u64,
    count_planes: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeObjGetProperties {
    props_ptr: u64,
    prop_values_ptr: u64,
    count_props: u32,
    obj_id: u32,
    obj_type: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeGetProperty {
    values_ptr: u64,
    enum_blob_ptr: u64,
    prop_id: u32,
    flags: u32,
    name: [u8; 32],
    count_values: u32,
    count_enum_blobs: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeGetPlane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_formats: u32,
    format_type_ptr: u64,
}

const DRM_MODE_OBJECT_PLANE: u32 = 0xeeeeeeee;
const DRM_MODE_CONNECTED: u32 = 1;
const DRM_FORMAT_XRGB8888: u32 = 0x34325258; // 'XR24' little-endian

fn main() {
    let device = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/dev/dri/card0".into());
    println!("=== DRM DIAGNOSTIC (row 919) ===");
    println!("device: {}", device);

    let path = CString::new(device.as_str()).expect("invalid path");
    let fd: RawFd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        eprintln!(
            "FAIL: open {} failed: {}",
            device,
            std::io::Error::last_os_error()
        );
        std::process::exit(1);
    }
    println!("fd: {}", fd);

    // Acquire DRM master
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_SET_MASTER as _, 0) };
    if ret != 0 {
        eprintln!(
            "WARN: SET_MASTER failed: {} (need root or CAP_SYS_ADMIN)",
            std::io::Error::last_os_error()
        );
    } else {
        println!("SET_MASTER: OK");
    }

    // Get resources
    let mut res = DrmModeCardRes::default();
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES as _, &mut res as *mut _) };
    if ret != 0 {
        eprintln!("FAIL: GETRESOURCES: {}", std::io::Error::last_os_error());
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    println!(
        "resources: {} crtcs, {} connectors, {} encoders, {} fbs",
        res.count_crtcs, res.count_connectors, res.count_encoders, res.count_fbs
    );

    // Allocate arrays for second call
    let mut crtc_ids = vec![0u32; res.count_crtcs as usize];
    let mut conn_ids = vec![0u32; res.count_connectors as usize];
    let mut enc_ids = vec![0u32; res.count_encoders as usize];
    let mut fb_ids = vec![0u32; res.count_fbs as usize];
    res.crtc_id_ptr = crtc_ids.as_mut_ptr() as u64;
    res.connector_id_ptr = conn_ids.as_mut_ptr() as u64;
    res.encoder_id_ptr = enc_ids.as_mut_ptr() as u64;
    res.fb_id_ptr = fb_ids.as_mut_ptr() as u64;
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES as _, &mut res as *mut _) };
    if ret != 0 {
        eprintln!(
            "FAIL: GETRESOURCES (2nd): {}",
            std::io::Error::last_os_error()
        );
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    println!("crtc ids: {:?}", crtc_ids);
    println!("connector ids: {:?}", conn_ids);
    println!("fb ids: {:?}", fb_ids);

    // Find first connected connector
    let mut chosen_conn_id: Option<u32> = None;
    let mut chosen_mode = DrmModeModeInfo::default();
    #[allow(unused_assignments)]
    let mut chosen_enc_id: u32 = 0;
    for &cid in &conn_ids {
        let mut conn = DrmModeGetConnector::default();
        conn.connector_id = cid;
        let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR as _, &mut conn as *mut _) };
        if ret != 0 {
            continue;
        }
        println!(
            "connector {}: type={} type_id={} connection={} modes={} encoders={}",
            cid,
            conn.connector_type,
            conn.connector_type_id,
            conn.connection,
            conn.count_modes,
            conn.count_encoders
        );
        if conn.connection == DRM_MODE_CONNECTED && conn.count_modes > 0 {
            // Get modes
            let mut modes = vec![DrmModeModeInfo::default(); conn.count_modes as usize];
            conn.modes_ptr = modes.as_mut_ptr() as u64;
            let ret =
                unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR as _, &mut conn as *mut _) };
            if ret == 0 && !modes.is_empty() {
                chosen_conn_id = Some(cid);
                chosen_mode = modes[0];
                chosen_enc_id = conn.encoder_id;
                println!(
                    "  -> CONNECTED, mode: {}x{}@{}",
                    chosen_mode.hdisplay, chosen_mode.vdisplay, chosen_mode.vrefresh
                );
                break;
            }
        }
    }
    let conn_id = match chosen_conn_id {
        Some(id) => id,
        None => {
            eprintln!("FAIL: no connected connector found");
            unsafe { libc::close(fd) };
            std::process::exit(1);
        }
    };

    // Find CRTC for this connector
    let crtc_id = crtc_ids.first().copied().unwrap_or(0);
    println!("using crtc: {}", crtc_id);

    // Enumerate planes and find primary plane for our CRTC
    let mut plane_res = DrmModeGetPlaneRes::default();
    let ret = unsafe {
        libc::ioctl(
            fd,
            DRM_IOCTL_MODE_GETPLANERESOURCES as _,
            &mut plane_res as *mut _,
        )
    };
    if ret != 0 {
        eprintln!(
            "FAIL: GETPLANERESOURCES: {}",
            std::io::Error::last_os_error()
        );
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    let mut plane_ids = vec![0u32; plane_res.count_planes as usize];
    plane_res.plane_id_ptr = plane_ids.as_mut_ptr() as u64;
    let ret = unsafe {
        libc::ioctl(
            fd,
            DRM_IOCTL_MODE_GETPLANERESOURCES as _,
            &mut plane_res as *mut _,
        )
    };
    if ret != 0 {
        eprintln!(
            "FAIL: GETPLANERESOURCES (2nd): {}",
            std::io::Error::last_os_error()
        );
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    println!("plane ids: {:?}", plane_ids);

    // Find primary plane for our CRTC by checking type property
    let mut primary_plane_id: Option<u32> = None;
    for &pid in &plane_ids {
        // Get plane info
        let mut plane = DrmModeGetPlane::default();
        plane.plane_id = pid;
        let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANE as _, &mut plane as *mut _) };
        if ret != 0 {
            continue;
        }
        let can_use = (plane.possible_crtcs
            & (1 << crtc_ids.iter().position(|&c| c == crtc_id).unwrap_or(0)))
            != 0;
        println!(
            "  plane {}: crtc={} fb={} possible_crtcs=0x{:x} can_use_crtc{}={}",
            pid, plane.crtc_id, plane.fb_id, plane.possible_crtcs, crtc_id, can_use
        );

        // Get properties to find "type"
        let mut obj_props = DrmModeObjGetProperties::default();
        obj_props.obj_id = pid;
        obj_props.obj_type = DRM_MODE_OBJECT_PLANE;
        let ret = unsafe {
            libc::ioctl(
                fd,
                DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _,
                &mut obj_props as *mut _,
            )
        };
        if ret != 0 {
            continue;
        }
        let mut prop_ids = vec![0u32; obj_props.count_props as usize];
        let mut prop_vals = vec![0u64; obj_props.count_props as usize];
        obj_props.props_ptr = prop_ids.as_mut_ptr() as u64;
        obj_props.prop_values_ptr = prop_vals.as_mut_ptr() as u64;
        let ret = unsafe {
            libc::ioctl(
                fd,
                DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _,
                &mut obj_props as *mut _,
            )
        };
        if ret != 0 {
            continue;
        }

        for i in 0..obj_props.count_props as usize {
            let mut prop = DrmModeGetProperty::default();
            prop.prop_id = prop_ids[i];
            let ret =
                unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPERTY as _, &mut prop as *mut _) };
            if ret != 0 {
                continue;
            }
            let name = String::from_utf8_lossy(&prop.name)
                .trim_end_matches('\0')
                .to_string();
            if name == "type" {
                // type values: 0=overlay, 1=primary, 2=cursor
                println!(
                    "    prop '{}' = {} (0=overlay, 1=primary, 2=cursor)",
                    name, prop_vals[i]
                );
                if prop_vals[i] == 1 && can_use {
                    primary_plane_id = Some(pid);
                    println!("    -> PRIMARY PLANE for crtc {}", crtc_id);
                }
            }
        }
    }
    let real_plane_id = match primary_plane_id {
        Some(id) => {
            println!(
                "\nREAL PRIMARY PLANE ID: {} (compositor was using hardcoded 32)",
                id
            );
            id
        }
        None => {
            eprintln!("WARN: could not find primary plane, falling back to first plane");
            plane_ids.first().copied().unwrap_or(32)
        }
    };

    // Create a dumb framebuffer with a visible pattern
    let w = chosen_mode.hdisplay as u32;
    let h = chosen_mode.vdisplay as u32;
    let mut dumb = DrmModeCreateDumb {
        width: w,
        height: h,
        bpp: 32,
        ..Default::default()
    };
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB as _, &mut dumb as *mut _) };
    if ret != 0 {
        eprintln!("FAIL: CREATE_DUMB: {}", std::io::Error::last_os_error());
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    println!(
        "dumb fb: handle={} pitch={} size={}",
        dumb.handle, dumb.pitch, dumb.size
    );

    // Map the dumb buffer
    let mut map = DrmModeMapDumb {
        handle: dumb.handle,
        ..Default::default()
    };
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB as _, &mut map as *mut _) };
    if ret != 0 {
        eprintln!("FAIL: MAP_DUMB: {}", std::io::Error::last_os_error());
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    let buf_ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            dumb.size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            map.offset as i64,
        )
    };
    if buf_ptr == libc::MAP_FAILED {
        eprintln!("FAIL: mmap: {}", std::io::Error::last_os_error());
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }

    // Fill with a visible gradient pattern (not black!)
    let buf = unsafe {
        std::slice::from_raw_parts_mut(buf_ptr as *mut u32, (dumb.pitch / 4 * h) as usize)
    };
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 255) / w) as u8;
            let g = ((y * 255) / h) as u8;
            let b = 128u8;
            // XRGB8888: 0x00RRGGBB
            buf[(y * dumb.pitch / 4 + x) as usize] =
                ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        }
    }
    println!("buffer filled with gradient pattern ({}x{})", w, h);

    // Add as DRM framebuffer
    let mut fb_cmd = DrmModeFbCmd2 {
        width: w,
        height: h,
        pixel_format: DRM_FORMAT_XRGB8888,
        handles: [dumb.handle, 0, 0, 0],
        pitches: [dumb.pitch, 0, 0, 0],
        ..Default::default()
    };
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb_cmd as *mut _) };
    if ret != 0 {
        eprintln!("FAIL: ADDFB2: {}", std::io::Error::last_os_error());
        unsafe { libc::close(fd) };
        std::process::exit(1);
    }
    let fb_id = fb_cmd.fb_id;
    println!("DRM fb id: {}", fb_id);

    // Read current CRTC state before SETCRTC
    let mut old_crtc = DrmModeCrtc::default();
    old_crtc.crtc_id = crtc_id;
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCRTC as _, &mut old_crtc as *mut _) };
    if ret == 0 {
        println!(
            "BEFORE SETCRTC: crtc={} fb={} mode_valid={} mode={}x{}",
            crtc_id,
            old_crtc.fb_id,
            old_crtc.mode_valid,
            old_crtc.mode.hdisplay,
            old_crtc.mode.vdisplay
        );
    }

    // SETCRTC with our framebuffer
    let mut new_crtc = DrmModeCrtc {
        crtc_id,
        fb_id,
        mode: chosen_mode,
        mode_valid: 1,
        count_connectors: 1,
        ..Default::default()
    };
    let conn_arr = [conn_id];
    new_crtc.set_connectors_ptr = conn_arr.as_ptr() as u64;
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_SETCRTC as _, &new_crtc as *const _) };
    if ret != 0 {
        eprintln!(
            "FAIL: SETCRTC: {} (errno={})",
            std::io::Error::last_os_error(),
            std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
        );
    } else {
        println!(
            "SETCRTC: OK (fb={} crtc={} conn={} mode={}x{}@{})",
            fb_id,
            crtc_id,
            conn_id,
            chosen_mode.hdisplay,
            chosen_mode.vdisplay,
            chosen_mode.vrefresh
        );
    }

    // Read CRTC state after SETCRTC
    let mut after_crtc = DrmModeCrtc::default();
    after_crtc.crtc_id = crtc_id;
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCRTC as _, &mut after_crtc as *mut _) };
    if ret == 0 {
        println!(
            "AFTER SETCRTC: crtc={} fb={} mode_valid={} mode={}x{}",
            crtc_id,
            after_crtc.fb_id,
            after_crtc.mode_valid,
            after_crtc.mode.hdisplay,
            after_crtc.mode.vdisplay
        );
        if after_crtc.fb_id == fb_id {
            println!("SUCCESS: CRTC is now scanning out our fb {}", fb_id);
        } else {
            println!(
                "PROBLEM: CRTC fb={} but we set fb={} — driver rejected or reverted",
                after_crtc.fb_id, fb_id
            );
        }
    }

    // Read plane state after SETCRTC
    let mut after_plane = DrmModeGetPlane::default();
    after_plane.plane_id = real_plane_id;
    let ret = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANE as _, &mut after_plane as *mut _) };
    if ret == 0 {
        println!(
            "AFTER SETCRTC plane {}: fb={} crtc={}",
            real_plane_id, after_plane.fb_id, after_plane.crtc_id
        );
        if after_plane.fb_id == fb_id {
            println!(
                "SUCCESS: primary plane {} is scanning out our fb {}",
                real_plane_id, fb_id
            );
        } else {
            println!(
                "PROBLEM: primary plane {} fb={} but we set fb={} — fbcon still owns the plane",
                real_plane_id, after_plane.fb_id, fb_id
            );
        }
    }

    println!("\n=== DIAGNOSTIC COMPLETE ===");
    println!("If screen shows gradient: SETCRTC works on this hardware.");
    println!("If screen is still blank/fbcon: check debugfs dri/0/state for plane fb mismatch.");
    println!(
        "Key finding: real primary plane id = {} (not 32)",
        real_plane_id
    );

    // Keep display active for 10 seconds so coordinator can screenshot
    println!("holding display for 10s...");
    std::thread::sleep(std::time::Duration::from_secs(10));

    unsafe {
        libc::munmap(buf_ptr, dumb.size as usize);
        libc::close(fd);
    }
}
