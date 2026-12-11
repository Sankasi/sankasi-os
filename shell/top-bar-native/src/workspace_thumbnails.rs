//! Workspace thumbnail transport and pixels shared by the real bar and its wire tests.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::{
    io::{self, BufRead, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

// BL4507: must match compositor/src/workspace_thumbnails.rs WIDTH/HEIGHT so the
// transport frame size stays consistent across the socket protocol.
// BL5031: match the compositor frame (BL4507 raised the source to 192x108, a
// 16:9 aspect that stays sharp at @2x); the bar decoder splits frames by these.
pub const WIDTH: u32 = 192;
pub const HEIGHT: u32 = 108;
pub const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
pub const MAX_FRAMES: usize = 128;
const RESPONSE_LIMIT: usize = (MAX_FRAMES * FRAME_BYTES).div_ceil(3) * 4 + 64;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(150);
// The compositor queues pixels for its main thread and waits up to 750 ms.
// Keep the existing one-second I/O allowance while bounding connection setup.
const IO_TIMEOUT: Duration = Duration::from_secs(1);
pub type Frames = Vec<Vec<u8>>;

/// Strict bounded RFC4648 response decoding; unsupported/pending/error replies
/// leave the existing numbered tiles available.
pub fn decode(line: &str) -> Option<Frames> {
    let mut parts = line.trim_end_matches(['\r', '\n']).splitn(3, ' ');
    if parts.next()? != "ok" {
        return None;
    }
    let n: usize = parts.next()?.parse().ok()?;
    if n == 0 || n > MAX_FRAMES {
        return None;
    }
    let encoded = parts.next()?.as_bytes();
    let expected = n * FRAME_BYTES;
    if encoded.len() != expected.div_ceil(3) * 4 {
        return None;
    }
    let value = |c| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut bytes = Vec::with_capacity(expected);
    for (index, q) in encoded.chunks_exact(4).enumerate() {
        let (a, b) = (value(q[0])?, value(q[1])?);
        bytes.push((a << 2) | (b >> 4));
        if q[2] == b'=' {
            if q[3] != b'=' || b & 15 != 0 || (index + 1) * 4 != encoded.len() {
                return None;
            }
        } else {
            let c = value(q[2])?;
            bytes.push((b << 4) | (c >> 2));
            if q[3] == b'=' {
                if c & 3 != 0 || (index + 1) * 4 != encoded.len() {
                    return None;
                }
            } else {
                bytes.push((c << 6) | value(q[3])?);
            }
        }
    }
    if bytes.len() != expected {
        return None;
    }
    Some(
        bytes
            .chunks_exact(FRAME_BYTES)
            .map(<[u8]>::to_vec)
            .collect(),
    )
}

pub fn query_stream(mut stream: UnixStream, output: Option<usize>) -> io::Result<Frames> {
    let request = output.map_or_else(
        || "ws-thumbs\n".into(),
        |slot| format!("ws-thumbs {slot}\n"),
    );
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    io::BufReader::new(stream.take(RESPONSE_LIMIT as u64 + 1)).read_until(b'\n', &mut answer)?;
    if answer.len() > RESPONSE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized thumbnail response",
        ));
    }
    std::str::from_utf8(&answer)
        .ok()
        .and_then(decode)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "thumbnail response unavailable"))
}

fn connect(path: &Path) -> io::Result<UnixStream> {
    // A full Unix listen backlog can block connect before stream timeouts apply.
    let raw = unsafe {
        libc::socket(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            0,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    address.sun_family = libc::AF_UNIX as _;
    let bytes = path.as_os_str().as_bytes();
    if bytes.contains(&0) || bytes.len() >= address.sun_path.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid socket path",
        ));
    }
    for (dst, src) in address.sun_path.iter_mut().zip(bytes) {
        *dst = *src as _;
    }
    let length =
        (std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
    let result = unsafe {
        libc::connect(
            fd.as_raw_fd(),
            &address as *const _ as *const libc::sockaddr,
            length,
        )
    };
    if result < 0 {
        let error = io::Error::last_os_error();
        if !matches!(error.raw_os_error(), Some(libc::EINPROGRESS | libc::EAGAIN)) {
            return Err(error);
        }
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "thumbnail connection timed out",
                ));
            }
            let mut poll = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut poll, 1, remaining.as_millis().max(1) as i32) };
            if ready < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if ready < 0 {
                return Err(io::Error::last_os_error());
            }
            if ready == 0 {
                continue;
            }
            let mut error: libc::c_int = 0;
            let mut len = std::mem::size_of_val(&error) as libc::socklen_t;
            if unsafe {
                libc::getsockopt(
                    fd.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_ERROR,
                    &mut error as *mut _ as *mut _,
                    &mut len,
                )
            } < 0
            {
                return Err(io::Error::last_os_error());
            }
            if error != 0 {
                return Err(io::Error::from_raw_os_error(error));
            }
            break;
        }
    }
    let stream = UnixStream::from(fd);
    stream.set_nonblocking(false)?;
    Ok(stream)
}

pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join("sankasi/launch.sock"))
}

/// Called inside the chooser's existing asynchronous worker.
pub fn query_at(path: &Path, output: Option<usize>) -> io::Result<Frames> {
    query_stream(connect(path)?, output)
}

/// Blend straight RGBA thumbnails into the bar's premultiplied RGBA pixmap,
/// clipping to its rounded selection interior as well as its actual bounds.
pub fn blit(
    dst: &mut [u8],
    size: (u32, u32),
    rect: (f32, f32, f32, f32),
    source: &[u8],
    scale: f32,
) -> bool {
    if source.len() != FRAME_BYTES
        || Some(dst.len())
            != (size.0 as usize)
                .checked_mul(size.1 as usize)
                .and_then(|n| n.checked_mul(4))
        || !scale.is_finite()
        || scale <= 0.0
    {
        return false;
    }
    let (x, y, w, h) = rect;
    if ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return false;
    }
    let (box_w, box_h) = ((w * scale).round() as u32, (h * scale).round() as u32);
    if box_w == 0 || box_h == 0 {
        return false;
    }
    let fit = (box_w as f64 / WIDTH as f64).min(box_h as f64 / HEIGHT as f64);
    let (pw, ph) = (
        ((WIDTH as f64 * fit).round() as u32).clamp(1, box_w),
        ((HEIGHT as f64 * fit).round() as u32).clamp(1, box_h),
    );
    let (left, top) = ((x * scale).round(), (y * scale).round());
    if !left.is_finite() || !top.is_finite() {
        return false;
    }
    if left >= size.0 as f32
        || top >= size.1 as f32
        || left + box_w as f32 <= 0.0
        || top + box_h as f32 <= 0.0
    {
        return true;
    }
    let (ox, oy) = (
        left as i64 + (box_w - pw) as i64 / 2,
        top as i64 + (box_h - ph) as i64 / 2,
    );
    let radius = (4.0 * scale).min(pw.min(ph) as f32 / 2.0);
    for py in oy.max(0)..(oy + ph as i64).min(size.1 as i64) {
        let dy = (py - oy) as u64;
        for px in ox.max(0)..(ox + pw as i64).min(size.0 as i64) {
            let dx = (px - ox) as u64;
            let qx = (dx as f32 + 0.5 - pw as f32 / 2.0).abs() - (pw as f32 / 2.0 - radius);
            let qy = (dy as f32 + 0.5 - ph as f32 / 2.0).abs() - (ph as f32 / 2.0 - radius);
            let distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            let (sx, sy) = (
                (dx * WIDTH as u64 / pw as u64) as u32,
                (dy * HEIGHT as u64 / ph as u64) as u32,
            );
            let si = ((sy * WIDTH + sx) * 4) as usize;
            let di = (py as usize * size.0 as usize + px as usize) * 4;
            let a = source[si + 3] as f32 / 255.0 * coverage;
            for channel in 0..3 {
                dst[di + channel] = (source[si + channel] as f32 * a
                    + dst[di + channel] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            dst[di + 3] = (a * 255.0 + dst[di + 3] as f32 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn zero_answer() -> String {
        format!("ok 1 {}\n", "AAAA".repeat(FRAME_BYTES / 3))
    }
    fn white_answer() -> String {
        format!("ok 1 {}\n", "////".repeat(FRAME_BYTES / 3))
    }
    #[test]
    fn bl548_real_decoder_rejects_noncanonical_and_oversized_payloads() {
        assert_eq!(decode(&zero_answer()).unwrap(), vec![vec![0; FRAME_BYTES]]);
        assert_eq!(
            decode(&white_answer()).unwrap(),
            vec![vec![255; FRAME_BYTES]]
        );
        assert!(
            decode(&{let mut b = zero_answer(); b.truncate(b.len()-1); b.push_str("AB==\n"); b}).is_none(),
            "unused base64 bits must be canonical"
        );
        assert!(decode(&zero_answer().replace("\n", "=\n")).is_none());
        assert!(decode(&format!("{}garbage", zero_answer().trim())).is_none());
        assert!(decode("ok 129 A").is_none());
        assert!(decode("pending").is_none());
    }
    #[test]
    fn bl548_thumbnail_blending_is_premultiplied_rounded_and_aspect_preserving() {
        let half = [255, 0, 0, 128].repeat((WIDTH * HEIGHT) as usize);
        let mut image = vec![0; FRAME_BYTES];
        assert!(blit(
            &mut image,
            (WIDTH, HEIGHT),
            (0.0, 0.0, WIDTH as f32, HEIGHT as f32),
            &half,
            1.0
        ));
        let i = (54 * WIDTH as usize + 96) * 4;
        assert_eq!(&image[i..i + 4], &[128, 0, 0, 128]);
        assert_eq!(
            &image[..4],
            &[0, 0, 0, 0],
            "the nested selection corner remains clipped"
        );
        assert!(image
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
        let solid = [255, 0, 0, 255].repeat((WIDTH * HEIGHT) as usize);
        let mut narrow = vec![0; 60 * HEIGHT as usize * 4];
        assert!(blit(
            &mut narrow,
            (60, HEIGHT),
            (0.0, 0.0, 60.0, HEIGHT as f32),
            &solid,
            1.0
        ));
        assert_eq!(
            &narrow[(54 * 60 + 30) * 4..(54 * 60 + 30) * 4 + 4],
            &[255, 0, 0, 255]
        );
        assert_eq!(
            &narrow[(2 * 60 + 30) * 4..(2 * 60 + 30) * 4 + 4],
            &[0, 0, 0, 0],
            "narrow tiles letterbox instead of stretching the workspace"
        );
        assert!(!blit(
            &mut narrow,
            (60, HEIGHT),
            (0.0, 0.0, 60.0, HEIGHT as f32),
            &[],
            1.0
        ));
        assert!(
            blit(&mut narrow, (60, HEIGHT), (1e30, 1e30, 1e30, 1e30), &solid, 1.0),
            "offscreen clipping must remain bounded"
        );
    }
    #[test]
    fn bl548_full_listen_backlog_cannot_block_the_thumbnail_worker() {
        use std::os::unix::net::UnixListener;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("launch.sock");
        let listener = UnixListener::bind(&path).unwrap();
        // Linux permits one queued connection with backlog zero. Fill it and
        // leave it unaccepted: blocking connect would never reach I/O timeouts.
        assert_eq!(unsafe { libc::listen(listener.as_raw_fd(), 0) }, 0);
        let _queued = UnixStream::connect(&path).unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let start = Instant::now();
            send.send((query_at(&path, Some(0)).is_err(), start.elapsed()))
                .unwrap();
        });
        let (failed, elapsed) = receive
            .recv_timeout(Duration::from_secs(2))
            .expect("thumbnail connect remained blocked behind a full listen backlog");
        worker.join().unwrap();
        assert!(failed);
        assert!(elapsed < Duration::from_secs(1));
    }

    #[test]
    fn bl548_silent_socket_has_a_real_io_deadline() {
        let (client, _silent) = UnixStream::pair().unwrap();
        let start = Instant::now();
        assert!(query_stream(client, Some(0)).is_err());
        assert!(
            start.elapsed() < IO_TIMEOUT + Duration::from_secs(1),
            "a wedged compositor cannot hold a thumbnail worker indefinitely"
        );
    }
}
