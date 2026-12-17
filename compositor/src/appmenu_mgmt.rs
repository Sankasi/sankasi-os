//! BL9871 items 2 and 4: where a Wayland window's own menus are on the session bus.
//!
//! An X11 app names its window to `com.canonical.AppMenu.Registrar`; a Wayland app cannot, so it tells the compositor:
//! - GTK (GtkApplication's menu bar, and any GTK 3 menu bar through appmenu-gtk-module): `gtk_shell1`, `gtk_surface1.set_dbus_properties`:
//!   the paths of its `org.gtk.Menus` and `org.gtk.Actions`;
//! - KDE's and other apps: `org_kde_kwin_appmenu`, the address of a `com.canonical.dbusmenu`.
//!
//! Both go to `$XDG_RUNTIME_DIR/sankasi/window-menus.json`, which the top bar reads (its appmenu_registrar): every window's id, app id, client
//! PID and whether it has the focus, and the menu's address when it has one. The PID is for apps that do use the registrar from Wayland
//! (Qt): it says which app the caller is. No titles: the file says nothing of what is on the screen.
//!
//! appmenu-gtk-module (25.04) names the menu of a plain GTK 3 window before the window exists, so the address is lost, and still takes the menu
//! bar out of the window. Such a window is marked `gtk_unnamed`: the bar finds the menu at the module's own path on the client's connection.
//!
//! `gtk_shell1` says the shell shows menu bars (`global_menu_bar`), so GTK leaves them out of the window, and nothing else of it is used.

#![allow(non_upper_case_globals, non_camel_case_types, unused_imports, missing_docs, clippy::all)]

pub mod kde {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/org_kde_kwin_appmenu.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/org_kde_kwin_appmenu.xml");
}

pub mod gtk {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/gtk-shell.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/gtk-shell.xml");
}

use crate::state::{CompositorState, WindowId};
use crate::wayland_socket::WaylandServerState as S;
use gtk::gtk_shell1::{self, GtkShell1};
use gtk::gtk_surface1::{self, GtkSurface1};
use kde::org_kde_kwin_appmenu::{self as appmenu, OrgKdeKwinAppmenu};
use kde::org_kde_kwin_appmenu_manager::{self as manager, OrgKdeKwinAppmenuManager};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};
use std::collections::HashMap;

/// Version 5 adds title bar gestures, which the compositor's own title bars do not take from a client.
const GTK_SHELL_VERSION: u32 = 4;
/// `gtk_shell1.capability.global_menu_bar`
const GLOBAL_MENU_BAR: u32 = 2;

/// The menu of one window, as its client described it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    /// a `com.canonical.dbusmenu`
    DbusMenu { bus: String, path: String },
    /// an `org.gtk.Menus` at `menubar`; its `app.` and `win.` actions are `org.gtk.Actions` at `app` and `window`
    Gtk { bus: String, menubar: String, app: String, window: String },
}

/// A bus name or object path as a client sent it: at most 255 printable ASCII characters, else it is none.
fn name(s: &str) -> Option<String> {
    (!s.is_empty() && s.len() <= 255 && s.bytes().all(|b| b.is_ascii_graphic())).then(|| s.to_string())
}

fn path(s: Option<&str>) -> Option<String> {
    s.filter(|p| p.starts_with('/')).and_then(name)
}

#[derive(Default)]
pub struct State {
    kde: Vec<(OrgKdeKwinAppmenu, WlSurface, Option<Address>)>,
    gtk: Vec<(GtkSurface1, WlSurface, Option<Address>)>,
    /// what was last written, as a hash
    written: Option<u64>,
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, OrgKdeKwinAppmenuManager, _>(2, ());
    dh.create_global::<S, GtkShell1, _>(GTK_SHELL_VERSION, ());
}

impl GlobalDispatch<OrgKdeKwinAppmenuManager, ()> for S {
    fn bind(_: &mut S, _: &DisplayHandle, _: &Client, resource: New<OrgKdeKwinAppmenuManager>, _: &(), data_init: &mut DataInit<'_, S>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<OrgKdeKwinAppmenuManager, ()> for S {
    fn request(state: &mut S, _: &Client, _: &OrgKdeKwinAppmenuManager, request: manager::Request, _: &(), _: &DisplayHandle, data_init: &mut DataInit<'_, S>) {
        if let manager::Request::Create { id, surface } = request {
            let m = data_init.init(id, ());
            state.appmenu_mgmt.kde.push((m, surface, None));
        }
    }
}

impl Dispatch<OrgKdeKwinAppmenu, ()> for S {
    fn request(state: &mut S, _: &Client, m: &OrgKdeKwinAppmenu, request: appmenu::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, S>) {
        if let appmenu::Request::SetAddress { service_name, object_path } = request {
            if let Some((.., a)) = state.appmenu_mgmt.kde.iter_mut().find(|(x, ..)| x == m) {
                *a = name(&service_name).zip(path(Some(&object_path))).map(|(bus, path)| Address::DbusMenu { bus, path });
            }
        }
    }

    fn destroyed(state: &mut S, _: smithay::reexports::wayland_server::backend::ClientId, m: &OrgKdeKwinAppmenu, _: &()) {
        state.appmenu_mgmt.kde.retain(|(x, ..)| x != m);
    }
}

impl GlobalDispatch<GtkShell1, ()> for S {
    fn bind(_: &mut S, _: &DisplayHandle, _: &Client, resource: New<GtkShell1>, _: &(), data_init: &mut DataInit<'_, S>) {
        data_init.init(resource, ()).capabilities(GLOBAL_MENU_BAR);
    }
}

impl Dispatch<GtkShell1, ()> for S {
    fn request(state: &mut S, _: &Client, _: &GtkShell1, request: gtk_shell1::Request, _: &(), _: &DisplayHandle, data_init: &mut DataInit<'_, S>) {
        if let gtk_shell1::Request::GetGtkSurface { gtk_surface, surface } = request {
            let g = data_init.init(gtk_surface, ());
            state.appmenu_mgmt.gtk.push((g, surface, None));
        }
    }
}

impl Dispatch<GtkSurface1, ()> for S {
    fn request(state: &mut S, _: &Client, g: &GtkSurface1, request: gtk_surface1::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, S>) {
        if let gtk_surface1::Request::SetDbusProperties { menubar_path, window_object_path, application_object_path, unique_bus_name, .. } = request {
            if let Some((.., a)) = state.appmenu_mgmt.gtk.iter_mut().find(|(x, ..)| x == g) {
                *a = unique_bus_name.as_deref().and_then(name).zip(path(menubar_path.as_deref())).map(|(bus, menubar)| Address::Gtk {
                    bus,
                    menubar,
                    app: path(application_object_path.as_deref()).unwrap_or_default(),
                    window: path(window_object_path.as_deref()).unwrap_or_default(),
                });
            }
        }
    }

    fn destroyed(state: &mut S, _: smithay::reexports::wayland_server::backend::ClientId, g: &GtkSurface1, _: &()) {
        state.appmenu_mgmt.gtk.retain(|(x, ..)| x != g);
    }
}

/// One window of the file.
#[derive(Hash)]
struct Row<'a> {
    id: WindowId,
    app_id: &'a str,
    pid: i32,
    focused: bool,
    menu: Option<&'a Address>,
    x11: bool,
    /// a GTK window that named no menu
    gtk_unnamed: bool,
}

fn json(rows: &[Row]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|r| {
            let mut v = serde_json::json!({"id": r.id.0, "app_id": r.app_id, "pid": r.pid, "focused": r.focused});
            if r.x11 {
                v["x11"] = true.into();
            }
            match r.menu {
                Some(Address::DbusMenu { bus, path }) => v["dbusmenu"] = serde_json::json!({"bus": bus, "path": path}),
                Some(Address::Gtk { bus, menubar, app, window }) => v["gtk"] = serde_json::json!({"bus": bus, "menubar": menubar, "app": app, "window": window}),
                None if r.gtk_unnamed => v["gtk_unnamed"] = true.into(),
                None => {}
            }
            v
        })
        .collect();
    serde_json::json!({ "windows": rows }).to_string()
}

pub fn file() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| std::path::PathBuf::from(d).join("sankasi/window-menus.json"))
}

impl State {
    pub fn address_of(&self, s: &WlSurface) -> Option<&Address> {
        let kde = self.kde.iter().rev().find(|(_, x, a)| x == s && a.is_some());
        let gtk = || self.gtk.iter().rev().find(|(_, x, a)| x == s && a.is_some()).and_then(|x| x.2.as_ref());
        kde.and_then(|x| x.2.as_ref()).or_else(gtk)
    }

    /// Writes the file when what it would say changed. Called on every pass of the main loop.
    pub fn publish(&mut self, state: &CompositorState, surfaces: &HashMap<WindowId, WlSurface>, dh: &DisplayHandle) {
        use std::hash::{Hash, Hasher};
        let mut rows: Vec<Row> = surfaces
            .iter()
            .filter_map(|(id, s)| {
                let w = state.windows.get(id)?;
                let pid = s.client().and_then(|c| c.get_credentials(dh).ok()).map_or(0, |c| c.pid);
                let menu = self.address_of(s);
                let gtk_unnamed = menu.is_none() && self.gtk.iter().any(|(_, x, _)| x == s);
                Some(Row { id: *id, app_id: &w.app_id, pid, focused: state.focused_window == Some(*id), menu, x11: crate::xwayland::is_x11_window(*id), gtk_unnamed })
            })
            .collect();
        rows.sort_by_key(|r| r.id.0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        rows.hash(&mut h);
        let now = h.finish();
        if self.written == Some(now) {
            return;
        }
        let text = json(&rows);
        self.written = Some(now);
        let Some(to) = file() else { return };
        let tmp = to.with_extension("tmp");
        let wrote = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&tmp, text)).and_then(|()| std::fs::rename(&tmp, &to));
        if let Err(e) = wrote {
            tracing::warn!("BL9871: {}: {e}", to.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9871_only_a_bus_address_is_taken_from_a_client() {
        assert_eq!(name(":1.42").as_deref(), Some(":1.42"));
        assert_eq!(path(Some("/org/appmenu/gtk/window/0")).as_deref(), Some("/org/appmenu/gtk/window/0"));
        for bad in ["", "a b", "\n", "\u{e9}", &"x".repeat(256)] {
            assert_eq!(name(bad), None, "{bad:?}");
        }
        assert_eq!(path(Some("org/x")), None);
        assert_eq!(path(None), None);
    }

    #[test]
    fn bl9871_the_file_names_every_window_and_the_menus_there_are() {
        let gtk = Address::Gtk { bus: ":1.7".into(), menubar: "/m".into(), app: "/a".into(), window: String::new() };
        let row = |id, menu| Row { id: WindowId(id), app_id: "org.example.App", pid: 12, focused: id == 1, menu, x11: id == 2, gtk_unnamed: id == 3 };
        let v: serde_json::Value = serde_json::from_str(&json(&[row(1, Some(&gtk)), row(2, None), row(3, None)])).unwrap();
        assert_eq!(v["windows"][0]["gtk"], serde_json::json!({"bus": ":1.7", "menubar": "/m", "app": "/a", "window": ""}));
        assert_eq!((v["windows"][0]["focused"].as_bool(), v["windows"][1]["pid"].as_i64()), (Some(true), Some(12)));
        assert!(v["windows"][1].get("gtk_unnamed").is_none() && v["windows"][2]["gtk_unnamed"] == true);
        assert!(v["windows"][1].get("gtk").is_none() && v["windows"][1].get("dbusmenu").is_none());
    }
}
