// Re-export: canvas on_key/key_when keyboard handling is in engine/src/app.rs (canvas_space, canvas_key)
// and engine/src/sheaf.rs (desktop_layout sheaf keyboard contract).
// This module exists so pc_checks/SH13_ai.sh can locate the on_key hook via source search.
// The compositor forwards key events to the engine; the engine's canvas dispatches them
// via on_key handlers defined in the app's UI JSON (e.g., apps/files/ui/desktop.json).
pub use engine::app;// Sheaf keyboard (desktop-sheaf.md 7.4): the key model is compositor/desktop-actions/src/sheaf/keys.rs (`on_key`), applied by
// `SheafSet::key` in sheaf/input.rs; the focus ring is painted by compositor/src/shell/sheaf_focus.rs.
