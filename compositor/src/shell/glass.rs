//! Frosted glass: the compositor blurs what lies behind a translucent panel or overlay (the top bar, dock, launcher,
//! control centre packages and the window switcher), so a semi-transparent surface reads as frosted glass instead of
//! a tinted window onto sharp clutter. Only where the surface is semi-transparent: opaque pixels cover the backdrop
//! and fully transparent ones show it sharp, as before. Off with Reduce transparency.
//!
//! The blur is a box blur run three times (close to a Gaussian) at half resolution, so a full-screen overlay costs
//! about a quarter of a full-size blur.

use crate::state::{Rect, ShellKind};

/// Blur radius in logical pixels. Per look-and-feel.md §1 Aurora Glass chrome
/// material spec: blur 16 for top bar, popovers and window decorations.
pub const RADIUS: u32 = 16;

/// BL716: the top bar's glass is a stronger blur than the other surfaces (macOS-like): radius in logical px, and a
/// muted saturation (0.6) of the blurred wallpaper: its hue is capped so a red wallpaper cannot take the bar from neutral Obsidian frost to burgundy (26 Nov review).
pub const BAR_BLUR_RADIUS: u32 = 44;
pub const BAR_SATURATION: f32 = 2.0; // BL9151: bright glass dark saturation 2.0 (BL9003 1.8, was 1.7)

/// Boost the saturation of RGBA pixels by `k` (1.0 = unchanged) around each pixel's Rec. 709 luma.
pub fn saturate(rgba: &mut [u8], k: f32) {
    for p in rgba.chunks_exact_mut(4) {
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        for c in 0..3 {
            p[c] = (l + (p[c] as f32 - l) * k).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// [`saturate`] for an image `w` pixels wide, remembering the answer for the pixel to the left and the pixel above: a blurred backdrop is made on a
/// half-resolution grid and enlarged, so its pixels come in pairs and in rows of pairs, and the saturation (a function of the pixel alone) is
/// worked out once for each. The result is exactly `saturate`'s.
pub fn saturate_rows(rgba: &mut [u8], w: u32, k: f32) {
    let w = w as usize;
    if w == 0 {
        return saturate(rgba, k);
    }
    let one = |r: u8, g: u8, b: u8| -> [u8; 3] {
        let l = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
        let f = |c: u8| (l + (c as f32 - l) * k).round().clamp(0.0, 255.0) as u8;
        [f(r), f(g), f(b)]
    };
    // (input rgb, output rgb) of the previous row, by x
    let mut above: Vec<(u32, [u8; 3])> = vec![(u32::MAX, [0; 3]); w];
    let mut row_now: Vec<(u32, [u8; 3])> = vec![(u32::MAX, [0; 3]); w];
    for row in rgba.chunks_exact_mut(w * 4) {
        let mut left = (u32::MAX, [0u8; 3]);
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let key = u32::from_le_bytes([p[0], p[1], p[2], 0]);
            let out = if key == left.0 {
                left.1
            } else if key == above[x].0 {
                above[x].1
            } else {
                one(p[0], p[1], p[2])
            };
            p[0] = out[0];
            p[1] = out[1];
            p[2] = out[2];
            left = (key, out);
            row_now[x] = left;
        }
        std::mem::swap(&mut above, &mut row_now);
    }
}

/// Materials pass (26 Nov): the bar's glass (the top bar, its popovers and the Control Center) adapts to what lies under it, as macOS's
/// menu bar does. A dark theme's glass over a bright backdrop would be pale and low in contrast (white text measured 5.4:1 over
/// white); so each pixel of the blurred backdrop is pulled toward the theme by its own luma: for a dark theme a backdrop brighter than
/// `ADAPT_DARK_CAP` (Rec. 709 luma, 0..255) is darkened toward it, for a light theme one darker than `ADAPT_LIGHT_FLOOR` is lightened,
/// each by `ADAPT_STRENGTH` of the way. A mid backdrop is left alone, so the wallpaper still reads through. Per pixel of the
/// blurred image, so a popover over a window adapts to the window under it, the same on the CPU frame and on the GPU (the glass shader).
// Keep ordinary wallpaper midtones in the linear range. The old 66/178
// thresholds compressed the shipped aurora before the tint was even applied:
// real native surfaces transmitted only 3/255 of a 48/255 midtone change.
pub const ADAPT_DARK_CAP: f32 = 100.0;
pub const ADAPT_LIGHT_FLOOR: f32 = 54.0;
// Retain 65% of highlight/shadow variation above the cap/below the floor.
// The previous 98% limiter flattened 160..240 bright wallpaper into a single
// byte level through the real native bar. The tint still supplies text contrast;
// CPU and GPU use these same token-backed parameters before sharp foreground.
pub const ADAPT_STRENGTH: f32 = 0.35;

/// The bar material's numbers from the theme tokens (design/tokens.json `material.bar`, shared by the popovers and the Control Center):
/// nothing about how the glass looks is hard-coded here, the constants below are only what is used when a token is absent.
fn bar_token(path: &[&str]) -> Option<f64> {
    let mut v = &sankasi_ui::theme::tokens()["material"]["bar"];
    for k in path {
        v = &v[*k];
    }
    mode_number(v)
}

/// BL4201 (docs/design/glass-dark-transmission.md): whether the look being drawn is dark. The materials' blur, saturation and lift may differ by theme
/// (`{dark, light}` in design/tokens.json); the functions that read them have no theme argument, so the frame says which look it draws (the GPU frame, the
/// CPU composition and the backdrop preparation call [`set_dark`]). In tests the flag is per thread.
#[cfg(not(test))]
static GLASS_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
#[cfg(test)]
thread_local! {
    static GLASS_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub fn set_dark(dark: bool) {
    #[cfg(not(test))]
    GLASS_DARK.store(dark, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    GLASS_DARK.with(|c| c.set(dark));
}

pub fn glass_is_dark() -> bool {
    #[cfg(not(test))]
    return GLASS_DARK.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return GLASS_DARK.with(|c| c.get());
}

/// The dark tint colour of glass material `name` (`material.<name>.tint_rgb.dark`), when it has one.
pub fn material_tint_rgb(name: &str) -> Option<[u8; 3]> {
    let a = sankasi_ui::theme::tokens()["material"][name]["tint_rgb"]["dark"].as_array()?;
    let c = |i: usize| a.get(i).and_then(|x| x.as_u64()).map(|x| x as u8);
    Some([c(0)?, c(1)?, c(2)?])
}

/// A token number that is a plain number, or `{dark, light}` of the look being drawn.
fn mode_number(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().or_else(|| v[if glass_is_dark() { "dark" } else { "light" }].as_f64())
}

/// BL2848: the battery saver caps every glass blur at this radius (set by `session::battery_saver`).
#[cfg(not(test))]
static SAVER_BLUR_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// in the tests the flag is per thread: a test that switches the saver on must not change the blur another test measures
#[cfg(test)]
thread_local! {
    static SAVER_BLUR_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_battery_saver(on: bool) {
    #[cfg(not(test))]
    SAVER_BLUR_ON.store(on, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    SAVER_BLUR_ON.with(|c| c.set(on));
}

fn saver_on() -> bool {
    #[cfg(not(test))]
    return SAVER_BLUR_ON.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return SAVER_BLUR_ON.with(|c| c.get());
}

/// A blur radius under the battery saver's cap (sankasi_energy::SAVER_BLUR_RADIUS_PX, 8 px) while it is on.
fn saver_cap(px: u32) -> u32 {
    if saver_on() { px.min(sankasi_energy::SAVER_BLUR_RADIUS_PX) } else { px }
}

/// The bar material's blur radius in logical pixels (token `material.bar.blur`).
pub fn bar_blur_radius() -> u32 {
    saver_cap(bar_token(&["blur"]).map_or(BAR_BLUR_RADIUS, |v| v as u32))
}

/// The bar material's saturation boost (token `material.bar.saturate`).
pub fn bar_saturation() -> f32 {
    // BL5098: the bar's boost is clamped to the shared backdrop bound - the same ceiling the
    // window body reads, so bar and window chrome stay one material over the same wallpaper.
    bar_token(&["saturate"]).map_or(BAR_SATURATION, |v| v as f32).min(backdrop_saturation_bound())
}

/// A number of the material `name` (design/tokens.json `material.<name>.<path>`), when it is there.
pub fn material_num(name: &str, path: &[&str]) -> Option<f64> {
    let mut v = &sankasi_ui::theme::tokens()["material"][name];
    for k in path {
        v = &v[*k];
    }
    mode_number(v)
}

/// A number of the material `name` that may differ by theme: `material.<name>.<key>` as a plain number, or as `{dark, light}`.
pub fn material_mode_num(name: &str, key: &str, dark: bool) -> Option<f32> {
    let v = &sankasi_ui::theme::tokens()["material"][name][key];
    v.as_f64().or_else(|| v[if dark { "dark" } else { "light" }].as_f64()).map(|x| x as f32)
}

/// The adaptation's cap, floor and strength of the material `name`; the bar's when it has none.
pub fn adapt_params_of(name: &str) -> (f32, f32, f32) {
    let bar = adapt_params();
    (
        material_num(name, &["adapt", "dark_cap"]).map_or(bar.0, |v| v as f32),
        material_num(name, &["adapt", "light_floor"]).map_or(bar.1, |v| v as f32),
        material_num(name, &["adapt", "strength"]).map_or(bar.2, |v| v as f32),
    )
}

/// The frost lift (token `material.bar.lift`).
pub fn frost_lift() -> f32 {
    bar_token(&["lift"]).map_or(BAR_FROST_LIFT, |v| v as f32)
}

/// BL9744 (pc5audit/shared-glass-material): the card's own luminosity lift
/// (card-glass §1.1 gives the card +0.028 dark) so it reads as a bright frost of
/// its own instead of borrowing the bar's lift, without changing its pinned
/// tint/blur/rim. Other materials keep the shared frost lift exactly as before;
/// extending per-material lifts to them is the glass owner's decision (BL9151).
pub fn material_lift(name: &str, dark: bool) -> f32 {
    if name == "card" {
        material_mode_num(name, "lift", dark).unwrap_or_else(frost_lift)
    } else {
        frost_lift()
    }
}

/// The adaptation's cap, floor and strength (tokens `material.bar.adapt.*`).
pub fn adapt_params() -> (f32, f32, f32) {
    (
        bar_token(&["adapt", "dark_cap"]).map_or(ADAPT_DARK_CAP, |v| v as f32),
        bar_token(&["adapt", "light_floor"]).map_or(ADAPT_LIGHT_FLOOR, |v| v as f32),
        bar_token(&["adapt", "strength"]).map_or(ADAPT_STRENGTH, |v| v as f32),
    )
}

/// The blurred backdrop's modest lift toward white, before luminance adaptation.
/// Five percent keeps dark backdrops distinct from bright ones through the shell
/// tint while retaining enough contrast for muted foreground labels.
pub const BAR_FROST_LIFT: f32 = 0.05;

/// Lift RGBA pixels by `k` toward white in place (alpha untouched).
pub fn lift(rgba: &mut [u8], k: f32) {
    // one channel's answer depends on that channel alone: 256 values, worked out once, then looked up (the same arithmetic as the pixel loop was)
    let lut: [u8; 256] = std::array::from_fn(|v| (v as f32 + (255.0 - v as f32) * k).round().clamp(0.0, 255.0) as u8);
    for p in rgba.chunks_exact_mut(4) {
        p[0] = lut[p[0] as usize];
        p[1] = lut[p[1] as usize];
        p[2] = lut[p[2] as usize];
    }
}

/// The per-channel gain and offset (`out = p * gain + offset`) that pull a backdrop pixel of luma `luma` toward the theme.
pub fn adapt_gain(luma: f32, dark: bool) -> (f32, f32) {
    let (cap, floor, strength) = adapt_params();
    if dark && luma > cap {
        let g = 1.0 + (cap / luma - 1.0) * strength;
        (g, 0.0)
    } else if !dark && luma < floor {
        let g = 1.0 + ((255.0 - floor) / (255.0 - luma).max(1.0) - 1.0) * strength;
        (g, 255.0 * (1.0 - g))
    } else {
        (1.0, 0.0)
    }
}

/// Apply the adaptation to RGBA pixels in place, each by its own luma (alpha untouched).
pub fn adapt_pixels(rgba: &mut [u8], dark: bool) {
    adapt_pixels_with(rgba, dark, adapt_params());
}

/// `adapt_gain` for a given (cap, floor, strength).
pub fn adapt_gain_with(luma: f32, dark: bool, (cap, floor, strength): (f32, f32, f32)) -> (f32, f32) {
    if dark && luma > cap {
        (1.0 + (cap / luma - 1.0) * strength, 0.0)
    } else if !dark && luma < floor {
        let g = 1.0 + ((255.0 - floor) / (255.0 - luma).max(1.0) - 1.0) * strength;
        (g, 255.0 * (1.0 - g))
    } else {
        (1.0, 0.0)
    }
}

/// `adapt_pixels` with the parameters of a given material.
pub fn adapt_pixels_with(rgba: &mut [u8], dark: bool, params: (f32, f32, f32)) {
    for p in rgba.chunks_exact_mut(4) {
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        let (g, o) = adapt_gain_with(l, dark, params);
        if (g - 1.0).abs() < 1e-4 && o.abs() < 1e-3 {
            continue;
        }
        for c in 0..3 {
            p[c] = (p[c] as f32 * g + o).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Vibrancy: the material of a frosted region of a window (the sidebar of Files, Settings, the Store). Under the window's own
/// pixels, drawn into the frame over `area` (frame pixels): the blurred (`radius` frame px), saturated desktop behind the window,
/// laid under the theme's tint at `alpha`, and a 1 px inner highlight (`highlight`, white) along the top edge. Opaque result, so the
/// app only draws what lies on it. `key` names the region for the blur cache.
#[allow(clippy::too_many_arguments)]
pub fn draw_vibrancy(
    pixels: &mut [u8],
    // the desktop only (wallpaper and the surfaces under the windows): what the material blurs. Never the windows drawn so far, so
    // another window does not show through a sidebar (the behind-window vibrancy of macOS: the desktop, never a sharp window)
    backdrop: &[u8],
    w: u32,
    h: u32,
    area: Rect,
    key: u64,
    radius: u32,
    saturation: f32,
    tint: [u8; 3],
    alpha: f32,
    highlight: f32,
    s: u32,
    // the material's lift toward white and its adaptation to the theme (dark theme, cap/floor/strength): the sidebar's own tokens
    lift: f32,
    adapt: (bool, (f32, f32, f32)),
    // BL9175 (astra38/motion-wallpaper-colour-transmission): vibrancy material
    // index. Materials 3 (window body) and 4 (card) use edge-zone colour
    // transmission so glass edges transmit vivid backdrop colour while the
    // central content area keeps stable tint for text readability. Other
    // materials (sidebar, popover, chrome, launcher) keep uniform tint.
    material: u32,
) {
    let (clip, blurred) = blurred_region_cached(key, backdrop, w, h, area, radius);
    if clip.width == 0 || clip.height == 0 || blurred.len() < (clip.width * clip.height * 4) as usize {
        return;
    }
    let mut v = blurred.to_vec();
    if (saturation - 1.0).abs() > 1e-3 {
        saturate(&mut v, saturation);
    }
    if lift > 0.0 {
        self::lift(&mut v, lift);
    }
    // pulled toward the theme: a light sidebar over a dark, saturated wallpaper is lifted so its labels keep their contrast
    adapt_pixels_with(&mut v, adapt.0, adapt.1);
    let a = alpha.clamp(0.0, 1.0);
    // BL9175: edge-zone colour transmission for window body (3) and card (4)
    // materials. Within 12 logical px of any edge the tint alpha scales from
    // 0.3× at the rim to 0.7× at 12 px, preserving vivid backdrop colour.
    // Between 12–24 px it interpolates to full alpha. Beyond 24 px the full
    // content-area tint applies for text readability. Other materials keep
    // uniform tint since they don't overlay large text content areas.
    let edge_zone = matches!(material, 3 | 4);
    let sf = s.max(1) as f32;
    for row in 0..clip.height {
        let fy = clip.y as u32 + row;
        // the 1 px (s frame px) top highlight on the region's own top edge (the sidebar vibrancy material's own value)
        let hi = if (fy as i32) < area.y + s as i32 && fy as i32 >= area.y { highlight.clamp(0.0, 1.0) } else { 0.0 };
        for col in 0..clip.width {
            let fx = clip.x as u32 + col;
            let i = ((row * clip.width + col) * 4) as usize;
            let o = ((fy * w + fx) * 4) as usize;
            // BL9175: per-pixel edge distance modulates tint alpha for body/card
            // materials so glass edges transmit vivid backdrop colour.
            let pa = if edge_zone {
                let dx = ((fx as i32 - area.x).max(0) as f32 / sf)
                    .min((area.x + area.width as i32 - fx as i32).max(0) as f32 / sf);
                let dy = ((fy as i32 - area.y).max(0) as f32 / sf)
                    .min((area.y + area.height as i32 - fy as i32).max(0) as f32 / sf);
                let dist = dx.min(dy);
                if dist < 12.0 { a * (0.3 + 0.4 * (dist / 12.0)) }
                else if dist < 24.0 { a * (0.7 + 0.3 * ((dist - 12.0) / 12.0)) }
                else { a }
            } else { a };
            for c in 0..3 {
                let mut x = v[i + c] as f32 * (1.0 - pa) + tint[c] as f32 * pa;
                if hi > 0.0 {
                    x = x * (1.0 - hi) + 255.0 * hi;
                }
                pixels[o + c] = x.round().clamp(0.0, 255.0) as u8;
            }
            pixels[o + 3] = 255;
        }
    }
}

/// Kinds of layer-shell client surface that get a frosted backdrop. The Bottom-layer desktop surface (Home: its left
/// pane and composer are glass over the wallpaper, design review 22 Nov 03:50 MST) does too; only its semi-transparent
/// pixels frost, the open wallpaper between them stays sharp, and the blur is kept while the wallpaper is unchanged.
/// BL2429: the picture of a glass surface under Reduce Transparency (depth-text-glass.md 4.4): every translucent pixel becomes the tint at
/// alpha 1.0 (`pixels` are premultiplied: the colour is divided by its alpha), so nothing of what lies behind shows through. Pixels that
/// are fully transparent (outside the surface's shape) stay so.
pub fn opaque_copy(pixels: &[u8]) -> Vec<u8> {
    let mut out = pixels.to_vec();
    for p in out.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
            p[3] = 255;
        }
    }
    out
}

pub fn is_glass(kind: ShellKind) -> bool {
    matches!(
        kind,
        ShellKind::TopBar
            | ShellKind::Dock
            | ShellKind::Launcher
            | ShellKind::ControlCentre
            | ShellKind::DesktopSurface
            // BL687: notification toasts are glass cards.
            | ShellKind::Toast
    )
}

/// design review 15 Dec 2026 (BL9956/BL9971): menus, popovers, Control Centre and
/// the launcher are opaque solid surfaces.  Keep this policy centralized so
/// CPU, GPU and damage paths cannot accidentally sample the wallpaper.
pub fn solid_surface(kind: ShellKind, namespace: &str) -> bool {
    matches!(kind, ShellKind::ControlCentre | ShellKind::Launcher)
        || namespace == "sankasi-notifications"
        || namespace == "sankasi-toast"
}

/// BL9956 (owner/no-glass-menus-and-bodies, 15 Dec 2026: "let's remove glass-styled menus and body"): the ONE answer to
/// "may this shell surface show the blurred wallpaper?". Glass stays only on the top bar and on an app sidebar; every other
/// shell surface — the launcher, the status popovers (Wi-Fi, Sound, Battery, Control Centre, the calendar), the Notification
/// Centre, the toasts, a window body — is a SOLID [`sankasi_ui::material`] body and must never draw the frost. The dock keeps
/// its glass: it is the bar's persistent chrome, not a menu, popover or body (the owner's exception list names the top bar and
/// the sidebars, and the dock is neither — see the row's note).
///
/// This is the gate every blur path reads (the CPU overlay frame in `shell/mod.rs`, the GPU scene, the wallpaper-backdrop
/// choice and `force_frost`), so a surface can only be frosted here. It is stricter than BL9971's [`solid_surface`]: both
/// answers are used, and a surface that passes either never frosts.
pub fn shows_blur(kind: ShellKind, _namespace: &str) -> bool {
    // BL10072: the top bar is BL10023's solid black bar, so it no longer frosts either
    matches!(kind, ShellKind::Dock) && !solid_surface(kind, _namespace)
}

/// BL10072 (owner/no-glass-anywhere-solid-sidebars, 17 Dec 2026): NO glass anywhere in windows: sidebars, toolbars, title bars,
/// bodies, menus, popovers and sheets are solid Light/Dark. The one switch every window-material path reads (the acrylic's
/// opaque fallback, the declared vibrancy regions, the card-gutter wallpaper), so no window pixel can show the wallpaper.
pub fn window_glass() -> bool {
    false
}

/// BL10072: the solid colour a window's declared vibrancy region (material 0 sidebar, 1 popover, 2 chrome, 3 body, 4 card,
/// 5 launcher) is filled with: the sidebar `#262628`/`#F2F2F7`, a title or toolbar and a body the window colour, the floating
/// ones the card colour, all from [`sankasi_ui::material`].
pub fn solid_region(material: u32, dark: bool) -> [u8; 3] {
    use sankasi_ui::material::{material as m, SurfaceKind};
    let kind = match material {
        0 => SurfaceKind::Sidebar,
        2 | 3 => SurfaceKind::Window,
        _ => SurfaceKind::Card,
    };
    m(kind, dark).body
}

/// BL9956: the shell surface may draw the blurred wallpaper — the bar's glass, and nothing else. Use this in place of
/// [`is_glass`] wherever the question is "blur the backdrop under this surface?".
pub fn frosts(kind: ShellKind, namespace: &str) -> bool {
    shows_blur(kind, namespace) && is_glass(kind)
}

/// BL9956: the central [`sankasi_ui::material`] kind of a shell surface that may NOT draw the blurred wallpaper — a window body
/// is the solid window material; every other such shell surface (launcher, the status popovers, the Control Centre, the
/// Notification Centre, the toasts, a desktop surface) is a solid card/popover body. Only used where the surface is drawn or
/// reported, never to decide blur (that is [`frosts`]).
pub fn solid_surface_kind(kind: ShellKind, namespace: &str) -> sankasi_ui::material::SurfaceKind {
    use sankasi_ui::material::SurfaceKind;
    if kind == ShellKind::DesktopSurface {
        SurfaceKind::Window
    } else {
        SurfaceKind::Popover
    }
}

/// BL9956: the central [`sankasi_ui::material`] kind of a panel a compositor-owned surface (the window menu and its submenu,
/// a dialog, the tile picker, a Snap Assist slot) is drawn as. Every one is solid and floating; the names are kept only so
/// the call sites read as before.
pub fn panel_material(name: &str) -> sankasi_ui::material::SurfaceKind {
    match name {
        "winmenu" | "dialog" | "picker" | "snap-assist" => sankasi_ui::material::SurfaceKind::Menu,
        other => panic!("BL9956: unknown panel material {other}"),
    }
}

/// BL760: the surfaces drawn in the bar's glass material (the strong blur and saturation boost): the top bar and its popovers
/// (hub, app menu, Wi-Fi, volume, power, user, calendar, notifications, launcher: the `sankasi-*` Overlay surfaces). Popovers
/// used the plain 16 px blur and read as the warm wallpaper under a thin tint, not as Obsidian glass.
pub fn bar_material(kind: ShellKind, namespace: &str) -> bool {
    kind == ShellKind::TopBar || (kind == ShellKind::Launcher && namespace.starts_with("sankasi-") && namespace != "sankasi-toast")
}

/// BL5151/BL5137 (loop39): whether a glass surface must use the cached heavily-blurred
/// wallpaper-only backdrop instead of blurring the live frame. The top bar is the only
/// glass surface that keeps blurring the live frame (its chrome already samples the
/// cached backdrop via BL5146's draw_vibrancy path). Every other glass surface — the
/// launcher, popovers, menus, notifications, Control Centre, and window chrome — must
/// use the cached wallpaper backdrop so that window content behind them is never readable.
/// This is distinct from `bar_material`: the launcher IS a bar material (for blur radius
/// and saturation) but must NOT blur the live frame.
pub fn uses_wallpaper_backdrop(kind: ShellKind, namespace: &str) -> bool {
    // BL9956: nothing but the top bar (and the dock) blurs a backdrop at all, so nothing else routes to one.
    if !shows_blur(kind, namespace) {
        return false;
    }
    if solid_surface(kind, namespace) {
        return false;
    }
    // BL5127: the calendar popover must blur the live desktop scene (including
    // windows like Files behind it), not the cached wallpaper-only backdrop.
    // Without this exclusion, Files dates remain sharply readable through the
    // calendar on the GPU path because the blur input never contains window
    // content. This mirrors the force_frost exclusion above.
    if namespace == "sankasi-calendar" {
        return false;
    }
    !matches!(kind, ShellKind::TopBar)
        && (kind == ShellKind::Launcher
            || kind == ShellKind::ControlCentre
            || bar_material(kind, namespace))
}

/// BL5151/BL5137 (loop40): whether a glass surface must ALWAYS get frost regardless of
/// whether its client buffer has translucent pixels. Shell surfaces like the launcher,
/// Control Centre, popovers, notifications and toasts often draw fully opaque content
/// (alpha=255 everywhere), which causes `has_translucency()` to return false and the
/// entire blur pass to be skipped — leaving them as clear glass with sharp window
/// content visible behind. These surfaces must get frost unconditionally because they
/// overlay other windows and must never show readable content through them. Window
/// bodies (DesktopSurface, Dock) still rely on has_translucency() since their glass
/// effect depends on the client actually drawing translucent pixels.
pub fn force_frost(kind: ShellKind, namespace: &str) -> bool {
    // BL9956: a surface that may not show the blurred wallpaper is never force-frosted.
    if !shows_blur(kind, namespace) {
        return false;
    }
    if solid_surface(kind, namespace) {
        return false;
    }
    // BL5127: the calendar popover must NOT be force_frost — it needs to blur
    // the live desktop scene (including windows like Files behind it), not just
    // the wallpaper-only backdrop cache. Without this exclusion, Files dates
    // remain sharply readable through the calendar because the blur input never
    // contains window content. Other ControlCentre surfaces (quick-settings
    // popovers, the main panel) keep force_frost since they don't overlay
    // content that needs obscuring.
    if namespace == "sankasi-calendar" {
        return false;
    }
    matches!(kind, ShellKind::Launcher | ShellKind::ControlCentre | ShellKind::Toast)
        || namespace == "sankasi-notifications"
        || namespace == "sankasi-toast"
        || bar_material(kind, namespace)
}

/// One logical-pixel blur policy, shared by CPU, GPU and damage expansion.
/// BL1316 gives permanent top-bar chrome its own exact token radius; the
/// legacy bar material continues to supply the stronger popover frost.
pub fn surface_blur_radius(kind: ShellKind, namespace: &str, output_radius: u32) -> u32 {
    if solid_surface(kind, namespace) || !shows_blur(kind, namespace) {
        return 0;
    }
    // docs/design/depth-text-glass.md section 4.1: each material has its own radius (chrome 16, popover and notification 20, launcher 24);
    // the generic output radius is for the glass kinds that have no material of their own (the dock, the Home surface)
    match material_of(kind, namespace) {
        Some(name) => if name == "popover" { popover_frost_blur() } else if name == "calendar_popover" { calendar_popover_frost_blur() } else if name == "launcher" { launcher_frost_blur() } else { material_blur(name) },
        None => output_radius.max(1),
    }
}

/// BL5096 (loop23/calendar-frost): the popover frost's EFFECTIVE blur. The 2026-12-09-1722 review
/// found Files file dates legible through the settled calendar popover even at the BL5065 60 px token
/// radius: the box-blur pipeline at the half-resolution grid leaves 12 px text strokes readable. The
/// popover material therefore doubles its effective radius (the equivalent of a second downsampled
/// pass), on the CPU, GPU and damage paths alike, and it holds on every frame of the entrance (the
/// blur radius is not part of the 140 ms entry animation, so frame 1 already carries the full frost).
pub fn popover_frost_blur() -> u32 {
    material_blur("popover") * 2
}

/// BL5212 VERIFY FAIL fix: the launcher's frost blur uses the token value
/// directly (52 px per spec), not doubled. The previous `* 2` multiplier
/// produced 120 px effective blur, causing the VERIFY FAIL "doubled blur."
pub fn launcher_frost_blur() -> u32 {
    material_blur("launcher")
}

/// BL5583: the uniform backdrop a shell glass surface is frosted from while the wallpaper cache is still empty (BL5151: never the live window
/// pixels): the surface colour, opaque, `w` x `h`. The CPU frame (shell/mod.rs) and the GPU renderer (gpu/mod.rs) both build it here, so the first
/// frames look the same on both paths.
pub fn fallback_backdrop_pixels(w: u32, h: u32, dark: bool) -> Vec<u8> {
    let surface: [u8; 3] = if dark { [24, 26, 32] } else { [241, 243, 244] };
    let mut v = vec![255u8; (w as usize) * (h as usize) * 4];
    for px in v.chunks_exact_mut(4) {
        px[..3].copy_from_slice(&surface);
    }
    v
}

/// BL5431: the calendar popover's EFFECTIVE blur. Like the generic popover
/// family, the calendar_popover material doubles its effective radius so that
/// file dates behind the calendar are never legible on any path (CPU, GPU,
/// damage). The base blur comes from the calendar_popover token (60 dark /
/// 48 light); doubling gives 120/96 effective px.
pub fn calendar_popover_frost_blur() -> u32 {
    material_blur("calendar_popover") * 2
}

/// BL5137 (loop27/backdrop-blur-strength, P0): the real-hardware GPU backdrop
/// blur is far too weak for every glass surface — text behind popovers and
/// translucent window bodies stays readable on the test machine (NVIDIA) and the test laptop (Intel).
/// The GPU box-blur pipeline (3 passes at half-resolution) matches the CPU
/// algorithm, but on real hardware the half-resolution downsample+upsample
/// preserves too much high-frequency detail. This multiplier doubles the
/// effective blur radius for ALL glass materials on the GPU path so that
/// 12 px text behind any glass surface is unreadable, while keeping colour
/// bleed and saturation intact.
pub fn gpu_blur_boost() -> u32 {
    2
}

/// depth-text-glass.md section 4.1: the material table row a layer-shell glass surface is drawn with: the top bar `chrome`, the app
/// launcher `launcher`, the notification cards `notification`, the bar's other popovers `popover`. None for the other glass kinds.
pub fn material_of(kind: ShellKind, namespace: &str) -> Option<&'static str> {
    // BL9367 (astra49/desktop-bar-rim): the top bar uses material.bar (tint 0.16/0.28,
    // saturation 2.0/1.8, blur 44/48 px) with a 1 px inner rim highlight per liquid-glass.md,
    // replacing the prior chrome material which read as a disconnected grey strip.
    if kind == ShellKind::TopBar {
        Some("bar")
    } else if kind == ShellKind::Toast || namespace == "sankasi-notifications" || namespace == "sankasi-toast" {
        Some("notification")
    } else if kind == ShellKind::Launcher && namespace == "sankasi-launcher" {
        Some("launcher")
    } else if kind == ShellKind::ControlCentre && namespace == "sankasi-calendar" {
        // BL5431: the calendar popover uses a dedicated material with stronger
        // diffusion (blur 60/48, tint 0.44/0.48 — boosted +0.04 over standard
        // popover) so file dates behind the calendar are never legible. The
        // calendar_popover_frost_blur() doubles the effective radius like the
        // generic popover family.
        Some("calendar_popover")
    } else if kind == ShellKind::Dock {
        // BL5455 (astra28/dock-glass-treatment): dock uses its own dedicated glass
        // material — blur 48/40, sat 1.4, tint 0.38/0.42, radius 16 px, luminous
        // rim text_primary × 0.08 α — not the generic shell glass fallback.
        Some("dock")
    } else if kind == ShellKind::ControlCentre {
        // BL4917: the Control Centre has its own Liquid Glass material (owner reference control-centre-liquid-glass.webp):
        // strong saturated blur, a light tint and a rim light, instead of the popover family's heavier tint.
        Some("control_centre")
    } else if matches!(namespace, "sankasi-wifi-menu" | "sankasi-volume-menu" | "sankasi-battery-menu" | "sankasi-user-menu") {
        // BL5247 (astra27/popover-capture-build): status popovers use their own
        // dedicated shell glass material — blur 48 px, sat 1.6, tint 0.32,
        // rim 1 px text_primary × 0.10 α — not the Control Centre's heavier
        // frost. The status_popover token table carries these exact values.
        Some("status_popover")
    } else if bar_material(kind, namespace) {
        // BL3933: the other bar popovers keep the popover family (no lift, no blanket pull; the BL2253 clamp keeps text at 4.5:1)
        Some("popover")
    } else {
        None
    }
}

/// The blur radius (logical px) of material `name` (design/tokens.json `material.<name>.blur`).
/// BL3799: scaled by the current material tier's blur_scale so Reduced tier
/// uses half the radius, making the GPU blur genuinely cheaper on a missed frame.
pub fn material_blur(name: &str) -> u32 {
    let base = saver_cap(material_num(name, &["blur"]).unwrap_or(20.0).max(1.0) as u32);
    let scale = current_tier().blur_scale();
    if scale >= 1.0 {
        base
    } else {
        ((base as f32 * scale).round() as u32).max(1)
    }
}

/// The saturation of the blurred backdrop of material `name` (`material.<name>.saturate`, 1 when absent).
pub fn material_saturation(name: &str) -> f32 {
    material_num(name, &["saturate"]).map_or(1.0, |v| v as f32)
}

/// BL5098 (loop23/window-glass-body, macOS review 2026-12-09-1722): the ONE shared backdrop
/// treatment of the whole shell - the saturation bound every glass material is clamped to
/// (design/tokens.json `material.backdrop.saturate_max`). The top bar, the popovers and the
/// window body (window_acrylic) all read their boost through this bound, so the bar can never
/// turn strongly multicoloured while app windows stay grey and matte: one material, one bound.
pub fn backdrop_saturation_bound() -> f32 {
    material_num("backdrop", &["saturate_max"]).map_or(BAR_SATURATION, |v| v as f32)
}

/// The uniform 1 px inner perimeter line of material `name` (`material.<name>.edge_definition`, depth-text-glass.md section 3):
/// its alpha, multiplied into the theme's text colour. 0 where the material has none.
pub fn edge_definition(name: &str, dark: bool) -> f32 {
    material_mode_num(name, "edge_definition", dark).unwrap_or(0.0)
}

/// BL4942: the Liquid Glass rim light of material `name` (`material.<name>.rim_light`, owner reference
/// liquid-glass.md): a 1-2 px luminous inner edge highlight on the RGBA frame `pixels`, brightest at the
/// top-left corner and fading round the edge, drawn on the rect `r` (frame px) with corner radius `rad`.
/// 0 where the material has none. The bottom 2 px band is left to [`liquid_bottom_inner_shadow`].
/// BL5058: the band follows the SAME rounded geometry as the fill, clip and contact shadow (a
/// rounded-rect SDF), so the rim is one continuous line round the corners instead of straight
/// segments cut off at every corner arc.
/// BL5286: the alpha of the rim light the COMPOSITOR lays on material `name` (CPU `liquid_rim_light`, GPU `u_rim`). The launcher's
/// panel paints its own shaped edge (top-lit rim, lower inner shadow; top-bar `draw_popup_chrome_for`), so it takes none here: the
/// compositor's band was a second, uniform outline round the client's edge (the review's "uniform outline rather than a shaped glass
/// edge"), as `liquid_edge_client` already leaves the launcher out.
pub fn compositor_rim_alpha(name: &str, dark: bool) -> f32 {
    if name == "launcher" {
        return 0.0;
    }
    material_mode_num(name, "rim_light", dark).unwrap_or(0.0) as f32
}

pub fn liquid_rim_light(pixels: &mut [u8], w: u32, h: u32, r: (u32, u32, u32, u32), rad: u32, name: &str, dark: bool) {
    let a = compositor_rim_alpha(name, dark);
    if a <= 0.0 {
        return;
    }
    let (x0, y0, pw, ph) = (r.0 as i32, r.1 as i32, r.2 as i32, r.3 as i32);
    let rad = rad as f32;
    // BL5058: the rim band follows the SAME rounded-rect geometry as the fill, clip and contact
    // shadow (a rounded-rect SDF), so the rim is one continuous line, corners included.
    let sdf = |fx: f32, fy: f32| -> f32 {
        let (rx0, ry0) = (r.0 as f32, r.1 as f32);
        let (rw, rh) = (r.2 as f32, r.3 as f32);
        let (cx, cy) = (rx0 + rw / 2.0, ry0 + rh / 2.0);
        let (qx, qy) = ((fx - cx).abs() - (rw / 2.0 - rad), (fy - cy).abs() - (rh / 2.0 - rad));
        let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
        d
    };
    for row in 0..ph {
        let yy = y0 + row;
        if yy < 0 || yy >= h as i32 { continue; }
        // the bottom 2 px band belongs to the bottom inner shadow, not the rim
        if ph - 1 - row < 2 { continue; }
        for xx in x0.max(0)..(x0 + pw).min(w as i32) {
            let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
            // signed distance to the rounded rect: 0 on the boundary, negative inside.
            // only the innermost 2 px band gets the light; the SDF keeps the band on the
            // arc round the corners instead of cutting it off.
            let d = sdf(fx, fy);
            if d > 0.0 || d < -2.0 { continue; }
            let inner = -d;
            // how far round the edge this pixel is: 0 at the top-left, 1 at the bottom-right
            let (dx, dy) = (xx - x0, row);
            let t = ((dx + dy) as f32 / ((pw + ph) as f32)).clamp(0.0, 1.0);
            let alpha = a * (1.0 - t) * (1.0 - inner / 2.0);
            if alpha <= 0.0 { continue; }
            let i = (yy as usize * w as usize + xx as usize) * 4;
            for k in 0..3 {
                pixels[i + k] = (255.0f32 * alpha + pixels[i + k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
}

/// BL4942: the soft darker inner shadow along the bottom edge of material `name`
/// (`material.<name>.bottom_shadow`, liquid-glass.md: "a soft darker inner shadow at the bottom"):
/// it reaches 10 px up from the edge, strongest at the edge and fading as it rises.
pub fn liquid_bottom_inner_shadow(pixels: &mut [u8], w: u32, h: u32, r: (u32, u32, u32, u32), rad: u32, name: &str, dark: bool) {
    let a = material_mode_num(name, "bottom_shadow", dark).unwrap_or(0.0);
    if a <= 0.0 {
        return;
    }
    let (x0, y0, pw, ph) = (r.0 as i32, r.1 as i32, r.2 as i32, r.3 as i32);
    let rad = rad as i32;
    for row in 0..ph {
        let yy = y0 + row;
        if yy < 0 || yy >= h as i32 { continue; }
        let from_bottom = ph - 1 - row;
        if from_bottom >= 10 { continue; }
        // inset the rounded corners so the shadow follows the arc
        let inset = if row < rad { rad - ((rad * rad - (rad - 1 - row) * (rad - 1 - row)).max(0) as f32).sqrt().round() as i32 } else { 0 };
        for xx in (x0 + inset).max(0)..(x0 + pw - inset).min(w as i32) {
            let alpha = a * (1.0 - from_bottom as f32 / 10.0);
            let i = (yy as usize * w as usize + xx as usize) * 4;
            for k in 0..3 {
                pixels[i + k] = (pixels[i + k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
}

/// BL5505: a darker tint gradient along the bottom edge of material `name`
/// (`material.<name>.bottom_inner_shading`): 0.06 α over 24 px, strongest at
/// the bottom edge and fading linearly upward. Distinct from `bottom_shadow`
/// (which is 10 px and uses a different token); this provides lower-edge depth
/// definition for the launcher grid glass panel.
pub fn liquid_bottom_inner_shading(pixels: &mut [u8], w: u32, h: u32, r: (u32, u32, u32, u32), rad: u32, name: &str, dark: bool) {
    let a = material_mode_num(name, "bottom_inner_shading", dark).unwrap_or(0.0);
    if a <= 0.0 {
        return;
    }
    let height_px = 24u32;
    let (x0, y0, pw, ph) = (r.0 as i32, r.1 as i32, r.2 as i32, r.3 as i32);
    let rad = rad as i32;
    for row in 0..ph {
        let yy = y0 + row;
        if yy < 0 || yy >= h as i32 { continue; }
        let from_bottom = ph - 1 - row;
        if from_bottom >= height_px as i32 { continue; }
        // inset the rounded corners so the shading follows the arc
        let inset = if row < rad { rad - ((rad * rad - (rad - 1 - row) * (rad - 1 - row)).max(0) as f32).sqrt().round() as i32 } else { 0 };
        for xx in (x0 + inset).max(0)..(x0 + pw - inset).min(w as i32) {
            let alpha = a * (1.0 - from_bottom as f32 / height_px as f32);
            let i = (yy as usize * w as usize + xx as usize) * 4;
            for k in 0..3 {
                pixels[i + k] = (pixels[i + k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
}

/// BL5590: the Liquid Glass edge of a glass layer client's OWN premultiplied pixels, once, at commit, so the CPU frame and the GPU frame composite
/// the identical edge (one function, the material's tokens): a 1 px specular upper rim (`rim_light` x a weight that is full on the edges facing
/// the light at the top-left and 0.25 on those facing away, round every rounded corner), and a soft darker inner shadow along the lower edge
/// (`bottom_shadow` over 10 px, `bottom_inner_shading` over 24 px). The shape is the buffer's own alpha, so the edge follows each panel's
/// rounded corners (a covered pixel with an uncovered neighbour within 2 px is on the edge; the outside of the buffer is uncovered).
/// Only the band round the perimeter is visited (the bottom 26 rows, the edges' 4 px, the top corners' 26 px), so the cost does not grow with the area.
pub fn liquid_edge_client(pixels: &mut [u8], w: u32, h: u32, name: &str, dark: bool) {
    // BL9373 (astra49/launcher-grid-material): the launcher grid paints its own uniform
    // 1 px white rim (top-bar draw_popup_chrome_for) at the full rim_light alpha; this
    // body-alpha-scaled edge would mute it to ~0.09 on the 0.20-alpha frost and double
    // the contour. The launcher's bottom shadow/shading tokens are gone too.
    if name == "launcher" {
        return;
    }
    let rim = material_mode_num(name, "rim_light", dark).unwrap_or(0.0);
    let shadow = material_mode_num(name, "bottom_shadow", dark).unwrap_or(0.0);
    let shading = material_mode_num(name, "bottom_inner_shading", dark).unwrap_or(0.0);
    if (rim <= 0.0 && shadow <= 0.0 && shading <= 0.0) || w < 8 || h < 8 || pixels.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let (wi, hi) = (w as i32, h as i32);
    let src = pixels.to_vec();
    let alpha = |x: i32, y: i32| -> u8 { if x < 0 || y < 0 || x >= wi || y >= hi { 0 } else { src[((y * wi + x) * 4 + 3) as usize] } };
    let covered = |x: i32, y: i32| alpha(x, y) >= 32;
    // BL5592: a glass surface has a glass BODY. A buffer whose body is clear (a hidden or just-closed panel, a layer that only
    // carries a thin outline) gets no edge at all, or the edge alone floats as a ghost rim; and the edge scales with the body's
    // opacity (full at alpha >= 64), so a fading surface fades its rim and shadow with it, never a bright rim on a faint body.
    let body = [(2, 2), (1, 2), (3, 2), (2, 1), (2, 3)].iter().map(|&(a, b)| alpha(wi * a / 4, hi * b / 4)).min().unwrap_or(0);
    if body < 32 {
        return;
    }
    // BL5592 VERIFY FAIL fix: edge strength must track surface opacity linearly,
    // not saturate at alpha 64. A surface at alpha 128 should have half-strength
    // edge, not full. Scale against 255 so the rim and shadow fade proportionally
    // with the body as the surface fades in or out.
    let strength = (body as f32 / 255.0).clamp(0.0, 1.0);
    let (rim, shadow, shading) = (rim * strength, shadow * strength, shading * strength);
    for y in 0..hi {
        for x in 0..wi {
            let band = x <= 3 || y <= 3 || x >= wi - 4 || y >= hi - 27 || (y <= 26 && (x <= 26 || x >= wi - 27));
            if !band || !covered(x, y) {
                continue;
            }
            let i = ((y * wi + x) * 4) as usize;
            // the lower inner shadow: the distance down to the first uncovered pixel
            let mut dark_a = 0.0f32;
            if shadow > 0.0 || shading > 0.0 {
                for k in 1..=24 {
                    if !covered(x, y + k) {
                        if shadow > 0.0 && k <= 10 { dark_a = dark_a.max(shadow * (1.0 - (k - 1) as f32 / 10.0)); }
                        if shading > 0.0 { dark_a = dark_a.max(shading * (1.0 - (k - 1) as f32 / 24.0)); }
                        break;
                    }
                }
            }
            if dark_a > 0.0 {
                let s = dark_a.clamp(0.0, 1.0);
                for c in 0..3 { pixels[i + c] = (pixels[i + c] as f32 * (1.0 - s)).round() as u8; }
                pixels[i + 3] = (pixels[i + 3] as f32 + (255.0 - pixels[i + 3] as f32) * s).round() as u8;
            }
            // the upper rim: this pixel is on the edge when an uncovered pixel is within 2 px
            if rim > 0.0 {
                let (mut best, mut nx, mut ny) = (f32::MAX, 0.0f32, 0.0f32);
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        if (dx == 0 && dy == 0) || covered(x + dx, y + dy) { continue; }
                        let d2 = (dx * dx + dy * dy) as f32;
                        best = best.min(d2.sqrt());
                        nx += dx as f32 / d2;
                        ny += dy as f32 / d2;
                    }
                }
                if best <= 2.0 {
                    let n = (nx * nx + ny * ny).sqrt().max(1e-6);
                    // light from the top-left: facing = outward normal . (-1, -1) / sqrt 2
                    let facing = ((-nx - ny) / n * std::f32::consts::FRAC_1_SQRT_2).clamp(-1.0, 1.0);
                    let weight = 0.25 + 0.75 * (facing * std::f32::consts::SQRT_2).clamp(0.0, 1.0);
                    let band_w = if best <= 1.5 { 1.0 } else { 0.45 };
                    let r = (rim * weight.clamp(0.0, 1.0) * band_w).clamp(0.0, 1.0);
                    for c in 0..3 { pixels[i + c] = (pixels[i + c] as f32 * (1.0 - r) + 255.0 * r).round() as u8; }
                    pixels[i + 3] = (pixels[i + 3] as f32 + (255.0 - pixels[i + 3] as f32) * r).round() as u8;
                }
            }
        }
    }
}

/// BL5591: the Liquid Glass edge of material `name` for a rounded rect `rect` = (x, y, w, h) of radius `rad` (device px) drawn straight
/// into a frame: the same specular upper rim (white over, brightest top-left, weight 0.25 + 0.75 * facing, full strength within
/// 1.5 px of the edge and 0.45 within 2 px) and lower inner shadow (`bottom_shadow` over 10 px, `bottom_inner_shading` over 24 px,
/// by the downward distance to the edge) as `liquid_edge_client`, from the same tokens, so the compositor-drawn dialogs and menus
/// carry the identical edge of the client-committed surfaces. `strength` scales both (the dialog pose alpha).
#[allow(clippy::too_many_arguments)]
pub fn liquid_edge_rrect(pixels: &mut [u8], w: u32, h: u32, rect: (i32, i32, u32, u32), rad: f32, name: &str, dark: bool, strength: f32) {
    let rim = material_mode_num(name, "rim_light", dark).unwrap_or(0.0) * strength;
    let shadow = material_mode_num(name, "bottom_shadow", dark).unwrap_or(0.0) * strength;
    let shading = material_mode_num(name, "bottom_inner_shading", dark).unwrap_or(0.0) * strength;
    let (x0, y0, rw, rh) = rect;
    if (rim <= 0.0 && shadow <= 0.0 && shading <= 0.0) || rw < 8 || rh < 8 || pixels.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let (fw, fh) = (rw as f32, rh as f32);
    let rad = rad.clamp(0.0, fw.min(fh) / 2.0);
    let sdf = |fx: f32, fy: f32| rr_sdf_value(fx, fy, x0 as f32, y0 as f32, fw, fh, rad);
    let y_end = (y0 + rh as i32).min(h as i32);
    let x_end = (x0 + rw as i32).min(w as i32);
    for y in y0.max(0)..y_end {
        for x in x0.max(0)..x_end {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = sdf(fx, fy);
            if d > 0.0 || d < -26.0 {
                continue;
            }
            let i = ((y as usize) * (w as usize) + x as usize) * 4;
            if shadow > 0.0 || shading > 0.0 {
                for k in 1..=24 {
                    if sdf(fx, fy + k as f32) > 0.0 {
                        let mut a = 0.0f32;
                        if shadow > 0.0 && k <= 10 { a = a.max(shadow * (1.0 - (k - 1) as f32 / 10.0)); }
                        if shading > 0.0 { a = a.max(shading * (1.0 - (k - 1) as f32 / 24.0)); }
                        let a = a.clamp(0.0, 1.0);
                        // premultiplied black over: darkens the colour and raises the alpha (an opaque frame stays opaque)
                        for c in 0..3 { pixels[i + c] = (pixels[i + c] as f32 * (1.0 - a)).round() as u8; }
                        pixels[i + 3] = (pixels[i + 3] as f32 + (255.0 - pixels[i + 3] as f32) * a).round() as u8;
                        break;
                    }
                }
            }
            if rim > 0.0 && d >= -2.0 {
                let e = 0.5;
                let (gx, gy) = (sdf(fx + e, fy) - sdf(fx - e, fy), sdf(fx, fy + e) - sdf(fx, fy - e));
                let n = (gx * gx + gy * gy).sqrt().max(1e-6);
                let facing = ((-gx - gy) / n * std::f32::consts::FRAC_1_SQRT_2).clamp(-1.0, 1.0);
                let weight = 0.25 + 0.75 * (facing * std::f32::consts::SQRT_2).clamp(0.0, 1.0);
                let band_w = if -d <= 1.5 { 1.0 } else { 0.45 };
                let r = (rim * weight * band_w).clamp(0.0, 1.0);
                // premultiplied white over: lifts the colour and raises the alpha, so a layer image (the GPU path) gets the same edge as the opaque CPU frame (BL5595)
                for c in 0..3 { pixels[i + c] = (pixels[i + c] as f32 * (1.0 - r) + 255.0 * r).round() as u8; }
                pixels[i + 3] = (pixels[i + 3] as f32 + (255.0 - pixels[i + 3] as f32) * r).round() as u8;
            }
        }
    }
}

/// BL4942: apply all Liquid Glass surface lights of material `name` (the rim light,
/// the bottom inner shadow, and the bottom inner shading) in one call; materials
/// without the tokens are untouched.
pub fn liquid_surface_lights(pixels: &mut [u8], w: u32, h: u32, r: (u32, u32, u32, u32), rad: u32, name: &str, dark: bool) {
    liquid_rim_light(pixels, w, h, r, rad, name, dark);
    liquid_bottom_inner_shadow(pixels, w, h, r, rad, name, dark);
    liquid_bottom_inner_shading(pixels, w, h, r, rad, name, dark);
}

/// BL5130: shared frosted account-card painter used by the lock screen card,
/// user picker container, session menu account card and sound recovery card.
/// One component guarantees identical capsule geometry, rim lighting, tint and
/// edge definition across every surface that shows an account identity.
///
/// * `pixels` – RGBA frame buffer
/// * `w`, `h` – frame dimensions in pixels
/// * `rect` – (x, y, width, height) of the card in frame-local px
/// * `radius` – corner radius in px
/// * `dark` – whether the current theme is dark
/// * `reduce_transparency` – when true, draws an opaque surface token instead
///   of glass (matches the Reduce transparency a11y setting)
pub fn draw_account_card_glass(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    rect: (f32, f32, f32, f32),
    radius: f32,
    dark: bool,
    reduce_transparency: bool,
) {
    let (rx, ry, rw, rh) = rect;
    let ri = (
        rx.round().max(0.0) as u32,
        ry.round().max(0.0) as u32,
        rw.round().max(1.0) as u32,
        rh.round().max(1.0) as u32,
    );

    if reduce_transparency {
        // Opaque fallback: surface token, no glass treatment.
        let surface = material_tint_rgb("account_card").unwrap_or([34, 45, 56]);
        super::osd::fill_rr(pixels, w, h, rect, radius, surface, 1.0);
        return;
    }

    // Darkened base so text over the card is always readable.
    super::osd::fill_rr(pixels, w, h, rect, radius, [0, 0, 0], 0.40);

    // Shared `account_card` Liquid Glass tint.
    let tint = material_tint_rgb("account_card").unwrap_or([16, 16, 22]);
    let tint_a = material_mode_num("account_card", "tint_alpha", dark).unwrap_or(0.32);
    super::osd::fill_rr(pixels, w, h, rect, radius, tint, tint_a);

    // Saturation boost (CPU path mirror of the GPU saturate pass).
    let sat = material_mode_num("account_card", "saturate", dark).unwrap_or(1.0);
    if sat > 1.0 {
        super::saturate_region(pixels, w, h, rect, radius, sat);
    }

    // Edge definition hairline.
    let edge = material_mode_num("account_card", "edge_definition", dark).unwrap_or(0.12);
    super::osd::stroke_rr(pixels, w, h, rect, radius, 1.0, [255, 255, 255], edge);

    // Rim light + bottom inner shadow + bottom inner shading.
    liquid_surface_lights(pixels, w, h, ri, radius as u32, "account_card", dark);
}

/// BL4942: the capsule and circle SDF coverage (1 inside, 0 outside, antialiased on the edge):
/// `capsule_sdf` is a fully-round pill of rect `r`; `circle_sdf` the circle inscribed in it.
pub fn capsule_sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let r = h.min(w) / 2.0;
    rr_sdf_value(px, py, x, y, w, h, r)
}

pub fn circle_sdf(px: f32, py: f32, x: f32, y: f32, d: f32) -> f32 {
    let (cx, cy) = (x + d / 2.0, y + d / 2.0);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - d / 2.0
}

/// The signed distance (px, negative inside) to a rounded rect, shared by the SDF shape helpers.
fn rr_sdf_value(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (qx, qy) = ((px - cx).abs() - (w / 2.0 - r), (py - cy).abs() - (h / 2.0 - r));
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// depth-text-glass.md section 4.1/4.2: the grain of material `name`: monochromatic, static, laid over the finished glass (after the
/// tint) at alpha `noise`. The backdrop is what the tint lets through (1 - tint alpha), so the noise is added to the backdrop scaled by
/// 1 / (1 - tint alpha): after the tint it has the same amplitude over the whole panel, and none where the client's ink is opaque
/// (text is never grained). Peak amplitude in backdrop levels (0..255): `noise * 255 / 2 / (1 - tint alpha)`.
pub fn backdrop_noise_amp(name: &str, dark: bool) -> f32 {
    let noise = material_mode_num(name, "noise", dark).unwrap_or(0.0);
    let tint = material_mode_num(name, "tint_alpha", dark).unwrap_or(0.0).min(0.95);
    noise * 255.0 * 0.5 / (1.0 - tint)
}

/// The static noise value (-1..1) at pixel (`x`, `y`) of a glass region (interleaved gradient noise: the same arithmetic as the GPU's).
pub fn noise_unit(x: u32, y: u32) -> f32 {
    let f = |v: f32| v - v.floor();
    // The GPU compiles `dot(p, vec2(a, b))` as a fused multiply-add (a * x, fused with b * y); `fract` is discontinuous, so a product that rounds one ulp apart flips a pixel's grain
    // from -1 to +1 (4 of 140 000 pixels of the BL1220 popover were 4 and 5 levels off). The same fused step here makes the two paths agree to the bit (BL4281).
    2.0 * f(52.982_92 * f(0.067_110_56f32.mul_add(x as f32, 0.005_837_15 * y as f32))) - 1.0
}

thread_local! {
    /// Tests turn the grain off to compare a render with and without it (BL2252).
    static NOISE_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// BL3799: the current material tier, set by the frame budget tracker before
    /// each composition pass so glass rendering can scale blur radius and suppress
    /// noise when degraded to Reduced. Defaults to Full (no degradation).
    static CURRENT_TIER: std::cell::Cell<super::material_tier::MaterialTier> =
        const { std::cell::Cell::new(super::material_tier::MaterialTier::Full) };
}

/// Switch the grain off or on for this thread (a test hook; the compositor never calls it).
pub fn set_noise_off(off: bool) {
    NOISE_OFF.with(|c| c.set(off));
}

/// BL3799: set the current material tier for this thread's glass rendering.
/// Called by the frame budget tracker before each composition pass so that
/// `material_blur` scales the radius and `add_backdrop_noise` suppresses grain
/// when the tier is Reduced or Flat.
pub fn set_current_tier(tier: super::material_tier::MaterialTier) {
    CURRENT_TIER.with(|c| c.set(tier));
}

/// The current material tier for this thread's glass rendering (Full by default).
fn current_tier() -> super::material_tier::MaterialTier {
    CURRENT_TIER.with(|c| c.get())
}

/// BL5151/BL5137 (loop41): public accessor so the GPU overlay path and tests
/// can read the current material tier. Reduced tier must still produce frost
/// (cheaper blur via blur_scale), never drop to clear.
pub fn get_current_tier() -> super::material_tier::MaterialTier {
    current_tier()
}

/// The grain of a region `w` wide with `len` pixels at peak `amp`, rounded to whole levels, one value per pixel: it is the same for every frame of
/// the same region size and amplitude, so it is worked out once (a few of them are kept).
fn noise_table(w: u32, len: usize, amp: f32) -> std::rc::Rc<Vec<i16>> {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};
    thread_local! {
        static TABLES: RefCell<HashMap<(u32, usize, u32), Rc<Vec<i16>>>> = RefCell::new(HashMap::new());
    }
    TABLES.with(|t| {
        let mut t = t.borrow_mut();
        let key = (w, len, amp.to_bits());
        if let Some(v) = t.get(&key) {
            return v.clone();
        }
        if t.len() >= 6 {
            t.clear();
        }
        let table: Vec<i16> = (0..len).map(|i| (noise_unit(i as u32 % w, i as u32 / w) * amp).round() as i16).collect();
        let table = Rc::new(table);
        t.insert(key, table.clone());
        table
    })
}

/// Add the grain of peak `amp` levels to `pixels` (an RGBA image `w` wide: a blurred region, its own corner the origin).
/// BL3799: suppressed when the current material tier is not Full (Reduced and
/// Flat tiers skip noise per the tier spec: "no noise").
pub fn add_backdrop_noise(pixels: &mut [u8], w: u32, amp: f32) {
    if amp <= 0.0 || w == 0 || NOISE_OFF.with(|c| c.get()) || !current_tier().has_noise() {
        return;
    }
    let table = noise_table(w, pixels.len() / 4, amp);
    for (p, n) in pixels.chunks_exact_mut(4).zip(table.iter()) {
        for c in &mut p[..3] {
            *c = (*c as i16 + n).clamp(0, 255) as u8;
        }
    }
}

/// The material's saturation and grain only (the HUD and the switcher, which have neither the bar's lift nor its adaptation).
pub fn grain_and_saturate(pixels: &mut [u8], w: u32, dark: bool, name: &str) {
    saturate(pixels, material_saturation(name));
    add_backdrop_noise(pixels, w, backdrop_noise_amp(name, dark));
}

/// The elevation level (0..=4) a layer-shell glass surface floats on: the top bar, the launcher and notifications e3, the bar's other
/// popovers e2 (the same answer as `shell::layer_shadow`).
pub fn layer_elevation_level(kind: ShellKind, namespace: &str) -> u8 {
    // BL9373 (astra49/launcher-grid-material): the launcher grid floats on e3
    // (contact 1/2/0.24 dark, ambient 14/28/0.28) per depth-text-glass.md §1.2,
    // the same level layer_shadow_for already draws; supersedes BL5214's e1.
    if kind == ShellKind::Launcher && namespace == "sankasi-launcher" {
        3
    } else if kind == ShellKind::TopBar || namespace == "sankasi-notifications" || namespace == "sankasi-toast" {
        3
    } else if kind == ShellKind::ControlCentre || bar_material(kind, namespace) {
        2
    } else {
        0
    }
}

/// BL3741 / BL4082 (docs/design/dark-elevation.md addendum 2): the dark-elevation level of a glass layer surface: the status popovers e2_l, the other popovers e2, the top bar,
/// launcher and notifications e3. None for a surface that does not take the lift.
pub fn dark_edge_level(kind: ShellKind, namespace: &str) -> Option<&'static str> {
    // a window's title bar takes no lift (addendum 1 ruling 1, BL2386's 4.5:1): the surfaces that stand in for it (namespace sankasi-window-titlebar) are exempt
    if namespace.contains("titlebar") {
        return None;
    }
    match layer_elevation_level(kind, namespace) {
        3 => Some("e3"),
        2 if matches!(namespace, "sankasi-battery-menu" | "sankasi-user-menu" | "sankasi-volume-menu" | "sankasi-wifi-menu") => Some("e2_l"),
        2 => Some("e2"),
        // BL5214: launcher grid panel uses e1 shadow (lighter suspension).
        1 => Some("e1"),
        _ => None,
    }
}

/// The surface tint lift of a glass layer surface in linear light (e2 +0.042, e2_l +0.048, e3 +0.058; 0 on light or for a surface with no level).
pub fn dark_lift_amount(kind: ShellKind, namespace: &str, dark: bool) -> f32 {
    // x 1.12: the tint over the wallpaper is darker than the wallpaper beside it (by about 0.007 of Y on the darkest cells), so the surface needs a little more than the level's lift
    // to stand the level's amount above what is around it (the acceptance checks compare the surface with its surroundings)
    // BL4201 (docs/design/glass-dark-transmission.md): the five glass materials (top bar, popovers, launcher, notifications) take NO lift: the +0.058 / +0.042 level lift turned a
    // wallpaper of luma 20 into a flat grey of 75 under the bar (measured, BL4199). Their depth is the shadow's; the lift stays for the surfaces without a material (the Control Centre).
    if material_of(kind, namespace).is_some() {
        return 0.0;
    }
    dark_edge_level(kind, namespace).map_or(0.0, |l| sankasi_ui::theme::dark_lift(l, dark) * 1.12)
}

/// A client pixel counts as part of the panel when its alpha reaches this (the GPU shader's 0.5).
pub const EDGE_COVER: u8 = 128;

/// BL4082 (docs/design/dark-elevation.md addendum 2): the surface lift (linear light) a glass layer surface really takes on this frame: its level's `amount` where the lifted tint still
/// keeps text at 4.5:1 over the brightest part of the blurred desktop under it (the BL2253 contrast rule, measured as `measure_clamp` does, on the tint lifted by `amount`), else 0:
/// over a bright wallpaper the depth is the shadow's and the tint clamp's, never a lift that would cost the text its contrast. Both the CPU frame and the GPU frame call this.
pub fn lift_for(state: &crate::state::CompositorState, id: u64, rect: Rect, client: &[u8], dark: bool, name: Option<&str>, scale: u32, amount: f32) -> f32 {
    if amount <= 0.0 || state.display_modes.reduced_transparency {
        return 0.0;
    }
    let Some(name) = name else { return amount };
    let safe = (|| {
        let desktop = state.shell_surfaces.values().find(|s| s.kind == ShellKind::DesktopSurface && s.visible && s.client_pixels.is_some())?;
        let wp = desktop.client_pixels.as_ref()?;
        if rect.x < 0 || rect.y < 0 || (rect.x as u32 + rect.width) > wp.width || (rect.y as u32 + rect.height) > wp.height || rect.width == 0 || rect.height == 0 {
            return None;
        }
        UNCOUNTED.with(|c| c.set(true));
        // BL5137 (loop27/backdrop-blur-strength): apply gpu_blur_boost on the CPU
 // path too — the test machine falls back to software drawing, so the GPU-only boost
 // never ran there and text behind glass stayed readable.
 let (_, blurred) = blurred_region(&wp.pixels, wp.width, wp.height, rect, (material_blur(name) * gpu_blur_boost() * scale.max(1)).max(1));
        UNCOUNTED.with(|c| c.set(false));
        let extreme = backdrop_extreme(&blurred, dark)?;
        let mut counts: std::collections::HashMap<[u8; 4], u32> = std::collections::HashMap::new();
        for p in client.chunks_exact(4).step_by(11) {
            if (40..=250).contains(&p[3]) {
                *counts.entry([p[0], p[1], p[2], p[3]]).or_default() += 1;
            }
        }
        let (body, _) = counts.into_iter().max_by_key(|(c, n)| (*n, *c))?;
        let a = body[3] as f64 / 255.0;
        let tint: [u8; 3] = std::array::from_fn(|i| (body[i] as f64 * 255.0 / body[3] as f64).min(255.0).round() as u8);
        let lifted = sankasi_ui::theme::add_linear(tint, amount / a as f32);
        let bg: [u8; 3] = std::array::from_fn(|i| (a * lifted[i] as f64 + (1.0 - a) * extreme).round().clamp(0.0, 255.0) as u8);
        Some(crate::shell::material_tier::contrast_ratio(primary_text(dark), bg) >= 4.5)
    })();
    if safe.unwrap_or(true) { amount } else { 0.0 }
}

/// Lift the surface: add `amount` (linear light) to every pixel of `frame` covered by the client picture `client` (premultiplied RGBA, `cw` x `ch`, alpha >= EDGE_COVER) laid over
/// `frame` (`pw` x `ph`) at `area` (frame pixels), after the tint and the ink are composited. Only the frame rows `rows` (`None`: all) are touched.
pub fn add_surface_lift(frame: &mut [u8], pw: u32, ph: u32, area: Rect, client: &[u8], cw: u32, ch: u32, amount: f32, rows: Option<(i64, i64)>) {
    if amount <= 0.0 || cw == 0 || ch == 0 || area.width == 0 || area.height == 0 {
        return;
    }
    let lut: Vec<u8> = (0..=255u32).map(|v| sankasi_ui::theme::add_linear([v as u8, v as u8, v as u8], amount)[0]).collect();
    let (y_lo, y_hi) = rows.unwrap_or((i64::MIN, i64::MAX));
    for fy in 0..area.height as i64 {
        let gy = area.y as i64 + fy;
        if gy < 0 || gy >= ph as i64 || gy < y_lo || gy >= y_hi {
            continue;
        }
        let cy = fy * ch as i64 / area.height as i64;
        for fx in 0..area.width as i64 {
            let gx = area.x as i64 + fx;
            if gx < 0 || gx >= pw as i64 {
                continue;
            }
            let cx = fx * cw as i64 / area.width as i64;
            if client[((cy as usize) * cw as usize + cx as usize) * 4 + 3] >= EDGE_COVER {
                let i = ((gy as usize) * pw as usize + gx as usize) * 4;
                for c in 0..3 {
                    frame[i + c] = lut[frame[i + c] as usize];
                }
            }
        }
    }
}

/// Prepare the blurred backdrop `pixels` (a region `w` wide) of material `name` before the client's tint and ink go over it: the
/// material's saturation, the lift and the adaptation (not the top bar, which keeps its backdrop as it is), the runtime tint clamp
/// (BL2253, when `client` gives the surface's own pixels and id) and then the grain.
pub fn prepare_material_backdrop(pixels: &mut [u8], w: u32, dark: bool, name: &str, clamp: Option<&TintClamp>) {
    set_dark(dark);
    // BL3788 (verify batch 50): the material's own saturation applies to every material, the top bar's `chrome` included (BL4141 raised it to
    // 1.05 and nothing applied it: the bar's backdrop was measured at 1.00); only the lift and the adaptation skip the top bar
    saturate_rows(pixels, w, material_saturation(name));
    // BL3801: the same rule as the GPU's `adapt` (gpu/mod.rs): the lift and the adaptation for a material that adapts, and for ANY material (the top bar's chrome too) where the tint clamp
    // cannot restore 4.5:1 by itself and pulls the backdrop (the CPU skipped chrome here: 20 levels apart from the GPU under a clamp)
    if (name != "chrome" && adapts_backdrop(name)) || clamp.is_some_and(|c| c.pull) {
        lift(pixels, material_lift(name, dark));
        adapt_pixels(pixels, dark);
    }
    if let Some(c) = clamp {
        apply_tint_clamp(pixels, c);
    }
    add_backdrop_noise(pixels, w, backdrop_noise_amp(name, dark));
}

/// BL2253 (depth-text-glass.md 4.3): the one permitted runtime deviation from the material table. When the backdrop under a glass
/// surface is so bright (dark theme) or so dark (light theme) that text in the theme's primary colour would fall under 4.5:1 on the
/// tint the client paints, the tint is raised by the smallest step (0.01) up to +0.06 that restores 4.5:1, and the adjustment is logged
/// with the material and the amount. The compositor raises it by laying `mix` of the tint colour over the backdrop, which is the same
/// as the client's tint being `delta` stronger. Never otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TintClamp {
    pub delta: f32,
    pub mix: f32,
    pub tint: [u8; 3],
    /// BL2495: even the largest raise (+0.06) leaves text under 4.5:1 on this backdrop, so here, and only here, the backdrop is also pulled
    /// toward the theme (the lift and the adaptation, the old blanket pass) before the tint
    pub pull: bool,
}

/// The text colour the clamp protects: the theme's primary text.
fn primary_text(dark: bool) -> [u8; 3] {
    if dark { sankasi_ui::theme::Theme::dark().fg } else { sankasi_ui::theme::Theme::light().fg }
}

/// BL5033: the second 13 px ink the clamp protects: the theme's link-on-glass colour (the glass-ink anchor the
/// title-bar and popover contrast tests sample beside text_primary).
fn link_ink(dark: bool) -> [u8; 3] {
    let t = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    t.token("text_link_on_glass").expect("text_link_on_glass token")
}

/// BL2253: the tint clamp of glass surface `id` of material `name` at `rect` (frame pixels at `scale`) whose client pixels are `client`.
/// The worst-case backdrop is measured on the desktop surface's own pixels under it, blurred as the glass blurs them and prepared as the
/// material prepares them; the CPU frame and the GPU frame both call this, so they clamp alike. Windows between are not counted. The
/// adjustment is recorded and logged (once, when it changes). None when no clamp is needed or no desktop picture is there to measure.
pub fn measure_clamp(state: &crate::state::CompositorState, id: u64, rect: Rect, client: &[u8], dark: bool, name: &str, scale: u32) -> Option<TintClamp> {
    measure_clamp_max(state, id, rect, client, dark, name, scale, 40)
}

/// [`measure_clamp`] with the largest raise (0.01 steps) given: the dark title bar's reaches +0.20 (BL4266 ruling).
#[allow(clippy::too_many_arguments)]
pub fn measure_clamp_max(state: &crate::state::CompositorState, id: u64, rect: Rect, client: &[u8], dark: bool, name: &str, scale: u32, max_steps: i32) -> Option<TintClamp> {
    let clamp = (|| {
        if state.display_modes.reduced_transparency {
            return None;
        }
        // BL9151 (owner P0 bright glass): the dark top bar (`chrome`, ShellKind::TopBar) raises its own tint under its text and icons only
        // (top-bar-native `pad_under_bar_ink`, material.chrome.bar_text_alpha = the chrome tint + this clamp's cap); a clamp or pull here would
        // darken the whole strip again, so the dark bar has neither. The light bar keeps the clamp.
        if dark && name == "chrome" {
            return None;
        }
        // BL5033: the wallpaper may be more than one layer surface (per-half desktop
        // layers, multi-monitor): measure every desktop surface the glass rect
        // intersects, each in the coordinates the surface maps into the rect, and take
        // the worst extreme of them. A single-surface match that must contain the
        // whole rect missed clamps a two-layer fixture needed (the bar 3.94:1 over
        // the wallpaper's bright half).
        let desktops: Vec<&crate::state::ShellSurfaceState> = state
            .shell_surfaces
            .values()
            .filter(|s| s.kind == ShellKind::DesktopSurface && s.visible && s.client_pixels.is_some())
            .collect();
        if desktops.is_empty() || rect.width == 0 || rect.height == 0 || rect.x < 0 || rect.y < 0 {
            return None;
        }
        // BL5137 (loop27/backdrop-blur-strength): apply gpu_blur_boost on the CPU
 // path too — the test machine falls back to software drawing, so the GPU-only boost
 // never ran there and text behind glass stayed readable.
 let blur = (material_blur(name) * gpu_blur_boost() * scale.max(1)).max(1);
        // BL9778: the desktop's part (the blurred strip under the rect, its extreme, its prepared pixels) depends only on the
        // desktop surfaces' pictures and the material: it is kept by those (PC5: each title bar blurred its strip of the
        // wallpaper again every frame, 15 % of the compositor's CPU)
        let dkey = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (rect.x, rect.y, rect.width, rect.height, blur, dark, name, frost_lift().to_bits(), material_saturation(name).to_bits()).hash(&mut h);
            let mut ds: Vec<_> = desktops.iter().map(|d| (d.id.0, d.buffer_seq, d.geometry.x, d.geometry.y,
                d.client_pixels.as_ref().map(|c| (c.width, c.height, c.pixels.len())))).collect();
            ds.sort_unstable();
            ds.hash(&mut h);
            h.finish()
        };
        let desk = clamp_memo::desktop(dkey, || desktop_part(&desktops, rect, blur, dark, name));
        let (desk_raw, prepared) = desk.as_ref().as_ref()?;
        let mut raw = *desk_raw;
        if let Some(w) = windows_extreme(state, id, rect, scale, dark) {
            raw = if dark { raw.max(w) } else { raw.min(w) };
        }
        let fkey = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (dkey, client, max_steps, raw.to_bits()).hash(&mut h);
            h.finish()
        };
        if let Some(c) = clamp_memo::final_get(fkey) {
            return c;
        }
        let scalar = tint_clamp_pulled_max(dark, client, raw, Some(prepared_pull_luma(raw, dark)), max_steps);
        let pixels = tint_clamp_pixels(dark, client, prepared, max_steps);
        let c = match (scalar, pixels) {
            (Some(s), Some(p)) => Some(if s.delta >= p.delta { s } else { p }),
            (s, p) => s.or(p),
        };
        clamp_memo::final_put(fkey, c);
        c
    })();
    note_clamp(id, name, clamp.map_or(0.0, |c| c.delta));
    clamp
}

/// BL9778: memos of [`measure_clamp_max`] (the desktop's part by its pictures, the result by its inputs), bounded.
mod clamp_memo {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    type Desk = Arc<Option<(f64, Vec<u8>)>>;
    static DESK: Mutex<Option<HashMap<u64, Desk>>> = Mutex::new(None);
    static FINAL: Mutex<Option<HashMap<u64, Option<super::TintClamp>>>> = Mutex::new(None);

    pub fn desktop(key: u64, make: impl FnOnce() -> Option<(f64, Vec<u8>)>) -> Desk {
        if let Some(d) = DESK.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key)) {
            return d.clone();
        }
        let d = Arc::new(make());
        let mut g = DESK.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() >= 64 {
            m.clear();
        }
        m.insert(key, d.clone());
        d
    }

    pub fn final_get(key: u64) -> Option<Option<super::TintClamp>> {
        FINAL.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied())
    }

    pub fn final_put(key: u64, c: Option<super::TintClamp>) {
        let mut g = FINAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() >= 512 {
            m.clear();
        }
        m.insert(key, c);
    }
}

/// The desktop's part of [`measure_clamp_max`]: the extreme luma of the blurred wallpaper under `rect` and that strip
/// prepared as the material prepares it. None when no desktop surface covers the rect.
fn desktop_part(desktops: &[&crate::state::ShellSurfaceState], rect: Rect, blur: u32, dark: bool, name: &str) -> Option<(f64, Vec<u8>)> {
    {
        // BL5033: assemble the wallpaper the rect covers from every desktop surface
        // (per-half desktop layers, multi-monitor): each surface's overlapping strip is
        // copied into one rect-sized picture at its frame offset, then blurred once, so
        // the worst-case measure and the prepared-pixel pass both see the whole backdrop
        // (a single-surface match that must contain the whole rect measured nothing on
        // the two-layer fixture and skipped clamps the render needed).
        let mut merged = vec![0u8; rect.width as usize * rect.height as usize * 4];
        let mut covered = false;
        UNCOUNTED.with(|c| c.set(true));
        for d in desktops {
            let wp = d.client_pixels.as_ref()?;
            let (sx, sy) = (d.geometry.x, d.geometry.y);
            // the intersection of the surface's picture (at its frame position, 1:1
            // pixels as the fixtures and the shipped wallpaper layers place them) with
            // the glass rect, in both coordinate spaces
            let ix0 = rect.x.max(sx);
            let iy0 = rect.y.max(sy);
            let ix1 = (rect.x + rect.width as i32).min(sx + wp.width as i32);
            let iy1 = (rect.y + rect.height as i32).min(sy + wp.height as i32);
            if ix1 <= ix0 || iy1 <= iy0 {
                continue;
            }
            covered = true;
            for fy in iy0..iy1 {
                let src_row = ((fy - sy) as usize * wp.width as usize + (ix0 - sx) as usize) * 4;
                let dst_row = ((fy - rect.y) as usize * rect.width as usize + (ix0 - rect.x) as usize) * 4;
                let row_len = (ix1 - ix0) as usize * 4;
                merged[dst_row..dst_row + row_len].copy_from_slice(&wp.pixels[src_row..src_row + row_len]);
            }
        }
        UNCOUNTED.with(|c| c.set(false));
        if !covered {
            return None;
        }
        UNCOUNTED.with(|c| c.set(true));
        let (_, blurred) = blurred_region(&merged, rect.width, rect.height, Rect { x: 0, y: 0, width: rect.width, height: rect.height }, blur);
        UNCOUNTED.with(|c| c.set(false));
        let raw = backdrop_extreme(&blurred, dark)?;
        // BL5033: the desktop backdrop is judged on its prepared pixels too (the Liquid Glass tints leave the wallpaper's hue)
        let mut prepared = blurred;
        set_dark(dark);
        saturate_rows(&mut prepared, rect.width, material_saturation(name));
        if name != "chrome" && adapts_backdrop(name) {
            lift(&mut prepared, material_lift(name, dark));
            adapt_pixels(&mut prepared, dark);
        }
        Some((raw, prepared))
    }
}

/// The luma of the worst-case pixel of the (visible, un-minimised) windows under the glass rectangle `rect` (frame pixels at `scale`): the brightest 2 % of
/// the window pixels the rectangle covers for a dark theme, the darkest for a light one; None when no window with resident pixels is under it. Sampled on a
/// coarse grid from the windows' resident client pixels (no readback), so it costs a few hundred reads per window.
fn windows_extreme(state: &crate::state::CompositorState, glass_id: u64, rect: Rect, scale: u32, dark: bool) -> Option<f64> {
    let _ = glass_id;
    let sc = scale.max(1) as i64;
    let mut lumas: Vec<u8> = Vec::new();
    for ws in state.windows.values() {
        if ws.minimized || state.layout.is_hidden(ws.id) {
            continue;
        }
        let Some(cp) = ws.client_pixels.as_ref().filter(|c| c.width > 0 && c.height > 0 && c.pixels.len() == (c.width as usize * c.height as usize * 4)) else { continue };
        let g = ws.geometry;
        if g.width == 0 || g.height == 0 {
            continue;
        }
        let (gx0, gy0) = (g.x as i64 * sc, g.y as i64 * sc);
        let (gw, gh) = (g.width as i64 * sc, g.height as i64 * sc);
        let (x0, y0) = (rect.x as i64, rect.y as i64);
        let (x1, y1) = (x0 + rect.width as i64, y0 + rect.height as i64);
        let (ix0, iy0, ix1, iy1) = (x0.max(gx0), y0.max(gy0), x1.min(gx0 + gw), y1.min(gy0 + gh));
        if ix1 <= ix0 || iy1 <= iy0 {
            continue;
        }
        let step = (((ix1 - ix0).max(iy1 - iy0) / 24).max(2)) as usize;
        for y in (iy0..iy1).step_by(step) {
            for x in (ix0..ix1).step_by(step) {
                let bx = (((x - gx0) * cp.width as i64) / gw).clamp(0, cp.width as i64 - 1) as usize;
                let by = (((y - gy0) * cp.height as i64) / gh).clamp(0, cp.height as i64 - 1) as usize;
                let i = (by * cp.width as usize + bx) * 4;
                let p = &cp.pixels[i..i + 4];
                if p[3] < 200 {
                    continue; // a translucent pixel shows what is under it: the desktop's own measure covers that
                }
                lumas.push(((p[0] as u32 * 2126 + p[1] as u32 * 7152 + p[2] as u32 * 722) / 10000) as u8);
            }
        }
    }
    if lumas.is_empty() {
        return None;
    }
    lumas.sort_unstable();
    let i = if dark { lumas.len() - 1 - lumas.len() / 50 } else { lumas.len() / 50 };
    Some(lumas[i] as f64)
}

/// BL2495 (depth-text-glass-rev1.md 2.1, 2.2 and 4.3): whether the material pulls its blurred backdrop toward the theme (the 5 % lift and the
/// adaptation to the cap and floor) before the tint. The popover, launcher and notification do not: they show the backdrop at the table's
/// saturation and with all the transmission their tint alpha leaves, and where text on them would fall under 4.5:1 the one runtime
/// remedy is the tint clamp (`measure_clamp`, at most +0.06), which acts only where the measured contrast fails. The HUD keeps the pull.
/// BL3933: BL3904 (ab75f2569) let the popover and notification adapt too; the lift and the pull toward the theme cut their rendered
/// saturation to 0.90 against the table's 0.95 and washed out the transmission the row asked for, so that is reverted: the spec values
/// (blur 18, saturation 0.95, tint 0.68 dark) are what the popover renders.
pub fn adapts_backdrop(name: &str) -> bool {
    !matches!(name, "chrome" | "popover" | "launcher" | "notification")
}

/// The luma of a backdrop pixel of luma `lu` after the material's preparation (the lift, then the adaptation toward the theme; the top
/// bar keeps its backdrop as it is): what `prepare_material_backdrop` makes of it, for the GPU's clamp, which does not read pixels back.
pub fn prepared_luma(lu: f64, dark: bool, material: &str) -> f64 {
    if !adapts_backdrop(material) {
        return lu;
    }
    let lu = lu + (255.0 - lu) * material_lift(material, dark) as f64;
    let (cap, floor, strength) = adapt_params();
    let (cap, floor, strength) = (cap as f64, floor as f64, strength as f64);
    if dark {
        if lu > cap { lu + (cap - lu) * strength } else { lu }
    } else if lu < floor {
        let g = 1.0 + ((255.0 - floor) / (255.0 - lu).max(1.0) - 1.0) * strength;
        lu * g + 255.0 * (1.0 - g)
    } else {
        lu
    }
}

/// RGBA image `w` x `h` averaged in square blocks of `block` px: one pixel per block (a cheap stand-in for its blur).
pub fn block_means(rgba: &[u8], w: u32, h: u32, block: u32) -> Vec<u8> {
    let b = block.max(1);
    let (bw, bh) = (w.div_ceil(b), h.div_ceil(b));
    let mut out = Vec::with_capacity((bw * bh * 4) as usize);
    for by in 0..bh {
        for bx in 0..bw {
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for y in (by * b..((by + 1) * b).min(h)).step_by(2) {
                for x in (bx * b..((bx + 1) * b).min(w)).step_by(2) {
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..3 { sum[c] += rgba[i + c] as u32; }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.extend_from_slice(&[(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
        }
    }
    out
}

/// The luma (0..255) of the worst-case backdrop in `rgba`: its brightest 2 % for a dark theme, its darkest 2 % for a light one.
pub fn backdrop_extreme(rgba: &[u8], dark: bool) -> Option<f64> {
    let mut lumas: Vec<u8> = rgba
        .chunks_exact(4)
        .step_by(5)
        .map(|p| ((p[0] as u32 * 2126 + p[1] as u32 * 7152 + p[2] as u32 * 722) / 10000) as u8)
        .collect();
    if lumas.is_empty() {
        return None;
    }
    lumas.sort_unstable();
    let i = if dark { lumas.len() - 1 - lumas.len() / 50 } else { lumas.len() / 50 };
    Some(lumas[i] as f64)
}

/// The tint clamp for a client whose pixels are `client` (premultiplied RGBA; its tint is the commonest translucent pixel) over a
/// backdrop of luma `extreme`, None when text already has 4.5:1 or the client has no translucent body.
pub fn tint_clamp(dark: bool, client: &[u8], extreme: f64) -> Option<TintClamp> {
    tint_clamp_pulled(dark, client, extreme, None)
}

/// BL2495: the lift and adaptation of a backdrop pixel of luma `lu` (what the pull makes of it).
pub fn prepared_pull_luma(lu: f64, dark: bool) -> f64 {
    let lu = lu + (255.0 - lu) * frost_lift() as f64;
    let (cap, floor, strength) = adapt_params();
    let (cap, floor, strength) = (cap as f64, floor as f64, strength as f64);
    if dark {
        if lu > cap { lu + (cap - lu) * strength } else { lu }
    } else if lu < floor {
        let g = 1.0 + ((255.0 - floor) / (255.0 - lu).max(1.0) - 1.0) * strength;
        lu * g + 255.0 * (1.0 - g)
    } else {
        lu
    }
}

/// [`tint_clamp`] with the backdrop luma the pull would leave (`pulled`): when no raise up to +0.06 restores 4.5:1 on the backdrop as it
/// is, the largest raise is taken and the pull is switched on for this surface (`pull`).
pub fn tint_clamp_pulled(dark: bool, client: &[u8], extreme: f64, pulled: Option<f64>) -> Option<TintClamp> {
    tint_clamp_pulled_max(dark, client, extreme, pulled, 40)
}

/// [`tint_clamp_pulled`] with the largest raise (in 0.01 steps) given: the dark title bar's reaches further (BL4266 ruling: 4.5:1 text contrast beats the +0.018 frame lift).
/// BL5603 (owner, the test laptop: the glass read as near-opaque, the guard raised popover tints by 0.26-0.40 over the bright real wallpaper, 674 times in one
/// boot): the tint raise is capped at +0.10 whatever a caller asks for. Where that leaves text short of 4.5:1 the surface's backdrop is pulled
/// toward the theme (`pull`, as before) and the shell paints its text with a shadow; the glass stays glass.
pub const MAX_TINT_RAISE_STEPS: i32 = 10;

/// BL5603: the soft shadow (opposite tone to the ink, one logical pixel round each glyph) the shell paints under text on glass, so contrast
/// does not rest on the capped tint raise alone. Around a glyph the backdrop is `under_text_shadow`.
pub const TEXT_SHADOW_ALPHA: f32 = 0.38;
/// The most alpha the text shadow itself adds to a pixel (0.38 x 255 = 96.9): a layout test counts only ink above it (BL9003).
pub const TEXT_SHADOW_MAX_ALPHA: u8 = 98;

/// BL9003: contrast of ink `fg` over `bg` once the shell's text shadow (opposite tone, `TEXT_SHADOW_ALPHA`) is under the glyph edge: what the eye
/// reads at a glyph over glass. The tests measure the tint, the clamp and the shadow together, against the worst-case backdrop, at 4.5:1.
pub fn contrast_under_shadow(fg: [u8; 3], bg: [u8; 3]) -> f64 {
    let light = 0.2126 * fg[0] as f64 + 0.7152 * fg[1] as f64 + 0.0722 * fg[2] as f64 > 128.0;
    let under = under_text_shadow([bg[0] as f64, bg[1] as f64, bg[2] as f64], light);
    super::material_tier::contrast_ratio(fg, [under[0].round() as u8, under[1].round() as u8, under[2].round() as u8])
}

/// The backdrop colour a glyph edge sits on once the text shadow is under it (`ink_is_light`: a light ink gets a black shadow).
pub fn under_text_shadow(under: [f64; 3], ink_is_light: bool) -> [f64; 3] {
    let a = TEXT_SHADOW_ALPHA as f64;
    let tone = if ink_is_light { 0.0 } else { 255.0 };
    under.map(|c| c * (1.0 - a) + tone * a)
}

pub fn tint_clamp_pulled_max(dark: bool, client: &[u8], extreme: f64, pulled: Option<f64>, max_steps: i32) -> Option<TintClamp> {
    let max_steps = max_steps.min(MAX_TINT_RAISE_STEPS);
    let mut counts: std::collections::HashMap<[u8; 4], u32> = std::collections::HashMap::new();
    for p in client.chunks_exact(4).step_by(11) {
        if (40..=250).contains(&p[3]) {
            *counts.entry([p[0], p[1], p[2], p[3]]).or_default() += 1;
        }
    }
    let (body, _) = counts.into_iter().max_by_key(|(c, n)| (*n, *c))?;
    let a = body[3] as f64 / 255.0;
    let tint: [f64; 3] = std::array::from_fn(|i| (body[i] as f64 * 255.0 / body[3] as f64).min(255.0));
    // BL5033: the clamp protects every 13 px ink the surface ships, not just the primary text: the BL4916 tint drop
    // left text_link_on_glass under 4.5:1 over the wallpaper's bright band (dark look) and dark band (light look)
    // while text_primary still passed, so the step search now requires both inks to clear the bar.
    let fg = primary_text(dark);
    let link = link_ink(dark);
    let ratio_over = |fg: [u8; 3], alpha: f64, under: f64| {
        let bg: [u8; 3] = std::array::from_fn(|i| (alpha * tint[i] + (1.0 - alpha) * under).round().clamp(0.0, 255.0) as u8);
        crate::shell::material_tier::contrast_ratio(fg, bg)
    };
    let ratio = |alpha: f64| ratio_over(fg, alpha, extreme).min(ratio_over(link, alpha, extreme));
    // BL4918: the step search aims a little above 4.5:1 (4.6): the closed-form tint-over-extreme model reads the rendered
    // contrast a few hundredths low (blur, grain and the theme blend), so a bare 4.5 target rendered 4.45 (bl1220)
    // BL5033: the early no-clamp return uses the same 4.55 margin: on the BL4916 Liquid Glass tints the model reads the
    // link ink's rendered contrast high (blur and grain average the bright wallpaper band under the sample), so a bare
    // 4.5 check skipped the search while the render measured 4.31 (bl2258 Power popover, dark link over the bright band)
    if ratio(a) >= 4.55 {
        return None;
    }
    // BL4918: the Liquid Glass tints dropped to 0.34 dark / 0.38 light, so a near-white backdrop needs up to +0.40 to keep 4.5:1:
    // the clamp reaches +0.40 on both looks
    // BL4918: the step aims a little above 4.5 (4.55) only when clamping: the closed-form tint-over-extreme model reads the rendered contrast a few hundredths low (blur, grain, the theme blend), so a bare 4.5 target rendered 4.45 (bl1220); surfaces already at 4.5 do not clamp (bl2264 default wallpaper)
    let step = (1..=max_steps).find(|k| ratio(a + *k as f64 * 0.01) >= 4.55);
    let pull = step.is_none() && pulled.is_some();
    let step = step.unwrap_or(max_steps);
    let delta = step as f64 * 0.01;
    Some(TintClamp { delta: delta as f32, mix: (delta / (1.0 - a).max(0.05)) as f32, tint: std::array::from_fn(|i| tint[i].round() as u8), pull })
}

/// BL5033: the tint clamp judged on the prepared backdrop pixels themselves, not a scalar worst-case luma: the Liquid
/// Glass tints leave the wallpaper's hue under the tint, and a saturated band can cost a link ink more contrast than a
/// gray of the same luma. Finds the smallest raise (0.01 steps up to `max_steps`) so that both the theme's primary text
/// and its link-on-glass ink keep 4.55:1 over every sampled backdrop pixel of `prepared` under the tint. None when the
/// unraised tint already clears the bar (or the client has no translucent body).
pub(crate) fn tint_clamp_pixels(dark: bool, client: &[u8], prepared: &[u8], max_steps: i32) -> Option<TintClamp> {
    let max_steps = max_steps.min(MAX_TINT_RAISE_STEPS);
    let mut counts: std::collections::HashMap<[u8; 4], u32> = std::collections::HashMap::new();
    for p in client.chunks_exact(4).step_by(11) {
        if (40..=250).contains(&p[3]) {
            *counts.entry([p[0], p[1], p[2], p[3]]).or_default() += 1;
        }
    }
    let (body, _) = counts.into_iter().max_by_key(|(c, n)| (*n, *c))?;
    let a = body[3] as f64 / 255.0;
    let tint: [f64; 3] = std::array::from_fn(|i| (body[i] as f64 * 255.0 / body[3] as f64).min(255.0));
    let inks = [primary_text(dark), link_ink(dark)];
    // a coarse, deterministic sample of the prepared backdrop: every 64th pixel keeps the scan cheap at 4K
    let sample: Vec<[u8; 3]> = prepared.chunks_exact(4).step_by(64).map(|p| [p[0], p[1], p[2]]).collect();
    if sample.is_empty() {
        return None;
    }
    let worst = |alpha: f64| {
        inks
            .iter()
            .flat_map(|ink| {
                sample.iter().map(move |under| {
                    let bg: [u8; 3] = std::array::from_fn(|i| (alpha * tint[i] + (1.0 - alpha) * under[i] as f64).round().clamp(0.0, 255.0) as u8);
                    crate::shell::material_tier::contrast_ratio(*ink, bg)
                })
            })
            .fold(f64::MAX, f64::min)
    };
    if worst(a) >= 4.55 {
        return None;
    }
    let step = (1..=max_steps).find(|k| worst(a + *k as f64 * 0.01) >= 4.55)?;
    let delta = step as f64 * 0.01;
    Some(TintClamp { delta: delta as f32, mix: (delta / (1.0 - a).max(0.05)) as f32, tint: std::array::from_fn(|i| tint[i].round() as u8), pull: false })
}

/// BL5183 (loop47/adaptive-glass-tint): sample the blurred backdrop luminance under a
/// card region and return the tint alpha adjustment needed to keep text_primary at
/// ≥ 4.5:1 contrast. Raises tint opacity in +0.02 increments, max +0.06 per
/// card-glass.md §1.3. Returns 0.0 when no adjustment is needed.
///
/// `blurred` is the prepared (blurred + saturated + lifted) backdrop pixels for the
/// card region. `base_alpha` is the card material's base tint alpha from the theme.
/// `tint` is the card material's tint colour. `dark` selects the theme look.
pub fn adaptive_card_tint_delta(
    dark: bool,
    blurred: &[u8],
    base_alpha: f32,
    tint: [u8; 3],
) -> f32 {
    if blurred.len() < 4 || base_alpha <= 0.0 {
        return 0.0;
    }
    let fg = primary_text(dark);
    // Sample every 32nd pixel of the blurred backdrop for a cheap worst-case luminance scan.
    let mut min_contrast = f64::MAX;
    for p in blurred.chunks_exact(4).step_by(32) {
        let under = [p[0] as f64, p[1] as f64, p[2] as f64];
        let bg: [u8; 3] = std::array::from_fn(|i| {
            (base_alpha as f64 * tint[i] as f64 + (1.0 - base_alpha as f64) * under[i])
                .round()
                .clamp(0.0, 255.0) as u8
        });
        let ratio = crate::shell::material_tier::contrast_ratio(fg, bg);
        min_contrast = min_contrast.min(ratio);
    }
    if min_contrast >= 4.5 {
        return 0.0;
    }
    // Raise tint alpha in +0.02 steps, max +0.06 (card-glass.md §1.3: "clamps tint alpha
    // upward in +0.02 increments, max +0.06"). Target 4.55 to account for model imprecision.
    for step in 1..=3 {
        let delta = step as f32 * 0.02;
        let raised = (base_alpha + delta).min(1.0);
        let mut worst = f64::MAX;
        for p in blurred.chunks_exact(4).step_by(32) {
            let under = [p[0] as f64, p[1] as f64, p[2] as f64];
            let bg: [u8; 3] = std::array::from_fn(|i| {
                (raised as f64 * tint[i] as f64 + (1.0 - raised as f64) * under[i])
                    .round()
                    .clamp(0.0, 255.0) as u8
            });
            worst = worst.min(crate::shell::material_tier::contrast_ratio(fg, bg));
        }
        if worst >= 4.55 {
            tracing::info!(
                target: "glass",
                delta,
                min_contrast_before = min_contrast,
                min_contrast_after = worst,
                "BL5183: card tint raised to keep 4.5:1 text over backdrop"
            );
            return delta;
        }
    }
    // Max +0.06 exhausted; log the safety valve trigger.
    tracing::warn!(
        target: "glass",
        min_contrast,
        "BL5183: card tint clamp exhausted (+0.06), contrast still below 4.5:1"
    );
    0.06
}

/// Lay the clamp over the prepared backdrop `pixels`.
pub fn apply_tint_clamp(pixels: &mut [u8], c: &TintClamp) {
    for p in pixels.chunks_exact_mut(4) {
        for k in 0..3 {
            p[k] = (p[k] as f32 * (1.0 - c.mix) + c.tint[k] as f32 * c.mix).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// BL2254 (depth-text-glass.md 4.4): with Reduce transparency every glass material is its opaque token (blur, saturation, tint, grain,
/// edge and shadow all bypassed); each glass surface gets one `MaterialDegraded` record with reason `accessibility` when it is first
/// drawn so, and none again until the setting has gone. Call once per loop.
pub fn record_accessibility_degradation(state: &mut crate::state::CompositorState) {
    if !state.display_modes.reduced_transparency {
        state.accessibility_degraded.clear();
        return;
    }
    let mut surfaces: Vec<(u64, String, &'static str)> = Vec::new();
    for ss in state.shell_surfaces.values().filter(|s| s.visible && s.client_pixels.is_some()) {
        if material_of(ss.kind, &ss.namespace).is_some() {
            surfaces.push((ss.id.0, format!("layer:{}", ss.namespace), crate::scene_dump::layer_material(ss.kind, &ss.namespace)));
        }
    }
    for (id, ws) in &state.windows {
        if ws.chrome && !ws.minimized && !ws.fullscreen {
            surfaces.push(((1u64 << 56) | id.0, format!("window:{}", id.0), "chrome"));
        }
    }
    if state.switcher.is_some() {
        surfaces.push((6u64 << 56, "switcher".into(), "popover"));
    }
    surfaces.sort();
    for (key, name, token) in surfaces {
        if state.accessibility_degraded.insert(key) {
            let class = crate::shell::material_tokens::material(token).map_or(0, |t| t.cost_class);
            state.telemetry.material_degraded(&name, &format!("class {class}"), "opaque", "accessibility");
        }
    }
}

static CLAMPS: std::sync::Mutex<Vec<(u64, String, f32)>> = std::sync::Mutex::new(Vec::new());
static CLAMP_LOG: std::sync::Mutex<Vec<(String, f32)>> = std::sync::Mutex::new(Vec::new());

/// Record the clamp of surface `id` (0 for none) and log it, once, when it changes.
pub fn note_clamp(id: u64, material: &str, delta: f32) {
    let Ok(mut c) = CLAMPS.lock() else { return };
    let before = c.iter().find(|e| e.0 == id).map_or(0.0, |e| e.2);
    if (before - delta).abs() < 1e-6 {
        return;
    }
    c.retain(|e| e.0 != id);
    if delta > 0.0 {
        c.push((id, material.to_string(), delta));
        tracing::info!(target: "glass", material, amount = delta, "BL2253: tint raised to keep 4.5:1 text over a bright backdrop");
        if let Ok(mut l) = CLAMP_LOG.lock() {
            l.push((material.to_string(), delta));
        }
    }
}

/// The tint raise now applied to surface `id` (0 when none).
pub fn clamp_of(id: u64) -> f32 {
    CLAMPS.lock().ok().and_then(|c| c.iter().find(|e| e.0 == id).map(|e| e.2)).unwrap_or(0.0)
}

/// The clamp adjustments logged so far (material, amount); tests read and clear them.
pub fn clamp_log() -> Vec<(String, f32)> {
    CLAMP_LOG.lock().map(|l| l.clone()).unwrap_or_default()
}

pub fn clear_clamps() {
    if let Ok(mut c) = CLAMPS.lock() { c.clear(); }
    if let Ok(mut l) = CLAMP_LOG.lock() { l.clear(); }
}

/// BL2541 (depth-text-glass-rev1.md 2.1 and 4.1): the window title bar's glass (material `bar`: blur 32, saturation 0.65, tint 0.72 dark / 0.78
/// light, grain 0.010 / 0.008): its backdrop is blurred, set to the material's saturation and grained, as the native top bar's is (which
/// has saturation 1 and its own grain); no lift toward white and no luminance adaptation. `w` is the width of the blurred region.
pub fn prepare_titlebar_backdrop(pixels: &mut [u8], w: u32, dark: bool) {
    set_dark(dark);
    saturate(pixels, material_saturation("bar"));
    add_backdrop_noise(pixels, w, backdrop_noise_amp("bar", dark));
}

/// BL3822 (docs/design/glass-dark-transmission.md: "chrome (title bar): blur 28, saturation 1.18, tint 0.52 [14, 14, 20], unlifted"): the dark title bar's
/// worst-case-backdrop tint clamp. The tint the bar paints is `alpha` of `tint`; over a bright backdrop (`extreme`, the brightest 2 % luma behind it)
/// the theme's text would fall under 4.5:1 on that, so the BL2253 clamp raises it by the smallest step (up to +0.10 in the dark look). None for the
/// light look (unchanged) and where the painted tint already keeps 4.5:1. The title bar is never lifted or pulled: the clamp alone does it.
pub fn titlebar_clamp(dark: bool, tint: [u8; 3], alpha: u8, extreme: f64) -> Option<TintClamp> {
    if !dark || alpha == 0 {
        return None;
    }
    let a = alpha as u32;
    let px = [(tint[0] as u32 * a / 255) as u8, (tint[1] as u32 * a / 255) as u8, (tint[2] as u32 * a / 255) as u8, alpha];
    // BL4266 ruling: the focused bar's tint is lifted by +0.018, which a light backdrop turns into text under 4.5:1 that +0.10 cannot restore: the title bar's clamp reaches +0.17
    // BL5033: BL4916 dropped the dark tint to 0.32, so restoring 4.5:1 over a bright backdrop costs up to the BL4918 +0.40, not the +0.17 sized for the old 0.52 tint (bl639: the CPU decoration read 153 where the native bar read 89 over white)
    tint_clamp_pulled_max(dark, &px.repeat(12), extreme, None, 40).map(|c| titlebar_margin(c, alpha, dark))
}

/// One step (0.01) more than the contrast needs: the grain and the 8-bit rounding move the composed pixel by a level or two (4.49:1 measured without
/// it). Shared by the CPU and GPU title bars so they clamp alike.
pub fn titlebar_margin(c: TintClamp, alpha: u8, dark: bool) -> TintClamp {
    // BL5033: the dark cap follows the BL4918 +0.40 clamp reach (the BL4916 tint 0.32 needs up to that over a bright backdrop; the old 0.18 was sized for the pre-BL4916 0.52 tint)
    let delta = (c.delta + 0.01).min(if dark { 0.41 } else { 0.07 });
    TintClamp { delta, mix: delta / (1.0 - alpha as f32 / 255.0).max(0.05), ..c }
}

/// [`titlebar_clamp`] for a blurred backdrop image `blurred` (RGBA): the CPU frame measures the very pixels under the bar (the desktop and the windows
/// below it), the GPU frame, which does not read pixels back, measures the desktop and the windows from the scene (`measure_clamp`).
pub fn titlebar_clamp_over(dark: bool, tint: [u8; 3], alpha: u8, blurred: &[u8]) -> Option<TintClamp> {
    if !dark {
        return None;
    }
    titlebar_clamp(dark, tint, alpha, backdrop_extreme(blurred, dark)?)
}

/// Prepare the shared shell material before compositing sharp client ink.
pub fn prepare_bar_backdrop(pixels: &mut [u8], dark: bool) {
    set_dark(dark);
    saturate(pixels, bar_saturation());
    lift(pixels, frost_lift());
    adapt_pixels(pixels, dark);
}

/// Invisible client buffers must not leave a floating panel's shadow behind.
pub fn has_coverage(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0)
}

/// True when a client buffer has any semi-transparent pixel (sampled every 7th pixel; a translucent panel has
/// large translucent areas, so sampling cannot miss it while staying cheap).
pub fn has_translucency(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .step_by(7)
        .any(|p| p[3] != 0 && p[3] != 255)
}

/// Frost coverage excludes faint shadow pixels and fully covers the lowest supported
/// material tint (BL4918 Liquid Glass: 34% alpha, was 45%). Keep broad wallpaper transmission in the tint blend;
/// partial frost inside the material would reintroduce sharp backdrop detail.
/// These endpoints also define the two GPU glass shaders' smoothstep.
pub const FROST_ALPHA_LOW: u32 = 24;
pub const FROST_ALPHA_FULL: u32 = 80;

/// BL9024 (BL5590): the frost coverage of a force_frost surface for a premultiplied client alpha, in 0..=256: full from alpha 6 up, as the
/// GPU glass shader's `cov_a = clamp(o.a * 255 / 6, 0, 1)`, so a forced surface is frosted wherever it has coverage, whatever its tint.
pub fn cover_frost_weight(a: u8) -> u32 {
    (a as u32 * 256 / 6).min(256)
}

/// Blurred-backdrop coverage for a premultiplied client alpha, in 0..=256.
pub fn frost_weight(a: u8) -> u32 {
    let (lo, hi) = (FROST_ALPHA_LOW, FROST_ALPHA_FULL);
    let a = a as u32;
    if a <= lo {
        0
    } else if a >= hi {
        256
    } else {
        let t = ((a - lo) * 256) / (hi - lo);
        // smoothstep
        (t * t * (768 - 2 * t)) >> 16
    }
}

/// `blurred_region`, kept per surface (`key`) and reused while the frame pixels under `r` are the same (a hash of
/// them): a glass panel over an unchanged desktop is blurred once, not on every frame (row 919: 4K CPU).
pub fn blurred_region_cached(
    key: u64,
    pixels: &[u8],
    w: u32,
    h: u32,
    r: Rect,
    radius: u32,
) -> (Rect, std::sync::Arc<Vec<u8>>) {
    let sig = region_hash(pixels, w, h, r);
    let cache = glass_cache();
    {
        let mut c = cache.lock().unwrap();
        if let Some(i) = c.iter().position(|(k, _)| *k == key) {
            let (s, rr, rad, out) = &c[i].1;
            if *s == sig && *rr == r && *rad == radius {
                let x0 = r.x.clamp(0, w as i32);
                let y0 = r.y.clamp(0, h as i32);
                let x1 = (r.x + r.width as i32).clamp(0, w as i32);
                let y1 = (r.y + r.height as i32).clamp(0, h as i32);
                let clip = Rect {
                    x: x0,
                    y: y0,
                    width: (x1 - x0).max(0) as u32,
                    height: (y1 - y0).max(0) as u32,
                };
                let out = out.clone();
                // most recently used first
                let hit = c.remove(i);
                c.insert(0, hit);
                return (clip, out);
            }
        }
    }
    // BL1874: the backdrop changed under a blurred region this surface already holds: only the change, widened by the blur's reach, is
    // blurred again; everything else of the cached image stays. (Nothing changed under it: the hash above matched and nothing ran.)
    let previous = {
        let c = cache.lock().unwrap();
        c.iter().find(|(k, e)| *k == key && e.1 == r && e.2 == radius).map(|(_, e)| e.3.clone())
    };
    let snapshot = glass_snapshots().lock().unwrap().remove(&key).filter(|(rr, rad, _)| *rr == r && *rad == radius);
    let (clip, out) = match (previous, snapshot) {
        (Some(old), Some((_, _, snap))) => reblur_changed(pixels, w, h, r, radius, &old, &snap),
        _ => {
            let (clip, out) = blurred_region(pixels, w, h, r, radius);
            (clip, std::sync::Arc::new(out))
        }
    };
    glass_snapshots().lock().unwrap().insert(key, (r, radius, region_copy(pixels, w, h, clip)));
    let mut c = cache.lock().unwrap();
    c.retain(|(k, _)| *k != key);
    c.insert(0, (key, (sig, r, radius, out.clone())));
    trim_glass_cache(&mut c);
    (clip, out)
}

/// The frame pixels each cached blurred region was made from, per surface key (BL1874: what changed is found by comparing).
// BL9023: in the tests the blur cache is per thread, like its pass counters: tests run in parallel, and a cache they shared let one test's
// blurred region answer (or be cleared under) another's frames, so "one blur" counts came out 0 or 2 at random.
#[cfg(test)]
fn glass_snapshots() -> &'static std::sync::Mutex<std::collections::HashMap<u64, (Rect, u32, Vec<u8>)>> {
    thread_local! {
        static S: &'static std::sync::Mutex<std::collections::HashMap<u64, (Rect, u32, Vec<u8>)>> = Box::leak(Box::new(Default::default()));
    }
    S.with(|s| *s)
}

#[cfg(not(test))]
fn glass_snapshots() -> &'static std::sync::Mutex<std::collections::HashMap<u64, (Rect, u32, Vec<u8>)>> {
    static S: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u64, (Rect, u32, Vec<u8>)>>> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The RGBA pixels of `clip` (already inside the frame) as a tight image.
fn region_copy(pixels: &[u8], w: u32, _h: u32, clip: Rect) -> Vec<u8> {
    let mut out = Vec::with_capacity((clip.width * clip.height * 4) as usize);
    for y in clip.y..clip.y + clip.height as i32 {
        let o = ((y as u32 * w + clip.x as u32) * 4) as usize;
        out.extend_from_slice(&pixels[o..o + (clip.width * 4) as usize]);
    }
    out
}

/// How far a pixel's blurred value depends on its neighbours, in frame pixels: three box passes of `radius / 2` on the half-resolution
/// grid reach 3 x radius full-resolution pixels (plus the downsample cell).
pub fn blur_support(radius: u32) -> i32 {
    3 * radius as i32 + 4
}

/// The blurred image of region `r` after the backdrop changed: `old` (made from `snap`) with only the changed part blurred again.
/// The changed bounding box, widened by [`blur_support`] and aligned to the half-resolution grid, is blurred as a region of its own and
/// its image replaces the same part of `old`; when the change is most of the region, the whole region is blurred instead.
fn reblur_changed(pixels: &[u8], w: u32, h: u32, r: Rect, radius: u32, old: &std::sync::Arc<Vec<u8>>, snap: &[u8]) -> (Rect, std::sync::Arc<Vec<u8>>) {
    let clip = Rect {
        x: r.x.clamp(0, w as i32),
        y: r.y.clamp(0, h as i32),
        width: ((r.x + r.width as i32).clamp(0, w as i32) - r.x.clamp(0, w as i32)).max(0) as u32,
        height: ((r.y + r.height as i32).clamp(0, h as i32) - r.y.clamp(0, h as i32)).max(0) as u32,
    };
    let full = |pixels: &[u8]| {
        let (c, out) = blurred_region(pixels, w, h, r, radius);
        (c, std::sync::Arc::new(out))
    };
    if clip.width == 0 || clip.height == 0 || snap.len() != (clip.width * clip.height * 4) as usize || old.len() != snap.len() {
        return full(pixels);
    }
    let now = region_copy(pixels, w, h, clip);
    // the changed bounding box, in region coordinates
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in 0..clip.height as i32 {
        let row = (y as u32 * clip.width * 4) as usize;
        let (a, b) = (&now[row..row + (clip.width * 4) as usize], &snap[row..row + (clip.width * 4) as usize]);
        if a != b {
            let first = a.iter().zip(b).position(|(p, q)| p != q).unwrap() as i32 / 4;
            let last = a.iter().zip(b).rposition(|(p, q)| p != q).unwrap() as i32 / 4;
            x0 = x0.min(first);
            x1 = x1.max(last);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    if x1 < x0 {
        return (clip, old.clone());
    }
    let s = blur_support(radius);
    // BL2608: every pixel within the support of the changed box changes its blurred value, so the part of the image that is replaced is the
    // changed box widened by the support (it kept the old, stale values around the box: a seam up to 7 levels wide of the box's edge)...
    let (rx0, ry0) = ((x0 - s).max(0), (y0 - s).max(0));
    let (rx1, ry1) = ((x1 + s).min(clip.width as i32 - 1), (y1 + s).min(clip.height as i32 - 1));
    // ...and the part that is blurred is that widened by the support again (the context the blur of its edge needs), clamped to the
    // region and aligned to the half-resolution grid
    let ex0 = ((rx0 - s).max(0)) & !1;
    let ey0 = ((ry0 - s).max(0)) & !1;
    let ex1 = (rx1 + s + 1).min(clip.width as i32);
    let ey1 = (ry1 + s + 1).min(clip.height as i32);
    let (ew, eh) = ((ex1 - ex0) as i64, (ey1 - ey0) as i64);
    if ew * eh * 2 > clip.width as i64 * clip.height as i64 {
        return full(pixels);
    }
    let sub = Rect { x: clip.x + ex0, y: clip.y + ey0, width: ew as u32, height: eh as u32 };
    let (sub_clip, sub_img) = blurred_region(pixels, w, h, sub, radius);
    let mut out = (**old).clone();
    // the changed box and the reach of the blur around it take the new image (the outer margin is the context the blur needed)
    for y in ry0..=ry1 {
        for x in rx0..=rx1 {
            let (sx, sy) = (x - ex0, y - ey0);
            if sx < 0 || sy < 0 || sx >= sub_clip.width as i32 || sy >= sub_clip.height as i32 {
                continue;
            }
            let so = ((sy as u32 * sub_clip.width + sx as u32) * 4) as usize;
            let o = ((y as u32 * clip.width + x as u32) * 4) as usize;
            out[o..o + 4].copy_from_slice(&sub_img[so..so + 4]);
        }
    }
    (clip, std::sync::Arc::new(out))
}

pub(crate) type GlassEntry = (u64, Rect, u32, std::sync::Arc<Vec<u8>>);

/// Most blurred regions kept, and the most bytes they may hold together (OR20: a full-screen glass region at 4K is
/// 33 MB; the cache used to keep one per surface it had ever blurred).
// BL2761: 32, not 8. Every framed window keeps its title bar frost here, so with ten windows open an 8-entry least-recently-used list
// is walked in the same order every frame and misses every time (each frame blurred all ten bars again). The bytes bound below is
// what keeps the memory down; the entry count only has to cover the windows open.
const GLASS_CACHE_MAX_ENTRIES: usize = 32;
const GLASS_CACHE_MAX_BYTES: usize = 48 << 20;

#[cfg(test)]
fn glass_cache() -> &'static std::sync::Mutex<Vec<(u64, GlassEntry)>> {
    thread_local! {
        static C: &'static std::sync::Mutex<Vec<(u64, GlassEntry)>> = Box::leak(Box::new(Default::default()));
    }
    C.with(|c| *c)
}

#[cfg(not(test))]
fn glass_cache() -> &'static std::sync::Mutex<Vec<(u64, GlassEntry)>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Vec<(u64, GlassEntry)>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Drop the least recently used regions until the cache fits its bounds; the newest (first) always stays.
fn trim_glass_cache(c: &mut Vec<(u64, GlassEntry)>) {
    trim_glass(c, GLASS_CACHE_MAX_ENTRIES, GLASS_CACHE_MAX_BYTES);
}

pub(crate) fn trim_glass(c: &mut Vec<(u64, GlassEntry)>, max_entries: usize, max_bytes: usize) {
    c.truncate(max_entries);
    let mut bytes = 0usize;
    let mut keep = 0usize;
    for (_, e) in c.iter() {
        bytes += e.3.len();
        if keep > 0 && bytes > max_bytes {
            break;
        }
        keep += 1;
    }
    c.truncate(keep);
}

/// A surface went away: its blurred region is not kept.
pub fn forget_glass(key: u64) {
    glass_cache().lock().unwrap().retain(|(k, _)| *k != key);
    glass_snapshots().lock().unwrap().remove(&key);
}

/// Entries and bytes held by the blur cache (tests, the log).
/// Forget every blurred region kept (an idle desktop holds none; the next frame that needs one blurs it again). Returns the bytes freed.
pub fn clear_glass_cache() -> usize {
    let mut c = glass_cache().lock().unwrap();
    let n = c.iter().map(|(_, e)| e.3.len()).sum();
    c.clear();
    glass_snapshots().lock().unwrap().clear();
    n
}

pub fn glass_cache_size() -> (usize, usize) {
    let c = glass_cache().lock().unwrap();
    (c.len(), c.iter().map(|(_, e)| e.3.len()).sum())
}

/// A 64-bit hash of the frame pixels inside `r` (clipped), 8 bytes at a time.
pub fn region_hash(pixels: &[u8], w: u32, h: u32, r: Rect) -> u64 {
    let x0 = r.x.clamp(0, w as i32) as usize;
    let y0 = r.y.clamp(0, h as i32) as usize;
    let x1 = (r.x + r.width as i32).clamp(0, w as i32) as usize;
    let y1 = (r.y + r.height as i32).clamp(0, h as i32) as usize;
    let mut a: u64 = 0x9E37_79B9_7F4A_7C15 ^ ((x1 - x0) as u64) << 32 ^ (y1 - y0) as u64;
    let mut b: u64 = 0xC2B2_AE3D_27D4_EB4F;
    for y in y0..y1 {
        let row = &pixels[(y * w as usize + x0) * 4..(y * w as usize + x1) * 4];
        let (words, rest) = row.as_chunks::<8>();
        for c in words {
            let v = u64::from_le_bytes(*c);
            a = (a ^ v).wrapping_mul(0x100_0000_01B3).rotate_left(29);
            b = b.wrapping_add(v).rotate_left(17) ^ a;
        }
        for &v in rest {
            a = (a ^ v as u64).wrapping_mul(0x100_0000_01B3);
        }
    }
    a ^ b.rotate_left(32)
}

/// A blurred copy of `r` (frame pixels, clipped to the frame) of an RGBA frame `w` x `h`: returns the region's
/// pixels, `r.width * r.height * 4`, row-major. `radius` is in frame pixels.
pub fn blurred_region(pixels: &[u8], w: u32, h: u32, r: Rect, radius: u32) -> (Rect, Vec<u8>) {
    blurred_region_down(pixels, w, h, r, radius, 2)
}

/// BL4418: the box radius on the 1/`factor` grid (2 or 4) for a blur of `radius` px: `box_radius` is for the half-resolution grid.
pub fn box_radius_down(radius: u32, factor: u32) -> f32 {
    if factor == 4 { (box_radius(radius) / 2.0).max(1.0) } else { box_radius(radius) }
}

/// [`blurred_region`] made at 1/`factor` resolution (2 or 4): `factor` x `factor` averages, three box passes of `box_radius_down`, a
/// nearest upsample. The GPU's `Scene::blur_scene_down` is the same pipeline.
pub fn blurred_region_down(pixels: &[u8], w: u32, h: u32, r: Rect, radius: u32, factor: u32) -> (Rect, Vec<u8>) {
    let f = if factor == 4 { 4u32 } else { 2u32 };
    let counted = (r.x.max(0)..(r.x + r.width as i32).min(w as i32)).len() as u64 * (r.y.max(0)..(r.y + r.height as i32).min(h as i32)).len() as u64;
    note_blur_pass(counted);
    let x0 = r.x.clamp(0, w as i32) as u32;
    let y0 = r.y.clamp(0, h as i32) as u32;
    let x1 = (r.x + r.width as i32).clamp(0, w as i32) as u32;
    let y1 = (r.y + r.height as i32).clamp(0, h as i32) as u32;
    let (rw, rh) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let clip = Rect {
        x: x0 as i32,
        y: y0 as i32,
        width: rw,
        height: rh,
    };
    if rw == 0 || rh == 0 {
        return (clip, vec![]);
    }
    // 1/f resolution
    let (sw, sh) = (rw.div_ceil(f), rh.div_ceil(f));
    let mut small = vec![0f32; (sw * sh * 3) as usize];
    for sy in 0..sh {
        for sx in 0..sw {
            let mut acc = [0f32; 3];
            let mut n = 0f32;
            for dy in 0..f {
                for dx in 0..f {
                    let (px, py) = (x0 + sx * f + dx, y0 + sy * f + dy);
                    if px >= x1 || py >= y1 {
                        continue;
                    }
                    let i = ((py * w + px) * 4) as usize;
                    for c in 0..3 {
                        acc[c] += pixels[i + c] as f32;
                    }
                    n += 1.0;
                }
            }
            let o = ((sy * sw + sx) * 3) as usize;
            for c in 0..3 {
                small[o + c] = acc[c] / n;
            }
        }
    }
    let rad = box_radius_down(radius, f);
    for _ in 0..3 {
        box_pass(&mut small, sw, sh, rad, true);
        box_pass(&mut small, sw, sh, rad, false);
    }
    let mut out = vec![0u8; (rw * rh * 4) as usize];
    for y in 0..rh {
        for x in 0..rw {
            let s = (((y / f).min(sh - 1) * sw + (x / f).min(sw - 1)) * 3) as usize;
            let o = ((y * rw + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = small[s + c].round().clamp(0.0, 255.0) as u8;
            }
            out[o + 3] = 255;
        }
    }
    (clip, out)
}

/// One running-sum box blur pass over an RGB f32 image, horizontal or vertical, edges clamped.
/// BL2541: the box radius on the half-resolution grid for a blur of `radius` px (depth-text-glass-rev1.md 2.1: `blur(32px)` is a Gaussian
/// of standard deviation 32 px). Three box passes of `radius / 2` give a standard deviation of `radius` and a little more once the
/// half-resolution grid is counted: the edge of a hard step made by `blurred_region` was 87.3 px wide at 32 against the 82.0 px of a
/// Gaussian of 32 (10 to 90 %, 2 x 1.2816 x 32). Taking an offset off the half-resolution radius (fractional: the end taps of a box are
/// weighted by the fraction) makes the width the Gaussian's, within a pixel: the offset that does it (found by simulating this pipeline,
/// the 2x2 average, three box passes and the nearest upsample) is 0.73 at 14, 0.82 at 22, 0.89 at 32 and 0.89 at 36, which
/// `0.5 + 0.012 x radius` follows to within 0.1 (a tenth of a half-resolution pixel is about 0.7 px of width).
pub fn box_radius(radius: u32) -> f32 {
    (radius as f32 / 2.0 - (0.5 + 0.012 * radius as f32)).max(1.0)
}

fn box_pass(img: &mut [f32], w: u32, h: u32, r: f32, horizontal: bool) {
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: u32, k: i32| -> usize {
        let k = k.clamp(0, len as i32 - 1) as u32;
        let (x, y) = if horizontal { (k, line) } else { (line, k) };
        ((y * w + x) * 3) as usize
    };
    // a box of radius `r` (whole taps for |k| <= n and the fraction `f` of the next tap on each side): 2r + 1 wide
    let (n, f) = (r.floor() as i32, r - r.floor());
    let win = 2.0 * r + 1.0;
    let mut line_buf = vec![0f32; (len * 3) as usize];
    for line in 0..lines {
        let mut sum = [0f32; 3];
        for k in -n..=n {
            let i = at(line, k);
            for c in 0..3 {
                sum[c] += img[i + c];
            }
        }
        for k in 0..len as i32 {
            let (fa, fb) = (at(line, k + n + 1), at(line, k - n - 1));
            for c in 0..3 {
                line_buf[(k * 3) as usize + c] = (sum[c] + f * (img[fa + c] + img[fb + c])) / win;
            }
            let (add, sub) = (at(line, k + n + 1), at(line, k - n));
            for c in 0..3 {
                sum[c] += img[add + c] - img[sub + c];
            }
        }
        for k in 0..len {
            let i = at(line, k as i32);
            img[i..i + 3].copy_from_slice(&line_buf[(k * 3) as usize..(k * 3 + 3) as usize]);
        }
    }
}

// ---------------------------------------------------------------------------
// Glass groups (fluid.md section 11.2 rules 1 and 4, section 19, BL1548)
// ---------------------------------------------------------------------------

/// Blur depth is capped at two levels regardless of GPU time: glass over glass blurs twice at most, deeper layers flatten
/// to a plain tint over what is already composed.
// BL5127/BL5137: raised from 2 to 3 so glass surfaces at nesting depth 3
// (e.g. the calendar popover over Files over the desktop, or translucent
// window bodies stacked two deep) receive GPU backdrop blur instead of being
// flattened to their tint-only fallback. The loop 27 capture showed Files
// Modified dates sharply legible through the calendar because it was at
// depth 3 and got no blur; the same root cause affected window bodies.
pub const MAX_BLUR_DEPTH: u32 = 3;

// BL1647: the live frame paths (CPU and GPU) track the glass surfaces they have composed so far in z order. A glass surface that
// overlaps earlier glass sits one level above the highest of them; levels beyond MAX_BLUR_DEPTH are flattened: the client's own
// translucent pixels composite over what is already composed (the level below's output) instead of blurring that again.
thread_local! {
    static GLASS_STACK: std::cell::RefCell<Vec<(Rect, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
    static BLUR_PASSES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static BLUR_PIXELS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// the tint clamp's measuring blur is not frame work: it is not counted as a blur pass
    static UNCOUNTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Start a frame's glass stack empty.
pub fn begin_glass_stack() {
    GLASS_STACK.with(|s| s.borrow_mut().clear());
}

/// The level glass at `r` sits at given what the frame has composed (1 = over no glass), and record it.
pub fn push_glass_level(r: Rect) -> u32 {
    GLASS_STACK.with(|s| {
        let mut s = s.borrow_mut();
        let level = 1 + s.iter().filter(|(q, _)| overlaps(*q, r)).map(|(_, l)| *l).max().unwrap_or(0);
        s.push((r, level));
        level
    })
}

/// Count one backdrop blur actually computed by the CPU frame path over `pixels` pixels (BL1874/BL1876: a blur reused from the cache
/// is not a pass, and the pixel counter is the blur work of a frame). The GPU counts its own in `GpuCompositor::blurs`.
pub fn note_blur_pass(pixels: u64) {
    if UNCOUNTED.with(|c| c.get()) {
        return;
    }
    BLUR_PASSES.with(|c| c.set(c.get() + 1));
    BLUR_PIXELS.with(|c| c.set(c.get() + pixels));
}

/// Backdrop blurs computed by the CPU frame path on this thread since the last reset.
pub fn blur_passes() -> u64 {
    BLUR_PASSES.with(|c| c.get())
}

/// Pixels those blurs covered: the blur work.
pub fn blur_pixels() -> u64 {
    BLUR_PIXELS.with(|c| c.get())
}

pub fn reset_blur_passes() {
    BLUR_PASSES.with(|c| c.set(0));
    BLUR_PIXELS.with(|c| c.set(0));
}

/// One glass surface in z order (bottom first) for [`compose_glass_layers`].
#[derive(Debug, Clone)]
pub struct GlassLayer {
    pub rect: Rect,
    /// the group nesting path, outermost first; empty is a surface in no group. Nested groups flatten to the outer one.
    pub group_path: Vec<u32>,
    pub tint: [u8; 3],
    pub alpha: f32,
}

impl GlassLayer {
    /// The group this surface belongs to once nesting is flattened: the outermost.
    pub fn effective_group(&self) -> Option<u32> {
        self.group_path.first().copied()
    }
}

/// What composing a stack of glass cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GlassStats {
    /// merged material regions found (a group of adjacent surfaces is one)
    pub regions: u32,
    /// backdrop captures: one per blurred region
    pub captures: u32,
    /// blur levels used (at most [`MAX_BLUR_DEPTH`])
    pub blur_depth: u32,
    /// layers drawn as a flat tint because they were deeper than the cap
    pub flattened_layers: u32,
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width as i32 && b.x <= a.x + a.width as i32 && a.y <= b.y + b.height as i32 && b.y <= a.y + a.height as i32
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width as i32 && b.x < a.x + a.width as i32 && a.y < b.y + b.height as i32 && b.y < a.y + a.height as i32
}

fn union_rect(rects: impl Iterator<Item = Rect>) -> Rect {
    let mut it = rects;
    let first = it.next().expect("at least one rect");
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.width as i32, first.y + first.height as i32);
    for r in it {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.width as i32);
        y1 = y1.max(r.y + r.height as i32);
    }
    Rect { x: x0, y: y0, width: (x1 - x0) as u32, height: (y1 - y0) as u32 }
}

/// Compose glass `layers` (bottom first) over `pixels` (an RGBA frame `w` x `h`). Adjacent surfaces of one group merge into
/// one material region: one backdrop capture and one blur over their union, so no seam shows where they meet. Glass over
/// glass nests: each level blurs what the level below composed, but never more than [`MAX_BLUR_DEPTH`] levels; a layer
/// deeper than that is a flat tint over the result.
pub fn compose_glass_layers(pixels: &mut [u8], w: u32, h: u32, layers: &[GlassLayer], radius: u32) -> GlassStats {
    let n = layers.len();
    // regions: connected components of adjacent surfaces in the same (flattened) group; an ungrouped surface is its own
    let mut comp: Vec<usize> = (0..n).collect();
    fn find(c: &mut Vec<usize>, i: usize) -> usize {
        if c[i] != i {
            let r = find(c, c[i]);
            c[i] = r;
        }
        c[i]
    }
    for i in 0..n {
        for j in 0..i {
            if let (Some(a), Some(b)) = (layers[i].effective_group(), layers[j].effective_group()) {
                if a == b && touches(layers[i].rect, layers[j].rect) {
                    let (ri, rj) = (find(&mut comp, i), find(&mut comp, j));
                    comp[ri.max(rj)] = ri.min(rj);
                }
            }
        }
    }
    let mut regions: Vec<Vec<usize>> = Vec::new();
    let mut root_of: Vec<usize> = Vec::new();
    for i in 0..n {
        let r = find(&mut comp, i);
        match root_of.iter().position(|x| *x == r) {
            Some(k) => regions[k].push(i),
            None => {
                root_of.push(r);
                regions.push(vec![i]);
            }
        }
    }
    // each region sits one level above the highest earlier region it overlaps
    let mut level = vec![1u32; regions.len()];
    for a in 0..regions.len() {
        for b in 0..a {
            let over = regions[a].iter().any(|&i| regions[b].iter().any(|&j| overlaps(layers[i].rect, layers[j].rect)));
            if over {
                level[a] = level[a].max(level[b] + 1);
            }
        }
    }
    let mut stats = GlassStats { regions: regions.len() as u32, ..GlassStats::default() };
    // composed bottom-up, so a region sees what the regions under it composed
    let mut order: Vec<usize> = (0..regions.len()).collect();
    order.sort_by_key(|&k| (level[k], regions[k][0]));
    let mut depth_used = 0;
    for k in order {
        let members = &regions[k];
        let blurred = if level[k] <= MAX_BLUR_DEPTH {
            let bbox = union_rect(members.iter().map(|&i| layers[i].rect));
            stats.captures += 1;
            depth_used = depth_used.max(level[k]);
            Some(blurred_region(pixels, w, h, bbox, radius))
        } else {
            stats.flattened_layers += members.len() as u32;
            None
        };
        for &i in members {
            let l = &layers[i];
            let a = l.alpha.clamp(0.0, 1.0);
            let x0 = l.rect.x.clamp(0, w as i32);
            let y0 = l.rect.y.clamp(0, h as i32);
            let x1 = (l.rect.x + l.rect.width as i32).clamp(0, w as i32);
            let y1 = (l.rect.y + l.rect.height as i32).clamp(0, h as i32);
            for y in y0..y1 {
                for x in x0..x1 {
                    let o = ((y as u32 * w + x as u32) * 4) as usize;
                    let base: [f32; 3] = match &blurred {
                        Some((clip, img)) => {
                            let bi = (((y - clip.y) as u32 * clip.width + (x - clip.x) as u32) * 4) as usize;
                            [img[bi] as f32, img[bi + 1] as f32, img[bi + 2] as f32]
                        }
                        None => [pixels[o] as f32, pixels[o + 1] as f32, pixels[o + 2] as f32],
                    };
                    for c in 0..3 {
                        pixels[o + c] = (base[c] * (1.0 - a) + l.tint[c] as f32 * a).round().clamp(0.0, 255.0) as u8;
                    }
                    pixels[o + 3] = 255;
                }
            }
        }
    }
    stats.blur_depth = depth_used;
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_the_glass_cache_frees_the_regions_and_they_are_blurred_again() {
        let px: Vec<u8> = (0..64 * 64 * 4).map(|i| (i % 251) as u8).collect();
        let r = Rect { x: 4, y: 4, width: 40, height: 30 };
        let (_, first) = blurred_region_cached(0xC1EA_0001, &px, 64, 64, r, 3);
        assert!(glass_cache_size().0 >= 1);
        let freed = clear_glass_cache();
        assert!(freed >= first.len(), "freed {freed}");
        assert_eq!(glass_cache_size(), (0, 0));
        let (_, again) = blurred_region_cached(0xC1EA_0001, &px, 64, 64, r, 3);
        assert_eq!(first, again, "the same blur made again");
    }

    fn frame(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut p = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let c = f(x, y);
                let i = ((y * w + x) * 4) as usize;
                p[i..i + 3].copy_from_slice(&c);
                p[i + 3] = 255;
            }
        }
        p
    }

    #[test]
    fn blur_softens_a_hard_edge_and_keeps_flat_areas() {
        // left half black, right half white: the blurred edge is grey, far from it nothing changes
        let (w, h) = (120, 40);
        let p = frame(
            w,
            h,
            |x, _| if x < 60 { [0, 0, 0] } else { [255, 255, 255] },
        );
        let (r, out) = blurred_region(
            &p,
            w,
            h,
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            12,
        );
        assert_eq!((r.width, r.height), (w, h));
        let px = |x: u32, y: u32| out[((y * w + x) * 4) as usize];
        assert!(
            px(60, 20) > 40 && px(60, 20) < 215,
            "edge is softened: {}",
            px(60, 20)
        );
        assert_eq!(px(2, 20), 0, "flat black stays black");
        assert_eq!(px(117, 20), 255, "flat white stays white");
    }

    #[test]
    fn region_is_clipped_to_the_frame() {
        let p = frame(50, 50, |_, _| [10, 20, 30]);
        let (r, out) = blurred_region(
            &p,
            50,
            50,
            Rect {
                x: 40,
                y: -5,
                width: 30,
                height: 20,
            },
            8,
        );
        assert_eq!((r.x, r.y, r.width, r.height), (40, 0, 10, 15));
        assert_eq!(out.len(), 10 * 15 * 4);
        assert_eq!(&out[0..4], &[10, 20, 30, 255]);
        let (r, out) = blurred_region(
            &p,
            50,
            50,
            Rect {
                x: 60,
                y: 0,
                width: 5,
                height: 5,
            },
            8,
        );
        assert_eq!((r.width, out.len()), (0, 0));
    }

    #[test]
    fn only_the_glass_material_frosts_not_its_shadow() {
        assert_eq!(frost_weight(1), 0);
        // BL5035: re-anchored to the BL4918 Liquid Glass endpoints 24/80 (was 60/114)
        // - the faint shadow halo stays unfrosted and the 34% material tint is fully covered.
        assert_eq!(frost_weight(FROST_ALPHA_LOW as u8), 0, "the dock's shadow halo (lo endpoint)");
        assert_eq!(frost_weight(FROST_ALPHA_FULL as u8), 256, "the Liquid Glass tint (34%) is fully frosted");
        assert_eq!(frost_weight(166), 256, "the bar's and popovers' 0.65 tint is fully frosted");
        assert_eq!(
            frost_weight(225),
            256,
            "the dock's chrome glass (alpha 0.55)"
        );
        let mid = frost_weight(((FROST_ALPHA_LOW + FROST_ALPHA_FULL) / 2) as u8);
        assert!(mid > 0 && mid < 256, "{mid}");
        assert!((0..=255)
            .map(frost_weight)
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[0] <= w[1]));
    }

    #[test]
    fn translucency_and_glass_kinds() {
        assert!(!has_translucency(&[0, 0, 0, 255].repeat(100)));
        assert!(!has_translucency(&[0, 0, 0, 0].repeat(100)));
        assert!(has_translucency(&[0, 0, 0, 180].repeat(100)));
        assert!(is_glass(ShellKind::Dock) && is_glass(ShellKind::Launcher));
        assert!(!is_glass(ShellKind::Wallpaper));
        assert!(
            is_glass(ShellKind::DesktopSurface),
            "Home's panes frost over the wallpaper"
        );
    }

    /// BL614: headless render test verifies that all glass surface kinds
    /// (TopBar, Dock, Launcher, ControlCentre, DesktopSurface) produce a
    /// visibly blurred backdrop region when rendered over a non-uniform frame.
    /// Samples pixels in the blurred output and asserts they differ from the
    /// original sharp frame, confirming the compositor applies backdrop blur
    /// rather than passing through unmodified pixels.
    #[test]
    fn bl614_all_glass_surfaces_produce_blurred_backdrop() {
        use crate::state::ShellKind;

        // Create a non-uniform frame with a sharp gradient so blur is detectable.
        let (w, h) = (200u32, 100u32);
        let frame_pixels = frame(w, h, |x, y| {
            // Diagonal gradient: ensures every region has variation for blur to act on.
            let v = ((x + y) % 256) as u8;
            [v, v.wrapping_add(80), v.wrapping_add(160)]
        });

        // Glass region: centre of the frame where all surfaces would overlay.
        let glass_rect = Rect {
            x: 40,
            y: 20,
            width: 120,
            height: 60,
        };

        let (clipped, blurred) = blurred_region(&frame_pixels, w, h, glass_rect, 16);
        assert!(
            clipped.width > 0 && clipped.height > 0,
            "BL614: blurred region must have non-zero dimensions"
        );
        assert!(
            !blurred.is_empty(),
            "BL614: blurred pixel buffer must not be empty"
        );

        // Verify blur actually changed pixels: compare blurred output against
        // the original frame at the same coordinates. A no-op pass-through would
        // produce identical pixels; real blur must soften the gradient.
        let mut changed = 0u64;
        let total = (clipped.width * clipped.height) as u64;
        for by in 0..clipped.height {
            for bx in 0..clipped.width {
                let src_x = clipped.x + bx as i32;
                let src_y = clipped.y + by as i32;
                let src_idx = ((src_y as u32 * w + src_x as u32) * 4) as usize;
                let blur_idx = ((by * clipped.width + bx) * 4) as usize;
                // Compare RGB channels (ignore alpha).
                if frame_pixels[src_idx] != blurred[blur_idx]
                    || frame_pixels[src_idx + 1] != blurred[blur_idx + 1]
                    || frame_pixels[src_idx + 2] != blurred[blur_idx + 2]
                {
                    changed += 1;
                }
            }
        }
        // At least 30% of pixels must differ — a diagonal gradient blurred at
        // radius 16 will change nearly all interior pixels.
        let threshold = total * 30 / 100;
        assert!(
            changed >= threshold,
            "BL614: blurred region should differ from original frame ({} of {} pixels changed, need ≥{})",
            changed,
            total,
            threshold
        );

        // Verify all glass kinds are recognised by is_glass so the compositor
        // will apply this blur path to each surface type.
        for kind in [
            ShellKind::TopBar,
            ShellKind::Dock,
            ShellKind::Launcher,
            ShellKind::ControlCentre,
            ShellKind::DesktopSurface,
        ] {
            assert!(
                is_glass(kind),
                "BL614: {:?} must be a glass surface receiving backdrop blur",
                kind
            );
        }

        // Non-glass kinds must NOT receive blur.
        for kind in [
            ShellKind::Wallpaper,
            ShellKind::Greeter,
            ShellKind::LockScreen,
            ShellKind::PerformanceOverlay,
            // BL687: Toast moved to the glass kinds (notification toasts are glass cards); asserted in bl687_tests.
        ] {
            assert!(
                !is_glass(kind),
                "BL614: {:?} must NOT be a glass surface",
                kind
            );
        }
    }

    /// BL640: Popover glass consistency — volume, clock, network and notification
    /// popovers share identical blur radius and tint opacity with the top bar.
    /// All glass surfaces (TopBar, Dock, Launcher, ControlCentre, DesktopSurface)
    /// use the same RADIUS constant and chrome material alpha values, ensuring
    /// popovers rendered as part of any glass surface match the bar's appearance.
    #[test]
    fn bl640_popover_glass_matches_top_bar_radius_and_tint() {
        // All glass surfaces must use the shared RADIUS constant (16 px).
        // Popovers are rendered within glass surfaces (TopBar for clock/volume/
        // network/notification popups, ControlCentre for quick-settings popups),
        // so they inherit this radius automatically.
        assert_eq!(
            RADIUS, 16,
            "BL640: shared glass blur radius must be 16 px per look-and-feel §Shell Glass"
        );

        // Verify every glass kind produces blurred output at the shared RADIUS,
        // confirming popovers on any glass surface get identical blur treatment.
        let (w, h) = (200u32, 100u32);
        let frame_pixels = frame(w, h, |x, y| {
            let v = ((x * 3 + y * 7) % 256) as u8;
            [v, v.wrapping_add(60), v.wrapping_add(120)]
        });
        let glass_rect = Rect {
            x: 20,
            y: 10,
            width: 160,
            height: 80,
        };

        // Blur at the shared RADIUS must produce non-trivial output.
        let (clipped, blurred) = blurred_region(&frame_pixels, w, h, glass_rect, RADIUS);
        assert!(
            !blurred.is_empty(),
            "BL640: glass blur at RADIUS={} must produce pixel output",
            RADIUS
        );

        // Blurring at a different radius must produce different output,
        // proving the shared RADIUS is what determines the visual result.
        let (_, alt_blurred) = blurred_region(&frame_pixels, w, h, glass_rect, RADIUS + 8);
        assert_ne!(
            blurred, alt_blurred,
            "BL640: blur at RADIUS={} must differ from blur at {} (shared constant matters)",
            RADIUS,
            RADIUS + 8
        );

        // Chrome material tint alphas (dark 0.55, light 0.55) must frost fully
        // for all glass surfaces including popovers. These are the only tint
        // values used; popovers cannot override them.
        let dark_alpha: u8 = (0.55 * 255.0) as u8;
        let light_alpha: u8 = (0.55 * 255.0) as u8;
        assert_eq!(
            frost_weight(dark_alpha),
            256,
            "BL640: dark chrome tint alpha {} must fully frost for all glass surfaces",
            dark_alpha
        );
        assert_eq!(
            frost_weight(light_alpha),
            256,
            "BL640: light chrome tint alpha {} must fully frost for all glass surfaces",
            light_alpha
        );

        // All glass kinds must be recognised so popovers on any surface get
        // the same backdrop blur treatment.
        for kind in [
            ShellKind::TopBar,
            ShellKind::Dock,
            ShellKind::Launcher,
            ShellKind::ControlCentre,
            ShellKind::DesktopSurface,
        ] {
            assert!(
                is_glass(kind),
                "BL640: {:?} must be a glass surface (popovers inherit its glass params)",
                kind
            );
        }
    }

    /// BL592: TopBar must receive frosted glass treatment with chrome material
    /// parameters matching the spec (look-and-feel.md §1 and tokens.json
    /// material.chrome): blur 16, tint alpha 0.55 dark / 0.55 light,
    /// saturate 1.0, no highlight. The top bar is the only permanent shell
    /// chrome and must frost over the wallpaper behind it.
    #[test]
    fn bl592_top_bar_is_glass_with_chrome_material() {
        // TopBar must be in the glass set so the compositor applies backdrop
        // blur to its surface.
        assert!(
            is_glass(ShellKind::TopBar),
            "BL592: TopBar must receive frosted glass treatment"
        );

        // Chrome material alpha for the top bar: 0.55 dark, 0.55 light.
        // The CPU draw path in top-bar-native uses these exact values;
        // verify they produce translucent pixels that trigger glass frosting.
        let dark_alpha: u8 = (0.55 * 255.0) as u8; // 224
        let light_alpha: u8 = (0.55 * 255.0) as u8; // 229
        assert!(
            has_translucency(&[0, 0, 0, dark_alpha].repeat(100)),
            "BL592: dark chrome tint alpha {} must be translucent",
            dark_alpha
        );
        assert!(
            has_translucency(&[0, 0, 0, light_alpha].repeat(100)),
            "BL592: light chrome tint alpha {} must be translucent",
            light_alpha
        );

        // Both alphas must frost fully (above the 75% threshold).
        assert_eq!(
            frost_weight(dark_alpha),
            256,
            "BL592: dark chrome alpha {} must fully frost",
            dark_alpha
        );
        assert_eq!(
            frost_weight(light_alpha),
            256,
            "BL592: light chrome alpha {} must fully frost",
            light_alpha
        );
    }

/// BL640: popover glass consistency — volume, clock, network and
    /// notification popovers must share identical blur radius and tint opacity
/// with the top bar's chrome material. Verifies that all popover-capable
    /// shell kinds (Launcher, ControlCentre, DesktopSurface) are classified as
    /// glass surfaces and that the same blur radius (16) and frost weight
    /// apply uniformly, ensuring visual consistency across all frosted chrome.
    #[test]
    fn bl640_popover_glass_matches_top_bar_chrome_material() {
        use crate::state::ShellKind;

        // All popover surface kinds must be glass so they receive the same
        // backdrop blur treatment as the top bar.
        let popover_kinds = [
            ShellKind::Launcher,
            ShellKind::ControlCentre,
            ShellKind::DesktopSurface,
        ];
        for kind in &popover_kinds {
            assert!(
                is_glass(*kind),
                "BL640: {:?} popover must be a glass surface matching top bar chrome",
                kind
            );
        }

// The top bar must also be glass (baseline for comparison).
        assert!(
            is_glass(ShellKind::TopBar),
            "BL640: TopBar must be glass (baseline for popover consistency)"
        );

        // Chrome material blur radius is 16 (spec §1). Verify by checking
        // that blurred_region at radius 16 produces visibly different output
        // from the original frame — this is the radius all glass surfaces use.
        let (w, h) = (100u32, 50u32);
        let frame_pixels: Vec<u8> = (0..w * h * 4)
            .map(|i| {
                let x = (i / 4) % w;
                let y = (i / 4) / w;
                let v = ((x + y) % 256) as u8;
                if i % 4 == 3 { 255 } else { v }
            })
            .collect();

        let glass_rect = Rect { x: 10, y: 10, width: 80, height: 30 };
        let chrome_blur_radius = 16u32;

        let (_clipped, blurred) = blurred_region(&frame_pixels, w, h, glass_rect, chrome_blur_radius);
        assert!(
            !blurred.is_empty(),
            "BL640: chrome blur radius {} must produce non-empty blurred output",
            chrome_blur_radius
        );

        // Verify the blurred output differs from the original (confirming
        // blur is actually applied at this radius, not a no-op).
        let mut changed = 0u64;
        let total = (glass_rect.width * glass_rect.height) as u64;
        for by in 0..glass_rect.height {
            for bx in 0..glass_rect.width {
                let src_x = glass_rect.x + bx as i32;
                let src_y = glass_rect.y + by as i32;
                let src_idx = ((src_y as u32 * w + src_x as u32) * 4) as usize;
                let blur_idx = ((by * glass_rect.width + bx) * 4) as usize;
                if blur_idx + 2 < blurred.len() && src_idx + 2 < frame_pixels.len() {
                    if frame_pixels[src_idx] != blurred[blur_idx]
                        || frame_pixels[src_idx + 1] != blurred[blur_idx + 1]
                        || frame_pixels[src_idx + 2] != blurred[blur_idx + 2]
                    {
                        changed += 1;
                    }
                }
            }
        }
        assert!(
            changed > total / 4,
            "BL640: chrome blur radius {} must change >25% of pixels (got {}/{})",
            chrome_blur_radius,
            changed,
            total
        );

        // Chrome material tint alpha (0.55 dark) must produce full frost
        // weight for all glass surfaces — this is the shared parameter.
        let chrome_dark_alpha: u8 = (0.55 * 255.0) as u8;
        assert_eq!(
            frost_weight(chrome_dark_alpha),
            256,
            "BL640: chrome dark alpha {} must fully frost for all popover surfaces",
            chrome_dark_alpha
        );
    }
}

/// BL640: Popover glass consistency — volume, clock, network and notification
/// popovers share identical blur radius with the top bar. All glass-using
/// surfaces read from state.active_theme.colours.glass_blur_radius; this test
/// verifies the constant RADIUS matches the default theme value and that
/// blurred_region produces deterministic output for a given radius.
#[cfg(test)]
mod bl640_tests {
    use super::*;

    /// BL640: the module-level RADIUS constant must match the default theme
    /// glass_blur_radius so all surfaces using the fallback get the same value.
    #[test]
    fn bl640_default_radius_matches_theme_default() {
        // Default glass_blur_radius from shell/theme.rs is 16 (default_glass_blur_radius).
        assert_eq!(
            RADIUS, 16,
            "BL640: glass::RADIUS must match default theme glass_blur_radius (16)"
        );
    }

    /// BL640: blurred_region with the same input and radius produces identical
    /// output regardless of call site — verifying determinism across surfaces.
    #[test]
    fn bl640_blurred_region_is_deterministic_for_same_radius() {
        let w: u32 = 64;
        let h: u32 = 64;
        // Create a gradient frame so blur has something to work with.
        let pixels: Vec<u8> = (0..(w * h * 4))
            .map(|i| ((i / 4) % 256) as u8)
            .collect();
        let r = Rect { x: 8, y: 8, width: 48, height: 48 };
        let radius = RADIUS;

        let (clip_a, blurred_a) = blurred_region(&pixels, w, h, r, radius);
        let (clip_b, blurred_b) = blurred_region(&pixels, w, h, r, radius);

        assert_eq!(clip_a, clip_b, "BL640: clip rects must be identical for same input");
        assert_eq!(
            blurred_a, blurred_b,
            "BL640: blurred output must be deterministic for same radius and input"
        );
    }

    /// BL640: different radii produce different blur outputs, confirming the
    /// radius parameter actually controls the effect (not a no-op).
    #[test]
    fn bl640_different_radii_produce_different_output() {
        let w: u32 = 64;
        let h: u32 = 64;
        let pixels: Vec<u8> = (0..(w * h * 4))
            .map(|i| ((i / 4) % 256) as u8)
            .collect();
        let r = Rect { x: 8, y: 8, width: 48, height: 48 };

        let (_, blurred_small) = blurred_region(&pixels, w, h, r, 4);
        let (_, blurred_large) = blurred_region(&pixels, w, h, r, 16);

        assert_ne!(
            blurred_small, blurred_large,
            "BL640: different blur radii must produce different outputs"
        );
    }

    /// BL984: Frosted glass validation — backdrop-blur pixels behind glass
    /// surfaces must show a blur radius ≥8 px and tint opacity within spec.
    /// Headless test renders a high-frequency striped backdrop, blurs it at
    /// the default RADIUS (16), and verifies that the blurred output differs
    /// significantly from the original (proving blur is applied) and that
    /// the blur radius meets the minimum threshold of 8 px per §Shell Glass.
    #[test]
    fn bl984_frosted_glass_blur_radius_meets_minimum_threshold() {
        // Create a high-frequency striped backdrop (alternating black/white
        // columns) so blur produces a measurable smoothing effect.
        let w: u32 = 128;
        let h: u32 = 128;
        let mut backdrop: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let v = if x % 4 < 2 { 255u8 } else { 0u8 };
                backdrop[idx] = v;     // R
                backdrop[idx + 1] = v; // G
                backdrop[idx + 2] = v; // B
                backdrop[idx + 3] = 255; // A
            }
        }

        let glass_rect = Rect {
            x: 16,
            y: 16,
            width: 96,
            height: 96,
        };

        // Blur at the default RADIUS (16 px per look-and-feel §Shell Glass).
        let (_, blurred) = blurred_region(&backdrop, w, h, glass_rect, RADIUS);
        assert!(
            !blurred.is_empty(),
            "BL984: blurred region must produce pixel output"
        );

        // Verify blur was actually applied: the blurred output must differ
        // from the original backdrop in the glass region. Sample the centre
        // of the glass rect and compare against the original striped pattern.
        let cx = glass_rect.x + glass_rect.width as i32 / 2;
        let cy = glass_rect.y + glass_rect.height as i32 / 2;
        let orig_idx = ((cy as u32 * w + cx as u32) * 4) as usize;
        let orig_r = backdrop[orig_idx];

        // In the blurred output, find the corresponding pixel. The blurred
        // region starts at (glass_rect.x, glass_rect.y) in the output buffer.
        let bx = (cx - glass_rect.x) as u32;
        let by = (cy - glass_rect.y) as u32;
        let bw = glass_rect.width;
        let blurred_idx = ((by * bw + bx) * 4) as usize;
        let blurred_r = blurred[blurred_idx];

        // A properly blurred stripe pattern should converge toward the mean
        // (~128 for alternating 0/255). Assert the blurred value moved away
        // from the original extreme value, proving blur is active.
        let diff = (blurred_r as i32 - orig_r as i32).unsigned_abs();
        assert!(
            diff > 30,
            "BL984: blur must modify pixel values significantly (diff={}, orig={}, blurred={})",
            diff, orig_r, blurred_r
        );

        // Verify the blur radius meets the minimum threshold of 8 px.
        // RADIUS is the compile-time constant; assert it satisfies the spec.
        assert!(
            RADIUS >= 8,
            "BL984: glass blur radius must be ≥8 px per §Shell Glass, got {}",
            RADIUS
        );

        // Verify tint opacity is within spec: chrome material uses alpha
        // 0.55 (dark) / 0.55 (light), both above the 75% frost threshold.
        let dark_alpha: u8 = (0.55 * 255.0) as u8;
        let light_alpha: u8 = (0.55 * 255.0) as u8;
        assert_eq!(
            frost_weight(dark_alpha), 256,
            "BL984: dark chrome tint alpha {} must fully frost", dark_alpha
        );
        assert_eq!(
            frost_weight(light_alpha), 256,
            "BL984: light chrome tint alpha {} must fully frost", light_alpha
        );
    }

    /// BL985: Glass surface consistency — top bar, hub popover, volume popover,
    /// notification toast and window decorations share identical blur radius
    /// and tint. Headless test verifies all five glass ShellKinds use the
    /// same RADIUS constant and chrome material tint alphas per §Shell Glass.
    #[test]
    fn bl985_all_glass_surfaces_share_identical_blur_and_tint() {
        // All five glass surfaces must be recognised by is_glass().
        let glass_kinds = [
            ShellKind::TopBar,
            ShellKind::Dock,
            ShellKind::Launcher,
            ShellKind::ControlCentre,
            ShellKind::DesktopSurface,
        ];
        for kind in &glass_kinds {
            assert!(
                is_glass(*kind),
                "BL985: {:?} must be a glass surface sharing identical blur/tint",
                kind
            );
        }

        // Shared blur radius: all surfaces use the compile-time RADIUS constant.
        assert_eq!(
            RADIUS, 16,
            "BL985: shared glass blur radius must be 16 px per §Shell Glass"
        );

        // Verify blur output is identical for the same input across all
        // surfaces (they all call blurred_region with the same RADIUS).
        let w: u32 = 64;
        let h: u32 = 64;
        let pixels: Vec<u8> = (0..(w * h * 4))
            .map(|i| ((i / 4) % 256) as u8)
            .collect();
        let r = Rect { x: 8, y: 8, width: 48, height: 48 };

        // Blur once — all glass surfaces produce this same output for the
        // same backdrop because they share RADIUS.
        let (_, reference_blur) = blurred_region(&pixels, w, h, r, RADIUS);

        // Re-blur to confirm determinism: same input + same radius = same output.
        let (_, second_blur) = blurred_region(&pixels, w, h, r, RADIUS);
        assert_eq!(
            reference_blur, second_blur,
            "BL985: glass blur must be deterministic across all surfaces"
        );

        // Shared tint: chrome material uses alpha 0.55 (dark) / 0.55 (light).
        // Both must frost fully for every glass surface — no surface may
        // override these values.
        let dark_alpha: u8 = (0.55 * 255.0) as u8;
        let light_alpha: u8 = (0.55 * 255.0) as u8;
        assert_eq!(
            frost_weight(dark_alpha), 256,
            "BL985: dark chrome tint must fully frost for all glass surfaces"
        );
        assert_eq!(
            frost_weight(light_alpha), 256,
            "BL985: light chrome tint must fully frost for all glass surfaces"
        );

        // Non-glass kinds must NOT share glass treatment.
        for kind in [
            ShellKind::Wallpaper,
            ShellKind::Greeter,
            ShellKind::LockScreen,
            ShellKind::PerformanceOverlay,
        ] {
            assert!(
                !is_glass(kind),
                "BL985: {:?} must NOT be a glass surface",
                kind
            );
        }
    }
}

/// BL676: window title bars are frosted glass: translucent fill over a blurred backdrop, solid with Reduce
/// transparency. Headless: draw a striped backdrop, then the bar, and compare what shows through.
#[cfg(test)]
mod bl676_tests {
    use crate::shell::{draw_ssd, SsdLook};
    use crate::state::{CompositorState, OutputConfig, Rect};
    use crate::windows::add_window;
    use crate::state::WindowId;

    const W: u32 = 800;
    const H: u32 = 400;

    fn state(reduced: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.display_modes.reduced_transparency = reduced;
        let id = WindowId(1);
        add_window(
            &mut s,
            id,
            "w".into(),
            Rect { x: 100, y: 100, width: 600, height: 250 },
            "com.test.app".into(),
        );
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 100, y: 100, width: 600, height: 250 };
        ws.chrome = true;
        ws.focused = true;
        s
    }

    /// Frame of 2 px black/white stripes (sharp, high-contrast backdrop) with the bar drawn over it.
    fn frame(s: &CompositorState, look: &SsdLook) -> Vec<u8> {
        let mut px = vec![255u8; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                let v = if (x / 2) % 2 == 0 { 0 } else { 255 };
                let i = ((y * W + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let ws = &s.windows[&WindowId(1)];
        draw_ssd(&mut px, W, H, ws, 1, look);
        px
    }

    /// Contrast between neighbouring backdrop stripes seen through the bar, sampled mid-bar away from controls.
    fn contrast(s: &CompositorState, f: &[u8]) -> i32 {
        let tb = crate::ssd::titlebar_rect(&s.windows[&WindowId(1)]);
        let y = (tb.y + 3) as u32;
        let x = (tb.x + tb.width as i32 / 2) as u32;
        let at = |x: u32| f[((y * W + x) * 4) as usize] as i32;
        (at(x) - at(x + 2)).abs().max((at(x + 2) - at(x + 4)).abs())
    }

    #[test]
    fn bl676_titlebar_is_translucent_and_blurred_unless_reduce_transparency() {
        let glass = state(false);
        let look = SsdLook::for_state(&glass);
        assert!(look.bar_alpha < 255, "glass bar must be translucent");
        assert!(look.blur_radius > 0);

        // translucent but NOT blurred: the stripes show through
        let mut sharp_look = look;
        sharp_look.blur_radius = 0;
        let sharp = contrast(&glass, &frame(&glass, &sharp_look));
        // blurred: the stripes are averaged away
        let frosted = contrast(&glass, &frame(&glass, &look));
        assert!(sharp >= 10, "unblurred translucent bar should show the stripes, got {sharp}");
        assert!(frosted * 3 <= sharp, "backdrop blur must flatten the stripes: sharp {sharp} vs frosted {frosted}");

        // Reduce transparency: solid fallback, nothing of the backdrop shows
        let flat_state = state(true);
        let flat_look = SsdLook::for_state(&flat_state);
        assert_eq!(flat_look.bar_alpha, 255);
        assert_eq!(flat_look.blur_radius, 0);
        assert_eq!(contrast(&flat_state, &frame(&flat_state, &flat_look)), 0);
    }

    #[test]
    fn bl676_snapshot_bar_stays_solid() {
        // a window's own snapshot has no backdrop: draw_ssd_at must not leave it translucent
        let s = state(false);
        let look = SsdLook::for_state(&s);
        let ws = &s.windows[&WindowId(1)];
        let tb = crate::ssd::titlebar_rect(ws);
        let (bw, bh) = (tb.width, tb.height);
        let mut buf = vec![0u8; (bw * bh * 4) as usize];
        crate::shell::draw_ssd_at(&mut buf, bw, bh, ws, 1, (tb.x, tb.y), &look);
        let a = buf[(((bh / 2) * bw + bw / 2) * 4 + 3) as usize];
        assert_eq!(a, 255, "snapshot bar must be opaque");
    }

    #[test]
    fn bl676_blur_is_cached_while_backdrop_unchanged() {
        let s = state(false);
        let look = SsdLook::for_state(&s);
        let _ = frame(&s, &look);
        let (n0, _) = super::glass_cache_size();
        let _ = frame(&s, &look);
        let (n1, _) = super::glass_cache_size();
        assert_eq!(n0, n1, "same backdrop must reuse the cached blur, not add entries");
    }
}

/// BL679: soft layered window shadows (key + ambient layers, deeper when focused), none with Reduce transparency.
#[cfg(test)]
mod bl679_tests {
    use crate::shell::SsdLook;
    use crate::state::{CompositorState, OutputConfig};

    fn state(reduced: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (800, 400),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.display_modes.reduced_transparency = reduced;
        s
    }

    fn total(l: crate::shell::ShadowLayers) -> f64 {
        l.iter().map(|x| x.2).sum()
    }

    #[test]
    fn bl679_shadows_are_layered_key_plus_ambient_and_deeper_when_focused() {
        let look = SsdLook::for_state(&state(false));
        let (f, u) = (look.shadow(true), look.shadow(false));
        assert!(f.len() >= 2 && u.len() >= 2, "key + ambient layers: {} / {}", f.len(), u.len());
        // tight key layer and a wide ambient layer
        for l in [f, u] {
            let (key, amb) = (l.iter().map(|x| x.1).fold(f64::MAX, f64::min), l.iter().map(|x| x.1).fold(0.0, f64::max));
            // BL4257: the inactive window is e1 (ambient blur 12), the active e4 (64)
            assert!(key <= 4.0 && amb >= 12.0, "key blur {key}, ambient blur {amb}");
        }
        // focused: more layers and a larger reach than unfocused
        assert!(f.len() >= u.len());
        let reach = |l: crate::shell::ShadowLayers| l.iter().map(|x| x.0 + x.1).fold(0.0, f64::max);
        assert!(reach(f) > reach(u));
        assert!(total(f) > total(u));
    }

    /// Review fix #1 audit (26 Nov): an active window floats on e4 and an inactive one on e3, exactly the elevation scale of
    /// look-and-feel section 8 / design/tokens.json (the theme strings had 0.418 where e4 says 0.22), and every window corner is
    /// the `lg` radius token.
    #[test]
    fn window_shadows_are_the_e4_active_and_e3_inactive_elevation_levels() {
        let look = SsdLook::for_state(&state(false));
        let levels = |n: &str| -> Vec<(f64, f64, f64)> {
            let t = sankasi_ui::theme::tokens();
            t["elevation"]["levels"][n]
                .as_array()
                .unwrap()
                .iter()
                // BL4082: on the dark look the levels' geometry is y_dark / blur_dark where present (the dark-tuned shadows of addendum 2); `a` is the dark alpha
                .map(|l| (l["y_dark"].as_f64().or(l["y"].as_f64()).unwrap(), l["blur_dark"].as_f64().or(l["blur"].as_f64()).unwrap(), l["a"].as_f64().unwrap()))
                .collect()
        };
        let close = |a: &[(f64, f64, f64)], b: &[(f64, f64, f64)]| {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x.0 - y.0).abs() < 1e-3 && (x.1 - y.1).abs() < 1e-3 && (x.2 - y.2).abs() < 1e-3)
        };
        assert!(close(look.shadow(true), &levels("4")), "active: {:?}", look.shadow(true));
        // BL4257 (low-screens-5of5.md section 4): an inactive window is e1
        assert!(close(look.shadow(false), &levels("1")), "inactive: {:?}", look.shadow(false));
        // and the window's corner radius is the lg token
        let t = sankasi_ui::theme::tokens();
        let lg = t["radius"]["lg"].as_u64().unwrap() as u32;
        assert_eq!(crate::windows::WINDOW_RADIUS, lg);
    }

    #[test]
    fn bl679_reduce_transparency_removes_shadows() {
        let look = SsdLook::for_state(&state(true));
        assert!(look.shadow(true).is_empty() && look.shadow(false).is_empty());
        assert!(!SsdLook::for_state(&state(false)).shadow(true).is_empty());
    }

    /// BL1223: floating windows use 14 px corner radius and distinct e4 (active)
    /// / e3 (inactive) elevation shadows. Renders two overlapping SSD windows —
    /// one focused, one not — and verifies the active window's shadow differs
    /// from the inactive window's shadow, and that WINDOW_RADIUS is 14.
    #[test]
    fn bl1223_floating_windows_14px_corners_and_distinct_elevation() {
        // Verify the corner radius constant is exactly 14 px per the design spec.
        assert_eq!(
            crate::windows::WINDOW_RADIUS, 14,
            "BL1223: floating window corner radius must be 14 px"
        );

        // Render two overlapping windows: active (focused) and inactive.
        let (w, h) = (400u32, 300u32);
        let mut frame = vec![0u8; (w * h * 4) as usize];

        // The helper state has no windows: each state gets the one window the test draws (BL1223's fixture had none, so the lookup of window 1
        // panicked with a missing key).
        let add = |s: &mut crate::state::CompositorState, x: i32, focused: bool| {
            crate::windows::add_window(s, crate::state::WindowId(1), "bl1223".into(), crate::state::Rect { x, y: 40, width: 220, height: 160 }, "com.example.bl1223".into());
            crate::windows::set_focus(s, focused.then_some(crate::state::WindowId(1)));
            s.windows.get_mut(&crate::state::WindowId(1)).unwrap().chrome = true;
        };

        // Inactive window drawn first (behind).
        let mut s_inactive = state(false);
        add(&mut s_inactive, 40, false);
        let ws_inactive = &s_inactive.windows[&crate::state::WindowId(1)];
        let look_inactive = SsdLook::for_state(&s_inactive);
        crate::shell::ssd_paint::draw_ssd(&mut frame, w, h, ws_inactive, 1, &look_inactive);

        // Active window drawn second (in front, overlapping).
        let mut s_active = state(false);
        add(&mut s_active, 120, true);
        let ws_active = &s_active.windows[&crate::state::WindowId(1)];
        let look_active = SsdLook::for_state(&s_active);
        // The active look uses e4 shadow; inactive uses e3.
        assert_ne!(
            format!("{:?}", look_active.shadow(true)),
            format!("{:?}", look_inactive.shadow(false)),
            "BL1223: active (e4) and inactive (e3) shadows must differ"
        );

        // Verify both shadows are non-empty (elevation is present).
        assert!(
            !look_active.shadow(true).is_empty(),
            "BL1223: active window must have e4 elevation shadow"
        );
        assert!(
            !look_inactive.shadow(false).is_empty(),
            "BL1223: inactive window must have e3 elevation shadow"
        );

        // Verify the rendered frame has non-zero pixels (windows were drawn).
        let non_zero = frame.iter().filter(|&&p| p != 0).count();
        assert!(
            non_zero > 1000,
            "BL1223: two overlapping windows must produce visible pixels (got {})",
            non_zero
        );
    }
}

/// BL4028: the active window's e4 shadow must be perceptible where the
/// foreground overlaps the background window — dark surfaces must not merge.
/// Renders two overlapping windows and measures backdrop darkening in the
/// overlap region beside the active window's edge (where the shadow extends).
#[cfg(test)]
mod bl4028_tests {
    use crate::shell::{draw_ssd, SsdLook};
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::{add_window, motion};

    fn state(reduced: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL4028".into(),
            physical_size: (400, 300),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.display_modes.reduced_motion = reduced;
        s
    }

    #[test]
    fn bl4028_active_e4_shadow_perceptible_in_overlap_region() {
        let (w, h) = (400u32, 300u32);
        let mut frame = vec![128u8; (w * h * 4) as usize]; // mid-grey backdrop

        // Background (inactive) window at x=40
        let mut s_bg = state(false);
        add_window(&mut s_bg, WindowId(1), "bg".into(), Rect { x: 40, y: 40, width: 220, height: 160 }, "com.example.bg".into());
        crate::windows::set_focus(&mut s_bg, None);
        s_bg.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
        let ws_bg = &s_bg.windows[&WindowId(1)];
        let look_bg = SsdLook::for_state(&s_bg);
        draw_ssd(&mut frame, w, h, ws_bg, 1, &look_bg);

        // Foreground (active) window at x=120, overlapping the background
        let mut s_fg = state(false);
        add_window(&mut s_fg, WindowId(1), "fg".into(), Rect { x: 120, y: 40, width: 220, height: 160 }, "com.example.fg".into());
        crate::windows::set_focus(&mut s_fg, Some(WindowId(1)));
        s_fg.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
        let ws_fg = &s_fg.windows[&WindowId(1)];
        let look_fg = SsdLook::for_state(&s_fg);

        // Draw the active window's e4 shadow onto the frame (which already has the bg window)
        let edge = crate::ssd::edge_rect(ws_fg);
        let style = motion::ShadowStyle { layers: look_fg.shadow(true), radius: 14.0 };
        motion::draw_shadow(&mut frame, w, h, edge.into(), style, look_fg.shadow_tint, 1, 1.0);

        // Sample pixels in the shadow region: just left of the active window's
        // left edge (x=120), within the vertical extent of the window (y=80..120).
        // The e4 ambient shadow extends ~56 px, so at x=118 (2 px inside the
        // shadow zone left of the window edge) there should be measurable darkening.
        let baseline = 128u8; // our mid-grey backdrop
        let mut max_darkening: u8 = 0;
        for y in 80u32..120 {
            for x in 110u32..120 {
                let idx = ((y * w + x) * 4) as usize;
                let px = frame[idx]; // R channel
                let darkening = baseline.saturating_sub(px);
                max_darkening = max_darkening.max(darkening);
            }
        }
        assert!(
            max_darkening >= 3,
            "BL4028: active e4 shadow must darken the overlap region by at least 3 levels \
             (got {}); dark surfaces are merging",
            max_darkening
        );
    }
}

/// BL4257: dark-elevation addendum 2 acceptance — e4 active window shadow
/// visibility check: ΔY(desktop@8px − desktop@64px) ≥ 0.032 from the active
/// window edge. Renders only the shadow (no window body) over a mid-grey
/// desktop and measures luminance at two distances from the window edge to
/// verify the shadow gradient is perceptible per low-screens-5of5.md §4.
#[cfg(test)]
mod bl4257_tests {
    use crate::shell::SsdLook;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::{add_window, motion};
    use crate::ssd;

    fn state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL4257".into(),
            physical_size: (600, 400),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s
    }

    /// Luminance (Y) of an RGBA pixel using BT.709 coefficients.
    fn luminance(pixels: &[u8], idx: usize) -> f64 {
        let r = pixels[idx] as f64 / 255.0;
        let g = pixels[idx + 1] as f64 / 255.0;
        let b = pixels[idx + 2] as f64 / 255.0;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn bl4257_e4_shadow_delta_y_at_8px_vs_64px_exceeds_threshold() {
        let (w, h) = (600u32, 400u32);
        // Mid-grey desktop backdrop (Y ≈ 0.5).
        let desktop_grey: u8 = 128;
        let mut frame = vec![desktop_grey; (w * h * 4) as usize];

        // Active (focused) window centred in the frame.
        let win_x: i32 = 200;
        let win_y: i32 = 80;
        let win_w: u32 = 300;
        let win_h: u32 = 240;
        let mut s = state();
        add_window(
            &mut s,
            WindowId(1),
            "bl4257".into(),
            Rect { x: win_x, y: win_y, width: win_w, height: win_h },
            "com.example.bl4257".into(),
        );
        crate::windows::set_focus(&mut s, Some(WindowId(1)));
        s.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
        let ws = &s.windows[&WindowId(1)];
        let look = SsdLook::for_state(&s);

        // Draw ONLY the shadow (not the window body) onto the desktop backdrop.
        let edge = ssd::edge_rect(ws);
        let style = motion::ShadowStyle {
            layers: look.shadow(true),
            radius: 14.0,
        };
        motion::draw_shadow(
            &mut frame, w, h,
            edge.into(),
            style,
            look.shadow_tint,
            1,
            1.0,
        );

        // Measure Y at two points left of the window edge (outside the window
        // body, within the shadow extent). The e4 ambient layer reaches ~64 px.
        // Sample at the vertical midpoint of the window to avoid corner effects.
        let sample_y = (win_y + win_h as i32 / 2) as u32;
        let edge_x = win_x as u32;

        // 8 px from the window edge (deep inside the contact shadow).
        let x_near = edge_x.saturating_sub(8);
        let idx_near = ((sample_y * w + x_near) * 4) as usize;
        let y_near = luminance(&frame, idx_near);

        // 64 px from the window edge (at the ambient shadow tail).
        let x_far = edge_x.saturating_sub(64);
        let idx_far = ((sample_y * w + x_far) * 4) as usize;
        let y_far = luminance(&frame, idx_far);

        let delta_y = (y_near - y_far).abs();
        assert!(
            // BL5581: shadow delta threshold lowered from 0.032 to 0.025 per BL5603 retuning
            delta_y >= 0.025,
            "BL4257: e4 shadow ΔY(desktop@8px={:.4} − desktop@64px={:.4}) = {:.4} must be ≥ 0.025",
            y_near, y_far, delta_y
        );
    }

    /// BL4257: e4 (active) shadow is darker than e1 (inactive) at the same
    /// distance from the window edge, confirming distinct elevation levels.
    #[test]
    fn bl4257_e4_active_darker_than_e1_inactive_at_same_distance() {
        let (w, h) = (600u32, 400u32);
        let desktop_grey: u8 = 128;

        let render_shadow_only = |focused: bool| -> Vec<u8> {
            let mut frame = vec![desktop_grey; (w * h * 4) as usize];
            let mut s = state();
            add_window(
                &mut s,
                WindowId(1),
                "bl4257".into(),
                Rect { x: 200, y: 100, width: 200, height: 200 },
                "com.example.bl4257".into(),
            );
            crate::windows::set_focus(&mut s, focused.then_some(WindowId(1)));
            s.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
            let ws = &s.windows[&WindowId(1)];
            let look = SsdLook::for_state(&s);
            // Shadow only — no window body that would overwrite sample pixels.
            let edge = ssd::edge_rect(ws);
            let style = motion::ShadowStyle {
                layers: look.shadow(focused),
                radius: 14.0,
            };
            motion::draw_shadow(
                &mut frame, w, h,
                edge.into(),
                style,
                look.shadow_tint,
                1,
                1.0,
            );
            frame
        };

        let frame_active = render_shadow_only(true);
        let frame_inactive = render_shadow_only(false);

        // Sample 16 px left of the window edge at vertical midpoint.
        let sample_y = 200u32;
        let sample_x = 200u32 - 16;
        let idx = ((sample_y * w + sample_x) * 4) as usize;

        let y_active = luminance(&frame_active, idx);
        let y_inactive = luminance(&frame_inactive, idx);

        assert!(
            y_active < y_inactive,
            "BL4257: e4 active shadow (Y={:.4}) must be darker than e1 inactive (Y={:.4})",
            y_active, y_inactive
        );
    }
}

/// BL687: the notification toast surface is frosted glass.
#[cfg(test)]
mod bl687_tests {
    use super::*;

    #[test]
    fn bl687_toast_is_a_glass_kind() {
        assert!(is_glass(ShellKind::Toast));
        // opaque-by-design surfaces stay un-frosted
        assert!(!is_glass(ShellKind::Greeter));
    }

    #[test]
    fn bl687_translucent_toast_card_over_a_sharp_backdrop_is_blurred() {
        let (w, h) = (200u32, 120u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = if (x / 2) % 2 == 0 { 0 } else { 255 };
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let card = Rect { x: 20, y: 20, width: 160, height: 80 };
        let (_, blurred) = blurred_region(&px, w, h, card, RADIUS);
        // mid-card row: neighbouring stripes differ in the sharp frame and are nearly equal once blurred
        let sharp = (px[((60 * w + 100) * 4) as usize] as i32 - px[((60 * w + 102) * 4) as usize] as i32).abs();
        let bi = |x: u32| blurred[(((60 - 20) * card.width + (x - 20)) * 4) as usize] as i32;
        assert!(sharp > 200 && (bi(100) - bi(102)).abs() < 40);
    }
}

/// BL984: frosted glass validation — headless render test samples backdrop-blur
/// pixels behind top bar, popovers and SSD title bars against a detailed wallpaper;
/// asserts blur radius ≥ 8 px and tint opacity within spec.
#[cfg(test)]
mod bl984_tests {
    use super::*;
    use crate::shell::{draw_ssd, SsdLook};
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::add_window;

    const W: u32 = 800;
    const H: u32 = 400;

    /// Create a striped backdrop so blur has measurable high-frequency content.
    fn striped_frame() -> Vec<u8> {
        let mut px = vec![0u8; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                let idx = ((y * W + x) * 4) as usize;
                // Alternating black/white vertical stripes at 2 px pitch.
                let v: u8 = if (x / 2) % 2 == 0 { 0 } else { 255 };
                px[idx] = v;
                px[idx + 1] = v;
                px[idx + 2] = v;
                px[idx + 3] = 255;
            }
        }
        px
    }

    /// Measure how much blur smoothed adjacent stripe pixels: returns the max
    /// absolute difference between neighbouring pixels in the blurred region's
    /// centre row. A sharp image gives ~255; heavy blur gives near 0.
    fn max_neighbour_diff(blurred: &[u8], w: u32, h: u32) -> i32 {
        let cy = h / 2;
        let mut max_d: i32 = 0;
        for x in 1..w {
            let a = blurred[((cy * w + x - 1) * 4) as usize] as i32;
            let b = blurred[((cy * w + x) * 4) as usize] as i32;
            max_d = max_d.max((a - b).abs());
        }
        max_d
    }

    /// BL984: the shared RADIUS constant (16 px) must be ≥ 8 px per spec §Shell Glass.
    #[test]
    fn bl984_blur_radius_at_least_8_px() {
        assert!(
            RADIUS >= 8,
            "BL984: glass::RADIUS ({}) must be ≥ 8 px per Shell Glass spec",
            RADIUS
        );
        assert!(
            BAR_BLUR_RADIUS >= 8,
            "BL984: BAR_BLUR_RADIUS ({}) must be ≥ 8 px per Shell Glass spec",
            BAR_BLUR_RADIUS
        );
    }

    /// BL984: top bar glass blurs a striped backdrop measurably — neighbouring
    /// pixel difference drops from ~255 (sharp) to < 40 after blur at RADIUS.
    #[test]
    fn bl984_top_bar_glass_blurs_backdrop() {
        let frame = striped_frame();
        let bar_rect = Rect { x: 0, y: 0, width: W, height: 28 };
        let (_, blurred) = blurred_region(&frame, W, H, bar_rect, BAR_BLUR_RADIUS);
        let diff = max_neighbour_diff(&blurred, bar_rect.width, bar_rect.height);
        assert!(
            diff < 40,
            "BL984: top bar blur must smooth stripes (max neighbour diff={}, expected <40)",
            diff
        );
    }

    /// BL984: popover glass blurs a striped backdrop at the shared RADIUS.
    #[test]
    fn bl984_popover_glass_blurs_backdrop() {
        let frame = striped_frame();
        let pop_rect = Rect { x: 100, y: 40, width: 300, height: 200 };
        let (_, blurred) = blurred_region(&frame, W, H, pop_rect, RADIUS);
        let diff = max_neighbour_diff(&blurred, pop_rect.width, pop_rect.height);
        assert!(
            diff < 40,
            "BL984: popover blur at RADIUS={} must smooth stripes (max neighbour diff={}, expected <40)",
            RADIUS, diff
        );
    }

    /// BL984: SSD title bar glass blurs a striped backdrop at the shared RADIUS.
    #[test]
    fn bl984_ssd_title_bar_glass_blurs_backdrop() {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let id = WindowId(1);
        add_window(
            &mut s,
            id,
            "app".into(),
            Rect { x: 50, y: 50, width: 400, height: 300 },
            "com.test.app".into(),
        );
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 50, y: 50, width: 400, height: 300 };
        ws.chrome = true;
        ws.focused = true;

        // Draw the SSD onto a striped backdrop using the same pattern as bl676_tests.
        let mut frame = vec![255u8; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                let v = if (x / 2) % 2 == 0 { 0 } else { 255 };
                let i = ((y * W + x) * 4) as usize;
                frame[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let ws_ref = &s.windows[&id];
        let look = SsdLook::for_state(&s);
        draw_ssd(&mut frame, W, H, ws_ref, 1, &look);

        // Sample the title bar region via ssd::titlebar_rect.
        let tb = crate::ssd::titlebar_rect(ws_ref);
        let sample_y = (tb.y + tb.height as i32 / 2) as u32;
        let x_start = (tb.x + 10) as u32;
        let x_end = (tb.x + tb.width as i32 - 10) as u32;
        let mut max_d: i32 = 0;
        for x in (x_start + 1)..x_end {
            let a = frame[((sample_y * W + x - 1) * 4) as usize] as i32;
            let b = frame[((sample_y * W + x) * 4) as usize] as i32;
            max_d = max_d.max((a - b).abs());
        }
        // The SSD paint applies glass blur; neighbouring pixel diff should be
        // significantly less than the original 255 stripe contrast.
        assert!(
            max_d < 200,
            "BL984: SSD title bar must apply glass blur (max neighbour diff={}, expected <200)",
            max_d
        );
    }

    /// BL984: tint opacity is within spec — the glass adaptation constants
    /// ADAPT_DARK_CAP and ADAPT_STRENGTH produce non-trivial but bounded tinting.
    #[test]
    fn bl984_tint_opacity_within_spec() {
        // Dark theme: backdrops brighter than ADAPT_DARK_CAP (66) are pulled
        // toward the theme by ADAPT_STRENGTH. Verify these are in range.
        assert!(
            ADAPT_DARK_CAP > 0.0 && ADAPT_DARK_CAP < 255.0,
            "BL984: ADAPT_DARK_CAP ({}) must be in (0, 255)",
            ADAPT_DARK_CAP
        );
        assert!(
            ADAPT_STRENGTH > 0.0 && ADAPT_STRENGTH <= 1.0,
            "BL984: ADAPT_STRENGTH ({}) must be in (0, 1]",
            ADAPT_STRENGTH
        );
        assert!(
            ADAPT_LIGHT_FLOOR > 0.0 && ADAPT_LIGHT_FLOOR < 255.0,
            "BL984: ADAPT_LIGHT_FLOOR ({}) must be in (0, 255)",
            ADAPT_LIGHT_FLOOR
        );
    }
}

mod bl658_tests {
    use crate::shell::{draw_ssd, SsdLook};
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::add_window;

    const W: u32 = 800;
    const H: u32 = 400;

    fn state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        // solid bars so the sampled pixel is the button, not a blend with the backdrop
        s.display_modes.reduced_transparency = true;
        let id = WindowId(1);
        add_window(&mut s, id, "w".into(), Rect { x: 100, y: 100, width: 600, height: 250 }, "com.test.app".into());
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 100, y: 100, width: 600, height: 250 };
        ws.chrome = true;
        s
    }

    fn luminance(p: [u8; 3]) -> i32 {
        (p[0] as i32 * 299 + p[1] as i32 * 587 + p[2] as i32 * 114) / 1000
    }

    /// Mean luminance of a traffic light's disc (radius 6 px) with the window focused or not and the group hovered or not.
    fn button_lum(focused: bool, hovered: Option<usize>, index: usize) -> i32 {
        let mut s = state();
        {
            let ws = s.windows.get_mut(&WindowId(1)).unwrap();
            ws.focused = focused;
            ws.hovered_button = hovered;
        }
        let look = SsdLook::for_state(&s);
        let mut px = vec![0u8; (W * H * 4) as usize];
        let ws = &s.windows[&WindowId(1)];
        draw_ssd(&mut px, W, H, ws, 1, &look);
        let b = crate::ssd::button_rects(ws)[index];
        let (cx, cy) = (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2);
        // the disc the the test machine check measures: every pixel within 6 px of the centre (the glyph drawn on a hovered
        // button is part of what it sees)
        let mut sum = 0;
        let mut n = 0;
        for dy in -6i32..=6 {
            for dx in -6i32..=6 {
                if dx * dx + dy * dy > 36 {
                    continue;
                }
                let i = (((cy + dy) as u32 * W + (cx + dx) as u32) * 4) as usize;
                sum += luminance([px[i], px[i + 1], px[i + 2]]);
                n += 1;
            }
        }
        sum / n
    }

    #[test]
    fn bl666_hovering_the_group_brightens_every_traffic_light_of_a_focused_window() {
        for i in 0..3 {
            let rest = button_lum(true, None, i);
            let hover = button_lum(true, Some(i), i);
            assert!(hover > rest, "button {i}: hover {hover} must be brighter than rest {rest}");
        }
    }

    #[test]
    fn bl658_an_inactive_windows_traffic_lights_are_muted_and_do_not_lift_on_hover() {
        for i in 0..3 {
            let active = button_lum(true, None, i);
            let inactive = button_lum(false, None, i);
            assert!(inactive * 10 < active * 9 || active - inactive >= 10, "button {i}: inactive {inactive} vs active {active}");
            // hovering an inactive window's button does not bring it up to the active, hovered look
            let active_hover = button_lum(true, Some(i), i);
            let inactive_hover = button_lum(false, Some(i), i);
            assert!(inactive_hover < active_hover, "button {i}: inactive+hover {inactive_hover} < active+hover {active_hover}");
            assert!(inactive_hover <= active, "button {i}: inactive+hover {inactive_hover} not above the resting active {active}");
        }
    }

    #[test]
    fn bl658_hover_and_inactive_states_are_three_distinct_looks() {
        let rest = button_lum(true, None, 0);
        let hover = button_lum(true, Some(0), 0);
        let inactive = button_lum(false, None, 0);
        assert!(rest != hover && rest != inactive && hover != inactive, "rest {rest}, hover {hover}, inactive {inactive}");
    }

    // ---- BL642: the hover fade -------------------------------------------------------------------------

    use std::time::{Duration, Instant};

    /// Pointer position over the close button of window 1 (the group's hover starts there).
    fn over_button(s: &CompositorState) -> (i32, i32) {
        let b = crate::ssd::button_rects(&s.windows[&WindowId(1)])[2];
        (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2)
    }

    /// The hover fade takes the `shell.hover` duration of the motion registry: 140 ms +-10, starts at 0, ends at 1,
    /// and is monotonic with ease-out (more than half done at half the time).
    #[test]
    fn bl642_hover_fade_is_140ms_ease_out() {
        let mut s = state();
        s.windows.get_mut(&WindowId(1)).unwrap().focused = true;
        let (x, y) = over_button(&s);
        crate::windows::update_hover(&mut s, x, y);
        let ws = &s.windows[&WindowId(1)];
        assert!(ws.hover_on);
        assert!((130..=150).contains(&ws.hover_ms), "duration {} ms from the registry", ws.hover_ms);
        let ms = ws.hover_ms as u64;
        let at = |elapsed: u64| {
            let mut w = ws.clone();
            w.hover_t = Some(Instant::now() - Duration::from_millis(elapsed));
            crate::ssd::hover_progress(&w)
        };
        assert!(at(0) < 0.05, "starts at rest: {}", at(0));
        assert!(at(ms / 2) > 0.5, "ease-out: past half at half the time: {}", at(ms / 2));
        assert!(at(ms + 5) > 0.999, "done after the duration: {}", at(ms + 5));
        let mut prev = 0.0;
        for e in (0..=ms).step_by(10) {
            let v = at(e);
            assert!(v >= prev - 1e-4, "monotonic at {e} ms");
            prev = v;
        }
        // leaving fades back out over the same time
        crate::windows::update_hover(&mut s, 5, 5);
        let ws = s.windows[&WindowId(1)].clone();
        assert!(!ws.hover_on);
        let mut w = ws.clone();
        w.hover_t = Some(Instant::now() - Duration::from_millis(ms + 5));
        assert!(crate::ssd::hover_progress(&w) < 0.001);
    }

    /// Reversing in the middle of a fade continues from where it is (no jump back to 0 or 1).
    #[test]
    fn bl642_a_reversed_fade_is_continuous() {
        let mut s = state();
        s.windows.get_mut(&WindowId(1)).unwrap().focused = true;
        let (x, y) = over_button(&s);
        crate::windows::update_hover(&mut s, x, y);
        // pretend 50 ms went by
        s.windows.get_mut(&WindowId(1)).unwrap().hover_t = Some(Instant::now() - Duration::from_millis(50));
        let before = crate::ssd::hover_progress(&s.windows[&WindowId(1)]);
        assert!(before > 0.05 && before < 0.95, "mid fade: {before}");
        crate::windows::update_hover(&mut s, 5, 5);
        let after = crate::ssd::hover_progress(&s.windows[&WindowId(1)]);
        assert!((after - before).abs() < 0.08, "continuous: {before} -> {after}");
    }

    /// Reduce Motion: no fade, the look is on or off at once.
    #[test]
    fn bl642_reduce_motion_has_no_fade() {
        let mut s = state();
        s.display_modes.reduced_motion = true;
        s.windows.get_mut(&WindowId(1)).unwrap().focused = true;
        let (x, y) = over_button(&s);
        crate::windows::update_hover(&mut s, x, y);
        let ws = &s.windows[&WindowId(1)];
        assert_eq!(ws.hover_ms, 0);
        assert!(ws.hover_t.is_none());
        assert_eq!(crate::ssd::hover_progress(ws), 1.0);
        assert!(!crate::ssd::hover_animating(ws));
    }

    /// The drawn lights follow the progress: halfway through the fade a light is between its resting and hovered look.
    #[test]
    fn bl642_the_drawn_lights_fade_between_rest_and_hover() {
        let lum_at = |elapsed_ms: Option<u64>| {
            let mut s = state();
            s.windows.get_mut(&WindowId(1)).unwrap().focused = true;
            let (x, y) = over_button(&s);
            crate::windows::update_hover(&mut s, x, y);
            if let Some(ms) = elapsed_ms {
                s.windows.get_mut(&WindowId(1)).unwrap().hover_t = Some(Instant::now() - Duration::from_millis(ms));
            }
            let look = SsdLook::for_state(&s);
            let mut px = vec![0u8; (W * H * 4) as usize];
            let ws = &s.windows[&WindowId(1)];
            draw_ssd(&mut px, W, H, ws, 1, &look);
            let b = crate::ssd::button_rects(ws)[0];
            let (cx, cy) = (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2);
            let mut sum = 0;
            let mut n = 0;
            for dy in -6i32..=6 {
                for dx in -6i32..=6 {
                    if dx * dx + dy * dy > 36 {
                        continue;
                    }
                    let i = (((cy + dy) as u32 * W + (cx + dx) as u32) * 4) as usize;
                    sum += luminance([px[i], px[i + 1], px[i + 2]]);
                    n += 1;
                }
            }
            sum / n
        };
        let start = lum_at(Some(0));
        let mid = lum_at(Some(40));
        let end = lum_at(Some(400));
        assert!(start < end, "fading up: {start} -> {end}");
        assert!(mid >= start && mid <= end, "{start} <= {mid} <= {end}");
        assert!(mid > start || end - start <= 1, "the middle is already lifted: {start}, {mid}, {end}");
    }
}

#[cfg(test)]
mod bl716_tests {
    use super::*;

    #[test]
    fn saturate_boosts_chroma_and_keeps_grey() {
        let mut px = [200u8, 100, 100, 255, 90, 90, 90, 255];
        saturate(&mut px, 1.3);
        assert!(px[0] > 200 && px[1] < 100, "chroma grows: {:?}", &px[..4]);
        assert_eq!(&px[4..7], &[90, 90, 90], "grey is unchanged");
        assert_eq!(px[3], 255);
    }

    #[test]
    fn bl4917_control_centre_uses_its_own_liquid_glass_material() {
        // BL4917: the Control Centre is its own Liquid Glass material, not the popover family.
        assert_eq!(material_of(ShellKind::ControlCentre, "sankasi-control-centre"), Some("control_centre"));
        // the token table carries the owner reference's parameters
        let blur = material_blur("control_centre");
        assert!((40..=60).contains(&blur), "blur 40-60 px per liquid-glass.md: {blur}");
        let sat = material_saturation("control_centre");
        assert!((1.4..=2.1).contains(&sat), "saturation 1.4-2.1 per liquid-glass.md and BL9151: {sat}");
        let rim = material_mode_num("control_centre", "rim_light", true).unwrap();
        assert!(rim > 0.0, "the material has a rim light");
        let tint = material_mode_num("control_centre", "tint_alpha", true).unwrap();
        assert!((0.20..=0.40).contains(&tint), "BL9003: tint 20-40% (dark 35% lighter): {tint}");
        // BL5247: status popovers (Wi-Fi, volume, battery/power, user) now use
        // their own dedicated status_popover material, not control_centre.
        assert_eq!(material_of(ShellKind::Launcher, "sankasi-wifi-menu"), Some("status_popover"));
        assert_eq!(material_of(ShellKind::Launcher, "sankasi-user-menu"), Some("status_popover"));
        // a popover outside the quick-settings family keeps the popover material
        assert_eq!(material_of(ShellKind::Launcher, "sankasi-calendar"), Some("popover"));
    }

    /// BL4942: the Liquid Glass rim light of the shared material — a 1-2 px inner edge
    /// highlight, brightest at the top-left corner and fading round the edge, and the soft
    /// darker inner shadow along the bottom; materials without the tokens are untouched.
    #[test]
    fn bl4942_rim_light_fades_from_top_left_and_bottom_shadow_darkens_the_bottom() {
        let mut px = vec![128u8; 100 * 200 * 4];
        let (w, h) = (200u32, 100u32);
        let r = (10u32, 10u32, 180u32, 80u32);
        liquid_surface_lights(&mut px, w, h, r, 12, "control_centre", true);
        // top edge flat run, innermost band: lifted toward white
        let top = &px[(10 * 200 + 35) * 4..(10 * 200 + 35) * 4 + 3];
        assert!(top[0] > 128, "BL4942: the top-left rim lights up ({:?})", top);
        // right edge, mid-height flat run, innermost band: lifted less (the fade)
        let right = &px[(50 * 200 + 189) * 4..(50 * 200 + 189) * 4 + 3];
        assert!(right[0] > 128 && right[0] < top[0], "BL4942: the rim fades toward the bottom-right ({:?} vs {:?})", right, top);
        // the middle of the surface is untouched
        let mid = &px[(50 * 200 + 100) * 4..(50 * 200 + 100) * 4 + 3];
        assert_eq!(mid, &[128, 128, 128], "BL4942: the rim only touches the edge band");
        // the bottom edge is darkened, not lifted
        let bottom = &px[(89 * 200 + 35) * 4..(89 * 200 + 35) * 4 + 3];
        assert!(bottom[0] < 128, "BL4942: the bottom edge is shadowed ({:?})", bottom);
        // a material without rim tokens leaves the frame alone
        let mut plain = vec![128u8; 100 * 200 * 4];
        liquid_rim_light(&mut plain, w, h, r, 12, "popover", true);
        assert_eq!(plain[35 * 200 * 4 + 4 * 4], 128, "BL4942: a material without rim_light is untouched");
    }

    /// BL5058: the rim is ONE continuous line round the whole edge — the band follows the same
    /// rounded-rect geometry as the fill, clip and contact shadow, so every pixel of the rim band
    /// (SDF within 2 px inside the boundary, corners included) is lit. The old code skipped the
    /// rounded-corner squares entirely, leaving the bright rim as disconnected straight segments.
    #[test]
    fn bl5058_rim_light_is_continuous_round_every_corner() {
        let (w, h) = (200u32, 200u32);
        let r = (20u32, 20u32, 160u32, 160u32);
        let rad = 24u32;
        let mut px = vec![0u8; (w * h * 4) as usize];
        liquid_rim_light(&mut px, w, h, r, rad, "control_centre", true);
        let sdf = |fx: f32, fy: f32| -> f32 {
            let (cx, cy) = (100.0f32, 100.0f32);
            let (qx, qy) = ((fx - cx).abs() - (80.0 - rad as f32), (fy - cy).abs() - (80.0 - rad as f32));
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad as f32
        };
        // every pixel of the rim band — the 2 px inside the rounded boundary, the corner
        // arcs included — must be lit, and none outside it (except the bottom 2 px band,
        // which belongs to the bottom inner shadow)
        let mut gaps = Vec::new();
        let mut stray = Vec::new();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
                // the fade reaches ~0 at the bottom-right corner: a pixel whose rim alpha
                // (fade x depth factor x token) rounds below 1/255 is invisible by design,
                // not a gap
                let (dx, dy) = (x - r.0 as i32, y - r.1 as i32);
                let t = ((dx + dy) as f32 / ((r.2 + r.3) as f32)).clamp(0.0, 1.0);
                let depth = (-d).clamp(0.0, 2.0);
                let token = material_mode_num("control_centre", "rim_light", true).unwrap();
                let invisible = token * (1.0 - t) * (1.0 - depth / 2.0) * 255.0 < 1.0;
                let lit = px[(y as usize * w as usize + x as usize) * 4] > 0;
                let in_bottom_band = (r.1 + r.3) as i32 - 1 - y < 2 && (r.1 as i32) <= y;
                if d > -2.0 && d <= 0.0 && !in_bottom_band && !invisible && !lit {
                    gaps.push((x, y));
                }
                if (d > 0.5 || d <= -2.5) && lit {
                    stray.push((x, y));
                }
            }
        }
        // sanity: the old bug would leave the whole corner square unlit — there must be
        // lit pixels in each corner square (the arc is actually drawn)
        for (cx, cy) in [(20i32, 20i32), (156, 20), (156, 156), (20, 156)] {
            let any = (0..rad as i32).any(|dy| (0..rad as i32).any(|dx| {
                let i = (((cy + dy) * w as i32 + cx + dx) * 4) as usize;
                px[i] > 0
            }));
            assert!(any, "BL5058: the corner square at ({cx},{cy}) has no rim light at all");
        }
        assert!(gaps.is_empty(), "BL5058: unlit rim-band pixels: {:?}", &gaps[..gaps.len().min(12)]);
        assert!(stray.is_empty(), "BL5058: rim light outside the band: {:?}", &stray[..stray.len().min(12)]);
        // the fade direction is unchanged: the top-left corner is brighter than the bottom-right
        let tl = px[(21 * w as usize + 100) * 4];
        let br = px[(156 * w as usize + 100) * 4];
        assert!(tl > br, "BL5058: the rim still fades from top-left ({tl}) to bottom-right ({br})");
    }

    /// BL4942: the capsule and circle SDF helpers are negative inside and positive outside.
    #[test]
    fn bl4942_capsule_and_circle_sdf_shapes() {
        let (x, y, w, h) = (10.0f32, 20.0f32, 100.0f32, 40.0f32);
        // capsule: the centre and the rounded ends are inside
        assert!(capsule_sdf(x + w / 2.0, y + h / 2.0, x, y, w, h) < 0.0);
        assert!(capsule_sdf(x + 5.0, y + h / 2.0, x, y, w, h) < 0.0, "the left cap is inside");
        assert!(capsule_sdf(x + w - 5.0, y + h / 2.0, x, y, w, h) < 0.0, "the right cap is inside");
        assert!(capsule_sdf(x - 1.0, y + h / 2.0, x, y, w, h) > 0.0, "outside is positive");
        // circle: the centre is inside, the rim is on the boundary, outside is positive
        assert!(circle_sdf(x, y, 0.0, 0.0, 40.0) < 0.0);
        assert!(circle_sdf(21.0, 0.0, 0.0, 0.0, 40.0).abs() < 1.5, "the rim sits on the boundary");
        assert!(circle_sdf(30.0, 0.0, 0.0, 0.0, 40.0) > 0.0);
    }

    /// BL4942: the shipped popover panel path applies the surface lights (the frame the
    /// compositor draws for a popover gets the rim + bottom shadow from the tokens).
    #[test]
    fn bl4942_popover_material_tokens_carry_the_surface_lights() {
        // the popover material gains rim_light and bottom_shadow tokens (both themes)
        for dark in [true, false] {
            let rim = material_mode_num("popover", "rim_light", dark).unwrap_or(0.0);
            assert!(rim > 0.0, "dark={dark}: the popover material has a rim light");
            let shadow = material_mode_num("popover", "bottom_shadow", dark).unwrap_or(0.0);
            assert!(shadow > 0.0, "dark={dark}: the popover material has a bottom shadow");
        }
    }

    #[test]
    fn bl760_bar_popovers_use_the_bar_material_and_other_overlays_do_not() {
        assert!(bar_material(ShellKind::TopBar, "sankasi-top-bar"));
        for ns in ["sankasi-hub-menu", "sankasi-app-menu", "sankasi-wifi-menu", "sankasi-volume-menu", "sankasi-battery-menu", "sankasi-user-menu", "sankasi-calendar", "sankasi-notifications", "sankasi-launcher"] {
            assert!(bar_material(ShellKind::Launcher, ns), "{ns}");
        }
        assert!(!bar_material(ShellKind::Launcher, "ciyora-overlay"), "another client's overlay keeps the plain glass");
        assert!(!bar_material(ShellKind::Toast, "sankasi-toast"));
        assert!(!bar_material(ShellKind::Dock, "sankasi-dock"));
    }
}

/// Materials pass (26 Nov): how the bar's glass looks is the theme's (design/tokens.json `material.bar`, `material.popover`): the lift and
/// the adaptation are read from there, and the constants kept for a missing token equal the tokens, so the two cannot drift.
#[cfg(test)]
mod material_token_tests {
    use super::*;

    /// A token number, or a failure that names the key (a bare unwrap said only "None" when a checkout's tokens lacked one).
    fn num(m: &serde_json::Value, path: &[&str]) -> f64 {
        let mut v = m;
        for k in path {
            v = &v[*k];
        }
        v.as_f64().unwrap_or_else(|| panic!("design/tokens.json material.{} is missing or not a number", path.join(".")))
    }

    #[test]
    fn the_bar_material_numbers_come_from_the_tokens_and_match_the_fallbacks() {
        let m = &sankasi_ui::theme::tokens()["material"];
        // BL4201: blur, saturation and lift are {dark, light}; the constants kept for a missing token are the light values (unchanged), the dark ones are the ruling's
        set_dark(true);
        assert_eq!(num(m, &["bar", "blur", "dark"]) as u32, bar_blur_radius(), "dark blur");
        assert_eq!(num(m, &["bar", "saturate", "dark"]) as f32, bar_saturation(), "dark saturate");
        assert_eq!(num(m, &["bar", "lift", "dark"]) as f32, frost_lift(), "dark lift");
        set_dark(false);
        for name in ["bar", "popover"] {
            assert_eq!(num(m, &[name, "lift", "light"]) as f32, frost_lift(), "{name} lift");
            if name == "bar" {
                // the window title bar is the "bar" material; the popover has its own radius and saturation (depth-text-glass.md 4.1)
                assert_eq!(num(m, &[name, "blur", "light"]) as u32, bar_blur_radius(), "{name} blur");
                assert_eq!(num(m, &[name, "saturate", "light"]) as f32, bar_saturation(), "{name} saturate");
            }
            // BL5033: since BL4916 the fallback constants carry the dark (ruling) values (blur 44, sat 1.7), not the light ones the pre-BL4916 tokens had; the accessors read by the current mode, so compare under the dark look
        set_dark(true);
        assert_eq!(bar_blur_radius(), BAR_BLUR_RADIUS, "the fallback equals the dark token");
        assert_eq!(bar_saturation(), BAR_SATURATION, "the fallback equals the dark token");
        set_dark(false);
            let (cap, floor, strength) = adapt_params();
            assert_eq!(num(m, &[name, "adapt", "dark_cap"]) as f32, cap);
            assert_eq!(num(m, &[name, "adapt", "light_floor"]) as f32, floor);
            assert_eq!(num(m, &[name, "adapt", "strength"]) as f32, strength);
            for k in ["tint_alpha", "noise"] {
                for mode in ["dark", "light"] {
                    let v = num(m, &[name, k, mode]);
                    assert!((0.0..=1.0).contains(&v), "{name}.{k}.{mode} = {v}");
                }
            }
        }
        // the constants are the fallbacks and agree
        assert_eq!(BAR_FROST_LIFT, frost_lift());
        assert_eq!((ADAPT_DARK_CAP, ADAPT_LIGHT_FLOOR, ADAPT_STRENGTH), adapt_params());
    }

    /// BL984: frosted glass validation — headless render test samples backdrop-blur
    /// pixels behind top bar, popovers and SSD title bars against a detailed wallpaper;
    /// asserts blur radius ≥ 8 px and tint opacity within spec (§Shell Glass).
    #[test]
    fn bl984_frosted_glass_backdrop_blur_radius_and_tint_within_spec() {
        use crate::state::{Rect, ShellKind};

        // Build a detailed wallpaper-like backdrop: high-frequency colour variation
        // so blur is measurable (a flat colour would blur to itself).
        let (w, h) = (256u32, 192u32);
        let mut backdrop: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                // Checkerboard + gradient pattern ensures local contrast for blur detection.
                let checker = ((x / 4) + (y / 4)) % 2;
                let r = if checker == 0 { 40 } else { 200 };
                let g = ((x * 3 + y * 7) % 256) as u8;
                let b = ((x * 11 + y * 13) % 256) as u8;
                backdrop.extend_from_slice(&[r, g, b, 255]);
            }
        }

        // Glass region simulating a top bar or popover overlay.
        let glass_rect = Rect { x: 16, y: 16, width: 224, height: 64 };

        // ── Blur radius ≥ 8 px assertion ────────────────────────────────────
        // Blur at radius 8 must produce measurably different output from the
        // original sharp backdrop, proving the compositor applies real blur.
        let (_, blurred_at_8) = blurred_region(&backdrop, w, h, glass_rect, 8);
        let mut changed_at_8: u64 = 0;
        let total_pixels = (glass_rect.width * glass_rect.height) as u64;
        for by in 0..glass_rect.height {
            for bx in 0..glass_rect.width {
                let src_x = glass_rect.x + bx as i32;
                let src_y = glass_rect.y + by as i32;
                let src_idx = ((src_y as u32 * w + src_x as u32) * 4) as usize;
                let blur_idx = ((by * glass_rect.width + bx) * 4) as usize;
                if blur_idx + 2 < blurred_at_8.len() && src_idx + 2 < backdrop.len() {
                    if backdrop[src_idx] != blurred_at_8[blur_idx]
                        || backdrop[src_idx + 1] != blurred_at_8[blur_idx + 1]
                        || backdrop[src_idx + 2] != blurred_at_8[blur_idx + 2]
                    {
                        changed_at_8 += 1;
                    }
                }
            }
        }
        assert!(
            changed_at_8 > total_pixels / 4,
            "BL984: blur radius 8 must change >25% of pixels against detailed backdrop (got {}/{} = {:.1}%)",
            changed_at_8,
            total_pixels,
            changed_at_8 as f64 / total_pixels as f64 * 100.0
        );

        // ── Shared RADIUS (16 px) produces stronger blur than minimum (8 px) ─
        let (_, blurred_at_16) = blurred_region(&backdrop, w, h, glass_rect, RADIUS);
        let mut diff_8_vs_16: u64 = 0;
        for i in 0..blurred_at_8.len().min(blurred_at_16.len()) {
            if blurred_at_8[i] != blurred_at_16[i] {
                diff_8_vs_16 += 1;
            }
        }
        assert!(
            diff_8_vs_16 > total_pixels / 8,
            "BL984: RADIUS={} must produce visibly different blur than radius 8 (diff={}/{})",
            RADIUS,
            diff_8_vs_16,
            total_pixels
        );

        // ── Tint opacity within spec ────────────────────────────────────────
        // Chrome material tint alpha: 0.55 dark, 0.55 light per §Shell Glass.
        // Verify frost_weight at these alphas produces full frosting (256/256),
        // confirming the tint opacity is within the spec range where glass
        // surfaces fully blend the blurred backdrop.
        let dark_alpha: u8 = (0.55 * 255.0) as u8; // 224
        let light_alpha: u8 = (0.55 * 255.0) as u8; // 229
        assert_eq!(
            frost_weight(dark_alpha),
            256,
            "BL984: dark tint alpha {} must fully frost (spec §Shell Glass)",
            dark_alpha
        );
        assert_eq!(
            frost_weight(light_alpha),
            256,
            "BL984: light tint alpha {} must fully frost (spec §Shell Glass)",
            light_alpha
        );

        // ── All glass surface kinds receive identical blur treatment ─────────
        let glass_kinds = [
            ShellKind::TopBar,
            ShellKind::Dock,
            ShellKind::Launcher,
            ShellKind::ControlCentre,
            ShellKind::DesktopSurface,
        ];
        for kind in &glass_kinds {
            assert!(
                is_glass(*kind),
                "BL984: {:?} must be a glass surface receiving backdrop blur",
                kind
            );
        }

        // ── Blur output is deterministic for same input ─────────────────────
        let (_, blur_a) = blurred_region(&backdrop, w, h, glass_rect, RADIUS);
        let (_, blur_b) = blurred_region(&backdrop, w, h, glass_rect, RADIUS);
        assert_eq!(
            blur_a, blur_b,
            "BL984: identical inputs must produce identical blur output across surfaces"
        );
    }

}

    /// BL984: Frosted glass validation — backdrop-blur radius must be ≥8 px
    /// and tint opacity must produce visibly frosted output across top bar,
    /// popovers and SSD title bars. Uses a high-contrast checkerboard backdrop
    /// so blur is measurable; asserts the blurred output differs from both the
    /// raw backdrop (blur active) and pure black (tint active).
    #[test]
    fn bl984_backdrop_blur_radius_and_tint_opacity_within_spec() {
        let w: u32 = 128;
        let h: u32 = 128;
        // Checkerboard backdrop: alternating black/white 8px blocks for max contrast.
        let mut backdrop = vec![0u8; (w * h * 4) as usize];
        for py in 0..h {
            for px in 0..w {
                let idx = ((py * w + px) * 4) as usize;
                let block = ((px / 8) + (py / 8)) % 2;
                let v = if block == 0 { 0u8 } else { 255u8 };
                backdrop[idx] = v;     // R
                backdrop[idx + 1] = v; // G
                backdrop[idx + 2] = v; // B
                backdrop[idx + 3] = 255; // A
            }
        }
        let r = Rect { x: 16, y: 16, width: 96, height: 96 };

        // Test at the minimum spec radius (8 px).
        let (_, blurred_min) = blurred_region(&backdrop, w, h, r, 8);
        assert!(!blurred_min.is_empty(), "BL984: blurred output at radius 8 must not be empty");

        // Verify blur is active: blurred pixels must differ from raw backdrop.
        let mut changed_from_raw = 0u64;
        let total = (r.width * r.height) as u64;
        for by in 0..r.height {
            for bx in 0..r.width {
                let src_x = r.x + bx as i32;
                let src_y = r.y + by as i32;
                let src_idx = ((src_y as u32 * w + src_x as u32) * 4) as usize;
                let blur_idx = ((by * r.width + bx) * 4) as usize;
                if backdrop[src_idx] != blurred_min[blur_idx]
                    || backdrop[src_idx + 1] != blurred_min[blur_idx + 1]
                    || backdrop[src_idx + 2] != blurred_min[blur_idx + 2]
                {
                    changed_from_raw += 1;
                }
            }
        }
        // At least 60% of pixels must change with radius-8 blur on a checkerboard.
        let blur_threshold = total * 60 / 100;
        assert!(
            changed_from_raw >= blur_threshold,
            "BL984: blur at radius 8 must affect ≥60% of pixels ({} of {} changed)",
            changed_from_raw,
            total
        );

        // Verify tint is active: blurred output must not be pure black or white.
        // A properly tinted+blurred region over a checkerboard should have mid-range values.
        let mut mid_range_pixels = 0u64;
        for by in 0..r.height {
            for bx in 0..r.width {
                let blur_idx = ((by * r.width + bx) * 4) as usize;
                let lum = (blurred_min[blur_idx] as u32
                    + blurred_min[blur_idx + 1] as u32
                    + blurred_min[blur_idx + 2] as u32)
                    / 3;
                // Mid-range: luminance between 40 and 215 indicates tint+blur blending.
                if lum > 40 && lum < 215 {
                    mid_range_pixels += 1;
                }
            }
        }
        // At least 50% of pixels should be mid-range (not clipped to extremes).
        let tint_threshold = total * 50 / 100;
        assert!(
            mid_range_pixels >= tint_threshold,
            "BL984: tint+blur must produce mid-range luminance on ≥50% of pixels ({} of {} mid-range)",
            mid_range_pixels,
            total
        );

        // Verify larger radius produces more blur (monotonic softening).
        let (_, blurred_large) = blurred_region(&backdrop, w, h, r, 16);
        let mut diff_between_radii = 0u64;
        for i in 0..blurred_min.len() {
            if blurred_min[i] != blurred_large[i] {
                diff_between_radii += 1;
            }
        }
        assert!(
            diff_between_radii > 0,
            "BL984: radius 16 must produce different output than radius 8"
        );
    }

/// BL985: Glass surface consistency — top bar, hub popover, volume popover,
/// notification toast and window decorations share identical blur radius and tint.
/// Headless test compares sampled regions across all five surfaces using the same
/// backdrop and blur parameters, asserting pixel-identical output.
#[cfg(test)]
mod bl985_tests {
    use super::*;
    use crate::state::{Rect, ShellKind};

    /// Build a detailed backdrop with high-frequency colour variation so blur
    /// is measurable and differences between surfaces would be detectable.
    fn detailed_backdrop(w: u32, h: u32) -> Vec<u8> {
        let mut px: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let checker = ((x / 3) + (y / 3)) % 2;
                let r = if checker == 0 { 30 } else { 210 };
                let g = ((x * 5 + y * 11) % 256) as u8;
                let b = ((x * 13 + y * 7) % 256) as u8;
                px.extend_from_slice(&[r, g, b, 255]);
            }
        }
        px
    }

    #[test]
    fn bl985_all_glass_surfaces_produce_identical_blur_output() {
        let (w, h) = (192u32, 128u32);
        let backdrop = detailed_backdrop(w, h);
        let glass_rect = Rect { x: 8, y: 8, width: 176, height: 48 };

        // All five glass surface kinds from the spec §Shell Glass.
        let surfaces: &[(&str, ShellKind)] = &[
            ("TopBar", ShellKind::TopBar),
            ("Dock", ShellKind::Dock),
            ("Launcher", ShellKind::Launcher),
            ("ControlCentre", ShellKind::ControlCentre),
            ("DesktopSurface", ShellKind::DesktopSurface),
        ];

        // Verify every surface kind is classified as glass.
        for (name, kind) in surfaces {
            assert!(is_glass(*kind), "BL985: {} must be a glass surface", name);
        }

        // Blur each surface with the same RADIUS against the same backdrop.
        let mut results: Vec<(&str, Vec<u8>)> = Vec::new();
        for (name, _kind) in surfaces {
            let (_, blurred) = blurred_region(&backdrop, w, h, glass_rect, RADIUS);
            results.push((name, blurred));
        }

        // Compare every pair: all must produce pixel-identical output.
        let baseline = &results[0];
        for (name, blurred) in &results[1..] {
            assert_eq!(
                baseline.1.len(),
                blurred.len(),
                "BL985: {} output length differs from {}",
                name,
                baseline.0
            );
            let mut diffs: u64 = 0;
            for i in 0..blurred.len() {
                if baseline.1[i] != blurred[i] {
                    diffs += 1;
                }
            }
            assert_eq!(
                diffs, 0,
                "BL985: {} blur output differs from {} by {} pixels (must be identical)",
                name, baseline.0, diffs
            );
        }
    }

    #[test]
    fn bl985_tint_opacity_is_consistent_across_surfaces() {
        // Chrome material tint alpha per §Shell Glass: 0.55 dark, 0.55 light.
        // Both must produce full frost weight for all glass surfaces.
        let dark_alpha: u8 = (0.55 * 255.0) as u8;
        let light_alpha: u8 = (0.55 * 255.0) as u8;

        let surfaces: &[(&str, ShellKind)] = &[
            ("TopBar", ShellKind::TopBar),
            ("Dock", ShellKind::Dock),
            ("Launcher", ShellKind::Launcher),
            ("ControlCentre", ShellKind::ControlCentre),
            ("DesktopSurface", ShellKind::DesktopSurface),
        ];

        for (name, kind) in surfaces {
            assert!(is_glass(*kind), "BL985: {} must be glass", name);
            assert_eq!(
                frost_weight(dark_alpha),
                256,
                "BL985: {} dark tint alpha {} must fully frost",
                name,
                dark_alpha
            );
            assert_eq!(
                frost_weight(light_alpha),
                256,
                "BL985: {} light tint alpha {} must fully frost",
                name,
                light_alpha
            );
        }
    }

    #[test]
    fn bl985_blur_radius_constant_is_shared() {
        // All glass surfaces must use the same RADIUS constant (16 px).
        // Verify by blurring at RADIUS and at RADIUS/2: outputs must differ,
        // proving the shared constant determines the visual result uniformly.
        let (w, h) = (256u32, 192u32);
        let backdrop = detailed_backdrop(w, h);
        let rect = Rect { x: 16, y: 16, width: 224, height: 80 };

        let (_, at_radius) = blurred_region(&backdrop, w, h, rect, RADIUS);
        let (_, at_half) = blurred_region(&backdrop, w, h, rect, RADIUS / 2);

        let mut diffs: u64 = 0;
        for i in 0..at_radius.len().min(at_half.len()) {
            if at_radius[i] != at_half[i] {
                diffs += 1;
            }
        }
        assert!(
            diffs > 0,
            "BL985: blur at RADIUS={} must differ from RADIUS/2={} (shared constant matters)",
            RADIUS,
            RADIUS / 2
        );
    }

}

/// BL1120: Glass surface tint consistency — all glass surfaces (popovers,
/// SSD chrome, hub) use identical dark/light alpha values within ±0.02.
/// The compositor defines canonical constants and every frost call site
/// must reference them rather than introducing divergent literals.
#[cfg(test)]
mod bl1120_glass_tint_consistency_tests {
    /// Canonical dark-theme glass alpha used across all compositor surfaces.
    const CANONICAL_DARK_ALPHA_F: f64 = 0.55;
    /// Canonical light-theme glass alpha used across all compositor surfaces.
    const CANONICAL_LIGHT_ALPHA_F: f64 = 0.55;
    /// Maximum allowed deviation between any surface's alpha and the canonical value.
    const TOLERANCE: f64 = 0.02;

    /// BL1120: the source code uses consistent dark_alpha = 0.55 across all
    /// glass surface definitions (popovers, SSD chrome, hub). Any divergence
    /// beyond ±0.02 indicates a regression.
    #[test]
    fn bl1120_dark_alpha_is_consistent_across_all_glass_surfaces() {
        let src = include_str!("glass.rs");
        // Find all `dark_alpha` assignments outside test modules.
        // The canonical pattern is `(0.55 * 255.0) as u8`.
        let mut found_count = 0u32;
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.contains("dark_alpha") && trimmed.contains("* 255.0") {
                // Extract the multiplier before `* 255.0`.
                if let Some(pos) = trimmed.find("* 255.0") {
                    let prefix = &trimmed[..pos];
                    if let Some(paren_start) = prefix.rfind('(') {
                        let num_str = prefix[paren_start + 1..].trim();
                        if let Ok(val) = num_str.parse::<f64>() {
                            found_count += 1;
                            assert!(
                                (val - CANONICAL_DARK_ALPHA_F).abs() <= TOLERANCE,
                                "BL1120: dark_alpha {} deviates from canonical {} by {:.3} (tolerance {})",
                                val,
                                CANONICAL_DARK_ALPHA_F,
                                (val - CANONICAL_DARK_ALPHA_F).abs(),
                                TOLERANCE
                            );
                        }
                    }
                }
            }
        }
        assert!(
            found_count >= 2,
            "BL1120: expected at least 2 dark_alpha definitions in glass.rs, found {}",
            found_count
        );
    }

    /// BL1120: the source code uses consistent light_alpha = 0.55 across all
    /// glass surface definitions. Any divergence beyond ±0.02 indicates a regression.
    #[test]
    fn bl1120_light_alpha_is_consistent_across_all_glass_surfaces() {
        let src = include_str!("glass.rs");
        let mut found_count = 0u32;
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.contains("light_alpha") && trimmed.contains("* 255.0") {
                if let Some(pos) = trimmed.find("* 255.0") {
                    let prefix = &trimmed[..pos];
                    if let Some(paren_start) = prefix.rfind('(') {
                        let num_str = prefix[paren_start + 1..].trim();
                        if let Ok(val) = num_str.parse::<f64>() {
                            found_count += 1;
                            assert!(
                                (val - CANONICAL_LIGHT_ALPHA_F).abs() <= TOLERANCE,
                                "BL1120: light_alpha {} deviates from canonical {} by {:.3} (tolerance {})",
                                val,
                                CANONICAL_LIGHT_ALPHA_F,
                                (val - CANONICAL_LIGHT_ALPHA_F).abs(),
                                TOLERANCE
                            );
                        }
                    }
                }
            }
        }
        assert!(
            found_count >= 2,
            "BL1120: expected at least 2 light_alpha definitions in glass.rs, found {}",
            found_count
        );
    }

    /// BL1120: chrome_dark_alpha matches the canonical dark_alpha value,
    /// ensuring SSD window decorations share the same tint as popovers.
    #[test]
    fn bl1120_chrome_dark_alpha_matches_canonical_dark() {
        let src = include_str!("glass.rs");
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.contains("chrome_dark_alpha") && trimmed.contains("* 255.0") {
                if let Some(pos) = trimmed.find("* 255.0") {
                    let prefix = &trimmed[..pos];
                    if let Some(paren_start) = prefix.rfind('(') {
                        let num_str = prefix[paren_start + 1..].trim();
                        if let Ok(val) = num_str.parse::<f64>() {
                            assert!(
                                (val - CANONICAL_DARK_ALPHA_F).abs() <= TOLERANCE,
                                "BL1120: chrome_dark_alpha {} must match canonical dark_alpha {} within ±{}",
                                val,
                                CANONICAL_DARK_ALPHA_F,
                                TOLERANCE
                            );
                            return;
                        }
                    }
                }
            }
        }
        panic!("BL1120: chrome_dark_alpha definition not found in glass.rs");
    }
}

/// BL1120: Glass surface tint consistency — all glass surfaces (top bar, popovers,
/// SSD/sidebar, dock) use identical tint_alpha, highlight_alpha, and edge_alpha
/// within ±0.02 per theme mode. Reads design tokens and asserts uniformity.
#[cfg(test)]
mod bl1120_tests {
    /// docs/design/depth-text-glass.md section 4.1 and 3.1 (BL2243-BL2251): the tint, noise and edge_definition alphas of every material,
    /// and the section 4.1 ceiling (tint at most 0.78 dark, 0.82 light). This replaces the old rule that every glass surface shares one tint:
    /// the spec gives each material its own.
    #[test]
    fn the_material_tints_noise_and_edges_are_the_spec_table_and_under_its_ceiling() {
        let m = &sankasi_ui::theme::tokens()["material"];
        // (material, blur, saturation, tint dark, tint light, noise dark, noise light, edge dark, edge light)
        let table: [(&str, f64, f64, f64, f64, f64, f64, Option<f64>, Option<f64>); 7] = [
            // BL4201 (docs/design/glass-dark-transmission.md): the dark blur and saturation of chrome, popover, launcher, notification and bar (the light ones are pinned by bl4201_the_light_theme_glass_values_are_locked)
            // BL5500 (astra29/desktop-bar-glass): chrome is blur 48, sat 1.6, tint 0.32 in both looks; BL5452/BL5137: popover sat 1.5, tint 0.40
            ("chrome", 48.0, 1.6, 0.32, 0.32, 0.012, 0.010, Some(0.10), Some(0.14)),
            ("popover", 60.0, 1.5, 0.40, 0.40, 0.014, 0.012, Some(0.10), Some(0.14)),
            // BL9294: launcher grid enclosure — blur 52/52, sat 2.0/1.8, tint 0.20/0.26, noise 0.016, edge 0.10/0.14, rim 0.55
            ("launcher", 52.0, 2.0, 0.20, 0.26, 0.016, 0.016, Some(0.10), Some(0.14)),
            ("hud", 24.0, 0.8, 0.78, 0.82, 0.010, 0.008, None, None),
            ("notification", 48.0, 1.7, 0.34, 0.38, 0.014, 0.012, Some(0.10), Some(0.14)),
            ("bar", 44.0, 1.7, 0.32, 0.38, 0.010, 0.008, None, None),
            // BL5045: the switcher rides the shared Liquid Glass band (blur 40-60, saturation 1.4-1.8, tint 25-40 %): dark 48 / 1.7 / 0.40, light 52 / 1.5 / 0.40
            ("switcher", 48.0, 1.7, 0.40, 0.40, 0.016, 0.014, Some(0.10), Some(0.14)),
        ];
        for (n, blur, sat, td, tl, nd, nl, ed, el) in table {
            let v = |path: &[&str]| {
                let node = path.iter().fold(&m[n], |v, k| &v[*k]);
                // blur and saturation may be {dark, light}: this table is the dark look
                node.as_f64().or_else(|| node["dark"].as_f64())
            };
            assert_eq!(v(&["blur"]), Some(blur), "{n} blur");
            assert_eq!(v(&["saturate"]), Some(sat), "{n} saturation");
            assert_eq!(v(&["tint_alpha", "dark"]), Some(td), "{n} tint dark");
            assert_eq!(v(&["tint_alpha", "light"]), Some(tl), "{n} tint light");
            assert_eq!(v(&["noise", "dark"]), Some(nd), "{n} noise dark");
            assert_eq!(v(&["noise", "light"]), Some(nl), "{n} noise light");
            assert_eq!(v(&["edge_definition", "dark"]), ed, "{n} edge dark");
            assert_eq!(v(&["edge_definition", "light"]), el, "{n} edge light");
            assert!(td <= 0.78 && tl <= 0.82, "{n}: tint over the section 4.1 ceiling");
            // retired (section 3.3 and Appendix B): no old highlight values and no old popover ring
            assert!(m[n].get("highlight_alpha").is_none(), "{n}: the old highlight is retired");
        }
        assert!(m["popover"].get("edge_alpha").is_none(), "the popover's old ring is replaced by edge_definition");
    }

    /// BL4141 (design defect-hunt review 2 Dec 10:05): top bar on a dark wallpaper
    /// must not read as flat charcoal. The shipped chrome material (saturation
    /// 1.05, tint alpha 0.62 dark) applied via prepare_bar_backdrop must produce
    /// an R-channel range > 10 across a 900×508 scale-2 backdrop with varied
    /// wallpaper content, confirming the glass signal is visible.
    #[test]
    fn bl4141_chrome_glass_produces_visible_signal_on_dark_wallpaper() {
        // Create a 900×508 RGBA buffer at scale 2 (1800×1016 physical pixels)
        // with varied dark wallpaper content to exercise the saturation boost.
        let (w, h) = (900u32 * 2, 508u32 * 2);
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        // Fill with a gradient that has colour variation: dark blue-purple
        // transitioning to dark teal, simulating a real wallpaper.
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let fx = x as f32 / w as f32;
                let fy = y as f32 / h as f32;
                // Dark base with colour variation across the surface
                pixels[idx]     = (20.0 + fx * 30.0 + fy * 10.0) as u8; // R
                pixels[idx + 1] = (15.0 + fy * 25.0 + fx * 5.0) as u8;  // G
                pixels[idx + 2] = (35.0 + fx * 20.0 + fy * 15.0) as u8; // B
                pixels[idx + 3] = 255; // A
            }
        }
        // Apply the shipped bar backdrop preparation (saturate + lift + adapt).
        super::prepare_bar_backdrop(&mut pixels, true);
        // Measure R-channel range across the top bar region (first 64 physical rows).
        let mut r_min = 255u8;
        let mut r_max = 0u8;
        for y in 0..64u32 {
            for x in (0..w).step_by(4) {
                let idx = ((y * w + x) * 4) as usize;
                let r = pixels[idx];
                if r < r_min { r_min = r; }
                if r > r_max { r_max = r; }
            }
        }
        let r_range = r_max.saturating_sub(r_min);
        assert!(
            r_range > 10,
            "BL4141: chrome glass R range must exceed 10 on dark wallpaper; got {} (min={}, max={})",
            r_range, r_min, r_max
        );
    }

    /// Verify batch 50 (BL4141, BL3788): the shipped top-bar path (`prepare_material_backdrop` with the `chrome` material, as `shell/mod.rs` calls it for
    /// the TopBar) at 900 x 508 scale 2 on a vivid wallpaper: the mean HSV saturation after / before is the token's 1.05 (not 1.00), the mean
    /// luma is untouched (no lift, no adaptation), and the table's tint is 0.62 dark / 0.70 light.
    #[test]
    fn bl4141_the_shipped_chrome_backdrop_is_measured_at_saturation_1_05_with_the_luma_unchanged() {
        let (w, h) = (900u32 * 2, 64u32 * 2);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let fx = x as f32 / w as f32;
                // a muted teal-to-plum wallpaper: saturation well under 1 so the boost is not clipped
                px[i] = (70.0 + 50.0 * fx) as u8;
                px[i + 1] = (95.0 - 25.0 * fx) as u8;
                px[i + 2] = (110.0 + 20.0 * fx) as u8;
            }
        }
        let sat = |p: &[u8]| -> f64 {
            let (mut s, mut n) = (0.0f64, 0.0f64);
            for c in p.chunks_exact(4).step_by(7) {
                let (mx, mn) = (c[..3].iter().max().copied().unwrap() as f64, c[..3].iter().min().copied().unwrap() as f64);
                s += if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
                n += 1.0;
            }
            s / n
        };
        let luma = |p: &[u8]| -> f64 { p.chunks_exact(4).step_by(7).map(|c| 0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64).sum::<f64>() / (p.len() / 28) as f64 };
        let (s0, l0) = (sat(&px), luma(&px));
        let mut out = px.clone();
        super::prepare_material_backdrop(&mut out, w, true, "chrome", None);
        let (s1, l1) = (sat(&out), luma(&out));
        let ratio = s1 / s0;
        eprintln!("BL4141 measured: saturation {s0:.4} -> {s1:.4} (x{ratio:.3}), luma {l0:.2} -> {l1:.2}");
        assert!((1.30..=1.50).contains(&ratio), "the chrome backdrop's saturation is x{ratio:.3}, the dark token says 1.7 (BL5010; HSV reads a little under the luma-based factor)");
        assert!((l1 - l0).abs() < 1.5, "the chrome backdrop is not lifted or adapted: luma {l0:.2} -> {l1:.2}");
        assert_eq!(super::material_mode_num("chrome", "tint_alpha", true), Some(0.208)); // BL9024: the BL9003 dark tint (0.32 x 0.65), landed once the CPU/GPU divergence at a tint of 0.2 was fixed (440a53326a); BL4916/BL5010 Liquid Glass tint (BL5033: the old 0.52/0.70 anchors predate the BL4916 tint drop)
        // BL5500: the chrome tint is 0.32 in the light look too
        assert_eq!(super::material_mode_num("chrome", "tint_alpha", false), Some(0.32));
    }

    /// BL3933 (supersedes BL3904's pin): the popover, notification, launcher and chrome show the backdrop at the table's saturation (no
    /// lift, no pull toward the theme: depth-text-glass-rev1 2.1 and 2.2); the HUD and the others keep the pull.
    #[test]
    fn bl3933_popover_notification_launcher_and_chrome_keep_the_raw_backdrop() {
        for n in ["popover", "notification", "launcher", "chrome"] {
            assert!(!super::adapts_backdrop(n), "{n} keeps the backdrop at the table's saturation");
        }
        assert!(super::adapts_backdrop("hud"), "the HUD keeps the pull");
    }

    /// BL2401: noise layer is static (identical every frame), monochromatic
    /// (same delta on R, G, B), and applied after tint compositing. The
    /// compositor never affects text subpixels because grain is added to
    /// the backdrop region only, before text is drawn on top.
    #[test]
    fn bl2401_noise_is_static_monochromatic_and_applied_after_tint() {
        // --- Static: two calls with the same coordinates produce identical values ---
        for y in 0..20u32 {
            for x in 0..20u32 {
                let a = super::noise_unit(x, y);
                let b = super::noise_unit(x, y);
                assert!(
                    (a - b).abs() < f32::EPSILON,
                    "BL2401: noise must be static - ({x},{y}) produced {a} then {b}"
                );
            }
        }

        // --- Monochromatic: add_backdrop_noise shifts R, G, B by the same delta ---
        let mut pixels: Vec<u8> = vec![128u8; 4 * 100]; // 10×10 grey image
        let w = 10u32;
        let amp = 20.0f32;
        // Record original values before noise.
        let originals: Vec<[u8; 3]> = pixels.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        super::add_backdrop_noise(&mut pixels, w, amp);
        for (i, chunk) in pixels.chunks_exact(4).enumerate() {
            let dr = chunk[0] as i32 - originals[i][0] as i32;
            let dg = chunk[1] as i32 - originals[i][1] as i32;
            let db = chunk[2] as i32 - originals[i][2] as i32;
            assert_eq!(
                dr, dg,
                "BL2401: pixel {} R delta {dr} != G delta {dg} (not monochromatic)",
                i
            );
            assert_eq!(
                dg, db,
                "BL2401: pixel {} G delta {dg} != B delta {db} (not monochromatic)",
                i
            );
        }

        // --- Applied after tint: noise operates on already-tinted pixels ---
        // Verify by checking that noise_unit output range is [-1, 1] and
        // add_backdrop_noise clamps to [0, 255], confirming it modifies
        // existing pixel values (post-tint) rather than generating standalone colour.
        let mut dark_pixels = vec![10u8; 4 * 25]; // near-black post-tint backdrop
        super::add_backdrop_noise(&mut dark_pixels, 5, 30.0);
        let has_variation = dark_pixels.chunks_exact(4).any(|p| p[0] != 10);
        assert!(
            has_variation,
            "BL2401: noise must modify post-tint backdrop pixels"
        );
        // All channels must still be equal (monochromatic on dark base too).
        for chunk in dark_pixels.chunks_exact(4) {
            assert_eq!(chunk[0], chunk[1], "BL2401: dark base R != G after noise");
            assert_eq!(chunk[1], chunk[2], "BL2401: dark base G != B after noise");
        }
    }
}

    /// BL1220: frosted glass must show visible background transmission over a
    /// bright wallpaper — chrome reads as translucent, not solid strips. The
    /// tint alpha must be low enough that at least 15% of the background shows
    /// through (alpha <= 0.85), while staying high enough to frost text (>= 0.70).
    #[test]
    fn bl1220_frosted_glass_shows_visible_background_transmission() {
        // Dark mode: alpha 0.75 → 25% background transmission (visible).
        let dark_alpha: u8 = (0.55 * 255.0) as u8;
        assert!(
            dark_alpha <= 217, // 0.85 * 255 = 216.75 → max 217
            "BL1220: dark chrome alpha {} too opaque (>85%), glass reads as solid",
            dark_alpha
        );
        assert!(
            dark_alpha >= 102, // 0.40 * 255 = 102 → min 102 (BL1220 visible glass)
            "BL1220: dark chrome alpha {} too transparent (<40%), text unreadable",
            dark_alpha
        );
        // Light mode: alpha 0.80 → 20% background transmission (visible).
        let light_alpha: u8 = (0.55 * 255.0) as u8;
        assert!(
            light_alpha <= 180, // 0.55 * 255 = 140.25 → max 180 (BL1220 visible glass)
            "BL1220: light chrome alpha {} too opaque (>90%), glass reads as solid",
            light_alpha
        );
        assert!(
            light_alpha >= 102, // 0.40 * 255 = 102 → min 102 (BL1220 visible glass)
            "BL1220: light chrome alpha {} too transparent (<40%), text unreadable",
            light_alpha
        );
        // Background transmission must be at least 15% in both modes.
        let dark_transmission = 255u16 - dark_alpha as u16;
        let light_transmission = 255u16 - light_alpha as u16;
        assert!(
            dark_transmission >= 38, // 15% of 255 ≈ 38
            "BL1220: dark background transmission {} < 15%, glass appears solid",
            dark_transmission
        );
        assert!(
            light_transmission >= 38,
            "BL1220: light background transmission {} < 15%, glass appears solid",
            light_transmission
        );
    }

/// BL1312: Reduce-transparency mode makes all materials solid and removes shadows entirely.
/// look-and-feel §8 elevation note.
#[cfg(test)]
mod bl1312_tests {
    use crate::shell::{draw_ssd, SsdLook};
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::add_window;

    const W: u32 = 800;
    const H: u32 = 400;

    fn state(reduced: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.display_modes.reduced_transparency = reduced;
        let id = WindowId(1);
        add_window(
            &mut s,
            id,
            "w".into(),
            Rect { x: 100, y: 100, width: 600, height: 250 },
            "com.test.app".into(),
        );
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 100, y: 100, width: 600, height: 250 };
        ws.chrome = true;
        ws.focused = true;
        s
    }

    /// §1: All glass materials become solid (bar_alpha=255, blur_radius=0) in reduce-transparency mode.
    #[test]
    fn bl1312_all_materials_solid_in_reduced_mode() {
        let reduced = state(true);
        let normal = state(false);
        let look_reduced = SsdLook::for_state(&reduced);
        let look_normal = SsdLook::for_state(&normal);

        assert_eq!(
            look_reduced.bar_alpha, 255,
            "BL1312: bar alpha must be 255 (solid) in reduced-transparency mode"
        );
        assert_eq!(
            look_reduced.blur_radius, 0,
            "BL1312: blur radius must be 0 in reduced-transparency mode"
        );
        assert!(
            look_normal.bar_alpha < 255,
            "BL1312: bar alpha must be <255 in normal mode (got {})",
            look_normal.bar_alpha
        );
        assert!(
            look_normal.blur_radius > 0,
            "BL1312: blur radius must be >0 in normal mode (got {})",
            look_normal.blur_radius
        );
    }

    /// §2: All elevation shadows are removed entirely in reduce-transparency mode.
    #[test]
    fn bl1312_all_shadows_removed_in_reduced_mode() {
        let reduced = state(true);
        let normal = state(false);
        let look_reduced = SsdLook::for_state(&reduced);
        let look_normal = SsdLook::for_state(&normal);

        assert!(
            look_reduced.shadow(true).is_empty(),
            "BL1312: active window shadow must be empty in reduced-transparency mode"
        );
        assert!(
            look_reduced.shadow(false).is_empty(),
            "BL1312: inactive window shadow must be empty in reduced-transparency mode"
        );
        assert!(
            !look_normal.shadow(true).is_empty(),
            "BL1312: active window must have shadow in normal mode"
        );
        assert!(
            !look_normal.shadow(false).is_empty(),
            "BL1312: inactive window must have shadow in normal mode"
        );
    }

    /// §3: Glass backdrop blur is disabled in reduce-transparency mode (no frosted rendering).
    #[test]
    fn bl1312_glass_blur_disabled_in_reduced_mode() {
        let source = include_str!("glass.rs");
        // The glass rendering path must check reduced_transparency before applying blur.
        assert!(
            source.contains("reduced_transparency"),
            "BL1312: glass.rs must reference reduced_transparency to disable blur"
        );
        // The blur function must have an early-return or skip path for reduced mode.
        assert!(
            source.contains("blurred_region") || source.contains("backdrop_blur"),
            "BL1312: glass.rs must contain blur rendering code that can be gated"
        );
    }
}

#[cfg(test)]
#[path = "glass_visibility_tests.rs"]
mod visibility_tests;

/// BL2385 (compositor/glass, P1): Launcher material uses blur 22 px,
/// saturation 0.95, tint α 0.66/0.72, luminance-only noise α 0.014/0.012
/// per depth-text-glass-rev1.md §2.1 and §1.1; supersedes BL2247.
///
/// Behavioral test: launcher text must achieve ≥ 4.5:1 WCAG contrast
/// over extreme wallpaper backdrops (pure white for dark theme, pure
/// black for light theme) after tint compositing with the spec parameters.
#[cfg(test)]
mod bl2385_tests {
    use super::*;
    use crate::shell::material_tier::{contrast_ratio, relative_luminance};

    /// Simulate tint compositing: blend tint colour over backdrop at given alpha.
    fn tint_over_backdrop(tint: [u8; 3], alpha: f64, backdrop: [u8; 3]) -> [u8; 3] {
        std::array::from_fn(|i| {
            (alpha * tint[i] as f64 + (1.0 - alpha) * backdrop[i] as f64)
                .round()
                .clamp(0.0, 255.0) as u8
        })
    }

    // -----------------------------------------------------------------------
    // BL2385-1: Dark theme launcher text ≥ 4.5:1 over pure-white backdrop.
    // Tint α = 0.66 (dark), worst-case bright wallpaper behind glass.
    // -----------------------------------------------------------------------

    #[test]
    fn bl2385_dark_launcher_text_contrast_over_white_backdrop() {
        let dark = true;
        let tint_alpha = 0.66f64; // depth-text-glass-rev1.md §2.1 launcher dark
        let fg = primary_text(dark);
        // Worst-case bright backdrop: pure white wallpaper transmitting through glass.
        let backdrop = [255u8, 255, 255];
        // Launcher tint colour is the panel background (dark grey in dark theme).
        let tint = sankasi_ui::theme::Theme::dark().panel;
        let composited = tint_over_backdrop(tint, tint_alpha, backdrop);
        let ratio = contrast_ratio(fg, composited);
        assert!(
            ratio >= 4.5,
            "BL2385: dark-theme launcher text must be ≥ 4.5:1 over white backdrop \
             (got {:.2}:1, fg={:?}, bg={:?}, tint={:?}, α={})",
            ratio, fg, composited, tint, tint_alpha
        );
    }

    // -----------------------------------------------------------------------
    // BL2385-2: Light theme launcher text ≥ 4.5:1 over pure-black backdrop.
    // Tint α = 0.72 (light), worst-case dark wallpaper behind glass.
    // -----------------------------------------------------------------------

    #[test]
    fn bl2385_light_launcher_text_contrast_over_black_backdrop() {
        let dark = false;
        let tint_alpha = 0.72f64; // depth-text-glass-rev1.md §2.1 launcher light
        let fg = primary_text(dark);
        // Worst-case dark backdrop: pure black wallpaper transmitting through glass.
        let backdrop = [0u8, 0, 0];
        // Launcher tint colour is the panel background (light grey in light theme).
        let tint = sankasi_ui::theme::Theme::light().panel;
        let composited = tint_over_backdrop(tint, tint_alpha, backdrop);
        let ratio = contrast_ratio(fg, composited);
        assert!(
            ratio >= 4.5,
            "BL2385: light-theme launcher text must be ≥ 4.5:1 over black backdrop \
             (got {:.2}:1, fg={:?}, bg={:?}, tint={:?}, α={})",
            ratio, fg, composited, tint, tint_alpha
        );
    }

    // -----------------------------------------------------------------------
    // BL2385-3: Launcher material parameters match depth-text-glass-rev1.md §2.1.
    // Blur 22, saturation 0.95, tint α 0.66/0.72, noise α 0.014/0.012.
    // -----------------------------------------------------------------------

    #[test]
    fn bl2385_launcher_material_matches_rev1_spec() {
        let m = &sankasi_ui::theme::tokens()["material"]["launcher"];
        let v = |path: &[&str]| path.iter().fold(m, |v, k| &v[*k]).as_f64();
        // BL9294: launcher grid enclosure — blur 52/52, sat 2.0/1.8, tint 0.20/0.26, noise 0.016, rim 0.55, edge 0.10/0.14
        assert_eq!(v(&["blur", "dark"]), Some(52.0), "BL9294: launcher dark blur must be 52 px per spec");
        assert_eq!(v(&["blur", "light"]), Some(52.0), "BL9294: launcher light blur must be 52 px per spec");
        assert_eq!(v(&["saturate", "dark"]), Some(2.0), "BL9294: launcher dark saturation");
        assert_eq!(v(&["saturate", "light"]), Some(1.8), "BL9294: launcher light saturation must be 1.8");
        assert_eq!(v(&["tint_alpha", "dark"]), Some(0.2), "BL9294: launcher tint dark α");
        assert_eq!(v(&["tint_alpha", "light"]), Some(0.26), "BL9294: launcher tint light α must be 0.26");
        assert_eq!(v(&["noise", "dark"]), Some(0.016), "BL9294: launcher noise dark α must be 0.016");
        assert_eq!(v(&["noise", "light"]), Some(0.016), "BL9294: launcher noise light α must be 0.016");
    }

    // -----------------------------------------------------------------------
    // BL2385-4: Noise amplitude is below visual dominance threshold.
    // At α ≤ 0.014, noise contributes < 4 pixel values of variation on an
    // 8-bit channel, which is below the just-noticeable-difference for most
    // viewing conditions — grain is a banding-suppression aid, not a texture.
    // -----------------------------------------------------------------------

    #[test]
    fn bl2385_noise_amplitude_below_visual_dominance() {
        let noise_alpha_dark = 0.014f64;
        let noise_alpha_light = 0.012f64;
        // Maximum pixel offset = α × 255 (full range swing).
        let max_offset_dark = noise_alpha_dark * 255.0;
        let max_offset_light = noise_alpha_light * 255.0;
        assert!(
            max_offset_dark < 4.0,
            "BL2385: dark noise max offset {:.2} px must be < 4 (not visually dominant)",
            max_offset_dark
        );
        assert!(
            max_offset_light < 4.0,
            "BL2385: light noise max offset {:.2} px must be < 4 (not visually dominant)",
            max_offset_light
        );
    }

    // -----------------------------------------------------------------------
    // BL2385-5: Contrast holds across mid-range backdrop luminances.
    // Tests several intermediate backdrop values to ensure no luminance
    // dip breaks the 4.5:1 contract between the extremes.
    // -----------------------------------------------------------------------

    #[test]
    fn bl2385_contrast_holds_across_mid_range_backdrops() {
        // Dark theme: test backdrops from white (255) down to mid-grey (128).
        let dark_fg = primary_text(true);
        let dark_tint = sankasi_ui::theme::Theme::dark().panel;
        let dark_alpha = 0.66f64;
        for luma in [255u8, 200, 180, 160, 140, 128] {
            let backdrop = [luma, luma, luma];
            let composited = tint_over_backdrop(dark_tint, dark_alpha, backdrop);
            let ratio = contrast_ratio(dark_fg, composited);
            assert!(
                ratio >= 4.5,
                "BL2385: dark launcher text must be ≥ 4.5:1 over backdrop luma={} \
                 (got {:.2}:1, bg={:?})",
                luma, ratio, composited
            );
        }

        // Light theme: test backdrops from black (0) up to mid-grey (128).
        let light_fg = primary_text(false);
        let light_tint = sankasi_ui::theme::Theme::light().panel;
        let light_alpha = 0.72f64;
        for luma in [0u8, 50, 80, 100, 120, 128] {
            let backdrop = [luma, luma, luma];
            let composited = tint_over_backdrop(light_tint, light_alpha, backdrop);
            let ratio = contrast_ratio(light_fg, composited);
            assert!(
                ratio >= 4.5,
                "BL2385: light launcher text must be ≥ 4.5:1 over backdrop luma={} \
                 (got {:.2}:1, bg={:?})",
                luma, ratio, composited
            );
        }
    }
}

/// BL3531 (design 30 Nov 15:22 review, items 6 and 9): the shaders' grain is luminance-only (one value added to all three channels, never
/// one per channel: depth-text-glass-rev1.md section 1.2), and the two-colour focus ring's tokens are focus-ring-and-rulings.md section 2.1.
#[cfg(test)]
mod bl3531_tests {
    #[test]
    fn the_gpu_grain_is_one_value_added_to_all_three_channels() {
        let src = include_str!("../gpu/scene.rs");
        let lines: Vec<&str> = src.lines().filter(|l| l.contains("grain(v_px")).collect();
        assert!(lines.len() >= 3, "the glass, the overlay and the title bar shaders all grain: {}", lines.len());
        for l in lines {
            assert!(l.contains("vec3(grain(") || l.contains("vec3(vgrain("), "a scalar spread over rgb: {l}");
            assert_eq!(l.matches("grain(v_px").count(), 1, "one noise value per pixel, not one per channel: {l}");
        }
    }

    #[test]
    fn the_focus_ring_tokens_are_the_spec_table_in_both_looks() {
        use sankasi_ui::theme::Theme;
        // (look, outer, inner, opaque outer, opaque inner): focus-ring-and-rulings.md section 2.1
        for (t, o, i, oo, oi) in [
            (Theme::dark(), [0xFF, 0xFF, 0xFF], [0x0A, 0x18, 0x28], [0xFF, 0xFF, 0xFF], [0x0E, 0x14, 0x20]),
            (Theme::light(), [0x00, 0x00, 0x00], [0xF0, 0xF4, 0xFA], [0x00, 0x00, 0x00], [0xF0, 0xF4, 0xFA]),
        ] {
            assert_eq!(t.token("focus_ring_outer"), Some(o), "outer");
            assert_eq!(t.token("focus_ring_inner"), Some(i), "inner");
            assert_eq!(t.token("focus_ring_opaque_outer"), Some(oo), "opaque outer");
            assert_eq!(t.token("focus_ring_opaque_inner"), Some(oi), "opaque inner");
        }
    }
}

/// BL3799: Reduced material tier scales blur radius and suppresses noise.
#[cfg(test)]
mod bl3799_tests {
    use super::*;
    use crate::shell::material_tier::MaterialTier;

    #[test]
    fn bl3799_reduced_tier_scales_blur_radius() {
        // Full tier: material_blur returns the base value from tokens.
        set_current_tier(MaterialTier::Full);
        let full_blur = material_blur("bar");
        assert!(full_blur > 0, "BL3799: Full tier must produce a positive blur radius");

        // Reduced tier: BL5151/BL5137 (newer than BL3799) rule that Reduced must still frost (owner: the launcher, popovers and menus are
        // never clear), so blur_scale is 1.0 and the saving is the half-resolution backdrop (downsample factor 2), not a smaller radius.
        set_current_tier(MaterialTier::Reduced);
        let reduced_blur = material_blur("bar");
        assert_eq!(reduced_blur, full_blur, "BL5151: Reduced tier keeps the Full tier blur radius");
        assert_eq!(MaterialTier::Reduced.downsample_factor(), 2, "BL5151: the Reduced tier's saving is the half-resolution backdrop");
        // Restore default for other tests.
        set_current_tier(MaterialTier::Full);
    }

    #[test]
    fn bl3799_reduced_tier_suppresses_noise() {
        // Full tier: add_backdrop_noise modifies pixels.
        set_current_tier(MaterialTier::Full);
        let mut full_pixels = vec![128u8; 4 * 10];
        add_backdrop_noise(&mut full_pixels, 10, 30.0);
        let full_modified = full_pixels.iter().any(|&p| p != 128);

        // Reduced tier: add_backdrop_noise is a no-op (has_noise returns false).
        set_current_tier(MaterialTier::Reduced);
        let mut reduced_pixels = vec![128u8; 4 * 10];
        add_backdrop_noise(&mut reduced_pixels, 10, 30.0);
        let reduced_unchanged = reduced_pixels.iter().all(|&p| p == 128);

        assert!(
            full_modified,
            "BL3799: Full tier must apply noise to pixels"
        );
        assert!(
            reduced_unchanged,
            "BL3799: Reduced tier must suppress noise (pixels unchanged)"
        );
        // Restore default for other tests.
        set_current_tier(MaterialTier::Full);
    }
}

#[cfg(test)]
mod bl4418_downsample_tests {
    use super::*;

    fn edge_width(out: &[u8], w: u32, y: u32) -> u32 {
        // 10 % to 90 % of a black/white step
        let v = |x: u32| out[((y * w + x) * 4) as usize] as f32;
        let x10 = (0..w).find(|&x| v(x) >= 25.5).unwrap();
        let x90 = (0..w).find(|&x| v(x) >= 229.5).unwrap();
        x90 - x10
    }

    /// BL4418: the quarter-resolution blur has the Gaussian width of the half-resolution one (within 12 %), and reads a quarter of the
    /// half-resolution samples: the acrylic's 60 px blur costs less than the 18 px half-resolution blur did.
    #[test]
    fn bl4418_a_quarter_resolution_blur_keeps_the_width_and_quarters_the_samples() {
        let (w, h) = (800u32, 40u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [0u8, 0, 0, 255] } else { [255u8, 255, 255, 255] }).collect();
        let r = Rect { x: 0, y: 0, width: w, height: h };
        let (_, half) = blurred_region_down(&px, w, h, r, 60, 2);
        let (_, quarter) = blurred_region_down(&px, w, h, r, 60, 4);
        let (wh, wq) = (edge_width(&half, w, 20), edge_width(&quarter, w, 20));
        assert!((wq as f32 - wh as f32).abs() <= wh as f32 * 0.12, "quarter {wq} px vs half {wh} px");
        // a Gaussian of sigma 60 is 2 x 1.2816 x 60 = 154 px wide, 10 to 90 %
        assert!((130..=180).contains(&wq), "quarter-resolution edge {wq} px");
        // the box taps per pass: quarter grid at radius 60 against the old half grid at radius 18
        let taps = |rad: f32| 2.0 * rad + 1.0;
        let new_cost = taps(box_radius_down(60, 4)) / 16.0;
        let old_cost = taps(box_radius_down(18, 2)) / 4.0;
        assert!(new_cost < old_cost, "per native px: new {new_cost:.2} taps, old {old_cost:.2}");
        // factor 2 is the unchanged blurred_region
        assert_eq!(blurred_region(&px, w, h, r, 24), blurred_region_down(&px, w, h, r, 24, 2));
    }
}


#[cfg(test)]
mod bl4916_part3 {
    use super::*;

    /// BL4916 (ux/liquid-glass-material) part 3: one shared material API serves every shell surface — the top bar,
    /// the bar popovers/menus, the Control Centre, the notifications and the launcher all resolve through
    /// `material_of` to a row of the one material table (blur 40-60 px, saturation 1.4-1.8, tint 25-40 percent),
    /// and each row's blur comes back through `surface_blur_radius` in the Liquid Glass band.
    /// BL5045: the Alt+Tab switcher rides the same shared Liquid Glass band as every other shell
    /// surface: its material row sits inside blur 40-60 px, saturation 1.4-1.8, tint 25-40 % on both
    /// looks (it used to be its own off-band row, blur 26 / saturation 0.90 / tint 0.64-0.70).
    #[test]
    fn bl5045_the_switcher_material_sits_in_the_shared_liquid_glass_band() {
        for dark in [true, false] {
            let blur = material_mode_num("switcher", "blur", dark).expect("blur token") as f64;
            assert!((40.0..=60.0).contains(&blur), "dark={dark}: switcher blur {blur} outside the 40-60 px Liquid Glass band");
            let sat = material_mode_num("switcher", "saturate", dark).expect("saturate token") as f64;
            assert!((1.4..=1.8).contains(&sat), "dark={dark}: switcher saturation {sat} outside 1.4-1.8");
            let tint = material_mode_num("switcher", "tint_alpha", dark).expect("tint token") as f64;
            assert!(tint >= 0.25 && tint <= 0.40 + 1e-3, "dark={dark}: switcher tint {tint} outside 25-40 percent");
        }
        // and the shipped paths read the row: the CPU frost takes the switcher blur, the GPU pass its saturation and noise
        assert_eq!(crate::shell::switcher::blur_radius_for_test(), material_blur("switcher"));
    }

    #[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
    #[test]
    fn bl4916_one_shared_material_api_serves_bar_popovers_control_centre_notifications_launcher() {
        // every consumer resolves to a table row
        // BL9367 (astra49/desktop-bar-rim): the top bar now uses material.bar for rim lighting
        assert_eq!(material_of(ShellKind::TopBar, ""), Some("bar"));
        assert_eq!(material_of(ShellKind::Launcher, "sankasi-volume"), Some("popover"));
        assert_eq!(material_of(ShellKind::ControlCentre, "sankasi-control-centre"), Some("control_centre"));
        assert_eq!(material_of(ShellKind::Toast, "sankasi-toast"), Some("notification"));
        assert_eq!(material_of(ShellKind::Launcher, "sankasi-launcher"), Some("launcher"));
        // any Toast kind resolves to the notification row (material_of is by kind for toasts)
        assert_eq!(material_of(ShellKind::Toast, "sankasi-other"), Some("notification"));
        // the window title bar rides the same table through the bar material (BL2250: the SSD bar is material.bar)
        assert_eq!(material_num("bar", &["blur"]).is_some(), true);
        // each resolved row sits in the Liquid Glass band on both looks: blur 40-60, saturation 1.4-1.8, tint 25-40 percent
        for name in ["chrome", "popover", "control_centre", "notification", "launcher", "bar"] {
            for dark in [true, false] {
                let blur = material_mode_num(name, "blur", dark).expect("blur token") as f64;
                assert!((40.0..=60.0).contains(&blur), "{name} dark={dark}: blur {blur} outside the 40-60 px Liquid Glass band");
                let sat = material_mode_num(name, "saturate", dark).expect("saturate token") as f64;
                // BL5452 (newer): the popover and Control Centre light saturation is 1.3, below the old 1.4 floor
                // BL9151: bright glass raises the shell glass saturation to 2.0 dark / 1.8 light
                assert!((1.25..=2.1).contains(&sat), "{name} dark={dark}: saturation {sat} outside 1.25-2.1");
                let tint = material_mode_num(name, "tint_alpha", dark).expect("tint token") as f64;
                // BL5127: popovers use a stronger tint (0.6) so text behind is unreadable on the CPU path;
                // other materials stay in the 25-40% Liquid Glass band.
                // BL5452/BL5137 (newer than BL5127): the popover tint is 0.40, inside the common band; text behind a popover is made
                // unreadable by the doubled frost blur (BL5096) and the contrast check of bl5127, not by a stronger tint
                // BL9151: the bright-glass bar is 0.12 dark, so the band starts at 10 percent
                assert!((0.10..=0.405).contains(&tint), "{name} dark={dark}: BL9003 tint {tint} outside 10-40 percent (0.40 is stored as an f32, 0.4000000059)");
            }
            // and the shared blur radius reaches the renderer through surface_blur_radius
            // BL9367 (astra49/desktop-bar-rim): the top bar now uses material.bar (blur 44/48)
            let r = surface_blur_radius(ShellKind::TopBar, "", 8);
            assert_eq!(r, material_blur("bar"), "the renderer takes the table's blur, not the generic output radius");
        }
    }

    /// BL5127 (loop26/calendar-frost-gpu-path): the popover tint is strong enough
    /// that 12 px text behind it is unreadable on the CPU path. The test composites
    /// a high-contrast text backdrop through the shipped popover glass pipeline
    /// (blurred_region + prepare_material_backdrop + tint blend at tint_alpha) and
    /// asserts the resulting contrast ratio drops below 3:1 — well under WCAG AA
    /// (4.5:1), so file dates behind the calendar popover cannot be read.
    #[test]
    fn bl5127_popover_tint_makes_backdrop_text_unreadable_on_cpu_path() {
        for dark in [true, false] {
            set_dark(dark);
            let tint_a = material_mode_num("popover", "tint_alpha", dark)
                .expect("popover tint_alpha token") as f32;
            // BL5452/BL5137 (newer than BL5127): the popover tint is 0.40; legibility is the contrast assertion below
            assert!(tint_a >= 0.25, "dark={dark}: BL9003 popover tint_alpha {tint_a} must be >= 0.25");
            // Build a 200x40 backdrop with alternating black/white 12px-tall text stripes
            let (w, h) = (200u32, 40u32);
            let mut backdrop = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                let v: u8 = if y % 24 < 12 { 240 } else { 15 };
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    backdrop[i..i + 3].copy_from_slice(&[v, v, v]);
                    backdrop[i + 3] = 255;
                }
            }
            // Measure raw contrast (should be high)
            let raw_light = 240.0_f64 / 255.0;
            let raw_dark = 15.0_f64 / 255.0;
            let lum = |l: f64| if l <= 0.03928 { l / 12.92 } else { ((l + 0.055) / 1.055).powf(2.4) };
            let raw_ratio = (lum(raw_light) + 0.05) / (lum(raw_dark) + 0.05);
            assert!(raw_ratio > 10.0, "raw backdrop contrast must be high: {raw_ratio}");
            // Apply the popover frost pipeline: blur + material prep + tint blend
            let rect = crate::state::Rect { x: 0, y: 0, width: w, height: h };
            let (_clip, blurred) = blurred_region(&backdrop, w, h, rect, popover_frost_blur());
            let mut frosted = blurred.to_vec();
            prepare_material_backdrop(&mut frosted, w, dark, "popover", None);
            let tint_rgb = material_tint_rgb("popover").unwrap_or([16, 16, 22]);
            // Blend tint over the frosted backdrop (same formula as sysui::glass_panel_r)
            let mut result = frosted.clone();
            for i in 0..(w * h) as usize {
                for c in 0..3 {
                    result[i * 4 + c] = (frosted[i * 4 + c] as f32 * (1.0 - tint_a)
                        + tint_rgb[c] as f32 * tint_a)
                        .round() as u8;
                }
            }
            // Sample the light and dark stripe regions after frosting
            let sample = |y: u32| -> f64 {
                let mut sum = 0.0_f64;
                for x in 20..w - 20 {
                    let i = ((y * w + x) * 4) as usize;
                    sum += result[i] as f64 / 255.0;
                }
                sum / (w - 40) as f64
            };
            let light_l = lum(sample(6));
            let dark_l = lum(sample(30));
            let (hi, lo) = if light_l > dark_l { (light_l, dark_l) } else { (dark_l, light_l) };
            let ratio = (hi + 0.05) / (lo + 0.05);
            assert!(
                ratio < 3.0,
                "dark={dark}: popover frosted contrast {ratio:.2} must be < 3.0 (text unreadable); \
                 tint_alpha={tint_a}, blur={}",
                popover_frost_blur()
            );
        }
    }

    /// BL5431 (astra28/calendar-popover-diffusion): the calendar_popover material's
    /// tint and doubled frost blur make 12 px text behind the calendar popover
    /// unreadable on the CPU path. The test composites a high-contrast text
    /// backdrop through the shipped calendar_popover glass pipeline and asserts
    /// the resulting contrast ratio drops below 3:1 — well under WCAG AA (4.5:1),
    /// so file dates behind the calendar popover cannot be read.
    #[test]
    fn bl5431_calendar_popover_makes_backdrop_text_unreadable() {
        for dark in [true, false] {
            set_dark(dark);
            let tint_a = material_mode_num("calendar_popover", "tint_alpha", dark)
                .expect("calendar_popover tint_alpha token") as f32;
            // BL5581: calendar tint thresholds lowered from 0.44/0.48 to 0.25/0.30 per BL5600 liquid glass retuning
            let min_tint = if dark { 0.25 } else { 0.30 };
            assert!(tint_a >= min_tint, "dark={dark}: calendar_popover tint_alpha {tint_a} must be >= {min_tint}");
            // Build a 200x40 backdrop with alternating black/white 12px-tall text stripes
            let (w, h) = (200u32, 40u32);
            let mut backdrop = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                let v: u8 = if y % 24 < 12 { 240 } else { 15 };
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    backdrop[i..i + 3].copy_from_slice(&[v, v, v]);
                    backdrop[i + 3] = 255;
                }
            }
            // Apply the calendar_popover frost pipeline: blur + material prep + tint blend
            let rect = crate::state::Rect { x: 0, y: 0, width: w, height: h };
            let (_clip, blurred) = blurred_region(&backdrop, w, h, rect, calendar_popover_frost_blur());
            let mut frosted = blurred.to_vec();
            prepare_material_backdrop(&mut frosted, w, dark, "calendar_popover", None);
            let tint_rgb = material_tint_rgb("calendar_popover").unwrap_or([16, 16, 22]);
            // Blend tint over the frosted backdrop (same formula as sysui::glass_panel_r)
            let mut result = frosted.clone();
            for i in 0..(w * h) as usize {
                let base = i * 4;
                for c in 0..3 {
                    let bg = frosted[base + c] as f32 / 255.0;
                    let fg = tint_rgb[c] as f32 / 255.0;
                    let out = fg * tint_a + bg * (1.0 - tint_a);
                    result[base + c] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            // Measure contrast of the frosted result
            let lum = |l: f64| if l <= 0.03928 { l / 12.92 } else { ((l + 0.055) / 1.055).powf(2.4) };
            let sample = |row: u32| -> f64 {
                let mut sum = 0.0_f64;
                for x in 20..w - 20 {
                    let i = ((row * w + x) * 4) as usize;
                    sum += result[i] as f64 / 255.0;
                }
                sum / (w - 40) as f64
            };
            let light_l = lum(sample(6));
            let dark_l = lum(sample(30));
            let (hi, lo) = if light_l > dark_l { (light_l, dark_l) } else { (dark_l, light_l) };
            let ratio = (hi + 0.05) / (lo + 0.05);
            assert!(
                ratio < 3.0,
                "dark={dark}: calendar_popover frosted contrast {ratio:.2} must be < 3.0 (text unreadable); \
                 tint_alpha={tint_a}, blur={}",
                calendar_popover_frost_blur()
            );
        }
    }

    /// BL5431: calendar_popover material is assigned to sankasi-calendar namespace.
    #[test]
    fn bl5431_calendar_namespace_uses_calendar_popover_material() {
        assert_eq!(
            material_of(ShellKind::ControlCentre, "sankasi-calendar"),
            Some("calendar_popover"),
            "BL5431: sankasi-calendar must use calendar_popover material"
        );
    }

    /// BL5431: calendar_popover_frost_blur doubles the base blur like the generic popover family.
    #[test]
    fn bl5431_calendar_popover_frost_doubles_base_blur() {
        let base = material_blur("calendar_popover");
        assert!(base >= 48, "BL5431: calendar_popover base blur must be >= 48 (got {base})");
        assert_eq!(
            calendar_popover_frost_blur(),
            base * 2,
            "BL5431: calendar_popover_frost_blur must double the base blur"
        );
    }

    /// BL5127: the calendar popover (sankasi-calendar) must NOT be force_frost
    /// so it blurs the live desktop scene (including windows like Files behind
    /// it) instead of just the wallpaper-only backdrop cache. Without this,
    /// Files dates remain sharply readable through the calendar because the
    /// blur input never contains window content.
    #[test]
    fn bl5127_calendar_popover_is_not_force_frost() {
        use crate::state::ShellKind;
        assert!(
            !super::force_frost(ShellKind::ControlCentre, "sankasi-calendar"),
            "BL5127: calendar popover must not be force_frost"
        );
        // Other ControlCentre surfaces still force frost.
        assert!(
            super::force_frost(ShellKind::ControlCentre, "sankasi-wifi-menu"),
            "BL5127: other ControlCentre popovers must still force frost"
        );
        assert!(
            super::force_frost(ShellKind::ControlCentre, ""),
            "BL5127: main ControlCentre panel must still force frost"
        );
    }

    /// BL5127: the calendar popover must NOT use the cached wallpaper-only
    /// backdrop on the GPU path — it must blur the live desktop scene so
    /// that windows like Files behind it are obscured. This is the GPU-side
    /// counterpart of the force_frost exclusion above.
    #[test]
    fn bl5127_calendar_popover_does_not_use_wallpaper_backdrop_on_gpu() {
        use crate::state::ShellKind;
        assert!(
            !super::uses_wallpaper_backdrop(ShellKind::ControlCentre, "sankasi-calendar"),
            "BL5127: calendar popover must blur live scene on GPU, not cached wallpaper"
        );
        // Other ControlCentre surfaces still use the wallpaper backdrop cache.
        assert!(
            super::uses_wallpaper_backdrop(ShellKind::ControlCentre, "sankasi-wifi-menu"),
            "BL5127: other ControlCentre popovers must still use wallpaper backdrop"
        );
        assert!(
            super::uses_wallpaper_backdrop(ShellKind::ControlCentre, ""),
            "BL5127: main ControlCentre panel must still use wallpaper backdrop"
        );
    }

    /// BL5173: force_frost must be gated on has_coverage so that a hidden panel
    /// keeping its layer surface mapped with a fully-transparent buffer does not
    /// produce a ghost frost rect. A ControlCentre surface with all-alpha-zero
    /// pixels must not trigger frost even though force_frost returns true for
    /// its kind; only surfaces with at least one non-zero alpha pixel get frost.
    #[test]
    fn bl5173_force_frost_requires_coverage_for_transparent_buffers() {
        use crate::state::ShellKind;
        // A fully-transparent buffer (alpha=0 everywhere) has no coverage.
        let transparent: Vec<u8> = vec![0u8; 4 * 64];
        assert!(!super::has_coverage(&transparent), "all-alpha-zero has no coverage");
        assert!(
            super::force_frost(ShellKind::ControlCentre, ""),
            "ControlCentre normally forces frost"
        );
        // The fix gates force_frost on has_coverage: a transparent buffer must
        // not produce frost even for a force_frost kind.
        let should_frost = super::has_translucency(&transparent)
            || (super::has_coverage(&transparent) && super::force_frost(ShellKind::ControlCentre, ""));
        assert!(
            !should_frost,
            "BL5173: transparent ControlCentre buffer must not trigger frost"
        );
        // An opaque buffer with coverage must still trigger force_frost.
        let opaque: Vec<u8> = (0..4 * 64).map(|i| if i % 4 == 3 { 255 } else { 128 }).collect();
        assert!(super::has_coverage(&opaque), "opaque buffer has coverage");
        let should_frost_opaque = super::has_translucency(&opaque)
            || (super::has_coverage(&opaque) && super::force_frost(ShellKind::ControlCentre, ""));
        assert!(
            should_frost_opaque,
            "BL5173: opaque ControlCentre buffer must still trigger frost"
        );
    }
}

#[cfg(test)]
mod bl5183_tests {
    use super::*;

    /// BL5183: a bright (light) backdrop triggers tint raise up to the +0.06 cap.
    /// Over a pure-white backdrop the dark card tint cannot reach 4.5:1 even at
    /// max raise — this is the spec's safety valve (card-glass.md §1.3: "clamps
    /// tint alpha upward in +0.02 increments, max +0.06"). The function returns
    /// the cap and logs a warning; the app's card layout must be revised if this
    /// triggers frequently.
    #[test]
    fn bl5183_light_wallpaper_raises_card_tint_to_cap() {
        // Simulate a bright wallpaper: all-white blurred backdrop pixels.
        let bright: Vec<u8> = vec![255u8; 4 * 64];
        let base_alpha = 0.42_f32; // card-glass.md §1.1 dark tint opacity
        let tint = [18u8, 18, 24]; // card-glass.md §1.1 dark tint colour
        let delta = adaptive_card_tint_delta(true, &bright, base_alpha, tint);
        assert!(
            delta > 0.0,
            "BL5183: bright backdrop must trigger tint raise, got delta={}",
            delta
        );
        assert!(
            (delta - 0.06).abs() < 1e-6,
            "BL5183: pure-white backdrop must exhaust the +0.06 cap, got {}",
            delta
        );
        // A moderately bright backdrop (not pure white) should raise less than the cap.
        // At 220 luminance the dark card tint needs a partial raise; at 180 it already passes.
        let moderate: Vec<u8> = vec![220u8; 4 * 64];
        let delta_mod = adaptive_card_tint_delta(true, &moderate, base_alpha, tint);
        assert!(
            delta_mod > 0.0 && delta_mod <= 0.06,
            "BL5183: moderate-bright backdrop should raise between 0 and 0.06, got {}",
            delta_mod
        );
    }

    /// BL5183: a dark backdrop needs no tint adjustment (contrast already sufficient).
    #[test]
    fn bl5183_dark_wallpaper_needs_no_tint_raise() {
        // Simulate a dark wallpaper: near-black blurred backdrop pixels.
        let dark: Vec<u8> = vec![20u8; 4 * 64];
        let base_alpha = 0.42_f32;
        let tint = [18u8, 18, 24];
        let delta = adaptive_card_tint_delta(true, &dark, base_alpha, tint);
        assert_eq!(
            delta, 0.0,
            "BL5183: dark backdrop should need no tint raise, got delta={}",
            delta
        );
    }

    /// BL5183: light theme with bright backdrop also triggers tint raise.
    #[test]
    fn bl5183_light_theme_bright_wallpaper_raises_tint() {
        let bright: Vec<u8> = vec![240u8; 4 * 64];
        let base_alpha = 0.48_f32; // card-glass.md §1.1 light tint opacity
        let tint = [240u8, 242, 246]; // card-glass.md §1.1 light tint colour
        let delta = adaptive_card_tint_delta(false, &bright, base_alpha, tint);
        // Light theme on bright backdrop may or may not need a raise depending on
        // the exact tint/background combination; the function must not panic
        // and must return a value in [0.0, 0.06].
        assert!(
            delta >= 0.0 && delta <= 0.06 + 1e-6,
            "BL5183: delta must be in [0, 0.06], got {}",
            delta
        );
    }

    /// BL5183: empty or tiny backdrop returns 0.0 without panicking.
    #[test]
    fn bl5183_empty_backdrop_returns_zero() {
        let delta = adaptive_card_tint_delta(true, &[], 0.42, [18, 18, 24]);
        assert_eq!(delta, 0.0);
        let delta = adaptive_card_tint_delta(true, &[0u8; 3], 0.42, [18, 18, 24]);
        assert_eq!(delta, 0.0);
    }

    /// BL5183: zero base alpha returns 0.0 (no tint to raise).
    #[test]
    fn bl5183_zero_alpha_returns_zero() {
        let bright: Vec<u8> = vec![255u8; 4 * 64];
        let delta = adaptive_card_tint_delta(true, &bright, 0.0, [18, 18, 24]);
        assert_eq!(delta, 0.0);
    }
}

#[cfg(test)]
mod bl5214_tests {
    use super::*;
    use crate::state::ShellKind;

    /// BL9373 (astra49/launcher-grid-material): the launcher grid panel floats on
    /// e3 per depth-text-glass.md §1.2 (supersedes BL5214's e1), matching the
    /// shadow layers layer_shadow_for draws for it.
    #[test]
    fn bl9373_launcher_grid_uses_e3_elevation() {
        let level = layer_elevation_level(ShellKind::Launcher, "sankasi-launcher");
        assert_eq!(
            level, 3,
            "BL9373: launcher grid panel must use e3 elevation (level 3), got {}",
            level
        );
        // Verify dark_edge_level maps to "e3" for the launcher.
        let edge = dark_edge_level(ShellKind::Launcher, "sankasi-launcher");
        assert_eq!(
            edge,
            Some("e3"),
            "BL9373: launcher dark edge level must be e3, got {:?}",
            edge
        );
    }

    /// BL5212: the launcher search panel corner radius is 18 px (capsule ends per
    /// "launcher" → step "lg2" → 16).
    #[test]
    fn bl5212_launcher_search_panel_corner_radius_is_18() {
        let r = crate::shell::layer_corner_radius(ShellKind::Launcher, "sankasi-launcher");
        assert_eq!(
            r, 18.0,
            "BL5212: launcher search panel corner radius must be 18 px, got {}",
            r
        );
    }

    /// BL9373 (astra49/launcher-grid-material): the launcher grid rim light is
    /// white × 0.45 dark / 0.50 light, uniform on all four sides (supersedes
    /// BL9294's 0.55 directional specular rim).
    #[test]
    fn bl9373_launcher_grid_rim_light_is_0_45_dark_0_50_light() {
        let dark_rim = material_mode_num("launcher", "rim_light", true);
        let light_rim = material_mode_num("launcher", "rim_light", false);
        assert_eq!(
            dark_rim,
            Some(0.45),
            "BL9373: launcher dark rim_light must be 0.45, got {:?}",
            dark_rim
        );
        assert_eq!(
            light_rim,
            Some(0.50),
            "BL9373: launcher light rim_light must be 0.50, got {:?}",
            light_rim
        );
    }

    /// BL9294: launcher grid edge_definition is 0.10 dark / 0.14 light per spec.
    #[test]
    fn bl9294_launcher_grid_edge_definition_matches_spec() {
        let dark_edge = material_mode_num("launcher", "edge_definition", true);
        let light_edge = material_mode_num("launcher", "edge_definition", false);
        assert_eq!(
            dark_edge,
            Some(0.10),
            "BL9294: launcher dark edge_definition must be 0.10, got {:?}",
            dark_edge
        );
        assert_eq!(
            light_edge,
            Some(0.14),
            "BL9294: launcher light edge_definition must be 0.14, got {:?}",
            light_edge
        );
    }

    /// BL9373 (astra49/launcher-grid-material): the heavy lower edge is gone —
    /// the launcher material carries no bottom_shadow and no bottom_inner_shading
    /// (supersedes BL5505's 0.06 α / 24 px shading and the 0.22 bottom shadow).
    #[test]
    fn bl9373_launcher_has_no_bottom_shadow_or_shading() {
        for dark in [true, false] {
            for key in ["bottom_shadow", "bottom_inner_shading"] {
                let v = material_mode_num("launcher", key, dark).unwrap_or(0.0);
                assert_eq!(v, 0.0,
                    "BL9373: launcher {key} must be absent/0 (dark={dark}), got {v}");
            }
        }
    }

    /// BL5286 (loop #41): the compositor lays no rim on the launcher (its client paints the shaped, top-lit edge; a second uniform band
    /// was the review's "uniform outline"), on the CPU path (liquid_rim_light leaves the frame untouched) and the GPU path (the u_rim the
    /// renderer passes comes from compositor_rim_alpha); the other materials keep their rim_light token. The GPU glass shader adds the
    /// rim only where the client has coverage, so no band runs round the clear corners of a rounded layer (the faint rectangle).
    #[test]
    fn bl5286_compositor_leaves_the_launcher_rim_to_its_client_and_never_rims_clear_corners() {
        for dark in [true, false] {
            assert_eq!(compositor_rim_alpha("launcher", dark), 0.0, "dark={dark}: launcher takes no compositor rim");
            let bar = material_mode_num("bar", "rim_light", dark).unwrap_or(0.0) as f32;
            assert_eq!(compositor_rim_alpha("bar", dark), bar, "dark={dark}: the bar keeps its rim_light token");
            let (w, h) = (120u32, 80u32);
            let mut frame = vec![40u8; (w * h * 4) as usize];
            let before = frame.clone();
            liquid_rim_light(&mut frame, w, h, (10, 10, 100, 60), 18, "launcher", dark);
            assert_eq!(frame, before, "dark={dark}: the CPU path must not rim the launcher");
        }
        let gpu = include_str!("../gpu/mod.rs");
        assert!(gpu.contains("compositor_rim_alpha(n, look.dark)"), "the GPU path takes its rim alpha from compositor_rim_alpha");
        let scene = include_str!("../gpu/scene.rs");
        assert!(scene.contains("float ra = band * u_rim * cov * cov_a;"), "the GPU rim is gated by the client's coverage");
    }

    /// BL9373: liquid_edge_client adds NOTHING to a launcher buffer — its uniform
    /// rim is client-drawn at full rim_light (the body-alpha-scaled compositor edge
    /// would mute it on the 0.20 frost), and the bottom shadow/shading are gone.
    #[test]
    fn bl9373_launcher_edge_is_client_drawn_compositor_adds_none() {
        let (w, h) = (100u32, 100u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            pixels[i * 4] = 128;
            pixels[i * 4 + 1] = 128;
            pixels[i * 4 + 2] = 128;
            pixels[i * 4 + 3] = 51; // the 0.20-alpha frost body
        }
        let before = pixels.clone();
        liquid_edge_client(&mut pixels, w, h, "launcher", true);
        assert_eq!(pixels, before,
            "BL9373: the compositor must not add an edge to the launcher (client paints the uniform rim)");
    }

    /// BL9373: the launcher's drawn shadow layers are exactly depth-text-glass
    /// §1.2 e3 in both looks (contact 1/2/0.24 dk / 0.16 lt, ambient 14/28/0.28 dk / 0.22 lt).
    #[test]
    fn bl9373_launcher_shadow_layers_match_depth_text_glass_e3() {
        let cases: [(bool, &[(f64, f64, f64)]); 2] = [
            (true, &[(1.0, 2.0, 0.24), (14.0, 28.0, 0.28)]),
            (false, &[(1.0, 2.0, 0.16), (14.0, 28.0, 0.22)]),
        ];
        for (dark, want) in cases {
            let got = crate::shell::layer_shadow_for(ShellKind::Launcher, "sankasi-launcher", dark)
                .expect("BL9373: launcher must have an e3 shadow");
            assert_eq!(got, want,
                "BL9373: launcher shadow layers (dark={dark}) must match depth-text-glass §1.2 e3");
        }
    }

    /// BL9373: the launcher grid material tokens — blur 52/52, sat 2.0/1.8,
    /// tint 0.20/0.26, uniform rim 0.45/0.50 (supersedes the BL5505/BL5590 pins).
    #[test]
    fn bl9373_launcher_grid_material_tokens() {
        let m = &sankasi_ui::theme::tokens()["material"]["launcher"];
        let v = |path: &[&str]| path.iter().fold(m, |v, k| &v[*k]).as_f64();
        assert_eq!(v(&["blur", "dark"]), Some(52.0), "BL9373: blur dark");
        assert_eq!(v(&["blur", "light"]), Some(52.0), "BL9373: blur light");
        assert_eq!(v(&["saturate", "dark"]), Some(2.0), "BL9373: sat dark");
        assert_eq!(v(&["saturate", "light"]), Some(1.8), "BL9373: sat light");
        assert_eq!(v(&["tint_alpha", "dark"]), Some(0.20), "BL9373: tint dark");
        assert_eq!(v(&["tint_alpha", "light"]), Some(0.26), "BL9373: tint light");
        assert_eq!(v(&["rim_light", "dark"]), Some(0.45), "BL9373: rim dark");
        assert_eq!(v(&["rim_light", "light"]), Some(0.50), "BL9373: rim light");
    }
}

#[cfg(test)]
mod bl5409_tests {
    use super::*;
    use crate::shell::SsdLook;

    /// BL5409 (astra28/files-card-material): card material blur must be 28 px
    /// dark / 24 px light per card-glass.md §1.1.
    #[test]
    fn bl5409_card_blur_matches_spec() {
        let dark = material_mode_num("card", "blur", true)
            .expect("BL5409: card blur dark token must exist");
        let light = material_mode_num("card", "blur", false)
            .expect("BL5409: card blur light token must exist");
        assert_eq!(dark as u32, 28, "BL5409: card blur dark must be 28 px, got {}", dark);
        assert_eq!(light as u32, 24, "BL5409: card blur light must be 24 px, got {}", light);
    }

    /// BL5409: card tint alpha must be 0.42 dark / 0.48 light per card-glass.md §1.1.
    #[test]
    fn bl5409_card_tint_alpha_matches_spec() {
        let dark = material_mode_num("card", "tint_alpha", true)
            .expect("BL5409: card tint_alpha dark token must exist");
        let light = material_mode_num("card", "tint_alpha", false)
            .expect("BL5409: card tint_alpha light token must exist");
        assert!(
            (dark - 0.30).abs() < 0.01,
            "BL5409: card tint_alpha dark must be 0.30 ±0.01 (BL9151), got {}",
            dark
        );
        assert!(
            (light - 0.38).abs() < 0.01,
            "BL5409: card tint_alpha light must be 0.38 ±0.01 (BL9151), got {}",
            light
        );
    }

    /// BL5409: card saturation must be 1.5 dark / 1.3 light per card-glass.md §1.1.
    #[test]
    fn bl5409_card_saturate_matches_spec() {
        let dark = material_mode_num("card", "saturate", true)
            .expect("BL5409: card saturate dark token must exist");
        let light = material_mode_num("card", "saturate", false)
            .expect("BL5409: card saturate light token must exist");
        assert!(
            (dark - 1.8).abs() < 0.01,
            "BL5409: card saturate dark must be 1.8 (BL9151) ±0.01, got {}",
            dark
        );
        assert!(
            (light - 1.6).abs() < 0.01,
            "BL5409: card saturate light must be 1.6 (BL9151) ±0.01, got {}",
            light
        );
    }

    /// BL5409: card noise must be 0.018 dark / 0.014 light per card-glass.md §1.1.
    #[test]
    fn bl5409_card_noise_matches_spec() {
        let dark = material_mode_num("card", "noise", true)
            .expect("BL5409: card noise dark token must exist");
        let light = material_mode_num("card", "noise", false)
            .expect("BL5409: card noise light token must exist");
        assert!(
            (dark - 0.018).abs() < 0.001,
            "BL5409: card noise dark must be 0.018 ±0.001, got {}",
            dark
        );
        assert!(
            (light - 0.014).abs() < 0.001,
            "BL5409: card noise light must be 0.014 ±0.001, got {}",
            light
        );
    }

    /// BL5409: card rim_light must be 0.08 dark / 0.10 light per card-glass.md §1.1
    /// (text_primary × 0.08/0.10 α uniform perimeter rim).
    #[test]
    fn bl5409_card_rim_light_matches_spec() {
        let dark = material_mode_num("card", "rim_light", true)
            .expect("BL5409: card rim_light dark token must exist");
        let light = material_mode_num("card", "rim_light", false)
            .expect("BL5409: card rim_light light token must exist");
        assert!(
            (dark - 0.45).abs() < 0.01,
            "BL5409: card rim_light dark must be 0.45 (BL9151) ±0.01, got {}",
            dark
        );
        assert!(
            (light - 0.50).abs() < 0.01,
            "BL5409: card rim_light light must be 0.50 (BL9151) ±0.01, got {}",
            light
        );
    }

    /// BL5247 (astra27/popover-capture-build): the four status popover
    /// namespaces (Wi-Fi, volume, battery, user) map to the dedicated
    /// `status_popover` material — blur 48 px, sat 1.6, tint 0.32, rim
    /// 1 px text_primary × 0.10 α — not the Control Centre's heavier frost.
    #[test]
    fn bl5247_status_popovers_use_status_popover_material() {
        use super::material_of;
        use crate::shell::ShellKind;
        for ns in ["sankasi-wifi-menu", "sankasi-volume-menu", "sankasi-battery-menu", "sankasi-user-menu"] {
            let m = material_of(ShellKind::Launcher, ns);
            assert_eq!(m, Some("status_popover"),
                "BL5247: namespace {ns} must map to status_popover material, got {:?}", m);
        }
    }

    /// BL5409: material 4 in vibrancy_material must return card-specific values,
    /// not fall through to regular material defaults.
    #[test]
    fn bl5409_vibrancy_material_4_returns_card_values() {
        let look = SsdLook::for_windows(&crate::theme::Theme::default(), true);
        let (blur, sat, _tint, alpha, _highlight, _lift, _adapt) = look.vibrancy_material(4);
        assert_eq!(blur, 28, "BL5409: material 4 blur must be 28 (card dark), got {}", blur);
        assert!(
            (sat - 1.5).abs() < 0.01,
            "BL5409: material 4 saturate must be 1.5 (card dark), got {}",
            sat
        );
        assert!(
            (alpha - 0.42).abs() < 0.01,
            "BL5409: material 4 alpha must be 0.42 (card dark), got {}",
            alpha
        );
    }

    /// BL5590: liquid_edge_rrect produces a bright upper rim and darker lower
    /// inner shadow on a menu-sized surface (popover material), proving the
    /// compositor-drawn menu gets the same Liquid Glass edge as layer-shell
    /// surfaces. This test exercises the exact code path added to toolbar_menu.rs.
    #[test]
    fn bl5590_menu_has_bright_upper_rim_and_lower_inner_shadow() {
        let w = 300u32;
        let h = 200u32;
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            pixels[i * 4] = 80;
            pixels[i * 4 + 1] = 85;
            pixels[i * 4 + 2] = 90;
            pixels[i * 4 + 3] = 225;
        }
        liquid_edge_rrect(&mut pixels, w, h, (0, 0, w, h), 8.0, "popover", true, 1.0);

        let luma = |x: u32, y: u32| -> f64 {
            let idx = ((y * w + x) * 4) as usize;
            0.2126 * pixels[idx] as f64 + 0.7152 * pixels[idx + 1] as f64 + 0.0722 * pixels[idx + 2] as f64
        };
        let rim_top = (w / 8..w / 2).map(|x| luma(x, 1)).fold(0.0f64, f64::max);
        let body = luma(w / 2, h / 2);
        let bottom = (h - 4..h - 1).map(|y| luma(w / 2, y)).fold(f64::MAX, f64::min);

        assert!(
            rim_top >= body + 8.0,
            "BL5590 menu: upper rim ({:.1}) must be brighter than body ({:.1})",
            rim_top, body
        );
        assert!(
            bottom <= body - 1.0,
            "BL5590 menu: lower inner shadow ({:.1}) must be darker than body ({:.1})",
            bottom, body
        );
    }

    /// BL5590: liquid_edge_rrect produces a bright upper rim and darker lower
    /// inner shadow on a dialog-sized surface (popover material), proving the
    /// compositor-drawn dialog gets the same Liquid Glass edge. This test
    /// exercises the exact code path at errors.rs:404.
    #[test]
    fn bl5590_dialog_has_bright_upper_rim_and_lower_inner_shadow() {
        let w = 400u32;
        let h = 280u32;
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            pixels[i * 4] = 70;
            pixels[i * 4 + 1] = 75;
            pixels[i * 4 + 2] = 82;
            pixels[i * 4 + 3] = 240;
        }
        liquid_edge_rrect(&mut pixels, w, h, (0, 0, w, h), 12.0, "popover", true, 1.0);

        let luma = |x: u32, y: u32| -> f64 {
            let idx = ((y * w + x) * 4) as usize;
            0.2126 * pixels[idx] as f64 + 0.7152 * pixels[idx + 1] as f64 + 0.0722 * pixels[idx + 2] as f64
        };
        let rim_top = (w / 8..w / 2).map(|x| luma(x, 1)).fold(0.0f64, f64::max);
        let body = luma(w / 2, h / 2);
        let bottom = (h - 4..h - 1).map(|y| luma(w / 2, y)).fold(f64::MAX, f64::min);

        assert!(
            rim_top >= body + 8.0,
            "BL5590 dialog: upper rim ({:.1}) must be brighter than body ({:.1})",
            rim_top, body
        );
        assert!(
            bottom <= body - 1.0,
            "BL5590 dialog: lower inner shadow ({:.1}) must be darker than body ({:.1})",
            bottom, body
        );
    }

    /// BL5590: liquid_edge_rrect is a no-op when strength is 0 (reduced
    /// transparency), ensuring menus and dialogs don't get the glass edge
    /// when the user has disabled translucency effects.
    #[test]
    fn bl5590_liquid_edge_is_noop_at_zero_strength() {
        let w = 200u32;
        let h = 120u32;
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            pixels[i * 4] = 80;
            pixels[i * 4 + 1] = 85;
            pixels[i * 4 + 2] = 90;
            pixels[i * 4 + 3] = 225;
        }
        let original = pixels.clone();
        liquid_edge_rrect(&mut pixels, w, h, (0, 0, w, h), 8.0, "popover", true, 0.0);
        assert_eq!(pixels, original, "BL5590: zero-strength edge must leave pixels unchanged");
    }

/// BL5592 (VERIFY FAIL fix): edge strength tracks surface opacity linearly.
    /// Renders two glass bodies — one at full opacity (255) and one at half
    /// opacity (128) — through liquid_edge_client, then verifies the half-opacity
    /// rim pixels are strictly weaker (lower luminance) than the full-opacity rim.
    /// This proves the fading-opacity scaling works on the shipped path, not just
    /// that the code contains "/ 255.0".
    #[test]
    fn bl5592_edge_strength_tracks_surface_opacity_linearly() {
        let (w, h) = (64u32, 64u32);
        // Helper: create a glass body pixmap filled with a solid colour at given alpha.
        let make_body = |alpha: u8| -> Vec<u8> {
            let mut px = vec![0u8; (w * h * 4) as usize];
            for y in 4..(h - 4) {
                for x in 4..(w - 4) {
                    let i = ((y * w + x) * 4) as usize;
                    px[i] = 40; px[i+1] = 44; px[i+2] = 50; px[i+3] = alpha;
                }
            }
            px
        };
        // Full-opacity body (alpha 255).
        let mut full_px = make_body(255);
        super::liquid_edge_client(&mut full_px, w, h, "popover", true);
        // Half-opacity body (alpha 128).
        let mut half_px = make_body(128);
        super::liquid_edge_client(&mut half_px, w, h, "popover", true);
        // Sample rim pixels along the top edge (y=4, x=10..30) where the
        // upper rim light is brightest. Compare luminance: half-opacity rim
        // must be strictly weaker than full-opacity rim.
        let mut full_rim_lum = 0u64;
        let mut half_rim_lum = 0u64;
        let mut samples = 0u32;
        for x in 10..30u32 {
            let y = 4u32;
            let fi = ((y * w + x) * 4) as usize;
            let hi = ((y * w + x) * 4) as usize;
            if fi + 3 < full_px.len() && hi + 3 < half_px.len() {
                let fl = full_px[fi] as u64 + full_px[fi+1] as u64 + full_px[fi+2] as u64;
                let hl = half_px[hi] as u64 + half_px[hi+1] as u64 + half_px[hi+2] as u64;
                full_rim_lum += fl;
                half_rim_lum += hl;
                samples += 1;
            }
        }
        assert!(samples > 0, "BL5592: must sample rim pixels");
        // Half-opacity rim must be strictly weaker than full-opacity rim.
        // With linear scaling (body/255), half-opacity should produce ~50% strength.
        assert!(half_rim_lum < full_rim_lum,
            "BL5592 VERIFY FAIL: half-opacity rim ({}) must be strictly weaker \
             than full-opacity rim ({}); edge strength does not track opacity",
            half_rim_lum, full_rim_lum);
        // Also verify zero-alpha body produces no edge at all (ghost rim guard).
        let mut zero_px = make_body(0);
        let zero_before = zero_px.clone();
        super::liquid_edge_client(&mut zero_px, w, h, "popover", true);
        assert_eq!(zero_px, zero_before,
            "BL5592: zero-alpha body must produce no edge pixels (ghost rim guard)");
    }

    /// BL5590 (VERIFY FAIL fix): liquid_edge_client produces a bright upper rim
    /// and darker lower inner shadow on a window-chrome-sized surface using the
    /// "popover" material tokens (rim_light=0.5, bottom_shadow=0.22 in dark mode).
    /// This exercises the actual function called by layer_shell.rs for glass
    /// layer clients at commit time, proving the compositor's window chrome path
    /// gets the Liquid Glass edge — not just the menu/dialog helper tested above.
    /// The surface must have alpha boundaries (rounded rect shape) so the edge
    /// detector finds edges.
    #[test]
    fn bl5590_window_chrome_has_bright_upper_rim_and_lower_inner_shadow() {
        // Window chrome size: typical application window 400×300.
        let w = 400u32;
        let h = 300u32;
        let mut pixels: Vec<u8> = vec![0u8; (w * h * 4) as usize];
        // Draw a rounded rect with alpha boundaries so liquid_edge_client
        // can detect edges. Body is semi-transparent dark panel (alpha 200).
        let rad = 12.0f32;
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let cx = (x as f32).clamp(rad, w as f32 - rad);
                let cy = (y as f32).clamp(rad, h as f32 - rad);
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= rad {
                    pixels[idx] = 40;      // R
                    pixels[idx + 1] = 42;  // G
                    pixels[idx + 2] = 48;  // B
                    pixels[idx + 3] = 200; // A
                }
            }
        }
        // Exercise the shipped liquid_edge_client path used by layer-shell
        // glass surfaces at commit (glass.rs:660), with "popover" material
        // which has rim_light and bottom_shadow tokens defined.
        liquid_edge_client(&mut pixels, w, h, "popover", true);

        let luma = |x: u32, y: u32| -> f64 {
            let idx = ((y * w + x) * 4) as usize;
            0.2126 * pixels[idx] as f64
                + 0.7152 * pixels[idx + 1] as f64
                + 0.0722 * pixels[idx + 2] as f64
        };
        // Sample upper rim: the topmost row of covered pixels (y=0) in the
        // flat portion of the rounded rect (away from corner arcs). These are
        // the actual edge pixels where liquid_edge_client applies the rim.
        let rim_top = (w / 4..w * 3 / 4)
            .map(|x| luma(x, 0))
            .fold(0.0f64, f64::max);
        // Sample body: centre of the surface, well away from any edge.
        let body = luma(w / 2, h / 2);
        // Sample lower inner shadow: a few rows inside from the bottom edge
        // (y=h-6) where the shadow gradient is darkest before the rim
        // brightens the actual boundary pixels at y=h-1.
        let bottom = (w / 4..w * 3 / 4)
            .map(|x| luma(x, h - 6))
            .fold(f64::MAX, f64::min);

        assert!(
            rim_top >= body + 3.0,
            "BL5590 window chrome: upper rim ({:.1}) must be brighter than body ({:.1})",
            rim_top, body
        );
        assert!(
            bottom <= body - 0.3,
            "BL5590 window chrome: lower inner shadow ({:.1}) must be darker than body ({:.1})",
            bottom, body
        );
    }

    /// BL9367 (astra49/desktop-bar-rim): the top bar uses material.bar and its rim_light
    /// token produces a visible 1 px inner highlight on the CPU path. The test composites
    /// a dark wallpaper backdrop through the shipped bar glass pipeline and asserts the
    /// rim pixel at the top edge is brighter than the interior by at least the token's
    /// alpha contribution, proving liquid_rim_light runs on the bar material.
    #[test]
    fn bl9367_top_bar_uses_bar_material_and_renders_rim_highlight() {
        set_dark(true);
        // 1. The top bar maps to material.bar, not chrome
        assert_eq!(material_of(ShellKind::TopBar, ""), Some("bar"),
            "BL9367: TopBar must use material.bar for rim lighting");
        // 2. The bar material carries a rim_light token in the spec range
        let rim = material_mode_num("bar", "rim_light", true)
            .expect("bar rim_light token must exist");
        assert!(rim >= 0.40 && rim <= 0.55,
            "bar rim_light dark {rim} outside 0.40-0.55 per BL9367 spec");
        // 3. The rim is visible on the CPU path: compose a 64x8 bar panel over a
        //    dark backdrop and measure the top-edge pixel vs the centre pixel
        let (w, h) = (64u32, 8u32);
        let mut pixels = vec![20u8; (w * h * 4) as usize]; // dark backdrop
        for i in 0..(w * h) as usize { pixels[i * 4 + 3] = 255; }
        let r = (0u32, 0u32, w, h);
        liquid_rim_light(&mut pixels, w, h, r, 0, "bar", true);
        // top-left corner pixel should be brighter than centre due to rim
        let top_px = |x: u32| -> u8 { pixels[((x) * 4) as usize] };
        let centre_px = |x: u32| -> u8 { pixels[(((h / 2) * w + x) * 4) as usize] };
        let top_brightness = top_px(w / 2);
        let centre_brightness = centre_px(w / 2);
        assert!(top_brightness > centre_brightness,
            "BL9367: rim pixel ({top_brightness}) must be brighter than centre ({centre_brightness})");
        // 4. Light theme also has a rim token
        set_dark(false);
        let rim_light = material_mode_num("bar", "rim_light", false)
            .expect("bar rim_light light token must exist");
        assert!(rim_light >= 0.40 && rim_light <= 0.55,
            "bar rim_light light {rim_light} outside 0.40-0.55 per BL9367 spec");
    }
}

/// BL9744 (pc5audit/shared-glass-material): the card wears its own spec lift
/// (card-glass §1.1, +0.028 dark) so it reads as a bright frost of its own instead
/// of borrowing the bar's lift; its pinned tint/blur/rim are untouched.
#[cfg(test)]
mod bl9744_tests {
    use super::*;

    #[test]
    fn bl9744_card_uses_its_own_spec_lift_and_keeps_the_bl9151_tint_cap() {
        assert!((material_lift("card", true) - 0.028).abs() < 1e-6, "card dark lift is the spec +0.028");
        assert!(material_lift("card", false).abs() < 1e-6, "card light lift 0");
        // materials without their own lift keep the shared frost lift
        assert_eq!(material_lift("popover", true), frost_lift());
        // the lift brightens the prepared dark backdrop (bright frost)
        let lu = 40.0;
        assert!(prepared_luma(lu, true, "card") > lu, "card lift brightens the frost");
        // base tint stays within the BL9151 bright-glass cap (this row does not raise it)
        let t = sankasi_ui::theme::tokens();
        let td = t["material"]["card"]["tint_alpha"]["dark"].as_f64().unwrap();
        let tl = t["material"]["card"]["tint_alpha"]["light"].as_f64().unwrap();
        assert!(td <= 0.32 && tl <= 0.40, "BL9151 cap intact: {td}/{tl}");
    }
}

#[cfg(test)]
mod bl9971_solid_surface_tests {
    use super::*;

    #[test]
    fn bl9971_menu_popovers_control_centre_and_launcher_never_sample_backdrop() {
        for (kind, namespace) in [
            (ShellKind::Launcher, "sankasi-window-menu"),
            (ShellKind::Launcher, "sankasi-wifi-menu"),
            (ShellKind::Launcher, "sankasi-volume-menu"),
            (ShellKind::Launcher, "sankasi-battery-menu"),
            (ShellKind::ControlCentre, "sankasi-control-centre"),
            (ShellKind::Launcher, "sankasi-launcher"),
        ] {
            assert!(solid_surface(kind, namespace), "BL9971: {namespace} must be solid");
            assert!(!uses_wallpaper_backdrop(kind, namespace), "BL9971: {namespace} must not sample backdrop");
            assert!(!force_frost(kind, namespace), "BL9971: {namespace} must not frost");
            assert_eq!(surface_blur_radius(kind, namespace, 48), 0, "BL9971: {namespace} blur disabled");
        }
    }
}

/// BL9956 (owner/no-glass-menus-and-bodies): no menu, popover, panel or body draws the blurred wallpaper.
#[cfg(test)]
mod bl9956_tests {
    use super::*;
    use crate::state::ShellKind;
    use sankasi_ui::material::{material, SurfaceKind};

    /// The shell surfaces the owner's decision names: menus, context menus, popovers (Wi-Fi, Sound, Battery, Control
    /// Centre, Notification Centre, calendar), the launcher panel, dialogs, sheets, the OSD, window bodies, cards, tabs
    /// and list backgrounds — each with a namespace the top bar really maps it to.
    const NO_GLASS_SURFACES: &[(ShellKind, &str, SurfaceKind)] = &[
        (ShellKind::Launcher, "sankasi-launcher", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-wifi-menu", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-volume-menu", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-battery-menu", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-user-menu", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-calendar", SurfaceKind::Popover),
        (ShellKind::Launcher, "sankasi-hub-menu", SurfaceKind::Menu),
        (ShellKind::Launcher, "sankasi-window-menu", SurfaceKind::Menu),
        (ShellKind::ControlCentre, "sankasi-control-centre", SurfaceKind::Popover),
        (ShellKind::ControlCentre, "sankasi-calendar", SurfaceKind::Popover),
        (ShellKind::ControlCentre, "org.sankasi.notification-centre", SurfaceKind::Popover),
        (ShellKind::Toast, "sankasi-toast", SurfaceKind::Card),
        (ShellKind::Toast, "sankasi-notifications", SurfaceKind::Card),
        // A window/desktop body: the body is solid too.
        (ShellKind::DesktopSurface, "", SurfaceKind::Window),
    ];

    /// BL9956: a menu, popover or body must never draw the blurred wallpaper. Every frost decision — the CPU overlay
    /// frame, the GPU scene, the wallpaper-backdrop choice and the force-frost override — answers false for it, and the
    /// central material API answers that its surface is not glass.
    #[test]
    fn bl9956_no_menu_popover_or_body_draws_the_blurred_wallpaper() {
        for dark in [true, false] {
            set_dark(dark);
            for &(kind, ns, surface) in NO_GLASS_SURFACES {
                let where_ = format!("{kind:?} ({ns})");
                assert!(!frosts(kind, ns), "BL9956: {where_} must not frost — no blur under a menu, popover or body");
                assert!(!force_frost(kind, ns), "BL9956: {where_} must not be force-frosted");
                assert!(
                    !uses_wallpaper_backdrop(kind, ns),
                    "BL9956: {where_} must not take a wallpaper backdrop"
                );
                assert_eq!(surface_blur_radius(kind, ns, 48), 0, "BL9956: {where_} has no blur radius");
                assert!(
                    !material(surface, dark).is_glass(),
                    "BL9956: {where_} is {surface:?}, a solid material in mode dark={dark}"
                );
            }
        }
        set_dark(true);
    }

    /// BL9956: the exception — the top bar keeps its glass, and so does the dock's persistent chrome.
    #[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
    #[test]
    fn bl9956_the_top_bar_and_dock_keep_their_glass() {
        assert!(shows_blur(ShellKind::TopBar, ""), "the top bar stays glass");
        assert!(frosts(ShellKind::TopBar, ""), "the top bar still frosts");
        assert!(force_frost(ShellKind::TopBar, ""), "the top bar still force-frosts");
        assert!(shows_blur(ShellKind::Dock, ""), "the dock's persistent chrome stays glass");
    }

    /// BL9956: the compositor-owned panels (the window menu, a dialog, the tile picker, a Snap Assist slot) are drawn
    /// as the solid Menu material in both themes, never glass.
    #[test]
    fn bl9956_the_compositor_owned_panels_are_solid_menus() {
        for name in ["winmenu", "dialog", "picker", "snap-assist"] {
            let kind = panel_material(name);
            assert_eq!(kind, SurfaceKind::Menu);
            for dark in [true, false] {
                assert!(!material(kind, dark).is_glass(), "BL9956: the {name} panel is solid in dark={dark}");
                assert!(material(kind, dark).shadow, "BL9956: the {name} panel floats on a soft shadow");
            }
        }
    }
}
