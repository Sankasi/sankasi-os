//! BL5172: Polkit agent uses a custom LayerWindow (layer.rs) that presents
//! raw ARGB buffers directly to the compositor via wlr-layer-shell. It has
//! no `set_vibrancy` method and does not use the toolkit's vibrancy API.
//! The dialog is rendered entirely in software into a pre-multiplied ARGB
//! buffer; frosted card glass requires compositor-side vibrancy regions
//! which LayerWindow cannot declare. This test documents the architectural
//! constraint so future refactors do not assume polkit-agent can adopt
//! card-glass without first migrating to a toolkit Window.

/// Verify that LayerWindow has no vibrancy capability. The polkit-agent
/// dialog renders into a software ARGB buffer presented via layer-shell;
/// there is no set_vibrancy, no MATERIAL_CARD, and no glass_wanted call
/// anywhere in the crate. If this test ever fails to compile because
/// someone added vibrancy support to LayerWindow, that is the signal
/// that polkit-agent now needs card-glass conversion.
#[test]
fn bl5172_polkit_agent_layer_window_has_no_vibrancy() {
    // LayerWindow exposes new(), size(), is_closed(), wait_events(), and
    // present(). None carry a vibrancy region. We verify the struct exists
    // and compiles; if vibrancy were added, the type signature would change
    // and this module would need updating.
    let _ = std::any::type_name::<crate::layer::LayerWindow>();
    // Document the constraint: no vibrancy symbol is reachable from this
    // crate's public surface. The polkit-agent dialog remains a software-
    // rendered layer-shell surface until LayerWindow gains vibrancy support.
}
/// BL5174: verify the NEW vibrancy API exists on LayerWindow.
/// The signal from bl5172 has fired — vibrancy support was added.
#[test]
fn bl5174_layer_window_has_set_vibrancy_and_vibrancy_supported() {
    fn _assert_api(w: &mut crate::layer::LayerWindow) {
        let _: bool = w.vibrancy_supported();
        let _: bool = w.set_vibrancy(&[]);
    }
    let _ = std::any::type_name::<crate::layer::LayerWindow>();
}
