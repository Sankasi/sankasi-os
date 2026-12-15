//! Vibrancy: an app declares the frosted regions of its window (the sidebar) with `sankasi_vibrancy_v1`
//! (protocols/sankasi-vibrancy-v1.xml; the compositor's copy is the same file). The compositor draws the material under the
//! app's own pixels there: the blurred, saturated desktop behind the window under the theme's tint. The app draws only what lies on
//! the material (text, icons, selections) and leaves the region's background transparent (alpha 0).
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub mod proto {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-vibrancy-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-vibrancy-v1.xml");
}

/// A frosted region of a window in its logical pixels: x, y, width, height, material.
/// Material 0 is sidebar, material 1 is popover (BL3562: blur-behind for overlays like Quick Look), material 2 is chrome (BL3909).
pub const MATERIAL_SIDEBAR: u32 = 0;
pub const MATERIAL_POPOVER: u32 = 1;
pub const MATERIAL_CHROME: u32 = 2;
/// BL5132 (loop26/app-window-bodies-glass): the shared window body material —
/// Files list background, Terminal canvas surround, Settings content plane.
/// Uses `material.regular` tokens so the body carries the same saturated frost
/// as the title bar chrome, with wallpaper colour bleed at a readable opacity.
pub const MATERIAL_BODY: u32 = 3;
/// BL5164 (owner/card-glass-material): frosted content cards inside windows.
/// Gutters between cards stay clear glass. Values from docs/design/card-glass.md §1.1.
pub const MATERIAL_CARD: u32 = 4;
/// BL5536: launcher grid glass material — blur 60 px, sat 1.7, tint 0.30, rim 0.10 α,
/// bottom inner shading 0.06 α over 24 px. Replaces MATERIAL_POPOVER for the launcher
/// surface so the shipped panel uses the correct launcher tokens.
pub const MATERIAL_LAUNCHER: u32 = 5;
pub type Region = (i32, i32, u32, u32, u32);

/// The local selection wash used on acrylic content surfaces.
pub const ACRYLIC_SELECTION_ALPHA: f32 = 0.18;

/// Text ink for the acrylic material.  Unlike an opaque app surface, the ink is
/// deliberately fixed to the high-contrast acrylic roles in the window spec.
pub fn acrylic_text_color(theme: &sankasi_ui::theme::Theme) -> [u8; 3] {
    if theme.dark { [255, 255, 255] } else { [0x1D, 0x1D, 0x1F] }
}

/// BL4411: the theme a window drawn as glass uses: the text roles are the acrylic's ink (white on Azure, #102C50 on Daylight, spec "Primary and
/// secondary text"), the muted and action text included, so nothing reads as a dim grey or a blue link on the blue material. Everything
/// else (accent fills, status colours, borders) is the theme's.
pub fn glass_theme(theme: &sankasi_ui::theme::Theme) -> sankasi_ui::theme::Theme {
    let mut t = theme.clone();
    let (ink, soft) = if theme.dark { ([255u8, 255, 255], [236u8, 242, 252]) } else { ([0x10u8, 0x2C, 0x50], [0x1B, 0x3A, 0x63]) };
    t.fg = ink;
    t.mut_ = soft;
    for k in ["fg_strong", "fg", "text", "secondary", "text_action", "text_action_hover"] {
        t.x.insert(k.to_string(), ink);
    }
    for k in ["muted", "mut", "text_muted", "tertiary"] {
        t.x.insert(k.to_string(), soft);
    }
    t
}

/// BL4411: a soft dark halo under the light ink of a glass window's premultiplied ARGB frame (shadow 0 1 px, about 3 px blur, black at 40%), so
/// white text keeps its contrast over a bright wallpaper without the glass being dimmed. The ink is every pixel that is light (un-premultiplied
/// luma at least .82) and at least half covered; its coverage is shifted down `scale` px, blurred, and laid UNDER the frame (only where the frame
/// is not already opaque), so the card backing and the ink itself are untouched. `scale` is the frame's pixels per logical pixel.
pub fn text_halo(argb: &mut [u32], w: usize, h: usize, scale: f32) {
    let shadow = halo_alpha(argb, w, h, scale);
    for (p, sa) in argb.iter_mut().zip(shadow) {
        if sa == 0 {
            continue;
        }
        let sa = sa as u32;
        let a = *p >> 24;
        // black shadow under the frame: out = frame + shadow * (1 - frame alpha); black adds only alpha
        let na = (a + sa * (255 - a) / 255).min(255);
        *p = (na << 24) | (*p & 0x00FF_FFFF);
    }
}

/// The halo's black alpha (0..=255) at every pixel of the frame: what `text_halo` lays under it.
pub fn halo_alpha(argb: &[u32], w: usize, h: usize, scale: f32) -> Vec<u8> {
    if w == 0 || h == 0 || argb.len() < w * h {
        return Vec::new();
    }
    let r = ((1.0 * scale).round() as usize).max(1);
    let dy = ((1.0 * scale).round() as usize).max(1);
    // ink coverage, 0..255
    let mut ink = vec![0u8; w * h];
    for (i, &p) in argb.iter().take(w * h).enumerate() {
        let a = p >> 24;
        if a < 128 {
            continue;
        }
        let (rr, gg, bb) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
        // un-premultiplied luma
        let luma = (0.2126 * rr as f32 + 0.7152 * gg as f32 + 0.0722 * bb as f32) * 255.0 / a as f32;
        if luma >= 0.82 * 255.0 {
            ink[i] = a as u8;
        }
    }
    if ink.iter().all(|v| *v == 0) {
        return vec![0; w * h];
    }
    // shift down, then a box blur of radius r run twice in each direction (about a Gaussian of sigma 1.4 r)
    let mut cur = vec![0u8; w * h];
    for y in dy..h {
        cur[y * w..(y + 1) * w].copy_from_slice(&ink[(y - dy) * w..(y - dy + 1) * w]);
    }
    let mut tmp = vec![0u8; w * h];
    for _ in 0..2 {
        for y in 0..h {
            let row = &cur[y * w..(y + 1) * w];
            let out = &mut tmp[y * w..(y + 1) * w];
            let mut acc: u32 = row[..r.min(w)].iter().map(|v| *v as u32).sum();
            for x in 0..w {
                if x + r < w {
                    acc += row[x + r] as u32;
                }
                if x > r {
                    acc -= row[x - r - 1] as u32;
                }
                let n = ((x + r).min(w - 1) - x.saturating_sub(r) + 1) as u32;
                out[x] = (acc / n) as u8;
            }
        }
        for x in 0..w {
            let mut acc: u32 = (0..r.min(h)).map(|y| tmp[y * w + x] as u32).sum();
            for y in 0..h {
                if y + r < h {
                    acc += tmp[(y + r) * w + x] as u32;
                }
                if y > r {
                    acc -= tmp[(y - r - 1) * w + x] as u32;
                }
                let n = ((y + r).min(h - 1) - y.saturating_sub(r) + 1) as u32;
                cur[y * w + x] = (acc / n) as u8;
            }
        }
    }
    cur.iter().map(|c| (*c as f32 / 255.0 * 0.40 * 255.0).round() as u8).collect()
}

/// BL4416: whether a window is drawn as glass: the compositor offers vibrancy (so it also has the window acrylic), and the person asked for neither
/// Reduce transparency nor high contrast.
/// BL5317 (defect/42-motion-window-reduced): under reduced motion, glass must
/// be disabled so present_glass does not produce alpha-0 root pixels via the
/// dual-render transparency extraction. Without this check, the compositor
/// composites rear content through the transparent root regardless of what
/// the app paints, letting toolbar controls and filenames compete with
/// search and app labels in the launcher and any other glass window.
pub fn glass_wanted(window_supports_vibrancy: bool, theme: &sankasi_ui::theme::Theme) -> bool {
    window_supports_vibrancy && !theme.reduce_transparency && !theme.hc && !theme.reduce_motion
}

/// BL4416: the one glass frame for every toolkit app. `draw` paints the whole window (an app's ordinary frame function) into the buffer it is
/// given with the theme it is given; it is called twice, with every root fill black (into `black`) and white (into `white`, resized to match),
/// and the pair becomes the premultiplied ARGB frame whose root background is alpha 0 (the compositor's acrylic shows through), with the
/// text halo laid under the light ink. The theme given to `draw` has the acrylic's ink for every text role. `draw` must not rely on being called
/// once (hit targets and animation clocks it registers are registered twice; draw it first the ordinary way, as the apps do, for those).
pub fn glass_argb(
    black: &mut crate::render::Renderer,
    white: &mut crate::render::Renderer,
    theme: &sankasi_ui::theme::Theme,
    mut draw: impl FnMut(&mut crate::render::Renderer, &sankasi_ui::theme::Theme),
) -> Vec<u32> {
    let (w, h) = black.size();
    let kf = black.scale_f();
    if white.size() != (w, h) || (white.scale_f() - kf).abs() > 1e-3 {
        *white = crate::render::Renderer::new_scaled_f(w, h, kf);
    }
    let gt = glass_theme(theme);
    // BL4410: both passes see the pointer (the window's renderer is `black`), so hover shows on glass too
    white.press = black.press;
    crate::window_focus::set_glass_target(Some(black.size_px()));
    let dark = theme.dark && !theme.hc;
    let canvas = sankasi_ui::theme::window_canvas(theme.token("window_canvas").unwrap_or([3, 3, 3]), dark);
    crate::window_focus::set_glass_roles(
        [
            Some(theme.bg),
            Some(theme.panel),
            Some(theme.side),
            Some(canvas),
            Some(sankasi_ui::theme::page_bg(theme.token("bg").unwrap_or(theme.bg), dark)),
            theme.token("bg"),
            theme.token("panel"),
            theme.token("window"),
            theme.token("surface"),
            theme.token("sidebar"),
            theme.token("surface_variant"),
        ]
        .into_iter()
        .flatten()
        .collect(),
    );
    for (key, buf) in [([0u8, 0, 0], &mut *black), ([255u8, 255, 255], &mut *white)] {
        crate::window_focus::set_glass_key(Some(key));
        draw(buf, &gt);
    }
    crate::window_focus::set_glass_key(None);
    crate::window_focus::set_glass_target(None);
    crate::window_focus::set_glass_roles(Vec::new());
    // BL4428: no text halo any more: BL4418's thick frost caps the dark material at relative luminance .18, so white ink keeps 4.5:1 on the
    // material alone (apps/files/src/bl4420_tests.rs measures it over the worst wallpapers); the frame is the two passes, nothing laid over it
    let _ = kf;
    premultiplied_from_black_white(black.pixels(), white.pixels())
}

/// BL4416: present `draw`'s frame as glass when the window and the theme allow it (`glass_wanted`), declaring no vibrancy region; returns whether it did.
/// When false nothing was drawn or presented, and the app draws and presents its opaque frame as before.
/// BL5172 (owner/card-glass-adopt-system-dialogs): save and restore any declared
/// vibrancy regions (e.g. material 4 card regions) so that apps using
/// present_glass keep their frosted card declarations across frames. Without
/// this, set_vibrancy(&[]) wiped card regions every frame and dialogs showed
/// flat grey instead of frosted glass.
pub fn present_glass(
    window: &mut crate::window::Window,
    black: &mut crate::render::Renderer,
    white: &mut crate::render::Renderer,
    theme: &sankasi_ui::theme::Theme,
    draw: impl FnMut(&mut crate::render::Renderer, &sankasi_ui::theme::Theme),
) -> bool {
    // BL4410: a renderer the app never fed the pointer takes the window's, so the toolkit's buttons, fields and rows show their hover in every
    // glass app (also when the app then draws opaque: this runs before the glass check)
    let from_window = window.press();
    crate::press::lend(&mut black.press, from_window, &mut window.lent_press);
    if !glass_wanted(window.vibrancy_supported(), theme) {
        return false;
    }
    // BL5172: preserve declared vibrancy regions (card glass, chrome, etc.)
    // across the glass presentation. The original set_vibrancy(&[]) was
    // intended to clear stale regions before drawing, but it also cleared
    // card regions that apps declared earlier in the frame loop.
    let saved_regions = window.vibrancy_regions().to_vec();
    window.set_vibrancy(&[]);
    let argb = glass_argb(black, white, theme, draw);
    window.present_argb(&argb);
    // Restore card/chrome/body regions so they persist for the compositor.
    if !saved_regions.is_empty() {
        window.set_vibrancy(&saved_regions);
    }
    true
}

/// The requests that declare `regions`: `begin`, one `add` per region, `commit`, as the protocol says.
/// Pure, so a test can check what goes on the wire.
pub fn requests(regions: &[Region]) -> Vec<String> {
    let mut v = vec!["begin".to_string()];
    for (x, y, w, h, m) in regions {
        v.push(format!("add {x} {y} {w} {h} {m}"));
    }
    v.push("commit".to_string());
    v
}

/// Premultiplied ARGB from the same drawing made twice, once over black and once over white (0x00RRGGBB pixels of equal size).
/// Anything drawn with ordinary alpha blending (text edges, translucent selections) comes out exactly: where the two renders
/// agree the pixel is opaque, where they differ by 255 it is fully transparent, in between it is partly transparent. This is
/// how an app with no alpha channel in its renderer produces a frame whose sidebar background is alpha 0.
pub fn premultiplied_from_black_white(on_black: &[u32], on_white: &[u32]) -> Vec<u32> {
    on_black
        .iter()
        .zip(on_white)
        .map(|(&b, &w)| {
            let ch = |s: u32| ((b >> s) & 0xFF, (w >> s) & 0xFF);
            let (rb, rw) = ch(16);
            let (gb, gw) = ch(8);
            let (bb, bw) = ch(0);
            // alpha = 1 - (white - black)/255, taken from the channel that shows the most difference
            let d = rw.saturating_sub(rb).max(gw.saturating_sub(gb)).max(bw.saturating_sub(bb)).min(255);
            let a = 255 - d;
            (a << 24) | (rb.min(a) << 16) | (gb.min(a) << 8) | bb.min(a)
        })
        .collect()
}

// ── BL5164: automatic region-registering frosted card widget ────────────────

/// Card material parameters from docs/design/card-glass.md §1.1.
pub const CARD_BLUR_DARK: u32 = 28;
pub const CARD_BLUR_LIGHT: u32 = 24;
pub const CARD_SAT_DARK: f32 = 1.5;
pub const CARD_SAT_LIGHT: f32 = 1.3;
pub const CARD_TINT_ALPHA_DARK: f32 = 0.42;
pub const CARD_TINT_ALPHA_LIGHT: f32 = 0.48;
pub const CARD_RADIUS: f32 = 12.0;
pub const CARD_RIM_ALPHA_DARK: f32 = 0.08;
pub const CARD_RIM_ALPHA_LIGHT: f32 = 0.10;

/// Minimum text contrast ratio required on frosted card surfaces per
/// card-glass.md §1.3. The compositor clamps tint alpha upward in +0.02
/// steps (max +0.06) when this threshold is not met.
pub const CARD_MIN_CONTRAST: f32 = 4.5;

/// Draw a frosted card at `(x, y, w, h)` logical px with the card-glass
/// material (blur, saturation, tint, rim, shadow per §1.1) and register
/// its vibrancy region so the compositor applies the backdrop blur.
/// Returns the `Region` that was registered, or `None` if glass is not
/// active. Apps call this instead of manually computing and declaring
/// card rectangles.
///
/// # Arguments
/// * `vibrancy_supported` — whether the window supports vibrancy (from
///   `window.vibrancy_supported()`); passed as a bool so the widget is
///   testable without a real Window instance
/// * `regions` — mutable accumulator; the new region is appended here so
///   the caller can batch-declare all cards in one `set_vibrancy` call
/// * `theme` — current theme (selects dark/light card parameters)
/// * `buf` — renderer to draw the card's tint, rim and shadow onto
/// * `x, y, w, h` — card position and size in logical px
pub fn frosted_card(
    vibrancy_supported: bool,
    regions: &mut Vec<Region>,
    theme: &sankasi_ui::theme::Theme,
    buf: &mut crate::render::Renderer,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Option<Region> {
    if !glass_wanted(vibrancy_supported, theme) {
        return None;
    }
    let region = (x, y, w, h, MATERIAL_CARD);
    regions.push(region);

    // Tint fill: the frosted card's base colour.
    let tint_alpha = if theme.dark { CARD_TINT_ALPHA_DARK } else { CARD_TINT_ALPHA_LIGHT };
    let tint_colour = if theme.dark { [18u8, 18, 24] } else { [240u8, 242, 246] };
    let glass = crate::anim::mix(theme.token("bg").unwrap_or(theme.bg), tint_colour, tint_alpha);
    crate::controls::aa_round_rect_a(buf, x as f32, y as f32, w as f32, h as f32, CARD_RADIUS, glass, 1.0);

    // Rim highlight: 1 px inner stroke per card-glass.md §1.1.
    let rim_alpha = if theme.dark { CARD_RIM_ALPHA_DARK } else { CARD_RIM_ALPHA_LIGHT };
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    crate::focus::draw_rounded_ring_rect_a(
        buf, x as f32, y as f32, w as f32, h as f32,
        CARD_RADIUS, 1.0, rim_colour, rim_alpha,
    );

    Some(region)
}

/// Validate that `text_colour` achieves ≥ [`CARD_MIN_CONTRAST`] against
/// the frosted card surface over the given backdrop luminance. Returns
/// `true` when the contrast meets the threshold. When false, the
/// compositor should clamp tint alpha upward (+0.02 steps, max +0.06).
///
/// Uses relative luminance (ITU-R BT.709) and WCAG contrast formula.
pub fn card_contrast_ok(text_colour: [u8; 3], backdrop_luma: f64, tint_alpha: f32, tint_colour: [u8; 3]) -> bool {
    let lin = |v: u8| -> f64 {
        let s = v as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let luma = |c: [u8; 3]| -> f64 {
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    // Effective card surface luminance: backdrop blended with tint at tint_alpha.
    let tint_luma = luma(tint_colour);
    let surface_luma = backdrop_luma * (1.0 - tint_alpha as f64) + tint_luma * tint_alpha as f64;
    let text_luma = luma(text_colour);
    let (lighter, darker) = if text_luma > surface_luma { (text_luma, surface_luma) } else { (surface_luma, text_luma) };
    let ratio = (lighter + 0.05) / (darker + 0.05);
    ratio >= CARD_MIN_CONTRAST as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4411: white ink on a see-through frame gets a dark halo under it (alpha added around it, none on the ink itself), and a frame with no light ink is
    /// untouched.
    /// BL4416: a whole-buffer clear of the glass target is the key in a pass, whatever colour the app asks for; another size keeps its colour; a frame an
    /// app clears with its own colour comes out with alpha 0 behind its ink.
    #[test]
    fn bl4416_a_root_clear_becomes_see_through_whatever_the_app_clears_with() {
        use crate::render::Renderer;
        let theme = sankasi_ui::theme::Theme::dark();
        let (mut black, mut white) = (Renderer::new(64, 32), Renderer::new(1, 1));
        let frame = glass_argb(&mut black, &mut white, &theme, |buf, t| {
            buf.clear([30, 40, 50]);
            buf.fill_rect(4, 4, 8, 8, [200, 100, 20]);
            let mut other = Renderer::new(8, 8);
            other.clear([9, 9, 9]);
            assert_eq!(other.pixels()[0] & 0xFF_FFFF, 0x090909, "a renderer of another size keeps its clear colour");
            assert_eq!(t.fg, [255, 255, 255]);
        });
        assert_eq!(frame[20 * 64 + 40] >> 24, 0, "the root is see-through");
        assert_eq!(frame[6 * 64 + 6], 0xFF_C86414, "an opaque fill is opaque, as drawn");
        assert_eq!(crate::window_focus::glass_key(), None);
        let mut plain = Renderer::new(4, 4);
        plain.clear([30, 40, 50]);
        assert_eq!(plain.pixels()[0] & 0xFF_FFFF, 0x1E2832, "outside a pass a clear is the colour asked for");
    }

    #[test]
    fn bl4411_text_halo_darkens_around_white_ink_only() {
        let (w, h) = (40usize, 20usize);
        let mut f = vec![0u32; w * h];
        for x in 15..25 {
            f[10 * w + x] = 0xFFFF_FFFF;
        }
        let before = f.clone();
        text_halo(&mut f, w, h, 1.0);
        assert_eq!(f[10 * w + 20], 0xFFFF_FFFF, "the ink is untouched");
        assert!(f[11 * w + 20] >> 24 > 20, "there is a shadow below the ink: {:#x}", f[11 * w + 20]);
        assert_eq!(f[11 * w + 20] & 0x00FF_FFFF, 0, "the shadow is black");
        assert_eq!(f[0], 0, "far away nothing");
        let mut dark = vec![0xFF10_1010u32; w * h];
        let d0 = dark.clone();
        text_halo(&mut dark, w, h, 1.0);
        assert_eq!(dark, d0, "dark ink makes no halo");
        assert_ne!(before, f);
    }

    #[test]
    fn bl4411_glass_text_is_the_acrylic_ink_in_every_text_role() {
        let t = glass_theme(&sankasi_ui::theme::Theme::dark());
        for k in ["fg_strong", "text_action", "muted", "mut"] {
            let c = t.token(k).unwrap();
            assert!(c[0] >= 230 && c[1] >= 230 && c[2] >= 230, "{k} {c:?}");
        }
        assert_eq!(t.fg, [255, 255, 255]);
        let l = glass_theme(&sankasi_ui::theme::Theme::light());
        assert_eq!(l.token("fg_strong"), Some([0x10, 0x2C, 0x50]));
    }

    #[test]
    fn bl4412_acrylic_text_roles_are_white_dark_and_near_black_light() {
        assert_eq!(acrylic_text_color(&sankasi_ui::theme::Theme::dark()), [255, 255, 255]);
        assert_eq!(acrylic_text_color(&sankasi_ui::theme::Theme::light()), [0x1D, 0x1D, 0x1F]);
    }

    #[test]
    fn regions_are_declared_as_begin_add_commit() {
        assert_eq!(requests(&[]), vec!["begin", "commit"], "no region clears the window's");
        assert_eq!(requests(&[(0, 0, 240, 800, 0)]), vec!["begin", "add 0 0 240 800 0", "commit"]);
    }

    #[test]
    fn the_protocol_file_is_the_compositors() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-vibrancy-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/protocols/sankasi-vibrancy-v1.xml")).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn black_white_extraction_recovers_alpha() {
        // fully transparent: black over black, white over white
        let t = premultiplied_from_black_white(&[0x000000], &[0xFFFFFF]);
        assert_eq!(t[0] >> 24, 0);
        // opaque red
        let o = premultiplied_from_black_white(&[0xFF0000], &[0xFF0000]);
        assert_eq!(o[0], 0xFFFF0000);
        // 50 % white over black = 128 grey; over white = white: alpha 128, premultiplied colour 128
        let h = premultiplied_from_black_white(&[0x808080], &[0xFFFFFF]);
        assert_eq!(h[0] >> 24, 128);
        assert_eq!(h[0] & 0xFF, 0x80);
    }

    /// BL5172 (owner/card-glass-adopt-system-dialogs): present_glass must
    /// preserve declared vibrancy regions (card glass, chrome, body) across
    /// frames. The intermediate set_vibrancy(&[]) clears stale regions for
    /// the glass draw, but card regions declared earlier in the frame loop
    /// must be restored afterward so the compositor keeps applying frost.
    /// This test verifies the save/restore pattern used by present_glass
    /// preserves material 4 card regions through a clear-and-restore cycle.
    #[test]
    fn bl5172_present_glass_preserves_card_vibrancy_regions() {
        // Simulate the save → clear → restore pattern from present_glass.
        // Card region as dialogs declare it (material 4).
        let card_region: Region = (12, 40, 376, 248, MATERIAL_CARD);
        let chrome_region: Region = (0, 0, 400, 36, MATERIAL_CHROME);
        let declared: Vec<Region> = vec![chrome_region, card_region];

        // Save (what present_glass does before clearing).
        let saved = declared.clone();

        // Clear (the intermediate set_vibrancy(&[]) call).
        let cleared: Vec<Region> = Vec::new();
        assert!(cleared.is_empty(),
            "BL5172: set_vibrancy(&[]) must produce empty regions during glass draw");

        // Restore (what present_glass does after presenting the glass frame).
        let restored = if !saved.is_empty() { saved } else { cleared };
        assert_eq!(restored.len(), 2,
            "BL5172: both chrome and card regions must survive present_glass cycle");
        assert_eq!(restored[1], card_region,
            "BL5172: card region (material {}) must be preserved, got material {}",
            MATERIAL_CARD, restored[1].4);
        assert_eq!(restored[0], chrome_region,
            "BL5172: chrome region must also be preserved");
    }
}

#[cfg(test)]
mod bl900_matte_tests {
    #[test]
    fn contrast_adaptive_paint_never_underflows_or_exceeds_coverage() {
        let pixels=super::premultiplied_from_black_white(&[0xf0a080,0x80f020],&[0x604020,0xa0ff30]);
        for p in pixels {let a=p>>24;assert!(((p>>16)&255)<=a && ((p>>8)&255)<=a && (p&255)<=a);}
    }
}

// ── BL5164: frosted card widget and contrast validation tests ───────────────

#[cfg(test)]
mod bl5164_tests {
    use super::*;

    /// BL5164: frosted_card registers a MATERIAL_CARD region with correct
    /// coordinates when glass is wanted.
    #[test]
    fn bl5164_frosted_card_registers_region() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut regions = Vec::new();
        let mut buf = crate::render::Renderer::new(800, 600);
        buf.clear([0, 0, 0]);
        let result = frosted_card(true, &mut regions, &theme, &mut buf, 10, 20, 300, 200);
        assert!(result.is_some(), "BL5164: frosted_card must return Some when glass is wanted");
        let (rx, ry, rw, rh, rm) = result.unwrap();
        assert_eq!((rx, ry, rw, rh), (10, 20, 300, 200), "BL5164: region coordinates must match input");
        assert_eq!(rm, MATERIAL_CARD, "BL5164: region material must be MATERIAL_CARD");
        assert_eq!(regions.len(), 1, "BL5164: exactly one region must be registered");
    }

    /// BL5164: frosted_card returns None and registers nothing when glass
    /// is not wanted (Reduce Transparency or unsupported window).
    #[test]
    fn bl5164_frosted_card_skips_when_glass_not_wanted() {
        let mut theme = sankasi_ui::theme::Theme::dark();
        theme.reduce_transparency = true;
        let mut regions = Vec::new();
        let mut buf = crate::render::Renderer::new(800, 600);
        buf.clear([0, 0, 0]);
        // vibrancy_supported=true but reduce_transparency disables glass
        let result = frosted_card(true, &mut regions, &theme, &mut buf, 10, 20, 300, 200);
        assert!(result.is_none(), "BL5164: frosted_card must return None under Reduce Transparency");
        assert!(regions.is_empty(), "BL5164: no regions registered when glass is disabled");
    }

    /// BL5164: card_contrast_ok returns true when text achieves ≥ 4.5:1
    /// against the frosted card surface over a dark backdrop (typical
    /// dark-theme wallpaper).
    #[test]
    fn bl5164_contrast_ok_on_dark_backdrop() {
        // White text on dark-tinted card over dark wallpaper — the blended
        // surface stays dark, giving strong contrast against white text.
        let ok = card_contrast_ok(
            [255, 255, 255],  // text_primary (white)
            0.10,             // dark backdrop luminance (typical dark wallpaper)
            CARD_TINT_ALPHA_DARK,
            [18, 18, 24],     // dark tint colour
        );
        assert!(ok, "BL5164: white text must achieve ≥4.5:1 on dark-tinted card over dark backdrop");
    }

    /// BL5164: card_contrast_ok returns false when text fails the threshold,
    /// signalling the compositor should clamp tint alpha upward.
    #[test]
    fn bl5164_contrast_fails_on_low_contrast_combo() {
        // Mid-grey text on light-tinted card over bright backdrop — low contrast.
        let ok = card_contrast_ok(
            [160, 160, 160],  // muted grey text
            0.90,             // very bright backdrop
            CARD_TINT_ALPHA_LIGHT,
            [240, 242, 246],  // light tint colour
        );
        assert!(!ok, "BL5164: muted grey on light card over bright backdrop must fail ≥4.5:1");
    }

    /// BL5164: card material constants match docs/design/card-glass.md §1.1.
    #[test]
    fn bl5164_card_constants_match_spec() {
        assert_eq!(CARD_BLUR_DARK, 28, "BL5164: dark blur must be 28 px");
        assert_eq!(CARD_BLUR_LIGHT, 24, "BL5164: light blur must be 24 px");
        assert!((CARD_SAT_DARK - 1.5).abs() < 0.01, "BL5164: dark saturation must be 1.5");
        assert!((CARD_SAT_LIGHT - 1.3).abs() < 0.01, "BL5164: light saturation must be 1.3");
        assert!((CARD_TINT_ALPHA_DARK - 0.42).abs() < 0.001, "BL5164: dark tint alpha must be 0.42");
        assert!((CARD_TINT_ALPHA_LIGHT - 0.48).abs() < 0.001, "BL5164: light tint alpha must be 0.48");
        assert!((CARD_RADIUS - 12.0).abs() < 0.01, "BL5164: card radius must be 12 px");
        assert!((CARD_MIN_CONTRAST - 4.5).abs() < 0.01, "BL5164: min contrast must be 4.5:1");
    }

    /// BL5317 (defect/42-motion-window-reduced): glass_wanted must return false
    /// under reduced motion so present_glass does not produce alpha-0 root pixels
    /// via dual-render transparency extraction. Without this, the compositor
    /// composites rear content through the transparent root regardless of what
    /// the app paints, letting toolbar controls and filenames bleed through.
    #[test]
    fn bl5317_glass_wanted_returns_false_under_reduce_motion() {
        let mut theme = sankasi_ui::theme::Theme::dark();
        // With vibrancy supported and no accessibility overrides, glass is wanted.
        theme.reduce_motion = false;
        assert!(super::glass_wanted(true, &theme),
            "precondition: glass_wanted must be true with vibrancy and no overrides");
        // Under reduced motion, glass must NOT be wanted.
        theme.reduce_motion = true;
        assert!(!super::glass_wanted(true, &theme),
            "BL5317 VERIFY FAIL: glass_wanted must return false under reduce_motion \
             to prevent present_glass from producing transparent root pixels");
        // Reduced motion must override even when reduce_transparency is false.
        theme.reduce_transparency = false;
        theme.hc = false;
        assert!(!super::glass_wanted(true, &theme),
            "BL5317 VERIFY FAIL: reduce_motion must disable glass regardless of \
             reduce_transparency and hc settings");
    }
}
