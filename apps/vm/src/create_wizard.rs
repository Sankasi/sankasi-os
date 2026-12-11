//! BL5272: Create VM wizard — four-step flow per BL5270 spec §7: OS selection,
//! resources, unattended install config (local account, virtio drivers, SPICE
//! guest tools), and review/confirm. Paints into a frosted card with step
//! indicators and Next/Back/Create buttons.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::vm_client::CreateVmConfig;

/// Wizard state: which step is active and the accumulated configuration.
#[derive(Clone, Debug)]
pub struct WizardState {
    /// Current step index (0 = OS, 1 = Resources, 2 = Unattended, 3 = Review).
    pub step: usize,
    /// Accumulated configuration (filled as the user advances).
    pub config: CreateVmConfig,
}

impl WizardState {
    pub fn new() -> Self {
        WizardState {
            step: 0,
            config: CreateVmConfig {
                name: String::from("Windows 11"),
                os: String::from("Windows 11 Pro"),
                cpus: 4,
                ram_mib: 8192,
                disk_gib: 64,
                iso_path: String::new(),
                local_user: String::from("User"),
                virtio_drivers: true,
                spice_guest_tools: true,
            },
        }
    }

    /// Total number of wizard steps.
    pub const STEPS: usize = 4;

    /// Step labels for the indicator bar.
    pub fn step_label(step: usize) -> &'static str {
        match step {
            0 => "Operating System",
            1 => "Resources",
            2 => "Unattended Install",
            3 => "Review",
            _ => "",
        }
    }

    /// Build the final config for submission to the BL5271 backend.
    pub fn build_config(&self) -> CreateVmConfig {
        self.config.clone()
    }
}

/// Paint the create wizard into `buf`.
pub fn paint(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &WizardState,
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

    // Title: "Create Virtual Machine" at top.
    crate::vm_list::dt(font, buf, mx + 20, my + 16, "Create Virtual Machine", fg);

    // Step indicator bar below title.
    let ind_y = my + 44;
    for s in 0..WizardState::STEPS {
        let ix = mx + 20 + s as i32 * ((cw - 40) / WizardState::STEPS as i32);
        let label = WizardState::step_label(s);
        let active = s == state.step;
        let done = s < state.step;
        let c = if active {
            theme.accent
        } else if done {
            fg
        } else {
            secondary
        };
        // Step number circle.
        buf.fill_circle(ix + 8, ind_y + 8, 8, c);
        // Step label text.
        crate::vm_list::dt_small(font, buf, ix + 20, ind_y + 2, label, c);
    }

    // Step content area.
    let content_y = ind_y + 36;
    match state.step {
        0 => paint_step_os(buf, theme, font, state, mx + 20, content_y, cw - 40, fg, secondary),
        1 => paint_step_resources(buf, theme, font, state, mx + 20, content_y, cw - 40, fg, secondary),
        2 => paint_step_unattended(buf, theme, font, state, mx + 20, content_y, cw - 40, fg, secondary),
        3 => paint_step_review(buf, theme, font, state, mx + 20, content_y, cw - 40, fg, secondary),
        _ => {}
    }

    // Navigation buttons at bottom: Back (ghost) and Next/Create (accent fill).
    let btn_y = my + ch - 56;
    let btn_h = 40u32;
    let btn_r = 12u32;
    // Back button (ghost, left-aligned).
    if state.step > 0 {
        crate::vm_list::dt(font, buf, mx + 20, btn_y + 10, "← Back", secondary);
    }
    // Next / Create button (accent fill, right-aligned).
    let next_label = if state.step + 1 >= WizardState::STEPS {
        "Create Virtual Machine"
    } else {
        "Next →"
    };
    let nw = 200i32;
    let nx = mx + cw - 20 - nw;
    buf.fill_rounded_rect(nx, btn_y, nw as u32, btn_h, btn_r, theme.accent);
    crate::vm_list::dt(font, buf, nx + 16, btn_y + 10, next_label, [255, 255, 255]);
}

fn paint_step_os(
    buf: &mut Renderer,
    _theme: &Theme,
    font: &mut FontCache,
    state: &WizardState,
    x: i32,
    y: i32,
    _w: i32,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    crate::vm_list::dt(font, buf, x, y, "Select operating system", fg);
    crate::vm_list::dt_small(font, buf, x, y + 24, &format!("OS: {}", state.config.os), secondary);
    crate::vm_list::dt_small(font, buf, x, y + 44, &format!("Name: {}", state.config.name), secondary);
    // ISO path or download indicator.
    let iso = if state.config.iso_path.is_empty() {
        "Download Windows 11 ARM/x64 ISO automatically"
    } else {
        &state.config.iso_path
    };
    crate::vm_list::dt_small(font, buf, x, y + 64, iso, secondary);
}

fn paint_step_resources(
    buf: &mut Renderer,
    _theme: &Theme,
    font: &mut FontCache,
    state: &WizardState,
    x: i32,
    y: i32,
    _w: i32,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    crate::vm_list::dt(font, buf, x, y, "Allocate resources", fg);
    crate::vm_list::dt_small(font, buf, x, y + 24, &format!("CPU cores: {}", state.config.cpus), secondary);
    crate::vm_list::dt_small(font, buf, x, y + 44, &format!("Memory: {} GB", state.config.ram_mib / 1024), secondary);
    crate::vm_list::dt_small(font, buf, x, y + 64, &format!("Disk: {} GB", state.config.disk_gib), secondary);
}

fn paint_step_unattended(
    buf: &mut Renderer,
    _theme: &Theme,
    font: &mut FontCache,
    state: &WizardState,
    x: i32,
    y: i32,
    _w: i32,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    crate::vm_list::dt(font, buf, x, y, "Unattended install options", fg);
    crate::vm_list::dt_small(font, buf, x, y + 24, &format!("Local account: {}", state.config.local_user), secondary);
    let virtio = if state.config.virtio_drivers { "✓" } else { "✗" };
    let spice = if state.config.spice_guest_tools { "✓" } else { "✗" };
    crate::vm_list::dt_small(font, buf, x, y + 44, &format!("{virtio} Attach virtio-win driver ISO"), secondary);
    crate::vm_list::dt_small(font, buf, x, y + 64, &format!("{spice} Install SPICE guest tools"), secondary);
    crate::vm_list::dt_small(font, buf, x, y + 88, "autounattend.xml generated automatically", secondary);
}

fn paint_step_review(
    buf: &mut Renderer,
    _theme: &Theme,
    font: &mut FontCache,
    state: &WizardState,
    x: i32,
    y: i32,
    _w: i32,
    fg: [u8; 3],
    secondary: [u8; 3],
) {
    crate::vm_list::dt(font, buf, x, y, "Review and create", fg);
    let cfg = &state.config;
    let lines = [
        format!("Name: {}", cfg.name),
        format!("OS: {}", cfg.os),
        format!("CPU: {} cores · RAM: {} GB · Disk: {} GB", cfg.cpus, cfg.ram_mib / 1024, cfg.disk_gib),
        format!("Account: {}", cfg.local_user),
        format!("VirtIO drivers: {}", if cfg.virtio_drivers { "yes" } else { "no" }),
        format!("SPICE guest tools: {}", if cfg.spice_guest_tools { "yes" } else { "no" }),
    ];
    for (i, line) in lines.iter().enumerate() {
        crate::vm_list::dt_small(font, buf, x, y + 24 + i as i32 * 20, line, secondary);
    }
}