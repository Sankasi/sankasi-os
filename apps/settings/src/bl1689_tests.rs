//! BL1689: in the unified title row the search field keeps clear of the traffic-light cluster, and every pane's first
//! heading keeps clear of the title bar's bottom edge.
use crate::{
    layout,
    panels::SPACING_LOG,
    state::SettingsState,
    IconCache, PANELS,
};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

/// The traffic-light cluster the compositor reserves in a unified row (docs/design/look-and-feel.md 3.1: three 28 px targets at
/// 28 px spacing, the cluster and its following gap reserve 96 px).
const CLUSTER_RIGHT: i32 = 96;

fn unified_frame(scale: f64, panel: usize) -> (Renderer, Vec<i32>) {
    layout::set_unified(true);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let mut fm = FocusManager::new();
    let (w, h) = (1040u32, 900u32);
    let mut buf = Renderer::new_scaled_f(w, h, scale as f32);
    let mut scratch = Renderer::new_scaled_f(w, h - layout::ROW_H as u32, scale as f32);
    SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    crate::paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
    let headers = SPACING_LOG.with(|l| l.borrow().0.clone());
    layout::set_unified(false);
    (buf, headers)
}

#[test]
fn bl1689_the_search_field_clears_the_traffic_lights_by_16_px() {
    for buttons_right in [false] {
        layout::set_buttons_right(buttons_right);
        let (x, _, w, _) = layout::search_field();
        assert!(x >= CLUSTER_RIGHT + 16, "the field starts at {x}, the cluster ends at {CLUSTER_RIGHT}");
        assert!(x + w <= 240, "and stays in the sidebar");
        assert!(layout::BUTTONS_INSET as i32 >= CLUSTER_RIGHT, "the reserved inset is the cluster plus its gap");
    }
    for scale in [1.0, 2.0] {
        // the painted field: its frame starts at the layout's left edge, nothing of it left of that
        let (buf, _) = unified_frame(scale, 0);
        let (fx, fy, _, fh) = layout::search_field();
        let bg = buf.pixels()[buf.px(fy + fh / 2) as usize * buf.size_px().0 as usize + buf.px(CLUSTER_RIGHT + 8) as usize];
        let at_left_edge = buf.pixels()[buf.px(fy + fh / 2) as usize * buf.size_px().0 as usize + buf.px(fx + 1) as usize];
        assert_ne!(at_left_edge, bg, "scale {scale}: the field is drawn from x={fx}");
        let clear: Vec<u32> = (CLUSTER_RIGHT..fx - 1).map(|x| buf.pixels()[buf.px(fy + fh / 2) as usize * buf.size_px().0 as usize + buf.px(x) as usize]).collect();
        assert!(clear.iter().all(|&p| p == clear[0]), "scale {scale}: nothing is drawn between the cluster and the field");
    }
}

#[test]
fn bl1689_every_panes_first_heading_is_24_px_below_the_title_bar() {
    for scale in [1.0, 2.0] {
        for panel in 0..PANELS.len() {
            let (_, headers) = unified_frame(scale, panel);
            let Some(first) = headers.iter().min() else { continue };
            // the logged y is in the pane's own frame, which starts at the title bar's bottom edge (layout::ROW_H)
            assert!(*first >= 24, "{} at scale {scale}: first heading is {first} px below the title bar", PANELS[panel].label());
        }
    }
}

/// BL2363 (look-and-feel 3.1): in a unified Settings window the compositor's real traffic-light geometry is three separate 28 x 28 px
/// targets with centres 28 px apart (12 px discs, 16 px gap), the whole cluster fits inside the inset Settings keeps clear, and the search
/// field starts 16 px beyond the last target.
#[test]
fn bl2363_traffic_light_targets_are_28px_apart_and_fit_the_inset_settings_reserves() {
    use sankasi_compositor::{
        ssd,
        state::{CompositorState, OutputConfig, Rect, WindowId},
        windows,
    };
    let output = OutputConfig { name: "BL2363".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut state = CompositorState::new(output);
    let id = WindowId(1);
    windows::add_window(&mut state, id, "Settings".into(), Rect { x: 100, y: 100, width: 1040, height: 900 }, "org.sankasi.settings".into());
    let ws = state.windows.get_mut(&id).unwrap();
    ws.unified_title = Some(layout::BUTTONS_INSET);
    let mut rects = ssd::button_rects_side(ws, true).to_vec();
    rects.sort_by_key(|r| r.x);
    let tb = ssd::titlebar_rect(ws);
    for r in &rects {
        assert_eq!((r.width, r.height), (28, 28), "each target is 28 x 28");
    }
    for pair in rects.windows(2) {
        assert_eq!((pair[1].x + 14) - (pair[0].x + 14), 28, "disc centres are 28 px apart");
        assert!(pair[0].x + pair[0].width as i32 <= pair[1].x, "targets do not overlap");
    }
    assert_eq!(ssd::MACOS_BTN_STEP - ssd::MACOS_BTN_DIAMETER, 16, "12 px discs with a 16 px gap");
    let cluster_right = rects[2].x + 28 - tb.x;
    assert!(cluster_right <= layout::BUTTONS_INSET as i32, "the cluster ends at {cluster_right}, inside the {} px inset", layout::BUTTONS_INSET);
    layout::set_buttons_right(false);
    let (x, _, _, _) = layout::search_field();
    assert!(x >= cluster_right + 16, "the search field at {x} clears the last target ({cluster_right}) by 16 px");
}
