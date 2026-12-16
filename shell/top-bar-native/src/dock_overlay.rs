//! BL9872 (design review 15 Dec 5:42 AM, "where is the apps zoom animation in top bar"): the layer-shell overlay the dock-style
//! hover magnification (BL9607, geometry and picture in [`crate::dock_magnify`]) draws into.
//!
//! The bar keeps its 28 px height, so an app icon that grows to 1.6x (32 px) has nowhere to go inside it. The enlarged
//! icons and the hovered app's name are drawn here instead: an Overlay-layer surface bound to the output whose bar holds
//! the pointer, from the output's top edge down [`dock_magnify::OVERLAY_H`] px, as wide as the output. It reserves no
//! work area, takes no keyboard and declares an empty input region, so the pointer and the clicks keep going to the bar
//! (or the window) beneath it, and it exists only while an icon is being magnified: created on the first enlarged
//! frame, destroyed once the pointer leaves and the springs have settled back at rest.
//!
//! The surface spans the whole output width so moving along the icon row never destroys and recreates it (the picture
//! is repainted in place every tick of the 16 ms motion timer); only a change of output recreates it.

use crate::{
    bar::Element,
    dock_magnify::{self, Badge},
    fractional::SurfaceScale,
    state::State,
};
use std::time::Instant;
use wayland_client::{
    backend::ObjectId,
    protocol::{wl_output::WlOutput, wl_shm, wl_surface::WlSurface},
    Proxy,
};

/// The surface's namespace: the dock's caption over the windows, in the family of the network tooltip's.
pub(crate) const NAMESPACE: &str = "sankasi-dock-tooltip";

/// What the overlay is drawing: where it sits on the output, which icons are enlarged and by how much, and the caption.
/// Two ticks with the same target commit nothing new.
#[derive(Clone)]
struct Target {
    /// The overlay's left edge and width in bar-logical px (the whole output width, left edge 0).
    box_: (f32, f32),
    /// The output it is bound to (`None` only when the output vanished).
    output: Option<WlOutput>,
    /// The whole scale of that output, for the buffer plan.
    scale: i32,
    /// The app icon under the pointer when the overlay was made, or the one it is shrinking back from.
    hovered: Option<usize>,
    /// The enlarged size of every icon in the picture, logical px.
    sizes: Vec<(usize, f32)>,
    /// The caption under the enlarged icon (kept while the pointer leaves, so the shrink keeps its caption).
    label: String,
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.box_ == other.box_ && self.output == other.output && self.scale == other.scale
            && self.hovered == other.hovered && self.sizes == other.sizes && self.label == other.label
    }
}

pub(crate) struct DockOverlay {
    pub layer: smithay_client_toolkit::shell::wlr_layer::LayerSurface,
    pub surface: WlSurface,
    pub frac: SurfaceScale,
    /// A buffer may be attached only after the first layer configure.
    pub configured: bool,
    target: Target,
    /// The layout the overlay was made from: the bar may reflow while the springs run.
    elements: Vec<(Element, f32, f32, f32)>,
}

impl Drop for DockOverlay {
    fn drop(&mut self) {
        self.frac.destroy();
        self.surface.destroy();
    }
}

impl DockOverlay {
    /// Whether this overlay magnifies an app icon on the output `output` (`None` = the primary output).
    fn covers_output(&self, output: Option<ObjectId>) -> bool {
        let key = self.target.output.as_ref().map(|o| o.id());
        key == output
    }

    /// Whether the bar draws the app icon at `index` itself: false while this overlay enlarges it or a neighbour.
    fn covers_index(&self, index: usize) -> bool {
        self.target.hovered.is_some_and(|h| index.abs_diff(h) <= 1)
    }
}

impl State {
    /// BL9872: whether the bar itself draws the app icon at layout `index` on the output `output`: false while the dock
    /// overlay enlarges it (the overlay draws the enlarged icon, its badges and the caption over the bar's own rest).
    pub(crate) fn dock_covers(&self, output: Option<ObjectId>, index: usize) -> bool {
        self.dock_overlay.as_ref().is_some_and(|o| o.covers_output(output) && o.covers_index(index))
    }

    /// The layout, geometry and output of the bar the pointer is over: a per-output bar when the pointer is on one, the
    /// main bar otherwise. `None` when there is no bar under the pointer (a popover is open or the pointer left the bar).
    fn dock_bar(&self) -> Option<(Vec<(Element, f32, f32, f32)>, Option<WlOutput>, i32, u32)> {
        if self.popup.is_some() {
            return None;
        }
        if let Some(surf) = &self.pointer_surface {
            if let Some(ob) = self.outputs.values().find(|ob| &ob.wl_surface == surf) {
                return Some((ob.layout.elements.clone(), Some(ob.output.clone()), ob.scale, ob.width));
            }
        }
        if !self.bar_focused && self.pointer_surface.as_ref() != Some(&self.wl_surface) {
            return None;
        }
        let output = self.output_state.outputs().find(|o| self.primary_output.as_ref() == Some(&o.id()));
        Some((self.layout.elements.clone(), output, self.scale, self.width))
    }

    /// Called by the 16 ms motion timer, including while the pointer stands still: magnify the app icon under the
    /// pointer, and once it leaves let the springs settle (committing every frame) and then destroy the overlay.
    pub(crate) fn tick_dock_overlay(&mut self) {
        let now = self.frame_now.unwrap_or_else(Instant::now);
        let reduce = self.theme.reduce_motion;
        // The bar under the pointer, and the app icon under it (layout index, `None` off the app row).
        let bar = self.dock_bar();
        let hit = bar
            .as_ref()
            .and_then(|(elements, ..)| dock_magnify::hit_index(elements, self.pointer_x as f32, self.pointer_y as f32));
        self.dock_magnify.retarget(hit, now, reduce);
        // The icon whose springs run: the hovered one, else the one the overlay still shrinks back from.
        let Some(hovered) = hit.or_else(|| self.dock_overlay.as_ref().and_then(|o| o.target.hovered)) else {
            // Nothing hovered and nothing shrinking: the overlay (if any) goes away.
            if self.dock_overlay.take().is_some() {
                self.dock_label.clear();
                self.dirty = true;
            }
            return;
        };
        // The layout, output and scale of the picture: the bar under the pointer when there is one, the overlay's own
        // snapshot while it shrinks back after the pointer left.
        let (elements, output, scale, width) = match bar.as_ref() {
            Some((elements, output, scale, width)) => (elements.clone(), output.clone(), *scale, *width),
            None => {
                let Some(o) = self.dock_overlay.as_ref() else { return };
                (o.elements.clone(), o.target.output.clone(), o.target.scale, o.target.box_.1 as u32)
            }
        };
        if hit.is_some() {
            if let Some(name) = app_name(&elements, hovered) {
                self.dock_label = name;
            }
        }
        // The hovered icon and its two neighbours (the springs run on all three); the hovered one comes last so the
        // picture paints it on top of its neighbours, as in a dock.
        let indices: Vec<usize> = [hovered.saturating_sub(1), hovered + 1, hovered]
            .into_iter()
            .filter(|i| matches!(elements.get(*i).map(|(e, ..)| e), Some(Element::AppIcon { .. })))
            .collect();
        let sizes: Vec<(usize, f32)> = indices.iter().map(|i| (*i, self.dock_magnify.size(*i, now))).collect();
        if hit.is_none() && self.dock_magnify.settled(now) {
            // The pointer left and the springs rested at 20 px: the overlay's job is done.
            if self.dock_overlay.take().is_some() {
                self.dock_label.clear();
                self.dirty = true;
            }
            return;
        }
        let target = Target {
            // The whole output width: moving along the icon row never recreates the surface.
            box_: (0.0, width.max(1) as f32),
            output,
            scale,
            hovered: Some(hovered),
            sizes,
            label: self.dock_label.clone(),
        };
        // The same picture on the same output: nothing to commit.
        if self.dock_overlay.as_ref().is_some_and(|o| o.configured && o.target == target) {
            return;
        }
        // A new output: the old surface is bound to the old output, so it is destroyed and a fresh one is created there.
        let moved = self.dock_overlay.as_ref().is_some_and(|o| o.target.output != target.output);
        if moved {
            self.dock_overlay = None;
        }
        if self.dock_overlay.is_none() {
            self.dock_overlay = Some(self.create_dock_overlay(&target, &elements));
        }
        if let Some(o) = self.dock_overlay.as_mut() {
            o.target = target.clone();
        }
        self.dirty = true;
        self.draw_dock_overlay();
    }

    /// The overlay surface for `target`: Overlay layer, no reserved area, no keyboard, an empty input region.
    fn create_dock_overlay(&mut self, target: &Target, elements: &[(Element, f32, f32, f32)]) -> DockOverlay {
        use smithay_client_toolkit::{
            compositor::Region,
            shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer},
        };
        let (left, width) = target.box_;
        let surface = self.compositor.create_surface(&self.qh);
        let frac = self.fractional.attach(&surface, &self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface.clone(),
            Layer::Overlay,
            Some(NAMESPACE),
            target.output.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_size(width.max(1.0) as u32, dock_magnify::OVERLAY_H as u32);
        layer.set_exclusive_zone(-1);
        layer.set_margin(left.max(0.0) as i32, 0, 0, 0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if let Ok(empty) = Region::new(&self.compositor) {
            surface.set_input_region(Some(empty.wl_region()));
        }
        // The first configure must precede the first buffer.
        surface.commit();
        DockOverlay {
            layer,
            surface,
            frac,
            configured: false,
            target: target.clone(),
            elements: elements.to_vec(),
        }
    }

    /// Commit the overlay's picture. Called when the surface is configured (the first configure preceding the first
    /// buffer) and on every tick while the springs run.
    pub(crate) fn draw_dock_overlay(&mut self) {
        if !self.dock_overlay.as_ref().is_some_and(|o| o.configured) {
            return;
        }
        let (target, elements, exact, fractional) = {
            let o = self.dock_overlay.as_ref().unwrap();
            (o.target.clone(), o.elements.clone(), o.frac.exact(o.target.scale), o.frac.can_fractionally_draw())
        };
        let (bw, bh, buffer_scale, dest) = crate::fractional::buffer_plan(
            (target.box_.1.max(1.0) as u32, dock_magnify::OVERLAY_H as u32),
            exact,
            fractional,
        );
        let scale = if dest.is_some() { exact } else { buffer_scale as f32 };
        let Some(pic) = self.dock_picture(&target, &elements) else { return };
        let Some(pm) = dock_magnify::paint(&mut self.app_icons, &mut self.text, &self.theme, &pic, bw, bh, scale) else {
            return;
        };
        let mut pool = match smithay_client_toolkit::shm::raw::RawPool::new((bw * bh * 4) as usize, &self.shm) {
            Ok(pool) => pool,
            Err(e) => {
                log::warn!("dock overlay SHM: {e}");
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
        let Some(o) = self.dock_overlay.as_mut() else { return };
        o.surface.set_buffer_scale(buffer_scale);
        o.frac.apply(dest);
        o.surface.attach(Some(&buffer), 0, 0);
        o.surface.damage_buffer(0, 0, bw as i32, bh as i32);
        o.surface.commit();
    }

    /// The overlay's picture for `target`: the enlarged icons and the caption, in the overlay's own logical coordinates.
    fn dock_picture(&self, target: &Target, elements: &[(Element, f32, f32, f32)]) -> Option<dock_magnify::Picture> {
        let size = |index: usize| {
            target
                .sizes
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, s)| *s)
                .unwrap_or(crate::draw::BAR_APP_ICON_LOGICAL)
        };
        let badges = |index: usize| dock_badges(self, elements, index);
        let indices: Vec<usize> = target.sizes.iter().map(|(i, _)| *i).collect();
        let pic = dock_magnify::picture(
            elements,
            &indices,
            target.box_.0,
            target.box_.1,
            &target.label,
            size,
            badges,
        );
        if pic.icons.is_empty() && pic.label.is_empty() {
            None
        } else {
            Some(pic)
        }
    }
}

/// The bar-logical name of the app icon at layout `index`, or `None` when that is not an app icon.
fn app_name(layout: &[(Element, f32, f32, f32)], index: usize) -> Option<String> {
    match layout.get(index).map(|(elem, ..)| elem)? {
        Element::AppIcon { label, app_id, .. } => Some(
            if !label.trim().is_empty() {
                label.clone()
            } else {
                crate::bar::app_key(app_id)
            },
        ),
        _ => None,
    }
}

/// The count badges of the app icon at `index`, at the places the bar draws them: the Store's update count and the
/// per-app notification count (BL3242).
fn dock_badges(state: &State, layout: &[(Element, f32, f32, f32)], index: usize) -> Vec<Badge> {
    let Some((elem, _x, _y, w)) = layout.get(index) else { return Vec::new() };
    let Element::AppIcon { app_id, notification_count, .. } = elem else { return Vec::new() };
    let mut out = Vec::new();
    if let (Some((total, security)), true) = (state.updates_badge, crate::updates_badge::is_store(app_id)) {
        out.push(Badge {
            caption: crate::updates_badge::label(total),
            colour: if security > 0 { state.theme.danger } else { state.theme.accent },
            cx: *w,
            cy: crate::count_badge::H / 2.0,
        });
    }
    let unread = crate::notif_badges::unread_for(&state.notifications, app_id).max(*notification_count);
    if unread > 0 {
        out.push(Badge {
            caption: crate::notif_badges::label(unread),
            colour: state.theme.danger,
            cx: *w,
            cy: crate::count_badge::H / 2.0,
        });
    }
    out
}