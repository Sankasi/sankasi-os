//! BL2052: the live material report (docs/design/fluid.md section 18). For each mapped surface: the material token it is drawn with, the
//! token's blur class, the blur radius actually applied (0 when the surface is opaque), the cost class, where the backdrop comes from and
//! any reason it is degraded. Built from the same decisions the frame paths take (`glass::is_glass`, `surface_blur_radius`, the
//! reduce-transparency switch and the glass depth cap), so a reviewer can tell whether blur exists. Served by the inspect socket.
use crate::shell::glass;
use crate::shell::material_tokens::{material, BlurClass};
use crate::state::{CompositorState, Rect, ShellKind};
use serde_json::{json, Value};

fn class_name(c: BlurClass) -> &'static str {
    match c {
        BlurClass::None => "None",
        BlurClass::Light => "Light",
        BlurClass::Medium => "Medium",
        BlurClass::Heavy => "Heavy",
    }
}

/// Why glass is not drawn: the user's Reduce transparency, or the material tier that fell to flat (which sets the same switch).
fn degradation(state: &CompositorState) -> Option<&'static str> {
    if !state.display_modes.reduced_transparency {
        None
    } else if state.material.tier == "flat" {
        Some("tier")
    } else {
        Some("accessibility")
    }
}

/// The applied glass values of material `token` for the theme (null when the surface is not drawn as glass): the tint alpha, saturation,
/// grain alpha and edge_definition alpha of design/tokens.json, which are the depth-text-glass.md section 4.1 and 3.1 values.
fn applied(token: &str, dark: bool, glass_on: bool) -> Value {
    if !glass_on {
        return Value::Null;
    }
    // rounded to six places: the f32 token values print the same in every JSON reader
    let r6 = |v: f32| (v as f64 * 1e6).round() / 1e6;
    let num = |key: &str| glass::material_mode_num(token, key, dark).map(r6);
    json!({
        "tint_alpha": num("tint_alpha"),
        "saturation": r6(glass::material_saturation(token)),
        "noise_alpha": num("noise"),
        "edge_definition_alpha": num("edge_definition"),
    })
}

/// BL9956: the report name of a central material kind.
fn solid_material_name(kind: sankasi_ui::material::SurfaceKind) -> &'static str {
    use sankasi_ui::material::SurfaceKind as K;
    match kind {
        K::Window => "material.window",
        K::Card => "material.card",
        K::Menu => "material.menu",
        K::Popover => "material.popover",
        K::Sheet => "material.sheet",
        K::Osd => "material.osd",
        K::Separator => "material.separator",
        K::Bar => "material.bar",
        K::Sidebar => "material.sidebar",
    }
}

fn row(surface: &str, id: u64, token: &str, radius: u32, backdrop: &str, reason: Option<&str>, rect: Rect) -> Value {
    let t = material(token);
    json!({
        "surface": surface,
        "id": id,
        "token": token,
        "blur_class": t.map(|t| class_name(t.blur_class())).unwrap_or("None"),
        "blur_radius_px": radius,
        "cost_class": t.map(|t| t.cost_class).unwrap_or(0),
        "backdrop_source": backdrop,
        "state": if radius > 0 { "glass" } else { "opaque" },
        "degradation_reason": reason,
        "applied": Value::Null,
        "elevation_level": 0,
        "tint_clamp": 0.0,
        "rect": { "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height },
    })
}

pub fn report(state: &CompositorState) -> Value {
    let reason = degradation(state);
    let scale = state.output.scale.max(1.0).round() as u32;
    let base = crate::shell::glass_blur_radius_for_output(state);
    let mut rows = Vec::new();
    let mut ids: Vec<_> = state.windows.keys().copied().collect();
    ids.sort_by_key(|i| i.0);
    let look = crate::shell::SsdLook::for_state(state);
    for id in ids {
        let ws = &state.windows[&id];
        if ws.minimized {
            continue;
        }
        let frosted = ws.chrome && !ws.fullscreen && look.bar_alpha < 255 && look.blur_radius > 0 && reason.is_none();
        let token = if ws.chrome { "chrome" } else { "windowBackground" };
        let radius = if frosted { look.blur_radius * scale } else { 0 };
        let why = if ws.chrome && look.bar_alpha < 255 && look.blur_radius > 0 { reason } else { None };
        let mut r = row("window", id.0, token, radius, if frosted { "frame below the title bar" } else { "none" }, why, crate::windows::motion::frame_of(ws));
        // a window's title bar is the `bar` material (its tint, saturation and grain); the window floats on e4 focused, e3 not
        r["applied"] = applied("bar", state.windows_dark, frosted);
        r["elevation_level"] = json!(if !crate::windows::motion::casts_window_shadow(ws) || state.display_modes.reduced_transparency { 0 } else if ws.focused { 4 } else { 3 });
        rows.push(r);
    }
    let mut shell: Vec<_> = state.shell_surfaces.values().filter(|s| s.visible && s.client_pixels.is_some()).collect();
    shell.sort_by_key(|s| s.id.0);
    for ss in shell {
        let token = crate::scene_dump::layer_material(ss.kind, &ss.namespace);
        // BL9956: the solid central material of a shell surface that never blurs its backdrop (a menu, a popover, a panel,
        // a toast). None when the surface still frosts (the top bar, the dock).
        let solid = (!glass::frosts(ss.kind, &ss.namespace))
            .then(|| {
                let surface = glass::solid_surface_kind(ss.kind, &ss.namespace);
                let m = sankasi_ui::material::material(surface, state.windows_dark);
                (solid_material_name(surface), json!({
                    "kind": solid_material_name(surface),
                    "body": m.body.map(|c| c as i32),
                    "hairline": m.hairline.map(|h| h.map(|c| c as i32)),
                    "hairline_alpha": m.hairline_alpha,
                    "glass": m.is_glass(),
                }))
            });
        let glassy = glass::frosts(ss.kind, &ss.namespace) && ss.kind != ShellKind::DesktopSurface && token != "windowBackground";
        let translucent = ss.client_pixels.as_ref().is_some_and(|c| glass::has_translucency(&c.pixels));
        let (radius, why) = if !glassy || !translucent {
            (0, None)
        } else if let Some(r) = reason {
            (0, Some(r))
        } else {
            (glass::surface_blur_radius(ss.kind, &ss.namespace, base) * scale, None)
        };
        let mut r = row(&format!("layer:{}", ss.namespace), ss.id.0, token, radius, if radius > 0 { "frame composed below, in z order" } else { "none" }, why, ss.geometry);
        let material = glass::material_of(ss.kind, &ss.namespace).unwrap_or(token);
        r["glass_material"] = json!(material);
        r["tint_clamp"] = json!(((glass::clamp_of(ss.id.0) as f64) * 1e6).round() / 1e6);
        r["applied"] = applied(material, state.windows_dark, radius > 0);
        r["elevation_level"] = json!(if state.display_modes.reduced_transparency { 0 } else { glass::layer_elevation_level(ss.kind, &ss.namespace) });
        // BL9956 (owner/no-glass-menus-and-bodies): a surface that never shows the blurred wallpaper is a solid
        // `sankasi_ui::material` body: the report names that material and its opaque RGB, and carries no blur, no glass
        // tint and no tint clamp.
        if let Some((name, m)) = &solid {
            r["token"] = json!("windowBackground");
            r["blur_class"] = json!("None");
            r["blur_radius_px"] = json!(0);
            r["cost_class"] = json!(1);
            r["backdrop_source"] = json!("none");
            r["state"] = json!("opaque");
            r["glass_material"] = json!(name);
            r["solid_material"] = m.clone();
            r["applied"] = Value::Null;
            r["tint_clamp"] = json!(0.0);
        }
        rows.push(r);
    }
    json!({ "tier": state.material.tier, "reduce_transparency": state.display_modes.reduced_transparency, "surfaces": rows })
}
