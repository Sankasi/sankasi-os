//! The binding of the built-in declarations to the pane implementations (only the application has panes; the host-only
//! binary has none).

use crate::panels::Panel;

/// Every built-in pane implementation, and the identity it is bound to. This binds a declaration to the code that
/// renders it; everything else about the pane (symbol, vocabulary, roam, colour) comes from the declaration.
// BL9900: the Trackpad pane joined the built-in bindings as its own destination, split out of the combined Mouse & Touchpad row.
// BL9883: the Wi-Fi pane joined as its own destination.
pub const BUILTIN_BINDINGS: [(&str, Panel); 41] = [
    ("display", Panel::Display),
    ("network", Panel::Network),
    // BL9883: Wi-Fi with its own pane.
    ("wifi", Panel::Wifi),
    ("bluetooth", Panel::Bluetooth),
    ("sound", Panel::Sound),
    ("power", Panel::Power),
    ("users", Panel::Users),
    ("wallpaper", Panel::Wallpaper),
    ("keyboard", Panel::Keyboard),
    ("appearance", Panel::Appearance),
    ("mouse-touchpad", Panel::MouseTouchpad),
    ("mouse", Panel::Mouse),
    ("trackpad", Panel::Trackpad),
    ("date-time", Panel::DateTime),
    ("notifications", Panel::Notifications),
    ("privacy-security", Panel::PrivacySecurity),
    ("default-apps", Panel::DefaultApps),
    ("apps", Panel::Apps),
    ("startup", Panel::Startup),
    ("desktop-dock", Panel::DesktopDock),
    ("printers", Panel::Printers),
    ("region-language", Panel::RegionLanguage),
    ("accessibility", Panel::Accessibility),
    ("about", Panel::About),
    ("updates", Panel::Updates),
    ("biometrics", Panel::Biometrics),
    // BL2780: Focus mode allowed-apps editor pane.
    ("focus", Panel::Focus),
    ("sankasi-assistant", Panel::SankasiAssistant),
    // BL10090: Sankasi Paired Computers.
    ("paired-computers", Panel::PairedComputers),
    ("screen-time", Panel::ScreenTime),
    ("airdrop-handoff", Panel::AirDropHandoff),
    ("autofill-passwords", Panel::AutofillPasswords),
    ("sharing", Panel::Sharing),
    ("backups", Panel::Backups),
    ("startup-disk", Panel::StartupDisk),
    ("transfer-reset", Panel::TransferReset),
    ("login-items-extensions", Panel::LoginItemsExtensions),
    ("lock-screen", Panel::LockScreen),
    // BL9891: the Spotlight page (owner/settings-mac-spotlight).
    ("spotlight", Panel::Spotlight),
    // BL10004: the Storage pane (owner/settings-mac-general-storage): the BL9904 page bound to its own identity.
    ("storage", Panel::Storage),
    // BL9914: the General hub — the page the About sub-page sits on.
    ("general", Panel::General),
];

/// The built-in pane implementation bound to `id`, if any.
pub fn panel_for(id: &str) -> Option<Panel> {
    BUILTIN_BINDINGS.iter().find(|(i, _)| *i == id).map(|(_, p)| *p)
}

/// The identity a built-in pane is declared under.
pub fn id_of(panel: Panel) -> &'static str {
    if let Panel::Contributed(c) = panel {
        return c.id;
    }
    BUILTIN_BINDINGS
        .iter()
        .find(|(_, p)| std::mem::discriminant(p) == std::mem::discriminant(&panel))
        .map(|(i, _)| *i)
        .expect("every Panel has a binding")
}

