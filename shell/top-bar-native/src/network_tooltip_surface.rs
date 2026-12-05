//! BL1182: non-interactive network details on the hovered bar's output.
use crate::{bar::Element, fractional::SurfaceScale, network_tooltip as tip, state::State};
use smithay_client_toolkit::{
    compositor::Region,
    shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerSurface},
    shm::raw::RawPool,
};
use std::time::Duration;
use wayland_client::{
    protocol::{wl_output::WlOutput, wl_shm, wl_surface::WlSurface},
    Proxy,
};

#[derive(PartialEq)]
struct Target {
    label: String,
    output: Option<WlOutput>,
    screen_width: u32,
    anchor: i32,
    scale: i32,
    dark: bool,
}

pub(crate) struct NetworkTooltip {
    pub layer: LayerSurface,
    pub surface: WlSurface,
    pub frac: SurfaceScale,
    pub configured: bool,
    target: Target,
    width: u32,
}
impl Drop for NetworkTooltip {
    fn drop(&mut self) {
        self.frac.destroy();
        self.surface.destroy();
    }
}

impl State {
    /// Called by the existing timer, including after hover animation settles:
    /// a stationary pointer still reaches the 500ms tooltip deadline.
    pub(crate) fn tick_network_tooltip(&mut self) {
        let target = self.network_tooltip_target();
        if self.network_tooltip_surface.as_ref().map(|t| &t.target) == target.as_ref() {
            return;
        }
        self.network_tooltip_surface = None;
        let Some(target) = target else {
            return;
        };
        let (_, width, _) = tip::render(&target.label, target.screen_width, 1.0, &self.theme);
        let surface = self.compositor.create_surface(&self.qh);
        let frac = self.fractional.attach(&surface, &self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface.clone(),
            Layer::Top,
            Some(tip::NAMESPACE),
            target.output.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_size(width, tip::HEIGHT);
        // Ignore reserved work-area insets: this offset is from the output top.
        layer.set_exclusive_zone(-1);
        layer.set_margin(
            crate::state::BAR_HEIGHT as i32 + 4,
            0,
            0,
            tip::left(target.anchor as f32, width, target.screen_width),
        );
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if let Ok(empty) = Region::new(&self.compositor) {
            surface.set_input_region(Some(empty.wl_region()));
        }
        surface.commit(); // First configure must precede the first buffer.
        self.network_tooltip_surface = Some(NetworkTooltip {
            layer,
            surface,
            frac,
            configured: false,
            target,
            width,
        });
    }

    fn network_tooltip_target(&self) -> Option<Target> {
        if self.popup.is_some()
            || self.tooltip_hovered.is_none()
            || self.tooltip_hover_start?.elapsed() < Duration::from_millis(500)
        {
            return None;
        }
        let ob = self
            .pointer_surface
            .as_ref()
            .and_then(|surface| self.outputs.values().find(|ob| &ob.wl_surface == surface));
        let (layout, width, scale, output) = if let Some(ob) = ob {
            (&ob.layout, ob.width, ob.scale, Some(ob.output.clone()))
        } else {
            if !self.bar_focused && self.pointer_surface.as_ref() != Some(&self.wl_surface) {
                return None;
            }
            (
                &self.layout,
                self.width,
                self.scale,
                self.output_state
                    .outputs()
                    .find(|o| self.primary_output.as_ref() == Some(&o.id())),
            )
        };
        let hit = if self.bar_focused && self.bar_selected_index >= 0 {
            layout.elements.get(self.bar_selected_index as usize)
        } else {
            layout.elements.iter().find(|(_, x, y, w)| {
                self.pointer_x as f32 >= *x
                    && (self.pointer_x as f32) < x + w
                    && self.pointer_y as f32 >= *y
                    && (self.pointer_y as f32) < y + crate::state::BAR_HEIGHT as f32
            })
        }?;
        if !matches!(hit.0, Element::Wifi { .. }) {
            return None;
        }
        let label = if let Some(connecting) = crate::status_buttons::connecting_label(&self.net_attempt) {
            connecting.to_string()
        } else if let Some(mark) = self.net_status.tooltip() {
            // BL2569, BL2558: the mark on the icon is explained in words, whatever the link says
            mark.to_string()
        } else if self.system.network_tooltip.is_empty() {
            hit.0.tooltip_label()
        } else {
            self.system.network_tooltip.clone()
        };
        Some(Target {
            label,
            output,
            screen_width: width,
            anchor: (hit.1 + hit.3 / 2.0).round() as i32,
            scale,
            dark: self.theme.dark,
        })
    }

    pub(crate) fn draw_network_tooltip(&mut self) {
        let Some(t) = self
            .network_tooltip_surface
            .as_mut()
            .filter(|t| t.configured)
        else {
            return;
        };
        let sf = t.frac.exact(t.target.scale);
        let (bw, bh, buffer_scale, dest) = crate::fractional::buffer_plan(
            (t.width, tip::HEIGHT),
            sf,
            t.frac.can_fractionally_draw(),
        );
        let scale = if dest.is_some() {
            sf
        } else {
            buffer_scale as f32
        };
        let (shown, _, pm) =
            tip::render(&t.target.label, t.target.screen_width, scale, &self.theme);
        let mut pool = match RawPool::new((bw * bh * 4) as usize, &self.shm) {
            Ok(pool) => pool,
            Err(e) => {
                log::warn!("network tooltip SHM: {e}");
                return;
            }
        };
        let bytes = crate::draw::rgba_to_argb8888(pm.data());
        pool.mmap()[..bytes.len()].copy_from_slice(&bytes);
        let buffer = pool.create_buffer(
            0,
            bw as i32,
            bh as i32,
            (bw * 4) as i32,
            wl_shm::Format::Argb8888,
            (),
            &self.qh,
        );
        t.surface.set_buffer_scale(buffer_scale);
        t.frac.apply(dest);
        t.surface.attach(Some(&buffer), 0, 0);
        t.surface.damage_buffer(0, 0, bw as i32, bh as i32);
        t.surface.commit();
        crate::debug::log(format!("network tooltip committed: {shown}"));
    }
}
