//! BL2559: the WPA-Enterprise (802.1X) connection dialog, an xdg dialog of its own like the print dialog: `view` is the state and the
//! focus order, `layout` puts the items on the 420 px dialog, `paint` draws them (the compositor gives the dialog its glass, e4 shadow and
//! radius), `nm` makes the connection with NetworkManager and `window` runs it. docs/design/network-flows.md section 2.
pub mod chooser;
pub mod layout;
pub mod nm;
pub mod paint;
pub mod view;
pub mod window;
