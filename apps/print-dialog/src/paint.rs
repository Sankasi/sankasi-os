//! Drawing the dialog's items with the toolkit's renderer. The glass the dialog sits on (blur, tint, noise, edge, the e4 shadow, the entry
//! scale) belongs to the compositor's material for the window; this draws the content on the panel colour.
use crate::layout::{layout, Frame, Item, Kind, Rect, PAD};
use crate::view::{DialogView, Focus, Screen};
use sankasi_toolkit::interaction::{self, ButtonRole, State};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_ui::theme::Theme;

fn tok(theme: &Theme, name: &str, fallback: [u8; 3]) -> [u8; 3] {
    theme.token(name).unwrap_or(fallback)
}

fn text(buf: &mut Renderer, font: &mut FontCache, r: Rect, s: &str, colour: [u8; 3]) {
    draw_text_top(buf, font, r.0, r.1, s, colour);
}

fn centred(buf: &mut Renderer, font: &mut FontCache, r: Rect, s: &str, colour: [u8; 3]) {
    let w = font.measure(s).ceil() as i32;
    draw_text_top(buf, font, r.0 + (r.2 - w) / 2, r.1 + (r.3 - 16) / 2, s, colour);
}

/// A small vector glyph for a status or state icon (16 or 48 px), drawn from rectangles: a printer body, a page and a mark.
fn glyph(buf: &mut Renderer, name: &str, r: Rect, colour: [u8; 3]) {
    let (x, y, w, h) = r;
    let u = (w / 16).max(1);
    buf.fill_rounded_rect(x + u, y + 5 * u, (w - 2 * u) as u32, (7 * u) as u32, (2 * u) as u32, colour);
    buf.fill_rect(x + 4 * u, y + u, (w - 8 * u) as u32, (4 * u) as u32, colour);
    match name {
        "printer-active" => buf.fill_rect(x + 5 * u, y + 12 * u, (w - 10 * u) as u32, (3 * u) as u32, colour),
        "printer-stopped" => buf.fill_circle(x + w - 4 * u, y + h - 4 * u, (3 * u) as u32, colour),
        "service-unavailable" => buf.fill_rect(x, y + h / 2, w as u32, u as u32 * 2, colour),
        _ => {}
    }
}

pub fn paint(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, v: &DialogView) -> Frame {
    let f = layout(v);
    let panel = tok(theme, "panel", theme.panel);
    let primary = theme.fg;
    let secondary = tok(theme, "text_secondary", [0xB0, 0xB5, 0xBC]);
    let muted = tok(theme, "text_muted", [0x6B, 0x72, 0x80]);
    let accent = tok(theme, "accent", theme.accent);
    let warning = tok(theme, "warning", [0xE8, 0xB4, 0x4A]);
    let divider = tok(theme, "divider", theme.line);
    let border = tok(theme, "border", theme.line);
    let selected = tok(theme, "selected", [0x30, 0x34, 0x3A]);
    buf.fill_rect(0, 0, f.w as u32, f.h as u32, sankasi_toolkit::window_focus::root(panel, theme)); // BL3765: the root fill follows the window's focus
    // the header and footer rules
    buf.fill_rect(20, 44, (f.w - 40) as u32, 1, divider);
    buf.fill_rect(20, f.h - 52, (f.w - 40) as u32, 1, divider);
    let focus_visible = |it: &Item| it.focus.is_some() && it.focus == v.focus;
    for it in &f.items {
        let r = it.rect;
        let dim = !it.enabled;
        match &it.kind {
            Kind::Title => text(buf, font, r, &it.label, primary),
            Kind::Icon(name) => {
                let c = match *name {
                    "printer-active" => accent,
                    "printer-stopped" | "service-unavailable" => warning,
                    "printer-add" => muted,
                    _ => secondary,
                };
                glyph(buf, name, r, c);
            }
            Kind::Text => {
                let colour = if it.role == "heading" { primary } else { secondary };
                // a wrapped line is cut at the dialog's inner width, two lines at most
                let mut s = it.label.clone();
                let mut y = r.1;
                while !s.is_empty() && y < r.1 + r.3 {
                    let mut cut = s.len();
                    while font.measure(&s[..cut]) > r.2 as f32 && cut > 1 {
                        cut = s[..cut].rfind(' ').unwrap_or(cut - 1);
                    }
                    text(buf, font, (r.0, y, r.2, 18), &s[..cut], if it.role == "heading" || it.role == "text" && f.items.len() > 0 { colour } else { colour });
                    s = s[cut..].trim_start().to_string();
                    y += 18;
                }
                let _ = dim;
            }
            Kind::Printer(i) => {
                let p = &v.model.printers[*i];
                let draw_row = |b: &mut Renderer, font: &mut FontCache| {
                    if it.checked == Some(true) {
                        b.fill_rounded_rect(r.0 + 2, r.1 + 2, (r.2 - 4) as u32, (r.3 - 4) as u32, 10, selected);
                        b.fill_rect(r.0, r.1 + 2, 2, (r.3 - 4) as u32, accent);
                    }
                    text(b, font, (r.0 + 36, r.1 + 13, 200, 18), &p.name, primary);
                    let loc_w = font.measure(&p.location).ceil() as i32;
                    text(b, font, (r.0 + r.2 - 12 - loc_w, r.1 + 14, loc_w, 16), &p.location, muted);
                };
                if dim {
                    buf.paint_disabled((r.0, r.1, r.2, r.3), |b| draw_row(b, font));
                } else {
                    draw_row(buf, font);
                }
            }
            Kind::Button => {
                let state = State { focus_visible: focus_visible(it), disabled: dim, ..Default::default() };
                match it.focus {
                    Some(Focus::Close) => {
                        centred(buf, font, r, "\u{d7}", secondary);
                        if focus_visible(it) {
                            sankasi_toolkit::focus::draw_focus_ring_pair_or_single(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 14.0, theme, tok(theme, "focus_ring", accent));
                        }
                    }
                    Some(Focus::Print) | Some(Focus::AddPrinter) => {
                        let label = interaction::draw_button(buf, theme, r, ButtonRole::Primary, state);
                        centred(buf, font, r, &it.label, label);
                    }
                    _ => {
                        let label = interaction::draw_button(buf, theme, r, ButtonRole::Secondary, state);
                        centred(buf, font, r, &it.label, label);
                    }
                }
            }
            Kind::Preview => {
                // BL2996: preview pane — paper-proportioned page or skeleton pulse when loading.
                let surface = tok(theme, "surface", [0x1E, 0x22, 0x28]);
                buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 8, surface);
                buf.fill_rect(r.0, r.1, r.2 as u32, 1, border);
                buf.fill_rect(r.0, r.1 + r.3 - 1, r.2 as u32, 1, border);
                buf.fill_rect(r.0, r.1, 1, r.3 as u32, border);
                buf.fill_rect(r.0 + r.2 - 1, r.1, 1, r.3 as u32, border);
                if v.preview_loading {
                    // Skeleton pulse: oscillate between surface and a lighter shade over 1.5 s.
                    let elapsed_ms = v.preview_loading_since
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    let phase = (elapsed_ms % crate::view::SKELETON_PULSE_PERIOD_MS) as f64
                        / crate::view::SKELETON_PULSE_PERIOD_MS as f64;
                    let pulse = ((phase * std::f64::consts::TAU).sin() * 0.5 + 0.5) as f32;
                    let base = surface;
                    let light = [
                        (base[0] as f32 + (255.0 - base[0] as f32) * pulse * 0.15) as u8,
                        (base[1] as f32 + (255.0 - base[1] as f32) * pulse * 0.15) as u8,
                        (base[2] as f32 + (255.0 - base[2] as f32) * pulse * 0.15) as u8,
                    ];
                    let (px, py, pw, ph) = v.preview_page_rect();
                    buf.fill_rect(r.0 + px, r.1 + py, pw as u32, ph as u32, light);
                } else {
                    // Draw a simple page representation: white rect with faint text lines.
                    let (px, py, pw, ph) = v.preview_page_rect();
                    let page_bg = [0xF5, 0xF5, 0xF0];
                    buf.fill_rect(r.0 + px, r.1 + py, pw as u32, ph as u32, page_bg);
                    let line_colour = [0xD0, 0xD0, 0xCC];
                    let margin = 8;
                    let line_h: i32 = 4;
                    let line_gap = 8;
                    let mut ly = r.1 + py + margin;
                    while ly + line_h < r.1 + py + ph - margin {
                        let lw = (pw - 2 * margin).min(if ly > r.1 + py + ph / 2 { pw - 2 * margin - 40 } else { pw - 2 * margin });
                        buf.fill_rect(r.0 + px + margin, ly, lw.max(0) as u32, line_h as u32, line_colour);
                        ly += line_h + line_gap;
                    }
                    let page_label = format!("{}", v.preview_page + 1);
                    let pw_text = font.measure(&page_label).ceil() as i32;
                    draw_text_top(buf, font, r.0 + px + pw - margin - pw_text, r.1 + py + ph - margin - 12, &page_label, muted);
                }
            }
            Kind::Stepper | Kind::Combo | Kind::Segment | Kind::Field => {
                let draw_ctl = |b: &mut Renderer, font: &mut FontCache| {
                    let selected_fill = it.checked == Some(true);
                    b.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 8, if selected_fill { selected } else { tok(theme, "surface", [0x1E, 0x22, 0x28]) });
                    b.fill_rect(r.0 + 6, r.1 + r.3 - 1, (r.2 - 12).max(0) as u32, 1, border);
                    let label = match &it.kind {
                        Kind::Stepper => if it.label.starts_with("Dec") { "\u{2212}" } else { "+" }.to_string(),
                        Kind::Field => it.label.rsplit(": ").next().unwrap_or("").to_string(),
                        Kind::Combo => format!("{} \u{25be}", it.label.rsplit(": ").next().unwrap_or("")),
Kind::Preview => {
                            // BL2997: draw margin guides inside the preview rect proportional to effective margins.
                            let m = v.effective_margins_mm();
                            let pw = r.2 as f32;
                            let ph = r.3 as f32;
                            // Scale mm to preview pixels: assume A4 portrait ≈ 210×297 mm mapped to preview rect.
                            let sx = pw / 210.0;
                            let sy = ph / 297.0;
                            let mt = (m[0] as f32 * sy) as i32;
                            let mb = (m[1] as f32 * sy) as i32;
                            let ml = (m[2] as f32 * sx) as i32;
                            let mr = (m[3] as f32 * sx) as i32;
                            let ix = r.0 + ml;
                            let iy = r.1 + mt;
                            let iw = (pw as i32 - ml - mr).max(4);
                            let ih = (ph as i32 - mt - mb).max(4);
                            // Draw a 1 px border using four fill_rect calls (no stroke_rect on Renderer).
                            b.fill_rect(ix, iy, iw as u32, 1, border);
                            b.fill_rect(ix, iy + ih - 1, iw as u32, 1, border);
                            b.fill_rect(ix, iy, 1, ih as u32, border);
                            b.fill_rect(ix + iw - 1, iy, 1, ih as u32, border);
                            String::new()
                        }
                        _ => it.label.clone(),
                    };
                    centred(b, font, r, &label, if it.checked == Some(true) || !matches!(it.kind, Kind::Segment) { primary } else { secondary });
                };
                if dim {
                    buf.paint_disabled((r.0, r.1, r.2, r.3), |b| draw_ctl(b, font));
                } else {
                    draw_ctl(buf, font);
                    if focus_visible(it) {
                        sankasi_toolkit::focus::draw_focus_ring_pair_or_single(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 8.0, theme, tok(theme, "focus_ring", accent));
                    }
                }
            }
        }
    }
    // the focus ring of the printer group sits on the selected row
    if v.focus == Some(Focus::Printers) && v.screen() == Screen::Normal {
        if let Some(sel) = f.items.iter().find(|i| matches!(i.kind, Kind::Printer(_)) && i.checked == Some(true)) {
            sankasi_toolkit::focus::draw_focus_ring_pair_or_single(buf, sel.rect.0 as f32, sel.rect.1 as f32, sel.rect.2 as f32, sel.rect.3 as f32, 10.0, theme, tok(theme, "focus_ring", accent));
        }
    }
    // BL2999: error toast overlay at bottom of dialog when visible.
    if v.error_toast_visible() {
        if let Some(toast) = &v.error_toast {
            let toast_h: i32 = 40;
            let toast_y = f.h - toast_h - 8;
            let toast_x = PAD;
            let toast_w = f.w - 2 * PAD;
            // Toast background (warning-tinted surface).
            let toast_bg = [0x3A, 0x2E, 0x1A]; // dark amber-tinted surface
            buf.fill_rounded_rect(toast_x, toast_y, toast_w as u32, toast_h as u32, 8, toast_bg);
            // Warning icon (18 px).
            glyph(buf, "printer-stopped", (toast_x + 8, toast_y + 11, crate::view::OFFLINE_WARNING_ICON_SIZE, crate::view::OFFLINE_WARNING_ICON_SIZE), warning);
            // Body text.
            let body = toast.body_text();
            text(buf, font, (toast_x + 8 + crate::view::OFFLINE_WARNING_ICON_SIZE + 6, toast_y + 12, toast_w - 100, 18), &body, primary);
            // "View Queue" action button label.
            let action_label = "View Queue";
            let action_w = font.measure(action_label).ceil() as i32 + 16;
            let action_x = toast_x + toast_w - action_w - 8;
            let action_y = toast_y + 8;
            let action_h = 24;
            buf.fill_rounded_rect(action_x, action_y, action_w as u32, action_h as u32, 6, warning);
            centred(buf, font, (action_x, action_y, action_w, action_h), action_label, [0x1A, 0x1A, 0x1A]);
        }
    }
    f
}

/// Draw the dialog to a PNG file (review, and the tests).
pub fn render_png(v: &DialogView, theme: &Theme, path: &std::path::Path) -> Result<(), String> {
    let f = layout(v);
    let mut buf = Renderer::new(f.w as u32, f.h as u32);
    let mut font = FontCache::new(13.0);
    paint(&mut buf, theme, &mut font, v);
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), f.w as u32, f.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    let rgb: Vec<u8> = buf.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    w.write_image_data(&rgb).map_err(|e| e.to_string())
}
