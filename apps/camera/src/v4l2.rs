//! What the V4L2 driver says about a camera node: whether it captures video (`VIDIOC_QUERYCAP`), which frame sizes it offers
//! (`VIDIOC_ENUM_FMT` then `VIDIOC_ENUM_FRAMESIZES`), and which way it faces (the orientation the platform exposes under
//! `/sys/class/video4linux/videoN/device/orientation`). The ioctl layer is thin; the decisions are plain functions with tests.

use sankasi_camera_mirror::CameraFacing;
use std::os::fd::AsRawFd;
use std::path::Path;

pub const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
pub const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const VIDIOC_QUERYCAP: u64 = 0x8068_5600;
const VIDIOC_ENUM_FMT: u64 = 0xC040_5602;
const VIDIOC_ENUM_FRAMESIZES: u64 = 0xC02C_564A;
const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const FRMSIZE_TYPE_DISCRETE: u32 = 1;

/// A mode worth offering: at least this wide (the odd 160 x 120 thumbnails of old webcams are not choices).
pub const MIN_MODE_WIDTH: u32 = 320;

/// Sizes a stepwise (continuous) range is cut at.
pub const STEPWISE_STOPS: [(u32, u32); 5] = [(640, 360), (640, 480), (1280, 720), (1920, 1080), (3840, 2160)];

/// `v4l2_capability.capabilities` (or `device_caps` when the driver sets `V4L2_CAP_DEVICE_CAPS`): does this node capture video?
pub fn captures_video(capabilities: u32, device_caps: u32) -> bool {
    let caps = if capabilities & V4L2_CAP_DEVICE_CAPS != 0 { device_caps } else { capabilities };
    caps & V4L2_CAP_VIDEO_CAPTURE != 0
}

/// Ask the driver; None when the node cannot be opened or does not answer (not a V4L2 device).
pub fn query_captures_video(device: &Path) -> Option<bool> {
    let f = std::fs::OpenOptions::new().read(true).write(true).open(device).or_else(|_| std::fs::File::open(device)).ok()?;
    let mut cap = [0u8; 104];
    // SAFETY: a valid fd and a 104 byte buffer, the size VIDIOC_QUERYCAP writes (struct v4l2_capability)
    let r = unsafe { libc::ioctl(f.as_raw_fd(), VIDIOC_QUERYCAP as _, cap.as_mut_ptr()) };
    if r < 0 {
        return None;
    }
    let u = |o: usize| u32::from_ne_bytes([cap[o], cap[o + 1], cap[o + 2], cap[o + 3]]);
    Some(captures_video(u(84), u(88)))
}

/// The frame sizes the driver offers, largest first, one of each.
pub fn query_modes(device: &Path) -> Vec<(u32, u32)> {
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(device).or_else(|_| std::fs::File::open(device)) else { return Vec::new() };
    let fd = f.as_raw_fd();
    let mut sizes = Vec::new();
    for fi in 0.. {
        let mut fmt = [0u8; 64];
        fmt[0..4].copy_from_slice(&(fi as u32).to_ne_bytes());
        fmt[4..8].copy_from_slice(&BUF_TYPE_VIDEO_CAPTURE.to_ne_bytes());
        // SAFETY: a valid fd and the 64 byte struct v4l2_fmtdesc
        if unsafe { libc::ioctl(fd, VIDIOC_ENUM_FMT as _, fmt.as_mut_ptr()) } < 0 {
            break;
        }
        let pixel_format = [fmt[44], fmt[45], fmt[46], fmt[47]];
        for si in 0.. {
            let mut fs = [0u8; 44];
            fs[0..4].copy_from_slice(&(si as u32).to_ne_bytes());
            fs[4..8].copy_from_slice(&pixel_format);
            // SAFETY: a valid fd and the 44 byte struct v4l2_frmsizeenum
            if unsafe { libc::ioctl(fd, VIDIOC_ENUM_FRAMESIZES as _, fs.as_mut_ptr()) } < 0 {
                break;
            }
            let u = |o: usize| u32::from_ne_bytes([fs[o], fs[o + 1], fs[o + 2], fs[o + 3]]);
            if u(8) == FRMSIZE_TYPE_DISCRETE {
                sizes.push(Size::Discrete(u(12), u(16)));
                continue;
            }
            // stepwise and continuous: min_w, max_w, step_w, min_h, max_h, step_h
            sizes.push(Size::Range { min: (u(12), u(24)), max: (u(16), u(28)) });
            break;
        }
    }
    modes_from(&sizes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Discrete(u32, u32),
    /// a continuous range: the smallest and largest (w, h)
    Range { min: (u32, u32), max: (u32, u32) },
}

/// The modes to offer for what the driver listed: discrete sizes as they are, a range cut at the usual stops; narrower than
/// `MIN_MODE_WIDTH` dropped; one of each; largest first.
pub fn modes_from(sizes: &[Size]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for s in sizes {
        match *s {
            Size::Discrete(w, h) => out.push((w, h)),
            Size::Range { min, max } => out.extend(STEPWISE_STOPS.iter().copied().filter(|&(w, h)| w >= min.0 && w <= max.0 && h >= min.1 && h <= max.1)),
        }
    }
    out.retain(|&(w, h)| w >= MIN_MODE_WIDTH && h > 0);
    out.sort_by(|a, b| (b.0 as u64 * b.1 as u64).cmp(&(a.0 as u64 * a.1 as u64)).then(b.0.cmp(&a.0)));
    out.dedup();
    out
}

/// Which way a camera faces, from what the platform says (the V4L2 camera-orientation values: 0 front, 1 back, 2 external, or the
/// words). A USB webcam is external and faces the person using it, so everything but "back" is front.
pub fn facing_from(orientation: Option<&str>) -> CameraFacing {
    match orientation.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("1") | Some("back") | Some("rear") => CameraFacing::Rear,
        _ => CameraFacing::Front,
    }
}

/// The facing of `/dev/videoN`.
pub fn device_facing(device: &Path) -> CameraFacing {
    let name = device.file_name().and_then(|n| n.to_str()).unwrap_or("");
    facing_from(std::fs::read_to_string(format!("/sys/class/video4linux/{name}/device/orientation")).ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_captures_video_by_its_device_caps_when_the_driver_sets_them() {
        assert!(captures_video(V4L2_CAP_VIDEO_CAPTURE, 0), "no device caps: the capabilities decide");
        assert!(!captures_video(0x0400_0000, 0), "a metadata node (V4L2_CAP_META_CAPTURE) is not a camera");
        assert!(captures_video(V4L2_CAP_DEVICE_CAPS | V4L2_CAP_VIDEO_CAPTURE, V4L2_CAP_VIDEO_CAPTURE));
        assert!(!captures_video(V4L2_CAP_DEVICE_CAPS | V4L2_CAP_VIDEO_CAPTURE, 0x0400_0000), "the node's own caps win over the card's");
    }

    #[test]
    fn modes_are_unique_largest_first_and_a_range_is_cut_at_the_usual_stops() {
        let m = modes_from(&[Size::Discrete(640, 480), Size::Discrete(1920, 1080), Size::Discrete(1280, 720), Size::Discrete(1920, 1080), Size::Discrete(160, 120)]);
        assert_eq!(m, vec![(1920, 1080), (1280, 720), (640, 480)]);
        let r = modes_from(&[Size::Range { min: (320, 240), max: (1920, 1080) }]);
        assert_eq!(r, vec![(1920, 1080), (1280, 720), (640, 480), (640, 360)]);
        assert!(modes_from(&[]).is_empty());
    }

    #[test]
    fn the_orientation_the_platform_gives_decides_the_facing_and_an_unknown_one_is_the_front() {
        assert_eq!(facing_from(Some("1\n")), CameraFacing::Rear);
        assert_eq!(facing_from(Some("back")), CameraFacing::Rear);
        assert_eq!(facing_from(Some("0")), CameraFacing::Front);
        assert_eq!(facing_from(Some("2")), CameraFacing::Front, "external: a webcam facing its user");
        assert_eq!(facing_from(None), CameraFacing::Front);
    }

    #[test]
    fn a_path_that_is_not_a_video_node_gives_no_answer_and_no_modes() {
        assert_eq!(query_captures_video(Path::new("/dev/null")), None);
        assert!(query_modes(Path::new("/dev/null")).is_empty());
        assert!(query_modes(Path::new("/nonexistent/video9")).is_empty());
    }
}
