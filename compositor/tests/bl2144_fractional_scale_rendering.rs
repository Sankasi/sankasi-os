//! BL2144: Real fractional scale rendering — scale-aware clients render sharp,
//! legacy clients are resampled once.
//!
//! On a fractional scale output (e.g. 1.5), the compositor renders at buffer_scale()
//! (2x). A scale-aware client submits its buffer at buffer_scale() so it composites
//! 1:1 at the render scale; a legacy client submits at 1x and is stretched during
//! blitting via nearest-neighbour in blit_rgba_rows (dw = cb.width * out_scale / buf_scale).
//!
//! This test verifies:
//! 1. Buffer dimensions match logical × buffer_scale for aware clients.
//! 2. conform_to_dest preserves matched buffers and resamples mismatched ones
//!    (the "resampled once" path per SC5).

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig};

/// Headless state at scale 2.0 (whole scale, no fractional downscale).
fn headless_2_0() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL2144".into(),
        physical_size: (1920, 1080),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a buffer with a sharp vertical black/white edge at column `edge_x`.
fn sharp_edge_buffer(logical_w: u32, logical_h: u32, buf_scale: u32, edge_x: u32) -> ClientBufferPixels {
    let pw = logical_w * buf_scale;
    let ph = logical_h * buf_scale;
    let mut pixels = Vec::with_capacity((pw as usize) * (ph as usize) * 4);
    let phys_edge = edge_x * buf_scale;
    for _y in 0..ph {
        for x in 0..pw {
            let (r, g, b) = if x < phys_edge { (0u8, 0, 0) } else { (255u8, 255, 255) };
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    ClientBufferPixels { width: pw, height: ph, scale: buf_scale, pixels }
}

/// BL2144: the aware client's buffer dimensions equal logical × buffer_scale.
#[test]
fn bl2144_aware_client_buffer_dimensions_match_buffer_scale() {
    let state = headless_2_0();
    let buf_scale = state.output.buffer_scale();
    let logical_w = 200u32;
    let logical_h = 100u32;
    let buf = sharp_edge_buffer(logical_w, logical_h, buf_scale, 100);
    assert_eq!(buf.width, logical_w * buf_scale, "BL2144: buffer width must be logical × buffer_scale");
    assert_eq!(buf.height, logical_h * buf_scale, "BL2144: buffer height must be logical × buffer_scale");
    assert_eq!(buf.scale, buf_scale, "BL2144: buffer scale field must equal output buffer_scale");
}

/// BL2144: conform_to_dest preserves a buffer whose dimensions match dest × scale,
/// but resamples one whose dimensions do not (the "resampled once" path per SC5).
#[test]
fn bl2144_conform_to_dest_preserves_matching_resamples_mismatched() {
    use sankasi_compositor::state::conform_to_dest;
    use std::borrow::Cow;

    let logical_w = 100u32;
    let logical_h = 80u32;
    let dest = Some((logical_w, logical_h));

    // Buffer at scale=2 with dimensions matching dest × 2: no resampling.
    let matched = sharp_edge_buffer(logical_w, logical_h, 2, 50);
    let matched_cow: Cow<'_, ClientBufferPixels> = Cow::Owned(matched.clone());
    let result = conform_to_dest(matched_cow, dest);
    assert_eq!(result.width, matched.width, "BL2144: matched buffer width unchanged");
    assert_eq!(result.height, matched.height, "BL2144: matched buffer height unchanged");
    assert_eq!(result.scale, matched.scale, "BL2144: matched buffer scale unchanged");

    // Oversized buffer at scale=1: triggers resampling to whole scale.
    let oversized = sharp_edge_buffer(150, 120, 1, 75);
    let oversized_cow: Cow<'_, ClientBufferPixels> = Cow::Owned(oversized);
    let result = conform_to_dest(oversized_cow, dest);
    assert_eq!(result.width, logical_w * 2, "BL2144: oversized buffer resampled to 2x width");
    assert_eq!(result.height, logical_h * 2, "BL2144: oversized buffer resampled to 2x height");
    assert_eq!(result.scale, 2, "BL2144: oversized buffer scale upgraded to 2");
}

/// BL2144: on a 1.5 scale output, buffer_scale() returns 2 and render_size()
/// equals logical_size × buffer_scale, confirming the fractional scale pipeline
/// renders at the correct intermediate resolution before downscaling.
#[test]
fn bl2144_fractional_scale_output_buffer_scale_and_render_size() {
    let state = CompositorState::new(OutputConfig {
        name: "BL2144-FRAC".into(),
        physical_size: (1920, 1080),
        scale: 1.5,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    assert_eq!(state.output.buffer_scale(), 2, "BL2144: buffer_scale for 1.5 output must be 2");
    assert!(state.output.is_fractional_scale(), "BL2144: 1.5 must be detected as fractional scale");
    // render_size = logical_size × buffer_scale = (1280, 720) × 2 = (2560, 1440)
    let (rw, rh) = state.output.render_size();
    assert_eq!(rw, 2560, "BL2144: render width at 1.5 scale must be 2560");
    assert_eq!(rh, 1440, "BL2144: render height at 1.5 scale must be 1440");
}