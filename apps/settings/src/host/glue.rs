//! The binding of the built-in declarations to the pane implementations (only the application has panes; the host-only
//! binary has none).

use crate::panels::Panel;

/// Every built-in pane implementation, and the identity it is bound to. This binds a declaration to the code that
/// renders it; everything else about the pane (symbol, vocabulary, roam, colour) comes from the declaration.
pub const BUILTIN_BINDINGS: [(&str, Panel); 24] = [
    ("display", Panel::Display),
    ("network", Panel::Network),
    ("bluetooth", Panel::Bluetooth),
    ("sound", Panel::Sound),
    ("power", Panel::Power),
    ("users", Panel::Users),
    ("wallpaper", Panel::Wallpaper),
    ("keyboard", Panel::Keyboard),
    ("appearance", Panel::Appearance),
    ("mouse-touchpad", Panel::MouseTouchpad),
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

