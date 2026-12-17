//! BL1870: the scene debugger (docs/design/fluid.md section 16 Tooling). `dump` prints the compositor's scene as JSON, one object per
//! surface in a fixed order (windows by id, then shell surfaces by id): handle generation, material, cost class, the damage rectangle
//! and the properties that are animating right now. The same state always gives the same text.
use crate::shell::material_tokens::material;
use crate::state::{CompositorState, Rect, ShellKind};
use serde_json::{json, Value};

fn rect(r: Rect) -> Value {
    json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height })
}

/// The material a shell surface is drawn with: the glass kinds by their Appendix C name, the rest an opaque background.
pub(crate) fn layer_material(kind: ShellKind, namespace: &str) -> &'static str {
    if kind == ShellKind::TopBar {
        "chrome"
    } else if crate::shell::glass::frosts(kind, namespace) {
        // BL9956: only the top bar and the dock may draw the blurred wallpaper, so only they carry a glass token.
        // Every other shell surface is a solid `sankasi_ui::material` body.
        if crate::shell::glass::bar_material(kind, namespace) { "popover" } else { "glass" }
    } else {
        "windowBackground"
    }
}

fn entry(kind: &str, id: u64, generation: u64, material_name: &str, damage: Rect, animating: Vec<&str>) -> Value {
    let cost = material(material_name).map(|m| m.cost_class).unwrap_or(0);
    json!({ "kind": kind, "id": id, "generation": generation, "material": material_name, "cost_class": cost, "damage": rect(damage), "animating": animating })
}

pub fn dump(state: &CompositorState) -> Value {
    let mut surfaces = Vec::new();
    let mut ids: Vec<_> = state.windows.keys().copied().collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        let ws = &state.windows[&id];
        let mut animating = Vec::new();
        if state.motion.active.contains_key(&id) {
            animating.push("motion");
        }
        if crate::ssd::focus_progress(ws).is_some() {
            animating.push("focus");
        }
        if crate::ssd::hover_animating(ws) {
            animating.push("hover");
        }
        if crate::ssd::press_animating(ws) {
            animating.push("press");
        }
        let generation = state.surface_handles.current(id.0).map(|h| h.generation).unwrap_or(0);
        let material_name = if ws.chrome { "chrome" } else { "windowBackground" };
        surfaces.push(entry("window", id.0, generation, material_name, crate::windows::motion::frame_of(ws), animating));
    }
    let mut shell: Vec<_> = state.shell_surfaces.values().filter(|s| s.visible).collect();
    shell.sort_by_key(|s| s.id.0);
    for ss in shell {
        surfaces.push(entry("layer", ss.id.0, 0, layer_material(ss.kind, &ss.namespace), ss.geometry, Vec::new()));
    }
    json!({ "surfaces": surfaces })
}

/// The fixed scene the tool and the golden test dump: two windows (one with a title bar, one without) and the launcher popover.
pub fn fixture() -> CompositorState {
    use crate::state::{ClientBufferPixels, OutputConfig, ShellSurfaceId, WindowId};
    let mut s = CompositorState::new(OutputConfig { name: "scene-dump".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    crate::windows::add_window(&mut s, WindowId(1), "Files".into(), Rect { x: 100, y: 120, width: 400, height: 300 }, "org.sankasi.files".into());
    crate::windows::add_window(&mut s, WindowId(2), "Notes".into(), Rect { x: 560, y: 160, width: 320, height: 240 }, "org.sankasi.notes".into());
    s.motion.active.clear();
    s.windows.get_mut(&WindowId(2)).unwrap().chrome = false;
    let pop = Rect { x: 300, y: 80, width: 500, height: 400 };
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(10), ShellKind::Launcher, pop, 50, 0, None, "sankasi-launcher".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(10), ClientBufferPixels { width: pop.width, height: pop.height, scale: 1, pixels: vec![20; (pop.width * pop.height * 4) as usize] });
    s
}
