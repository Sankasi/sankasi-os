//! BL9871 item 4 (design review 15 Dec: "the top-bar app menu ... shows Sankasi generic menus, not the app real menus"): the
//! session environment must let GTK3 and Qt apps export their real menus to the bar's `com.canonical.AppMenu.Registrar`
//! (sankasi-top-bar-native's appmenu_registrar, cd42eba100):
//!
//! - GTK3: the `appmenu-gtk3-module` package (shipped in sankasi-desktop's dependencies) puts
//!   `libappmenu-gtk-module.so` in the GTK module path; a GTK app loads it through `GTK_MODULES`. The compositor sets
//!   `GTK_MODULES` here so every child it starts (autostart entries, session restore, apps it launches) inherits it —
//!   the same pattern BL179 uses for `QT_QPA_PLATFORMTHEME`. When the module is not installed the value is left alone
//!   and the miss is logged: an unloadable module name would only slow every GTK app's start.
//! - Qt: no package and no variable — qtbase itself owns `com.canonical.AppMenu.Registrar` support since 5.7:
//!   `QGenericUnixTheme`/`QGnomeTheme` create a `QDBusMenuBar` when the registrar service is registered (checked once
//!   when the app's first menu bar is created). The bar takes the name at session start, before any app, so Qt apps
//!   launched afterwards export their menus. What would break it is a platform theme that does not create a menu bar
//!   (qt5ct); `ship` logs which case the session is in.
//!
//! The pure functions take their directories/values as arguments so the tests pin the logic without touching the
//! session's environment.

use std::path::{Path, PathBuf};

/// The GTK module name the appmenu GTK3 module registers under (the package's own README: `xfconf-query ... -s
/// "appmenu-gtk-module"`).
pub const GTK_APPMENU_MODULE: &str = "appmenu-gtk-module";

/// The module file names that count as the appmenu GTK module shipped: the Debian package `appmenu-gtk3-module`
/// installs `libappmenu-gtk-module.so`; the Unity-era `libappmenu-gtk3.so` spelling is accepted too.
const MODULE_FILES: [&str; 2] = ["libappmenu-gtk-module.so", "libappmenu-gtk3.so"];

/// GTK's own module search roots (the `<root>/gtk-3.0/modules` dir): every system library dir and `$HOME/.local/lib`.
pub fn gtk_module_roots() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![
        "/usr/lib".into(),
        "/usr/lib32".into(),
        "/usr/local/lib".into(),
    ];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/lib"));
    }
    dirs
}

/// The appmenu GTK module shipped on this system: the first root whose `gtk-3.0/modules` dir holds one of
/// [`MODULE_FILES`]. `None` when the package is not installed.
pub fn appmenu_gtk_module_present(roots: &[PathBuf]) -> Option<PathBuf> {
    for base in roots {
        let root = base.join("gtk-3.0/modules");
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        let paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        if let Some(name) = MODULE_FILES.iter().find(|name| paths.contains(&root.join(name))) {
            return Some(root.join(name));
        }
    }
    None
}

/// `GTK_MODULES` with the appmenu module appended: the existing entries keep their order, the module is added once
/// (already-present spellings of it are not duplicated). Empty input yields just the module.
pub fn gtk_modules_with_appmenu(existing: Option<&str>) -> String {
    let mut parts: Vec<String> = existing
        .unwrap_or_default()
        .split(':')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && p != GTK_APPMENU_MODULE)
        .collect();
    parts.push(GTK_APPMENU_MODULE.to_string());
    parts.join(":")
}

/// What `ship` did, for the log and the tests.
#[derive(Debug, PartialEq, Eq)]
pub enum Shipped {
    /// the module was found and `GTK_MODULES` now carries it
    GtkModule(PathBuf),
    /// the package is not installed; `GTK_MODULES` was left alone
    GtkModuleMissing,
}

/// The session environment BL9871 needs (call once after the first frame, with the other deferred start-up work):
/// `GTK_MODULES` carries the appmenu GTK module when it is installed.
pub fn ship() -> Shipped {
    let found = appmenu_gtk_module_present(&gtk_module_roots());
    let existing = std::env::var("GTK_MODULES").ok();
    match &found {
        Some(path) => {
            let value = gtk_modules_with_appmenu(existing.as_deref());
            std::env::set_var("GTK_MODULES", &value);
            tracing::info!("BL9871: GTK_MODULES={value} ({} found), GTK3 apps export their menus to the bar", path.display());
            Shipped::GtkModule(path.clone())
        }
        None => {
            tracing::warn!("BL9871: appmenu-gtk3-module is not installed; GTK3 apps keep their in-window menus (GTK_MODULES untouched)");
            Shipped::GtkModuleMissing
        }
    }
}

/// The Qt platform themes whose `createPlatformMenuBar` makes a `QDBusMenuBar` to the bar's registrar (qtbase:
/// QGenericUnixTheme, QGnomeTheme, QKdeTheme). Anything else — qt5ct, gtk3, … — does not, so Qt apps under it keep
/// their in-window menus.
pub fn qt_theme_exports_menus(theme: &str) -> bool {
    matches!(theme.trim().to_ascii_lowercase().as_str(), "" | "generic" | "gnome" | "kde")
}

/// Qt needs no environment (qtbase owns the registrar since 5.7); this only reports which case the session is in.
pub fn qt_appmenu_note() -> &'static str {
    let theme = std::env::var("QT_QPA_PLATFORMTHEME").unwrap_or_default();
    if qt_theme_exports_menus(&theme) {
        "BL9871: Qt apps export their menus to the bar's registrar (qtbase's QDBusMenuBar)"
    } else {
        tracing::debug!("BL9871: QT_QPA_PLATFORMTHEME={theme} does not create a QDBusMenuBar; Qt apps keep in-window menus");
        "BL9871: the session's Qt platform theme does not export menus to the bar"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9871_gtk_modules_gets_the_appmenu_module_once_and_keeps_the_rest() {
        assert_eq!(gtk_modules_with_appmenu(None), "appmenu-gtk-module");
        assert_eq!(gtk_modules_with_appmenu(Some("")), "appmenu-gtk-module");
        assert_eq!(gtk_modules_with_appmenu(Some("atk-bridge")), "atk-bridge:appmenu-gtk-module");
        assert_eq!(gtk_modules_with_appmenu(Some("gail:atk-bridge:appmenu-gtk-module")), "gail:atk-bridge:appmenu-gtk-module");
        assert_eq!(gtk_modules_with_appmenu(Some(" gail : appmenu-gtk-module :")), "gail:appmenu-gtk-module");
    }

    #[test]
    fn bl9871_the_module_is_found_where_the_package_installs_it() {
        let tmp = std::env::temp_dir().join(format!("bl9871-appmenu-env-{}", std::process::id()));
        let mods = tmp.join("gtk-3.0/modules");
        std::fs::create_dir_all(&mods).unwrap();
        // nothing shipped yet
        assert_eq!(appmenu_gtk_module_present(&[tmp.join("nowhere")]), None);
        assert_eq!(appmenu_gtk_module_present(&[tmp.clone()]), None);
        // the package's file
        std::fs::write(mods.join("libappmenu-gtk-module.so"), b"").unwrap();
        assert_eq!(appmenu_gtk_module_present(&[tmp.clone()]), Some(mods.join("libappmenu-gtk-module.so")));
        // the Unity-era spelling counts too
        std::fs::remove_file(mods.join("libappmenu-gtk-module.so")).unwrap();
        std::fs::write(mods.join("libappmenu-gtk3.so"), b"").unwrap();
        assert_eq!(appmenu_gtk_module_present(&[tmp.clone()]), Some(mods.join("libappmenu-gtk3.so")));
        // an unrelated module is not it
        std::fs::remove_file(mods.join("libappmenu-gtk3.so")).unwrap();
        std::fs::write(mods.join("libsome-other-module.so"), b"").unwrap();
        assert_eq!(appmenu_gtk_module_present(&[tmp.clone()]), None);
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn bl9871_the_qt_note_names_the_dbusmenu_aware_themes() {
        assert!(qt_theme_exports_menus(""), "no theme: the generic fallback");
        assert!(qt_theme_exports_menus("gnome") && qt_theme_exports_menus("KDE") && qt_theme_exports_menus(" generic "));
        assert!(!qt_theme_exports_menus("qt5ct"), "qt5ct does not create a menu bar");
        assert!(!qt_theme_exports_menus("gtk3"));
    }
}