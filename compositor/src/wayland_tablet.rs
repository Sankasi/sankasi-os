//! BL553: native tablet-v2 delivery. Tools retain their client while drawing.
use super::server::WaylandServerState;
use crate::state::{CompositorState, PendingTabletEvent as E, WindowId};
use smithay::backend::input::{
    ButtonState, TabletToolCapabilities as Caps, TabletToolDescriptor, TabletToolType,
};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::tablet_manager::{
    TabletDescriptor, TabletHandle, TabletSeatTrait, TabletToolHandle,
};
use std::collections::{HashMap, HashSet};
use wayland_server::{protocol::wl_surface::WlSurface, DisplayHandle, Resource};

type Focus = (WlSurface, Point<f64, Logical>);
#[derive(Default)]
pub struct TabletInput {
    current: Option<(String, TabletToolDescriptor)>,
    tablets: HashMap<String, (TabletDescriptor, TabletHandle)>,
    tools: HashMap<(String, TabletToolDescriptor), Tool>,
}
struct Tool {
    handle: TabletToolHandle,
    in_proximity: bool,
    down: bool,
    buttons: HashSet<u32>,
    focus: Option<Focus>,
}
impl Tool {
    fn cancel(&mut self, time: u32) {
        for button in self.buttons.drain() {
            self.handle.button(
                button,
                ButtonState::Released,
                SERIAL_COUNTER.next_serial(),
                time,
            );
        }
        self.handle.proximity_out(time);
        self.focus = None;
        self.down = false;
        self.in_proximity = false;
    }
}
fn descriptor(tool: &crate::state::TabletToolInfo) -> TabletToolDescriptor {
    use input::event::tablet_tool::TabletToolType as T;
    let mut capabilities = Caps::empty();
    for (present, cap) in [
        (tool.tilt, Caps::TILT),
        (tool.pressure, Caps::PRESSURE),
        (tool.distance, Caps::DISTANCE),
        (tool.rotation, Caps::ROTATION),
        (tool.slider, Caps::SLIDER),
        (tool.wheel, Caps::WHEEL),
    ] {
        if present {
            capabilities |= cap;
        }
    }
    TabletToolDescriptor {
        tool_type: match tool.kind {
            Some(T::Pen) => TabletToolType::Pen,
            Some(T::Eraser) => TabletToolType::Eraser,
            Some(T::Brush) => TabletToolType::Brush,
            Some(T::Pencil) => TabletToolType::Pencil,
            Some(T::Airbrush) => TabletToolType::Airbrush,
            Some(T::Mouse) => TabletToolType::Mouse,
            Some(T::Lens) => TabletToolType::Lens,
            _ => TabletToolType::Unknown,
        },
        hardware_serial: tool.serial,
        hardware_id_wacom: tool.hardware_id,
        capabilities,
    }
}
fn focus(
    wl: &WaylandServerState,
    state: &CompositorState,
    target: Option<WindowId>,
    x: f64,
    y: f64,
) -> Option<Focus> {
    if let Some((id, g)) = crate::shell::pointer_surface_at(state, x, y) {
        return wl
            .layer_surfaces
            .get(&id)
            .map(|l| (l.clone(), (g.x as f64, g.y as f64).into()));
    }
    let id = target?;
    let ws = state.windows.get(&id)?;
    if ws.minimized || !crate::windows::is_window_visible(state, id) || crate::portal_sheets::blocked(state,id) {
        return None;
    }
    let r = crate::ssd::client_rect(ws);
    if x < r.x as f64
        || y < r.y as f64
        || x >= (r.x + r.width as i32) as f64
        || y >= (r.y + r.height as i32) as f64
    {
        return None;
    }
    wl.window_surfaces
        .get(&id)
        .cloned()
        .map(|s| (s, (r.x as f64, r.y as f64).into()))
}
impl TabletInput {
    pub fn deliver(
        &mut self,
        events: Vec<E>,
        state: &CompositorState,
        wl: &mut WaylandServerState,
        dh: &DisplayHandle,
    ) {
        let time = wl.start_time.elapsed().as_millis() as u32;
        let blocked = crate::session::idle_lock::is_locked(state)
            || state.consent.holds(state.session_lock_state);
        for tool in self.tools.values_mut() {
            if blocked
                || tool
                    .focus
                    .as_ref()
                    .is_some_and(|(surface, _)| {
                        !surface.is_alive()
                            || wl.window_surfaces.iter().any(|(id, candidate)| {
                                candidate == surface
                                    && (!state.windows.get(id).is_some_and(|w| !w.minimized)
                                        || !crate::windows::is_window_visible(state, *id))
                            })
                    })
            {
                tool.cancel(time);
            }
        }
        let Some(seat) = wl.seat.as_ref().map(|s| s.tablet_seat()) else {
            return;
        };
        for event in events {
            if let E::DeviceRemoved { ref sysname } = event {
                self.tools.retain(|(device, desc), tool| {
                    if device != sysname {
                        return true;
                    }
                    tool.cancel(time);
                    seat.remove_tool(desc);
                    false
                });
                if let Some((desc, _)) = self.tablets.remove(sysname) {
                    seat.remove_tablet(&desc);
                }
                if self.current.as_ref().is_some_and(|(d, _)| d == sysname) {
                    self.current = None;
                }
                continue;
            }
            if blocked {
                continue;
            }
            if let E::Identity { device, tool } = event {
                let id = device.sysname.clone();
                self.tablets.entry(id.clone()).or_insert_with(|| {
                    let desc = TabletDescriptor {
                        name: device.name,
                        usb_id: Some((device.vendor, device.product)),
                        syspath: device.syspath,
                    };
                    let handle = seat.add_tablet::<WaylandServerState>(dh, &desc);
                    (desc, handle)
                });
                let desc = descriptor(&tool);
                self.tools
                    .entry((id.clone(), desc.clone()))
                    .or_insert_with(|| Tool {
                        handle: seat.add_tool(wl, dh, &desc),
                        in_proximity: false,
                        down: false,
                        buttons: HashSet::new(),
                        focus: None,
                    });
                self.current = Some((id, desc));
                continue;
            }
            let Some(key) = self.current.as_ref() else {
                continue;
            };
            let Some((_, tablet)) = self.tablets.get(&key.0) else {
                continue;
            };
            let Some(tool) = self.tools.get_mut(key) else {
                continue;
            };
            let caps = key.1.capabilities;
            if let E::Wheel { degrees, clicks } = event {
                if tool.in_proximity && degrees.is_finite() && caps.contains(Caps::WHEEL) {
                    tool.handle.wheel(degrees, clicks);
                }
                continue;
            }
            let (x, y, pressure, tilt_x, tilt_y, rotation, slider, distance, target) = match event {
                E::Proximity {
                    in_proximity: false,
                    ..
                } => {
                    tool.cancel(time);
                    continue;
                }
                E::Proximity {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                    distance,
                    target,
                    ..
                } => {
                    tool.in_proximity = true;
                    (
                        x, y, pressure, tilt_x, tilt_y, rotation, slider, distance, target,
                    )
                }
                E::Axis {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                    distance,
                    target,
                } => (
                    x, y, pressure, tilt_x, tilt_y, rotation, slider, distance, target,
                ),
                E::Tip {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                    target,
                    ..
                } => (
                    x, y, pressure, tilt_x, tilt_y, rotation, slider, 0.0, target,
                ),
                E::Button {
                    button, pressed, ..
                } => {
                    if tool.in_proximity && tool.focus.is_some() {
                        tool.handle.button(
                            button,
                            if pressed {
                                ButtonState::Pressed
                            } else {
                                ButtonState::Released
                            },
                            SERIAL_COUNTER.next_serial(),
                            time,
                        );
                        if pressed {
                            tool.buttons.insert(button);
                        } else {
                            tool.buttons.remove(&button);
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            // Axis/tip samples prove physical proximity after a lock filtered
            // the original proximity-in. They must never synthesize tip-down.
            tool.in_proximity = true;
            if ![x, y, pressure, tilt_x, tilt_y, rotation, slider, distance]
                .iter()
                .all(|v| v.is_finite())
            {
                continue;
            }
            if !tool.down && tool.buttons.is_empty() {
                tool.focus = focus(wl, state, target, x, y);
            }
            // Establish focus before axes: Smithay emits queued axes only on motion to an existing focus.
            tool.handle.motion(
                (x, y).into(),
                tool.focus.clone(),
                tablet,
                SERIAL_COUNTER.next_serial(),
                time,
            );
            if caps.contains(Caps::PRESSURE) {
                tool.handle.pressure(pressure.clamp(0.0, 1.0));
            }
            if caps.contains(Caps::TILT) {
                tool.handle
                    .tilt((tilt_x.clamp(-90.0, 90.0), tilt_y.clamp(-90.0, 90.0)));
            }
            if caps.contains(Caps::ROTATION) {
                tool.handle.rotation(rotation.rem_euclid(360.0));
            }
            if caps.contains(Caps::SLIDER) {
                tool.handle.slider_position(slider.clamp(-1.0, 1.0));
            }
            if caps.contains(Caps::DISTANCE) {
                tool.handle.distance(distance.clamp(0.0, 1.0));
            }
            tool.handle.motion(
                (x, y).into(),
                tool.focus.clone(),
                tablet,
                SERIAL_COUNTER.next_serial(),
                time,
            );
            if let E::Tip { tip_down, .. } = event {
                if tip_down && tool.focus.is_some() {
                    tool.handle.tip_down(SERIAL_COUNTER.next_serial(), time);
                    tool.down = true;
                } else {
                    tool.handle.tip_up(time);
                    tool.down = false;
                }
            }
        }
        if self.tools.values().all(|tool| tool.focus.is_none()) {
            wl.restore_pointer_cursor();
        }
    }
}
