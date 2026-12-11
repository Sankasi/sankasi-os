//! BL5174 (owner/card-glass-layerwindow): verify the polkit-agent's shipped
//! dialog paths declare a frosted card region via LayerWindow::set_vibrancy
//! with MATERIAL_CARD. The compositor draws material 4 (card glass per
//! docs/design/card-glass.md §1.1) under the panel when these calls are
//! present; without them the dialog renders as an opaque sheet on the scrim.

/// ui::run_dialog is the authentication password dialog. It must call
/// set_vibrancy with MATERIAL_CARD so the panel gets frosted card glass.
#[test]
fn bl5174_polkit_auth_dialog_declares_card_vibrancy() {
    let src = include_str!("ui.rs");
    assert!(
        src.contains("set_vibrancy") && src.contains("MATERIAL_CARD"),
        "BL5174: ui.rs must declare a MATERIAL_CARD vibrancy region for the auth dialog panel"
    );
}

/// keyring_ui::run_prompt is the keyring unlock/create dialog. Same treatment.
#[test]
fn bl5174_keyring_prompt_declares_card_vibrancy() {
    let src = include_str!("keyring_ui.rs");
    assert!(
        src.contains("set_vibrancy") && src.contains("MATERIAL_CARD"),
        "BL5174: keyring_ui.rs must declare a MATERIAL_CARD vibrancy region for the keyring prompt panel"
    );
}

/// layer.rs must bind the vibrancy manager and expose set_vibrancy +
/// vibrancy_supported so the dialogs can declare card regions.
#[test]
fn bl5174_layer_window_binds_vibrancy_manager() {
    let src = include_str!("layer.rs");
    assert!(
        src.contains("sankasi_vibrancy_manager_v1") && src.contains("set_vibrancy"),
        "BL5174: layer.rs must bind sankasi_vibrancy_manager_v1 and expose set_vibrancy"
    );
}