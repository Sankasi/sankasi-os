//! Per-output top bar instances for multi-monitor support (SC5).
//!
//! Each connected wl_output gets its own layer surface, SHM buffer and scale factor.
//! Hotplug (new_output / output_destroyed) and scale changes create or destroy instances
//! dynamically. Each bar scopes its running apps and workspace hub to its output.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::{State, BAR_HEIGHT};
use smithay_client_toolkit::shell::wlr_layer::{Layer, LayerSurface};
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Proxy, QueueHandle};

/// Per-output bar state: owns the layer surface and tracks output-specific geometry.
#[derive(Debug)]
pub struct OutputBar {
    pub output: wl_output::WlOutput,
    pub wl_surface: wl_surface::WlSurface,
    pub layer_surface: LayerSurface,
    pub width: u32,
    pub height: u32,
    pub scale: i32,
    /// SC5: the exact scale (wp_fractional_scale_v1) and viewport of this bar's surface.
    pub frac: crate::fractional::SurfaceScale,
    pub dirty: bool,
    /// A buffer may be committed only after the initial layer configure.
    pub configured: bool,
    /// The element layout this bar was last drawn with (element, x, y, w), for pointer hit-testing on this output.
    pub layout: crate::bar::BarLayout,
}

impl OutputBar {
    /// Create a new bar instance bound to a specific output.
    pub fn new(
        state: &State,
        qh: &QueueHandle<State>,
        output: &wl_output::WlOutput,
    ) -> Self {
        let wl_surface = state.compositor.create_surface(qh);
        let layer_surface = state.layer_shell.create_layer_surface(
            qh,
            wl_surface.clone(),
            Layer::Top,
            Some("sankasi-top-bar"),
            Some(output),
        );

        layer_surface.set_anchor(
            smithay_client_toolkit::shell::wlr_layer::Anchor::TOP
                | smithay_client_toolkit::shell::wlr_layer::Anchor::LEFT
                | smithay_client_toolkit::shell::wlr_layer::Anchor::RIGHT,
        );
        layer_surface.set_size(0, BAR_HEIGHT);
        layer_surface.set_exclusive_zone(BAR_HEIGHT as i32);
        layer_surface.set_keyboard_interactivity(
            smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity::OnDemand,
        );
        wl_surface.commit();

        // Initial scale from output info if available; defaults to 1.
        let scale = state
            .output_state
            .info(output)
            .map(|i| i.scale_factor.max(1))
            .unwrap_or(1);

        log::info!(
            "sc5: created bar instance for output {:?} scale={}",
            output.id(),
            scale
        );

        let frac = state.fractional.attach(&wl_surface, qh);
        Self {
            output: output.clone(),
            wl_surface,
            layer_surface,
            width: 1920,
            height: BAR_HEIGHT,
            scale,
            frac,
            dirty: true,
            configured: false,
            layout: crate::bar::BarLayout::new(),
        }
    }
}
/// BL746: whether an announced output needs a per-output bar instance. The main bar surface is created with output=None and
/// lands on the first output; that one is remembered in `primary` and gets none; every later output gets its own.
pub fn needs_instance<T: PartialEq + Clone>(primary: &mut Option<T>, id: &T) -> bool {
    match primary {
        None => {
            *primary = Some(id.clone());
            false
        }
        Some(p) => p != id,
    }
}

/// The wl_surface buffer scale a bar draws at: the integer scale it renders with (at least 1).
pub fn buffer_scale_for(scale: i32) -> i32 {
    scale.max(1)
}

/// SC5: which per-output bars to draw this pass: all of them when the bar's content changed (`content_dirty`: a window,
/// the clock, the theme), else only those that asked (a configure, a scale change). Secondary bars are drawn BEFORE the
/// main surface because drawing computes the shared layout, which the main bar's pointer hit-testing then keeps.
pub fn outputs_to_draw<K: Clone>(content_dirty: bool, flags: &[(K, bool)]) -> Vec<K> {
    flags.iter().filter(|(_, d)| content_dirty || *d).map(|(k, _)| k.clone()).collect()
}

/// BL9717: the effective hit span of element `idx`: its painted rect extended to the midpoint of the
/// gutter on either side (neighbours taken in x order, since the right cluster is laid out right-to-left
/// and the vec is not globally x-sorted). The outer edges of the leftmost/rightmost control keep their
/// painted bounds. Larger effective targets with no dead zone between adjacent cramped controls.
pub fn hit_span(elements: &[(crate::bar::Element, f32, f32, f32)], idx: usize) -> (f32, f32) {
    let mut order: Vec<usize> = (0..elements.len()).collect();
    order.sort_by(|a, b| elements[*a].1.partial_cmp(&elements[*b].1).unwrap_or(std::cmp::Ordering::Equal));
    let pos = order.iter().position(|&i| i == idx).unwrap_or(0);
    let (_, x, _, w) = elements[idx];
    let start = if pos == 0 { x } else {
        let p = order[pos - 1];
        (elements[p].1 + elements[p].3 + x) / 2.0
    };
    let end = if pos + 1 == order.len() { x + w } else {
        let n = order[pos + 1];
        (x + w + elements[n].1) / 2.0
    };
    (start, end)
}

/// SC5: the element of `elements` under (x, y) of a 28 px bar: the pointer's target on that bar.
/// BL9717 (pc5audit/panel-control-density): each control's hit span extends to the gutter midpoints
/// (see hit_span), so adjacent cramped status controls have no dead zone between them and each
/// effective target is larger than its painted glyph — adjacent controls select reliably.
pub fn element_at(elements: &[(crate::bar::Element, f32, f32, f32)], x: f32, y: f32) -> Option<&crate::bar::Element> {
    if !(0.0..BAR_HEIGHT as f32).contains(&y) {
        return None;
    }
    elements
        .iter()
        .enumerate()
        .find(|(i, _)| {
            let (start, end) = hit_span(elements, *i);
            x >= start && x < end
        })
        .map(|(_, (e, ..))| e)
}

/// SC5: the size a configure gives a per-output bar (a zero axis keeps the old one).
pub fn size_after_configure(old: (u32, u32), new: (u32, u32)) -> (u32, u32) {
    (if new.0 > 0 { new.0 } else { old.0 }, if new.1 > 0 { new.1 } else { old.1 })
}

/// BL1308: focus belongs to the outputs containing the committed active window.
/// Missing protocol output data falls back to the primary monitor, not all bars.
pub fn monitor_is_active<T: PartialEq>(output: Option<&T>, focused_outputs: Option<&[T]>, primary: Option<&T>) -> bool {
    let Some(output) = output else { return true; };
    match focused_outputs.filter(|outputs| !outputs.is_empty()) {
        Some(outputs) => outputs.contains(output),
        None => primary.is_none_or(|primary| primary == output),
    }
}

#[cfg(test)]
mod tests {
    use super::{element_at, needs_instance, outputs_to_draw, size_after_configure};
    use crate::bar::{BarLayout, Element};
    use crate::state::BAR_HEIGHT;

    fn layout_for(width: f32) -> Vec<(Element, f32, f32, f32)> {
        let mut l = BarLayout::new();
        let measure = |t: &str| t.len() as f32 * 7.0;
        l.compute(width, BAR_HEIGHT as f32, &[], "Files \u{2014} Sankasi OS", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
        l.elements.clone()
    }

    /// SC5: pointer input on a per-output bar is hit-tested against THAT bar's layout. A 4K output at scale 1.25 is 3072
    /// wide, a 1080p one 1920: the right cluster (user, power, clock) sits at different x, and a click at the wide
    /// bar's cluster hits an element there, where the narrow bar has nothing.
    #[test]
    fn sc5_a_click_on_a_secondary_bar_hits_that_bars_own_elements() {
        let narrow = layout_for(1920.0);
        let wide = layout_for(3072.0);
        // the last element of each bar's right cluster
        let (e_n, x_n, _, w_n) = narrow.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. })).max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap().clone();
        let (e_w, x_w, _, w_w) = wide.iter().filter(|(e, ..)| !matches!(e, Element::CentreTitle { .. })).max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap().clone();
        assert!(x_w > x_n + 1000.0, "the wide bar's right cluster is far to the right: {x_n} vs {x_w}");
        let hit = |l: &[(Element, f32, f32, f32)], x: f32| element_at(l, x, 14.0).map(|e| e.tooltip_label());
        assert_eq!(hit(&wide, x_w + w_w / 2.0), Some(e_w.tooltip_label()), "the wide bar's own icon is hit");
        assert_eq!(hit(&narrow, x_n + w_n / 2.0), Some(e_n.tooltip_label()));
        // the same x on the narrow bar is empty: the main layout must not answer for the secondary bar
        assert_eq!(hit(&narrow, x_w + w_w / 2.0), None);
        // below the bar's 28 px nothing is hit
        assert!(element_at(&wide, x_w + 1.0, 40.0).is_none());
    }

    /// SC5: every secondary output's bar is drawn with the content, or alone when it asked (own scale, own width).
    #[test]
    fn sc5_secondary_bars_are_drawn_when_content_or_they_changed() {
        let flags = [(2u32, false), (3, true)];
        assert_eq!(outputs_to_draw(true, &flags), vec![2, 3], "content changed: every output's bar");
        assert_eq!(outputs_to_draw(false, &flags), vec![3], "only the output that asked");
        assert!(outputs_to_draw(false, &[(2u32, false)]).is_empty());
    }

    /// The bar declares the buffer scale it drew with: a 3072 px wide buffer at scale 2 is a 1536 logical bar.
    #[test]
    fn the_bar_declares_its_buffer_scale() {
        assert_eq!((super::buffer_scale_for(1), super::buffer_scale_for(2), super::buffer_scale_for(0), super::buffer_scale_for(-3)), (1, 2, 1, 1));
        let src = include_str!("draw.rs");
        // every attach in the bar's drawing is preceded by set_buffer_scale (main bar, per-output bar, popups)
        assert_eq!(src.matches(".set_buffer_scale(").count(), 3, "main, per-output and popup surfaces declare their scale");
        assert_eq!(src.matches(".attach(Some(&buffer), 0, 0)").count(), 3);
    }

    #[test]
    fn sc5_a_configure_sets_the_outputs_own_bar_width() {
        // a 4K output at scale 2 is 1920 logical wide, a 1080p one at 1 is 1920; a 4K at 1.25 is 3072
        assert_eq!(size_after_configure((1920, 28), (3072, 28)), (3072, 28));
        assert_eq!(size_after_configure((1920, 28), (0, 0)), (1920, 28));
    }

    /// BL746: one output gives one bar (the main surface); a second output gets its own instance; the first announced
    /// again (an update) still needs none.
    #[test]
    fn bl746_the_first_output_gets_no_second_bar_surface() {
        let mut primary = None;
        assert!(!needs_instance(&mut primary, &1), "the first output is the main surface's");
        assert!(!needs_instance(&mut primary, &1), "announced again: still none");
        assert!(needs_instance(&mut primary, &2), "a second monitor gets its own bar");
        assert!(needs_instance(&mut primary, &3));
    }
}
