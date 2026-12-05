//! BL2292: Real screen capture via wlr-screencopy-v1 protocol.
//!
//! Connects to the Wayland display, binds the screencopy manager global,
//! requests a full-output frame, provides an SHM buffer, and reads back
//! the compositor's composed pixels. The caller receives raw ARGB8888
//! pixel data with correct stride and dimensions for PNG encoding.
//!
//! Falls back to `None` when no Wayland display is available (headless
//! test environments without a running compositor).

use std::io::{self, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager,
};

/// Result of a successful screencopy capture.
#[derive(Debug)]
pub struct CapturedFrame {
    /// Raw ARGB8888 pixel data, row-major, `stride * height` bytes.
    pub pixels: Vec<u8>,
    /// Buffer width in pixels.
    pub width: u32,
    /// Buffer height in pixels.
    pub height: u32,
    /// Row stride in bytes (may include padding beyond `width * 4`).
    pub stride: u32,
}

struct CaptureClient {
    shm: Option<wl_shm::WlShm>,
    output: Option<wl_output::WlOutput>,
    manager: Option<manager::ZwlrScreencopyManagerV1>,
    buffer_file: Option<std::fs::File>,
    ready: bool,
    failed: bool,
    width: u32,
    height: u32,
    stride: u32,
}

impl Default for CaptureClient {
    fn default() -> Self {
        Self {
            shm: None,
            output: None,
            manager: None,
            buffer_file: None,
            ready: false,
            failed: false,
            width: 0,
            height: 0,
            stride: 0,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for CaptureClient {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_shm" => s.shm = Some(registry.bind(name, 1, qh, ())),
                "wl_output" => s.output = Some(registry.bind(name, version.min(4), qh, ())),
                "zwlr_screencopy_manager_v1" => {
                    s.manager = Some(registry.bind(name, version.min(3), qh, ()))
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<frame::ZwlrScreencopyFrameV1, ()> for CaptureClient {
    fn event(
        s: &mut Self,
        proxy: &frame::ZwlrScreencopyFrameV1,
        event: frame::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                if format != wayland_client::WEnum::Value(wl_shm::Format::Argb8888) {
                    log::warn!("BL2292: unsupported screencopy format {:?}", format);
                    s.failed = true;
                    return;
                }
                s.width = width;
                s.height = height;
                s.stride = stride;
                let size = stride as usize * height as usize;
                let mut file = match tempfile::tempfile() {
                    Ok(f) => f,
                    Err(e) => {
                        log::error!("BL2292: failed to create SHM buffer: {}", e);
                        s.failed = true;
                        return;
                    }
                };
                if let Err(e) = file.write_all(&vec![0u8; size]) {
                    log::error!("BL2292: failed to allocate SHM buffer: {}", e);
                    s.failed = true;
                    return;
                }
                let pool = s
                    .shm
                    .as_ref()
                    .unwrap()
                    .create_pool(file.as_fd(), size as i32, qh, ());
                let buffer = pool.create_buffer(
                    0,
                    width as i32,
                    height as i32,
                    stride as i32,
                    wl_shm::Format::Argb8888,
                    qh,
                    (),
                );
                proxy.copy(&buffer);
                s.buffer_file = Some(file);
            }
            frame::Event::Ready { .. } => s.ready = true,
            frame::Event::Failed => s.failed = true,
            _ => {}
        }
    }
}

delegate_noop!(CaptureClient: ignore wl_shm::WlShm);
delegate_noop!(CaptureClient: ignore wl_shm_pool::WlShmPool);
delegate_noop!(CaptureClient: ignore wl_buffer::WlBuffer);
delegate_noop!(CaptureClient: ignore wl_output::WlOutput);
delegate_noop!(CaptureClient: ignore manager::ZwlrScreencopyManagerV1);

/// Capture a full-screen frame via wlr-screencopy-v1.
///
/// Returns `None` if no Wayland display is available or if the compositor
/// does not advertise the screencopy global. Returns `Err` if the capture
/// was denied or failed.
pub fn capture_fullscreen() -> Result<Option<CapturedFrame>, io::Error> {
    let socket = match std::env::var("WAYLAND_DISPLAY") {
        Ok(name) => {
            let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
                .unwrap_or_else(|_| "/run/user/1000".to_string());
            let path = std::path::PathBuf::from(runtime_dir).join(&name);
            match UnixStream::connect(&path) {
                Ok(s) => s,
                Err(_) => return Ok(None),
            }
        }
        Err(_) => return Ok(None),
    };

    let connection = Connection::from_socket(socket)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let mut queue: EventQueue<CaptureClient> = connection.new_event_queue();
    let qh = queue.handle();
    connection.display().get_registry(&qh, ());

    let mut client = CaptureClient::default();
    queue
        .roundtrip(&mut client)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let manager = match client.manager.take() {
        Some(m) => m,
        None => return Ok(None),
    };
    let output = match client.output.take() {
        Some(o) => o,
        None => {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no wl_output advertised",
            ))
        }
    };

    // Request full output capture (overlay_cursor = 0).
    let _frame = manager.capture_output(0, &output, &qh, ());

    // Drive the event loop until ready or failed.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !client.ready && !client.failed && std::time::Instant::now() < deadline {
        queue
            .roundtrip(&mut client)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    }

    if client.failed {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "screencopy capture denied or failed",
        ));
    }
    if !client.ready {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "screencopy capture timed out",
        ));
    }

    // Read the captured pixels from the SHM buffer.
    let file = client.buffer_file.ok_or_else(|| {
        io::Error::new(io::ErrorKind::Other, "no buffer file after ready")
    })?;
    let size = client.stride as usize * client.height as usize;
    let mut pixels = vec![0u8; size];
    use std::os::unix::fs::FileExt;
    file.read_exact_at(&mut pixels, 0)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    Ok(Some(CapturedFrame {
        pixels,
        width: client.width,
        height: client.height,
        stride: client.stride,
    }))
}

/// Convert ARGB8888 pixels (with stride) to tightly-packed RGBA8888 for PNG encoding.
///
/// Screencopy delivers ARGB8888 where each pixel is `[B, G, R, A]` in little-endian.
/// PNG expects RGBA8888 where each pixel is `[R, G, B, A]`. This function also
/// removes any stride padding so the output is exactly `width * height * 4` bytes.
pub fn argb_to_rgba(argb: &[u8], width: u32, height: u32, stride: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let row_start = y * stride as usize;
        for x in 0..width as usize {
            let offset = row_start + x * 4;
            if offset + 3 < argb.len() {
                let b = argb[offset];
                let g = argb[offset + 1];
                let r = argb[offset + 2];
                let a = argb[offset + 3];
                rgba.push(r);
                rgba.push(g);
                rgba.push(b);
                rgba.push(a);
            }
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2292_argb_to_rgba_converts_pixel_order_and_removes_stride_padding() {
        // 2×1 image with stride=12 (2 pixels × 4 bytes + 4 bytes padding)
        // Pixel 0: ARGB = [0x11, 0x22, 0x33, 0xFF] → BGRA LE → RGBA = [0x33, 0x22, 0x11, 0xFF]
        // Pixel 1: ARGB = [0xAA, 0xBB, 0xCC, 0x80] → BGRA LE → RGBA = [0xCC, 0xBB, 0xAA, 0x80]
        let argb = vec![
            0x11, 0x22, 0x33, 0xFF, // pixel 0
            0xAA, 0xBB, 0xCC, 0x80, // pixel 1
            0x00, 0x00, 0x00, 0x00, // stride padding
        ];
        let rgba = argb_to_rgba(&argb, 2, 1, 12);
        assert_eq!(rgba.len(), 8, "output must be width*height*4");
        assert_eq!(&rgba[0..4], &[0x33, 0x22, 0x11, 0xFF], "pixel 0 RGBA");
        assert_eq!(&rgba[4..8], &[0xCC, 0xBB, 0xAA, 0x80], "pixel 1 RGBA");
    }

    #[test]
    fn bl2292_argb_to_rgba_handles_multi_row_with_stride() {
        // 1×2 image with stride=8 (1 pixel × 4 bytes + 4 bytes padding per row)
        let argb = vec![
            0x00, 0x00, 0xFF, 0xFF, // row 0: blue pixel
            0x00, 0x00, 0x00, 0x00, // padding
            0x00, 0xFF, 0x00, 0xFF, // row 1: green pixel
            0x00, 0x00, 0x00, 0x00, // padding
        ];
        let rgba = argb_to_rgba(&argb, 1, 2, 8);
        assert_eq!(rgba.len(), 8);
        assert_eq!(&rgba[0..4], &[0xFF, 0x00, 0x00, 0xFF], "row 0: red in RGBA");
        assert_eq!(&rgba[4..8], &[0x00, 0xFF, 0x00, 0xFF], "row 1: green in RGBA");
    }

    #[test]
    fn bl2292_capture_fullscreen_returns_none_without_wayland_display() {
        // In headless test environments, WAYLAND_DISPLAY is typically unset.
        std::env::remove_var("WAYLAND_DISPLAY");
        let result = capture_fullscreen();
        assert!(
            result.is_ok(),
            "must not error when display is unavailable"
        );
        assert!(
            result.unwrap().is_none(),
            "must return None without a Wayland display"
        );
    }
}