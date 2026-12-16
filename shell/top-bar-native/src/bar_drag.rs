//! BL9940: the bar's app icons are dragged like those of the macOS Dock. An icon of the row is dragged along it to reorder the apps kept
//! in the bar, or away from it to remove it (with Undo for five seconds; a running app is only no longer kept); a launcher tile or a row
//! of the "+N" list is dragged onto the row to keep it there. The icons slide apart where it would land.
//!
//! The compositor keeps sending the pointer to the surface a press began on until the button is up (the implicit grab), so the whole
//! drag is the bar's own: no wl_data_device. What follows the pointer, and the Undo toast, are small overlay surfaces.

use crate::bar::Element;
use crate::fractional::SurfaceScale;
use crate::popup::PopupKind;
use crate::state::{State, BAR_HEIGHT};
use smithay_client_toolkit::{
    compositor::Region,
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerSurface},
    },
    shm::raw::RawPool,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use wayland_client::{
    backend::ObjectId,
    protocol::{wl_output::WlOutput, wl_pointer, wl_shm, wl_surface::WlSurface},
    Proxy,
};

/// How far (logical px) the pointer moves with the button down before a press is a drag (as in the launcher).
const START: f32 = crate::launcher_grid::DRAG_START;
/// How far below the bar an icon is let go of: nearer, it still lands in the row.
const AWAY: f32 = 28.0;
/// The icons slide apart in this time.
const SLIDE: Duration = Duration::from_millis(160);
/// How long Undo is offered.
pub const UNDO: Duration = Duration::from_secs(5);
/// What follows the pointer: the icon, and under it what letting go does.
const GHOST: (u32, u32) = (88, 64);
const TOAST_H: u32 = 36;
const UNDO_W: f32 = 64.0;
/// BL4395: between two items of the bar.
const GAP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Row,
    Launcher,
    Hidden,
}

/// One icon of the row as it lay when the drag began.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub app_id: String,
    pub pinned: bool,
    pub x: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Where it came from, or nowhere: letting go changes nothing.
    Nothing,
    /// Before the `n`th of the other icons.
    Row(usize),
    /// Away from the bar.
    Away,
}

/// The row a drag works on: the icons as they lay, without the dragged one, the place of the first and the pitch.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub others: Vec<Slot>,
    /// Where the dragged icon lay among all of them.
    pub own: Option<usize>,
    pub own_pinned: bool,
    pub x0: f32,
    pub pitch: f32,
    pub w: f32,
}

impl Row {
    pub fn new(icons: Vec<Slot>, app_id: &str, x0: f32, pitch: f32, w: f32) -> Row {
        let own = icons.iter().position(|s| crate::bar::same_app(&s.app_id, app_id));
        let own_pinned = own.is_some_and(|i| icons[i].pinned);
        Row { x0: icons.first().map_or(x0, |s| s.x), others: icons.into_iter().enumerate().filter(|(i, _)| Some(*i) != own).map(|(_, s)| s).collect(), own, own_pinned, pitch, w }
    }

    /// Where the icon would land with the pointer at (x, y) of the bar.
    pub fn target(&self, x: f32, y: f32) -> Target {
        if y > BAR_HEIGHT as f32 + AWAY {
            return Target::Away;
        }
        let at = ((x - self.x0 - self.w / 2.0) / self.pitch).round().max(0.0) as usize;
        // the apps that are only running come after the kept ones: an icon lands among the kept
        let kept = self.others.iter().filter(|s| s.pinned).count();
        match self.own {
            Some(own) if at.min(self.others.len()) == own && (self.own_pinned || own >= kept) => Target::Nothing,
            _ if at.min(kept) == self.own.unwrap_or(usize::MAX) && self.own_pinned => Target::Nothing,
            _ => Target::Row(at.min(kept)),
        }
    }

    /// The `i`th other icon's x with the dragged one at `target`.
    pub fn x_of(&self, i: usize, target: Target) -> f32 {
        let gap = match target {
            Target::Row(n) => Some(n),
            Target::Nothing => self.own,
            Target::Away => None,
        };
        self.x0 + (i + usize::from(gap.is_some_and(|n| i >= n))) as f32 * self.pitch
    }

    /// The kept apps once the icon is let go of at `target`; None when nothing changes.
    pub fn pins(&self, pins: &[String], app_id: &str, target: Target) -> Option<Vec<String>> {
        let mut out: Vec<String> = pins.iter().filter(|p| !crate::bar::same_app(p, app_id)).cloned().collect();
        match target {
            Target::Nothing => return None,
            Target::Away if self.own.is_none() => return None,
            Target::Away => {}
            Target::Row(n) => {
                let place = |id: &str| out.iter().position(|p| crate::bar::same_app(p, id));
                let before = self.others.get(n).filter(|s| s.pinned).and_then(|s| place(&s.app_id));
                // (kept apps can be behind "+N": right after the icon on its left, not at the end of the list)
                let after = n.checked_sub(1).and_then(|i| self.others.get(i)).and_then(|s| place(&s.app_id)).map(|i| i + 1);
                // keep the spelling the app already has in the list
                let id = pins.iter().find(|p| crate::bar::same_app(p, app_id)).cloned().unwrap_or_else(|| app_id.to_string());
                let end = out.len();
                out.insert(before.or(after).unwrap_or(end), id);
            }
        }
        (out != pins).then_some(out)
    }
}

/// An icon's way to its place.
#[derive(Clone, Copy, Debug)]
struct Slide {
    from: f32,
    to: f32,
    since: Instant,
}
impl Slide {
    fn at(&self, now: Instant, reduce: bool) -> f32 {
        let t = now.saturating_duration_since(self.since).as_secs_f32() / SLIDE.as_secs_f32();
        if reduce || t >= 1.0 {
            return self.to;
        }
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3))
    }
}

pub struct Drag {
    pub app_id: String,
    pub label: String,
    icon: String,
    pub from: From,
    /// The bar it is dragged on: None is the main one.
    output: Option<WlOutput>,
    start: (f32, f32),
    at: (f32, f32),
    pub active: bool,
    pub row: Row,
    pub target: Target,
    slides: HashMap<String, Slide>,
}

/// A small surface of the drag's own.
pub struct Overlay {
    layer: LayerSurface,
    surface: WlSurface,
    frac: SurfaceScale,
    configured: bool,
    size: (u32, u32),
    /// What was drawn last (the ghost is only redrawn when it says something else).
    drawn: Option<String>,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        self.frac.destroy();
        self.surface.destroy();
    }
}

pub struct Undo {
    label: String,
    pins: Vec<String>,
    until: Instant,
    overlay: Overlay,
    pressed: bool,
}

/// All of it, in `State`.
#[derive(Default)]
pub struct Dragging {
    pub drag: Option<Drag>,
    ghost: Option<Overlay>,
    pub undo: Option<Undo>,
    /// The output whose bar is being painted (None: the main bar).
    pub painting: Option<ObjectId>,
}

impl State {
    fn drag_overlay(&mut self, name: &str, size: (u32, u32), at: (i32, i32), output: Option<&WlOutput>, takes_input: bool) -> Overlay {
        let surface = self.compositor.create_surface(&self.qh);
        let frac = self.fractional.attach(&surface, &self.qh);
        let layer = self.layer_shell.create_layer_surface(&self.qh, surface.clone(), Layer::Overlay, Some(name.to_string()), output);
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_size(size.0, size.1);
        // from the output's top, over the bar
        layer.set_exclusive_zone(-1);
        layer.set_margin(at.1, 0, 0, at.0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if !takes_input {
            if let Ok(empty) = Region::new(&self.compositor) {
                surface.set_input_region(Some(empty.wl_region()));
            }
        }
        surface.commit();
        Overlay { layer, surface, frac, configured: false, size, drawn: None }
    }

    /// Where the pointer is on the bar the drag belongs to (the popovers hang 8 px under it).
    fn drag_point(&self) -> (f32, f32) {
        let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
        match &self.popup {
            Some(p) if self.pointer_on_popup() => {
                let min_left = if p.kind == PopupKind::ControlCentre { crate::control_center::PAD.ceil() as u32 } else { 8 };
                let left = crate::popup::popup_left_with_min(p.anchor_x, p.w, self.popup_bar_width(), min_left);
                (x + left as f32, y + BAR_HEIGHT as f32 + 8.0)
            }
            _ => (x, y),
        }
    }

    /// The output of the bar under the pointer, or of the open popover; None is the main bar.
    fn drag_output(&self) -> Option<WlOutput> {
        if self.pointer_on_popup() {
            return self.popup.as_ref().and_then(|p| p.output.clone());
        }
        let surface = self.pointer_surface.as_ref()?;
        self.outputs.values().find(|ob| &ob.wl_surface == surface).map(|ob| ob.output.clone())
    }

    fn begin_icon_drag(&mut self, app: (String, String, String), from: From) {
        let output = self.drag_output();
        let layout = output.as_ref().and_then(|o| self.outputs.values().find(|ob| ob.output == *o)).map_or(&self.layout, |ob| &ob.layout);
        let mut icons = Vec::new();
        let (mut w, mut end) = (0.0, 0.0);
        for (e, x, _, ew) in &layout.elements {
            match e {
                Element::AppIcon { app_id, pinned, .. } => {
                    w = *ew;
                    icons.push(Slot { app_id: app_id.clone(), pinned: *pinned, x: *x });
                }
                // the row starts where the menu button ends
                Element::AppGrid | Element::MenuBarTitles { .. } => {
                    end = f32::max(end, x + ew + GAP);
                    w = *ew;
                }
                _ => {}
            }
        }
        let pitch = w + GAP;
        let (app_id, label, icon) = app;
        let row = Row::new(icons, &app_id, end, pitch, w);
        let start = self.drag_point();
        self.dragging.drag = Some(Drag { app_id, label, icon, from, output, start, at: start, active: false, row, target: Target::Nothing, slides: HashMap::new() });
    }

    /// A left press on an icon of the row, or on a row of the "+N" list: it may become a drag, and is a click when the button comes up
    /// before. True when the press is taken.
    pub fn icon_press(&mut self) -> bool {
        self.dragging.drag = None;
        let (x, y) = (self.pointer_x as f32, self.pointer_y as f32);
        let (elem, from) = if self.pointer_on_popup() {
            if self.popup_kind() != Some(PopupKind::AppOverflow) {
                return false;
            }
            let n = ((y - crate::sni::MENU_PAD) / crate::sni::OVERFLOW_ROW_H).floor();
            if n < 0.0 {
                return false;
            }
            let first = crate::sni::app_overflow_first(self.popup_selected, self.layout.hidden_apps.len());
            (self.layout.hidden_apps.get(first + n as usize).cloned(), From::Hidden)
        } else {
            let elements = self.pointer_bar_layout().unwrap_or_else(|| self.layout.elements.clone());
            (crate::output::element_at(&elements, x, y).cloned(), From::Row)
        };
        let Some(Element::AppIcon { app_id, label, icon, .. }) = elem else { return false };
        // the name of the app, not of its window
        let label = self.launcher_apps().iter().find(|a| crate::bar::same_app(&a.app_id, &app_id)).map_or(label, |a| a.name.clone());
        self.begin_icon_drag((app_id, label, icon), from);
        true
    }

    /// The launcher's tile `i` is being dragged and the pointer is at (x, y) of the launcher: over the bar it is the bar's. True then.
    pub fn launcher_tile_over_bar(&mut self, i: usize) -> bool {
        if self.pointer_y >= 0.0 {
            if self.dragging.drag.as_ref().is_some_and(|d| d.from == From::Launcher) {
                self.end_icon_drag();
            }
            return false;
        }
        if self.dragging.drag.is_none() {
            // (a folder is not an app)
            let Some(app) = self.launcher_apps_view().get(i).filter(|a| !a.app_id.starts_with(crate::launcher_grid::FOLDER_PREFIX)).cloned() else { return false };
            let icon = sankasi_app_discovery::resolve_icon(&app.icon).map(|p| p.to_string_lossy().to_string()).unwrap_or(app.icon);
            self.begin_icon_drag((app.app_id, app.name, icon), From::Launcher);
            if let Some(d) = self.dragging.drag.as_mut() {
                d.active = true;
            }
        }
        self.icon_drag_motion();
        true
    }

    /// The pointer moved with the button down. True while an icon is dragged.
    pub fn icon_drag_motion(&mut self) -> bool {
        let at = self.drag_point();
        let Some(d) = self.dragging.drag.as_mut() else { return false };
        d.at = at;
        if !d.active {
            if (at.0 - d.start.0).hypot(at.1 - d.start.1) < START {
                return true;
            }
            d.active = true;
            self.retarget_hover(None, Instant::now());
        }
        let reduce = self.theme.reduce_motion;
        let d = self.dragging.drag.as_mut().unwrap();
        let target = match (d.from, d.row.target(at.0, at.1)) {
            // only an icon of the row is taken off it
            (From::Launcher | From::Hidden, Target::Away) => Target::Nothing,
            (_, t) => t,
        };
        let first = d.slides.is_empty();
        if target != d.target || first {
            let now = Instant::now();
            for (i, s) in d.row.others.iter().enumerate() {
                let to = d.row.x_of(i, target);
                let from = d.slides.get(&s.app_id).map_or(s.x, |m| m.at(now, reduce));
                d.slides.insert(s.app_id.clone(), Slide { from, to, since: now });
            }
            d.target = target;
            crate::debug::log(format!("icon drag {} -> {:?}", d.app_id, target));
        }
        self.redraw_bars();
        self.move_ghost();
        true
    }

    fn redraw_bars(&mut self) {
        self.dirty = true;
        for ob in self.outputs.values_mut() {
            ob.dirty = true;
        }
    }

    fn move_ghost(&mut self) {
        let Some(d) = self.dragging.drag.as_ref().filter(|d| d.active) else { return };
        let at = ((d.at.0 - GHOST.0 as f32 / 2.0).round() as i32, (d.at.1 - 20.0).round() as i32);
        let output = d.output.clone();
        match &self.dragging.ghost {
            Some(g) => {
                g.layer.set_margin(at.1, 0, 0, at.0);
                g.surface.commit();
            }
            None => self.dragging.ghost = Some(self.drag_overlay("sankasi-app-drag", GHOST, at, output.as_ref(), false)),
        }
        self.draw_ghost();
    }

    fn end_icon_drag(&mut self) -> Option<Drag> {
        self.dragging.ghost = None;
        self.redraw_bars();
        self.dragging.drag.take()
    }

    /// The button came up: an icon that was dragged lands. True when there was a drag; a press that never moved is left to be a click.
    pub fn icon_release(&mut self) -> bool {
        let Some(d) = self.end_icon_drag() else { return false };
        if !d.active {
            return false;
        }
        let pins: Vec<String> = self.pinned_apps.iter().map(|p| p.id.clone()).collect();
        let kept = pins.iter().any(|p| crate::bar::same_app(p, &d.app_id));
        if let Some(new) = d.row.pins(&pins, &d.app_id, d.target) {
            log::info!("BL9940: {} dragged to {:?}", d.app_id, d.target);
            self.save_pins(&new);
            self.dragging.undo = None;
            if d.target == Target::Away && kept {
                self.offer_undo(&d, pins);
            }
        }
        true
    }

    /// Give up the drag (Escape, or the popover it came from closed).
    pub fn cancel_icon_drag(&mut self) -> bool {
        self.end_icon_drag().is_some_and(|d| d.active)
    }

    fn offer_undo(&mut self, d: &Drag, pins: Vec<String>) {
        let label = format!("{} removed from the bar", d.label);
        let saved = self.text.metrics;
        self.text.metrics = cosmic_text::Metrics::new(13.0, 16.0);
        let width = (self.text.measure_width(&label).ceil() + 16.0 + UNDO_W).ceil() as u32;
        self.text.metrics = saved;
        let screen = d.output.as_ref().and_then(|o| self.outputs.values().find(|ob| ob.output == *o)).map_or(self.width, |ob| ob.width);
        let width = width.min(screen.saturating_sub(16));
        let left = crate::network_tooltip::left(d.start.0, width, screen);
        let overlay = self.drag_overlay("sankasi-undo", (width, TOAST_H), (left, BAR_HEIGHT as i32 + 8), d.output.as_ref(), true);
        self.dragging.undo = Some(Undo { label, pins, until: Instant::now() + UNDO, overlay, pressed: false });
    }

    /// Put the removed app back where it was. True when there was something to undo.
    pub fn undo_removal(&mut self) -> bool {
        let Some(u) = self.dragging.undo.take() else { return false };
        self.save_pins(&u.pins);
        self.redraw_bars();
        true
    }

    /// The pointer on the Undo toast is the toast's: no bar item is hovered, pressed or scrolled through it. True when it took the event.
    pub fn undo_pointer(&mut self, event: &wl_pointer::Event) -> bool {
        let ours = |u: &Undo, s: &WlSurface| u.overlay.surface == *s;
        let Some(u) = self.dragging.undo.as_mut() else { return false };
        match event {
            wl_pointer::Event::Enter { surface, surface_x, surface_y, .. } if ours(u, surface) => {
                self.pointer_surface = Some(surface.clone());
                (self.pointer_x, self.pointer_y) = (*surface_x, *surface_y);
                self.retarget_hover(None, Instant::now());
                true
            }
            wl_pointer::Event::Leave { .. } | wl_pointer::Event::Enter { .. } => false,
            _ if !self.pointer_surface.as_ref().is_some_and(|s| ours(u, s)) => false,
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                (self.pointer_x, self.pointer_y) = (*surface_x, *surface_y);
                true
            }
            wl_pointer::Event::Button { button: 0x110, state, .. } => {
                let on = self.pointer_x as f32 >= u.overlay.size.0 as f32 - UNDO_W && self.pointer_x < u.overlay.size.0 as f64 && (0.0..TOAST_H as f64).contains(&self.pointer_y);
                if format!("{state:?}").contains("Pressed") {
                    u.pressed = on;
                } else if std::mem::take(&mut u.pressed) && on {
                    self.undo_removal();
                }
                true
            }
            _ => true,
        }
    }

    /// Every tick of the bar's animation timer: the icons on their way, and the end of the offer to undo.
    pub fn tick_icon_drag(&mut self, now: Instant) {
        if self.dragging.undo.as_ref().is_some_and(|u| now >= u.until) {
            self.dragging.undo = None;
        }
        // the popover it came from closed (Escape): nothing lands
        if self.popup.is_none() && self.dragging.drag.as_ref().is_some_and(|d| d.from != From::Row) {
            self.cancel_icon_drag();
        }
        let reduce = self.theme.reduce_motion;
        if self.dragging.drag.as_ref().is_some_and(|d| d.active && !reduce && d.slides.values().any(|s| now.saturating_duration_since(s.since) < SLIDE + Duration::from_millis(20))) {
            self.redraw_bars();
        }
    }

    /// The row as the drag has it, in the layout about to be painted: the other icons on their way, the dragged one gone from it.
    pub fn place_dragged_row(&mut self, elements: &mut Vec<(Element, f32, f32, f32)>) {
        let Some(d) = self.dragging.drag.as_ref().filter(|d| d.active) else { return };
        if d.output.as_ref().map(|o| o.id()) != self.dragging.painting {
            return;
        }
        let (now, reduce) = (self.frame_now.unwrap_or_else(Instant::now), self.theme.reduce_motion);
        elements.retain(|(e, ..)| !matches!(e, Element::AppIcon { app_id, .. } if crate::bar::same_app(app_id, &d.app_id)));
        for (e, x, ..) in elements.iter_mut() {
            if let Element::AppIcon { app_id, .. } = e {
                if let Some(s) = d.slides.get(app_id) {
                    *x = s.at(now, reduce);
                }
            }
        }
        // "+N" follows the last of them
        let last = elements.iter().filter(|(e, ..)| matches!(e, Element::AppIcon { .. })).map(|(_, x, ..)| *x).fold(f32::MIN, f32::max);
        let gap_last = matches!(d.target, Target::Row(n) if n == d.row.others.len());
        if last > f32::MIN {
            for (e, x, ..) in elements.iter_mut() {
                if matches!(e, Element::AppOverflow { .. }) {
                    *x = last + d.row.pitch * if gap_last { 2.0 } else { 1.0 };
                }
            }
        }
    }

    /// A surface of the drag was configured. True when `layer` is one.
    pub fn drag_configured(&mut self, layer: &LayerSurface) -> bool {
        if let Some(g) = self.dragging.ghost.as_mut().filter(|g| g.layer == *layer) {
            g.configured = true;
            self.draw_ghost();
            return true;
        }
        if let Some(u) = self.dragging.undo.as_mut().filter(|u| u.overlay.layer == *layer) {
            u.overlay.configured = true;
            u.overlay.drawn = None;
            self.draw_undo();
            return true;
        }
        false
    }

    /// The compositor closed a surface of the drag. True when `layer` is one.
    pub fn drag_closed(&mut self, layer: &LayerSurface) -> bool {
        if self.dragging.ghost.as_ref().is_some_and(|g| g.layer == *layer) {
            self.dragging.ghost = None;
            return true;
        }
        if self.dragging.undo.as_ref().is_some_and(|u| u.overlay.layer == *layer) {
            self.dragging.undo = None;
            return true;
        }
        false
    }

    /// The exact scale of a surface of the drag. True when `surface` is one.
    pub fn drag_scaled(&mut self, surface: &ObjectId, scale_120: u32) -> bool {
        if let Some(g) = self.dragging.ghost.as_mut().filter(|g| g.surface.id() == *surface) {
            g.frac.preferred_120 = Some(scale_120);
            g.drawn = None;
            self.draw_ghost();
            return true;
        }
        if let Some(u) = self.dragging.undo.as_mut().filter(|u| u.overlay.surface.id() == *surface) {
            u.overlay.frac.preferred_120 = Some(scale_120);
            u.overlay.drawn = None;
            self.draw_undo();
            return true;
        }
        false
    }

    fn drag_scale(&self, output: Option<&WlOutput>) -> i32 {
        output.and_then(|o| self.outputs.values().find(|ob| ob.output == *o)).map_or(self.scale, |ob| ob.scale)
    }

    fn draw_ghost(&mut self) {
        let Some(d) = self.dragging.drag.as_ref() else { return };
        let says = if d.target == Target::Away && d.row.own_pinned { "Remove" } else { "" };
        let (app_id, label, icon, output) = (d.app_id.clone(), d.label.clone(), d.icon.clone(), d.output.clone());
        let Some(mut g) = self.dragging.ghost.take() else { return };
        if g.configured && g.drawn.as_deref() != Some(says) {
            let scale = self.drag_scale(output.as_ref());
            g.draw(self, scale, |state, pm, k| paint_ghost(state, pm, &app_id, &label, &icon, says, k));
            g.drawn = Some(says.to_string());
        }
        self.dragging.ghost = Some(g);
    }

    fn draw_undo(&mut self) {
        let Some(mut u) = self.dragging.undo.take() else { return };
        if u.overlay.configured && u.overlay.drawn.is_none() {
            let (label, width) = (u.label.clone(), u.overlay.size.0 as f32);
            let scale = self.scale;
            u.overlay.draw(self, scale, |state, pm, k| paint_undo(state, pm, &label, width, k));
            u.overlay.drawn = Some(String::new());
        }
        self.dragging.undo = Some(u);
    }
}

/// The dragged icon and, when letting go takes it off the bar, the word for that.
fn paint_ghost(state: &mut State, pm: &mut Pixmap, app_id: &str, label: &str, icon: &str, says: &str, scale: f32) {
    let (accent, w) = (state.theme.accent, GHOST.0 as f32);
    crate::draw::draw_app_slot_sized(&mut state.app_icons, &mut state.text, accent, pm, w / 2.0 - 18.0, 2.0, 36.0, 36.0, app_id, label, icon, false, scale, 28.0);
    if !says.is_empty() {
        crate::draw::fill_rounded_rect(pm, 10.0, 40.0, w - 20.0, 22.0, 11.0, state.theme.panel, 0.92, scale);
        crate::draw::draw_label_centred(&mut state.text, pm, 10.0, 40.0, w - 20.0, 22.0, says, state.theme.fg, cosmic_text::Weight::MEDIUM, scale);
    }
}

/// The toast: what was removed, and Undo in the accent at its right end.
fn paint_undo(state: &mut State, pm: &mut Pixmap, label: &str, width: f32, scale: f32) {
    let h = TOAST_H as f32;
    let ink = sankasi_ui::theme::tune_contrast(state.theme.accent, state.theme.panel, 4.5);
    crate::draw::fill_rounded_rect(pm, 0.0, 0.0, width, h, h / 2.0, state.theme.panel, 0.92, scale);
    crate::network_tooltip::liquid_edge(pm, state.theme.dark, scale);
    crate::draw::draw_label_centred(&mut state.text, pm, 12.0, 0.0, width - UNDO_W - 12.0, h, label, state.theme.fg, cosmic_text::Weight::NORMAL, scale);
    crate::draw::draw_label_centred(&mut state.text, pm, width - UNDO_W, 0.0, UNDO_W, h, "Undo", ink, cosmic_text::Weight::SEMIBOLD, scale);
}

impl Overlay {
    fn draw(&mut self, state: &mut State, output_scale: i32, paint: impl FnOnce(&mut State, &mut Pixmap, f32)) {
        let sf = self.frac.exact(output_scale);
        let (bw, bh, buffer_scale, dest) = crate::fractional::buffer_plan(self.size, sf, self.frac.can_fractionally_draw());
        let Some(mut pm) = Pixmap::new(bw, bh) else { return };
        paint(state, &mut pm, if dest.is_some() { sf } else { buffer_scale as f32 });
        let mut pool = match RawPool::new((bw * bh * 4) as usize, &state.shm) {
            Ok(pool) => pool,
            Err(e) => {
                log::warn!("BL9940: drag surface: {e}");
                return;
            }
        };
        let bytes = crate::draw::rgba_to_argb8888(pm.data());
        pool.mmap()[..bytes.len()].copy_from_slice(&bytes);
        let buffer = pool.create_buffer(0, bw as i32, bh as i32, (bw * 4) as i32, wl_shm::Format::Argb8888, (), &state.qh);
        self.surface.set_buffer_scale(buffer_scale);
        self.frac.apply(dest);
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, bw as i32, bh as i32);
        self.surface.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(icons: &[(&str, bool)], app: &str) -> Row {
        Row::new(icons.iter().enumerate().map(|(i, (id, pinned))| Slot { app_id: id.to_string(), pinned: *pinned, x: 80.0 + i as f32 * 36.0 }).collect(), app, 80.0, 36.0, 28.0)
    }
    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    /// The middle of the `i`th place.
    fn mid(i: usize) -> f32 {
        80.0 + i as f32 * 36.0 + 14.0
    }

    #[test]
    fn bl9940_an_icon_dragged_along_the_row_is_reordered() {
        let pins = strings(&["a", "b", "c"]);
        let r = row(&[("a", true), ("b", true), ("c", true), ("run", false)], "a");
        assert_eq!(r.target(mid(0) + 10.0, 14.0), Target::Nothing);
        assert_eq!(r.target(mid(1), 14.0), Target::Row(1));
        assert_eq!(r.pins(&pins, "a", Target::Row(1)).unwrap(), ["b", "a", "c"]);
        assert_eq!(r.pins(&pins, "a", r.target(mid(2), 14.0)).unwrap(), ["b", "c", "a"]);
        assert_eq!(r.target(mid(9), 14.0), Target::Row(2), "after the last kept app, before the running ones");
        assert_eq!(r.target(0.0, 14.0), Target::Nothing);
        assert_eq!(row(&[("a", true), ("b", true)], "b").target(-40.0, 5.0), Target::Row(0));
        // the others close up, and part where it would land
        assert_eq!((0..3).map(|i| r.x_of(i, Target::Row(1))).collect::<Vec<_>>(), [80.0, 152.0, 188.0]);
        assert_eq!((0..3).map(|i| r.x_of(i, Target::Nothing)).collect::<Vec<_>>(), [116.0, 152.0, 188.0], "as they lay");
        assert_eq!((0..3).map(|i| r.x_of(i, Target::Away)).collect::<Vec<_>>(), [80.0, 116.0, 152.0]);
    }

    #[test]
    fn bl9940_an_icon_dragged_off_the_bar_is_removed() {
        let pins = strings(&["a", "org.sankasi.files"]);
        let r = row(&[("a", true), ("org.sankasi.files", true)], "sankasi-files");
        assert_eq!(r.target(mid(1), 40.0), Target::Nothing, "a little below the bar is still the bar");
        assert_eq!(r.target(mid(1), 90.0), Target::Away);
        assert_eq!(r.pins(&pins, "sankasi-files", Target::Away).unwrap(), ["a"], "whatever its spelling");
        assert_eq!(row(&[("a", true)], "new").pins(&pins, "new", Target::Away), None);
    }

    #[test]
    fn bl9940_a_tile_lands_where_it_is_dropped() {
        let pins = strings(&["a", "b", "hidden"]);
        let r = row(&[("a", true), ("b", true), ("run", false)], "new");
        assert_eq!(r.pins(&pins, "new", r.target(mid(0), 10.0)).unwrap(), ["new", "a", "b", "hidden"]);
        assert_eq!(r.pins(&pins, "new", r.target(mid(1), 10.0)).unwrap(), ["a", "new", "b", "hidden"]);
        assert_eq!(r.pins(&pins, "new", r.target(mid(7), 10.0)).unwrap(), ["a", "b", "new", "hidden"], "beside the icon it was dropped next to");
        // an app that is kept but hidden comes forward, once
        assert_eq!(r.pins(&pins, "hidden", Target::Row(0)).unwrap(), ["hidden", "a", "b"]);
        // an empty row takes it too
        assert_eq!(Row::new(vec![], "new", 80.0, 36.0, 28.0).pins(&[], "new", Target::Row(0)).unwrap(), ["new"]);
    }

    #[test]
    fn bl9940_a_running_app_is_kept_where_it_is_dragged_and_not_by_a_wobble() {
        let pins = strings(&["a", "b"]);
        let r = row(&[("a", true), ("b", true), ("run", false), ("run2", false)], "run2");
        assert_eq!(r.target(mid(3) + 8.0, 14.0), Target::Nothing);
        assert_eq!(r.pins(&pins, "run2", r.target(mid(1), 14.0)).unwrap(), ["a", "run2", "b"]);
        assert_eq!(r.pins(&pins, "run2", Target::Away), None, "it was not kept");
    }

    #[test]
    fn bl9940_the_icons_slide_and_stop() {
        let now = Instant::now();
        let s = Slide { from: 10.0, to: 46.0, since: now };
        assert_eq!(s.at(now, false), 10.0);
        let half = s.at(now + SLIDE / 2, false);
        assert!(half > 28.0 && half < 46.0);
        assert_eq!((s.at(now + SLIDE, false), s.at(now, true)), (46.0, 46.0));
    }
}
