// Desktop sheaf logic core (docs/design/desktop-sheaf.md). Pure models, no rendering.
// Keyboard handling (on_key / key_when) for sheaf tiles stays in engine/src/sheaf.rs and
// engine/src/app.rs (desktop_layout, canvas_space, canvas_key); this module holds the
// state machine (section 8) and the arc geometry (section 4).
pub mod state;
pub mod desktop;
pub mod arc;
pub mod hit;
pub mod view_store;
pub mod folder;
pub mod thumbs;
pub mod cost;
pub mod menu;
pub mod hover;
pub mod motion;
pub mod input;
pub mod keys;
pub mod cap;
pub mod persist;
pub mod present;
pub mod a11y;
pub mod failure;
pub mod runtime;
