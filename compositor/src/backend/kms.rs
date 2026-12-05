//! KMS mode choice, object properties and the startup report (e3j, owner at 4K: "not full screen, it shows
//! enlarged" while the composed frame was a correct 3840x2160).
//!
//! What was wrong: every frame the legacy path set the CRTC to the mode saved at startup (the console's or the
//! greeter's, often 1920x1080) with the 3840x2160 framebuffer, so the monitor showed its top-left quarter, enlarged.
//! And DRM_IOCTL_MODE_GETPROPERTY was called with a wrong struct (the kernel's `drm_mode_get_property` is 64 bytes,
//! `prop_id` at offset 16), so no property was ever found and the atomic path never ran.

use super::{DrmModeModeInfo, DRM_MODE_TYPE_PREFERRED};
use std::os::unix::io::RawFd;

pub const DRM_MODE_FLAG_INTERLACE: u32 = 1 << 4;
pub const DRM_MODE_FLAG_DBLSCAN: u32 = 1 << 5;
/// `DRM_MODE_CONTENT_TYPE_GRAPHICS`: the HDMI content type that also sets the IT-content flag, so TVs do not overscan.
pub const CONTENT_TYPE_GRAPHICS: u64 = 1;

/// _IOWR('d', 0xAA, struct drm_mode_get_property) — 64 bytes.
const DRM_IOCTL_MODE_GETPROPERTY: libc::c_ulong = 0xC04064AA;
/// DRM_IOWR('d', 0xAC, struct drm_mode_get_blob)
const DRM_IOCTL_MODE_GETPROPBLOB: libc::c_ulong = 0xC01064AC;
/// _IOWR('d', 0xB9, struct drm_mode_obj_get_properties) — 32 bytes.
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: libc::c_ulong = 0xC02064B9;
/// _IOWR('d', 0xBA, struct drm_mode_obj_set_property) — 24 bytes.
const DRM_IOCTL_MODE_OBJ_SETPROPERTY: libc::c_ulong = 0xC01864BA;

#[repr(C)]
struct GetProperty {
    values_ptr: u64,
    enum_blob_ptr: u64,
    prop_id: u32,
    flags: u32,
    name: [u8; 32],
    count_values: u32,
    count_enum_blobs: u32,
}

#[repr(C)]
#[derive(Default)]
struct ObjGetProperties {
    props_ptr: u64,
    prop_values_ptr: u64,
    count_props: u32,
    obj_id: u32,
    obj_type: u32,
    pad: u32,
}

#[repr(C)]
struct ObjSetProperty {
    value: u64,
    prop_id: u32,
    obj_id: u32,
    obj_type: u32,
    pad: u32,
}

/// One property of a KMS object: id, name and current value.
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub id: u32,
    pub name: String,
    pub value: u64,
}

/// The properties of a KMS object (connector, CRTC or plane), with their names. Empty on error.
///
/// # Safety
/// `fd` must be an open DRM device.
pub unsafe fn object_props(fd: RawFd, obj_id: u32, obj_type: u32) -> Vec<Prop> {
    object_props_diag(fd, obj_id, obj_type).0
}

/// [`object_props`] with what went wrong: the properties, and the error of the first ioctl that failed (None when none did).
/// BL1792: the test machine showed a plane with every property id 0; this says whether the kernel returned an error or an empty list.
///
/// # Safety
/// `fd` must be an open DRM device.
pub unsafe fn object_props_diag(fd: RawFd, obj_id: u32, obj_type: u32) -> (Vec<Prop>, Option<String>) {
    let mut q = ObjGetProperties {
        obj_id,
        obj_type,
        ..Default::default()
    };
    if libc::ioctl(
        fd,
        DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _,
        &mut q as *mut ObjGetProperties,
    ) != 0
    {
        return (vec![], Some(format!("OBJ_GETPROPERTIES (count): {}", std::io::Error::last_os_error())));
    }
    if q.count_props == 0 {
        return (vec![], Some("OBJ_GETPROPERTIES: the kernel lists 0 properties for the object".into()));
    }
    let n = q.count_props as usize;
    let mut ids = vec![0u32; n];
    let mut vals = vec![0u64; n];
    q.props_ptr = ids.as_mut_ptr() as u64;
    q.prop_values_ptr = vals.as_mut_ptr() as u64;
    if libc::ioctl(
        fd,
        DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _,
        &mut q as *mut ObjGetProperties,
    ) != 0
    {
        return (vec![], Some(format!("OBJ_GETPROPERTIES (fill): {}", std::io::Error::last_os_error())));
    }
    let n = (q.count_props as usize).min(n);
    let mut out = Vec::with_capacity(n);
    let mut failed: Option<String> = None;
    for i in 0..n {
        let mut gp = GetProperty {
            values_ptr: 0,
            enum_blob_ptr: 0,
            prop_id: ids[i],
            flags: 0,
            name: [0; 32],
            count_values: 0,
            count_enum_blobs: 0,
        };
        if libc::ioctl(
            fd,
            DRM_IOCTL_MODE_GETPROPERTY as _,
            &mut gp as *mut GetProperty,
        ) != 0
        {
            failed.get_or_insert_with(|| format!("GETPROPERTY id {}: {}", ids[i], std::io::Error::last_os_error()));
            continue;
        }
        let len = gp.name.iter().position(|&c| c == 0).unwrap_or(32);
        out.push(Prop {
            id: ids[i],
            name: String::from_utf8_lossy(&gp.name[..len]).into_owned(),
            value: vals[i],
        });
    }
    (out, failed)
}

/// The id of the property called `name` (0 when the object has none).
pub fn prop_id(props: &[Prop], name: &str) -> u32 {
    props
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.id)
            .unwrap_or(0)
}

/// BL33: set a connector property by name via DRM_IOCTL_MODE_OBJ_SETPROPERTY.
/// Returns true if the property was found and set successfully.
///
/// # Safety
/// `fd` must be a valid open DRM file descriptor.
pub unsafe fn set_connector_property(fd: RawFd, connector_id: u32, name: &str, value: u64) -> bool {
    // DRM_MODE_OBJECT_CONNECTOR = 0xC0C0C0C0 (defined in mod.rs, not re-exported here).
    const CONNECTOR_OBJ_TYPE: u32 = 0xC0C0C0C0;
    let props = object_props(fd, connector_id, CONNECTOR_OBJ_TYPE);
    let pid = prop_id(&props, name);
    if pid == 0 {
        return false;
    }
    let mut sp = ObjSetProperty {
        value,
        prop_id: pid,
        obj_id: connector_id,
        obj_type: CONNECTOR_OBJ_TYPE,
        pad: 0,
    };
    libc::ioctl(
        fd,
        DRM_IOCTL_MODE_OBJ_SETPROPERTY as _,
        &mut sp as *mut ObjSetProperty,
    ) == 0
}

/// Set one property of a KMS object with the legacy (non-atomic) ioctl.
///
/// # Safety
/// `fd` must be an open DRM device with master rights.
pub unsafe fn set_object_prop(
    fd: RawFd,
    obj_id: u32,
    obj_type: u32,
    prop_id: u32,
    value: u64,
) -> std::io::Result<()> {
    let mut s = ObjSetProperty {
        value,
        prop_id,
        obj_id,
        obj_type,
        pad: 0,
    };
    if libc::ioctl(
        fd,
        DRM_IOCTL_MODE_OBJ_SETPROPERTY as _,
        &mut s as *mut ObjSetProperty,
    ) != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The mode's exact refresh rate in millihertz, from its timing (the `vrefresh` field is rounded).
pub fn refresh_mhz(m: &DrmModeModeInfo) -> u32 {
    let (ht, vt) = (m.htotal as u64, m.vtotal as u64);
    if ht == 0 || vt == 0 {
        return m.vrefresh * 1000;
    }
    let mut r = m.clock as u64 * 1_000_000 / (ht * vt);
    if m.flags & DRM_MODE_FLAG_INTERLACE != 0 {
        r *= 2;
    }
    if m.flags & DRM_MODE_FLAG_DBLSCAN != 0 {
        r /= 2;
    }
    if m.vscan > 1 {
        r /= m.vscan as u64;
    }
    r as u32
}

/// "3840x2160@60.00Hz (preferred, clock 594000 kHz, \"3840x2160\")".
pub fn describe(m: &DrmModeModeInfo) -> String {
    let len = m.name.iter().position(|&c| c == 0).unwrap_or(32);
    let name = String::from_utf8_lossy(&m.name[..len]);
    let r = refresh_mhz(m);
    let mut tags = vec![];
    if m.type_ & DRM_MODE_TYPE_PREFERRED != 0 {
        tags.push("preferred".to_string());
    }
    if m.flags & DRM_MODE_FLAG_INTERLACE != 0 {
        tags.push("interlaced".to_string());
    }
    tags.push(format!("clock {} kHz", m.clock));
    format!(
        "{}x{}@{}.{:02}Hz ({}, {name:?})",
        m.hdisplay,
        m.vdisplay,
        r / 1000,
        (r % 1000) / 10,
        tags.join(", ")
    )
}

/// The modes of exactly `w` x `h` to try, best first: never interlaced or doublescan; the monitor's preferred mode
/// when it is that size and runs at 50 Hz or more; then the highest refresh from 50 to 75 Hz (60 on most monitors);
/// then faster ones, nearest 75 first (they need more link bandwidth); slower ones (30, 24 Hz) last. Identical
/// timings are listed once.
pub fn rank_modes(modes: &[DrmModeModeInfo], w: u32, h: u32) -> Vec<DrmModeModeInfo> {
    let mut c: Vec<DrmModeModeInfo> = modes
        .iter()
        .filter(|m| u32::from(m.hdisplay) == w && u32::from(m.vdisplay) == h)
        .filter(|m| m.flags & (DRM_MODE_FLAG_INTERLACE | DRM_MODE_FLAG_DBLSCAN) == 0)
        .copied()
        .collect();
    let key = |m: &DrmModeModeInfo| {
        let r = refresh_mhz(m) as i64;
        let preferred = m.type_ & DRM_MODE_TYPE_PREFERRED != 0;
        let class = if preferred && r >= 49_500 {
            0
        } else if (49_500..=75_500).contains(&r) {
            1
        } else if r > 75_500 {
            2
        } else {
            3
        };
        let within = match class {
            2 => r,  // nearest 75 Hz first
            _ => -r, // highest first
        };
        (class, within)
    };
    c.sort_by_key(key);
    let mut out: Vec<DrmModeModeInfo> = vec![];
    for m in c {
        let same = |o: &DrmModeModeInfo| {
            (
                o.clock,
                o.htotal,
                o.vtotal,
                o.hsync_start,
                o.vsync_start,
                o.flags,
            ) == (
                m.clock,
                m.htotal,
                m.vtotal,
                m.hsync_start,
                m.vsync_start,
                m.flags,
            )
        };
        if !out.iter().any(same) {
            out.push(m);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A CEA-style 3840x2160 timing at `vrefresh` (htotal 4400 / 5280 / 5500, vtotal 2250).
    fn mode(vrefresh: u32, preferred: bool, flags: u32) -> DrmModeModeInfo {
        let (htotal, clock) = match vrefresh {
            60 => (4400, 594_000),
            59 => (4400, 593_407),
            50 => (5280, 594_000),
            30 => (4400, 297_000),
            25 => (5280, 297_000),
            24 => (5500, 297_000),
            120 => (4400, 1_188_000),
            _ => (4400, 594_000),
        };
        let mut name = [0u8; 32];
        name[..9].copy_from_slice(b"3840x2160");
        DrmModeModeInfo {
            clock,
            hdisplay: 3840,
            hsync_start: 4016,
            hsync_end: 4104,
            htotal,
            vdisplay: 2160,
            vsync_start: 2168,
            vsync_end: 2178,
            vtotal: 2250,
            vrefresh,
            flags,
            type_: if preferred {
                DRM_MODE_TYPE_PREFERRED
            } else {
                0
            },
            name,
            ..Default::default()
        }
    }

    #[test]
    fn refresh_comes_from_the_timing() {
        assert_eq!(refresh_mhz(&mode(60, false, 0)), 60_000);
        assert_eq!(refresh_mhz(&mode(59, false, 0)), 59_940);
        assert_eq!(refresh_mhz(&mode(24, false, 0)), 24_000);
        assert!(describe(&mode(59, true, 0)).starts_with("3840x2160@59.94Hz (preferred"));
    }

    #[test]
    fn the_owner_pcs_ten_4k_modes_give_60_hz_first() {
        // ten 3840x2160 entries, the way an HDMI TV lists them: the preferred 60, 59.94, 50, 30, 29.97, 25, 24,
        // 23.98, an interlaced one and a 120 Hz the link may not carry
        let modes = vec![
            mode(30, false, 0),
            mode(24, false, 0),
            mode(60, true, 0),
            mode(59, false, 0),
            mode(50, false, 0),
            mode(25, false, 0),
            mode(120, false, 0),
            mode(60, false, DRM_MODE_FLAG_INTERLACE),
            mode(29, false, 0),
            mode(23, false, 0),
        ];
        let r = rank_modes(&modes, 3840, 2160);
        let hz: Vec<u32> = r.iter().map(|m| refresh_mhz(m) / 1000).collect();
        assert_eq!(hz[0], 60, "{hz:?}");
        assert!(r[0].type_ & DRM_MODE_TYPE_PREFERRED != 0);
        assert_eq!(&hz[1..3], &[59, 50]);
        assert_eq!(hz[3], 120, "faster after the usable ones");
        assert!(hz[4..].iter().all(|&h| h <= 30), "{hz:?}");
        assert!(
            r.iter().all(|m| m.flags & DRM_MODE_FLAG_INTERLACE == 0),
            "never interlaced"
        );
    }

    #[test]
    fn without_a_usable_preferred_mode_60_beats_120_and_30() {
        let r = rank_modes(
            &[mode(30, true, 0), mode(120, false, 0), mode(60, false, 0)],
            3840,
            2160,
        );
        assert_eq!(
            refresh_mhz(&r[0]) / 1000,
            60,
            "a 30 Hz preferred mode is not used first"
        );
        assert!(
            rank_modes(&[mode(60, false, 0)], 1920, 1080).is_empty(),
            "only the size asked for"
        );
        let dup = rank_modes(&[mode(60, false, 0), mode(60, false, 0)], 3840, 2160);
        assert_eq!(dup.len(), 1, "identical timings once");
    }

    /// On real hardware (read-only ioctls): `sudo SANKASI_TEST_DRM=/dev/dri/card0 <test binary> --ignored
    /// connector_properties_have_names`.
    #[test]
    #[ignore]
    fn connector_properties_have_names() {
        let Some(dev) = sankasi_env::var_os("SANKASI_TEST_DRM") else {
            return;
        };
        use std::os::unix::io::AsRawFd;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(dev)
            .unwrap();
        // GETRESOURCES for the first connector id
        #[repr(C)]
        #[derive(Default)]
        struct Res {
            fbs: u64,
            crtcs: u64,
            conns: u64,
            encs: u64,
            n: [u32; 8],
        }
        let mut r = Res::default();
        unsafe { libc::ioctl(f.as_raw_fd(), 0xC04064A0u64 as _, &mut r as *mut Res) };
        let mut conns = vec![0u32; r.n[2] as usize];
        let (mut a, mut b, mut c) = (
            vec![0u32; r.n[0] as usize],
            vec![0u32; r.n[1] as usize],
            vec![0u32; r.n[3] as usize],
        );
        r.fbs = a.as_mut_ptr() as u64;
        r.crtcs = b.as_mut_ptr() as u64;
        r.conns = conns.as_mut_ptr() as u64;
        r.encs = c.as_mut_ptr() as u64;
        unsafe { libc::ioctl(f.as_raw_fd(), 0xC04064A0u64 as _, &mut r as *mut Res) };
        let props = unsafe { object_props(f.as_raw_fd(), conns[0], 0xC0C0C0C0) };
        eprintln!("{props:?}");
        assert!(props.iter().any(|p| p.name == "DPMS"), "{props:?}");
        assert!(prop_id(&props, "EDID") != 0);
    }

    #[test]
    fn the_property_structs_are_the_kernels_sizes() {
        // the ioctl number carries the struct size: a wrong one is what kept every property lookup failing
        assert_eq!(std::mem::size_of::<GetProperty>(), 64);
        assert_eq!((DRM_IOCTL_MODE_GETPROPERTY >> 16) & 0x3fff, 64);
        assert_eq!(std::mem::size_of::<ObjGetProperties>(), 32);
        assert_eq!((DRM_IOCTL_MODE_OBJ_GETPROPERTIES >> 16) & 0x3fff, 32);
        assert_eq!(std::mem::size_of::<ObjSetProperty>(), 24);
        assert_eq!((DRM_IOCTL_MODE_OBJ_SETPROPERTY >> 16) & 0x3fff, 24);
    }
}


/// `struct drm_mode_get_blob`.
#[repr(C)]
struct GetBlob {
    blob_id: u32,
    length: u32,
    data: u64,
}

/// A property blob's bytes.
///
/// # Safety
/// `fd` must be an open DRM device.
pub unsafe fn blob(fd: RawFd, id: u32) -> Option<Vec<u8>> {
    let mut q = GetBlob { blob_id: id, length: 0, data: 0 };
    if libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPBLOB as _, &mut q as *mut GetBlob) != 0 || q.length == 0 || q.length > (1 << 20) {
        return None;
    }
    let mut bytes = vec![0u8; q.length as usize];
    q.data = bytes.as_mut_ptr() as u64;
    if libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPBLOB as _, &mut q as *mut GetBlob) != 0 {
        return None;
    }
    bytes.truncate(q.length as usize);
    Some(bytes)
}

/// BL1792: the modifiers a plane's `IN_FORMATS` blob lists for `fourcc` (`struct drm_format_modifier_blob`: version, flags,
/// count_formats, formats_offset, count_modifiers, modifiers_offset; the formats are u32s, each modifier entry is
/// `{ u64 formats mask, u32 offset, u32 pad, u64 modifier }` and applies to format `i` when bit `i - offset` of its mask is
/// set). Empty when the blob is malformed or the plane does not take the format.
pub fn in_formats_modifiers(blob: &[u8], fourcc: u32) -> Vec<u64> {
    let u32_at = |o: usize| blob.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let u64_at = |o: usize| blob.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    let parse = || -> Option<Vec<u64>> {
        let (count_formats, formats_off) = (u32_at(8)? as usize, u32_at(12)? as usize);
        let (count_mods, mods_off) = (u32_at(16)? as usize, u32_at(20)? as usize);
        if count_formats > 4096 || count_mods > 4096 {
            return None;
        }
        let index = (0..count_formats).find(|&i| u32_at(formats_off + 4 * i) == Some(fourcc))?;
        let mut out = Vec::new();
        for m in 0..count_mods {
            let base = mods_off + 24 * m;
            let (mask, offset, modifier) = (u64_at(base)?, u32_at(base + 8)? as usize, u64_at(base + 16)?);
            if index >= offset && index - offset < 64 && (mask >> (index - offset)) & 1 == 1 && !out.contains(&modifier) {
                out.push(modifier);
            }
        }
        Some(out)
    };
    parse().unwrap_or_default()
}

/// The modifiers plane `plane_id` accepts for `fourcc` from its `IN_FORMATS` property; None when the plane has none (an old
/// driver: no restriction is known).
///
/// # Safety
/// `fd` must be an open DRM device.
pub unsafe fn plane_format_modifiers(fd: RawFd, plane_id: u32, fourcc: u32) -> Option<Vec<u64>> {
    let props = object_props(fd, plane_id, super::DRM_MODE_OBJECT_PLANE);
    let id = props.iter().find(|p| p.name == "IN_FORMATS")?.value as u32;
    Some(in_formats_modifiers(&blob(fd, id)?, fourcc))
}

/// Candidates for a scan-out buffer: the EGL driver's own list (already negotiated: in its order, nothing invented) restricted to
/// what the plane lists for the format. With no plane list (None: the plane has no IN_FORMATS) the EGL list stands.
pub fn scanout_candidates(egl: &[u64], plane: Option<&[u64]>) -> Vec<u64> {
    match plane {
        Some(p) => egl.iter().copied().filter(|m| p.contains(m)).collect(),
        None => egl.to_vec(),
    }
}

#[cfg(test)]
mod bl1792_tests {
    use super::*;

    const XR24: u32 = 0x3432_5258;
    const AR24: u32 = 0x3432_5241;
    const NV_A: u64 = 0x0300_0000_0606_0010;
    const NV_B: u64 = 0x0300_0000_0606_0015;
    const NV_C: u64 = 0x0300_0000_0e08_0010;

    /// A blob shaped like nvidia-drm's IN_FORMATS for a primary plane: ARGB8888 and XRGB8888 with block-linear layouts only
    /// (no LINEAR for XRGB8888 in the list the EGL driver gave; the plane lists block-linear, and LINEAR for ARGB8888).
    fn nvidia_in_formats() -> Vec<u8> {
        let formats = [AR24, XR24];
        let mods: [(u64, u64); 4] = [
            (0b11, NV_A),  // both formats
            (0b10, NV_B),  // XRGB8888 only
            (0b10, NV_C),  // XRGB8888 only
            (0b01, 0),     // LINEAR: ARGB8888 only
        ];
        let formats_off = 24u32;
        let mods_off = formats_off + 4 * formats.len() as u32;
        let mut b = Vec::new();
        for v in [1u32, 0, formats.len() as u32, formats_off, mods.len() as u32, mods_off] {
            b.extend(v.to_le_bytes());
        }
        for f in formats {
            b.extend(f.to_le_bytes());
        }
        for (mask, m) in mods {
            b.extend(mask.to_le_bytes());
            b.extend(0u32.to_le_bytes()); // offset
            b.extend(0u32.to_le_bytes()); // pad
            b.extend(m.to_le_bytes());
        }
        b
    }

    #[test]
    fn the_plane_modifiers_for_a_format_come_out_of_an_nvidia_shaped_in_formats_blob() {
        let blob = nvidia_in_formats();
        assert_eq!(in_formats_modifiers(&blob, XR24), vec![NV_A, NV_B, NV_C], "XRGB8888: the block-linear layouts, no LINEAR");
        assert_eq!(in_formats_modifiers(&blob, AR24), vec![NV_A, 0]);
        assert!(in_formats_modifiers(&blob, 0x1234_5678).is_empty(), "a format the plane does not take");
        // a truncated or hostile blob is empty, never a panic
        assert!(in_formats_modifiers(&blob[..20], XR24).is_empty());
        assert!(in_formats_modifiers(&[], XR24).is_empty());
        let mut bad = blob.clone();
        bad[16..20].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
        assert!(in_formats_modifiers(&bad, XR24).is_empty());
    }

    #[test]
    fn scan_out_layouts_are_the_egl_list_restricted_to_what_the_plane_takes_in_the_egl_order() {
        let blob = nvidia_in_formats();
        let plane = in_formats_modifiers(&blob, XR24);
        // the EGL driver reports its layouts in its own order, one the plane does not take, and no LINEAR
        let egl = [NV_C, 0x0300_0000_0000_0099, NV_A, NV_B];
        assert_eq!(scanout_candidates(&egl, Some(&plane)), vec![NV_C, NV_A, NV_B], "never a layout the plane did not list");
        // a plane with no IN_FORMATS puts no further limit
        assert_eq!(scanout_candidates(&egl, None), egl.to_vec());
        // nothing in common: nothing to try
        assert!(scanout_candidates(&[0x77], Some(&plane)).is_empty());
    }

    #[test]
    fn a_plane_that_hides_its_atomic_properties_until_the_client_enables_atomic_is_not_ready() {
        // what nvidia-drm lists to a client that has NOT enabled DRM_CLIENT_CAP_ATOMIC: the legacy-visible plane properties only
        let before = |names: &[&str]| -> Vec<Prop> { names.iter().enumerate().map(|(i, n)| Prop { id: 10 + i as u32, name: (*n).into(), value: 0 }).collect() };
        let legacy = before(&["type", "SRC_X", "SRC_Y", "SRC_W", "SRC_H", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H", "IN_FORMATS"]);
        let ids = super::super::plane_ids_from(&legacy);
        assert_eq!((ids.plane_fb_id, ids.plane_crtc_id), (0, 0), "FB_ID and CRTC_ID are atomic-only: not listed before the cap");
        assert!(ids.plane_src_w != 0 && ids.plane_crtc_w != 0);
        // after the cap the same plane also lists FB_ID and CRTC_ID
        let atomic = before(&["type", "FB_ID", "CRTC_ID", "SRC_X", "SRC_Y", "SRC_W", "SRC_H", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H", "IN_FORMATS", "IN_FENCE_FD"]);
        let ids = super::super::plane_ids_from(&atomic);
        assert!(ids.plane_fb_id != 0 && ids.plane_crtc_id != 0 && ids.plane_src_x != 0 && ids.plane_crtc_h != 0);
    }
}
