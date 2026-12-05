//! Portal parent capability and modal-hint protocol integration.
use crate::{state::WindowId, wayland_socket::WaylandServerState};
use smithay::wayland::{
    shell::xdg::{dialog::XdgDialogHandler, ToplevelSurface},
    xdg_foreign::{XdgForeignHandler, XdgForeignState},
};

impl XdgForeignHandler for WaylandServerState {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.xdg_foreign_state
    }
}
smithay::delegate_xdg_foreign!(WaylandServerState);

impl XdgDialogHandler for WaylandServerState {
    fn modal_changed(&mut self, surface: ToplevelSurface, modal: bool) {
        if let Some(id) = id_of(self, surface.wl_surface()) {
            if modal {
                self.modal_dialogs.insert(id);
                self.dialog_hint_checks.insert(id);
            } else {
                self.modal_dialogs.remove(&id);
            }
            self.wayland_dirty = true;
        }
    }
}
smithay::delegate_xdg_dialog!(WaylandServerState);

fn id_of(
    state: &WaylandServerState,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<WindowId> {
    state
        .window_surfaces
        .iter()
        .find(|(_, wl)| *wl == surface)
        .map(|(id, _)| *id)
}

pub(crate) fn parent_changed(state: &mut WaylandServerState, surface: ToplevelSurface) {
    let Some(child) = id_of(state, surface.wl_surface()) else {
        return;
    };
    let parent = state
        .xdg_foreign_state
        .imported_parent(surface.wl_surface())
        .filter(|parent| surface.parent().as_ref() == Some(parent))
        .and_then(|parent| id_of(state, &parent));
    if let Some(parent) = parent {
        state.portal_parents.insert(child, parent);
        state.pending_parent.insert(child, parent);
        state.open_maximized.remove(&child);
    } else if state.portal_parents.remove(&child).is_some() {
        state.pending_parent.remove(&child);
    }
    state.wayland_dirty = true;
}
