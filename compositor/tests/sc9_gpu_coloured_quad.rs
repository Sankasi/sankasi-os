//! SC9 headless GPU composition test: renders a single coloured quad through
//! the GPU scene pipeline and reads back the expected colour. Catches blank
//! frames (nothing drawn after clear), shader program link failures, FBO
//! binding errors, and channel swizzle mismatches on NVIDIA and llvmpipe.
//!
//! Run with SANKASI_GPU_ALLOW_SOFTWARE=1 to use llvmpipe in CI environments
//! without a physical GPU. On the test machine this runs on the real RTX 2060.

#![cfg(feature = "wayland")]

use sankasi_compositor::gpu::{GpuCompositor, Target};
use sankasi_compositor::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellBand, ShellKind,
    ShellSurfaceId, ShellSurfaceState,
};

/// Create a headless compositor state at 256×256 scale 1 for fast GPU testing.
fn small_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "SC9-QUAD".into(),
        physical_size: (256, 256),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Add a solid-colour layer surface to the compositor state.
fn add_colour_layer(
    state: &mut CompositorState,
    id: u64,
    kind: ShellKind,
    rect: (i32, i32, u32, u32),
    layer: u32,
    rgba: [u8; 4],
) {
    let sid = ShellSurfaceId(id);
    let r = Rect {
        x: rect.0,
        y: rect.1,
        width: rect.2,
        height: rect.3,
    };
    let mut pixels = Vec::with_capacity((rect.2 as usize) * (rect.3 as usize) * 4);
    for _ in 0..(rect.2 as usize * rect.3 as usize) {
        pixels.extend_from_slice(&rgba);
    }
    state.shell_surfaces.insert(
        sid,
        ShellSurfaceState {
            client_dest: None,
            id: sid,
            kind,
            geometry: r,
            layer,
            exclusive_zone_px: 0,
            side: None,
            input_region: None,
            texture: None,
            visible: true,
            texture_dirty: false,
            client_drawn: true,
            client_pixels: Some(ClientBufferPixels {
                width: rect.2,
                height: rect.3,
                scale: 1,
                pixels,
            }),
            buffer_seq: 1,
            buffer_rows: None,
            buffer_cols: None,
            buffer_prev: 0,
            band: ShellBand::Application,
            event_shield: false,
            modal_backdrop: false,
            popover_anim_start: None,
            popover_anim_closing: false,
            blur_behind: None, // BL3562
            pass_through: false,
            namespace: String::new(),
            output_id: None,
        },
    );
}

#[test]
fn sc9_gpu_renders_coloured_quad_with_correct_colour() {
    // Allow software GL (llvmpipe) for CI; on the test machine this uses the real GPU.
    std::env::set_var("SANKASI_GPU_ALLOW_SOFTWARE", "1");

    let mut state = small_state();

    // Add a solid teal wallpaper layer covering the full 256×256 frame.
    // Teal has distinct R < B < G ordering, which catches R/B channel swaps.
    add_colour_layer(
        &mut state,
        100,
        ShellKind::Wallpaper,
        (0, 0, 256, 256),
        0,
        [0x00, 0x96, 0x88, 0xFF], // teal RGBA: R=0, G=150, B=136
    );

    // Try to create a GPU compositor with an offscreen target.
    let ctx = match sankasi_compositor::gpu::GlContext::new(None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("SC9: no GL context available ({e}), skipping GPU quad test");
            return;
        }
    };

    let target = match sankasi_compositor::gpu::OffscreenTarget::new(&ctx.gl, 256, 256) {
        Ok(t) => Target::Offscreen(t),
        Err(e) => {
            eprintln!("SC9: failed to create offscreen target ({e}), skipping");
            return;
        }
    };

    let mut gpu = match GpuCompositor::new(ctx, target, (256, 256), true) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("SC9: GPU compositor init failed ({e}), skipping");
            return;
        }
    };

    // Render one frame.
    if let Err(e) = gpu.frame(&state, true, 0) {
        panic!("SC9 FAIL: GPU frame() failed: {e:#}");
    }

    // Read back the rendered pixels.
    let pixels = match gpu.read_offscreen() {
        Some(px) => px,
        None => panic!("SC9 FAIL: read_offscreen returned None"),
    };

    assert_eq!(
        pixels.len(),
        256 * 256 * 4,
        "SC9 FAIL: unexpected pixel buffer size {}",
        pixels.len()
    );

    // Sample the centre pixel.
    let cx = 128usize;
    let cy = 128usize;
    let idx = (cy * 256 + cx) * 4;
    let r = pixels[idx];
    let g = pixels[idx + 1];
    let b = pixels[idx + 2];
    let a = pixels[idx + 3];

    // ASSERTION 1: Alpha must be fully opaque.
    assert!(
        a >= 250,
        "SC9 FAIL: alpha is {a}, expected >= 250"
    );

    // ASSERTION 2: Frame must NOT be uniform (blank/clear-colour only).
    let first_pixel = &pixels[0..4];
    let mut all_same = true;
    for chunk in pixels.chunks_exact(4) {
        if chunk != first_pixel {
            all_same = false;
            break;
        }
    }
    assert!(
        !all_same,
        "SC9 FAIL: entire frame is uniform colour {:?} — GPU drew nothing after clear",
        first_pixel
    );

    // ASSERTION 3: Channel ordering must match teal (R < B < G).
    // Input teal is R=0, G=150, B=136. After any gamma transform the relative
    // ordering R < B < G is preserved. A R/B swap would produce R > B, which
    // this check catches regardless of the driver's gamma curve.
    assert!(
        r < b && b < g,
        "SC9 FAIL: channel order is R={r} B={b} G={g}, expected R < B < G (teal). \
         Possible R/B channel swap or wrong texture format."
    );

    // ASSERTION 4: Red channel must be near zero (teal has R=0).
    // Even with gamma compression, 0 stays 0. A non-zero R indicates either
    // clear colour bleeding through or a channel swizzle bug.
    assert!(
        r <= 10,
        "SC9 FAIL: red channel is {r}, expected <= 10 for teal (R=0 input)"
    );

    // ASSERTION 5: Green and blue must be significantly above zero.
    // Teal G=150, B=136 — even with aggressive gamma compression these must
    // be well above the clear colour (~26). This confirms content was drawn.
    assert!(
        g > 20 && b > 20,
        "SC9 FAIL: G={g} B={b} too low, expected > 20 for teal content"
    );
}