//! BL9871 item 4 (design review 15 Dec: "the top-bar app menu ... shows Sankasi generic menus, not the app real menus"): the
//! session environment must let GTK3 and Qt apps export their real menus to the bar's `com.canonical.AppMenu.Registrar`
//! (sankasi-top-bar-native's appmenu_registrar, cd42eba100):
//!
//! - GTK3: the `appmenu-gtk3-module` package (shipped in sankasi-desktop's dependencies) puts
//!   `libappmenu-gtk-module.so` in the GTK module path; a GTK app loads it through `GTK_MODULES`. The compositor sets
//!   `GTK_MODULES` here so every child it starts (autostart entries, session restore, apps it launches) inherits it —
//!   the same pattern BL179 uses for `QT_QPA_PLATFORMTHEME`. When the module is not installed the value is left alone
//!   and the miss is logged: an unloadable module name would only slow every GTK app's start.
//! - Qt: no package and no variable. Qt itself hands its menu bar to `com.canonical.AppMenu.Registrar` when that name is owned as the app
//!   makes its first menu bar, on Wayland too (checked with Qt 5.15 and 6.8: no platform theme, gnome, gtk3, and qt5ct). Its window number means
//!   nothing on Wayland; the top bar tells the app by its process (appmenu_mgmt).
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
    // Debian's multiarch directory first: the package installs there (PC5: /usr/lib/x86_64-linux-gnu/gtk-3.0/modules)
    let mut dirs: Vec<PathBuf> = vec![
        format!("/usr/lib/{}-linux-gnu", std::env::consts::ARCH).into(),
        "/usr/lib64".into(),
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

/// `GTK_MODULES` for the apps of the session, from what it is now, and the module found. Without the module the value stays as it is.
pub fn gtk_modules_for_session(existing: Option<&str>) -> (String, Option<PathBuf>) {
    match appmenu_gtk_module_present(&gtk_module_roots()) {
        Some(p) => (gtk_modules_with_appmenu(existing), Some(p)),
        None => (existing.unwrap_or_default().to_string(), None),
    }
}

fn registrations_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("sankasi/app-menu-registrations.json"))
}

/// The registrar while there is no bar: it only writes down who registered.
struct KeptForTheBar(Option<PathBuf>);

impl KeptForTheBar {
    /// Take the window's old registration by `bus` out, and put the new one in.
    fn note(&self, window: u32, bus: &str, path: Option<&str>) -> std::io::Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        let mut rows: Vec<serde_json::Value> = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        rows.retain(|r| r["window"].as_u64() != Some(window as u64) || r["bus"].as_str() != Some(bus));
        rows.extend(path.map(|path| serde_json::json!({"window": window, "bus": bus, "path": path})));
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("held.tmp");
        std::fs::write(&tmp, serde_json::Value::from(rows).to_string())?;
        std::fs::rename(&tmp, file)
    }
}

#[zbus::interface(name = "com.canonical.AppMenu.Registrar")]
impl KeptForTheBar {
    fn register_window(&self, window: u32, path: zbus::zvariant::ObjectPath<'_>, #[zbus(header)] header: zbus::message::Header<'_>) -> zbus::fdo::Result<()> {
        let Some(bus) = header.sender() else { return Ok(()) };
        self.note(window, bus.as_str(), Some(path.as_str())).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    fn unregister_window(&self, window: u32, #[zbus(header)] header: zbus::message::Header<'_>) -> zbus::fdo::Result<()> {
        let Some(bus) = header.sender() else { return Ok(()) };
        self.note(window, bus.as_str(), None).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

/// Own `com.canonical.AppMenu.Registrar` whenever the top bar does not: the bar replaces this owner, and the bus gives the name back when the
/// bar ends. appmenu-gtk-module (25.04) puts the menu bar GTK makes of an application's menu into that same menu when an app starts with no
/// registrar on the bus, and the app dies of it. True when the name is held (or the bar has it already).
///
/// A Qt app registers its window once and takes the menu out of the window when the name is owned, so what is registered here is kept for the
/// bar, in the file it starts from (`app-menu-registrations.json`, its appmenu_registrar).
pub fn hold_registrar_name() -> bool {
    use zbus::fdo::RequestNameFlags as F;
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("appmenu-name".into()).spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        rt.block_on(async move {
            let held = async {
                let conn = zbus::Connection::session().await?;
                conn.object_server().at("/com/canonical/AppMenu/Registrar", KeptForTheBar(registrations_file())).await?;
                conn.request_name_with_flags("com.canonical.AppMenu.Registrar", F::AllowReplacement.into()).await?;
                zbus::Result::Ok(conn)
            };
            match held.await {
                Ok(_conn) => {
                    let _ = tx.send(true);
                    std::future::pending::<()>().await
                }
                Err(e) => tracing::warn!("BL9871: the menu registrar's name is not held: {e}"),
            }
        });
    });
    rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(false)
}

/// The session environment BL9871 needs (call once after the first frame, with the other deferred start-up work): `GTK_MODULES` carries
/// the appmenu GTK module when it is installed. Returns the module found.
pub fn ship() -> Option<PathBuf> {
    let (value, found) = gtk_modules_for_session(std::env::var("GTK_MODULES").ok().as_deref());
    match &found {
        Some(_) if !hold_registrar_name() => {
            tracing::warn!("BL9871: no GTK_MODULES: with nobody owning the registrar's name GTK 3 apps would die at their start");
            return None;
        }
        Some(path) => {
            std::env::set_var("GTK_MODULES", &value);
            tracing::info!("BL9871: GTK_MODULES={value} ({} found), GTK3 apps export their menus to the bar", path.display());
        }
        None => tracing::warn!("BL9871: appmenu-gtk3-module is not installed; GTK3 apps keep their in-window menus (GTK_MODULES untouched)"),
    }
    found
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
    fn bl9871_a_registration_without_a_bar_is_kept_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sankasi/app-menu-registrations.json");
        let held = KeptForTheBar(Some(file.clone()));
        let read = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        held.note(1, ":1.5", Some("/MenuBar/1")).unwrap();
        held.note(1, ":1.6", Some("/MenuBar/1")).unwrap();
        held.note(1, ":1.5", Some("/MenuBar/2")).unwrap();
        // two Qt apps both call their first Wayland window 1
        assert_eq!(read(), serde_json::json!([{"window": 1, "bus": ":1.6", "path": "/MenuBar/1"}, {"window": 1, "bus": ":1.5", "path": "/MenuBar/2"}]));
        held.note(1, ":1.6", None).unwrap();
        assert_eq!(read(), serde_json::json!([{"window": 1, "bus": ":1.5", "path": "/MenuBar/2"}]));
    }
}
