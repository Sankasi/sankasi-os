//! BL2558, BL2559, BL2562, BL2569: the parts of the network rows that are not drawn.
//!
//! - [`connectivity`]: the probe of `http://nmcheck.gnome.org/check_network_status.txt` every 30 s (BL9794: a real endpoint with its
//!   expected body, and a fallback when it is unreachable), the portal state machine (open the login window,
//!   keep a warning once it is closed without logging in) and the NetworkManager `[connectivity]` drop-in that agrees with it; [`portal`],
//!   [`notifier`] and [`daemon`], which offer the login page through a notification (opened with `xdg-open`) and publish the state.
//! - [`eap`]: the WPA-Enterprise form model (PEAP, TLS, TTLS), which fields each method shows, validation and the NetworkManager
//!   `802-1x` settings it produces, and the mapping of a failed authentication to the message under the password field.
//! - [`airplane`]: Airplane Mode over rfkill (`/dev/rfkill`), atomic and restoring each radio's previous state.
//! - [`presence`]: the offline state model (offline, connected without internet, portal, online) with its tooltip texts and the file the
//!   top bar polls, and [`route`], the `unreachable` default route that makes an offline connect fail at once with EHOSTUNREACH.
pub mod airplane;
pub mod connectivity;
pub mod daemon;
pub mod eap;
pub mod notifier;
pub mod portal;
pub mod presence;
pub mod route;
