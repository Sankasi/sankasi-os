//! BL498: GPU path covers client dmabuf buffers instead of falling back to CPU copies.
//!
//! Headless test that creates a GpuCompositor, adds a window with a linear ARGB8888
//! dmabuf (memfd-backed), renders one frame with zero-copy enabled, and asserts
//! that `zero_copy_draws > 0` — proving the GPU scene drew the imported dmabuf
//! texture directly rather than reading pixels on the CPU path.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use sankasi_compositor::gpu::{GpuCompositor, Target};
use sankasi_compositor::state::{
    ClientBufferPixels, ClientDmabuf, CompositorState, OutputConfig, Rect, WindowId, WindowState,
};
use std::os::fd::FromRawFd;
use std::sync::Arc;

const ARGB8888: u32 = 0x3432_5241;
const MODIFIER_LINEAR: u64 = 0;

fn small_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL498-DMABUF".into(),
        physical_size: (256, 256),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a memfd-backed linear ARGB8888 dmabuf filled with a known pattern.
fn make_dmabuf(w: u32, h: u32) -> ClientDmabuf {
    let fd = unsafe { libc::memfd_create(c"bl498".as_ptr(), libc::MFD_CLOEXEC) };
    assert!(fd >= 0, "memfd_create failed");
    let owned = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
    let size = (w * h * 4) as usize;
    let mut data = Vec::with_capacity(size);
    for y in 0..h {
        for x in 0..w {
            // BGRA layout: B=x, G=y, R=180, A=255
            data.extend_from_slice(&[x as u8, y as u8, 180, 255]);
        }
    }
    use std::io::Write;
    let f = std::fs::File::from(owned.try_clone().unwrap());
    (&f).write_all(&data).unwrap();
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        f.metadata().unwrap().ino()
    };
    #[cfg(not(unix))]
    let inode = 1u64;
    ClientDmabuf {
        fd: owned,
        fourcc: ARGB8888,
        modifier: MODIFIER_LINEAR,
        offset: 0,
        stride: w * 4,
        width: w,
        height: h,
        inode,
    }
}

/// Build a WindowState matching the real struct fields, with a dmabuf and no CPU pixel copy.
fn dmabuf_window(id: u64, dmabuf: ClientDmabuf) -> WindowState {
    let w = dmabuf.width;
    let h = dmabuf.height;
    WindowState {
        id: WindowId(id),
        title: String::new(),
        geometry: Rect { x: 10, y: 10, width: w, height: h },
        focused: false,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 0,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        saved_geometry: None,
        chrome: true,
        app_id: "com.example.bl498".into(),
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        hover_t: None,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        sheet_anchor: None,
        app_opacity: 1.0,
        client_pixels: Some(ClientBufferPixels {
            width: w,
            height: h,
            scale: 1,
            pixels: Vec::new(), // empty: forces GPU to read from dmabuf
        }),
        client_dmabuf: Some(Arc::new(dmabuf)),
        client_seq: 1,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: sankasi_compositor::or10::Protection::default(),
        drag_pointer_origin: None,
        drag_window_origin: None,
        bound: false,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        host_id: None,
        output_id: None,
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: None,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        press_t: None,
        press_ms: 0,
        press_on: false,
        rule_opacity: 1.0,
    }
}

#[test]
fn bl498_gpu_path_draws_client_dmabuf_without_cpu_fallback() {
    std::env::set_var("SANKASI_GPU_ALLOW_SOFTWARE", "1");

    let mut state = small_state();
    sankasi_compositor::gpu::set_zero_copy(true);

    let ctx = match sankasi_compositor::gpu::GlContext::new(None) {
        Ok(c) => c,
        Err(e) => {
            sankasi_compositor::gpu::set_zero_copy(false);
            eprintln!("BL498: no GL context ({e}), skipping");
            return;
        }
    };

    let target = match sankasi_compositor::gpu::OffscreenTarget::new(&ctx.gl, 256, 256) {
        Ok(t) => Target::Offscreen(t),
        Err(e) => {
            sankasi_compositor::gpu::set_zero_copy(false);
            eprintln!("BL498: offscreen target failed ({e}), skipping");
            return;
        }
    };

    // A memfd is not a dmabuf: no EGL implementation imports one, so the test hands over a real dmabuf exported by
    // this GL (EGL_MESA_image_dma_buf_export), as a client would.
    let mut rgba = Vec::with_capacity(64 * 48 * 4);
    for y in 0..48u32 {
        for x in 0..64u32 {
            rgba.extend_from_slice(&[x as u8, y as u8, 180, 255]);
        }
    }
    let dmabuf = match ctx.export_test_dmabuf(64, 48, &rgba) {
        Ok(d) => d,
        Err(e) => {
            sankasi_compositor::gpu::set_zero_copy(false);
            eprintln!("BL498: this GL exports no dmabuf ({e}), skipping");
            return;
        }
    };
    state.windows.insert(WindowId(1), dmabuf_window(1, dmabuf));

    let mut gpu = match GpuCompositor::new(ctx, target, (256, 256), true) {
        Ok(g) => g,
        Err(e) => {
            sankasi_compositor::gpu::set_zero_copy(false);
            eprintln!("BL498: GPU compositor init failed ({e}), skipping");
            return;
        }
    };

    if let Err(e) = gpu.frame(&state, true, 0) {
        sankasi_compositor::gpu::set_zero_copy(false);
        panic!("BL498 FAIL: GPU frame() failed: {e:#}");
    }

    let draws = gpu.zero_copy_draws;
    sankasi_compositor::gpu::set_zero_copy(false);

    assert!(
        draws > 0,
        "BL498 FAIL: zero_copy_draws is {draws}; the GPU path did not draw \
         the client dmabuf buffer. Expected at least 1 draw call using the \
         imported dmabuf texture instead of falling back to CPU composition."
    );
}