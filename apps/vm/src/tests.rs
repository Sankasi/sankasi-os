//! BL5272: tests for the Windows VM app UI surfaces.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL5272: VmApp constructs and its paint path is callable from main (shipped wiring).
#[test]
fn bl5272_vm_app_constructs_and_paints() {
    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);

    // Construct the app — this exercises vm_client::list_vms() and all module imports.
    let app = super::VmApp::new();
    // Paint the default view (VmList with empty state) into a real buffer.
    app.paint(&mut buf, &theme, &mut font);

    // Verify something was drawn: at least one non-background pixel exists.
    let bg = theme.bg;
    let pixels = buf.pixels();
    let has_ink = pixels.iter().any(|&px| {
        let c = [((px >> 16) & 0xFF) as u8, ((px >> 8) & 0xFF) as u8, (px & 0xFF) as u8];
        c != bg
    });
    assert!(has_ink, "BL5272: VmApp::paint must draw visible content on the buffer");
}

/// BL5272: the create wizard paints all four steps without panicking.
#[test]
fn bl5272_create_wizard_paints_all_steps() {
    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    let mut buf = Renderer::new(800, 600);
    let mut wizard = super::create_wizard::WizardState::new();

    for step in 0..super::create_wizard::WizardState::STEPS {
        wizard.step = step;
        buf.clear(theme.bg);
        super::create_wizard::paint(&mut buf, &theme, &mut font, &wizard);
    }
    // If we reach here without panicking, all four steps render.
}

/// BL5272: per-VM settings paints every section without panicking.
#[test]
fn bl5272_vm_settings_paints_all_sections() {
    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    let mut buf = Renderer::new(800, 600);
    let vm = super::vm_client::VmInfo {
        id: "test-uuid".into(),
        name: "Test VM".into(),
        os: "Windows 11 Pro".into(),
        state: super::vm_client::VmState::Running,
        cpus: 4,
        ram_mib: 8192,
        coherence: false,
    };
    let mut state = super::vm_settings::SettingsState::default();

    for s in 0..super::vm_settings::SettingsState::SECTIONS {
        state.active_section = s;
        buf.clear(theme.bg);
        super::vm_settings::paint(&mut buf, &theme, &mut font, &vm, &state);
    }
}

/// BL5272: console window paints both running and stopped states.
#[test]
fn bl5272_console_window_paints_running_and_stopped() {
    let theme = Theme::dark();
    let mut font = FontCache::new(14.0);
    let mut buf = Renderer::new(800, 600);

    for state in [super::vm_client::VmState::Running, super::vm_client::VmState::Stopped] {
        let vm = super::vm_client::VmInfo {
            id: "console-test".into(),
            name: "Console Test".into(),
            os: "Windows 11".into(),
            state,
            cpus: 2,
            ram_mib: 4096,
            coherence: false,
        };
        buf.clear(theme.bg);
        super::console_window::paint(&mut buf, &theme, &mut font, &vm);
    }
}

/// BL5272: vm_client stub returns an empty list (contract verified).
#[test]
fn bl5272_vm_client_stub_returns_empty_list() {
    let vms = super::vm_client::list_vms();
    assert!(vms.is_empty(), "BL5272: stub list_vms must return empty until BL5271 lands");
}

/// BL5272: vm_client stub operations return errors (contract verified).
#[test]
fn bl5272_vm_client_stub_operations_return_errors() {
    assert!(super::vm_client::start_vm("x").is_err());
    assert!(super::vm_client::stop_vm("x").is_err());
    assert!(super::vm_client::pause_vm("x").is_err());
    let cfg = super::vm_client::CreateVmConfig {
        name: "t".into(),
        os: "w".into(),
        cpus: 1,
        ram_mib: 1024,
        disk_gib: 10,
        iso_path: String::new(),
        local_user: "u".into(),
        virtio_drivers: true,
        spice_guest_tools: true,
    };
    assert!(super::vm_client::create_vm(&cfg).is_err());
}

/// BL5272: glass card surface draws rim light pixels (glass depth verification).
#[test]
fn bl5272_card_surface_has_rim_light_pixels() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 200);
    buf.clear(theme.bg);

    super::console_window::paint_card_surface(&mut buf, &theme, 10, 10, 180, 180);

    // The rim light adds white-ish pixels near the card edges. Check that at
    // least some pixels are brighter than the card tint alone would produce.
    let pixels = buf.pixels();
    let bright = pixels.iter().filter(|&&px| {
        let r = ((px >> 16) & 0xFF) as u8;
        let g = ((px >> 8) & 0xFF) as u8;
        let b = (px & 0xFF) as u8;
        r > 60 && g > 60 && b > 60
    }).count();
    assert!(bright > 10, "BL5272: card surface must have rim light pixels (found {} bright)", bright);
}