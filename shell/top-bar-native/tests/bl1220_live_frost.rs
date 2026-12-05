//! Actual bar process -> ARGB SHM -> Wayland import -> layered EGL composition.
//! Midtone contrast catches flattening hidden by a black/white-only fixture.
#[path = "fixtures/bl1400_live_chrome.rs"]
mod bl1400_live_chrome;

use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

// Live regressions own process-wide HOME/XDG variables.
static LIVE_SCENE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
}
fn background(s: &mut CompositorState, color: [u8; 4]) {
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: color.repeat(1280 * 720),
        },
    );
}
fn gpu() -> GpuCompositor {
    let ctx = GlContext::new(None).expect("BL1220 requires EGL");
    let target = OffscreenTarget::new(&ctx.gl, 1280, 720).unwrap();
    GpuCompositor::new(ctx, Target::Offscreen(target), (1280, 720), true).unwrap()
}
fn measure(
    s: &mut CompositorState,
    gpu: &mut GpuCompositor,
    id: ShellSurfaceId,
    label: &str,
) -> f64 {
    let surface = &s.shell_surfaces[&id];
    let rect = surface.geometry;
    let cb = surface.client_pixels.as_ref().unwrap().clone();
    measure_buffer(s, gpu, rect, &cb, label)
}
fn measure_buffer(
    s: &mut CompositorState,
    gpu: &mut GpuCompositor,
    rect: Rect,
    cb: &ClientBufferPixels,
    label: &str,
) -> f64 {
    assert_eq!(cb.scale, 1);
    let mut body = Vec::new();
    let mut sharp = Vec::new();
    for y in 3..cb.height.saturating_sub(3) {
        for x in (3..cb.width.saturating_sub(3)).step_by(7) {
            let i = ((y * cb.width + x) * 4) as usize;
            let (gx, gy) = (rect.x + x as i32, rect.y + y as i32);
            if gx < 0 || gy < 0 || gx >= 1280 || gy >= 720 {
                continue;
            }
            let dst = ((gy as u32 * 1280 + gx as u32) * 4) as usize;
            if (120..240).contains(&cb.pixels[i + 3]) && (label != "switcher" || y < 12) {
                body.push(dst);
            }
            if cb.pixels[i + 3] >= 254 {
                sharp.push(dst);
            }
        }
    }
    assert!(
        body.len() > 100,
        "{label}: actual committed buffer must contain translucent material (dark={}, alpha histogram {:?}, {}x{})",
        s.windows_dark,
        {
            let mut h = std::collections::BTreeMap::new();
            for p in cb.pixels.chunks_exact(4) { *h.entry(p[3]).or_insert(0usize) += 1; }
            let mut v: Vec<_> = h.into_iter().collect();
            v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            v.truncate(6);
            v
        },
        cb.width,
        cb.height
    );
    assert!(
        sharp.len() > 20,
        "{label}: actual text/icons must have sharp foreground coverage"
    );
    let (lo, hi) = ([36, 52, 76, 255], [84, 100, 124, 255]);
    background(s, lo);
    let before = gpu.blurs;
    gpu.frame(s, true, 0).unwrap();
    let low = gpu.read_offscreen().unwrap();
    assert!(
        gpu.layered_frames > 0,
        "{label}: production layered render path must run"
    );
    assert!(gpu.blurs > before, "{label}: actual GPU blur pass must run");
    background(s, hi);
    gpu.frame(s, true, 0).unwrap();
    let high = gpu.read_offscreen().unwrap();
    let cpu = capture_screenshot(s).unwrap();
    let mut deltas: Vec<f64> = body
        .iter()
        .map(|i| {
            [0.2126, 0.7152, 0.0722]
                .iter()
                .enumerate()
                .map(|(c, w)| w * (high[*i + c] as f64 - low[*i + c] as f64))
                .sum()
        })
        .collect();
    deltas.sort_by(f64::total_cmp);
    let median = deltas[deltas.len() / 2];
    let mismatches = body
        .iter()
        .filter(|i| (0..3).any(|c| high[**i + c].abs_diff(cpu[**i + c]) > 8))
        .count();
    assert!(
        mismatches * 100 <= body.len() * 2,
        "{label}: imported GPU material must match CPU ({mismatches}/{})",
        body.len()
    );
    let shifted = sharp
        .iter()
        .filter(|i| (0..3).any(|c| high[**i + c].abs_diff(low[**i + c]) > 2))
        .count();
    assert!(
        shifted * 100 <= sharp.len() * 2,
        "{label}: foreground text/icons must stay sharp and opaque"
    );
    eprintln!("BL1220 live {} {label}: {} material samples, {} foreground samples, GPU blur passes {}, midtone transmission {median:.2}/255 for 48/255 backdrop change",if s.windows_dark {"dark"} else {"light"},body.len(),sharp.len(),gpu.blurs-before);
    // A changing backdrop with an unchanged client commit must invalidate the
    // actual blur. Fine 4 px stripes should become intermediate material pixels,
    // rather than surviving as either uniform-backdrop endpoint.
    let mut stripes = Vec::with_capacity(1280 * 720 * 4);
    for _y in 0..720 {
        for x in 0..1280 {
            stripes.extend_from_slice(if (x / 4) % 2 == 0 { &lo } else { &hi });
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: stripes,
        },
    );
    gpu.frame(s, true, 0).unwrap();
    let striped = gpu.read_offscreen().unwrap();
    let luma = |image: &[u8], i: usize| {
        0.2126 * image[i] as f64 + 0.7152 * image[i + 1] as f64 + 0.0722 * image[i + 2] as f64
    };
    let valid: Vec<_> = body
        .iter()
        // BL1316: the bar is 0.88/0.90 chrome, so a 48/255 backdrop step transmits only ~5/255 through it (13/255 at 0.72)
        .filter(|i| luma(&high, **i) - luma(&low, **i) >= 4.0)
        .collect();
    let softened = valid
        .iter()
        .filter(|i| {
            let t =
                (luma(&striped, ***i) - luma(&low, ***i)) / (luma(&high, ***i) - luma(&low, ***i));
            (0.2..=0.8).contains(&t)
        })
        .count();
    assert!(valid.len() > 100 && softened * 100 >= valid.len() * 80,
        "{label}: fine backdrop detail must visibly blur while the client stays sharp ({softened}/{} material pixels softened)", valid.len());
    // Preserve broad backdrop shapes while suppressing the fine stripes.
    let boundary = rect.x + cb.width as i32 / 2;
    let mut contrasting = Vec::with_capacity(1280 * 720 * 4);
    for _y in 0..720 {
        for x in 0..1280 {
            let base = if x < boundary { 0u8 } else { 216 };
            let detail = if (x / 4) % 2 == 0 { 0 } else { 16 };
            contrasting.extend_from_slice(&[
                base + detail,
                base + detail + 4,
                base + detail + 8,
                255,
            ]);
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: contrasting,
        },
    );
    gpu.frame(s, true, 0).unwrap();
    let contrasted = gpu.read_offscreen().unwrap();
    let median_luma = |left: bool| {
        let mut values: Vec<_> = body
            .iter()
            .filter(|i| {
                let x = ((**i / 4) % 1280) as i32;
                if left {
                    x < boundary - 40
                } else {
                    x > boundary + 40
                }
            })
            .map(|i| luma(&contrasted, *i))
            .collect();
        assert!(
            values.len() > 20,
            "{label}: sample both sides of the contrasting wallpaper"
        );
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    let broad = median_luma(false) - median_luma(true);
    assert!(
        broad >= 20.0,
        "{label}: broad backdrop shapes must remain clearly visible ({broad:.2}/255)"
    );
    save_frame(s, label, "contrast", &contrasted);
    // BL1220 / dev: a bright wallpaper must retain its own broad shapes.
    // Black/white endpoints and sub-cap midtones both hid the highlight plateau.
    // Keep the actual native SHM commit unchanged while the backdrop changes.
    background(s, [160, 160, 160, 255]);
    gpu.frame(s, true, 0).unwrap();
    let bright_low = gpu.read_offscreen().unwrap();
    background(s, [240, 240, 240, 255]);
    gpu.frame(s, true, 0).unwrap();
    let bright_high = gpu.read_offscreen().unwrap();
    let bright_cpu = capture_screenshot(s).unwrap();
    let mut highlights: Vec<_> = body
        .iter()
        .map(|i| luma(&bright_high, *i) - luma(&bright_low, *i))
        .collect();
    highlights.sort_by(f64::total_cmp);
    let highlight_delta = highlights[highlights.len() / 2];
    eprintln!("BL1220 bright wallpaper dark={} {label}: {highlight_delta:.2}/255 transmission for an 80/255 highlight change", s.windows_dark);
    // BL1316/BL1400 (owner, later): the bar is the 0.88 / 0.90 chrome material, so an 80/255 highlight change can only
    // transmit 9.6 / 8.0 of 255 through it; popovers keep the 12/255 floor
    let need = if label.contains("top bar") { 6.0 } else { 12.0 };
    assert!(highlight_delta >= need,
        "{label}: bright wallpaper shapes must remain visibly transmitted, got {highlight_delta:.2}/255 (need {need}), dark={}", s.windows_dark);
    let bright_mismatches = body
        .iter()
        .filter(|i| (0..3).any(|c| bright_high[**i + c].abs_diff(bright_cpu[**i + c]) > 8))
        .count();
    assert!(
        bright_mismatches * 100 <= body.len() * 2,
        "{label}: bright GPU material must match CPU"
    );
    let softened_text = sharp
        .iter()
        .filter(|i| (0..3).any(|c| bright_high[**i + c].abs_diff(bright_low[**i + c]) > 2))
        .count();
    assert!(
        softened_text * 100 <= sharp.len() * 2,
        "{label}: changing bright wallpaper must not soften or recolour foreground glyphs"
    );
    // A single bright, detailed wallpaper is also composed, rather than proving
    // transmission only by swapping uniform backgrounds between frames.
    let mut bright_pattern = Vec::with_capacity(1280 * 720 * 4);
    for _y in 0..720 {
        for x in 0..1280 {
            let base = if x < boundary { 160u8 } else { 232u8 };
            let detail = if (x / 4) % 2 == 0 { 0 } else { 8 };
            bright_pattern.extend_from_slice(&[base + detail, base + detail, base + detail, 255]);
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: bright_pattern,
        },
    );
    gpu.frame(s, true, 0).unwrap();
    let bright_frame = gpu.read_offscreen().unwrap();
    let mut halves = [Vec::new(), Vec::new()];
    for i in &body {
        let x = ((*i / 4) % 1280) as i32;
        if x < boundary - 40 {
            halves[0].push(luma(&bright_frame, *i));
        }
        if x > boundary + 40 {
            halves[1].push(luma(&bright_frame, *i));
        }
    }
    for half in &mut halves {
        assert!(half.len() > 20);
        half.sort_by(f64::total_cmp);
    }
    let bright_shapes = halves[1][halves[1].len() / 2] - halves[0][halves[0].len() / 2];
    assert!(
        bright_shapes >= need, // BL1316 floor for the bar, see above
        "{label}: broad shapes in one bright wallpaper disappeared ({bright_shapes:.2}/255)"
    );
    // Fine detail must remain smoothed within each half (the 4 px stripes).
    let fine: Vec<_> = body
        .iter()
        .filter(|i| {
            let x = ((**i / 4) % 1280) as i32;
            let local_x = x - rect.x;
            let local_y = ((**i / 4) / 1280) as i32 - rect.y;
            let in_source = local_x >= 0 && local_y >= 0 && local_x + 1 < cb.width as i32;
            let plain_pair = in_source && {
                let source = (local_y as usize * cb.width as usize + local_x as usize) * 4;
                cb.pixels[source..source + 4] == cb.pixels[source + 4..source + 8]
            };
            // Exclude foreground glyph edges: those are required to stay sharp.
            x.abs_diff(boundary) > 60 && (**i / 4) % 1280 < 1275 && plain_pair
        })
        .map(|i| (luma(&bright_frame, *i) - luma(&bright_frame, *i + 4)).abs())
        .collect();
    assert!(
        fine.len() > 100,
        "{label}: require actual flat material samples for bright-detail blur"
    );
    assert!(
        fine.iter().filter(|d| **d <= 6.0).count() * 100 >= fine.len() * 98, // 2 levels plus the glass's static grain (depth-text-glass.md 4.2)
        "{label}: bright wallpaper fine detail must be blurred beneath the sharp client"
    );
    save_frame(s, label, "bright-shapes-cx10", &bright_frame);
    let mut reversed = Vec::with_capacity(1280 * 720 * 4);
    for _y in 0..720 {
        for x in 0..1280 {
            let base = if x < boundary { 232u8 } else { 160u8 };
            let detail = if (x / 4) % 2 == 0 { 0 } else { 8 };
            reversed.extend_from_slice(&[base + detail, base + detail, base + detail, 255]);
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: reversed,
        },
    );
    gpu.frame(s, true, 0).unwrap();
    save_frame(
        s,
        label,
        "bright-reversed-cx10",
        &gpu.read_offscreen().unwrap(),
    );
    // Visual evidence uses the wallpaper actually shipped as default, not the
    // high-frequency diagnostic pattern. The real client buffer stays unchanged.
    let decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!(
        "../../../compositor/assets/wallpapers/aurora.png"
    )));
    let mut reader = decoder.read_info().unwrap();
    let mut decoded = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut decoded).unwrap();
    assert!(matches!(
        info.color_type,
        png::ColorType::Rgb | png::ColorType::Rgba
    ));
    let channels = info.color_type.samples();
    let mut wallpaper = Vec::with_capacity(1280 * 720 * 4);
    for y in 0..720 {
        for x in 0..1280 {
            let i = (((y as u64 * info.height as u64 / 720) * info.width as u64
                + x as u64 * info.width as u64 / 1280) as usize)
                * channels;
            wallpaper.extend_from_slice(&[decoded[i], decoded[i + 1], decoded[i + 2], 255]);
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: wallpaper,
        },
    );
    gpu.frame(s, true, 0).unwrap();
    let actual_wallpaper = gpu.read_offscreen().unwrap();
    save_frame(s, label, "aurora", &actual_wallpaper);

    median
}

fn save_frame(s: &CompositorState, label: &str, backdrop: &str, frame: &[u8]) {
    let file = std::fs::File::create(format!(
        "/tmp/pc1-cx5-bl1220-live-{}-{}-{backdrop}.png",
        if s.windows_dark { "dark" } else { "light" },
        label.replace(' ', "-")
    ))
    .unwrap();
    let mut encoder = png::Encoder::new(file, 1280, 720);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(frame)
        .unwrap();
}

#[test]
fn bl1220_actual_native_shell_surfaces_transmit_midtone_wallpaper_on_gpu_in_both_modes() {
    let _guard = LIVE_SCENE_LOCK.lock().unwrap();
    for dark in [true, false] {
        run_live_scene(dark);
    }
}
fn run_live_scene(dark: bool) {
    run_scene(dark, false);
}

#[test]
fn bl1227_visible_frost_on_all_five_surfaces_over_bright_detailed_wallpaper() {
    let _guard = LIVE_SCENE_LOCK.lock().unwrap();
    for dark in [true, false] {
        run_scene(dark, true);
    }
}

fn run_scene(dark: bool, check_decorations: bool) {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _environment = Environment(
        [
            "XDG_RUNTIME_DIR",
            "HOME",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|key| (key, sankasi_env::var_os(key)))
        .collect(),
    );
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
    std::fs::write(
        root.path().join(".config/sankasi/desktop.json"),
        serde_json::json!({"theme_mode": if dark { "dark" } else { "light" }, "theme":{"reduce_motion":true}}).to_string(),
    )
    .unwrap();
    let cfg = OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    };
    let mut s = CompositorState::new(cfg.clone());
    s.display_modes.reduced_motion = true;
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    let theme = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    s.active_theme.colours.surface = format!(
        "#{:02X}{:02X}{:02X}",
        theme.panel[0], theme.panel[1], theme.panel[2]
    );
    s.active_theme.colours.on_surface =
        format!("#{:02X}{:02X}{:02X}", theme.fg[0], theme.fg[1], theme.fg[2]);
    s.cursor_position = (1270.0, 710.0);
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(122000),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        },
        0,
        0,
        None,
        String::new(),
    );
    background(&mut s, [36, 52, 76, 255]);
    let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
    // The private fixture socket grants this uninstalled test binary the shell
    // identity normally granted to the installed native bar executable.
    socket.shell_filter_off_for_tests();
    let log = root.path().join("bar.log");
    let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let mut child = Process(child);
    let until = Instant::now() + Duration::from_secs(30);
    let bar = loop {
        pump(&mut socket, &mut s);
        if let Some(surface) = s.shell_surfaces.values().find(|surface| {
            surface.kind == ShellKind::TopBar
                && surface.client_pixels.as_ref().is_some_and(|cb| {
                    cb.pixels
                        .chunks_exact(4)
                        // depth-text-glass.md 4.1: the bar is the chrome material, tint alpha 0.72 dark / 0.78 light
                        .filter(|p| p[3] == if dark { 184 } else { 199 })
                        .count()
                        > 100
                })
        }) {
            break surface.id;
        }
        assert!(
            Instant::now() < until && child.0.try_wait().unwrap().is_none(),
            "actual bar must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut g = gpu();
    let bar_transmission = measure(&mut s, &mut g, bar, "top bar");
    // A real pointer press on the native public layout opens the production launcher.
    let mut layout = sankasi_top_bar_native::bar::BarLayout::new();
    layout.compute(
        1280.0,
        28.0,
        &[],
        "Sankasi OS",
        &|text| text.len() as f32 * 7.0,
        0,
        "us",
        &["us".into()],
        sankasi_top_bar_native::bar::ClockFormat::TwentyFour,
    );
    let (_, x, _, width) = layout
        .elements
        .iter()
        .find(|(element, ..)| matches!(element, sankasi_top_bar_native::bar::Element::AppGrid))
        .unwrap();
    let x = (x + width / 2.0) as f64;
    // Harness: a press that lands before the bar has bound its pointer and painted its first frames is lost (the
    // launcher then never opens or commits an empty buffer), so let the production bar settle first.
    let ready = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < ready {
        pump(&mut socket, &mut s);
        std::thread::sleep(Duration::from_millis(5));
    }
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x110, true)));
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x110, false)));
    let until = Instant::now() + Duration::from_secs(15);
    let popup = loop {
        pump(&mut socket, &mut s);
        if let Some(surface) = s.shell_surfaces.values().find(|surface| {
            surface.namespace == "sankasi-launcher"
                && surface.client_pixels.as_ref().is_some_and(|cb| cb.pixels.chunks_exact(4).any(|p| p[3] > 0))
        }) {
            break surface.id;
        }
        assert!(
            Instant::now() < until,
            "actual launcher must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    // Let the production open transition settle; continue serving its frame requests.
    let settled = Instant::now() + Duration::from_millis(400);
    while Instant::now() < settled {
        pump(&mut socket, &mut s);
        std::thread::sleep(Duration::from_millis(5));
    }
    let launcher_transmission = measure(&mut s, &mut g, popup, "launcher");
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x111, true)));
    socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x111, false)));
    let until = Instant::now() + Duration::from_secs(15);
    let menu = loop {
        pump(&mut socket, &mut s);
        if let Some(surface) = s.shell_surfaces.values().find(|surface| {
            surface.namespace == "sankasi-hub-menu" && surface.client_pixels.is_some()
        }) {
            break surface.id;
        }
        assert!(
            Instant::now() < until,
            "actual workspace popover must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let settled = Instant::now() + Duration::from_millis(400);
    while Instant::now() < settled {
        pump(&mut socket, &mut s);
        std::thread::sleep(Duration::from_millis(5));
    }
    let popover_transmission = measure(&mut s, &mut g, menu, "popover");
    for n in 1..=3 {
        sankasi_compositor::windows::add_window(
            &mut s,
            sankasi_compositor::state::WindowId(n),
            format!("Drawing {n}"),
            Rect {
                x: 10,
                y: 50,
                width: 80,
                height: 60,
            },
            format!("bl1220-{n}"),
        );
    }
    s.motion.active.clear();
    sankasi_compositor::windows::switcher_step(&mut s, false, false);
    let (rect, pixels, width, height) =
        sankasi_compositor::shell::switcher::panel_image(&s, 1280, 720, 1).unwrap();
    let switcher_transmission = measure_buffer(
        &mut s,
        &mut g,
        rect,
        &ClientBufferPixels {
            width,
            height,
            scale: 1,
            pixels,
        },
        "switcher",
    );
    for (name, value) in [
        ("bar", bar_transmission),
        ("launcher", launcher_transmission),
        ("popover", popover_transmission),
        ("switcher", switcher_transmission),
    ] {
        // BL1316/BL1400: the bar's approved chrome tint is 0.88 / 0.90, which passes 12 % / 10 % of a 48/255 step (5.8 / 4.8)
        let floor = if name == "bar" { 4.0 } else { 8.0 }; // 10 before the switcher's saturation 0.85 (depth-text-glass.md 4.1)
        assert!(value >= floor, "BL1220: {name} must transmit ordinary wallpaper contrast, not just artificial black/white extremes: {value:.2}/255 (need {floor})");
    }
    if check_decorations {
        measure_default_decorations(&mut s, &mut g);
    }
}

// Unlike the older BL639 fixtures, keep the production default opacity. A
// hand-set bar alpha would hide a default-theme/deployment regression in SSD.
fn measure_default_decorations(s: &mut CompositorState, gpu: &mut GpuCompositor) {
    use sankasi_compositor::{ssd, state::WindowId, windows};
    s.switcher = None;
    s.shell_surfaces
        .retain(|_, surface| surface.kind != ShellKind::Launcher);
    let id = WindowId(122700);
    let rect = Rect {
        x: 250,
        y: 250,
        width: 760,
        height: 300,
    };
    windows::add_window(s, id, "Terminal".into(), rect, "sankasi-terminal".into());
    let win = s.windows.get_mut(&id).unwrap();
    win.geometry = rect;
    win.maximized = false;
    win.chrome = true;
    win.client_pixels = Some(ClientBufferPixels {
        width: rect.width,
        height: rect.height,
        scale: 1,
        pixels: [20, 24, 32, 255].repeat((rect.width * rect.height) as usize),
    });
    windows::activate(s, id);
    s.motion.active.clear();
    for window in s.windows.values_mut() {
        window.focus_t = None;
        window.focus_from = None;
    }
    let title = ssd::titlebar_rect(&s.windows[&id]);
    let positions: Vec<_> = (title.y + 8..title.y + 18)
        .flat_map(|y| {
            (title.x + 150..title.x + title.width as i32 - 40)
                .map(move |x| ((y as u32 * 1280 + x as u32) * 4) as usize)
        })
        .collect();
    let buttons = ssd::button_rects(&s.windows[&id]);
    let frame = |s: &mut CompositorState, g: &mut GpuCompositor| {
        let cpu = capture_screenshot(s).unwrap();
        g.frame(s, true, 0).unwrap();
        [cpu, g.read_offscreen().unwrap()]
    };
    background(s, [160, 160, 160, 255]);
    let low = frame(s, gpu);
    background(s, [240, 240, 240, 255]);
    let high = frame(s, gpu);
    let luma = |image: &[u8], i: usize| {
        0.2126 * image[i] as f64 + 0.7152 * image[i + 1] as f64 + 0.0722 * image[i + 2] as f64
    };
    for renderer in 0..2 {
        let delta = positions
            .iter()
            .map(|i| luma(&high[renderer], *i) - luma(&low[renderer], *i))
            .sum::<f64>()
            / positions.len() as f64;
        // BL1316: the default SSD opacity follows the chrome token (0.88 dark / 0.90 light): an 80/255 step transmits <= 9.6/255
        assert!(delta>=4.0,"BL1227: default SSD must visibly transmit bright wallpaper (renderer={renderer} dark={} delta={delta})",s.windows_dark);
        for button in buttons {
            let i = (((button.y + button.height as i32 / 2) as u32 * 1280
                + (button.x + button.width as i32 / 2) as u32)
                * 4) as usize;
            assert_eq!(
                &low[renderer][i..i + 3],
                &high[renderer][i..i + 3],
                "SSD controls must remain sharp, opaque and independent of the backdrop"
            );
        }
        eprintln!(
            "BL1227 default SSD dark={} renderer={renderer} bright transmission={delta:.2}/255",
            s.windows_dark
        );
    }
    let boundary = title.x + title.width as i32 / 2;
    let mut pattern = Vec::with_capacity(1280 * 720 * 4);
    for _ in 0..720 {
        for x in 0..1280 {
            let value =
                if x < boundary { 160u8 } else { 232u8 } + if x / 4 % 2 == 0 { 0 } else { 8 };
            pattern.extend_from_slice(&[value, value, value, 255]);
        }
    }
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels: pattern,
        },
    );
    let spatial = frame(s, gpu);
    for renderer in 0..2 {
        let mut halves = [Vec::new(), Vec::new()];
        let mut detail = Vec::new();
        for i in &positions {
            let x = (*i / 4 % 1280) as i32;
            if x < boundary - 80 {
                halves[0].push(luma(&spatial[renderer], *i));
            }
            if x > boundary + 80 {
                halves[1].push(luma(&spatial[renderer], *i));
            }
            if (x - boundary).abs() > 120 {
                detail
                    .push((luma(&spatial[renderer], *i) - luma(&spatial[renderer], *i + 4)).abs());
            }
        }
        let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len() as f64;
        assert!(
            mean(&halves[1]) - mean(&halves[0]) >= 3.0, // BL1316 chrome-token SSD opacity: a 72/255 step transmits ~5 (was 25 % -> 18)
            "BL1227: default SSD must retain spatial bright shapes (renderer {renderer}: {:.2}/255)", mean(&halves[1]) - mean(&halves[0])
        );
        assert!(
            detail.len() > 100
                && detail.iter().filter(|d| **d <= 2.0).count() * 100 >= detail.len() * 95,
            "BL1227: fine bright detail must blur underneath SSD controls"
        );
    }
    save_frame(s, "bl1227-ssd", "bright-detailed", &spatial[1]);
}
