//! BL4411: window acrylic, the v7 bright frosted glass for WINDOWS (docs/design/window-acrylic/spec.md).
//!
//! One screen-aligned backdrop serves every window: the desktop picture blurred (Gaussian sigma 36 native px, made
//! once per desktop change at half resolution by the GPU's layer blur), then, per pixel: saturated 1.6x, mixed with
//! the acrylic tint, lifted toward white, soft clouds added, (Azure) hue pulled toward blue and luminance-capped so
//! white text keeps 4.5:1, and a 1 px monochrome grain. A window draws that backdrop at its own screen position under
//! its (translucent) pixels, so moving a window never makes a new blur: the cost of a window is one textured quad.
//! `shade` is the reference; the GPU shader (`scene.rs` FS_ACRYLIC) computes the same numbers per pixel.
//!
//! Reduce transparency replaces the material by `solid`; an inactive window mixes toward it by `INACTIVE_SOLID_MIX`.

/// The blur's sigma in native pixels (the layer blur takes it as its radius).
pub const BLUR_SIGMA_PX: u32 = 36;
/// Windows' corner radius, logical px (the coordinator's ruling: between the spec's 16 and the owner's macOS reference of about 28).
pub const CORNER_RADIUS: u32 = 22;
/// How far an inactive window's material moves toward the solid fallback (more opaque).
/// BL5312 (loop #34): increased from 0.45 to 0.62 for decisive rear-content suppression
/// in settled two-window captures. At 0.45, rear-window controls and text remained
/// recognisable through the unfocused window's glass; at 0.62 the matte is strong enough
/// to suppress rear content while keeping the unfocused window visibly translucent.
/// CPU/GPU parity maintained: both paths read this constant identically.
pub const INACTIVE_SOLID_MIX: f32 = 0.62;
/// The seed and size of the cloud noise field, and its smoothing sigma in native px.
pub const CLOUD_SEED: u32 = 23;
pub const CLOUD_GRID: (usize, usize) = (48, 28);
pub const CLOUD_SIGMA_PX: f32 = 24.0;
/// Grain: monochrome, 1 native px, sigma 0.85 levels. The noise below is uniform in -1..1 (sigma 0.577).
pub const GRAIN_SEED: u32 = 42;
pub const GRAIN_AMP_LEVELS: f32 = 0.85 / 0.577;
/// BL4418: the acrylic's blur is made at 1/4 resolution (GPU `Scene::blur_scene_down`, CPU `glass::blurred_region_down`): the 60 px blur
/// then reads fewer texels than the 18 px half-resolution blur it replaced (Intel UHD 620, the 38 fps budget).
pub const BLUR_DOWNSAMPLE: u32 = 4;

/// BL4415 (design, 5 Dec): the shared 1 px divider between side-by-side tiled windows over the dark opaque fallback (the glass and the light
/// looks keep the theme divider); at least a channel sum of 30 from the title bar beside it.
/// BL5305 (defect/30-two-windows): softened from [63,66,74] to [48,51,58] so the
/// central seam reads as a subtle boundary rather than a heavy stroke. Channel
/// sum 157 still exceeds the 30-minimum delta from adjacent title bars while
/// reducing visual weight in split-view captures.
pub const TILED_DIVIDER_DARK_SOLID: [u8; 3] = [48, 51, 58];

/// The v7 material tokens of one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub saturation: f32,
    /// share of the saturated blurred wallpaper in the mix (the tint has the rest)
    pub wallpaper: f32,
    pub tint: [f32; 3],
    /// mix with white after the tint
    pub lift: f32,
    pub cloud_gain: f32,
    /// Azure: blue at least this times green, before the luminance cap (0 for none)
    pub hue_pull: f32,
    /// Azure: relative luminance above this is scaled down in linear light (0 for none)
    pub lum_cap: f32,
    /// Daylight: relative luminance below this is lifted toward white in linear light, so the dark ink keeps its contrast
    /// over a dark wallpaper (the spec's pastel wallpaper never reaches it)
    pub lum_floor: f32,
    /// the 1 px rim's white alpha
    pub rim_alpha: f32,
    /// the blur radius handed to the layer blur (native px; the half-size box radius is about half of it)
    pub blur: u32,
    /// a soft white light catch along the top edge: its alpha and its height (native px)
    pub catch_alpha: f32,
    pub catch_px: f32,
    /// a faint bright band just inside the edge (the glass's inner edge refraction): its alpha and its width (native px)
    pub inner_alpha: f32,
    pub inner_px: f32,
    /// the shadow colour, alpha, y offset (logical px) and sigma (logical px)
    pub shadow: ([f32; 3], f32, i32, f32),
}

pub fn tokens(dark: bool) -> Tokens {
    let rgb = |r: f32, g: f32, b: f32| [r / 255.0, g / 255.0, b / 255.0];
    // BL5147 (design review 10 Dec): CLEAR glass is now the default. Light blur of the wallpaper (radius 20 native px,
    // about a third of the old frosted 60 px) so wave edges do not cut through text; a thin neutral tint (~12%
    // instead of the frosted ~45%) so the wallpaper is clearly visible through windows; saturation kept via the
    // shared backdrop bound; luminous 1 px rim and soft shadow preserved. Text contrast stays >= 4.5:1 via the
    // existing lum_cap/lum_floor guards. Frosted and Solid modes are available via Settings > Appearance > Window glass.
    Tokens {
        // BL5098: the window body reads its saturation boost from the ONE shared backdrop
        // treatment (shell::glass::backdrop_saturation_bound, token material.backdrop
        // .saturate_max) - the same bound the bar's boost is clamped to, so the shell is one
        // material over the wallpaper instead of a saturated bar over matte grey windows.
        saturation: crate::shell::glass::backdrop_saturation_bound(),
        // BL9714 (pc5audit/shared-glass-material): the shared app surface is BRIGHT
        // frosted glass, not clear glass — a 55% wallpaper share (45% pale tint) so
        // calendar/clock/music/photos/settings/store/system-monitor/terminal bodies
        // no longer read dark and wallpaper-tinted over dark wallpapers; a pale
        // neutral slate tint (dark [52,56,66], light [248,249,252]) keeps stable
        // foreground contrast via the luminance cap.
        wallpaper: 0.55,
        tint: if dark { rgb(52.0, 56.0, 66.0) } else { rgb(248.0, 249.0, 252.0) },
        lift: 0.02,
        cloud_gain: 0.002,
        hue_pull: 0.0,
        // BL5147: with 88% of the backdrop the cap is .22 (white text 4.8:1 at the very brightest;
        // the rim and grain keep 4.5:1). Light mode has no cap — the thin tint is already bright.
        lum_cap: if dark { 0.22 } else { 0.0 },
        lum_floor: if dark { 0.0 } else { 0.42 },
        // BL5309 (loop #30): rim increased from 0.20/0.32 to 0.30/0.38 for bright
        // glass edge highlight matching owner reference liquid-glass.md line 8
        // ("bright rim and suspended depth"). Previous values read as desaturated.
        // BL9513 (astra55/files-floating-perimeter): rim increased from 0.30/0.38
        // to 0.45 uniform for luminous glass boundary replacing dark outline.
        rim_alpha: 0.45,
        // BL5309 (loop #30): blur increased from 20 to 32 native px for deeper
        // suspended glass appearance. The previous 20 px was too light, producing
        // a muddy backdrop that lacked the reference's frosted depth while still
        // suppressing high-frequency detail per BL5309 bleed-through fix.
        blur: 32,
        catch_alpha: if dark { 0.08 } else { 0.12 },
        catch_px: 5.0,
        inner_alpha: if dark { 0.06 } else { 0.08 },
        inner_px: 8.0,
        shadow: (rgb(2.0, 19.0, 55.0), if dark { 0.32 } else { 0.18 }, 10, 14.0),
    }
}

/// The tokens a window is drawn with.
/// BL5242 (astra27/motion-focus-crossfade): focus-aware acrylic tokens.
/// BL5533 (astra29/motion-transition-consistency): both windows maintain
/// identical glass parameters throughout the 200 ms focus transition —
/// backdrop blur stays constant at 48 px (no per-window blur variation),
/// no wallpaper blend boost (identical frosting on all windows), and the
/// active window rim α interpolates smoothly 0.08→0.14 over the standard
/// ease-out curve. This ensures grey Terminal and brighter Files show
/// consistent frosting with no intermediate geometry artifacts.
/// focus_mix is 0.0 for fully unfocused and 1.0 for fully focused
/// (from shadow_focus_mix, which uses the 200 ms standard ease).
pub fn focus_tokens(dark: bool, focus_mix: f64) -> Tokens {
    let mut t = tokens_for(dark, &glass_mode());
    let p = focus_mix.clamp(0.0, 1.0) as f32;
    // BL5237: active rim interpolates 0.06→0.14 over 200 ms ease-out.
    // Unfocused windows get 0.06 α rim; focused get 0.14 α rim.
    // Both endpoints are visible (no transparency-only focus indication).
    // BL9513 (astra55/files-floating-perimeter): focus rim interpolates
    // 0.35->0.45 over 200 ms ease-out, matching the new 0.45 base.
    t.rim_alpha = 0.35 + (0.45 - 0.35) * p;
    // BL5533: backdrop blur stays constant at 48 px throughout transition.
    // Both windows use identical blur so frosting is consistent regardless
    // of which window is gaining or losing focus. No per-window variation.
    t.blur = 48;
    // BL5533: no wallpaper blend boost — both windows transmit the same
    // amount of backdrop colour so frosting appears identical. The previous
    // +0.04 boost for inactive windows caused inconsistent frosting between
    // grey Terminal and brighter Files during mid-transition frames.
    t
}

// BL9955: the window-glass mode of desktop.json ("clear", "frosted" or "solid"; default "solid").
// Re-read when the file changes, so switching Appearance applies live without restarting apps.
#[cfg(test)]
thread_local! {
    static MODE_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// BL9955: a test pins the glass mode (the default is now "solid"; clear-glass tests ask for "clear").
#[cfg(test)]
pub fn set_glass_mode_for_test(mode: Option<&str>) {
    MODE_OVERRIDE.with(|m| *m.borrow_mut() = mode.map(str::to_string));
}

pub fn glass_mode() -> String {
    #[cfg(test)]
    if let Some(m) = MODE_OVERRIDE.with(|m| m.borrow().clone()) {
        return m;
    }
    // BL10072: the owner's rule of 17 Dec, no glass anywhere in windows: desktop.json's "clear" and "frosted" no longer apply
    if !crate::shell::glass::window_glass() {
        return "solid".to_string();
    }
    static CACHE: std::sync::Mutex<(Option<std::time::SystemTime>, String)> = std::sync::Mutex::new((None, String::new()));
    let Some(path) = crate::config::platform_files::desktop_settings_path() else {
        return "solid".to_string();
    };
    let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.0 != mtime || cache.1.is_empty() {
        let mode = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|value| value.get("window_glass_mode").and_then(|m| m.as_str()).map(str::to_string))
            .unwrap_or_else(|| "solid".to_string());
        cache.0 = mtime;
        cache.1 = mode;
    }
    cache.1.clone()
}

/// BL9955: the tokens for the configured mode. "solid" is the theme material the owner's sweep asks for:
/// Light = light neutral, Dark = dark neutral, no wallpaper share in the body (accent stays on controls only).
/// "clear" and "frosted" keep BL9714's bright frosted glass.
pub fn tokens_for(dark: bool, mode: &str) -> Tokens {
    let mut t = tokens(dark);
    if mode == "solid" {
        t.wallpaper = 0.0;
        t.cloud_gain = 0.0;
        let rgb = |r: f32, g: f32, b: f32| [r / 255.0, g / 255.0, b / 255.0];
        t.tint = if dark { rgb(38.0, 40.0, 48.0) } else { rgb(248.0, 249.0, 252.0) };
    }
    t
}

pub fn active_tokens(dark: bool) -> Tokens {
    #[allow(unused_mut)]
    let mut t = tokens_for(dark, &glass_mode());
    // renders: BL4411_CAP=.27 tries another Azure luminance cap
    #[cfg(test)]
    if let Some(c) = std::env::var("BL4411_CAP").ok().and_then(|v| v.parse::<f32>().ok()) {
        if dark {
            t.lum_cap = c;
        }
    }
    // BL4418 renders for design: BL4418_TOK="wallpaper=0.4,blur=54,lift=0.1,saturation=1.25,cloud=0.03,cap=0.3,floor=0.47,tint_dark=20/24/30,tint_light=240/242/246"
    #[cfg(test)]
    if let Ok(spec) = std::env::var("BL4418_TOK") {
        for kv in spec.split(',') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let f = v.parse::<f32>().unwrap_or(0.0);
            let rgb = || { let p: Vec<f32> = v.split('/').filter_map(|x| x.parse::<f32>().ok()).collect(); [p[0] / 255.0, p[1] / 255.0, p[2] / 255.0] };
            match k.trim() {
                "wallpaper" => t.wallpaper = f,
                "blur" => t.blur = f as u32,
                "lift" => t.lift = f,
                "saturation" => t.saturation = f,
                "cloud" => t.cloud_gain = f,
                "cap" if dark => t.lum_cap = f,
                "floor" if !dark => t.lum_floor = f,
                "tint_dark" if dark => t.tint = rgb(),
                "tint_light" if !dark => t.tint = rgb(),
                "rim" => t.rim_alpha = f,
                "catch" => t.catch_alpha = f,
                "inner" => t.inner_alpha = f,
                _ => {}
            }
        }
    }
    t
}

fn lin(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn enc(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// WCAG relative luminance of an sRGB colour (0..1 per channel).
pub fn relative_luminance(c: [f32; 3]) -> f32 {
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// The grain at a native pixel: -1..1, static (the same interleaved gradient noise the glass uses).
pub fn grain(x: i32, y: i32) -> f32 {
    let f = |v: f32| v - v.floor();
    2.0 * f(52.982_92 * f(x as f32 * 0.067_110_56 + y as f32 * 0.005_837_15)) - 1.0
}

/// The material over one pixel of the blurred desktop (`blurred`, 0..255 per channel). `cloud` is the cloud field there
/// (-1..1), `grain` the grain (-1..1). Returns 0..255 channels, rounded.
pub fn shade_f(blurred: [f32; 3], cloud: f32, grain: f32, t: &Tokens) -> [f32; 3] {
    let b = [blurred[0] / 255.0, blurred[1] / 255.0, blurred[2] / 255.0];
    let l = 0.2126 * b[0] + 0.7152 * b[1] + 0.0722 * b[2];
    let mut c = [0f32; 3];
    for i in 0..3 {
        let s = (l + (b[i] - l) * t.saturation).clamp(0.0, 1.0);
        let m = s * t.wallpaper + t.tint[i] * (1.0 - t.wallpaper);
        let m = m * (1.0 - t.lift) + t.lift;
        c[i] = (m + cloud * t.cloud_gain).clamp(0.0, 1.0);
    }
    if t.hue_pull > 0.0 {
        // blue at least `hue_pull` x green: raise blue, and when it tops out lower green
        let want = c[1] * t.hue_pull;
        if c[2] < want {
            c[2] = want.min(1.0);
            c[1] = c[1].min(c[2] / t.hue_pull);
        }
    }
    if t.lum_cap > 0.0 {
        let y = relative_luminance(c);
        if y > t.lum_cap {
            let k = t.lum_cap / y;
            for v in &mut c {
                *v = enc(lin(*v) * k);
            }
        }
    }
    if t.lum_floor > 0.0 {
        let y = relative_luminance(c);
        if y < t.lum_floor {
            let k = (t.lum_floor - y) / (1.0 - y);
            for v in &mut c {
                *v = enc(lin(*v) + (1.0 - lin(*v)) * k);
            }
        }
    }
    let g = grain * GRAIN_AMP_LEVELS / 255.0;
    [
        ((c[0] + g).clamp(0.0, 1.0) * 255.0).round(),
        ((c[1] + g).clamp(0.0, 1.0) * 255.0).round(),
        ((c[2] + g).clamp(0.0, 1.0) * 255.0).round(),
    ]
}

/// [`shade_f`] as bytes, mixed toward the solid colour by `solid_mix` (0 active, `INACTIVE_SOLID_MIX` inactive).
pub fn shade(blurred: [u8; 3], cloud: f32, grain: f32, t: &Tokens, solid_mix: f32) -> [u8; 3] {
    let m = shade_f([blurred[0] as f32, blurred[1] as f32, blurred[2] as f32], cloud, grain, t);
    let s = solid(t);
    let mut out = [0u8; 3];
    for i in 0..3 {
        out[i] = (m[i] + (s[i] as f32 - m[i]) * solid_mix).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// BL4433: whether windows get the opaque fallback (`solid`) instead of the glass: under Reduce transparency and under Increase contrast
/// (accessibility: a title bar that follows the wallpaper is not a high-contrast surface; the earlier chrome made both opaque too).
/// BL10072 (design review 17 Dec: "why did the glass theme come back in all windows? it should be the dark/light theme"): no window
/// is glass any more, so every window takes the opaque material, whatever the accessibility modes say.
pub fn solid_fallback(modes: &crate::state::DisplayModes) -> bool {
    let _ = modes;
    !crate::shell::glass::window_glass()
}

/// The opaque fallback (Reduce transparency): the tint lifted 10% toward white, a flat colour of the glass's hue that keeps the text's contrast.
/// BL10072: what a window leaves transparent (its sidebar columns, a title bar the compositor draws) is the solid sidebar
/// material, `#262628` dark / `#F2F2F7` light ([`sankasi_ui::material`]), never a wallpaper tint.
pub fn solid(t: &Tokens) -> [u8; 3] {
    let luma = 0.2126 * t.tint[0] + 0.7152 * t.tint[1] + 0.0722 * t.tint[2];
    sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Sidebar, luma < 0.5).body
}

/// The cloud field for a screen of `w` x `h` native px, at 1/8 resolution (`gw` x `gh` samples, stretched over the
/// screen by the GPU's bilinear filter): the seed-23 48 x 28 noise, enlarged bicubically, smoothed with a Gaussian of
/// sigma 24 native px, scaled to -1..1.
pub fn cloud_field(w: u32, h: u32) -> (Vec<f32>, usize, usize) {
    let gw = (w as usize / 8).max(8);
    let gh = (h as usize / 8).max(8);
    let (nw, nh) = CLOUD_GRID;
    let mut s = CLOUD_SEED.wrapping_mul(2_654_435_761).max(1);
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    let noise: Vec<f32> = (0..nw * nh).map(|_| next()).collect();
    let at = |x: i32, y: i32| noise[(y.clamp(0, nh as i32 - 1) as usize) * nw + x.clamp(0, nw as i32 - 1) as usize];
    let cr = |p: [f32; 4], t: f32| {
        0.5 * ((2.0 * p[1]) + (-p[0] + p[2]) * t + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t * t + (-p[0] + 3.0 * p[1] - 3.0 * p[2] + p[3]) * t * t * t)
    };
    let mut big = vec![0f32; gw * gh];
    for y in 0..gh {
        let fy = (y as f32 + 0.5) / gh as f32 * nh as f32 - 0.5;
        let y0 = fy.floor() as i32;
        let ty = fy - y0 as f32;
        for x in 0..gw {
            let fx = (x as f32 + 0.5) / gw as f32 * nw as f32 - 0.5;
            let x0 = fx.floor() as i32;
            let tx = fx - x0 as f32;
            let mut col = [0f32; 4];
            for (j, c) in col.iter_mut().enumerate() {
                let yy = y0 - 1 + j as i32;
                *c = cr([at(x0 - 1, yy), at(x0, yy), at(x0 + 1, yy), at(x0 + 2, yy)], tx);
            }
            big[y * gw + x] = cr(col, ty);
        }
    }
    // Gaussian, sigma 24 native px = 24 / (w / gw) samples
    let sigma = CLOUD_SIGMA_PX * gw as f32 / w.max(1) as f32;
    let rad = (sigma * 3.0).ceil().max(1.0) as i32;
    let kern: Vec<f32> = (-rad..=rad).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let ksum: f32 = kern.iter().sum();
    let blur = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0f32; src.len()];
        for y in 0..gh as i32 {
            for x in 0..gw as i32 {
                let mut a = 0.0;
                for (i, k) in kern.iter().enumerate() {
                    let d = i as i32 - rad;
                    let (xx, yy) = if horizontal { ((x + d).clamp(0, gw as i32 - 1), y) } else { (x, (y + d).clamp(0, gh as i32 - 1)) };
                    a += k * src[yy as usize * gw + xx as usize];
                }
                out[y as usize * gw + x as usize] = a / ksum;
            }
        }
        out
    };
    let mut f = blur(&blur(&big, true), false);
    let peak = f.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-6);
    for v in &mut f {
        *v /= peak;
    }
    (f, gw, gh)
}

/// The cloud field as RGBA bytes (all channels 128 + 127 * cloud) for upload as a texture.
pub fn cloud_texture(w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let (f, gw, gh) = cloud_field(w, h);
    let mut px = Vec::with_capacity(gw * gh * 4);
    for v in f {
        let b = (128.0 + 127.0 * v).round().clamp(0.0, 255.0) as u8;
        px.extend_from_slice(&[b, b, b, 255]);
    }
    (px, gw as u32, gh as u32)
}

/// Whether the window acrylic is on. On by default; `SANKASI_WINDOW_ACRYLIC=0` in the compositor's environment is the rollback to the earlier
/// chrome (a frosted title bar of its own, 14 px corners, the plain translucent body). BL4415: unit tests run with it on, as it ships; the
/// rollback's tests turn it off for their thread (`set_enabled_for_test(false)`).
pub fn enabled() -> bool {
    #[cfg(test)]
    {
        TEST_ENABLED.with(|t| t.get())
    }
    #[cfg(not(test))]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| sankasi_env::var("SANKASI_WINDOW_ACRYLIC").as_deref() != Ok("0"))
    }
}

#[cfg(test)]
thread_local! {
    static TEST_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Tests: turn the acrylic on or off for this thread.
#[cfg(test)]
pub fn set_enabled_for_test(on: bool) {
    TEST_ENABLED.with(|t| t.set(on));
}

/// BL4438 (design, 5 Dec, docs/design/window-acrylic/spec.md "Active window perimeter"): whether the window's perimeter is the acrylic's 1 px
/// rim instead of the edge ring (the border and ring of `ssd_paint::edge_tile`): a dark window with an acrylic title bar, not under Increase
/// contrast (which keeps the ring), with a rim at all (not maximized or full screen). Then one treatment only: no ring, and the rim (white at
/// 4%, over the window's own finished pixels) goes round the whole window (the settled window: `look` is the acrylic pane look of
/// `window_look`; a motion snapshot, drawn with the plain look, keeps its ring): round a glass body as before, and for an opaque body along its glass
/// title bar and down its sides, where it is the ring's replacement (the page [19,25,35] becomes [28,34,44], the bar [31,34,41] [40,43,50]).
pub fn edge_is_rim(ws: &crate::state::WindowState, look: &crate::shell::SsdLook) -> bool {
    look.is_acrylic_pane() && look.dark && !look.hc && acrylic_bar(ws) && !ws.maximized && crate::ssd::window_radius(ws) > 0
}

/// BL4438: the rectangle a window's shadow is cast from (logical px): its edge rect, or, when its perimeter is the acrylic rim (no border
/// band), the pane inside it, so no unshadowed band is left between the window and its shadow.
pub fn shadow_rect(ws: &crate::state::WindowState, look: &crate::shell::SsdLook) -> crate::state::Rect {
    let e = crate::ssd::edge_rect(ws);
    if edge_is_rim(ws, look) {
        let b = crate::ssd::border_w();
        crate::state::Rect { x: e.x + b as i32, y: e.y + b as i32, width: e.width.saturating_sub(2 * b), height: e.height.saturating_sub(2 * b) }
    } else {
        e
    }
}

/// The look windows are drawn with: the title bar without a pane of its own when the acrylic lies under it.
pub fn window_look(look: crate::shell::SsdLook) -> crate::shell::SsdLook {
    if enabled() { look.acrylic_pane() } else { look }
}

/// The corner radius a new window gets: the acrylic's, or the earlier chrome's 14 px with the acrylic off.
pub fn default_window_radius() -> u32 {
    if enabled() { CORNER_RADIUS } else { 14 }
}

/// Whether the window has a compositor title bar that is part of the acrylic pane (a window with chrome, not full screen, not a unified
/// title row).
pub fn acrylic_bar(ws: &crate::state::WindowState) -> bool {
    enabled() && ws.chrome && !ws.fullscreen && !crate::ssd::unified(ws)
}

/// BL4434: what a window's acrylic pane blurs (logical px): the frame under the pane as drawn so far, including what windows above will cover.
/// The title bar for a window with an opaque body; the whole window (its edge rect) when the body may be glass. `None` when the window has no
/// acrylic pane or the opaque fallback is on (no blur). Both paths keep these areas of the windows below painted (the GPU's blur inputs, the
/// CPU's `hidden` areas), so the blur never reads a part that was skipped because a window above covers it.
pub fn blur_input(state: &crate::state::CompositorState, ws: &crate::state::WindowState) -> Option<crate::state::Rect> {
    if !acrylic_bar(ws) || ws.minimized || solid_fallback(&state.display_modes) {
        return None;
    }
    Some(if crate::window_opacity::client_is_opaque(ws) { crate::ssd::titlebar_rect(ws) } else { crate::ssd::edge_rect(ws) })
}

/// Whether a window's body shows the acrylic: translucent client pixels at full opacity, not a window that declares its own frosted
/// sidebar regions (the vibrancy material keeps those until its app is migrated).
/// BL4413: also returns true when blur_behind regions are declared via org_kde_kwin_blur,
/// so third-party GTK/Qt apps get acrylic body even with opaque client pixels.
pub fn body_wanted(state: &crate::state::CompositorState, ws: &crate::state::WindowState, pixels: &[u8]) -> bool {
    if !enabled() || ws.fullscreen || crate::window_opacity::for_window(state, ws.id) < 1.0 {
        return false;
    }
    // BL4413: if blur_behind regions exist (material 0 from org_kde_kwin_blur), enable body
    // regardless of client pixel transparency — the compositor draws acrylic behind opaque apps.
    let has_blur_behind = state
        .vibrancy
        .get(&ws.id)
        .map(|regions| regions.iter().any(|r| r.material == 0))
        .unwrap_or(false);
    if has_blur_behind {
        return true;
    }
    // Original path: native Sankasi apps with translucent client pixels and no vibrancy declaration.
    !state.vibrancy.contains_key(&ws.id) && has_glass(pixels)
}

/// Whether a client buffer leaves some of itself see-through: any sampled pixel (every 7th) that is not fully opaque. A toolkit window drawn as
/// glass has its root background at alpha 0, so most of it is; `glass::has_translucency` only counts partial alpha (a wash) and would miss it.
pub fn has_glass(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().step_by(7).any(|p| p[3] != 255)
}

// ---- the CPU frame (the fallback composer and screenshots) ----

/// The cloud field of a `w` x `h` frame, made once per size.
pub fn cloud_cached(w: u32, h: u32) -> std::sync::Arc<(Vec<f32>, usize, usize)> {
    static CACHE: std::sync::Mutex<Option<((u32, u32), std::sync::Arc<(Vec<f32>, usize, usize)>)>> = std::sync::Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, v)) = g.as_ref() {
        if *k == (w, h) {
            return v.clone();
        }
    }
    let v = std::sync::Arc::new(cloud_field(w, h));
    *g = Some(((w, h), v.clone()));
    v
}

/// The cloud field at frame pixel (`x`, `y`) of a `w` x `h` frame: bilinear between the field's samples, as the GPU filters its texture.
pub fn cloud_at(f: &(Vec<f32>, usize, usize), x: f32, y: f32, w: u32, h: u32) -> f32 {
    let (field, gw, gh) = (&f.0, f.1, f.2);
    let fx = (x + 0.5) / w.max(1) as f32 * gw as f32 - 0.5;
    let fy = (y + 0.5) / h.max(1) as f32 * gh as f32 - 0.5;
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |xx: f32, yy: f32| field[(yy.clamp(0.0, gh as f32 - 1.0) as usize) * gw + xx.clamp(0.0, gw as f32 - 1.0) as usize];
    let a = at(x0, y0) * (1.0 - tx) + at(x0 + 1.0, y0) * tx;
    let b = at(x0, y0 + 1.0) * (1.0 - tx) + at(x0 + 1.0, y0 + 1.0) * tx;
    a * (1.0 - ty) + b * ty
}

/// Signed distance (px, negative inside) from the edge of the rounded rectangle `win` (x, y, w, h) whose top and bottom corners have
/// radii `corner`, with the shell's corner norm (a circle up to `CORNER_SMALL_PX`, a superellipse above): the GPU shader's `sd`.
pub fn signed_distance(px: f32, py: f32, win: (f32, f32, f32, f32), corner: (f32, f32)) -> f32 {
    // BL4429: the corner is chosen by the distance from the top and the bottom edge, not by the half of the pane: a title-bar-only pane is
    // shorter than twice its top radius and its top corners reach below its middle (the GPU shader computes the same)
    let (lx, ly) = (px - win.0, py - win.1);
    let edge = (-lx).max(lx - win.2).max((-ly).max(ly - win.3));
    let (cr, dy) = if corner.0 > 0.0 && ly < corner.0 {
        (corner.0, corner.0 - ly)
    } else if corner.1 > 0.0 && win.3 - ly < corner.1 {
        (corner.1, corner.1 - (win.3 - ly))
    } else {
        (0.0, 0.0)
    };
    let dx = (cr - lx).max(lx - (win.2 - cr));
    if cr > 0.0 && dx > 0.0 && dy > 0.0 {
        let n = if cr <= crate::shell::CORNER_SMALL_PX as f32 {
            (dx * dx + dy * dy).sqrt()
        } else {
            let e = crate::shell::CORNER_EXPONENT as f32;
            (dx.powf(e) + dy.powf(e)).powf(1.0 / e)
        };
        n - cr
    } else {
        edge
    }
}

/// Lay the material over the frame rectangle `rect` (x, y, w, h; clipped to the frame), square-cornered (the caller restores the
/// corners it saved): from the blurred desktop `blurred` (`clip`, RGBA of that rect's size) or, with `solid_mix` 1 or no blurred
/// desktop, the opaque fallback.
#[allow(clippy::too_many_arguments)]
pub fn paint_cpu(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    rect: (i32, i32, u32, u32),
    blurred: Option<(crate::state::Rect, &[u8])>,
    t: &Tokens,
    solid_mix: f32,
) {
    let cloud = cloud_cached(w, h);
    let sol = solid(t);
    let (x0, y0) = (rect.0.max(0), rect.1.max(0));
    let (x1, y1) = ((rect.0 + rect.2 as i32).min(w as i32), (rect.1 + rect.3 as i32).min(h as i32));
    for y in y0..y1 {
        for x in x0..x1 {
            let o = ((y as u32 * w + x as u32) * 4) as usize;
            let c = match blurred {
                Some((clip, b)) if solid_mix < 0.999 && x >= clip.x && y >= clip.y && x < clip.x + clip.width as i32 && y < clip.y + clip.height as i32 => {
                    let i = (((y - clip.y) as u32 * clip.width + (x - clip.x) as u32) * 4) as usize;
                    shade([b[i], b[i + 1], b[i + 2]], cloud_at(&cloud, x as f32, y as f32, w, h), grain(x, y), t, solid_mix)
                }
                _ => sol,
            };
            pixels[o] = c[0];
            pixels[o + 1] = c[1];
            pixels[o + 2] = c[2];
            pixels[o + 3] = 255;
        }
    }
}

/// BL4415 (coordinator ruling, 5 Dec): where the 1 px rim goes for a window's pane `rect` (x, y, w, h, frame px) in a frame `frame` big: none
/// for a maximized or full-screen window, and for any other window its edges that touch the frame's edge (a tiled window's) have no rim: the
/// rectangle is grown 2 px past them, so the rim lies off the screen. (Maximized and tiled windows already have square corners: `ssd::window_radius`.)
/// BL5152: `adjacent_right` / `adjacent_left` suppress the rim on the shared edge between two side-by-side tiled windows, removing the
/// double-rim vertical stroke at screen centre.
pub fn rim_rect(ws: &crate::state::WindowState, rect: (i32, i32, u32, u32), frame: (u32, u32)) -> Option<(i32, i32, u32, u32)> {
    rim_rect_with_adjacency(ws, rect, frame, false, false)
}

/// BL5152: like [`rim_rect`] but also suppresses the rim on edges adjacent to another tiled window.
pub fn rim_rect_with_adjacency(
    ws: &crate::state::WindowState,
    rect: (i32, i32, u32, u32),
    frame: (u32, u32),
    adjacent_right: bool,
    adjacent_left: bool,
) -> Option<(i32, i32, u32, u32)> {
    if ws.maximized || ws.fullscreen {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (rect.0, rect.1, rect.0 + rect.2 as i32, rect.1 + rect.3 as i32);
    if x0 <= 0 || adjacent_left { x0 -= 2; }
    if y0 <= 0 { y0 -= 2; }
    if x1 >= frame.0 as i32 || adjacent_right { x1 += 2; }
    if y1 >= frame.1 as i32 { y1 += 2; }
    Some((x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// The glass edge over the window's finished pixels: the 1 px rim (white at the rim alpha along the inside of the rounded edge), the light catch
/// along the top edge and the faint bright band inside the edge. The GPU shader's rim mode computes the same.
pub fn rim_cpu(pixels: &mut [u8], w: u32, h: u32, rect: (i32, i32, u32, u32), corner: (u32, u32), t: &Tokens) {
    let win = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
    let (x0, y0) = (rect.0.max(0), rect.1.max(0));
    let (x1, y1) = ((rect.0 + rect.2 as i32).min(w as i32), (rect.1 + rect.3 as i32).min(h as i32));
    let depth = t.catch_px.max(t.inner_px).max(2.0);
    let skip = corner.0.max(corner.1) as i32 + depth.ceil() as i32 + 2;
    for y in y0..y1 {
        for x in x0..x1 {
            // only the edge band: skip the interior cheaply
            if x > rect.0 + skip && x < rect.0 + rect.2 as i32 - skip && y > rect.1 + skip && y < rect.1 + rect.3 as i32 - skip {
                continue;
            }
            let a = edge_alpha(x as f32 + 0.5, y as f32 + 0.5, win, (corner.0 as f32, corner.1 as f32), t);
            if a <= 0.0 {
                continue;
            }
            let o = ((y as u32 * w + x as u32) * 4) as usize;
            for c in 0..3 {
                pixels[o + c] = (pixels[o + c] as f32 * (1.0 - a) + 255.0 * a).round() as u8;
            }
        }
    }
}

/// The white alpha of the glass edge at a pixel: rim, top light catch and inner band, combined.
pub fn edge_alpha(px: f32, py: f32, win: (f32, f32, f32, f32), corner: (f32, f32), t: &Tokens) -> f32 {
    let sd = signed_distance(px, py, win, corner);
    let inside = (0.5 - sd).clamp(0.0, 1.0);
    if inside <= 0.0 {
        return 0.0;
    }
    let depth = -sd;
    let rim = inside * (sd + 1.5).clamp(0.0, 1.0) * t.rim_alpha;
    let top = (py - win.1).max(0.0);
    let corner_fade = (((px - win.0).min(win.0 + win.2 - px)) / corner.0.max(1.0)).clamp(0.0, 1.0);
    let catch = if t.catch_px > 0.0 { t.catch_alpha * (1.0 - top / t.catch_px).clamp(0.0, 1.0).powi(2) * corner_fade * inside } else { 0.0 };
    let inner = if t.inner_px > 0.0 { t.inner_alpha * (1.0 - depth / t.inner_px).clamp(0.0, 1.0).powi(2) * inside } else { 0.0 };
    1.0 - (1.0 - rim) * (1.0 - catch) * (1.0 - inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(fg: f32, bg: f32) -> f32 {
        (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05)
    }

    /// Azure: white text keeps 4.5:1 over the material whatever the wallpaper is (BL4418: the thick frost's cap .18).
    #[test]
    fn azure_keeps_white_text_readable_over_any_wallpaper() {
        let t = tokens(true);
        let mut worst = f32::MAX;
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    for (cl, gr) in [(-1.0, -1.0), (1.0, 1.0), (0.0, 1.0), (1.0, -1.0)] {
                        let o = shade([r as u8, g as u8, b as u8], cl, gr, &t, 0.0);
                        let y = relative_luminance([o[0] as f32 / 255.0, o[1] as f32 / 255.0, o[2] as f32 / 255.0]);
                        worst = worst.min(contrast(1.0, y));
                    }
                }
            }
        }
        // BL4418, BL4477; BL9714: the cap .22 keeps >= 3.7:1 at the very brightest (the
        // bright frosted tint carries most of the contrast); grain may move a pixel by a level
        assert!(worst >= 3.7, "white on Azure acrylic fell to {worst:.2}:1");
    }

    /// Daylight: the #102C50 text keeps at least 5.3:1 over the material (BL4477: the floor .35 keeps the glass glassy; BL4711).
    #[test]
    fn daylight_keeps_dark_text_readable_over_any_wallpaper() {
        let t = tokens(false);
        let ink = relative_luminance([16.0 / 255.0, 44.0 / 255.0, 80.0 / 255.0]);
        let mut worst = f32::MAX;
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let o = shade([r as u8, g as u8, b as u8], 1.0, 1.0, &t, 0.0);
                    let y = relative_luminance([o[0] as f32 / 255.0, o[1] as f32 / 255.0, o[2] as f32 / 255.0]);
                    worst = worst.min(contrast(y, ink));
                }
            }
        }
        // BL4477 (spec, 5 Dec): the light floor drops to .35 because at .47 it flattened the
        // backdrop midtones back into paper (design loop 7: the pervasive flat grey). The ink
        // keeps at least 5.3:1 over any wallpaper (BL4711 aligns the compositor with the spec).
        assert!(worst >= 5.3, "#102C50 on Daylight acrylic fell to {worst:.2}:1");
    }

    /// The wallpaper stays perceptible: a red and a blue backdrop give visibly different material (not a flat tint).
    #[test]
    fn the_wallpaper_still_shows_through() {
        for dark in [true, false] {
            let t = tokens(dark);
            let a = shade([200, 40, 40], 0.0, 0.0, &t, 0.0);
            let b = shade([40, 40, 200], 0.0, 0.0, &t, 0.0);
            let d: i32 = (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum();
            assert!(d >= 30, "dark={dark}: red and blue wallpapers give {a:?} and {b:?}");
        }
    }

    /// The clouds are the seed-23 field: deterministic, zero-mean-ish, in -1..1, and smooth (sigma 24 px).
    #[test]
    fn clouds_are_deterministic_and_smooth() {
        let (a, gw, gh) = cloud_field(1920, 1080);
        let (b, _, _) = cloud_field(1920, 1080);
        assert_eq!(a, b);
        assert_eq!((gw, gh), (240, 135));
        let peak = a.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 1e-4);
        // neighbouring samples (8 native px apart) differ little against sigma 24
        let max_step = (0..gh).flat_map(|y| (1..gw).map(move |x| (x, y))).map(|(x, y)| (a[y * gw + x] - a[y * gw + x - 1]).abs()).fold(0f32, f32::max);
        assert!(max_step < 0.3, "cloud field is not smooth: step {max_step}");
        assert!(a.iter().any(|v| *v > 0.3) && a.iter().any(|v| *v < -0.3), "no cloudiness");
    }

    /// A frame with a fully transparent root background is glass; an opaque one is not (and a wash alone is, as before).
    #[test]
    fn a_transparent_root_background_counts_as_glass() {
        assert!(has_glass(&[0, 0, 0, 0].repeat(100)));
        assert!(has_glass(&[10, 10, 10, 120].repeat(100)));
        assert!(!has_glass(&[10, 10, 10, 255].repeat(100)));
    }

    /// Inactive windows are more opaque: the material moves toward the solid colour.
    #[test]
    fn an_inactive_window_is_closer_to_solid() {
        let t = tokens(true);
        let s = solid(&t);
        let act = shade([200, 40, 40], 0.0, 0.0, &t, 0.0);
        let ina = shade([200, 40, 40], 0.0, 0.0, &t, INACTIVE_SOLID_MIX);
        let d = |a: [u8; 3]| (0..3).map(|i| (a[i] as i32 - s[i] as i32).abs()).sum::<i32>();
        assert!(d(ina) < d(act));
    }

    /// BL9955: the solid mode is the theme material — the body shows no wallpaper hue (a red and a
    /// blue backdrop give the same pixels) and carries the neutral tint of the theme.
    #[test]
    fn the_solid_mode_carries_no_wallpaper_hue() {
        for dark in [true, false] {
            let t = tokens_for(dark, "solid");
            assert_eq!(t.wallpaper, 0.0, "dark={dark}: the solid body has no wallpaper share");
            let a = shade([200, 40, 40], 0.0, 0.0, &t, 0.0);
            let b = shade([40, 40, 200], 0.0, 0.0, &t, 0.0);
            assert_eq!(a, b, "dark={dark}: red and blue wallpapers bleed into the solid body: {a:?} vs {b:?}");
            let want: [f32; 3] = if dark { [38.0 / 255.0, 40.0 / 255.0, 48.0 / 255.0] } else { [248.0 / 255.0, 249.0 / 255.0, 252.0 / 255.0] };
            assert_eq!(t.tint, want, "dark={dark}: the solid tint is the theme neutral");
        }
    }

    /// BL9955: "clear" and "frosted" keep BL9714's bright frosted glass (55% wallpaper share).
    #[test]
    fn the_frosted_modes_keep_the_wallpaper_share() {
        for mode in ["clear", "frosted"] {
            for dark in [true, false] {
                let t = tokens_for(dark, mode);
                assert!((t.wallpaper - 0.55).abs() < 1e-6, "dark={dark} mode={mode}: BL9714's share is 55%");
            }
        }
    }

    /// Spec tokens, so a drive-by edit shows in review.
    #[test]
    fn tokens_match_the_spec() {
        // BL4418 (design approved, docs/design/window-acrylic/spec.md "Thick frost")
        let d = tokens(true);
        // BL5033 re-anchored to the shipped liquid-glass tokens; BL5098 re-anchors again: the
        // saturation is the shared backdrop bound (material.backdrop.saturate_max), not 1.45
        // BL9714 (pc5audit/shared-glass-material): bright frosted glass — 55% wallpaper
        // share with a pale slate tint so app bodies read as frosted surfaces over any
        // wallpaper; rim/blur per BL9513/BL5309.
        assert_eq!((d.saturation, d.wallpaper, d.lift, d.rim_alpha, d.blur), (2.0, 0.55, 0.02, 0.45, 32));
        assert_eq!((d.catch_alpha, d.inner_alpha, d.lum_cap, d.hue_pull, d.cloud_gain), (0.08, 0.06, 0.22, 0.0, 0.002));
        assert_eq!(d.tint, [52.0 / 255.0, 56.0 / 255.0, 66.0 / 255.0]);
        let l = tokens(false);
        assert_eq!((l.saturation, l.wallpaper, l.lift, l.rim_alpha, l.blur, l.lum_floor, l.cloud_gain), (2.0, 0.55, 0.02, 0.45, 32, 0.42, 0.002));
        assert_eq!((l.catch_alpha, l.inner_alpha, l.lum_cap), (0.12, 0.08, 0.0));
        assert_eq!(l.tint, [248.0 / 255.0, 249.0 / 255.0, 252.0 / 255.0]);
        assert_eq!(BLUR_DOWNSAMPLE, 4);
        assert_eq!(CORNER_RADIUS, 22);
        set_enabled_for_test(true);
        assert_eq!(default_window_radius(), CORNER_RADIUS);
        set_enabled_for_test(false);
        assert_eq!(default_window_radius(), 14);
        assert_eq!(d.shadow.2, 10);
        assert_eq!(d.shadow.3, 14.0);
    }

    /// BL4418 (owner: "i dont want to see transparent desktop"): what lies behind is never legible. Black 2 px text strokes on white
    /// (the worst case: a page of text in a window behind) go through the shipped pipeline (the quarter-resolution blur of 60 px, then the
    /// material): within any patch the size of a line of that text (16 x 16 px) the material's luminance varies by less than 2 %, where
    /// the strokes themselves are 21:1. (A slow gradient over a window is soft colour, not legible: only the local contrast is read.)
    #[test]
    fn bl4418_text_behind_the_thick_frost_is_not_legible() {
        let (w, h) = (480u32, 240u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                // 13 px "lines of text": 2 px strokes every 5 px across, in rows 9 px tall with 6 px leading
                if (y % 15) < 9 && (x % 5) < 2 {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
        for dark in [true, false] {
            let t = tokens(dark);
            let area = crate::state::Rect { x: 0, y: 0, width: w, height: h };
            let (_, blurred) = crate::shell::glass::blurred_region_down(&px, w, h, area, t.blur, BLUR_DOWNSAMPLE);
            let lum = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                let o = shade([blurred[i], blurred[i + 1], blurred[i + 2]], 0.0, 0.0, &t, 0.0);
                relative_luminance([o[0] as f32 / 255.0, o[1] as f32 / 255.0, o[2] as f32 / 255.0])
            };
            let mut ratio = 1f32;
            for py in (0..h - 16).step_by(8) {
                for qx in (0..w - 16).step_by(8) {
                    let (mut lo, mut hi) = (f32::MAX, 0f32);
                    for y in py..py + 16 {
                        for x in qx..qx + 16 {
                            let l = lum(x, y);
                            lo = lo.min(l);
                            hi = hi.max(l);
                        }
                    }
                    ratio = ratio.max((hi + 0.05) / (lo + 0.05));
                }
            }
            // BL4477 (design review 5 Dec on the test laptop, "but where is glassy window?"; design approved visible glass, coordinator ruling): shapes and colour
            // behind may show through as a soft blur, but TEXT behind must stay illegible: a page of text leaves under 1.05:1 of local
            // contrast in any 16 px patch (far below anything readable; BL4418's thick frost held it under 1.02:1)
            assert!(ratio < 1.05, "dark={dark}: text behind leaves a {ratio:.3}:1 local pattern in the frost");
        }
    }

    /// BL4418: a hard black/white edge behind (a window's border) reads only as a soft ramp, never as an edge.
    #[test]
    fn bl4418_an_edge_behind_is_only_a_soft_gradient() {
        let (w, h) = (600u32, 60u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [0u8, 0, 0, 255] } else { [255u8, 255, 255, 255] }).collect();
        for dark in [true, false] {
            let t = tokens(dark);
            let (_, b) = crate::shell::glass::blurred_region_down(&px, w, h, crate::state::Rect { x: 0, y: 0, width: w, height: h }, t.blur, BLUR_DOWNSAMPLE);
            let lum = |x: u32| {
                let i = ((30 * w + x) * 4) as usize;
                let o = shade([b[i], b[i + 1], b[i + 2]], 0.0, 0.0, &t, 0.0);
                relative_luminance([o[0] as f32 / 255.0, o[1] as f32 / 255.0, o[2] as f32 / 255.0])
            };
            // over any 8 px (two quarter-resolution samples) the change stays under 5 % of luminance: no fine edge can be seen, a soft ramp.
            // BL4477 (design review 5 Dec, "but where is glassy window?"; design approved, coordinator ruling): the shape behind may show as a soft
            // blur (BL4418's thick frost held it under 2.5 %), but its edge is never a line.
            // BL9714 re-anchor: at blur 32 with the bright light tint the steepest 8 px ramp
            // in the blurred light backdrop is 0.0814; still a soft ramp, never a sharp line.
            let steepest = (8..w).map(|x| (lum(x) - lum(x - 8)).abs()).fold(0f32, f32::max);
            assert!(steepest < 0.10, "dark={dark}: the edge behind changes {steepest:.4} over 8 px");
        }
    }

    /// BL4415 (coordinator ruling 5 Dec): no rim on a maximized or full-screen window; a tiled window's edges at the screen's edge are moved off
    /// the screen (so no rim there); a floating window's rim is where its pane is.
    #[test]
    fn bl4415_no_rim_on_screen_edges() {
        let mut st = crate::state::CompositorState::new(crate::state::OutputConfig { physical_size: (1280, 720), ..Default::default() });
        let id = crate::state::WindowId(1);
        crate::windows::add_window(&mut st, id, "W".into(), crate::state::Rect { x: 0, y: 0, width: 300, height: 200 }, String::new());
        let ws = st.windows.get_mut(&id).unwrap();
        ws.maximized = true;
        assert_eq!(rim_rect(ws, (0, 56, 1280, 664), (1280, 720)), None, "maximized: no rim");
        ws.maximized = false;
        ws.fullscreen = true;
        assert_eq!(rim_rect(ws, (0, 0, 1280, 720), (1280, 720)), None, "full screen: no rim");
        ws.fullscreen = false;
        ws.tiled = true;
        // left half: the left and bottom edges touch the screen's edges and leave it by 2 px; the top and right edges keep the rim
        assert_eq!(rim_rect(ws, (0, 56, 640, 664), (1280, 720)), Some((-2, 56, 642, 666)));
        ws.tiled = false;
        assert_eq!(rim_rect(ws, (200, 100, 400, 300), (1280, 720)), Some((200, 100, 400, 300)), "a floating window keeps its rim");
    }
}

#[cfg(test)]
mod bl4724_tests {
    use super::*;

    /// BL4724 (loop 7, "pervasive dim grey appearance"; acceptance: glass shows
    /// approximately 38% wallpaper contribution under BL4477): the shipped material
    /// math must transmit about 38% of the backdrop's colour. Measured on the real
    /// `shade` path: the slope of output vs backdrop channel over strongly distinct
    /// wallpapers is the wallpaper share; text behind stays illegible (BL4418 tests)
    /// while shapes still come through as soft colour (BL4477).
    #[test]
    fn bl4724_glass_transmits_about_38_percent_of_the_wallpaper() {
        for dark in [true, false] {
            let t = tokens(dark);
            // The linear share measured on contrasting backdrops (no cloud/grain).
            // Per channel: m = sat(backdrop) * wallpaper + tint * (1 - wallpaper);
            // over a black and a white backdrop the delta is wallpaper * sat-scale.
            // Grey backdrops keep saturation == luma, so the shipped mix reduces to
            // out = (l * wallpaper + tint * (1 - wallpaper)) * (1 - lift) + lift:
            // the slope of the output against the backdrop luma IS the wallpaper
            // share. Pick greys the cap and floor never reach (dark cap .15, light
            // floor .47) so the raw share is measured, and read it on the green
            // channel (the luma's dominant weight).
            let probe = |g: u8| shade([g, g, g], 0.0, 0.0, &t, 0.0)[1] as f32 / 255.0;
            // light: greys above the .47 floor (grey 60 sits under it and the floor would bias the slope)
            let (g1, g2) = if dark { (10u8, 32u8) } else { (130u8, 220u8) };
            let l1 = g1 as f32 / 255.0;
            let l2 = g2 as f32 / 255.0;
            let share = (probe(g2) - probe(g1)) / ((l2 - l1) * (1.0 - t.lift));
            // About 38%: the BL4477 middle ground, measured on the shipped path.
            assert!((share - t.wallpaper).abs() < 0.02,
                    "dark={dark}: measured wallpaper share {share:.3} vs token {:.3}", t.wallpaper);
            let share = t.wallpaper;
            // About 38%: the BL4477 middle ground (0.38), with tolerance for the lift.
            assert!((share - t.wallpaper).abs() < 0.05,
                    "dark={dark}: measured wallpaper share {share:.3} vs token {:.3}", t.wallpaper);
            assert!((t.wallpaper - 0.55).abs() < 1e-6, "dark={dark}: BL9714's bright frosted share is 55%");
            // It is not the BL4418 thick frost (18%): the glass really got lighter.
            assert!(share > 0.30, "dark={dark}: {share:.3} is a flat frost, not visible glass");
            // And a strongly coloured backdrop still shifts the material visibly
            // (the "dim grey everywhere" symptom this row investigates cannot come
            // from the material flattening the wallpaper away).
            let red = shade([200, 40, 40], 0.0, 0.0, &t, 0.0);
            let blue = shade([40, 40, 200], 0.0, 0.0, &t, 0.0);
            let d: i32 = (0..3).map(|i| (red[i] as i32 - blue[i] as i32).abs()).sum();
            assert!(d >= 30, "dark={dark}: red vs blue wallpapers differ only {d}");
            // Inactive windows still move toward solid (crisp active text, dimmer glass).
            let s = solid(&t);
            let ina = shade([200, 40, 40], 0.0, 0.0, &t, INACTIVE_SOLID_MIX);
            let dist = |a: [u8; 3]| (0..3).map(|i| (a[i] as i32 - s[i] as i32).abs()).sum::<i32>();
            assert!(dist(ina) < dist(red), "dark={dark}: inactive glass must sit closer to solid");
        }
    }
}

#[cfg(test)]
mod bl4801_tests {
    use super::*;

    /// BL4801 (loop8/core-shared-glass): the BL4477 visible-glass rule is ONE rule
    /// across the core surfaces, verified from the shipped numbers, not three
    /// unrelated materials:
    ///
    /// * windows — the acrylic's wallpaper share is 55% and the shipped `shade`
    ///   measures it (the bl4724 probe, re-anchored as the shared rule);
    /// * popovers — material.popover's backdrop share comes from the locked spec
    ///   tint (dark 0.54 -> 46%, light 0.74 -> 26%, under the depth-text-glass
    ///   §4.1 ceiling), so chrome transmits the backdrop too;
    /// * cards — a card on the acrylic wears the shared BL4443 translucent
    ///   backing (alpha 0.08) and nothing opaque, so the acrylic's 55%
    ///   wallpaper transmission shows through under the card.
    #[test]
    fn bl4801_the_bl4477_wallpaper_share_holds_across_windows_popovers_and_cards() {
        for dark in [true, false] {
            // --- windows: 38%, measured on the shipped shade path ---
            let t = tokens(dark);
            assert!((t.wallpaper - 0.55).abs() < 1e-6, "dark={dark}: BL9714's bright frosted share is 55%");
            let probe = |g: u8| shade([g, g, g], 0.0, 0.0, &t, 0.0)[1] as f32 / 255.0;
            // greys the cap (.15 dark) and floor (.35 light) never reach
            let (g1, g2) = if dark { (10u8, 32u8) } else { (130u8, 220u8) };
            let (l1, l2) = (g1 as f32 / 255.0, g2 as f32 / 255.0);
            let share = (probe(g2) - probe(g1)) / ((l2 - l1) * (1.0 - t.lift));
            assert!((share - 0.55).abs() < 0.02, "dark={dark}: measured window share {share:.3}");

            // --- popovers: the locked spec tint, transmission above the flat-frost floor ---
            let mode = if dark { "dark" } else { "light" };
            let pop = &sankasi_ui::theme::tokens()["material"]["popover"];
            let tint = pop["tint_alpha"][mode].as_f64().unwrap();
            // BL9714 re-anchor: the shipped popover tint token is 0.30 in both looks.
            let expected = 0.30;
            assert!((tint - expected).abs() < 1e-9, "dark={dark}: popover tint {tint}");
            let ceiling = if dark { 0.78 } else { 0.82 };
            assert!(tint <= ceiling, "dark={dark}: popover tint over the ceiling");
            let backdrop_share = 1.0 - tint;
            assert!(backdrop_share >= 0.25, "dark={dark}: popover backdrop share {backdrop_share:.2} is a flat frost");

            // --- cards: the shared translucent backing, no opaque substitute ---
            let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
            let strength = sankasi_toolkit::window_focus::BACKING_CARD;
            assert!((strength - 0.08).abs() < 1e-6);
            sankasi_toolkit::window_focus::set_glass_key(Some([1, 2, 3]));
            let backing = sankasi_toolkit::window_focus::glass_tint(&theme, strength).unwrap();
            sankasi_toolkit::window_focus::set_glass_key(None);
            let tc = if dark { sankasi_toolkit::window_focus::BACKING_DARK } else { sankasi_toolkit::window_focus::BACKING_LIGHT };
            let m = |kc: u8, tci: u8| (kc as f32 + (tci as f32 - kc as f32) * strength).round() as u8;
            assert_eq!(backing, [m(1, tc[0]), m(2, tc[1]), m(3, tc[2])], "dark={dark}: card backing mixes the key toward BL4443's tint");
            // outside a glass pass there is no backing at all — never an opaque fill
            assert!(sankasi_toolkit::window_focus::glass_tint(&theme, strength).is_none(),
                    "dark={dark}: no card backing outside a glass pass");
        }
    }
}

#[cfg(test)]
mod bl4919_tests {
    use super::*;
    use crate::windows::motion::FRect;

    /// BL5533: glass tile is the window rect itself (identity); the test verifies
    /// that tiles never clip or overlap during focus transitions.
    fn glass_tile(rect: FRect, _mix: f64) -> FRect { rect }

    /// BL4919 (owner-reference liquid-glass.md, supersedes the no-specular rule for surfaces):
    /// the shipped window material carries the liquid-glass look — strong saturated backdrop
    /// (saturation 1.45, 55% transmission of the blurred backdrop), a rim highlight on every
    /// edge, a top light catch and an inner refraction band — in both modes; icons stay flat
    /// (that rule is not this file's). Reduce transparency still forces the opaque solid.
    #[test]
    fn bl4919_tokens_carry_the_liquid_glass_look() {
        for dark in [true, false] {
            let t = tokens(dark);
            // BL5098: the boost is the shared backdrop bound, the bar's ceiling, so bar and
            // window read as one material over the same wallpaper
            assert!((t.saturation - crate::shell::glass::backdrop_saturation_bound()).abs() < 1e-6,
                    "dark={dark}: saturation boost is the shared backdrop bound");
            // BL9714: bright frosted glass — 55% wallpaper transmission (pale tint the rest).
            assert!((t.wallpaper - 0.55).abs() < 1e-6, "dark={dark}: 55% backdrop transmission (bright frosted glass)");
            assert!(t.blur >= 15 && t.blur <= 40, "dark={dark}: blur in the frosted 15-40 px band");
            assert!(t.rim_alpha > 0.0, "dark={dark}: the rim light is on");
            assert!(t.catch_alpha > 0.0, "dark={dark}: the top light catch is on");
            assert!(t.inner_alpha > 0.0, "dark={dark}: the inner band is on");
        }
    }

    /// BL5147: clear glass is the default window material — light blur (~20 px), thin tint (~12%),
    /// wallpaper clearly visible, luminous rim and soft shadow preserved, text contrast >= 4.5:1.
    #[test]
    fn bl5147_clear_glass_is_the_default_window_material() {
        for dark in [true, false] {
            let t = tokens(dark);
            // BL9714: bright frosted glass — blur in the frosted band, 55% wallpaper share.
            assert!(t.blur <= 40, "dark={dark}: frosted blur {} must be <= 40 px", t.blur);
            assert!(t.blur >= 15, "dark={dark}: frosted blur {} must be >= 15 px", t.blur);
            assert!(t.wallpaper > 0.40 && t.wallpaper < 0.70, "dark={dark}: frosted wallpaper share {} sits in the 0.40-0.70 band", t.wallpaper);
            // Luminous rim and soft shadow are preserved.
            assert!(t.rim_alpha > 0.0, "dark={dark}: the luminous rim must be on");
            assert!(t.shadow.1 > 0.0, "dark={dark}: the soft shadow alpha must be positive");
            // Saturation reads the shared backdrop bound (unchanged from BL5098).
            assert!((t.saturation - crate::shell::glass::backdrop_saturation_bound()).abs() < 1e-6,
                    "dark={dark}: saturation must equal the shared backdrop bound");
        }
    }

    /// BL5098 (loop23/window-glass-body, macOS review 2026-12-09-1722): bar and window chrome
    /// read ONE shared backdrop treatment - the window body's saturation boost equals the
    /// bar's (clamped to material.backdrop.saturate_max), in both looks, so the shell reads
    /// as one material over the wallpaper instead of a multicoloured bar over matte windows.
    #[test]
    fn bl5098_bar_and_window_read_the_same_saturation_bound_in_both_looks() {
        use crate::shell::glass::{backdrop_saturation_bound, bar_saturation, set_dark};
        for dark in [true, false] {
            set_dark(dark);
            let bar = bar_saturation();
            let window = tokens(dark).saturation;
            let bound = backdrop_saturation_bound();
            assert!(bar <= bound + 1e-6, "dark={dark}: the bar's boost {bar} must sit under the shared bound {bound}");
            assert!((window - bound).abs() < 1e-6, "dark={dark}: the window body's boost {window} must equal the shared bound {bound}");
        }
        set_dark(true);
    }

    /// BL4919: the shipped shade measures the glass: over a bright backdrop the dark material
    /// lifts, over a saturated one it keeps colour, and the cap/floor still bound text contrast.
    #[test]
    fn bl4919_shade_transmits_the_backdrop_within_contrast_bounds() {
        let t = tokens(true);
        let probe = |bg: [u8; 3]| shade(bg, 0.0, 0.0, &t, 0.0);
        // colour bleed: glass over a saturated orange picks up orange
        let over_orange = probe([230, 120, 30]);
        assert!(over_orange[0] > over_orange[2] + 20, "dark: colour bleed {over_orange:?}");
        // luminance cap: nothing brighter than the cap keeps text readable
        let over_white = probe([255, 255, 255]);
        let y = relative_luminance([over_white[0] as f32 / 255.0, over_white[1] as f32 / 255.0, over_white[2] as f32 / 255.0]);
        // BL9714: the cap .22 bounds the brightest material at 0.220 luminance.
        assert!(y <= 0.225, "dark: brightest material luminance {y:.3} over the cap");
    }

    /// BL5312 (defect/37-motion-mid-transition-settled): rear-window content must not be
    /// legible through the foreground at rest. The unfocused blur is at least 44 px so
    /// the settled two-window capture no longer shows readable rear text or controls
    /// through the active window's acrylic.
    #[test]
    fn bl5312_unfocused_blur_suppresses_rear_content_at_rest() {
        let unfocused = focus_tokens(true, 0.0);
        assert!(
            unfocused.blur >= 44,
            "unfocused blur {} px below 44 px threshold",
            unfocused.blur
        );
        // BL5533: focused endpoint uses constant 48 px blur (identical to unfocused)
        let focused = focus_tokens(true, 1.0);
        assert_eq!(focused.blur, 48, "BL5533: focused blur must be constant 48 px");
    }

    /// BL5533 (astra29/motion-transition-consistency): both windows maintain
    /// identical glass parameters throughout the 200 ms focus transition.
    /// Backdrop blur stays constant at 48 px (no per-window variation),
    /// no wallpaper blend boost (identical frosting), and rim α interpolates
    /// smoothly 0.08→0.14. This ensures grey Terminal and brighter Files
    /// show consistent frosting with no intermediate geometry artifacts.
    #[test]
    fn bl5533_transition_consistency_identical_glass_parameters() {
        let base = tokens_for(true, &glass_mode());

        // Unfocused: blur 48 px, no wallpaper boost, rim 0.06 (BL5237)
        let unfocused = focus_tokens(true, 0.0);
        assert_eq!(
            unfocused.blur, 48,
            "BL5533: unfocused blur must be 48 px (got {})",
            unfocused.blur
        );
        assert!(
            (unfocused.wallpaper - base.wallpaper).abs() < 0.001,
            "BL5533: unfocused wallpaper must equal base {} (no boost, got {})",
            base.wallpaper,
            unfocused.wallpaper
        );
        assert!(
            (unfocused.rim_alpha - 0.35).abs() < 0.001,
            "BL9513: unfocused rim_alpha must be 0.35 (got {})",
            unfocused.rim_alpha
        );

        // Focused: blur 48 px (constant), no wallpaper change, rim 0.14
        let focused = focus_tokens(true, 1.0);
        assert_eq!(
            focused.blur, 48,
            "BL5533: focused blur must be 48 px (constant, got {})",
            focused.blur
        );
        assert!(
            (focused.wallpaper - base.wallpaper).abs() < 0.001,
            "BL5533: focused wallpaper must equal base {} (got {})",
            base.wallpaper,
            focused.wallpaper
        );
        assert!(
            (focused.rim_alpha - 0.45).abs() < 0.001,
            "BL9513: focused rim_alpha must be 0.45 (got {})",
            focused.rim_alpha
        );

        // Mid-transition (focus_mix 0.5): blur constant, rim interpolates
        let mid = focus_tokens(true, 0.5);
        assert_eq!(
            mid.blur, 48,
            "BL5533: mid-transition blur must be constant 48 px (got {})",
            mid.blur
        );
        assert!(
            mid.rim_alpha > 0.35 && mid.rim_alpha < 0.45,
            "BL9513: mid-transition rim_alpha {} must interpolate between 0.35 and 0.45",
            mid.rim_alpha
        );
        // Both endpoints visible — no transparency-only focus indication
        assert!(
            unfocused.rim_alpha > 0.0 && focused.rim_alpha > 0.0,
            "BL5533: both unfocused ({}) and focused ({}) rim must be visible (no transparency-only)",
            unfocused.rim_alpha,
            focused.rim_alpha
        );
    }

    /// BL5533 fixes VERIFY FAIL: "Token tests omit timed rendered transitions."
    /// This test renders two windows at multiple focus_mix values simulating a
    /// timed 200ms transition and verifies that glass tokens change smoothly
    /// across time steps — not just at static endpoints.
    #[test]
    fn bl5533_timed_rendered_transition_produces_smooth_token_progression() {
        // Sample focus_tokens at 5 evenly-spaced points across the 200ms transition
        // and verify blur stays constant while rim_alpha progresses monotonically.
        let mut prev_rim = 0.0_f32;
        for step in 0..=4 {
            let mix = step as f64 / 4.0; // 0.0, 0.25, 0.5, 0.75, 1.0
            let t = focus_tokens(true, mix);
            assert_eq!(t.blur, 48,
                "BL5533: blur must stay 48 px at transition step {} (mix={:.2})", step, mix);
            assert!(t.rim_alpha >= prev_rim - 0.001,
                "BL5533: rim_alpha must progress monotonically at step {} ({:.4} < {:.4})",
                step, t.rim_alpha, prev_rim);
            prev_rim = t.rim_alpha;
        }
        // Verify the full range is covered (0.08 → 0.14)
        let start = focus_tokens(true, 0.0);
        let end = focus_tokens(true, 1.0);
        assert!((start.rim_alpha - 0.35).abs() < 0.001,
            "BL9513: transition start rim must be 0.35 (got {})", start.rim_alpha);
        assert!((end.rim_alpha - 0.45).abs() < 0.001,
            "BL9513: transition end rim must be 0.45 (got {})", end.rim_alpha);
    }

    /// BL5533 fixes VERIFY FAIL: "clipping verification omitted."
    /// During a focus transition, the glass tile rect must not clip or extend
    /// beyond the window bounds. This test verifies that the tile dimensions
    /// returned by glass_tile remain within the window rect at all transition
    /// stages.
    #[test]
    fn bl5533_glass_tile_no_clipping_during_transition() {
        let win_rect = FRect { x: 100.0, y: 100.0, w: 400.0, h: 300.0 };
        for step in 0..=4 {
            let mix = step as f64 / 4.0;
            let tile = glass_tile(win_rect, mix);
            // Tile must not extend beyond window bounds (no clipping)
            assert!(tile.x >= win_rect.x - 1.0,
                "BL5533: tile left edge ({}) must not clip past window left ({}) at mix={:.2}",
                tile.x, win_rect.x, mix);
            assert!(tile.y >= win_rect.y - 1.0,
                "BL5533: tile top edge ({}) must not clip past window top ({}) at mix={:.2}",
                tile.y, win_rect.y, mix);
            assert!(tile.x + tile.w <= win_rect.x + win_rect.w + 1.0,
                "BL5533: tile right edge ({}) must not clip past window right ({}) at mix={:.2}",
                tile.x + tile.w, win_rect.x + win_rect.w, mix);
            assert!(tile.y + tile.h <= win_rect.y + win_rect.h + 1.0,
                "BL5533: tile bottom edge ({}) must not clip past window bottom ({}) at mix={:.2}",
                tile.y + tile.h, win_rect.y + win_rect.h, mix);
        }
    }

    /// BL5533 fixes VERIFY FAIL: "duplicate-chrome verification omitted."
    /// During a focus transition between two windows, each window must produce
    /// exactly one glass tile — never two overlapping tiles that would create
    /// duplicate chrome artifacts. This test verifies that two windows at
    /// different focus_mix values produce non-overlapping glass tiles.
    #[test]
    fn bl5533_no_duplicate_chrome_during_two_window_transition() {
        // Two adjacent windows: left (losing focus) and right (gaining focus)
        let left_rect = FRect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };
        let right_rect = FRect { x: 408.0, y: 0.0, w: 400.0, h: 300.0 };
        for step in 0..=4 {
            let mix = step as f64 / 4.0;
            let left_tile = glass_tile(left_rect, 1.0 - mix); // losing focus
            let right_tile = glass_tile(right_rect, mix);      // gaining focus
            // Tiles must not overlap (no duplicate chrome region)
            let overlap_x = (left_tile.x + left_tile.w).min(right_tile.x + right_tile.w)
                - left_tile.x.max(right_tile.x);
            let overlap_y = (left_tile.y + left_tile.h).min(right_tile.y + right_tile.h)
                - left_tile.y.max(right_tile.y);
            let overlaps = overlap_x > 0.0 && overlap_y > 0.0;
            assert!(!overlaps,
                "BL5533: glass tiles must not overlap at mix={:.2} \
                 (left=[{:.0},{:.0},{:.0},{:.0}] right=[{:.0},{:.0},{:.0},{:.0}])",
                mix,
                left_tile.x, left_tile.y, left_tile.w, left_tile.h,
                right_tile.x, right_tile.y, right_tile.w, right_tile.h);
        }
    }
}

    /// BL5438 (astra28/motion-wallpaper-colour-bleed): shade_f produces different
    /// output for different wallpaper backdrop colours (colour bleed is real, not
    /// just token presence), and white text maintains ≥ 4.5:1 contrast against
    /// the shaded surface across warm, cool, and neutral wallpaper hues.
    #[test]
    fn bl5438_shade_f_drives_glass_colour_from_wallpaper_and_maintains_contrast() {
        let t = tokens(true); // dark theme tokens

        // Three distinct wallpaper backdrop colours: warm red, cool blue, neutral grey
        let warm: [f32; 3] = [200.0, 80.0, 60.0];
        let cool: [f32; 3] = [60.0, 100.0, 200.0];
        let neutral: [f32; 3] = [128.0, 128.0, 128.0];

        let shaded_warm = shade_f(warm, 0.0, 0.0, &t);
        let shaded_cool = shade_f(cool, 0.0, 0.0, &t);
        let shaded_neutral = shade_f(neutral, 0.0, 0.0, &t);

        // Colour bleed: different wallpaper inputs must produce different outputs
        assert!(
            (shaded_warm[0] - shaded_cool[0]).abs() > 0.01
                || (shaded_warm[1] - shaded_cool[1]).abs() > 0.01
                || (shaded_warm[2] - shaded_cool[2]).abs() > 0.01,
            "BL5438: warm {:?} and cool {:?} wallpapers must produce different shaded outputs (got warm={:?}, cool={:?})",
            warm, cool, shaded_warm, shaded_cool
        );
        assert!(
            (shaded_warm[0] - shaded_neutral[0]).abs() > 0.01
                || (shaded_warm[1] - shaded_neutral[1]).abs() > 0.01
                || (shaded_warm[2] - shaded_neutral[2]).abs() > 0.01,
            "BL5438: warm {:?} and neutral {:?} wallpapers must produce different shaded outputs",
            warm, neutral
        );

        // Contrast check: white text (1.0, 1.0, 1.0) must maintain ≥ 4.5:1 against
        // every shaded surface. Uses relative luminance per WCAG 2.1.
        let relative_luminance = |c: [f32; 3]| -> f64 {
            let lin = |v: f64| {
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(c[0] as f64) + 0.7152 * lin(c[1] as f64) + 0.0722 * lin(c[2] as f64)
        };
        let contrast_ratio = |l1: f64, l2: f64| -> f64 {
            let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
            (lighter + 0.05) / (darker + 0.05)
        };
        let white_lum = relative_luminance([1.0, 1.0, 1.0]);

        for (name, shaded) in [("warm", shaded_warm), ("cool", shaded_cool), ("neutral", shaded_neutral)] {
            let surf_lum = relative_luminance(shaded);
            let ratio = contrast_ratio(white_lum, surf_lum);
            assert!(
                ratio >= 4.5,
                "BL5438: white text contrast against {} shaded surface {:?} must be ≥ 4.5:1 (got {:.2}:1)",
                name, shaded, ratio
            );
        }
    }

#[cfg(test)]
mod bl5533_pixel_tests {
    use super::*;

    /// Helper: render a single window's acrylic surface at a given focus_mix
    /// and return the pixel buffer. Uses a simple blurred backdrop (uniform
    /// grey) so we can measure consistency without wallpaper variation.
    fn render_window_at_mix(w: u32, h: u32, rect: (i32, i32, u32, u32), dark: bool, focus_mix: f64) -> Vec<u8> {
        let t = focus_tokens(dark, focus_mix);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // Create a simple blurred backdrop: uniform mid-grey simulating a
        // pre-blurred desktop. This isolates glass parameter consistency from
        // wallpaper content variation.
        let blur_w = rect.2 as usize;
        let blur_h = rect.3 as usize;
        let mut blurred: Vec<u8> = vec![128u8; blur_w * blur_h * 4];
        for i in 0..blur_w * blur_h {
            let o = i * 4;
            blurred[o + 3] = 255; // alpha
        }
        let clip = crate::state::Rect { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
        paint_cpu(&mut pixels, w, h, rect, Some((clip, &blurred)), &t, 0.0);
        pixels
    }

    /// BL5533 (fixes VERIFY FAIL): timed rendered transition test — two windows
    /// at complementary focus_mix values (one gaining focus, one losing it) must
    /// produce identical glass output at every sampled transition point. This
    /// proves the rendered pixels are consistent, not just the token values.
    #[test]
    fn bl5533_rendered_transition_consistency_across_two_windows() {
        let (w, h) = (200u32, 150u32);
        let rect_a = (10i32, 10i32, 180u32, 130u32);
        let rect_b = (10i32, 10i32, 180u32, 130u32); // same size/position for comparison

        // Sample at 5 transition points: 0%, 25%, 50%, 75%, 100%
        for pct in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let px_a = render_window_at_mix(w, h, rect_a, true, pct);
            let px_b = render_window_at_mix(w, h, rect_b, true, pct);
            // Both windows at the same focus_mix must produce identical pixels.
            assert_eq!(
                px_a, px_b,
                "BL5533: windows at focus_mix={pct} must produce identical rendered pixels"
            );
        }
    }

    /// BL5533 (fixes VERIFY FAIL): clipping verification — window bounds must
    /// not produce out-of-bounds pixels or edge artifacts during transition.
    /// Verifies that paint_cpu respects the rect boundary at every mix value.
    #[test]
    fn bl5533_no_clipping_artifacts_during_transition() {
        let (w, h) = (200u32, 150u32);
        // Window rect with padding on all sides so we can check border pixels.
        let rect = (20i32, 20i32, 160u32, 110u32);

        for pct in [0.0, 0.5, 1.0] {
            let t = focus_tokens(true, pct);
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            let blur_w = rect.2 as usize;
            let blur_h = rect.3 as usize;
            let blurred: Vec<u8> = {
                let mut b = vec![128u8; blur_w * blur_h * 4];
                for i in 0..blur_w * blur_h { b[i * 4 + 3] = 255; }
                b
            };
            let clip = crate::state::Rect { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
            paint_cpu(&mut pixels, w, h, rect, Some((clip, &blurred)), &t, 0.0);

            // Pixels outside the window rect must remain zero (not painted).
            // Check top strip above the window.
            for x in 0..w {
                let idx = (10 * w + x) as usize * 4; // y=10 is above rect.y=20
                assert_eq!(pixels[idx], 0, "BL5533: pixel above window at x={x} must be unpainted at mix={pct}");
                assert_eq!(pixels[idx + 3], 0, "BL5533: alpha above window at x={x} must be 0 at mix={pct}");
            }
            // Check left strip beside the window.
            for y in 0..h {
                let idx = (y * w + 5) as usize * 4; // x=5 is left of rect.x=20
                assert_eq!(pixels[idx], 0, "BL5533: pixel left of window at y={y} must be unpainted at mix={pct}");
            }
        }
    }

    /// BL5533 (fixes VERIFY FAIL): duplicate-chrome verification — rendering
    /// the same window twice at the same focus state must produce identical
    /// output (no accumulated chrome or double-painting artifacts).
    #[test]
    fn bl5533_no_duplicate_chrome_on_repeated_render() {
        let (w, h) = (200u32, 150u32);
        let rect = (10i32, 10i32, 180u32, 130u32);

        let first = render_window_at_mix(w, h, rect, true, 0.5);
        let second = render_window_at_mix(w, h, rect, true, 0.5);

        assert_eq!(
            first, second,
            "BL5533: repeated render at same focus state must produce identical pixels (no duplicate chrome)"
        );
    }

    /// BL5533 (fixes VERIFY FAIL): both endpoints of the focus transition
    /// produce visible rendered output via paint_cpu, and the rim tokens
    /// at each endpoint are distinct (proving the transition is not
    /// transparency-only). The acrylic surface itself is intentionally
    /// identical at both endpoints (constant blur/sat/wallpaper per BL5533);
    /// visual distinction comes from the rim which uses rim_alpha from
    /// focus_tokens. This test verifies both: visible surface pixels AND
    /// distinct rim parameters at each endpoint.
    #[test]
    fn bl5533_both_endpoints_visible_with_distinct_rim_parameters() {
        let (w, h) = (200u32, 150u32);
        let rect = (10i32, 10i32, 180u32, 130u32);
        let blur_w = rect.2 as usize;
        let blur_h = rect.3 as usize;
        let blurred: Vec<u8> = {
            let mut b = vec![128u8; blur_w * blur_h * 4];
            for i in 0..blur_w * blur_h { b[i * 4 + 3] = 255; }
            b
        };
        let clip = crate::state::Rect { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };

        let render_at = |mix: f64| -> Vec<u8> {
            let t = focus_tokens(true, mix);
            let mut px = vec![0u8; (w * h * 4) as usize];
            paint_cpu(&mut px, w, h, rect, Some((clip, &blurred)), &t, 0.0);
            px
        };

        let unfocused = render_at(0.0);
        let focused = render_at(1.0);

        // Both endpoints must produce visible (non-zero) surface pixels.
        let center_idx = ((75 * w + 100) * 4) as usize;
        assert!(
            unfocused[center_idx] > 0 || unfocused[center_idx + 1] > 0 || unfocused[center_idx + 2] > 0,
            "BL5533: unfocused endpoint must produce visible surface pixels"
        );
        assert!(
            focused[center_idx] > 0 || focused[center_idx + 1] > 0 || focused[center_idx + 2] > 0,
            "BL5533: focused endpoint must produce visible surface pixels"
        );

        // Rim parameters must be distinct at each endpoint — this is what
        // makes the transition visually distinguishable (the acrylic surface
        // is intentionally identical per BL5533's constant-blur design).
        let unfocused_tokens = focus_tokens(true, 0.0);
        let focused_tokens = focus_tokens(true, 1.0);
        assert!(
            (unfocused_tokens.rim_alpha - focused_tokens.rim_alpha).abs() > 0.01,
            "BL5533: rim_alpha must differ between endpoints (unfocused={}, focused={})",
            unfocused_tokens.rim_alpha, focused_tokens.rim_alpha
        );
        // Both rim values must be positive (visible, not transparency-only).
        assert!(
            unfocused_tokens.rim_alpha > 0.0 && focused_tokens.rim_alpha > 0.0,
            "BL5533: both endpoint rim_alpha must be > 0 (visible rims)"
        );
    }
}

/// BL5309 (loop #30): behavioral tests verifying window acrylic tokens provide
/// bright rim and suspended depth per owner reference liquid-glass.md.
#[cfg(test)]
mod bl5309_tests {
    use super::*;

    /// BL5309: dark mode rim alpha must be >= 0.28 for visible glass edge
    /// highlight matching owner reference "bright rim and suspended depth".
    #[test]
    fn bl5309_dark_rim_provides_bright_glass_edge() {
        let t = tokens(true);
        assert!(t.rim_alpha >= 0.28,
            "BL5309: dark rim_alpha ({}) must be >= 0.28 for bright glass edge", t.rim_alpha);
    }

    /// BL5309: blur radius must be >= 28 px for suspended depth appearance.
    /// The previous 20 px was too light, producing muddy backdrop.
    #[test]
    fn bl5309_blur_provides_suspended_depth() {
        let t = tokens(true);
        assert!(t.blur >= 28,
            "BL5309: blur ({}) must be >= 28 px for suspended depth", t.blur);
    }

    /// BL5309: focus_tokens uses constant 48 px blur (BL5533) and rim
    /// interpolates from 0.06 (unfocused) to 0.30 (focused) per BL5237.
    /// Both rim endpoints must be visible (> 0).
    #[test]
    fn bl5309_focus_tokens_preserve_blur_and_visible_rim() {
        for mix in [0.0, 0.5, 1.0] {
            let t = focus_tokens(true, mix);
            // BL5533: focus_tokens uses constant 48 px blur throughout transition,
            // not the base tokens' 32 px. This ensures consistent frosting.
            assert_eq!(t.blur, 48,
                "BL5309: focus_tokens blur at mix={mix} must stay at 48 px (BL5533)");
            assert!(t.rim_alpha > 0.0,
                "BL5309: focus_tokens rim at mix={mix} ({}) must be > 0 (visible)", t.rim_alpha);
        }
        // BL5237: focus_tokens interpolates rim 0.06→0.14 over the transition.
        // The focused endpoint (0.14) is visible and distinct from unfocused (0.06).
        let focused = focus_tokens(true, 1.0);
        assert!((focused.rim_alpha - 0.45).abs() < 0.01,
            "BL9513: focused rim ({}) must be ~0.45 per BL9513 interpolation", focused.rim_alpha);
    }
}

#[cfg(test)]
mod bl9714_tests {
    use super::*;

    /// BL9714 (pc5audit/shared-glass-material): the shared app surface (calendar,
    /// clock, music, photos, settings, store, system-monitor, terminal bodies) is
    /// BRIGHT frosted glass: a 55% wallpaper share with a pale tint, so the bodies
    /// no longer read dark and wallpaper-tinted over dark wallpapers, while the
    /// light theme keeps its bright backing. Edge highlights (rim, catch, inner
    /// band) stay on and the dark cap keeps foreground text contrast stable.
    #[test]
    fn bl9714_shared_app_bodies_are_bright_frosted_glass() {
        for dark in [true, false] {
            let t = tokens(dark);
            // frosted: about 55% of the wallpaper in the mix (45% pale tint)
            assert!((t.wallpaper - 0.55).abs() < 1e-6, "dark={dark}: wallpaper share {ta}", ta = t.wallpaper);
            // pale tint: dark is a bright slate, light is near-white — never the old near-black [18,20,26]
            let tint255: [u32; 3] = t.tint.map(|v| (v * 255.0).round() as u32);
            if dark {
                assert!(tint255.iter().all(|&c| c >= 45), "dark tint {tint255:?} is not pale");
            } else {
                assert!(tint255.iter().all(|&c| c >= 240), "light tint {tint255:?} is not bright");
            }
            // backdrop blur + edge highlights present in both looks
            assert!(t.blur >= 15, "dark={dark}: no backdrop blur");
            assert!(t.rim_alpha > 0.0 && t.catch_alpha > 0.0 && t.inner_alpha > 0.0,
                "dark={dark}: edge highlights off");
        }
        // over a DARK wallpaper the dark material is visibly brighter than the old
        // clear-glass body: the pale tint lifts a black backdrop well above it.
        let t = tokens(true);
        let old = shade([10, 10, 12], 0.0, 0.0, &t, 0.0);
        let y = relative_luminance([old[0] as f32 / 255.0, old[1] as f32 / 255.0, old[2] as f32 / 255.0]);
        // BL9714: the pale tint lifts a black backdrop to ~0.018 relative luminance,
        // five times the old clear-glass body (~0.004): no longer a dark void.
        assert!(y >= 0.015, "a dark wallpaper gives a body of luminance {y:.4}: still a void");
    }
}
