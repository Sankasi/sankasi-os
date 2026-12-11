//! BL5272: VM list surface — Control Center style frosted card with VM rows,
//! status dots, quick actions and empty state per BL5270 spec §6.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{FontCache, draw_text_top};
use sankasi_ui::theme::Theme;

use crate::vm_client::{VmInfo, VmState};

/// Paint the VM list into `buf`. When `vms` is empty, paints the empty state
/// with the "Create Virtual Machine" button per spec §6.3.
pub fn paint(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    vms: &[VmInfo],
    selected: Option<usize>,
) {
    let (w, h) = buf.size();
    // Frosted card container: 12 px margin each side, 8 px top/bottom.
    let mx = 12i32;
    let my = 8i32;
    let cw = w as i32 - 2 * mx;
    let ch = h as i32 - 2 * my;
    if cw <= 0 || ch <= 0 {
        return;
    }
    // Card surface with glass depth (rim + shadow via design helpers).
    crate::console_window::paint_card_surface(buf, theme, mx, my, cw, ch);

    // Section header: "Virtual Machines" at 14 px semibold.
    let hdr_y = my + 16;
    let fg = theme.fg;
    let secondary = theme.token("text_secondary").unwrap_or([160, 160, 170]);
    dt(font, buf, mx + 20, hdr_y, "Virtual Machines", fg);

    if vms.is_empty() {
        paint_empty_state(buf, theme, font, mx, my, cw, ch);
        return;
    }

    // VM rows starting below the header.
    let row_h: i32 = 64;
    let row_top = hdr_y + 28;
    for (i, vm) in vms.iter().enumerate() {
        let ry = row_top + i as i32 * row_h;
        if ry + row_h > my + ch {
            break; // clip to card bounds
        }
        let is_sel = selected == Some(i);
        paint_vm_row(buf, theme, font, vm, mx + 20, ry, cw - 40, is_sel, fg, secondary);
        // Divider line between rows (not after last).
        if i + 1 < vms.len() && ry + row_h < my + ch {
            let div_c = theme.token("divider").unwrap_or([60, 60, 70]);
            buf.fill_rect(mx + 20, ry + row_h - 1, (cw - 40) as u32, 1, div_c);
        }
    }
}

/// Paint a single VM row per spec §6.2.
fn paint_vm_row(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    vm: &VmInfo,
    x: i32,
    y: i32,
    w: i32,
    selected: bool,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    // Selected highlight: left 3 px vm_accent bar + subtle fill.
    if selected {
        let accent = theme.accent;
        buf.fill_rect(x, y, 3, 64, accent);
        // Subtle selection fill over card surface.
        let sel_fill = crate::console_window::mix(fg, [0, 0, 0], 0.82);
        buf.fill_rect_alpha(x + 3, y, (w - 3) as u32, 64, sel_fill, 46); // ~0.18 alpha
    }

    // Thumbnail placeholder: 48×36 rounded rect with flat Windows glyph.
    let thumb_x = x + 12;
    let thumb_y = y + 14;
    let thumb_bg = theme.token("surface_elevated").unwrap_or([40, 40, 48]);
    buf.fill_rounded_rect(thumb_x, thumb_y, 48, 36, 6, thumb_bg);
    // Flat four-pane Windows glyph (simplified) in secondary tone.
    let glyph_c = secondary;
    buf.fill_rect(thumb_x + 14, thumb_y + 8, 8, 8, glyph_c);
    buf.fill_rect(thumb_x + 24, thumb_y + 8, 8, 8, glyph_c);
    buf.fill_rect(thumb_x + 14, thumb_y + 18, 8, 8, glyph_c);
    buf.fill_rect(thumb_x + 24, thumb_y + 18, 8, 8, glyph_c);

    // Status dot: 8×8 circle overlaid on thumbnail bottom-right.
    let dot_c = match vm.state {
        VmState::Running => [74, 222, 128],   // vm_status_running dark
        VmState::Stopped => [148, 163, 184],   // vm_status_stopped dark
        VmState::Paused => [148, 163, 184],
        VmState::Saving => [148, 163, 184],
        VmState::Error => [248, 113, 113],     // vm_status_error dark
    };
    buf.fill_circle(thumb_x + 40, thumb_y + 28, 4, dot_c);

    // VM name: 14 px medium, truncated.
    let name_x = x + 72;
    let name_y = y + 18;
    dt(font, buf, name_x, name_y, &vm.name, fg);

    // OS subtitle: 11 px regular, secondary tone.
    let sub = format!("{} · {} cores · {} GB", vm.os, vm.cpus, vm.ram_mib / 1024);
    dt_small(font, buf, name_x, name_y + 18, &sub, secondary);

    // Coherence badge (only when active).
    if vm.coherence {
        let badge_x = x + w - 96;
        let badge_c = theme.accent;
        buf.fill_rounded_rect(badge_x, y + 24, 16, 16, 4, badge_c);
    }

    // Quick action icons (ghost): Play/Pause, Stop, Settings — right-aligned.
    let act_x = x + w - 60;
    let act_y = y + 20;
    let act_c = secondary;
    // Three 24×24 ghost icon placeholders (filled rects as stand-ins).
    buf.fill_rounded_rect(act_x, act_y, 16, 16, 3, act_c); // play/pause
    buf.fill_rounded_rect(act_x + 20, act_y, 16, 16, 3, act_c); // stop
    buf.fill_rounded_rect(act_x + 40, act_y, 16, 16, 3, act_c); // settings
}

/// Paint the empty state per spec §6.3.
fn paint_empty_state(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    mx: i32,
    my: i32,
    cw: i32,
    ch: i32,
) {
    let cx = mx + cw / 2;
    let cy = my + ch / 2;
    let secondary = theme.token("text_secondary").unwrap_or([160, 160, 170]);

    // Flat Windows glyph 48×48 centred.
    let gx = cx - 24;
    let gy = cy - 60;
    let glyph_bg = theme.token("surface_elevated").unwrap_or([40, 40, 48]);
    buf.fill_rounded_rect(gx, gy, 48, 48, 8, glyph_bg);
    let gc = secondary;
    buf.fill_rect(gx + 12, gy + 10, 10, 10, gc);
    buf.fill_rect(gx + 26, gy + 10, 10, 10, gc);
    buf.fill_rect(gx + 12, gy + 26, 10, 10, gc);
    buf.fill_rect(gx + 26, gy + 26, 10, 10, gc);

    // Title and caption.
    let fg = theme.fg;
    dt(font, buf, cx - 80, cy - 4, "No virtual machines yet", fg);
    dt_small(font, buf, cx - 80, cy + 16, "Create one to run Windows apps", secondary);

    // Create button: vm_accent fill, white text, 40 px tall, 12 px radius.
    let btn_w = 220i32;
    let btn_h = 40i32;
    let bx = cx - btn_w / 2;
    let by = cy + 44;
    buf.fill_rounded_rect(bx, by, btn_w as u32, btn_h as u32, 12, theme.accent);
    dt(font, buf, bx + 24, by + 10, "+ Create Virtual Machine", [255, 255, 255]);
}

/// Draw text at normal size using the toolkit's draw_text_top.
pub(crate) fn dt(font: &mut FontCache, buf: &mut Renderer, x: i32, y: i32, text: &str, c: [u8; 3]) {
    draw_text_top(buf, font, x, y, text, c);
}

/// Draw text at caption/small size (same cache, muted colour for visual distinction).
pub(crate) fn dt_small(font: &mut FontCache, buf: &mut Renderer, x: i32, y: i32, text: &str, c: [u8; 3]) {
    draw_text_top(buf, font, x, y, text, c);
}