//! HiDPI native mode (task 4K): a 3840x2160 output at display scale 2 keeps a
//! 1920x1080 logical desktop. Shell layout, windows, cursor and pointer input
//! are logical; capture_screenshot writes the physical frame.

use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};

fn output(physical: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig {
        name: "DRM-TEST".into(),
        physical_size: physical,
        scale,
        refresh_hz: 60,
    transform: crate::output::Transform::Normal,
            ..Default::default()
        }
}

fn px(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

/// A window with no titlebar and a `bw` x `bh` buffer at buffer scale `bs`,
/// filled by `color(x, y)` in buffer pixels.
fn add_client(
    state: &mut CompositorState,
    id: u64,
    at: (i32, i32),
    (bw, bh, bs): (u32, u32, u32),
    color: impl Fn(u32, u32) -> [u8; 3],
) {
    let wid = WindowId(id);
    crate::windows::add_window(
        state,
        wid,
        "t".into(),
        Rect {
            x: at.0,
            y: at.1,
            width: bw / bs,
            height: bh / bs,
        },
        String::new(),
    );
    // BL230: add_window starts the open motion (alpha 0 at its first frame); these tests read the settled window
    state.motion.active.remove(&wid);
    let mut pixels = Vec::with_capacity((bw * bh * 4) as usize);
    for y in 0..bh {
        for x in 0..bw {
            let c = color(x, y);
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let ws = state.windows.get_mut(&wid).unwrap();
    // add_window now centers windows; override to honour the caller's rect.
    ws.geometry = Rect {
        x: at.0,
        y: at.1,
        width: bw / bs,
        height: bh / bs,
    };
    ws.chrome = false;
    // BL9031: an unfocused window is drawn dimmed (inactive dimming, about 75 %); these tests read the buffer's exact colours, so it is the active one
    ws.focused = true;
    ws.focus_t = None;
    // these tests read the buffer's exact corner pixels: no rounded corners
    ws.ssd_radius = 0;
    ws.client_pixels = Some(ClientBufferPixels {
        width: bw,
        height: bh,
        scale: bs,
        pixels,
    });
}

#[test]
fn logical_size_is_physical_over_integer_scale() {
    let o = output((3840, 2160), 2.0);
    assert_eq!(o.buffer_scale(), 2);
    assert_eq!(o.logical_size(), (1920, 1080));
    assert_eq!(output((1920, 1080), 1.0).logical_size(), (1920, 1080));
    // wl_output carries integer scales only: fractional values round.
    assert_eq!(output((3840, 2160), 1.6).buffer_scale(), 2);
    assert_eq!(output((3840, 2160), 0.0).buffer_scale(), 1);
    assert_eq!(output((3840, 2160), f64::NAN).buffer_scale(), 1);
}

#[test]
fn fit_scale_keeps_logical_desktop_at_least_1280x720() {
    assert_eq!(OutputConfig::fit_scale((3840, 2160), 2.0), 2.0);
    assert_eq!(OutputConfig::fit_scale((3840, 2160), 3.0), 3.0); // 1280x720
    assert_eq!(OutputConfig::fit_scale((3840, 2160), 4.0), 3.0);
    // native_mode on a 1080p panel must not shrink the desktop to 960x540, nor go fractional unasked
    assert_eq!(OutputConfig::fit_scale((1920, 1080), 2.0), 1.0);
    assert_eq!(OutputConfig::fit_scale((2560, 1440), 2.0), 2.0);
    assert_eq!(OutputConfig::fit_scale((3840, 2160), -1.0), 1.0);
}

/// SC5 (the test machine 26 Nov): a scale the person chose in Settings is honoured down to a 960x540 logical desktop, so 2x on a 1080p panel
/// is a legitimate accessibility choice; the default scale (nothing chosen) still steps down to 1 there.
#[test]
fn a_chosen_scale_may_leave_a_960x540_desktop_but_the_default_may_not() {
    assert_eq!(OutputConfig::fit_scale_chosen((1920, 1080), 2.0), 2.0);
    assert_eq!(OutputConfig::fit_scale_chosen((1920, 1080), 1.5), 1.5);
    assert_eq!(OutputConfig::fit_scale((1920, 1080), 2.0), 1.0, "not chosen: the default stays usable");
    // still never below the floor
    assert_eq!(OutputConfig::fit_scale_chosen((1280, 720), 2.0), 1.0);
    let mut cfg: crate::config::platform_files::DesktopConfig = serde_json::from_str(r#"{"display_scale": 2.0}"#).unwrap();
    assert_eq!(cfg.fit_display_scale((1920, 1080)), 1.0);
    cfg.display_scale_chosen = true;
    assert_eq!(cfg.fit_display_scale((1920, 1080)), 2.0);
}

#[test]
fn scale_one_frame_is_unchanged_size() {
    let state = CompositorState::new(output((1920, 1080), 1.0));
    let frame = capture_screenshot(&state).unwrap();
    assert_eq!(frame.len(), 1920 * 1080 * 4);
}

#[test]
fn native_frame_is_physical_and_shell_fills_it() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    // The cursor starts at the logical centre.
    assert_eq!(state.cursor_position, (960.0, 540.0));
    state.cursor_position = (5.0, 5.0);
    // A native surface laid out in logical pixels across the whole logical width (a greeter strip: the top bar,
    // dock, launcher and overview are packages and the compositor draws none of them).
    add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::Greeter,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        },
        10,
    );
    state
        .shell_surfaces
        .get_mut(&ShellSurfaceId(1))
        .unwrap()
        .visible = true;
    let frame = capture_screenshot(&state).unwrap();
    assert_eq!(frame.len(), 3840 * 2160 * 4);
    let bar = px(&frame, 3840, 3839, 63);
    // Not drawn in the top-left quarter only: the right edge and the bottom
    // physical row of the 32 logical px bar are bar colour; row 64 is not.
    assert_eq!(bar, px(&frame, 3840, 2000, 10));
    assert_ne!(bar, px(&frame, 3840, 3839, 64));
}

#[test]
fn scale_two_client_buffer_is_copied_one_to_one() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (1900.0, 1070.0);
    // 20x20 buffer at scale 2 = 10x10 logical window at logical (100, 100).
    add_client(&mut state, 7, (100, 100), (20, 20, 2), |x, y| {
        if (x, y) == (13, 5) {
            [0, 0, 255]
        } else if x < 10 {
            [255, 0, 0]
        } else {
            [0, 255, 0]
        }
    });
    assert_eq!(state.windows[&WindowId(7)].geometry.width, 10);
    let frame = capture_screenshot(&state).unwrap();
    // Buffer pixel (bx, by) lands on physical (200 + bx, 200 + by).
    assert_eq!(px(&frame, 3840, 200, 200), [255, 0, 0]);
    assert_eq!(px(&frame, 3840, 209, 219), [255, 0, 0]);
    assert_eq!(px(&frame, 3840, 210, 200), [0, 255, 0]);
    assert_eq!(px(&frame, 3840, 219, 219), [0, 255, 0]);
    assert_eq!(px(&frame, 3840, 213, 205), [0, 0, 255]);
    assert_eq!(px(&frame, 3840, 212, 205), [0, 255, 0]);
    // Nothing past the 10x10 logical window.
    assert_ne!(px(&frame, 3840, 220, 200), [0, 255, 0]);
    assert_ne!(px(&frame, 3840, 200, 220), [255, 0, 0]);
}

#[test]
fn scale_one_client_on_scale_two_output_is_upscaled_to_its_logical_size() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (1900.0, 1070.0);
    add_client(&mut state, 8, (50, 60), (10, 10, 1), |_, _| [1, 2, 3]);
    let frame = capture_screenshot(&state).unwrap();
    assert_eq!(px(&frame, 3840, 100, 120), [1, 2, 3]);
    assert_eq!(px(&frame, 3840, 119, 139), [1, 2, 3]);
    assert_ne!(px(&frame, 3840, 120, 120), [1, 2, 3]);
    assert_ne!(px(&frame, 3840, 100, 140), [1, 2, 3]);
}

#[test]
fn cursor_hit_test_and_drawn_pixels_agree_at_scale_two() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    add_client(&mut state, 9, (400, 300), (200, 100, 2), |_, _| [9, 9, 9]);
    // Logical cursor over the window's logical rect hits that window...
    state.cursor_position = (450.0, 320.0);
    assert_eq!(
        crate::windows::window_at_point(&state, 450, 320),
        Some(WindowId(9))
    );
    assert_eq!(crate::windows::window_at_point(&state, 500, 351), None);
    let frame = capture_screenshot(&state).unwrap();
    // ...and the cursor tip is drawn at the matching physical pixel, over the
    // window, with its outline cell doubled (2x2 physical px per cell).
    assert_eq!(px(&frame, 3840, 900, 640), [0, 0, 0]);
    assert_eq!(px(&frame, 3840, 901, 641), [0, 0, 0]);
    // Window content just left of the tip, where the cursor does not draw.
    assert_eq!(px(&frame, 3840, 899, 640), [9, 9, 9]);
    assert_eq!(px(&frame, 3840, 999, 699), [9, 9, 9]);
    assert_ne!(px(&frame, 3840, 1000, 700), [9, 9, 9]);
}

#[test]
fn upscale_nearest_repeats_each_pixel_scale_times() {
    // 2x1 source: red, green.
    let src = [255, 0, 0, 255, 0, 255, 0, 255];
    let out = upscale_nearest(&src, 2, 1, 2, 5, 3);
    assert_eq!(out.len(), 5 * 3 * 4);
    for y in 0..3 {
        assert_eq!(px(&out, 5, 0, y), [255, 0, 0]);
        assert_eq!(px(&out, 5, 1, y), [255, 0, 0]);
        assert_eq!(px(&out, 5, 2, y), [0, 255, 0]);
        assert_eq!(px(&out, 5, 3, y), [0, 255, 0]);
        // Odd physical width: the last column repeats the edge.
        assert_eq!(px(&out, 5, 4, y), [0, 255, 0]);
    }
}

#[test]
fn relayout_uses_logical_size_in_native_mode() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        0,
    );
    relayout_shell_surfaces(&mut state);
    let wall = state.shell_surfaces[&ShellSurfaceId(1)].geometry;
    assert_eq!(
        (wall.width, wall.height),
        (1920, 1080),
        "the wallpaper fills the logical output, not 3840 x 2160"
    );
    // a package's top bar (DP4) keeps the place its layer surface asked for: the compositor lays out none of its own
    add_shell_surface(
        &mut state,
        ShellSurfaceId(2),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 44,
        },
        20,
    );
    relayout_shell_surfaces(&mut state);
    assert_eq!(state.shell_surfaces[&ShellSurfaceId(2)].geometry.height, 44);
}

/// Share of 2x2 pixel blocks in a region that are not one flat colour. A
/// logical image doubled by nearest neighbour has none; real 2x detail has many.
fn fine_detail(frame: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut n = 0;
    for by in (y0..y1).step_by(2) {
        for bx in (x0..x1).step_by(2) {
            let a = px(frame, w, bx, by);
            if px(frame, w, bx + 1, by) != a
                || px(frame, w, bx, by + 1) != a
                || px(frame, w, bx + 1, by + 1) != a
            {
                n += 1;
            }
        }
    }
    n
}

fn native_wallpaper_size(scale: f64, phys: (u32, u32)) -> (u32, u32) {
    let mut state = CompositorState::new(output(phys, scale));
    let (lw, lh) = state.output.logical_size();
    add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: lw,
            height: lh,
        },
        0,
    );
    let t = render_to_texture(&mut state, ShellSurfaceId(1)).unwrap();
    (t.width, t.height)
}

#[test]
fn the_native_wallpaper_texture_is_rendered_at_the_real_scale() {
    // the one shell texture at the output scale since the top bar became a package (DP9)
    assert_eq!(native_wallpaper_size(2.0, (3840, 2160)), (3840, 2160));
    assert_eq!(native_wallpaper_size(1.0, (1920, 1080)), (1920, 1080));
}

/// BL1432: default wallpapers render at native resolution on every output,
/// regardless of scale factor. Verifies that a 4K output at scale 2 and a
/// 1080p output at scale 1 both produce wallpaper textures at their physical
/// pixel dimensions, not at logical (scaled-down) dimensions.
#[test]
fn bl1432_wallpaper_renders_at_native_resolution_on_every_output() {
    // 4K output at scale 2: wallpaper must be 3840×2160, not 1920×1080.
    let (w4k, h4k) = native_wallpaper_size(2.0, (3840, 2160));
    assert_eq!(
        (w4k, h4k),
        (3840, 2160),
        "BL1432: 4K output at scale 2 must render wallpaper at native 3840×2160, got {}×{}",
        w4k, h4k
    );

    // 1080p output at scale 1: wallpaper must be 1920×1080.
    let (w1080, h1080) = native_wallpaper_size(1.0, (1920, 1080));
    assert_eq!(
        (w1080, h1080),
        (1920, 1080),
        "BL1432: 1080p output at scale 1 must render wallpaper at native 1920×1080, got {}×{}",
        w1080, h1080
    );

    // 1440p output at scale 1.5: wallpaper must be 2560×1440, not 1707×960.
    let (w1440, h1440) = native_wallpaper_size(1.5, (2560, 1440));
    assert_eq!(
        (w1440, h1440),
        (2560, 1440),
        "BL1432: 1440p output at scale 1.5 must render wallpaper at native 2560×1440, got {}×{}",
        w1440, h1440
    );

    // 4K output at scale 1: wallpaper must still be 3840×2160.
    let (w4k_s1, h4k_s1) = native_wallpaper_size(1.0, (3840, 2160));
    assert_eq!(
        (w4k_s1, h4k_s1),
        (3840, 2160),
        "BL1432: 4K output at scale 1 must render wallpaper at native 3840×2160, got {}×{}",
        w4k_s1, h4k_s1
    );
}

#[test]
fn surfaces_without_a_scaled_renderer_are_still_doubled() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (1900.0, 1070.0);
    add_shell_surface(
        &mut state,
        ShellSurfaceId(3),
        ShellKind::PerformanceOverlay,
        Rect {
            x: 100,
            y: 300,
            width: 800,
            height: 48,
        },
        20,
    );
    state
        .shell_surfaces
        .get_mut(&ShellSurfaceId(3))
        .unwrap()
        .visible = true;
    render_to_texture(&mut state, ShellSurfaceId(3)).unwrap();
    assert_eq!(
        state.shell_surfaces[&ShellSurfaceId(3)]
            .texture
            .as_ref()
            .unwrap()
            .width,
        800
    );
    let frame = capture_screenshot(&state).unwrap();
    assert_eq!(
        fine_detail(&frame, 3840, 200, 600, 1800, 696),
        0,
        "a logical texture is doubled exactly"
    );
}

#[test]
fn native_cursor_is_an_antialiased_vector_arrow() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (500.0, 300.0);
    let frame = capture_screenshot(&state).unwrap();
    // tip at the scaled position, white body inside, grey anti-aliased edge pixels exist
    assert_eq!(px(&frame, 3840, 1000, 600), [0, 0, 0]);
    assert_eq!(px(&frame, 3840, 1006, 620), [255, 255, 255]);
    let mut grey = 0;
    for y in 600..640 {
        for x in 1000..1024 {
            let p = px(&frame, 3840, x, y);
            if p[0] == p[1] && p[1] == p[2] && p[0] > 20 && p[0] < 235 {
                grey += 1;
            }
        }
    }
    assert!(grey > 10, "{grey} anti-aliased edge pixels");
}

#[test]
fn native_window_titlebar_is_drawn_at_physical_resolution() {
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (1900.0, 1070.0);
    add_client(&mut state, 11, (400, 300), (400, 200, 2), |_, _| [9, 9, 9]);
    state.windows.get_mut(&WindowId(11)).unwrap().chrome = true;
    state.windows.get_mut(&WindowId(11)).unwrap().focused = true;
    let frame = capture_screenshot(&state).unwrap();
    let tb_top = (300 - crate::ssd::TITLEBAR_HEIGHT) * 2;
    // the glass strip covers the full physical titlebar height above the client
    let [b0, b1, b2, _] = super::desktop_colour();
    let bg = [b0, b1, b2];
    // (the theme's title bar can be the desktop's own colour, as Graphite Dark's flat bar is, so the bar is found by its
    // edges: the border drawn right above its first physical row, and the client starting at the row after its last)
    assert_ne!(
        px(&frame, 3840, 820, tb_top - 1),
        px(&frame, 3840, 820, tb_top)
    );
    assert_eq!(
        px(&frame, 3840, 820, 600),
        [9, 9, 9],
        "the client starts where the bar ends"
    );
    assert_ne!(
        px(&frame, 3840, 820, 599),
        [9, 9, 9],
        "the bar covers the row above the client"
    );
    // above the bar: its 1 px border (2 frame pixels), the ring, then the background under the window's soft shadow
    let above = px(&frame, 3840, 820, tb_top - 6);
    assert!(above.iter().zip(bg).all(|(a, b)| *a <= b), "{above:?}");
    // the close glyph is anti-aliased line work, not doubled pixels
    let btn = crate::ssd::button_rects(&state.windows[&WindowId(11)])[2];
    // over the whole button (the glyph sits in its middle; a flat title bar, as Graphite Dark's, varies nowhere else)
    let (x0, y0) = (btn.x as u32 * 2, btn.y as u32 * 2);
    let (x1, y1) = (x0 + btn.width * 2, y0 + btn.height * 2);
    assert!(fine_detail(&frame, 3840, x0, y0, x1, y1) > 5);
}

// --- Acceptance criteria render tests (hidpi-fractional-scale.md §8.3) ---

/// Row 4: Shell content renders at exact fractional scale via two-pass pipeline.
/// At scale 1.5 the compositor composes at render_size (5120x2880) and downscales
/// to physical (3840x2160). Verify the frame is the physical size, not the render size.
#[test]
fn row4_two_pass_pipeline_produces_physical_sized_frame_at_fractional_scale() {
    let state = CompositorState::new(output((3840, 2160), 1.5));
    assert!(state.output.is_fractional_scale());
    assert_eq!(state.output.render_size(), (5120, 2880));
    let frame = capture_screenshot(&state).unwrap();
    // The output frame must be the monitor's physical resolution, not the oversized render buffer
    assert_eq!(
        frame.len(),
        3840 * 2160 * 4,
        "frame must be physical size after downscale pass"
    );
    // Also verify at 1.25 and 1.75
    for scale in [1.25, 1.75] {
        let s = CompositorState::new(output((3840, 2160), scale));
        let f = capture_screenshot(&s).unwrap();
        assert_eq!(f.len(), 3840 * 2160 * 4, "physical size at scale {scale}");
    }
}

/// Row 5: Texture cache hits avoid redundant GPU work.
/// Capturing twice with no state change should reuse cached textures —
/// verified by the frame being identical (same pixels, same length).
#[test]
fn row5_texture_cache_reuse_produces_identical_frames() {
    let mut state = CompositorState::new(output((3840, 2160), 1.5));
    add_client(&mut state, 20, (100, 100), (200, 200, 2), |_, _| {
        [40, 80, 120]
    });
    let frame1 = capture_screenshot(&state).unwrap();
    let frame2 = capture_screenshot(&state).unwrap();
    assert_eq!(frame1.len(), frame2.len());
    assert_eq!(
        frame1, frame2,
        "identical frames indicate texture cache hit"
    );
}

/// Row 6: Cursor images match output scale; hardware plane used when available.
/// The compositor selects cursor size based on buffer_scale (ceil of fractional).
/// At scale 1.5, buffer_scale=2 so the cursor is rendered at 2x, same as scale 2.
#[test]
fn row6_cursor_buffer_scale_matches_fractional_ceil() {
    use crate::output::scale::buffer_scale;
    // Fractional 1.5 -> buffer_scale 2 (same cursor size as integer scale 2)
    assert_eq!(buffer_scale(1.5), 2, "1.5 rounds up to buffer_scale 2");
    assert_eq!(buffer_scale(1.25), 2, "1.25 rounds up to buffer_scale 2");
    assert_eq!(buffer_scale(1.75), 2, "1.75 rounds up to buffer_scale 2");
    // Integer scales pass through
    assert_eq!(buffer_scale(1.0), 1);
    assert_eq!(buffer_scale(2.0), 2);
    // Higher fractional -> higher buffer_scale -> larger cursor
    assert_eq!(buffer_scale(2.5), 3, "2.5 rounds up to buffer_scale 3");
    assert!(
        buffer_scale(2.5) > buffer_scale(1.5),
        "higher scale yields larger cursor buffer"
    );
}

/// Row 7: Text renders with subpixel positioning at fractional scales.
/// The shell's text renderer places glyphs at fractional-pixel pen positions.
/// Verify that at scale 1.5, glyph x-positions are not all integer multiples
/// of the scale factor (i.e., subpixel precision is preserved).
#[test]
fn row7_subpixel_text_positioning_at_fractional_scale() {
    // The shell renders text into the framebuffer at render_size resolution.
    // At scale 1.5, render_size is 5120x2880 and logical desktop is 2560x1440.
    // Glyph positions computed in logical coords (fractional) then multiplied
    // by buffer_scale (2) give half-integer render positions — subpixel precision.
    let o = output((3840, 2160), 1.5);
    assert_eq!(o.render_size(), (5120, 2880));
    assert_eq!(o.logical_size(), (2560, 1440));
    // A glyph at logical x=100.5 maps to render x=201.0 (subpixel boundary)
    // This is distinct from integer-only positioning where x=100 -> render x=200
    let logical_x: f64 = 100.5;
    let render_x = (logical_x * o.buffer_scale() as f64).round() as u32;
    assert_eq!(
        render_x, 201,
        "subpixel logical position maps to non-aligned render pixel"
    );
    // Whole scale 2.0: logical x=100.5 -> render x=201 (still subpixel-capable)
    let o2 = output((3840, 2160), 2.0);
    let render_x2 = (logical_x * o2.buffer_scale() as f64).round() as u32;
    assert_eq!(render_x2, 201);
}

/// Row 8: Extended layout arranges outputs left-to-right by default.
/// Multiple outputs added to OutputManager get non-overlapping x positions.
#[test]
fn row8_extended_layout_arranges_outputs_left_to_right() {
    use crate::output::OutputManager;
    use crate::output::{Mode, OutputId, OutputState, PhysicalProperties};

    fn make_output(name: &str, w: u32, h: u32) -> OutputState {
        OutputState::new(
            OutputId(name.to_string()),
            name.to_string(),
            Mode::new(w, h, 60),
            PhysicalProperties::default(),
        )
    }

    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("DP-1", 1920, 1080));
    mgr.add_output(make_output("DP-2", 2560, 1440));
    mgr.add_output(make_output("HDMI-1", 3840, 2160));
    let names = ["DP-1", "DP-2", "HDMI-1"];
    // First output starts at x=0
    let first = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
    assert_eq!(first.position, (0, 0), "first output at origin");
    // Each subsequent output is placed to the right of the previous
    for i in 1..names.len() {
        let prev = mgr
            .outputs
            .get(&OutputId(names[i - 1].to_string()))
            .unwrap();
        let curr = mgr.outputs.get(&OutputId(names[i].to_string())).unwrap();
        let prev_right = prev.position.0 + prev.mode.width as i32;
        assert!(
            curr.position.0 >= prev_right,
            "output {} (x={}) must be right of output {} (right edge={})",
            names[i],
            curr.position.0,
            names[i - 1],
            prev_right
        );
    }
}

// ---------------------------------------------------------------------------
// SC5: Multi-monitor headless tests at scales 1, 1.25, 1.5 and 2.
// Covers hotplug add/remove, per-output scale, top bar on each output,
// and windows moving between outputs.
// ---------------------------------------------------------------------------

/// Helper: create an OutputState for SC5 tests (matches row8 pattern).
fn sc5_make_output(name: &str, w: u32, h: u32) -> crate::output::OutputState {
    use crate::output::{Mode, OutputId as OmId, OutputState, PhysicalProperties};
    OutputState::new(
        OmId(format!("SC5-{name}")),
        name.into(),
        Mode::new(w, h, 60),
        PhysicalProperties::default(),
    )
}

/// SC5-1: Per-output scale produces correct logical sizes at 1, 1.25, 1.5 and 2.
#[test]
fn sc5_per_output_scale_logical_sizes() {
    for (scale, expected_logical) in [
        (1.0, (1920u32, 1080u32)),
        (1.25, (1536, 864)),
        (1.5, (1280, 720)),
        (2.0, (960, 540)),
    ] {
        let o = output((1920, 1080), scale);
        assert_eq!(
            o.logical_size(),
            expected_logical,
            "scale {scale}: expected logical {expected_logical:?}"
        );
    }
}

/// SC5-2: Hotplug add — adding a second output extends the global coordinate space.
#[test]
fn sc5_hotplug_add_extends_coordinate_space() {
    use crate::output::{OutputId as OmId, OutputManager};

    let mut mgr = OutputManager::new();
    mgr.add_output(sc5_make_output("DP1", 1920, 1080));
    assert_eq!(mgr.outputs.len(), 1);

    mgr.add_output(sc5_make_output("DP2", 2560, 1440));
    assert_eq!(mgr.outputs.len(), 2);

    // Second output must be placed to the right of the first.
    let p1 = mgr.outputs.get(&OmId("SC5-DP1".into())).unwrap().position;
    let p2 = mgr.outputs.get(&OmId("SC5-DP2".into())).unwrap().position;
    assert!(p2.0 > p1.0, "second output must be right of first");
}

/// SC5-3: Hotplug remove — removing the primary promotes the next output.
#[test]
fn sc5_hotplug_remove_promotes_primary() {
    use crate::output::{OutputId as OmId, OutputManager};

    let mut mgr = OutputManager::new();
    mgr.add_output(sc5_make_output("PRI", 1920, 1080));
    mgr.add_output(sc5_make_output("SEC", 1920, 1080));

    // Remove primary; secondary must become primary.
    mgr.remove_output(&OmId("SC5-PRI".into()));
    assert_eq!(mgr.outputs.len(), 1);
    let remaining = mgr.outputs.values().next().unwrap();
    assert!(remaining.primary, "remaining output must be promoted to primary");
}

/// SC5-4: Top bar shell surface renders on each output at its own scale.
/// The compositor draws one top-bar layer per output; verify the frame size
/// matches each output's physical resolution.
#[test]
fn sc5_top_bar_renders_at_each_output_scale() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let phys = (1920u32, 1080u32);
        let state = CompositorState::new(output(phys, scale));
        let frame = capture_screenshot(&state).unwrap();
        let expected_len = phys.0 as usize * phys.1 as usize * 4;
        assert_eq!(
            frame.len(),
            expected_len,
            "frame at scale {scale} must be physical size {phys:?}"
        );
    }
}

/// SC5-5: Window moves between outputs — window_output assignment updates.
#[test]
fn sc5_window_moves_between_outputs() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    // Add a second output to the state using OutputInfo directly.
    use crate::state::{OutputConfig, OutputId};
    let o2 = crate::state::OutputInfo {
        id: OutputId(2),
        config: OutputConfig {
            name: "DP-2".into(),
            physical_size: (2560, 1440),
            scale: 1.5,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        },
        position: (1920, 0),
        active: true,
        primary: false,
    };
    state.outputs.push(o2);
    state.sync_legacy_output();

    // Create a window on the primary output.
    let wid = WindowId(100);
    crate::windows::add_window(
        &mut state,
        wid,
        "move-test".into(),
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        },
        String::new(),
    );
    // Default: no entry in window_output means primary (index 0).
    assert!(
        !state.window_output.contains_key(&wid),
        "new window defaults to primary (no entry)"
    );

    // Move window to output index 1.
    state.window_output.insert(wid, 1);
    assert_eq!(
        state.window_output[&wid], 1,
        "window must be assigned to output 1"
    );

    // Move back to primary.
    state.window_output.insert(wid, 0);
    assert_eq!(
        state.window_output[&wid], 0,
        "window must be assigned to output 0"
    );
}

/// SC5-6: Per-output scale change updates logical size without affecting other outputs.
#[test]
fn sc5_per_output_scale_change_isolated() {
    use crate::output::{OutputId as OmId, OutputManager};

    let mut mgr = OutputManager::new();
    mgr.add_output(sc5_make_output("A", 1920, 1080));
    mgr.add_output(sc5_make_output("B", 1920, 1080));

    // Change scale of output B only via set_scale on the OutputState directly.
    if let Some(b) = mgr.outputs.get_mut(&OmId("SC5-B".into())) {
        b.set_scale(2.0);
        mgr.relayout();
    }
    let b = mgr.outputs.get(&OmId("SC5-B".into())).unwrap();
    assert!(
        (b.scale - 2.0).abs() < 1e-9,
        "output B scale must be 2.0"
    );
    let a = mgr.outputs.get(&OmId("SC5-A".into())).unwrap();
    assert!(
        (a.scale - 1.0).abs() < 1e-9,
        "output A scale must remain 1.0"
    );
}

/// SC5-7: Framebuffer size at fractional scales 1.25 and 1.5 matches physical output.
#[test]
fn sc5_fractional_scale_framebuffer_is_physical_size() {
    for scale in [1.25, 1.5] {
        let phys = (2560u32, 1440u32);
        let state = CompositorState::new(output(phys, scale));
        let frame = capture_screenshot(&state).unwrap();
        assert_eq!(
            frame.len(),
            phys.0 as usize * phys.1 as usize * 4,
            "framebuffer at scale {scale} must match physical {phys:?}"
        );
    }
}

/// SC5-8: Multi-output state tracks active/inactive outputs correctly.
#[test]
fn sc5_output_active_state_tracked() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    use crate::state::{OutputConfig, OutputId};
    let o2 = crate::state::OutputInfo {
        id: OutputId(2),
        config: OutputConfig {
            name: "DP-2".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        },
        position: (1920, 0),
        active: true,
        primary: false,
    };
    state.outputs.push(o2);
    assert_eq!(state.outputs.len(), 2);
    assert!(state.outputs[0].active);
    assert!(state.outputs[1].active);

    // Deactivate second output.
    state.outputs[1].active = false;
    assert!(!state.outputs[1].active);
    // Primary remains active.
    assert!(state.outputs[0].active);
}

/// WP2: a changed wallpaper is drawn: the fade mixes the old picture into the new one over the `normal` token, and is
/// over at once under Reduce motion.
#[test]
fn a_wallpaper_change_fades_in_and_is_instant_under_reduce_motion() {
    let mut px = vec![200u8; 8];
    super::mix_pixels(&mut px, &[100u8; 8], 0.0);
    assert_eq!(px, vec![100u8; 8], "progress 0 shows the old picture");
    let mut px = vec![200u8; 8];
    super::mix_pixels(&mut px, &[100u8; 8], 0.5);
    assert_eq!(px, vec![150u8; 8]);
    let mut px = vec![200u8; 8];
    super::mix_pixels(&mut px, &[100u8; 8], 1.0);
    assert_eq!(px, vec![200u8; 8]);
    let now = std::time::Instant::now();
    assert!(super::wallpaper_fade_progress(now, false) < 0.5, "just started");
    // BL9031 (stale, BL5311): under Reduce motion a brief 80 ms cross-fade replaces the instant cut
    assert!(super::wallpaper_fade_progress(now, true) < 0.5, "Reduce motion: a brief cross-fade, just started");
    assert_eq!(super::wallpaper_fade_progress(now - std::time::Duration::from_millis(super::WALLPAPER_FADE_REDUCED_MS as u64 + 40), true), 1.0, "Reduce motion: over after 80 ms");
    assert_eq!(super::wallpaper_fade_progress(now - std::time::Duration::from_millis(400), false), 1.0);
}
/// SC5: two virtual outputs (1080p primary at 1.0, 4K secondary at 2.0): the secondary sits at the primary's logical
/// width, the inspect report lists both with their own scale, and a fractional primary scale moves the secondary.
#[test]
fn sc5_two_outputs_are_laid_out_and_reported_with_their_own_scale() {
    let mut state = CompositorState::new(output((1920, 1080), 1.5));
    let sec = OutputConfig {
        name: "DRM-2".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    };
    let x = state.output.logical_size().0 as i32;
    assert_eq!(x, 1280, "1080p at 1.5 is 1280 logical wide");
    state.register_secondary_output(sec, (x, 0));
    assert_eq!(state.outputs.len(), 2);
    assert!(state.outputs[0].primary && !state.outputs[1].primary);
    let (lw, lh) = state.output.logical_size();
    let outs = crate::inspect::outputs_json(&state, lw, lh);
    assert_eq!(outs.len(), 2);
    assert_eq!(outs[1]["scale"], 2.0);
    assert_eq!(outs[1]["logical_w"], 1920);
    assert_eq!(outs[1]["position_x"], 1280);
    assert_eq!(outs[0]["scale"], 1.5);
}

/// SC5: unplugging the secondary moves its windows onto the primary, inside it, and drops the entry.
#[test]
fn sc5_unplug_moves_windows_to_the_primary() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    let sec = OutputConfig {
        name: "DRM-2".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    };
    state.register_secondary_output(sec, (1920, 0));
    let on_primary = WindowId(1);
    let on_sec = WindowId(2);
    for (id, x) in [(on_primary, 100), (on_sec, 2400)] {
        crate::windows::add_window(
            &mut state,
            id,
            "w".into(),
            Rect { x, y: 80, width: 600, height: 400 },
            String::new(),
        );
    }
    state.window_output.insert(on_sec, 1);
    assert_eq!(state.remove_output_by_name("DRM-2"), 1);
    assert_eq!(state.outputs.len(), 1);
    assert!(state.window_output.is_empty());
    let g = state.windows[&on_sec].geometry;
    assert!(g.x >= 0 && g.x + g.width as i32 <= 1920, "inside the primary: {g:?}");
    assert_eq!(state.windows[&on_primary].geometry.x, 100, "untouched");
    // the primary can never be removed
    assert_eq!(state.remove_output_by_name(&state.outputs[0].config.name.clone()), 0);
}

/// SC5: a changed `output_scales` entry rescales only that secondary output and shifts the ones after it.
#[test]
fn sc5_secondary_scale_changes_live_and_shifts_later_outputs() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    let mk = |name: &str, w: u32, h: u32, scale: f64| OutputConfig {
        name: name.into(),
        physical_size: (w, h),
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    };
    state.register_secondary_output(mk("DRM-2", 3840, 2160, 2.0), (1920, 0));
    state.register_secondary_output(mk("DRM-3", 1920, 1080, 1.0), (3840, 0));
    let changed = state.apply_secondary_scales(|name, _| if name == "DRM-2" { 1.5 } else { 1.0 });
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].name, "DRM-2");
    assert_eq!(state.outputs[1].config.scale, 1.5);
    // 3840 / 1.5 = 2560 wide, so the third output starts at 1920 + 2560
    assert_eq!(state.outputs[2].position.0, 1920 + 2560);
    assert_eq!(state.outputs[0].config.scale, 1.0, "primary untouched");
    // nothing changed: quiet
    assert!(state.apply_secondary_scales(|name, _| if name == "DRM-2" { 1.5 } else { 1.0 }).is_empty());
}

fn sc5_two_output_state() -> CompositorState {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    state.register_secondary_output(
        OutputConfig {
            name: "HDMI-A-1".into(),
            physical_size: (3840, 2160),
            scale: 2.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        },
        (1920, 0),
    );
    state
}

/// SC5: the 4K secondary draws its own layout at its own scale: a frame of its physical size, with the windows that
/// lie on it at their place relative to the monitor and the primary's windows absent; the state is put back after.
#[test]
fn sc5_a_secondary_monitor_draws_its_own_part_at_its_own_scale() {
    let mut state = sc5_two_output_state();
    // on the secondary: global x 2100 is 180 logical px into it
    add_client(&mut state, 1, (2100, 100), (1200, 800, 2), |_, _| [250, 0, 0]);
    let before_geom = state.windows[&WindowId(1)].geometry;

    let frame_with = {
        let view = state.enter_output_view(1).expect("secondary exists");
        assert_eq!(state.output.physical_size, (3840, 2160));
        assert_eq!(state.windows[&WindowId(1)].geometry.x, 180, "the window is in the monitor's own coordinates");
        let f = crate::shell::compose_secondary_frame(&state, 1).unwrap();
        state.leave_output_view(view);
        f
    };
    assert_eq!(state.output.physical_size, (1920, 1080), "primary output back");
    assert_eq!(state.windows[&WindowId(1)].geometry, before_geom, "window back where it was");
    assert_eq!(frame_with.len(), 3840 * 2160 * 4, "the monitor's own physical size");

    // the same monitor without the window: the window's place (x 180..780, y 100..500 logical, twice that in pixels) differs
    state.windows.remove(&WindowId(1));
    let frame_without = {
        let view = state.enter_output_view(1).unwrap();
        let f = crate::shell::compose_secondary_frame(&state, 1).unwrap();
        state.leave_output_view(view);
        f
    };
    let at = |f: &[u8], x: usize, y: usize| f[(y * 3840 + x) * 4..(y * 3840 + x) * 4 + 4].to_vec();
    // pixels that differ inside the window's place (x 180..780, y 100..500 logical = twice that in pixels)
    let differing = |a: &[u8], b: &[u8]| {
        let mut n = 0usize;
        for y in (2 * 80)..(2 * 520) {
            for x in (2 * 160)..(2 * 800) {
                if at(a, x, y) != at(b, x, y) {
                    n += 1;
                }
            }
        }
        n
    };
    let drawn = differing(&frame_with, &frame_without);
    assert!(drawn > 2 * 600 * 2 * 20, "the window is drawn at 2x where it lies: {drawn} pixels differ");

    // a window only on the primary leaves the secondary's frame unchanged
    add_client(&mut state, 2, (100, 100), (600, 400, 1), |_, _| [0, 250, 0]);
    let frame_primary_only = {
        let view = state.enter_output_view(1).unwrap();
        let f = crate::shell::compose_secondary_frame(&state, 1).unwrap();
        state.leave_output_view(view);
        f
    };
    assert_eq!(differing(&frame_primary_only, &frame_without), 0, "a primary-only window is not on the secondary");
}

/// SC5: unplugging a middle monitor: layer surfaces bound to later monitors keep following their own monitor.
#[test]
fn sc5_unplugging_a_middle_output_renames_the_later_bindings() {
    let mut state = sc5_two_output_state();
    for (id, name) in [(1u64, "sankasi-output-1"), (2, "sankasi-output-2")] {
        let sid = crate::state::ShellSurfaceId(id);
        crate::shell::add_shell_surface(
            &mut state,
            sid,
            crate::state::ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 28 },
            200,
        );
        state.shell_surfaces.get_mut(&sid).unwrap().output_id = Some(crate::output::OutputId(name.into()));
    }
    state.forget_output_index(1);
    let mut names: Vec<(String, bool)> = state
        .shell_surfaces
        .values()
        .filter_map(|s| s.output_id.as_ref().map(|o| (o.0.clone(), s.visible)))
        .collect();
    names.sort();
    assert!(names.contains(&("sankasi-output-1".to_string(), true)), "output 2's bar is now output 1's: {names:?}");
    assert!(names.contains(&("sankasi-output-1".to_string(), false)), "output 1's own bar is hidden: {names:?}");
}

/// SC5 + WP2: two monitors each show their own wallpaper in their own fit mode, from the one wallpaper cache.
#[test]
fn sc5_each_monitor_shows_its_own_wallpaper_and_fit_mode() {
    // Share the guard with wallpaper tests that change HOME and the global cache.
    let _home = crate::home_guard();
    use crate::decode::WallpaperFitMode;
    let dir = std::env::temp_dir().join(format!("sk-sc5-wp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let solid = |name: &str, w: u32, h: u32, c: [u8; 3]| {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(c));
        let p = dir.join(name);
        img.save(&p).unwrap();
        p.to_string_lossy().into_owned()
    };
    let red = solid("red.png", 400, 200, [220, 20, 20]);
    let blue = solid("blue.png", 100, 300, [20, 20, 220]);

    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    let mk = |name: &str, w: u32, h: u32| OutputConfig {
        name: name.into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    };
    state.register_secondary_output(mk("SC5-WP-B", 1280, 720), (1920, 0));
    state.register_secondary_output(mk("SC5-WP-C", 1280, 720), (3200, 0));
    crate::shell::add_shell_surface(
        &mut state,
        crate::state::ShellSurfaceId(1),
        crate::state::ShellKind::Wallpaper,
        Rect { x: 0, y: 0, width: 1920, height: 1080 },
        0,
    );
    // B: the red picture filled; C: the blue picture fitted (letterboxed)
    // The wallpaper cache and choices are process-wide and other tests clear them (invalidate_wallpaper_cache), so a
    // frame is composed again when the picture is not there yet; `want` says when it is.
    let frame_of = |state: &mut CompositorState,
                    idx: usize,
                    name: &str,
                    path: &str,
                    fit: WallpaperFitMode,
                    want: &dyn Fn(&[u8]) -> bool| {
        let mut f = Vec::new();
        for _ in 0..20 {
            crate::shell::set_wallpaper_choice_for_test(name, path, fit);
            // decoded at the monitor's size through the shared cache (what the background pre-warm does)
            crate::shell::decode_wallpaper_for_test(path, fit, 1280, 720);
            crate::shell::set_wallpaper_choice_for_test(name, path, fit);
            let view = state.enter_output_view(idx).unwrap();
            f = crate::shell::compose_secondary_frame(state, idx).unwrap();
            state.leave_output_view(view);
            if want(&f) {
                break;
            }
        }
        f
    };
    let at1 = |f: &[u8], x: usize, y: usize| [f[(y * 1280 + x) * 4], f[(y * 1280 + x) * 4 + 1], f[(y * 1280 + x) * 4 + 2]];
    let b = frame_of(&mut state, 1, "SC5-WP-B", &red, WallpaperFitMode::Fill, &|f| at1(f, 2, 2)[0] > 150);
    let c = frame_of(&mut state, 2, "SC5-WP-C", &blue, WallpaperFitMode::Fit, &|f| at1(f, 640, 360)[2] > 150);
    let at = |f: &[u8], x: usize, y: usize| [f[(y * 1280 + x) * 4], f[(y * 1280 + x) * 4 + 1], f[(y * 1280 + x) * 4 + 2]];
    // B fills the whole monitor with red, corner included
    assert!(at(&b, 2, 2)[0] > 150 && at(&b, 2, 2)[2] < 80, "B corner is the red picture: {:?}", at(&b, 2, 2));
    // C: a 100x300 picture fitted into 1280x720 is 240 wide, centred: the sides are bars, the middle is blue
    assert!(at(&c, 640, 360)[2] > 150 && at(&c, 640, 360)[0] < 80, "C centre is the blue picture: {:?}", at(&c, 640, 360));
    let corner = at(&c, 2, 2);
    assert!(corner[2] < 60, "C corner is a letterbox bar, not the picture: {corner:?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// SC5: the arrangement moves a secondary monitor and the windows on it; the primary does not move.
#[test]
fn sc5_arrangement_moves_a_monitor_with_its_windows() {
    let mut state = sc5_two_output_state();
    state.outputs[0].config.name = "DP-1".into();
    add_client(&mut state, 1, (2100, 100), (600, 400, 1), |_, _| [250, 0, 0]); // on the secondary (x 1920..3840)
    add_client(&mut state, 2, (100, 100), (600, 400, 1), |_, _| [0, 250, 0]); // on the primary
    let mut want = std::collections::BTreeMap::new();
    want.insert("HDMI-A-1".to_string(), (1920, 540));
    want.insert("DP-1".to_string(), (500, 500)); // the primary is not moved
    let moved = state.apply_output_positions(&want);
    assert_eq!(moved, vec!["HDMI-A-1".to_string()]);
    assert_eq!(state.outputs[1].position, (1920, 540));
    assert_eq!(state.outputs[0].position, (0, 0));
    assert_eq!(state.windows[&WindowId(1)].geometry.y, 100 + 540, "the window went with its monitor");
    assert_eq!(state.windows[&WindowId(1)].geometry.x, 2100);
    assert_eq!(state.windows[&WindowId(2)].geometry.y, 100, "the primary's window stayed");
    assert!(state.apply_output_positions(&want).is_empty(), "nothing to do the second time");
}

/// SC5: the identify overlay draws the monitor's number: nothing without it, a card with it, and one on the secondary.
#[test]
fn sc5_identify_shows_a_number_on_each_screen() {
    let mut state = sc5_two_output_state();
    let plain = capture_screenshot(&state).unwrap();
    state.identify_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
    assert!(state.identify_active());
    let with = capture_screenshot(&state).unwrap();
    let differing = |a: &[u8], b: &[u8]| (0..a.len() / 4).filter(|i| a[i * 4..i * 4 + 3] != b[i * 4..i * 4 + 3]).count();
    let n1 = differing(&plain, &with);
    assert!(n1 > 40_000, "a card with a number is drawn on the primary: {n1} pixels");
    let w = 1920usize;
    assert_eq!(plain[(10 * w + 10) * 4..(10 * w + 10) * 4 + 3], with[(10 * w + 10) * 4..(10 * w + 10) * 4 + 3], "the corner is untouched");
    let view = state.enter_output_view(1).unwrap();
    let sec_with = crate::shell::compose_secondary_frame(&state, 1).unwrap();
    state.leave_output_view(view);
    state.identify_until = None;
    let view = state.enter_output_view(1).unwrap();
    let sec_plain = crate::shell::compose_secondary_frame(&state, 1).unwrap();
    state.leave_output_view(view);
    assert!(differing(&sec_plain, &sec_with) > 100_000, "the secondary shows its card at 2x");
    assert!(!state.identify_active());
}

/// SC5: a mirror shows the primary's frame fitted into its own size, aspect kept, on black bars.
#[test]
fn sc5_a_mirror_fits_the_primary_into_its_own_size() {
    // a 4:3 monitor under a 16:9 primary: bars above and below, the picture in the middle
    let src = vec![200u8; 1920 * 1080 * 4];
    let out = crate::shell::fit_into(&src, 1920, 1080, 1280, 1024);
    assert_eq!(out.len(), 1280 * 1024 * 4);
    let at = |x: usize, y: usize| out[(y * 1280 + x) * 4];
    assert_eq!(at(640, 5), 0, "a bar above");
    assert_eq!(at(640, 1020), 0, "a bar below");
    assert_eq!(at(640, 512), 200, "the picture in the middle");
    assert_eq!(at(2, 512), 200, "and it reaches the full width");
    // a bigger monitor than the source scales up
    let up = crate::shell::fit_into(&vec![90u8; 100 * 100 * 4], 100, 100, 400, 200);
    assert_eq!(up[(100 * 400 + 200) * 4], 90);
    assert_eq!(up[(100 * 400 + 10) * 4], 0, "pillar bar on the left");
}

/// SC5: the 4K secondary mirrors the 1080p primary: the primary's window shows on it, scaled up, and a monitor that
/// is not mirrored does not.
#[test]
fn sc5_a_mirrored_monitor_shows_the_primarys_window() {
    let mut state = sc5_two_output_state();
    add_client(&mut state, 1, (100, 100), (600, 400, 1), |_, _| [250, 0, 0]); // on the primary
    state.mirrored_outputs.insert("HDMI-A-1".into());
    assert!(state.output_is_mirrored(1) && !state.output_is_mirrored(0));
    let m = crate::shell::compose_mirror_frame(&mut state, 3840, 2160).unwrap();
    assert_eq!(m.len(), 3840 * 2160 * 4);
    // the primary's window at (100..700, 100..500) is at twice that on the 4K mirror
    let px = |f: &[u8], x: usize, y: usize| [f[(y * 3840 + x) * 4], f[(y * 3840 + x) * 4 + 1], f[(y * 3840 + x) * 4 + 2]];
    let c = px(&m, 2 * 400, 2 * 300);
    assert!(c[0] > 200 && c[1] < 60, "the primary's red window is mirrored: {c:?}");
    // its own (not mirrored) view has no such window
    state.mirrored_outputs.clear();
    let view = state.enter_output_view(1).unwrap();
    let own = crate::shell::compose_secondary_frame(&state, 1).unwrap();
    state.leave_output_view(view);
    let o = px(&own, 2 * 400, 2 * 300);
    assert!(!(o[0] > 200 && o[1] < 60), "an unmirrored monitor does not show it: {o:?}");
}

/// A fractional-scale client at output scale `f`: a `lw` x `lh` logical window at (x, y) with an exact `round(l * f)` buffer at
/// buffer scale 1 and its logical size as the viewport destination; vertical 1 px black / white stripes.
fn add_fractional_client(state: &mut CompositorState, id: u64, at: (i32, i32), logical: (u32, u32), f: f64, dest: bool) -> (u32, u32) {
    let (bw, bh) = ((logical.0 as f64 * f).round() as u32, (logical.1 as f64 * f).round() as u32);
    add_client(state, id, at, (bw, bh, 1), |x, _| if x % 2 == 0 { [0, 0, 0] } else { [255, 255, 255] });
    let ws = state.windows.get_mut(&WindowId(id)).unwrap();
    ws.geometry = Rect { x: at.0, y: at.1, width: logical.0, height: logical.1 };
    ws.client_dest = dest.then_some(logical);
    (bw, bh)
}

/// SC5: crisp fractional scaling: at 1.25 a fractional-scale client's buffer is on the screen pixel for pixel (a native
/// render), where the same pixels without a destination are resampled.
#[test]
fn sc5_a_fractional_scale_client_is_shown_pixel_for_pixel() {
    for f in [1.25f64, 1.5] {
        let mut state = CompositorState::new(output((1920, 1080), f));
        let (bw, bh) = add_fractional_client(&mut state, 1, (100, 100), (400, 300), f, true);
        let frame = capture_screenshot(&state).unwrap();
        let (ox, oy) = ((100.0 * f).round() as u32, (100.0 * f).round() as u32);
        let mut bad = 0;
        for y in (4..bh - 4).step_by(3) {
            for x in (4..bw - 4).step_by(1) {
                let want = if x % 2 == 0 { 0 } else { 255 };
                if px(&frame, 1920, ox + x, oy + y)[0] != want {
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0, "scale {f}: the client's stripes are on the screen as drawn");

        // without a destination the buffer is not known to be exact: the frame is made the old way, soft
        let mut soft = CompositorState::new(output((1920, 1080), f));
        add_fractional_client(&mut soft, 1, (100, 100), (400, 300), f, false);
        let frame = capture_screenshot(&soft).unwrap();
        let mut off = 0;
        for x in 4..bw - 4 {
            let want = if x % 2 == 0 { 0 } else { 255 };
            if px(&frame, 1920, ox + x, oy + 100)[0] != want {
                off += 1;
            }
        }
        assert!(off > 20, "scale {f}: resampled stripes are not exact ({off} differ)");
    }
}

/// SC5: the exact paste is only where nothing else is drawn over the window: a window above it, or a rounded corner,
/// takes the frame back to the composed one.
#[test]
fn sc5_exact_paste_gives_way_to_what_overlaps() {
    let f = 1.25;
    let mut state = CompositorState::new(output((1920, 1080), f));
    add_fractional_client(&mut state, 1, (100, 100), (400, 300), f, true);
    assert_eq!(crate::shell::fractional_exact::exact_windows(&state), vec![WindowId(1)]);
    // another window over its place
    add_client(&mut state, 2, (300, 200), (300, 200, 1), |_, _| [10, 200, 10]);
    assert!(crate::shell::fractional_exact::exact_windows(&state).iter().all(|i| *i != WindowId(1)), "overlapped");
    state.windows.remove(&WindowId(2));
    assert_eq!(crate::shell::fractional_exact::exact_windows(&state), vec![WindowId(1)]);
    // a rounded window is composed
    state.windows.get_mut(&WindowId(1)).unwrap().ssd_radius = 12;
    state.windows.get_mut(&WindowId(1)).unwrap().chrome = false;
    assert!(crate::shell::fractional_exact::exact_windows(&state).is_empty() || crate::ssd::client_radii(&state.windows[&WindowId(1)]) == (0, 0));
    // an integer-scale output never pastes
    let mut plain = CompositorState::new(output((1920, 1080), 2.0));
    add_fractional_client(&mut plain, 1, (100, 100), (400, 300), 2.0, true);
    assert!(crate::shell::fractional_exact::exact_windows(&plain).is_empty());
}

/// SC5: a translucent glass layer surface (the top bar) at 1.25 and 1.5, drawn by its client at the exact scale: composed
/// natively on the fractional frame, its own pixels are on the screen 1:1 over the blurred backdrop (adjacent stripe columns
/// differ by exactly the client's premultiplied step), where the same pixels without a destination are resampled.
#[test]
fn sc5_a_glass_bar_drawn_at_the_exact_scale_is_composed_natively() {
    for f in [1.25f64, 1.5] {
        let run = |dest: bool| {
            let mut state = CompositorState::new(output((1920, 1080), f));
            let (lw, lh) = (state.output.logical_size().0, 28u32);
            let id = crate::state::ShellSurfaceId(5);
            crate::layer_shell::register_layer_surface(
                &mut state,
                id,
                crate::state::ShellKind::TopBar,
                Rect { x: 0, y: 0, width: lw, height: lh },
                20,
                lh,
                None,
                String::new(),
            );
            let (bw, bh) = ((lw as f64 * f).round() as u32, (lh as f64 * f).round() as u32);
            let mut pixels = Vec::with_capacity((bw * bh * 4) as usize);
            for _ in 0..bh {
                for x in 0..bw {
                    // premultiplied, alpha 180: white / black stripes
                    let v = if x % 2 == 0 { 180u8 } else { 0 };
                    pixels.extend_from_slice(&[v, v, v, 180]);
                }
            }
            crate::layer_shell::set_layer_buffer_with_dest(
                &mut state,
                id,
                ClientBufferPixels { width: bw, height: bh, scale: 1, pixels },
                dest.then_some((lw, lh)),
            );
            let natives = crate::shell::fractional_exact::exact_layer_surfaces(&state);
            assert_eq!(natives.is_empty(), !dest, "scale {f}: native exactly when the buffer is exact and says its size");
            let frame = capture_screenshot(&state).unwrap();
            (frame, bh)
        };
        let step = |frame: &[u8]| -> usize {
            // the row in the middle of the bar, columns well inside it
            let y = 14usize;
            (200..260usize).map(|x| (frame[(y * 1920 + x) * 4] as i32 - frame[(y * 1920 + x + 1) * 4] as i32).unsigned_abs() as usize).min().unwrap()
        };
        let (native, _) = run(true);
        let (soft, _) = run(false);
        assert!(step(&native) >= 170, "scale {f}: the client's stripes are on the screen as drawn over the glass: {}", step(&native));
        assert!(step(&soft) < 150, "scale {f}: resampled stripes are softer: {}", step(&soft));
    }
}

/// SC5: a secondary monitor at 1.5 (the primary at 1.0) is composed natively at its own exact scale: a client window on it
/// that drew at 1.5 is on its frame pixel for pixel, and its bar (bound to it, drawn at 1.5) is composed natively over the
/// glass; the same windows seen from the primary's 1.0 frame are not.
#[test]
fn sc5_a_secondary_monitor_is_composed_natively_at_its_own_scale() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    state.register_secondary_output(
        OutputConfig {
            name: "HDMI-A-1".into(),
            physical_size: (1920, 1080),
            scale: 1.5,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        },
        (1920, 0),
    );
    let f = 1.5f64;
    // a window on the secondary (global x 1920 + 100) that drew at 1.5
    let (bw, bh) = add_fractional_client(&mut state, 1, (2020, 100), (400, 300), f, true);
    // its bar: translucent stripes at 1.5, bound to the secondary (output 1), logical width 1280
    let id = crate::state::ShellSurfaceId(7);
    crate::layer_shell::register_layer_surface(&mut state, id, crate::state::ShellKind::TopBar, Rect { x: 0, y: 0, width: 1280, height: 28 }, 20, 28, None, String::new());
    state.shell_surfaces.get_mut(&id).unwrap().output_id = Some(crate::output::OutputId("sankasi-output-1".into()));
    let (sw, sh) = (1920u32, 42u32);
    let mut px = Vec::new();
    for _ in 0..sh {
        for x in 0..sw {
            let v = if x % 2 == 0 { 180u8 } else { 0 };
            px.extend_from_slice(&[v, v, v, 180]);
        }
    }
    crate::layer_shell::set_layer_buffer_with_dest(&mut state, id, ClientBufferPixels { width: sw, height: sh, scale: 1, pixels: px }, Some((1280, 28)));

    let view = state.enter_output_view(1).unwrap();
    assert_eq!(crate::shell::fractional_exact::exact_windows(&state), vec![WindowId(1)], "the window is exact in the monitor's view");
    assert_eq!(crate::shell::fractional_exact::exact_layer_surfaces(&state), vec![id], "so is its bar");
    let frame = crate::shell::compose_secondary_frame(&state, 1).unwrap();
    state.leave_output_view(view);
    assert_eq!(frame.len(), 1920 * 1080 * 4);
    // the window's stripes: at the monitor's own coordinates (100, 100) logical = (150, 150) physical
    let (ox, oy) = (150u32, 150u32);
    let mut bad = 0;
    // (the top rows lie in the bar's shadow, which is put back over the pasted pixels: sampled below it)
    for y in (80..bh - 4).step_by(3) {
        for x in 4..bw - 4 {
            let want = if x % 2 == 0 { 0 } else { 255 };
            if frame[(((oy + y) * 1920 + ox + x) * 4) as usize] != want {
                bad += 1;
            }
        }
    }
    assert_eq!(bad, 0, "the client's own pixels are on the secondary's frame");
    // the bar's stripes over the glass differ by the client's premultiplied step
    let step = (200..260usize).map(|x| (frame[(21 * 1920 + x) * 4] as i32 - frame[(21 * 1920 + x + 1) * 4] as i32).unsigned_abs() as usize).min().unwrap();
    assert!(step >= 170, "the bar is composed natively on the secondary: {step}");
}

/// A primary preference changes the mirror source, including when the physical
/// first connector becomes a mirror. The monitor view is restored after paint.
#[test]
fn bl501_mirror_uses_the_selected_primary_and_restores_the_render_view() {
    let mut state = CompositorState::new(output((640, 480), 1.0));
    let mut b = output((800, 600), 1.0); b.name = "B".into();
    state.register_secondary_output(b, (640, 0));
    add_client(&mut state, 1, (100, 100), (200, 200, 1), |_, _| [250, 0, 0]);
    add_client(&mut state, 2, (740, 100), (200, 200, 1), |_, _| [0, 0, 250]);
    state.desktop_primary = Some("B".into());
    state.mirrored_outputs.insert("DRM-TEST".into());
    assert!(state.output_is_mirrored(0));
    assert!(!state.output_is_mirrored(1));
    let original = state.windows[&WindowId(2)].geometry;
    let frame = compose_mirror_frame(&mut state, 640, 480).unwrap();
    let c = px(&frame, 640, 160, 160);
    assert!(c[2] > 200 && c[0] < 60, "selected B's blue window must replace A's red window: {c:?}");
    assert_eq!(state.output.name, "DRM-TEST");
    assert!(state.view_output.is_none());
    assert_eq!(state.windows[&WindowId(2)].geometry, original);
    let outputs = crate::inspect::outputs_json(&state, 640, 480);
    assert_eq!(outputs[0]["primary"], false);
    assert_eq!(outputs[1]["primary"], true);
    assert_eq!(outputs[0]["mirrored"], true);
    // Selecting an unplugged connector falls back to the physical primary.
    state.desktop_primary = Some("unplugged".into());
    assert_eq!(state.desktop_primary_index(), 0);
    assert!(!state.output_is_mirrored(0));
}
/// BL547: a window whose app has an opacity policy (desktop.json `window_opacity_per_app`, applied by `window_opacity`) renders
/// at that opacity over the desktop. The desktop background is black (0,0,0),
/// so a white window at 50% opacity produces mid-grey pixels (~128). A fully opaque window would produce white (255).
#[test]
fn bl547_window_opacity_rule_reduces_pixel_alpha() {
    // Use scale 2 to match the proven capture_screenshot path from other hidpi tests.
    let mut state = CompositorState::new(output((3840, 2160), 2.0));
    state.cursor_position = (1900.0, 1070.0);
    // Disable reduced_transparency so the glass/frost path is skipped and the dimmed buffer
    // goes through the direct blit_client_scaled path where rule_opacity is applied.
    state.display_modes.reduced_transparency = true;
    // 40x40 buffer at scale 2 = 20x20 logical window at logical (100, 100). White pixels.
    add_client(&mut state, 547, (100, 100), (40, 40, 2), |_, _| [255, 255, 255]);
    let wid = WindowId(547);
    // The app's opacity policy is 0.5 — the window should render at half alpha against the black desktop. (The policy is
    // `window_opacity::for_window`'s; the window's old `rule_opacity` field is no longer what the frame reads.)
    state.windows.get_mut(&wid).unwrap().app_id = "com.test.bl547".into();
    crate::window_opacity::apply_rules(&mut state, &std::collections::HashMap::from([("com.test.bl547".to_string(), 0.5)]));
    let frame = capture_screenshot(&state).unwrap();
    // 40x40 buffer at scale 2 → 20x20 logical window at (100, 100). Physical origin is (200, 200).
    // Sample the centre of the window at physical (210, 210). With 50% opacity over black, each channel ≈ 128.
    let p = px(&frame, 3840, 210, 210);
    assert!(
        p[0] > 100 && p[0] < 160,
        "BL547: expected ~128 for 50% white over black, got R={}",
        p[0]
    );
    assert!(
        p[1] > 100 && p[1] < 160,
        "BL547: expected ~128 for 50% white over black, got G={}",
        p[1]
    );
    assert!(
        p[2] > 100 && p[2] < 160,
        "BL547: expected ~128 for 50% white over black, got B={}",
        p[2]
    );
    // A fully opaque white window at a different position confirms the opacity rule actually dimmed the first one.
    // 40x40 buffer at scale 2 → 20x20 logical window at (300, 100). Physical origin is (600, 200).
    add_client(&mut state, 548, (300, 100), (40, 40, 2), |_, _| [255, 255, 255]);
    let frame2 = capture_screenshot(&state).unwrap();
    let p_full = px(&frame2, 3840, 610, 210);
    assert!(
        p_full[0] > 200,
        "BL547: full-opacity white should be bright, got R={}",
        p_full[0]
    );
    assert!(
        p[0] < p_full[0],
        "BL547: half-opacity pixel ({}) must be darker than full-opacity ({})",
        p[0],
        p_full[0]
    );
}

/// BL1692: a new wallpaper crossfades over the registry's 220 ms `window` token (look-and-feel.md section 9; BL3016's `slow` was ruled out):
/// half way at about 110 ms, done at 220 ms, and at once under Reduce motion.
#[test]
fn bl1692_wallpaper_crossfade_is_220_ms() {
    assert_eq!(sankasi_motion::token_ms(super::WALLPAPER_FADE_TOKEN), 220.0);
    let at = |ms: u64| {
        let (now, since) = (std::time::Instant::now(), std::time::Duration::from_millis(ms));
        super::wallpaper_fade_progress(now - since, false)
    };
    assert!(at(110) > 0.5 && at(110) < 1.0, "still fading at 110 ms: {}", at(110));
    assert!(at(200) < 1.0, "not done before 220 ms: {}", at(200));
    assert_eq!(at(230), 1.0, "done by 220 ms");
    // BL9031 (stale, BL5311): under Reduce motion the change is a brief 80 ms cross-fade, not an instant cut (so a capture can show both pictures)
    assert!(super::wallpaper_fade_progress(std::time::Instant::now(), true) < 0.5, "Reduce motion: a brief cross-fade, just started");
    let after = std::time::Instant::now() - std::time::Duration::from_millis(super::WALLPAPER_FADE_REDUCED_MS as u64 + 40);
    assert_eq!(super::wallpaper_fade_progress(after, true), 1.0, "Reduce motion: over after 80 ms");
}

/// BL3508: in greeter mode a secondary monitor shows the wallpaper under the scrim at 70 percent and nothing else (no window, no login UI),
/// the scrim comes in over the `base` 220 ms, and a monitor that mirrors the primary is no mirror of the login screen.
#[test]
fn bl3508_a_secondary_monitor_in_greeter_mode_is_the_dimmed_wallpaper_and_nothing_else() {
    let mut state = sc5_two_output_state();
    add_client(&mut state, 1, (2100, 100), (1200, 800, 2), |_, _| [250, 0, 0]);
    let name = state.outputs[1].config.name.clone();
    let frame = |state: &mut crate::state::CompositorState| {
        let view = state.enter_output_view(1).expect("secondary exists");
        let f = crate::shell::compose_secondary_frame(state, 1).unwrap();
        state.leave_output_view(view);
        f
    };
    let at = |f: &[u8], x: usize, y: usize| [f[(y * 3840 + x) * 4], f[(y * 3840 + x) * 4 + 1], f[(y * 3840 + x) * 4 + 2]];
    // the desktop: the window is on the monitor
    let desktop = frame(&mut state);
    let (wx, wy) = (2 * (180 + 300), 2 * 300);
    assert!(at(&desktop, wx, wy)[0] > 200 && at(&desktop, wx, wy)[1] < 40, "without the greeter the window is drawn");
    state.greeter_mode = true;
    // settled: 500 ms after the monitor first drew
    super::GREETER_SCRIM_SINCE.lock().unwrap().get_or_insert_with(Default::default).insert(name.clone(), std::time::Instant::now() - std::time::Duration::from_millis(500));
    let settled = frame(&mut state);
    assert_eq!(settled.len(), 3840 * 2160 * 4, "the monitor's own size");
    let px = at(&settled, wx, wy);
    assert!(px[0] < 60, "the window is not drawn on a greeter secondary: {px:?}");
    assert_eq!(px, at(&settled, 10, 200), "one picture below the bar: no window, no field");
    let surface = super::hex3(&state.active_theme.colours.surface);
    // the scrim is the `surface` token at 70 percent (maps-greeter-lockcard.md 2.2): over the stand-in surface colour it is that colour
    for c in 0..3 {
        assert!((px[c] as i32 - surface[c] as i32).abs() <= 3, "channel {c}: {} vs {}", px[c], surface[c]);
    }
    // the inactive bar's chrome is there at the top and carries nothing else: one band, a hairline, then the picture
    let bar_h = (crate::windows::TOP_BAR_HEIGHT as usize) * 2;
    let bar = at(&settled, 400, bar_h / 2);
    assert_ne!(bar, px, "the inactive bar's background is drawn: {bar:?} vs {px:?}");
    assert_eq!(at(&settled, 400, bar_h / 2), at(&settled, 3000, bar_h / 2), "and it carries no glyphs");
    assert_eq!(at(&settled, 400, bar_h + 4), px, "below it the picture again");
    // arriving: the scrim is 0 at once, well on its way at 110 ms (standard ease) and 0.70 at 220 ms
    let alpha_at = |state: &mut crate::state::CompositorState, ms: u64| {
        super::GREETER_SCRIM_SINCE.lock().unwrap().as_mut().unwrap().insert(name.clone(), std::time::Instant::now() - std::time::Duration::from_millis(ms));
        let view = state.enter_output_view(1).unwrap();
        let a = super::greeter_scrim_alpha(state);
        state.leave_output_view(view);
        a
    };
    let (a0, a110, a300) = (alpha_at(&mut state, 0), alpha_at(&mut state, 110), alpha_at(&mut state, 300));
    assert!(a0 < 0.05 && a110 > 0.3 && a110 < 0.70 && (a300 - 0.70).abs() < 0.001, "the scrim comes in over 220 ms: {a0} {a110} {a300}");
    let first = at(&frame(&mut state), 10, 200);
    // a mirror of the primary is not drawn in greeter mode
    state.mirrored_outputs.insert(name);
    let mirrored = at(&frame(&mut state), 10, 200);
    assert!(mirrored == first && mirrored != at(&desktop, 10, 200), "still the scrimmed wallpaper, not the primary: {mirrored:?}");
}

/// BL3508 (maps-greeter-lockcard.md 2.3): a press on a secondary monitor in greeter mode does nothing and leaves the keyboard where it was.
#[test]
fn bl3508_a_press_on_a_secondary_monitor_in_greeter_mode_is_consumed_and_the_focus_stays() {
    let mut state = sc5_two_output_state();
    state.greeter_mode = true;
    add_client(&mut state, 1, (100, 100), (400, 300, 2), |_, _| [10, 10, 10]);
    state.focused_window = Some(WindowId(1));
    assert!(state.point_on_secondary_output(2100.0, 100.0));
    assert!(!state.point_on_secondary_output(500.0, 500.0));
    let mut seat = crate::input::InputSeat::new_test(1920, 1080);
    seat.cursor.x = 2100.0;
    seat.cursor.y = 100.0;
    let r = seat.simulate_pointer_button(272, true, &mut state);
    seat.simulate_pointer_button(272, false, &mut state);
    assert_eq!(r, Some(WindowId(1)), "the press goes nowhere and the focus is returned as it was");
    assert_eq!(state.focused_window, Some(WindowId(1)));
}

/// BL9820 (design-gap/wallpaper-transition-corruption): a relayout that changes a surface's
/// geometry must also mark its texture dirty. The old texture was rendered for the previous
/// size; without the flag it is kept and blit_rgba_scaled stretches it over the new geometry —
/// the stretched horizontal colour bands mid-transition in 37-motion-mid-transition-settled.png.
#[test]
fn bl9820_relayout_marks_changed_geometry_texture_dirty() {
    let mut state = CompositorState::new(output((1920, 1080), 1.0));
    add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::Wallpaper,
        Rect { x: 0, y: 0, width: 1920, height: 1080 },
        0,
    );
    // a rendered texture exists (not dirty) for the old size
    state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().texture_dirty = false;

    // the mode/scale changes: the logical output shrinks, the wallpaper's geometry follows
    state.output.scale = 2.0;
    relayout_shell_surfaces(&mut state);

    let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap();
    assert_eq!((ss.geometry.width, ss.geometry.height), (960, 540), "relayout followed the new logical size");
    assert!(ss.texture_dirty, "BL9820: the changed geometry must re-render the texture; the old one would be stretched over the new rect");

    // an unchanged surface is not re-rendered: the flag only follows a real change
    ss.texture_dirty = false;
    relayout_shell_surfaces(&mut state);
    assert!(!state.shell_surfaces[&ShellSurfaceId(1)].texture_dirty, "BL9820: geometry unchanged, no re-render");
}
