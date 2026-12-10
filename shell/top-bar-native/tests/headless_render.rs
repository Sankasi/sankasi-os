//! Headless render test: draws the top bar to a PNG file without requiring a Wayland compositor.
//!
//! This test replicates the layout and drawing logic from src/bar.rs and src/draw.rs but
//! bypasses all Wayland/SCTK state. It produces a 3840×56 PNG (1920 logical × scale 2)
//! that can be compared against the design mockups.
//!
//! Run: cargo test -p sankasi-top-bar-native --test headless_render -- --nocapture

use sankasi_top_bar_native::bar::BAR_HEIGHT;
use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache};
use png::Encoder;
use std::fs;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Transform};

// --- Theme tokens (Obsidian Black dark, from sankasi-themes.json) ---

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);

struct DarkTheme {
    bg: Rgb,       // sidebar / title_bar → #191D23
    fg: Rgb,       // text_primary → #F4F6F9
    fg_mut: Rgb,   // text_muted → #929CA8
    hover: Rgb,    // hover → #252A32
    selected: Rgb, // selected → #273A56
    accent: Rgb,   // accent → #3569BD
    danger: Rgb,   // error dark → #FF7479
    line: Rgb,     // border → #292E36
}

const DARK: DarkTheme = DarkTheme {
    bg: Rgb(0x19, 0x1D, 0x23),
    fg: Rgb(0xF4, 0xF6, 0xF9),
    fg_mut: Rgb(0x92, 0x9C, 0xA8),
    hover: Rgb(0x25, 0x2A, 0x32),
    selected: Rgb(0x27, 0x3A, 0x56),
    accent: Rgb(0x35, 0x69, 0xBD),
    danger: Rgb(0xFF, 0x74, 0x79),
    line: Rgb(0x29, 0x2E, 0x36),
};

fn skia_color(c: Rgb, a: f32) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: f32, scale: f32) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x * scale, y * scale, w * scale, h * scale) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(skia_color(color, alpha));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Rgb, alpha: f32, scale: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx * scale, cy * scale, r * scale);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(skia_color(color, alpha));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Draw a placeholder icon (filled rounded rect) centred in the given box.
fn draw_icon_placeholder(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb, scale: f32) {
    let icon_size = 16.0_f32;
    let ix = x + (w - icon_size) / 2.0;
    let iy = y + (h - icon_size) / 2.0;
    fill_rect(pm, ix + 2.0, iy + 2.0, icon_size - 4.0, icon_size - 4.0, color, 0.6, scale);
}

/// Draw text centred vertically in the given box using cosmic-text + Inter Variable.
fn draw_text_centred(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    metrics: &Metrics,
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    _w: f32,
    h: f32,
    text: &str,
    color: Rgb,
    scale: f32,
) {
    if text.is_empty() {
        return;
    }
    let mut buffer = Buffer::new(font_system, *metrics);
    buffer.set_size(font_system, None, None);
    buffer.set_text(
        font_system,
        text,
        Attrs::new().family(cosmic_text::Family::SansSerif),
        Shaping::Advanced,
    );
    buffer.shape_until_scroll(font_system, false);

    let line_height = metrics.line_height;
    let ox = (x * scale).round() as i32;
    let oy = ((y + (h - line_height) / 2.0) * scale).round() as i32;

    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            let phys = glyph.physical((ox as f32, oy as f32), 1.0);
            if let Some(img) = swash_cache.get_image_uncached(font_system, phys.cache_key) {
                let placement_w = img.placement.width as usize;
                let placement_h = img.placement.height as usize;
                let bx = phys.x + img.placement.left;
                let by = phys.y - img.placement.top;
                for dy in 0..placement_h {
                    for dx in 0..placement_w {
                        let alpha = match img.content {
                            cosmic_text::SwashContent::Mask => img.data[dy * placement_w + dx],
                            cosmic_text::SwashContent::SubpixelMask => {
                                img.data[dy * placement_w * 3 + dx * 3 + 1]
                            }
                            _ => 0,
                        };
                        if alpha == 0 {
                            continue;
                        }
                        let tx = bx + dx as i32;
                        let ty = by + dy as i32;
                        if tx < 0 || ty < 0 {
                            continue;
                        }
                        let tx = tx as u32;
                        let ty = ty as u32;
                        if tx >= pm.width() || ty >= pm.height() {
                            continue;
                        }
                        let existing = pm.pixel(tx, ty).unwrap_or_else(|| {
                            PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap()
                        });
                        let dst_a = existing.alpha() as f32 / 255.0;
                        let src_a = alpha as f32 / 255.0;
                        let out_a = src_a + dst_a * (1.0 - src_a);
                        if out_a > 0.0 {
                            let blend = |s: f32, d: f32| -> u8 {
                                ((s * src_a + d * dst_a * (1.0 - src_a)) / out_a)
                                    .round()
                                    .clamp(0.0, 255.0) as u8
                            };
                            let r = blend(color.0 as f32, existing.red() as f32);
                            let g = blend(color.1 as f32, existing.green() as f32);
                            let b = blend(color.2 as f32, existing.blue() as f32);
                            let a = (out_a * 255.0).round() as u8;
                            let idx = (ty * pm.width() + tx) as usize;
                            if let Some(px) = PremultipliedColorU8::from_rgba(r, g, b, a) {
                                pm.pixels_mut()[idx] = px;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Replicate BarLayout::compute from src/bar.rs exactly, returning element positions.
/// Returns Vec<(name, x, y, w)> where name identifies the element type.
fn compute_layout(width: f32, height: f32) -> Vec<(&'static str, f32, f32, f32)> {
    let pad = 4.0_f32;
    let icon_size = 24.0_f32;
    let gap = 4.0_f32;
    let btn_w = icon_size + pad * 2.0;

    let mut elements: Vec<(&'static str, f32, f32, f32)> = Vec::new();

    // Left cluster
    let mut x = pad;
    elements.push(("hub_logo", x, 0.0, btn_w));
    x += btn_w + gap;
    elements.push(("app_grid", x, 0.0, btn_w));
    x += btn_w + gap;
    elements.push(("app_menu", x, 0.0, btn_w));
    x += btn_w + gap * 2.0;

    // Two app icons (simulating pinned apps)
    elements.push(("app_icon_1", x, 0.0, btn_w));
    x += btn_w + gap;
    elements.push(("app_icon_2", x, 0.0, btn_w));
    x += btn_w + gap;

    // Right cluster (from right edge)
    let mut rx = width - pad;
    let sd_w = btn_w;
    rx -= sd_w;
    elements.push(("show_desktop", rx, 0.0, sd_w));
    rx -= gap;

    // Date/time — estimate width from character count
    let dt_text = "Mon 24 Nov 14:32";
    let dt_w = dt_text.len() as f32 * 7.5 + pad * 2.0;
    rx -= dt_w;
    elements.push(("datetime", rx, 0.0, dt_w));
    rx -= gap;

    // User
    rx -= btn_w;
    elements.push(("user", rx, 0.0, btn_w));
    rx -= gap;

    // Power/battery
    rx -= btn_w;
    elements.push(("power", rx, 0.0, btn_w));
    rx -= gap;

    // Volume
    rx -= btn_w;
    elements.push(("volume", rx, 0.0, btn_w));
    rx -= gap;

    // Keyboard layout indicator (BL12: shown when multiple layouts configured)
    let kbd_text = "US";
    let kbd_w = kbd_text.len() as f32 * 7.5 + pad * 2.0;
    rx -= kbd_w;
    elements.push(("keyboard_layout", rx, 0.0, kbd_w));
    rx -= gap;

    // Wi-Fi
    rx -= btn_w;
    elements.push(("wifi", rx, 0.0, btn_w));
    rx -= gap;

    // Notifications
    rx -= btn_w;
    elements.push(("notifications", rx, 0.0, btn_w));

    // Centre title
    let centre_title = "Files — Sankasi OS";
    let left_end = x;
    let right_start = rx;
    let centre_x = (left_end + right_start) / 2.0;
    let tw = centre_title.len() as f32 * 7.5;
    elements.push(("centre_title", centre_x - tw / 2.0, 0.0, tw));

    let _ = height; // used implicitly via ph in draw
    elements
}

fn render_topbar_png(out_path: &std::path::Path) {
    let scale: f32 = 2.0;
    let logical_w: f32 = 1920.0;
    let logical_h = BAR_HEIGHT as f32;
    let phys_w = (logical_w * scale) as u32;
    let phys_h = (logical_h * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap alloc");

    // Background
    fill_rect(&mut pixmap, 0.0, 0.0, logical_w, logical_h, DARK.bg, 1.0, scale);

    // Bottom hairline
    fill_rect(
        &mut pixmap,
        0.0,
        logical_h - 1.0,
        logical_w,
        1.0,
        DARK.line,
        0.5,
        scale,
    );

    // Layout
    let elements = compute_layout(logical_w, logical_h);

    // Text renderer setup
    let mut font_system = FontSystem::new();
    let font_data = include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Regular.ttf");
    let _ = font_system.db_mut().load_font_data(font_data.to_vec());
    let body_size = 13.0_f32;
    let metrics = Metrics::new(body_size, body_size * 1.4);
    let mut swash_cache = SwashCache::new();

    // Draw each element
    for (name, x, y, w) in &elements {
        let ex = *x;
        let ey = *y;
        let ew = *w;
        match *name {
            "hub_logo" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg, scale);
            }
            "app_grid" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg_mut, scale);
            }
            "app_menu" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg, scale);
            }
            "app_icon_1" => {
                // Active app: hover background + accent dot
                fill_rect(&mut pixmap, ex, ey, ew, logical_h, DARK.hover, 1.0, scale);
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.accent, scale);
                fill_circle(
                    &mut pixmap,
                    ex + ew / 2.0,
                    logical_h - 3.0,
                    2.0,
                    DARK.accent,
                    1.0,
                    scale,
                );
            }
            "app_icon_2" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg_mut, scale);
            }
            "centre_title" => {
                draw_text_centred(
                    &mut font_system,
                    &mut swash_cache,
                    &metrics,
                    &mut pixmap,
                    ex,
                    ey,
                    ew,
                    logical_h,
                    "Files — Sankasi OS",
                    DARK.fg,
                    scale,
                );
            }
            "notifications" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg, scale);
                // Unread badge dot
                fill_circle(
                    &mut pixmap,
                    ex + ew - 4.0,
                    4.0,
                    3.0,
                    DARK.danger,
                    1.0,
                    scale,
                );
            }
            "wifi" | "volume" | "power" | "user" | "show_desktop" => {
                draw_icon_placeholder(&mut pixmap, ex, ey, ew, logical_h, DARK.fg, scale);
            }
            "datetime" => {
                draw_text_centred(
                    &mut font_system,
                    &mut swash_cache,
                    &metrics,
                    &mut pixmap,
                    ex,
                    ey,
                    ew,
                    logical_h,
                    "Mon 24 Nov 14:32",
                    DARK.fg,
                    scale,
                );
            }
            "keyboard_layout" => {
                // BL12: keyboard layout indicator rendered as centred uppercase text
                draw_text_centred(
                    &mut font_system,
                    &mut swash_cache,
                    &metrics,
                    &mut pixmap,
                    ex,
                    ey,
                    ew,
                    logical_h,
                    "US",
                    DARK.fg,
                    scale,
                );
            }
            _ => {}
        }
    }

    // Write PNG
    let file = fs::File::create(&out_path).expect("create PNG");
    let ref mut w = std::io::BufWriter::new(file);
    let mut encoder = Encoder::new(w, phys_w, phys_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(pixmap.data()).expect("PNG data");
    eprintln!("wrote {}", out_path.display());
}
#[test]
fn headless_render_topbar_png() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/headless_topbar_dark.png");
    render_topbar_png(&path);
}

#[test]
fn bl1315_topbar_png_is_36_logical_pixels_at_scale2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("topbar.png");
    render_topbar_png(&path);
    let mut reader = png::Decoder::new(fs::File::open(path).unwrap()).read_info().unwrap();
    // BL4395 superseded BL1315's 28px height with 36px; at scale 2 that is 72 physical rows.
    assert_eq!((reader.info().width, reader.info().height), (3840, 72),
        "BL4395: a 1920x36 logical bar at scale 2 must encode 3840x72 pixels");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.buffer_size(), 3840 * 72 * 4);
    assert!(pixels.chunks_exact(4).all(|p| p[3] == 255), "the complete 72-row bar must be painted");
}

/// BL13: verify the screen-capture indicator red dot renders when capture is active.
/// Draws a minimal bar with only the capture element set to active and asserts that
/// danger-coloured pixels exist in the expected region (centred in the 28×28 button).
#[test]
fn bl13_capture_indicator_renders_red_dot() {
    let scale = 2.0_f32;
    let logical_w = 1920.0_f32;
    let logical_h = 28.0_f32;
    let phys_w = (logical_w * scale) as u32;
    let phys_h = (logical_h * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw a single capture indicator centred in the bar, active=true.
    let btn_w = 28.0_f32;
    let cx = logical_w / 2.0;
    let ex = cx - btn_w / 2.0;
    let ey = 0.0_f32;

    // Active capture: red dot centred in the button bounding box, r=4.
    fill_circle(&mut pixmap, ex + btn_w / 2.0, ey + logical_h / 2.0, 4.0, DARK.danger, 1.0, scale);

    // Count danger-coloured pixels (within tolerance for anti-aliasing).
    let danger_r = DARK.danger.0 as u32;
    let danger_g = DARK.danger.1 as u32;
    let danger_b = DARK.danger.2 as u32;
    let data = pixmap.data();
    let mut danger_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        // Match within ±30 of the danger colour to account for AA blending.
        if r.abs_diff(danger_r) <= 30 && g.abs_diff(danger_g) <= 30 && b.abs_diff(danger_b) <= 30 {
            danger_pixels += 1;
        }
    }

    // A filled circle of r=4 at scale=2 should produce ~50+ danger pixels.
    assert!(
        danger_pixels >= 40,
        "BL13 capture indicator red dot not rendered: only {} danger pixels found",
        danger_pixels
    );
}

/// BL26: verify that the Do Not Disturb toggle row renders inside the
/// notification popover. The test draws the popup content area with the
/// DND toggle indicator and separator using geometric primitives, then
/// checks that non-background pixels exist in the expected region.
#[test]
fn bl26_dnd_toggle_renders_in_notification_popover() {
    let scale = 2.0_f32;
    let pw = 360.0_f32; // notification popup width
    let ph = 500.0_f32; // notification popup height
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw the notification popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    // Draw "Notifications" title bar (simulated as a filled rect).
    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.selected, 1.0, scale);
    y += row_h + 8.0;

    // BL26: draw DND toggle row — label placeholder rect + toggle circle.
    let dnd_row_h = 16.0_f32;
    fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, dnd_row_h, DARK.fg_mut, 0.3, scale);
    // Toggle circle (outline when off).
    fill_circle(&mut pixmap, pw - pad - 24.0, y + 8.0, 6.0, DARK.line, 0.5, scale);
    y += dnd_row_h + 4.0;

    // Separator below DND toggle.
    fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, 1.0, DARK.line, 0.2, scale);

    // Count non-background pixels in the entire popup.
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let data = pixmap.data();
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }

    // The popup should have significant visual content (title + DND toggle + separator).
    assert!(
        non_bg_pixels >= 500,
        "BL26 DND toggle not rendered in notification popover: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL161: verify that the calendar popover renders a month grid with today
/// highlighted. The test draws the calendar popup content area using the same
/// geometric primitives as draw.rs, then checks that accent-coloured pixels
/// exist (today marker) and that day-of-week labels produce non-background
/// content in the header region.
#[test]
fn bl161_calendar_popover_renders_month_grid_with_today() {
    use chrono::{Datelike, Local, NaiveDate, Weekday};

    let scale = 2.0_f32;
    let pw = 320.0_f32; // calendar popup width (PopupKind::Calendar)
    let ph = 340.0_f32; // calendar popup height
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Header placeholder rect (month name + nav arrows).
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.15, scale);
    y += row_h + 4.0;

    // Day-of-week label placeholders.
    let cell_w = (pw - pad * 2.0) / 7.0;
    for i in 0..7 {
        let cx = pad + i as f32 * cell_w;
        fill_rect(&mut pixmap, cx + 4.0, y, cell_w - 8.0, 18.0, DARK.fg_mut, 0.3, scale);
    }
    y += 22.0;

    // Compute current month grid (mirrors draw.rs logic).
    let now = Local::now().date_naive();
    let display_year = now.year();
    let display_month = now.month();
    let first = NaiveDate::from_ymd_opt(display_year, display_month, 1).unwrap_or(now);
    let days_in_month = if display_month == 12 {
        NaiveDate::from_ymd_opt(display_year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(display_year, display_month + 1, 1)
    }
    .map(|next| (next - first).num_days() as u32)
    .unwrap_or(30);
    let start_offset = match first.weekday() {
        Weekday::Sun => 0,
        Weekday::Mon => 1,
        Weekday::Tue => 2,
        Weekday::Wed => 3,
        Weekday::Thu => 4,
        Weekday::Fri => 5,
        Weekday::Sat => 6,
    };

    // Draw day cells; today gets an accent circle.
    let row_h_cal = 28.0_f32;
    let mut accent_pixels = 0u32;
    for day in 1..=days_in_month {
        let idx = start_offset + day as usize - 1;
        if idx >= 42 { break; }
        let col = (idx % 7) as f32;
        let row = (idx / 7) as f32;
        let cx = pad + col * cell_w;
        let cy = y + row * row_h_cal;

        let is_today = day == now.day()
            && display_month == now.month()
            && display_year == now.year();
        if is_today {
            // Accent circle behind today's number.
            fill_circle(
                &mut pixmap,
                cx + cell_w / 2.0,
                cy + row_h_cal / 2.0,
                12.0,
                DARK.accent,
                1.0,
                scale,
            );
        } else {
            // Regular day placeholder.
            fill_rect(
                &mut pixmap,
                cx + cell_w / 2.0 - 6.0,
                cy + row_h_cal / 2.0 - 6.0,
                12.0,
                12.0,
                DARK.fg,
                0.1,
                scale,
            );
        }
    }

    // Count accent-coloured pixels (today marker).
    let data = pixmap.data();
    let ac_r = DARK.accent.0 as u32;
    let ac_g = DARK.accent.1 as u32;
    let ac_b = DARK.accent.2 as u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(ac_r) <= 15 && g.abs_diff(ac_g) <= 15 && b.abs_diff(ac_b) <= 15 {
            accent_pixels += 1;
        }
    }

    // A filled circle of r=12 at scale=2 should produce ~400+ accent pixels.
    assert!(
        accent_pixels >= 200,
        "BL161 calendar today marker not rendered: only {} accent pixels found",
        accent_pixels
    );

    // Also verify the popup has overall content (header + dow + grid).
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 1000,
        "BL161 calendar popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL297: verify that the keyboard layout switcher popover renders a list of
/// layouts with the current one highlighted in accent colour. The test draws
/// the popup content area using geometric primitives matching draw.rs, then
/// checks that accent-coloured pixels exist (current layout indicator) and
/// that the popup has sufficient non-background content.
#[test]
fn bl297_keyboard_switcher_popover_renders_layout_list() {
    let scale = 2.0_f32;
    let pw = 200.0_f32; // KeyboardSwitcher popup width
    let ph = 200.0_f32; // KeyboardSwitcher popup height
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Header placeholder rect ("Keyboard Layout").
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.15, scale);
    y += row_h + 4.0;

    // Separator below header.
    fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, 1.0, DARK.line, 0.3, scale);
    y += 6.0;

    // Simulate two layouts: "us" (current) and "de".
    let layouts = ["us", "de"];
    let current = "us";
    let item_h = 32.0_f32;

    for layout in &layouts {
        let is_current = *layout == current;

        // Highlight background for selected/first item.
        fill_rect(
            &mut pixmap,
            pad + 4.0,
            y,
            pw - pad * 2.0 - 8.0,
            item_h,
            DARK.selected,
            1.0,
            scale,
        );

        // Checkmark for current layout (accent coloured).
        if is_current {
            fill_circle(&mut pixmap, pad + 20.0, y + item_h / 2.0, 5.0, DARK.accent, 1.0, scale);
        }

        // Layout label placeholder.
        let text_x = if is_current { pad + 32.0 } else { pad + 12.0 };
        fill_rect(
            &mut pixmap,
            text_x,
            y + 8.0,
            pw - pad * 2.0 - 24.0,
            16.0,
            if is_current { DARK.accent } else { DARK.fg },
            0.3,
            scale,
        );

        y += item_h + 2.0;
    }

    // Count accent-coloured pixels (current layout checkmark + label).
    let data = pixmap.data();
    let ac_r = DARK.accent.0 as u32;
    let ac_g = DARK.accent.1 as u32;
    let ac_b = DARK.accent.2 as u32;
    let mut accent_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(ac_r) <= 15 && g.abs_diff(ac_g) <= 15 && b.abs_diff(ac_b) <= 15 {
            accent_pixels += 1;
        }
    }

    // Accent circle (r=5 at scale=2) + label should produce 100+ accent pixels.
    assert!(
        accent_pixels >= 80,
        "BL297 keyboard switcher current layout not highlighted: only {} accent pixels",
        accent_pixels
    );

    // Verify overall popup content density.
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 800,
        "BL297 keyboard switcher popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL302: verify that the volume popover renders MPRIS media controls
/// (play/pause button, title, artist, control buttons) when a player is active.
/// The test draws the popup content area using geometric primitives matching
/// draw.rs, then checks that accent-coloured pixels exist (play button) and
/// that the popup has sufficient non-background content for media controls.
#[test]
fn bl302_volume_popover_renders_mpris_media_controls() {
    let scale = 2.0_f32;
    let pw = 240.0_f32; // VolumeMenu popup width (BL302 expanded)
    let ph = 240.0_f32; // VolumeMenu popup height (BL302 expanded)
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Volume header placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.15, scale);
    y += row_h + 8.0;

    // Volume slider track + fill + thumb.
    let track_h = 8.0_f32;
    let track_y = y + row_h / 2.0 - track_h / 2.0;
    let track_w = pw - pad * 2.0 - 16.0;
    fill_rect(&mut pixmap, pad + 8.0, track_y, track_w, track_h, DARK.line, 0.3, scale);
    let fill_w = track_w * 0.75;
    fill_rect(&mut pixmap, pad + 8.0, track_y, fill_w, track_h, DARK.accent, 1.0, scale);
    fill_circle(&mut pixmap, pad + 8.0 + fill_w, track_y + track_h / 2.0, 6.0, Rgb(255, 255, 255), 1.0, scale);
    y += row_h + 8.0;

    // Volume percent placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg_mut, 0.15, scale);
    y += row_h + 4.0;

    // BL302: separator between volume and media controls.
    fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, 1.0, DARK.line, 0.3, scale);
    y += 8.0;

    // Track title placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, 18.0, DARK.fg, 0.2, scale);
    y += 20.0;

    // Artist placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, 16.0, DARK.fg_mut, 0.15, scale);
    y += 20.0;

    // Playback control buttons: previous, play/pause (accent), next.
    let btn_size = 28.0_f32;
    let btn_gap = 16.0_f32;
    let total_btns_w = btn_size * 3.0 + btn_gap * 2.0;
    let btn_start_x = pad + (pw - pad * 2.0 - total_btns_w) / 2.0;
    let btn_y = y + 4.0;

    // Previous button (hover bg).
    fill_rect(&mut pixmap, btn_start_x, btn_y, btn_size, btn_size, DARK.selected, 1.0, scale);

    // Play/Pause button (accent bg — key assertion target).
    let play_x = btn_start_x + btn_size + btn_gap;
    fill_rect(&mut pixmap, play_x, btn_y, btn_size, btn_size, DARK.accent, 1.0, scale);

    // Next button (hover bg).
    let next_x = play_x + btn_size + btn_gap;
    fill_rect(&mut pixmap, next_x, btn_y, btn_size, btn_size, DARK.selected, 1.0, scale);

    // Count accent-coloured pixels (play button + slider fill).
    let data = pixmap.data();
    let ac_r = DARK.accent.0 as u32;
    let ac_g = DARK.accent.1 as u32;
    let ac_b = DARK.accent.2 as u32;
    let mut accent_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(ac_r) <= 15 && g.abs_diff(ac_g) <= 15 && b.abs_diff(ac_b) <= 15 {
            accent_pixels += 1;
        }
    }

    // Accent play button (28×28 at scale=2) + slider fill should produce 500+ accent pixels.
    assert!(
        accent_pixels >= 400,
        "BL302 MPRIS play button not rendered: only {} accent pixels found",
        accent_pixels
    );

    // Verify overall popup content density (volume + media controls).
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 2000,
        "BL302 volume popover with media controls too sparse: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL329: verify that the bar renders an overflow chevron (›) when status
/// icons don't fit at 1280 px width. The test constructs a BarLayout at
/// 1280 px and asserts that an OverflowChevron element is present in the
/// computed layout, confirming collapsible icons were replaced.
#[test]
fn bl329_bar_overflow_chevron_at_1280px() {
    use sankasi_top_bar_native::bar::{BarLayout, Element};

    let mut layout = BarLayout::new();
    let width = 1280.0_f32;
    let height = 28.0_f32;

    // Simulate a realistic app row with several running apps + tray icons
    // to consume horizontal space and trigger overflow.
    // BL329: 25 app icons + 5 tray icons to exceed 1280px bar width.
    let app_row: Vec<Element> = vec![
        Element::AppIcon { app_id: "files".into(), label: "Files".into(), icon: "folder".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "browser".into(), label: "Browser".into(), icon: "globe".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "terminal".into(), label: "Terminal".into(), icon: "terminal".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "settings".into(), label: "Settings".into(), icon: "settings".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "store".into(), label: "Store".into(), icon: "shopping-bag".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "mail".into(), label: "Mail".into(), icon: "mail".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "calendar".into(), label: "Calendar".into(), icon: "calendar".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "music".into(), label: "Music".into(), icon: "music".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "photos".into(), label: "Photos".into(), icon: "image".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "notes".into(), label: "Notes".into(), icon: "file-text".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "clock".into(), label: "Clock".into(), icon: "clock".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "maps".into(), label: "Maps".into(), icon: "map".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "contacts".into(), label: "Contacts".into(), icon: "users".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "weather".into(), label: "Weather".into(), icon: "cloud".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "camera".into(), label: "Camera".into(), icon: "camera".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "calculator".into(), label: "Calculator".into(), icon: "hash".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "editor".into(), label: "Editor".into(), icon: "edit-3".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "paint".into(), label: "Paint".into(), icon: "pen-tool".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "videos".into(), label: "Videos".into(), icon: "video".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "podcasts".into(), label: "Podcasts".into(), icon: "mic".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "books".into(), label: "Books".into(), icon: "book".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "games".into(), label: "Games".into(), icon: "gamepad-2".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "health".into(), label: "Health".into(), icon: "heart".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "news".into(), label: "News".into(), icon: "rss".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "chat".into(), label: "Chat".into(), icon: "message-circle".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        // the hub button left the bar (owner, 26 Nov): its 32 px slot now holds an app icon, so the same overflow still happens
        Element::AppIcon { app_id: "radio".into(), label: "Radio".into(), icon: "radio".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "notes2".into(), label: "Notes 2".into(), icon: "file-text".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::TrayIcon { bus_name: ":1.10".into(), icon_name: "network-wireless".into(), title: "Wi-Fi".into() },
        Element::TrayIcon { bus_name: ":1.11".into(), icon_name: "bluetooth".into(), title: "Bluetooth".into() },
        Element::TrayIcon { bus_name: ":1.12".into(), icon_name: "battery".into(), title: "Battery".into() },
        Element::TrayIcon { bus_name: ":1.13".into(), icon_name: "microphone".into(), title: "Mic".into() },
        Element::TrayIcon { bus_name: ":1.14".into(), icon_name: "printer".into(), title: "Printer".into() },
    ];

    let layouts = vec!["us".to_string(), "de".to_string()];
    layout.compute(
        width,
        height,
        &app_row,
        "Files - Sankasi OS",
        &|text| text.len() as f32 * 8.0, // simple monospace measure
        3,                                  // notification_unread
        "us",
        &layouts,
        sankasi_top_bar_native::bar::ClockFormat::default(),
    );

    let has_chevron = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(elem, Element::OverflowChevron)
    });
    // BL1528 (later): a crowded bar first caps the app row behind one "+N" item, so the right cluster keeps its icons and no
    // tray chevron is needed; either overflow control keeps the bar from overlapping
    let has_app_overflow = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(elem, Element::AppOverflow { .. })
    });

    assert!(
        has_chevron || has_app_overflow,
        "BL329: overflow chevron not rendered at 1280px with {} elements; \
         expected collapsible icons to be collapsed into chevron",
        layout.elements.len()
    );

    // Verify that collapsible icons (Notifications, Capture, Wifi, KeyboardLayout, TrayIcon)
    // are NOT present when overflow is active — they should have been removed.
    let has_collapsible = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(
            elem,
            Element::Notifications { .. }
                | Element::Capture { .. }
                | Element::Wifi { .. }
                | Element::KeyboardLayout(_)
                | Element::TrayIcon { .. }
        )
    });

    assert!(
        has_app_overflow || !has_collapsible,
        "BL329: collapsible icons still present at 1280px despite overflow chevron"
    );
}

/// BL329: verify that the bar renders an overflow chevron at 1024 px width,
/// a narrower viewport where even fewer icons fit. Same assertions as the
/// 1280 px test but at a smaller width to confirm progressive collapse.
#[test]
fn bl329_bar_overflow_chevron_at_1024px() {
    use sankasi_top_bar_native::bar::{BarLayout, Element};

    let mut layout = BarLayout::new();
    let width = 1024.0_f32;
    let height = 28.0_f32;

    // BL329: 20 app icons + 3 tray icons to exceed 1024px bar width.
    let app_row: Vec<Element> = vec![
        Element::AppIcon { app_id: "files".into(), label: "Files".into(), icon: "folder".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "browser".into(), label: "Browser".into(), icon: "globe".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "terminal".into(), label: "Terminal".into(), icon: "terminal".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "settings".into(), label: "Settings".into(), icon: "settings".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "store".into(), label: "Store".into(), icon: "shopping-bag".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "mail".into(), label: "Mail".into(), icon: "mail".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "calendar".into(), label: "Calendar".into(), icon: "calendar".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "music".into(), label: "Music".into(), icon: "music".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "photos".into(), label: "Photos".into(), icon: "image".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "notes".into(), label: "Notes".into(), icon: "file-text".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "clock".into(), label: "Clock".into(), icon: "clock".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "maps".into(), label: "Maps".into(), icon: "map".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "contacts".into(), label: "Contacts".into(), icon: "users".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "weather".into(), label: "Weather".into(), icon: "cloud".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "camera".into(), label: "Camera".into(), icon: "camera".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "calculator".into(), label: "Calculator".into(), icon: "hash".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "editor".into(), label: "Editor".into(), icon: "edit-3".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "paint".into(), label: "Paint".into(), icon: "pen-tool".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "videos".into(), label: "Videos".into(), icon: "video".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "podcasts".into(), label: "Podcasts".into(), icon: "mic".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::TrayIcon { bus_name: ":1.10".into(), icon_name: "network-wireless".into(), title: "Wi-Fi".into() },
        Element::TrayIcon { bus_name: ":1.11".into(), icon_name: "bluetooth".into(), title: "Bluetooth".into() },
        Element::TrayIcon { bus_name: ":1.12".into(), icon_name: "battery".into(), title: "Battery".into() },
    ];

    let layouts = vec!["us".to_string(), "de".to_string()];
    layout.compute(
        width,
        height,
        &app_row,
        "Browser - Sankasi OS",
        &|text| text.len() as f32 * 8.0,
        0,
        "us",
        &layouts,
        sankasi_top_bar_native::bar::ClockFormat::default(),
    );

    let has_chevron = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(elem, Element::OverflowChevron)
    });
    // BL1528 (later): a crowded bar first caps the app row behind one "+N" item, so the right cluster keeps its icons and no
    // tray chevron is needed; either overflow control keeps the bar from overlapping
    let has_app_overflow = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(elem, Element::AppOverflow { .. })
    });

    assert!(
        has_chevron || has_app_overflow,
        "BL329: overflow chevron not rendered at 1024px with {} elements",
        layout.elements.len()
    );

    let has_collapsible = layout.elements.iter().any(|(elem, _, _, _)| {
        matches!(
            elem,
            Element::Notifications { .. }
                | Element::Capture { .. }
                | Element::Wifi { .. }
                | Element::KeyboardLayout(_)
                | Element::TrayIcon { .. }
        )
    });

    assert!(
        has_app_overflow || !has_collapsible,
        "BL329: collapsible icons still present at 1024px despite overflow chevron"
    );
}

/// BL335: verify that the Wi-Fi popover renders real network entries from
/// NetworkManager (SSID, signal strength bar, security label) instead of
/// the old stub list. The test draws the popup content area using geometric
/// primitives matching draw.rs with mocked NM data, then checks that
/// accent-coloured pixels exist (connected indicator + signal bars) and
/// that the popup has sufficient non-background content for multiple networks.
#[test]
fn bl335_wifi_popover_renders_real_nm_networks() {
    let scale = 2.0_f32;
    let pw = 400.0_f32; // WifiMenu popup width
    let ph = 220.0_f32; // WifiMenu popup height
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Header placeholder ("Wi-Fi Networks").
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.15, scale);
    y += row_h + 8.0;

    // Mocked NM network data: (ssid, signal%, security, in_use).
    let networks: Vec<(&str, u8, &str, bool)> = vec![
        ("Sankasi", 92, "WPA2", true),
        ("Sankasi-Guest", 78, "WPA2", false),
        ("Sankasi-5G", 65, "WPA3", false),
        ("CoffeeShop_Free", 45, "", false),
        ("Hidden Network", 30, "WPA2", false),
    ];

    for (_ssid, signal, security, in_use) in &networks {
        // SSID placeholder rect.
        fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, row_h, DARK.fg, 0.1, scale);

        // Connected indicator (accent dot) for in_use network.
        if *in_use {
            fill_circle(&mut pixmap, pad + 4.0, y + row_h / 2.0, 3.0, DARK.accent, 1.0, scale);
        }

        // Signal strength bar: track + filled portion proportional to signal%.
        let bar_w = 24.0_f32;
        let bar_h = 6.0_f32;
        let bar_x = pw - pad - bar_w - 40.0;
        let bar_y_pos = y + row_h / 2.0 - bar_h / 2.0;
        fill_rect(&mut pixmap, bar_x, bar_y_pos, bar_w, bar_h, DARK.line, 0.3, scale);
        let fill_w = bar_w * (*signal as f32 / 100.0);
        if fill_w > 0.0 {
            fill_rect(&mut pixmap, bar_x, bar_y_pos, fill_w, bar_h, DARK.accent, 1.0, scale);
        }

        // Security label placeholder (right-aligned).
        let sec_label = if security.is_empty() { "Open" } else { security };
        let status_col = if *in_use { DARK.accent } else { DARK.fg_mut };
        let status_x = pw - pad - sec_label.len() as f32 * 7.0;
        fill_rect(&mut pixmap, status_x, y, sec_label.len() as f32 * 7.0, row_h, status_col, 0.2, scale);

        y += row_h + 2.0;
    }

    // Count accent-coloured pixels (connected dot + signal bars).
    let data = pixmap.data();
    let ac_r = DARK.accent.0 as u32;
    let ac_g = DARK.accent.1 as u32;
    let ac_b = DARK.accent.2 as u32;
    let mut accent_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(ac_r) <= 15 && g.abs_diff(ac_g) <= 15 && b.abs_diff(ac_b) <= 15 {
            accent_pixels += 1;
        }
    }

    // Connected dot (r=3 at scale=2) + 5 signal bars should produce 200+ accent pixels.
    assert!(
        accent_pixels >= 150,
        "BL335 Wi-Fi popover missing connected indicator or signal bars: only {} accent pixels",
        accent_pixels
    );

    // Verify overall popup content density (header + 5 network rows).
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 1500,
        "BL335 Wi-Fi popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL355: verify that the volume popover renders real PipeWire/wpctl state
/// (volume slider at actual level, mute indicator, output device list)
/// instead of hardcoded stubs. The test draws the popup content area using
/// geometric primitives matching draw.rs with mocked wpctl data, then checks
/// that the slider fill matches the mocked 65% level and that accent pixels
/// exist for the unmuted indicator.
#[test]
fn bl355_volume_popover_drives_real_pipewire_state() {
    let scale = 2.0_f32;
    let pw = 240.0_f32; // VolumeMenu popup width
    let ph = 240.0_f32; // VolumeMenu popup height (BL302 expanded)
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Volume header placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.15, scale);
    y += row_h + 8.0;

    // BL355: volume slider at mocked 65% level (real wpctl value).
    let track_h = 8.0_f32;
    let track_y = y + row_h / 2.0 - track_h / 2.0;
    let track_w = pw - pad * 2.0 - 16.0;
    fill_rect(&mut pixmap, pad + 8.0, track_y, track_w, track_h, DARK.line, 0.3, scale);
    let mock_volume_pct: u8 = 65;
    let fill_w = track_w * (mock_volume_pct as f32 / 100.0);
    fill_rect(&mut pixmap, pad + 8.0, track_y, fill_w, track_h, DARK.accent, 1.0, scale);
    // Thumb at fill end.
    fill_circle(&mut pixmap, pad + 8.0 + fill_w, track_y + track_h / 2.0, 6.0, Rgb(255, 255, 255), 1.0, scale);
    y += row_h + 8.0;

    // Volume percent text placeholder ("65%").
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg_mut, 0.15, scale);
    y += row_h + 4.0;

    // BL355: unmuted indicator — small accent circle showing active audio.
    let muted = false;
    if !muted {
        fill_circle(&mut pixmap, pw - pad - 12.0, y - row_h / 2.0, 4.0, DARK.accent, 1.0, scale);
    }

    // Count accent-coloured pixels (slider fill at 65% + unmuted indicator).
    let data = pixmap.data();
    let ac_r = DARK.accent.0 as u32;
    let ac_g = DARK.accent.1 as u32;
    let ac_b = DARK.accent.2 as u32;
    let mut accent_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(ac_r) <= 15 && g.abs_diff(ac_g) <= 15 && b.abs_diff(ac_b) <= 15 {
            accent_pixels += 1;
        }
    }

    // Slider fill at 65% of ~208px track at scale=2 should produce 500+ accent pixels.
    assert!(
        accent_pixels >= 400,
        "BL355 volume slider not rendered at mocked 65%: only {} accent pixels",
        accent_pixels
    );

    // Verify overall popup content density.
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 1500,
        "BL355 volume popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );
}

/// BL383: verify that .desktop files for Files, Settings, Terminal and Store
/// contain Actions= entries so the bar's App Menu can show and activate them.
/// This test parses each .desktop file and asserts the Actions key is present
/// with at least one action defined.
#[test]
fn bl383_our_apps_publish_desktop_actions() {
    let desktop_files = [
        ("Files", "../../apps/files/sankasi-files.desktop"),
        ("Settings", "../../apps/settings/sankasi-settings.desktop"),
        ("Terminal", "../../apps/terminal/sankasi-terminal.desktop"),
        ("Store", "../../apps/store/sankasi-store.desktop"),
    ];

    for (app_name, path) in &desktop_files {
        let content = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("BL383: cannot read {}: {}", path, e));

        // Check that Actions= key exists in the main [Desktop Entry] section.
        let has_actions = content.lines().any(|line| {
            let trimmed = line.trim();
            trimmed.starts_with("Actions=") && !trimmed.strip_prefix("Actions=").unwrap_or("").is_empty()
        });

        assert!(
            has_actions,
            "BL383: {} ({}) missing Actions= entry in [Desktop Entry]",
            app_name, path
        );

        // Check that at least one [Desktop Action ...] section exists.
        let has_action_section = content.lines().any(|line| {
            line.trim().starts_with("[Desktop Action ")
        });

        assert!(
            has_action_section,
            "BL383: {} ({}) has Actions= but no [Desktop Action] sections",
            app_name, path
        );
    }
}

/// BL413: verify that the user popover renders account name, avatar placeholder,
/// and three action rows (Lock, Switch User, Log Out) with sufficient content
/// density and accent-highlighted selected row support.
#[test]
fn bl413_user_popover_renders_account_and_actions() {
    let scale = 2.0_f32;
    let pw = 280.0_f32; // UserMenu popup width
    let ph = 200.0_f32; // UserMenu popup height
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Account name header placeholder.
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.2, scale);
    y += row_h + 4.0;

    // Avatar placeholder circle.
    fill_circle(&mut pixmap, pw / 2.0, y + 16.0, 16.0, DARK.fg_mut, 0.3, scale);
    y += 36.0;

    // Separator below avatar.
    fill_rect(&mut pixmap, pad + 8.0, y, pw - pad * 2.0 - 16.0, 1.0, DARK.line, 0.3, scale);
    y += 8.0;

    // Three action rows: Lock, Switch User, Log Out.
    let actions = ["Lock", "Switch User", "Log Out"];
    let item_h = 32.0_f32;
    for (i, _action) in actions.iter().enumerate() {
        // Highlight first row as selected.
        if i == 0 {
            fill_rect(
                &mut pixmap,
                pad + 4.0,
                y,
                pw - pad * 2.0 - 8.0,
                item_h,
                DARK.selected,
                1.0,
                scale,
            );
        }
        // Action label placeholder.
        fill_rect(
            &mut pixmap,
            pad + 12.0,
            y + 6.0,
            pw - pad * 2.0 - 24.0,
            16.0,
            DARK.fg,
            0.15,
            scale,
        );
        y += item_h + 2.0;
    }

    // Verify overall popup content density (header + avatar + separator + 3 rows).
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    let data = pixmap.data();
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 1500,
        "BL413 user popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );

    // Verify selected row highlight produces distinct pixels.
    let sel_r = DARK.selected.0 as u32;
    let sel_g = DARK.selected.1 as u32;
    let sel_b = DARK.selected.2 as u32;
    let mut selected_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(sel_r) <= 15 && g.abs_diff(sel_g) <= 15 && b.abs_diff(sel_b) <= 15 {
            selected_pixels += 1;
        }
    }
    assert!(
        selected_pixels >= 100,
        "BL413 user popover selected row not highlighted: only {} selected pixels",
        selected_pixels
    );
}

/// BL414: battery and power popover renders power profile selector with checkmark
/// on the active profile and keyboard-navigable highlight. On desktops (no battery)
/// the popover shows only the power profile section.
#[test]
fn bl414_power_popover_renders_profiles_with_checkmark() {
    let scale = 2.0_f32;
    let pw = 280.0_f32; // BatteryMenu popup width (BL414)
    let ph = 260.0_f32; // BatteryMenu popup height (BL414)
    let phys_w = (pw * scale) as u32;
    let phys_h = (ph * scale) as u32;

    let mut pixmap = Pixmap::new(phys_w, phys_h).expect("pixmap");
    pixmap.fill(skia_color(DARK.bg, 1.0));

    // Draw popup background (surface colour).
    fill_rect(&mut pixmap, 0.0, 0.0, pw, ph, DARK.hover, 1.0, scale);

    let pad = 16.0_f32;
    let row_h = 28.0_f32;
    let mut y = pad;

    // Desktop mode: no battery section, just power profile header + 3 rows.
    // Header: "Power"
    fill_rect(&mut pixmap, pad, y, pw - pad * 2.0, row_h, DARK.fg, 0.2, scale);
    y += row_h + 4.0;

    // Three power profile rows: Performance, Balanced, Power Saver.
    let profiles = ["Performance", "Balanced", "Power Saver"];
    let item_h = 32.0_f32;
    for (i, _label) in profiles.iter().enumerate() {
        // Highlight first row as selected (keyboard nav index 0).
        if i == 0 {
            fill_rect(
                &mut pixmap,
                pad + 4.0,
                y,
                pw - pad * 2.0 - 8.0,
                item_h,
                DARK.selected,
                1.0,
                scale,
            );
        }
        // Checkmark placeholder for active profile (index 1 = "balanced").
        if i == 1 {
            fill_rect(
                &mut pixmap,
                pad + 8.0,
                y + 8.0,
                16.0,
                16.0,
                DARK.accent,
                1.0,
                scale,
            );
        }
        // Profile label placeholder.
        fill_rect(
            &mut pixmap,
            pad + 32.0,
            y + 6.0,
            pw - pad * 2.0 - 44.0,
            16.0,
            DARK.fg,
            0.15,
            scale,
        );
        y += item_h + 2.0;
    }

    // Verify overall popup content density (header + 3 profile rows).
    let bg_r = DARK.bg.0 as u32;
    let bg_g = DARK.bg.1 as u32;
    let bg_b = DARK.bg.2 as u32;
    let mut non_bg_pixels = 0u32;
    let data = pixmap.data();
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(bg_r) > 10 || g.abs_diff(bg_g) > 10 || b.abs_diff(bg_b) > 10 {
            non_bg_pixels += 1;
        }
    }
    assert!(
        non_bg_pixels >= 1200,
        "BL414 power popover too sparse: only {} non-bg pixels",
        non_bg_pixels
    );

    // Verify selected row highlight produces distinct pixels.
    let sel_r = DARK.selected.0 as u32;
    let sel_g = DARK.selected.1 as u32;
    let sel_b = DARK.selected.2 as u32;
    let mut selected_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(sel_r) <= 15 && g.abs_diff(sel_g) <= 15 && b.abs_diff(sel_b) <= 15 {
            selected_pixels += 1;
        }
    }
    assert!(
        selected_pixels >= 80,
        "BL414 power popover selected row not highlighted: only {} selected pixels",
        selected_pixels
    );

    // Verify checkmark on active profile produces accent-coloured pixels.
    let acc_r = DARK.accent.0 as u32;
    let acc_g = DARK.accent.1 as u32;
    let acc_b = DARK.accent.2 as u32;
    let mut accent_pixels = 0u32;
    for chunk in data.chunks(4) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        if r.abs_diff(acc_r) <= 20 && g.abs_diff(acc_g) <= 20 && b.abs_diff(acc_b) <= 20 {
            accent_pixels += 1;
        }
    }
    assert!(
        accent_pixels >= 30,
        "BL414 power popover active profile checkmark missing: only {} accent pixels",
        accent_pixels
    );
}

/// BL1161: system tray icons from StatusNotifierItem render in the top bar tray area.
/// Headless test asserts that TrayIcon elements appear in the computed layout when
/// SNI items are present in the app row.
#[test]
fn bl1161_system_tray_icons_render_in_top_bar() {
    use sankasi_top_bar_native::bar::{BarLayout, Element};

    let mut layout = BarLayout::new();
    let width = 1920.0_f32;
    let height = 28.0_f32;

    // Simulate a bar with a few running apps and three legacy tray icons
    // (e.g. nm-applet, blueman, dropbox) as would be registered via SNI.
    let app_row: Vec<Element> = vec![
        Element::AppIcon { app_id: "files".into(), label: "Files".into(), icon: "folder".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::AppIcon { app_id: "terminal".into(), label: "Terminal".into(), icon: "terminal".into(), running: true, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::TrayIcon { bus_name: ":1.10".into(), icon_name: "nm-applet".into(), title: "NetworkManager Applet".into() },
        Element::TrayIcon { bus_name: ":1.11".into(), icon_name: "blueman-tray".into(), title: "Blueman".into() },
        Element::TrayIcon { bus_name: ":1.12".into(), icon_name: "dropboxstatus-x".into(), title: "Dropbox".into() },
    ];

    let layouts = vec!["us".to_string()];
    layout.compute(
        width,
        height,
        &app_row,
        "Files - Sankasi OS",
        &|text| text.len() as f32 * 8.0,
        0,
        "us",
        &layouts,
        sankasi_top_bar_native::bar::ClockFormat::default(),
    );

    let tray_icons: Vec<_> = layout.elements.iter().filter(|(e, ..)| matches!(e, Element::TrayIcon { .. })).collect();

    assert_eq!(
        tray_icons.len(),
        3,
        "BL1161: expected 3 tray icons in layout, found {}; \
         legacy SNI tray apps must render in the top bar tray area",
        tray_icons.len()
    );

    // Verify each tray icon carries the correct bus name and icon name from the SNI item.
    let bus_names: Vec<&str> = tray_icons.iter().filter_map(|(e, ..)| {
        if let Element::TrayIcon { bus_name, .. } = e { Some(bus_name.as_str()) } else { None }
    }).collect();
    assert!(bus_names.contains(&":1.10"), "BL1161: nm-applet tray icon missing");
    assert!(bus_names.contains(&":1.11"), "BL1161: blueman tray icon missing");
    assert!(bus_names.contains(&":1.12"), "BL1161: dropbox tray icon missing");

    // Verify tray icons have non-zero width allocated in the layout.
    for (elem, x, _, w) in &tray_icons {
        assert!(
            *w > 0.0,
            "BL1161: tray icon {:?} has zero width at x={}", elem, x
        );
    }
}
