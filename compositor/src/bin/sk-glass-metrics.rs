//! BL2087, BL2088, BL2089: sk-glass-metrics measures glass from captures and prints numbers (JSON), never a verdict on limits that are not
//! decided yet.
//!   sk-glass-metrics frost SHOWN.png HIDDEN.png X Y W H [RADIUS]   the panel interior against the blurred and unblurred backdrop
//!   sk-glass-metrics elevation SHOWN.png HIDDEN.png X Y W H        luma lost at 4, 12 and 32 px outside the surface edge
//!   sk-glass-metrics contrast CAPTURE.png RUNS.json                the WCAG ratio of every text run (small named ones are the gate)
//!   sk-glass-metrics live                                          the same on a headless frame of the fixed scene, per surface
//! RUNS.json: [{"surface","text","x","y","width","height","px","fg":[r,g,b],"name"}]
use sankasi_compositor::glass_metrics::*;
use sankasi_compositor::state::Rect;
use serde_json::json;

fn load(path: &str) -> Capture {
    let img = image::open(path).unwrap_or_else(|e| { eprintln!("sk-glass-metrics: {path}: {e}"); std::process::exit(2) }).to_rgba8();
    Capture::new(img.width(), img.height(), img.into_raw())
}

fn rect(a: &[String]) -> Rect {
    let n = |i: usize| a.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or_else(|| { eprintln!("sk-glass-metrics: X Y W H needed"); std::process::exit(2) });
    Rect { x: n(0) as i32, y: n(1) as i32, width: n(2) as u32, height: n(3) as u32 }
}

fn frost_json(s: &FrostScore) -> serde_json::Value {
    json!({ "corr_blurred": s.corr_blurred, "corr_unblurred": s.corr_unblurred, "interior_stddev": s.interior_stddev, "backdrop_stddev": s.backdrop_stddev })
}

fn elevation_json(s: &ElevationScore) -> serde_json::Value {
    json!({ "luma_lost_4px": s.d4, "luma_lost_12px": s.d12, "luma_lost_32px": s.d32 })
}

fn live() {
    use sankasi_compositor::state::{ClientBufferPixels, ShellSurfaceId, WindowId};
    let (w, h) = (1280u32, 720u32);
    let mut s = sankasi_compositor::scene_dump::fixture();
    let plate: Vec<u8> = (0..w * h).flat_map(|i| { let v = if (i % w / 40) % 2 == 0 { 215u8 } else { 35 }; [v, v, v, 255] }).collect();
    sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), sankasi_compositor::state::ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, "plate".into());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: w, height: h, scale: 1, pixels: plate });
    // the launcher as the real client paints it: the popover material's tint alpha from the tokens (premultiplied)
    let pr = s.shell_surfaces[&ShellSurfaceId(10)].geometry;
    let alpha = sankasi_compositor::shell::glass::material_mode_num("popover", "tint_alpha", s.windows_dark).unwrap_or(0.72);
    let a = (alpha * 255.0).round() as u32;
    let px = [(14 * a / 255) as u8, (18 * a / 255) as u8, (22 * a / 255) as u8, a as u8];
    sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(10), ClientBufferPixels { width: pr.width, height: pr.height, scale: 1, pixels: px.repeat((pr.width * pr.height) as usize) });
    let shot = |s: &sankasi_compositor::state::CompositorState| Capture::new(w, h, sankasi_compositor::shell::capture_screenshot(s).unwrap());
    let shown = shot(&s);
    let mut out = Vec::new();
    // the popover: frost against the frame without it, and its elevation
    let pop = s.shell_surfaces[&ShellSurfaceId(10)].geometry;
    s.shell_surfaces.get_mut(&ShellSurfaceId(10)).unwrap().visible = false;
    let hidden = shot(&s);
    s.shell_surfaces.get_mut(&ShellSurfaceId(10)).unwrap().visible = true;
    let radius = sankasi_compositor::shell::glass::surface_blur_radius(sankasi_compositor::state::ShellKind::Launcher, "sankasi-launcher", sankasi_compositor::shell::glass_blur_radius_for_output(&s));
    out.push(json!({ "surface": "popover sankasi-launcher", "tint_alpha": alpha, "blur_radius": radius, "frost": frost_json(&frost_score(&shown, &hidden, pop, radius, 40)), "elevation": elevation_json(&elevation_score(&shown, &hidden, pop)) }));
    for id in [1u64, 2] {
        s.windows.get_mut(&WindowId(id)).unwrap().minimized = true;
        let hidden = shot(&s);
        s.windows.get_mut(&WindowId(id)).unwrap().minimized = false;
        let f = sankasi_compositor::windows::motion::frame_of(&s.windows[&WindowId(id)]);
        out.push(json!({ "surface": format!("window {id}"), "elevation": elevation_json(&elevation_score(&shown, &hidden, f)) }));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("frost") if a.len() >= 7 => {
            let radius = a.get(7).and_then(|v| v.parse().ok()).unwrap_or(16);
            let r = rect(&a[3..]);
            println!("{}", frost_json(&frost_score(&load(&a[1]), &load(&a[2]), r, radius, 40)));
        }
        Some("elevation") if a.len() >= 7 => println!("{}", elevation_json(&elevation_score(&load(&a[1]), &load(&a[2]), rect(&a[3..])))),
        Some("contrast") if a.len() >= 3 => {
            let cap = load(&a[1]);
            let text = std::fs::read_to_string(&a[2]).unwrap_or_else(|e| { eprintln!("sk-glass-metrics: {}: {e}", a[2]); std::process::exit(2) });
            let v: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_else(|e| { eprintln!("sk-glass-metrics: runs: {e}"); std::process::exit(2) });
            let runs: Vec<TextRun> = v.iter().map(|r| {
                let n = |k: &str| r[k].as_i64().unwrap_or(0);
                let c = |i: usize| r["fg"][i].as_u64().unwrap_or(0) as u8;
                TextRun { surface: r["surface"].as_str().unwrap_or("").into(), text: r["text"].as_str().unwrap_or("").into(), rect: Rect { x: n("x") as i32, y: n("y") as i32, width: n("width") as u32, height: n("height") as u32 }, px: n("px") as u32, fg: [c(0), c(1), c(2)], name: r["name"].as_str().map(String::from) }
            }).collect();
            let res = contrast_of_runs(&cap, &runs, &Limits::provisional());
            let rows: Vec<_> = res.iter().map(|r| json!({ "surface": r.surface, "text": r.text, "px": r.px, "background": r.background, "ratio": r.ratio, "small_and_named": r.checked })).collect();
            println!("{}", serde_json::to_string_pretty(&rows).unwrap());
        }
        Some("live") => live(),
        _ => { eprintln!("usage: sk-glass-metrics frost|elevation|contrast|live (see the header of the source)"); std::process::exit(2) }
    }
}
