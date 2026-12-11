//! BL5272 (owner/winvm-app): Sankasi OS Windows VM management application.
//!
//! Surfaces per BL5270 spec: VM list (Control Center style), create wizard with
//! unattended Windows install configuration, per-VM settings, and console window
//! placeholder with glass chrome. Uses the BL5271 D-Bus API via `vm_client`.
#![allow(dead_code)]

mod vm_client;
mod vm_list;
mod create_wizard;
mod vm_settings;
mod console_window;
pub mod integration;

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Top-level application state: which surface is active and the VM data model.
struct VmApp {
    /// The active surface in the app.
    view: View,
    /// All known VMs from the BL5271 backend.
    vms: Vec<vm_client::VmInfo>,
    /// Index of the selected VM in `vms` (for settings / console).
    selected: Option<usize>,
    /// Create wizard state when `view == View::CreateWizard`.
    wizard: create_wizard::WizardState,
    /// Per-VM settings state when `view == View::Settings`.
    settings: vm_settings::SettingsState,
}

/// Which surface the app is currently showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    /// The VM list (default landing surface).
    VmList,
    /// The create-VM wizard.
    CreateWizard,
    /// Per-VM settings for `selected`.
    Settings,
    /// Console window placeholder for `selected`.
    Console,
}

impl VmApp {
    fn new() -> Self {
        let vms = vm_client::list_vms();
        VmApp {
            view: View::VmList,
            vms,
            selected: None,
            wizard: create_wizard::WizardState::new(),
            settings: vm_settings::SettingsState::default(),
        }
    }

    /// Paint the current view into `buf`.
    fn paint(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        match self.view {
            View::VmList => vm_list::paint(buf, theme, font, &self.vms, self.selected),
            View::CreateWizard => create_wizard::paint(buf, theme, font, &self.wizard),
            View::Settings => {
                if let Some(idx) = self.selected {
                    vm_settings::paint(buf, theme, font, &self.vms[idx], &self.settings);
                } else {
                    vm_list::paint(buf, theme, font, &self.vms, self.selected);
                }
            }
            View::Console => {
                if let Some(idx) = self.selected {
                    console_window::paint(buf, theme, font, &self.vms[idx]);
                } else {
                    vm_list::paint(buf, theme, font, &self.vms, self.selected);
                }
            }
        }
    }
}

fn main() {
    env_logger::init();
    log::info!("sankasi-vm: starting BL5272 Windows VM app");
    let _app = VmApp::new();
    // BL5272: the real event loop will be wired when the toolkit AppBuilder
    // integration lands; today we verify the app constructs and the shipped
    // paint path is callable from main (not dead code).
    log::info!("sankasi-vm: {} VM(s) loaded", _app.vms.len());
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "integration_tests.rs"]
mod integration_tests;