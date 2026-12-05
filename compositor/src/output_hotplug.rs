//! Apply backend connector events to the live desktop and existing clients.
//! Kept shared with headless tests so they exercise the event-loop path.
use crate::{
    backend::{BackendHandle, HotplugEvent},
    shell,
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};

pub struct Applied {
    pub name: String,
    pub connected: bool,
    pub migrated_windows: usize,
}

pub fn apply(
    state: &mut CompositorState,
    socket: &mut WaylandSocket,
    backend: &mut BackendHandle,
    event: HotplugEvent,
) -> Option<Applied> {
    let result = match event {
        HotplugEvent::Added {
            name,
            size,
            refresh_hz,
            scale,
        } => {
            // A repeated connector notification must not publish a duplicate
            // wl_output when state registration is already idempotent.
            if state.outputs.iter().any(|o| o.config.name == name) {
                return None;
            }
            // BL2990: the same display plugged in again gets its old place and scale back (when the place is free)
            let ident = backend.output_identity(&name).map(|d| format!("{} #{}", d.label(), d.serial));
            let (position, scale, _remembered) = state.place_returning_output(&name, ident.as_deref(), size, scale);
            let config = OutputConfig {
                name: name.clone(),
                physical_size: size,
                scale,
                refresh_hz,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            };
            if let Some(i) = &ident {
                state.output_idents.insert(name.clone(), i.clone());
            }
            let (x, y) = position;
            socket.add_output(&config, (x, y));
            shell::prewarm_wallpaper_for(
                &config.name,
                config.render_size().0,
                config.render_size().1,
            );
            state.register_secondary_output(config, (x, y));
            // BL2573: the new output goes to the right of the others; it stays a proposal (toast, 15 s countdown) until kept or reverted
            state.arrangement.propose(&name, backend.output_identity(&name), std::time::Instant::now());
            // BL2986: the proposal toast is a live region too, for as long as the countdown
            crate::live_regions::announce(&format!("Display {name} connected. Keep changes or revert."), crate::display_arrangement::REVERT_AFTER.as_millis() as u64);
            // BL2993: its windows that the unplug moved to the primary go home
            let restored = state.restore_output_windows(&name);
            Applied {
                name,
                connected: true,
                migrated_windows: restored,
            }
        }
        HotplugEvent::Removed { name } => {
            // BL3238: the primary may go too when another output can carry the desktop (it is promoted first); a lone output, and a name that
            // is not an output, change nothing
            let Some(survivor) = crate::hotplug_fullscreen::survivor(state, &name) else { return None };
            if !state.outputs.iter().any(|o| o.config.name == name) {
                return None;
            }
            let fullscreen_before = crate::hotplug_fullscreen::fullscreen_on(state, &name);
            crate::hotplug_fullscreen::promote(state, &name, &survivor);
            // an output that goes away has nothing left to confirm
            if state.arrangement.pending_output() == Some(name.as_str()) {
                state.arrangement.revert();
                state.arrangement_focus = None;
            }
            if let Some(index) = socket.remove_output(&name) {
                state.forget_output_index(index);
            }
            let migrated_windows = state.remove_output_by_name(&name);
            // BL3238: each fullscreen window followed it to the survivor (140 ms crossfade) or, with nothing to carry it, left fullscreen
            let carried = crate::hotplug_fullscreen::settle(state, &fullscreen_before, &name, Some(&survivor), std::time::Instant::now());
            tracing::info!(%name, moved = migrated_windows, fullscreen = carried.len(), "hotplug: output removed from the desktop");
            Applied {
                name,
                connected: false,
                migrated_windows,
            }
        }
    };
    // BL1159: synchronize all consumers in this same pass. In particular,
    // clamp a cursor stranded on the disconnected head before more input.
    backend.sync_output_geometry(state);
    // BL1629: a head that went away or came up can leave transitions on a display with another frame duration.
    let now_ms = state.telemetry.ms(crate::windows::motion::now());
    state.rebase_motion_to_refresh(now_ms);
    socket.sync_output_management(state);
    socket.sync_window_outputs(state);
    backend.mark_dirty_whole();
    Some(result)
}
