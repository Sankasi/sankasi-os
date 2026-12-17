//! BL9872 (design review 15 Dec 5:42 AM, "where is the apps zoom animation in top bar"): the macOS-dock-style hover
//! magnification of the bar's app icons (BL9607).
//!
//! BL9607 grew the hovered icon inside the bar's own island, and BL9774 clamped it to the island's inner height so no
//! pixel left the island. In a 28 px bar a 20 px icon therefore had ~2 px to grow: the zoom was invisible on PC5, and the
//! neighbours never scaled at all. This module is the magnification's geometry and picture, free of Wayland so it is
//! testable on its own:
//!
//! * the hovered icon grows to [`DOCK_HOVER_MAGNIFICATION`] (1.6x = 32 px) and its immediate neighbours to
//!   [`DOCK_NEIGHBOUR_MAGNIFICATION`] (1.25x = 25 px) over a [`DOCK_SPRING_MS`] (160 ms) spring,
//! * the enlarged icons and the hovered app's name are painted into the layer-shell overlay of [`crate::dock_overlay`],
//!   which may extend below the bar over the windows while the bar keeps its height,
//! * Reduce Motion draws no motion: the springs jump to their targets at once.
//!
//! The overlay's picture is drawn in the overlay's own logical coordinates (0,0 = the overlay's top-left, which is the
//! output's top-left and [`OVERLAY_PAD_X`] px left of the leftmost magnified slot).

use std::collections::HashMap;
use std::time::Instant;

use sankasi_ui::theme::{Rgb, Theme};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::{
    bar::Element,
    draw::{BAR_APP_ICON_LOGICAL, DOCK_HOVER_MAGNIFICATION, DOCK_NEIGHBOUR_MAGNIFICATION},
    motion::crisp_ease,
};

/// The spring's length: 160 ms (BL9607 / the owner's spec), not the 140 ms of the ordinary highlight fade.
pub const DOCK_SPRING_MS: u64 = 160;
/// The bar's height in logical px; the app icons are 20 px inside it.
pub const BAR_H: f32 = crate::bar::BAR_HEIGHT as f32;
/// The overlay's height in logical px, from the output's top edge: the 28 px bar plus the 36 px below it that the
/// enlarged icon and the app's name reach.
pub const OVERLAY_H: f32 = 64.0;
/// Clear glass on either side of the magnified icons, logical px.
pub const OVERLAY_PAD_X: f32 = 12.0;
/// The app's name under the enlarged icon.
pub const LABEL_FONT: f32 = 12.0;
pub const LABEL_MAX_W: f32 = 200.0;
pub const LABEL_H: f32 = 18.0;
/// The name's top, below the bar's bottom edge.
pub const LABEL_GAP: f32 = 2.0;
/// The name capsule's opacity (0-255): the same frosted body as the network tooltip (BL5289).
pub const LABEL_BODY_ALPHA: u8 = 224;

/// The magnification factor of the icon at `index` while `hovered` is the icon under the pointer: 1.6 for the hovered
/// one, 1.25 for its immediate neighbours, 1 for the rest.
pub fn magnification(index: usize, hovered: Option<usize>) -> f32 {
    match hovered {
        None => 1.0,
        Some(h) if index == h => DOCK_HOVER_MAGNIFICATION,
        Some(h) if index.abs_diff(h) == 1 => DOCK_NEIGHBOUR_MAGNIFICATION,
        _ => 1.0,
    }
}

/// The size the icon at `index` grows to while `hovered` is under the pointer, logical px: 20 px, 25 px for a
/// neighbour, 32 px for the hovered one.
pub fn target_size(index: usize, hovered: Option<usize>) -> f32 {
    BAR_APP_ICON_LOGICAL * magnification(index, hovered)
}

/// The spring's progress in [0, 1] after `elapsed_ms`, on the crisp ease-out; Reduce Motion is always fully run (there
/// is no motion to follow).
pub fn spring(elapsed_ms: u64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return 1.0;
    }
    crisp_ease((elapsed_ms as f64 / DOCK_SPRING_MS as f64).clamp(0.0, 1.0))
}

/// The app icon slots of a layout, in layout order: (index, (x, width)).
pub fn app_slots(layout: &[(Element, f32, f32, f32)]) -> Vec<(usize, (f32, f32))> {
    layout
        .iter()
        .enumerate()
        .filter(|(_, (elem, ..))| matches!(elem, Element::AppIcon { .. }))
        .map(|(i, (_, x, _y, w))| (i, (*x, *w)))
        .collect()
}

/// The layout index of the app icon under the pointer at (`px`, `py`) in bar coordinates, or `None` when the pointer is
/// not over an app icon (including `py` outside the bar's height).
pub fn hit_index(layout: &[(Element, f32, f32, f32)], px: f32, py: f32) -> Option<usize> {
    if !(0.0..BAR_H).contains(&py) {
        return None;
    }
    app_slots(layout)
        .into_iter()
        .find(|(_, (x, w))| *w > 0.0 && px >= *x && px < x + w)
        .map(|(i, _)| i)
}

/// The overlay's content box in bar-logical x: the slots of `indices` with [`OVERLAY_PAD_X`] of clear glass on either
/// side, or `None` when there is nothing to cover.
pub fn overlay_box(slots: &[(usize, (f32, f32))], indices: &[usize]) -> Option<(f32, f32)> {
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for (i, (x, w)) in slots.iter() {
        if !indices.contains(i) || *w <= 0.0 {
            continue;
        }
        lo = lo.min(*x);
        hi = hi.max(x + w);
    }
    if lo == f32::MAX {
        return None;
    }
    let left = (lo - OVERLAY_PAD_X).floor();
    Some((left, (hi + OVERLAY_PAD_X).ceil() - left))
}

/// The name's box in the overlay's logical coordinates: a capsule [`LABEL_MAX_W`] wide centred on the icon, its top
/// [`LABEL_GAP`] below the bar's bottom edge.
pub fn label_box(centre: f32) -> (f32, f32, f32, f32) {
    (centre - LABEL_MAX_W / 2.0, BAR_H + LABEL_GAP, LABEL_MAX_W, LABEL_H)
}

/// A count badge drawn over an enlarged tile, at the place the bar draws it (BL9937: the pill grows left from the slot's
/// right end, its centre line at the bar's badge centre): its caption, its colour and its right end / centre line in the
/// slot's coordinates (overlay-local x, bar y).
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub caption: String,
    pub colour: Rgb,
    pub cx: f32,
    pub cy: f32,
}

/// The app icon springs of one bar: the icon under the pointer grows to [`DOCK_HOVER_MAGNIFICATION`], its immediate
/// neighbours a little less, everything else back to rest, each on its own [`DOCK_SPRING_MS`] spring. Moving along the
/// row shrinks the left icon while the new one grows from where it stands, and leaving the row shrinks every icon back
/// to 20 px — never a jump.
#[derive(Clone, Debug, Default)]
pub struct Magnify {
    hovered: Option<usize>,
    tracked: HashMap<usize, Tracked>,
}

#[derive(Clone, Debug)]
struct Tracked {
    from: f32,
    target: f32,
    start: Instant,
}

impl Magnify {
    /// A magnification with nothing hovered and every icon at rest.
    pub fn new() -> Self {
        Self::default()
    }

    /// The icon under the pointer (`None` when it left the app row).
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Point the springs at `hovered`: the hovered icon to [`DOCK_HOVER_MAGNIFICATION`], its neighbours to
    /// [`DOCK_NEIGHBOUR_MAGNIFICATION`], everything else back to rest.
    pub fn retarget(&mut self, hovered: Option<usize>, now: Instant, reduce_motion: bool) {
        self.hovered = hovered;
        let mut keys: Vec<usize> = self.tracked.keys().copied().collect();
        if let Some(h) = hovered {
            for k in [h.saturating_sub(1), h, h + 1] {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        for k in keys {
            let target = target_size(k, hovered);
            let keep = !reduce_motion
                && self.tracked.get(&k).is_some_and(|t| (t.target - target).abs() < 1e-3);
            if !keep {
                // Reduce Motion: no motion to follow, the target is the current value.
                let from = if reduce_motion { target } else { self.size(k, now) };
                self.tracked.insert(k, Tracked { from, target, start: now });
            }
        }
        // Nothing targeted and nothing on its way back: forget the icon.
        let near_rest: Vec<usize> = self
            .tracked
            .keys()
            .copied()
            .filter(|k| {
                neighbour_of(*k, hovered) || (self.size(*k, now) - target_size(*k, None)).abs() > 1e-3
            })
            .collect();
        self.tracked.retain(|k, _| near_rest.contains(k));
    }

    /// The size of the icon at `index` at `now`, logical px: 20 px at rest, up to 32 px hovered.
    pub fn size(&self, index: usize, now: Instant) -> f32 {
        let Some(t) = self.tracked.get(&index) else { return BAR_APP_ICON_LOGICAL };
        if t.from == t.target {
            return t.target;
        }
        let elapsed = now.saturating_duration_since(t.start).as_millis() as u64;
        let e = spring(elapsed, false) as f32;
        t.from + (t.target - t.from) * e
    }

    /// Whether an icon is magnified or still moving: the overlay lives while this is true.
    pub fn running(&self, now: Instant) -> bool {
        self.hovered.is_some()
            || self.tracked.keys().any(|k| self.size(*k, now) > BAR_APP_ICON_LOGICAL + 1e-3)
    }

    /// Whether the springs have settled with nothing hovered: the overlay may be destroyed.
    pub fn settled(&self, now: Instant) -> bool {
        self.hovered.is_none() && !self.running(now)
    }
}

/// Whether the icon at `index` is the hovered one or one of its neighbours.
fn neighbour_of(index: usize, hovered: Option<usize>) -> bool {
    hovered.is_some_and(|h| index.abs_diff(h) <= 1)
}

/// One app icon of the overlay's picture, in the overlay's logical coordinates.
#[derive(Clone, Debug)]
pub struct DockIcon {
    /// The enlarged glass tile: its left edge and its side (a square of `size` px centred on the slot's centre).
    pub x: f32,
    pub size: f32,
    /// The bar slot the icon belongs to (overlay-local x, width): the badges and the focus dot are placed in it.
    pub slot: (f32, f32),
    pub app_id: String,
    pub label: String,
    pub icon: String,
    pub active: bool,
    /// The count badges to draw over the enlarged tile (the update count, the per-app notification count).
    pub badges: Vec<Badge>,
    /// The focused app's dot under the icon (the enlarged tile would cover it otherwise).
    pub dot: bool,
}

/// The overlay's picture: its logical size, the enlarged icons (the hovered one last, so it is painted on top) and the
/// app's name.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: f32,
    pub height: f32,
    pub icons: Vec<DockIcon>,
    pub label: String,
    pub label_box: (f32, f32, f32, f32),
}

/// The overlay's picture for the app icons at `indices` of a layout, the overlay being [`OVERLAY_PAD_X`] px of clear
/// glass wide on either side of them and `left` its left edge in bar-logical x. `indices` is painted in order, so the
/// hovered icon comes last and lands on top of its neighbours.
pub fn picture(
    layout: &[(Element, f32, f32, f32)],
    indices: &[usize],
    left: f32,
    width: f32,
    label: &str,
    size: impl Fn(usize) -> f32,
    badges: impl Fn(usize) -> Vec<Badge>,
) -> Picture {
    let mut icons = Vec::new();
    let mut centre = 0.0;
    // The hovered icon last: it is painted over its neighbours, as in a dock.
    for index in indices.iter().copied().filter(|i| size(*i) > BAR_APP_ICON_LOGICAL + 1e-3) {
        let Some((elem, x, _y, w)) = layout.get(index) else { continue };
        let Element::AppIcon { app_id, label: app_label, icon, active, .. } = elem else { continue };
        let side = size(index);
        let slot_x = *x - left;
        let slot_cx = slot_x + w / 2.0;
        centre = slot_cx;
        icons.push(DockIcon {
            x: slot_cx - side / 2.0,
            size: side,
            slot: (slot_x, *w),
            app_id: app_id.clone(),
            label: app_label.clone(),
            icon: icon.clone(),
            active: *active,
            badges: badges(index),
            dot: *active,
        });
    }
    let (lx, ly, lw, lh) = label_box(centre);
    Picture { width, height: OVERLAY_H, icons, label: label.to_owned(), label_box: (lx, ly, lw, lh) }
}

/// Paint the overlay's picture into a pixmap of `bw` x `bh` device pixels drawn at `scale`. `None` when the size cannot
/// become a pixmap.
pub fn paint(
    icons: &mut crate::app_icons::IconCache,
    text: &mut crate::text::TextRenderer,
    theme: &Theme,
    pic: &Picture,
    bw: u32,
    bh: u32,
    scale: f32,
) -> Option<Pixmap> {
    let mut pm = Pixmap::new(bw, bh)?;
    pm.fill(Color::TRANSPARENT);
    let accent = theme.accent;
    for d in &pic.icons {
        let cy = BAR_H / 2.0;
        // The glass tile and the artwork at the enlarged size: the bar's own painter draws the same slot at rest.
        crate::draw::draw_app_slot_sized(icons, text, accent, &mut pm, d.x, cy - d.size / 2.0, d.size, d.size,
            &d.app_id, &d.label, &d.icon, d.active, scale, d.size);
        // The badges the bar drew under the enlarged tile, at the very places it draws them.
        for b in &d.badges {
            crate::draw::draw_count_badge_text(text, &mut pm, d.slot.0 + b.cx, b.cy, &b.caption, b.colour, scale);
        }
        if d.dot {
            crate::draw::draw_app_state_indicator(&mut pm, accent, d.slot.0, d.slot.1, BAR_H, true, true, scale);
        }
    }
    if !pic.label.is_empty() {
        label(text, &mut pm, theme, pic, scale);
    }
    Some(pm)
}

/// The app's name in a frosted capsule under the enlarged icon: readable over the windows it now hangs over.
fn label(text: &mut crate::text::TextRenderer, pm: &mut Pixmap, theme: &Theme, pic: &Picture, scale: f32) {
    let (x, y, w, h) = pic.label_box;
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(LABEL_FONT, LABEL_FONT * 1.4);
    let shown = text.measure_width(&pic.label).min(w - 8.0).max(1.0);
    let cx = x + w / 2.0;
    let bw = shown + 16.0;
    let bx = cx - bw / 2.0;
    let r = (h / 2.0).min(bw / 2.0);
    let mut path = PathBuilder::new();
    path.move_to(bx + r, y);
    path.line_to(bx + bw - r, y);
    path.quad_to(bx + bw, y, bx + bw, y + r);
    path.quad_to(bx + bw, y + h, bx + bw - r, y + h);
    path.line_to(bx + r, y + h);
    path.quad_to(bx, y + h, bx, y + h - r);
    path.quad_to(bx, y, bx + r, y);
    path.close();
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], LABEL_BODY_ALPHA));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(scale, scale), None);
    }
    crate::draw::draw_text_centred_weight_tr(text, pm, cx - bw / 2.0, y, bw, h, &pic.label, theme.fg, scale,
        cosmic_text::Weight::SEMIBOLD);
    text.metrics = saved;
}
