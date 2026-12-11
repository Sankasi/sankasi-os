//! BL5272: Per-VM settings surface — CPU, memory, disk, graphics, network,
//! shared folders, clipboard, USB, snapshots panels per BL5270 spec §8.
//! Paints into a frosted card with section headers and editable fields.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::vm_client::VmInfo;

/// Settings panel state (which section is expanded / being edited).
#[derive(Clone, Debug, Default)]
pub struct SettingsState {
    /// Currently active settings section index.
    pub active_section: usize,
}

impl SettingsState {
    /// Section labels for the settings sidebar.
    pub fn section_label(idx: usize) -> &'static str {
        match idx {
            0 => "General",
            1 => "CPU & Memory",
            2 => "Disk",
            3 => "Graphics",
            4 => "Network",
            5 => "Shared Folders",
            6 => "Clipboard & USB",
            7 => "Snapshots",
            _ => "",
        }
    }

    /// Total number of settings sections.
    pub const SECTIONS: usize = 8;
}

/// Paint the per-VM settings surface.
pub fn paint(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    vm: &VmInfo,
    state: &SettingsState,
) {
    let (w, h) = buf.size();
    let mx = 12i32;
    let my = 8i32;
    let cw = w as i32 - 2 * mx;
    let ch = h as i32 - 2 * my;
    if cw <= 0 || ch <= 0 {
        return;
    }
    // Frosted card container.
    crate::console_window::paint_card_surface(buf, theme, mx, my, cw, ch);

    let fg = theme.fg;
    let secondary = theme.token("text_secondary").unwrap_or([160, 160, 170]);

    // Title: VM name + "Settings".
    let title = format!("{} — Settings", vm.name);
    crate::vm_list::dt(font, buf, mx + 20, my + 16, &title, fg);

    // Left sidebar: section list.
    let side_w = 140i32;
    for s in 0..SettingsState::SECTIONS {
        let sy = my + 48 + s as i32 * 28;
        let label = SettingsState::section_label(s);
        let active = s == state.active_section;
        let c = if active { theme.accent } else { secondary };
        if active {
            // Active section highlight bar.
            buf.fill_rounded_rect(mx + 16, sy - 2, (side_w - 8) as u32, 24, 6, theme.accent);
            crate::vm_list::dt_small(font, buf, mx + 24, sy + 2, label, [255, 255, 255]);
        } else {
            crate::vm_list::dt_small(font, buf, mx + 24, sy + 2, label, c);
        }
    }

    // Right content area: current section details.
    let content_x = mx + side_w + 20;
    let content_y = my + 48;
    let content_w = cw - side_w - 40;
    paint_settings_section(buf, font, vm, state.active_section, content_x, content_y, content_w, fg, secondary);
}

fn paint_settings_section(
    buf: &mut Renderer,
    font: &mut FontCache,
    vm: &VmInfo,
    section: usize,
    x: i32,
    y: i32,
    _w: i32,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    let label = SettingsState::section_label(section);
    crate::vm_list::dt(font, buf, x, y, label, fg);

    let lines: Vec<String> = match section {
        0 => vec![
            format!("Name: {}", vm.name),
            format!("OS: {}", vm.os),
            format!("State: {}", vm.state.label()),
            format!("ID: {}", vm.id),
        ],
        1 => vec![
            format!("CPU cores: {}", vm.cpus),
            format!("Memory: {} GB", vm.ram_mib / 1024),
            String::from("Hot-plug: enabled"),
        ],
        2 => vec![
            String::from("Disk type: qcow2"),
            String::from("Bus: virtio-blk"),
            String::from("Snapshots: available"),
        ],
        3 => vec![
            String::from("Display: virtio-gpu"),
            String::from("3D acceleration: off"),
            String::from("Resolution: auto"),
        ],
        4 => vec![
            String::from("Mode: NAT"),
            String::from("Adapter: virtio-net"),
            String::from("Port forwarding: none"),
        ],
        5 => vec![
            String::from("Shared folders: none configured"),
            String::from("Auto-mount: disabled"),
        ],
        6 => vec![
            String::from("Clipboard sharing: bidirectional"),
            String::from("USB passthrough: disabled"),
        ],
        7 => vec![
            String::from("No snapshots yet"),
            String::from("Create one to save the current state"),
        ],
        _ => vec![],
    };
    for (i, line) in lines.iter().enumerate() {
        crate::vm_list::dt_small(font, buf, x, y + 28 + i as i32 * 22, line, secondary);
    }
}