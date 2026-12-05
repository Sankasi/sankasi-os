//! The Sankasi backend of xdg-desktop-portal (BL293, BL406).
//!
//! xdg-desktop-portal (the frontend, `org.freedesktop.portal.Desktop`) is what Firefox, Chromium, GTK, Qt and Flatpak
//! apps talk to. It finds this backend through `sankasi.portal` (name `org.freedesktop.impl.portal.desktop.sankasi`, the
//! interfaces below) and `sankasi-portals.conf`, which prefers it for the session `XDG_CURRENT_DESKTOP=sankasi`. Every
//! method here is the backend ("impl") interface: it gets the request `handle`, does the work (a dialog, a capture) and
//! returns `(response, results)`; the frontend turns that into the Response signal the app waits for.
//!
//! - FileChooser: Sankasi's file dialog (Files in picker mode)
//! - Screenshot + Access: the compositor's own capture, behind its trusted question (the capture door)
//! - Settings: `org.freedesktop.appearance` follows the theme live
//! - Notification: Sankasi's notification daemon
//! - AppChooser: which app opens a URI or file
//! - Print: PreparePrint opens the print dialog (a real window) and returns the settings; Print submits the document to CUPS
//! - ScreenCast (feature `pipewire`): screen and window sharing as a PipeWire video node, asked and stopped on the compositor
pub mod app_recency;
pub mod appchooser;
pub mod capture_auth;
pub mod door;
pub mod filechooser;
pub mod grant;
pub mod notification;
pub mod print;
#[cfg(feature = "pipewire")]
pub mod pwcast;
#[cfg(feature = "pipewire")]
pub mod screencast;
pub mod request;
pub mod screenshot;
pub mod settings;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The well-known name and the object path of the backend.
pub const BACKEND_NAME: &str = "org.freedesktop.impl.portal.desktop.sankasi";
pub const OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";

/// The hooks the backend runs; `from_env` reads them, tests pass their own.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// the file dialog (None: `sankasi-files --pick`)
    pub picker: Option<PathBuf>,
    /// the compositor's portal capture door (None: Screenshot is not offered and Access is denied)
    pub door: Option<PathBuf>,
    pub app_chooser: Option<PathBuf>,
    /// the print dialog (None: `sankasi-print-dialog`)
    pub print_dialog: Option<PathBuf>,
    /// CUPS (None: the system's)
    pub cups: Option<sankasi_print::ipp::Endpoint>,
    /// BL2500: where the file chooser keeps each app's last folder (None: it does not)
    pub state_dir: Option<PathBuf>,
    /// desktop.json
    pub desktop_json: PathBuf,
    pub poll: std::time::Duration,
}

impl Config {
    pub fn from_env() -> Config {
        let p = |k: &str| std::env::var_os(k).map(PathBuf::from);
        Config {
            picker: p("SANKASI_PORTAL_PICKER"),
            door: door::default_path(),
            app_chooser: p("SANKASI_PORTAL_APPCHOOSER"),
            print_dialog: p("SANKASI_PORTAL_PRINT_DIALOG"),
            cups: std::env::var("SANKASI_PORTAL_CUPS").ok().and_then(|s| sankasi_print::ipp::Endpoint::parse(&s)),
            state_dir: filechooser::default_state_dir(),
            desktop_json: settings::desktop_json_path(),
            poll: std::time::Duration::from_millis(500),
        }
    }
}

/// Export every interface on `conn`, take the backend's name and start the watchers.
pub async fn serve(conn: &zbus::Connection, cfg: Config) -> zbus::Result<()> {
    let appearance = Arc::new(Mutex::new(settings::read_appearance(&cfg.desktop_json)));
    let shown: notification::Shown = Default::default();
    let os = conn.object_server();
    os.at(OBJECT_PATH, filechooser::FileChooserImpl { picker: cfg.picker.clone(), state_dir: cfg.state_dir.clone() }).await?;
    os.at(OBJECT_PATH, screenshot::ScreenshotImpl { door: cfg.door.clone() }).await?;
    os.at(OBJECT_PATH, screenshot::AccessImpl { door: cfg.door.clone() }).await?;
    os.at(OBJECT_PATH, settings::SettingsImpl { state: appearance.clone() }).await?;
    os.at(OBJECT_PATH, notification::NotificationImpl { conn: conn.clone(), shown: shown.clone() }).await?;
    os.at(OBJECT_PATH, appchooser::AppChooserImpl { chooser: cfg.app_chooser.clone() }).await?;
    os.at(OBJECT_PATH, print::PrintImpl::new(cfg.print_dialog.clone(), cfg.cups.clone())).await?;
    #[cfg(feature = "pipewire")]
    os.at(OBJECT_PATH, screencast::ScreenCastImpl { door: cfg.door.clone(), sessions: Default::default() }).await?;
    conn.request_name(BACKEND_NAME).await?;
    tokio::spawn(settings::watch(conn.clone(), cfg.desktop_json.clone(), appearance, cfg.poll));
    tokio::spawn(notification::forward_actions(conn.clone(), shown));
    Ok(())
}
