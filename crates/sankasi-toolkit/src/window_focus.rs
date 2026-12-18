//! BL3764 (docs/design/dark-elevation.md addendum 3): the focus state of the application's window as a level, so the root panel fill can follow it. The window's xdg_toplevel
//! `activated` state is recorded by the Wayland dispatch (`set_active`); `level` is the eased 0..1 (140 ms, the registry's `shell.hover` standard curve) the painters read.
use crate::anim::HoverAnim;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// Whether the compositor has told this process its window's focus yet. Until it has (a headless frame, a test, the first instant of a window) the root fill is the theme's bg as it was:
/// the lift follows a state that is known, not a guess.
static KNOWN: AtomicBool = AtomicBool::new(false);

fn state() -> &'static Mutex<HoverAnim> {
    static S: std::sync::OnceLock<Mutex<HoverAnim>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        // a window starts active (the first frame is the focused look); the compositor's first configure says otherwise
        let mut h = HoverAnim::new();
        h.set(Some(0), Instant::now());
        Mutex::new(h)
    })
}

/// The window became active or inactive (xdg_toplevel `activated`).
pub fn set_active(active: bool) {
    KNOWN.store(true, Ordering::Relaxed);
    SETTLED_EMITTED.store(false, Ordering::Relaxed);
    state().lock().unwrap().set(active.then_some(0), Instant::now());
}

/// The focus level now: 1 active, 0 inactive, in between while it eases.
pub fn level(now: Instant) -> f32 {
    state().lock().unwrap().level(0, now)
}

/// Whether the level is still easing (the app keeps its frame tick while it is).
pub fn animating(now: Instant) -> bool {
    // BL4410: a hover fade keeps the frame tick too (the toolkit's wait loops and `needs_frame` read this)
    state().lock().unwrap().animating(now) || crate::hover::animating(now)
}

static SETTLED_EMITTED: AtomicBool = AtomicBool::new(true);

/// Whether the toolkit's wait loops should hand the app a redraw now: while the level eases, and once more when it has settled (so the final fill is drawn and the fade never stops half way).
pub fn needs_frame(now: Instant) -> bool {
    if !KNOWN.load(Ordering::Relaxed) {
        return false;
    }
    if animating(now) {
        SETTLED_EMITTED.store(false, Ordering::Relaxed);
        return true;
    }
    !SETTLED_EMITTED.swap(true, Ordering::Relaxed)
}

/// Reduce motion: the level jumps.
pub fn set_reduce_motion(on: bool) {
    state().lock().unwrap().set_reduce_motion(on);
}

thread_local! {
    static GLASS_KEY: std::cell::Cell<Option<[u8; 3]>> = const { std::cell::Cell::new(None) };
    static GLASS_TARGET: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
    static GLASS_ROLES: std::cell::RefCell<Vec<[u8; 3]>> = const { std::cell::RefCell::new(Vec::new()) };
    static SOLID_FILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL10000 (files/body-not-solid-light-unreadable, P0): run `f` with the glass pass's page-fill substitution suppressed, so the
/// fills inside it keep the colour they ask for in a glass pass.
///
/// [`glass_fill_key`] turns a page-sized fill in one of the window's surface roles into the glass key (BL4416: an app that
/// paints its page with a fill is see-through like the root clear). A core app whose body is the owner's SOLID Appearance body
/// has to opt out of exactly that: in the light look the owner's body is #ffffff, which is the light theme's own page role, so
/// an un-suppressed body fill was replaced by the glass key in both passes and the whole list body came out at alpha 0 — the
/// wallpaper showed through it. The root clear is untouched (it stays the key); only the fills inside `f` are exempt.
pub fn with_solid_fill<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            SOLID_FILL.with(|s| s.set(self.0));
        }
    }
    let previous = SOLID_FILL.with(|s| {
        s.set(true);
        s.get()
    });
    let _restore = Restore(previous);
    f()
}

/// BL4416: the colours of the theme's window surface roles (bg, panel, window, surface, sidebar): in a glass pass a large rectangle filled with one of
/// them is the window's page, not a card, and takes the key colour like the root clear (apps that paint their page with a fill, not a clear).
pub fn set_glass_roles(roles: Vec<[u8; 3]>) {
    GLASS_ROLES.with(|r| *r.borrow_mut() = roles);
}

/// The key colour for a `w` x `h` px fill of colour `c` in a `total` px frame, when it is the page: a glass pass, a role colour, at least a sixth of
/// the frame.
pub fn glass_fill_key(c: [u8; 3], area_px: u64, total_px: u64) -> Option<[u8; 3]> {
    let k = glass_key()?;
    // BL10000: a solid-body app exempts its own fills (see with_solid_fill)
    if SOLID_FILL.with(|s| s.get()) {
        return None;
    }
    if area_px * 6 < total_px {
        return None;
    }
    GLASS_ROLES.with(|r| r.borrow().contains(&c)).then_some(k)
}

/// BL4416: the pixel size of the frame a glass pass draws (`vibrancy::glass_argb` sets it): a whole-buffer `Renderer::clear` of that size is the
/// window's root fill, so it takes the key colour like every other root fill, whatever the app clears with. Smaller or larger scratch
/// renderers are not the window and keep the colour they ask for. `None` means any size.
pub fn set_glass_target(size_px: Option<(u32, u32)>) {
    GLASS_TARGET.with(|t| t.set(size_px));
}

/// The colour a whole-buffer clear of a `size_px` renderer must use in a glass pass, if it is the window being drawn as glass.
pub fn glass_clear_key(size_px: (u32, u32)) -> Option<[u8; 3]> {
    let k = glass_key()?;
    match GLASS_TARGET.with(|t| t.get()) {
        Some(t) if t != size_px => None,
        _ => Some(k),
    }
}

/// BL4411: draw the window as glass. While a key colour is set, every root fill (`window_bg`, `frame_fill`, `canvas`, `fill`, `root`) is that
/// colour: an app that draws its frame twice, once with key black and once with key white, and turns the pair into premultiplied ARGB
/// (`vibrancy::premultiplied_from_black_white`) gets a frame whose root background is alpha 0, so the compositor's acrylic shows through, with the
/// text, icons, cards and controls drawn on it as they are. `None` (the default) is the opaque window.
pub fn set_glass_key(key: Option<[u8; 3]>) {
    GLASS_KEY.with(|k| k.set(key));
}

/// The key colour of the glass pass being drawn, if any.
pub fn glass_key() -> Option<[u8; 3]> {
    GLASS_KEY.with(|k| k.get())
}

/// BL9667 (pc5audit/global-window-material): bright neutral frosted chrome —
/// lighter, less saturated backing so wallpaper no longer dominates content
/// surfaces. Dark uses [38,40,48] (was [28,32,40]) for readable frosted chrome;
/// light uses [248,249,252] (was [244,246,250]) for subtle warm-neutral tint.
/// Window bodies now read as present glass surfaces rather than absent voids.
pub const BACKING_DARK: [u8; 3] = [38, 40, 48];
pub const BACKING_LIGHT: [u8; 3] = [248, 249, 252];
/// BL9667 (pc5audit/global-window-material): card tint updated to bright neutral
/// frosted glass — lighter values so content cards transmit wallpaper colour
/// without heavy grey veil suppressing readability. Dark [32,34,42] (was [18,18,24])
/// and light [244,246,250] (was [240,242,246]) provide adaptive contrast over
/// both light and dark wallpapers while maintaining frosted glass appearance.
pub const CARD_TINT_DARK: [u8; 3] = [32, 34, 42];
pub const CARD_TINT_LIGHT: [u8; 3] = [244, 246, 250];
/// BL5416 (card-glass.md §1.1): card tint opacity — 0.42 dark / 0.48 light.
/// Higher than the old 0.08 so cards transmit ~58%/52% of backdrop luma,
/// providing enough text contrast headroom while still reading as frosted glass.
/// The shared BACKING_CARD constant below is kept for backward compatibility
/// with non-card surfaces that previously used it; draw_card() uses
/// CARD_TINT_ALPHA instead.
// BL9387 (astra49/files-content-veil): corrected to 0.30/0.38 per card-glass.md
// §1.1 (was 0.42/0.48 which produced a heavy grey veil suppressing saturation
// and wallpaper colour transmission through card surfaces).
pub const CARD_TINT_ALPHA_DARK: f32 = 0.30;
pub const CARD_TINT_ALPHA_LIGHT: f32 = 0.38;
/// BL4443: the backing alpha per use, the same in both looks (design): a card, a band (toolbar, tab strip, header), a sidebar, dense text output
/// (terminal, log, editor). The window root, ordinary content and empty states have none (alpha 0); a pixel gets at most one backing.
/// BL5416: kept at 0.08 for non-card surfaces; cards use CARD_TINT_ALPHA_DARK/LIGHT.
pub const BACKING_CARD: f32 = 0.08;
/// BL5085 (loop22/settings-footer-clearance): the content plane of the Settings host - a faint
/// layer under the grouped cards, between a card's backing and none, so the page reads as its
/// own glass layer (sidebar heaviest, content plane, cards on top) instead of a matte fill.
pub const BACKING_CONTENT: f32 = 0.12;
pub const BACKING_BAND: f32 = 0.22;
// BL5313 (defect/38-motion-reduced): increased from 0.28 to 0.45 so the
// sidebar backdrop is heavily frosted — wallpaper texture no longer reads
// through the glass, matching the reference's opaque frosted material.
pub const BACKING_SIDEBAR: f32 = 0.45;
pub const BACKING_TEXT_OUTPUT: f32 = 0.40;

/// The dense backing of a surface on the acrylic (a card, the footer band): BL4418's neutral tint (`BACKING_DARK` / `BACKING_LIGHT`) at
/// `strength` alpha, as the key mixed toward the tint, so the black and white passes differ by exactly that alpha and the frame carries it as a
/// real translucent fill. `None` outside a glass pass.
pub fn glass_tint(theme: &sankasi_ui::theme::Theme, strength: f32) -> Option<[u8; 3]> {
    let k = glass_key()?;
    let (tint, a) = if theme.dark { (BACKING_DARK, strength) } else { (BACKING_LIGHT, strength) };
    let m = |kc: u8, tc: u8| (kc as f32 + (tc as f32 - kc as f32) * a.clamp(0.0, 1.0)).round() as u8;
    Some([m(k[0], tint[0]), m(k[1], tint[1]), m(k[2], tint[2])])
}

/// BL5416 (card-glass.md §1.1): card-specific frosted surface tint using
/// CARD_TINT_DARK/LIGHT colours at CARD_TINT_ALPHA_DARK/LIGHT opacity.
/// Cards need their own tint distinct from the shared BACKING_DARK/LIGHT
/// used by bands, sidebars and text output, so the frosted surface reads
/// as saturated glass rather than muddy grey-brown. `None` outside a glass pass.
pub fn glass_card_tint(theme: &sankasi_ui::theme::Theme) -> Option<[u8; 3]> {
    let k = glass_key()?;
    let (tint, a) = if theme.dark {
        (CARD_TINT_DARK, CARD_TINT_ALPHA_DARK)
    } else {
        (CARD_TINT_LIGHT, CARD_TINT_ALPHA_LIGHT)
    };
    let m = |kc: u8, tc: u8| (kc as f32 + (tc as f32 - kc as f32) * a.clamp(0.0, 1.0)).round() as u8;
    Some([m(k[0], tint[0]), m(k[1], tint[1]), m(k[2], tint[2])])
}

/// BL4122 (addendum 4): the root PAGE fill of an application window: the theme's `bg` with the page lift (`elevation.page_bg`, +0.000): pages are not lifted by focus any more, so
/// the cards in them stay lighter than they are. (It was the bg lifted by the eased focus level, +0.074 / +0.028, in addendum 3.)
pub fn window_bg(theme: &sankasi_ui::theme::Theme, now: Instant) -> [u8; 3] {
    let _ = now;
    if let Some(k) = glass_key() {
        return k;
    }
    sankasi_ui::theme::page_bg(theme.token("bg").unwrap_or(theme.bg), theme.dark && !theme.hc)
}

/// BL4122: a window's outer FRAME / chrome fill: `base` lifted by the eased focus level between `elevation.window_bg.unfocused` (+0.000) and `focused` (+0.018); `base` until the
/// focus is known and on the light theme. For what paints a frame; no page or canvas uses it.
pub fn frame_fill(base: [u8; 3], theme: &sankasi_ui::theme::Theme, now: Instant) -> [u8; 3] {
    if let Some(k) = glass_key() {
        return k;
    }
    if !KNOWN.load(Ordering::Relaxed) {
        return base;
    }
    sankasi_ui::theme::window_bg(base, level(now), theme.dark && !theme.hc)
}

/// BL4122: a content canvas fill (Terminal, editor): `base` with `elevation.window_canvas` (+0.000): Obsidian stays Obsidian, whatever the window's focus.
pub fn canvas(base: [u8; 3], theme: &sankasi_ui::theme::Theme) -> [u8; 3] {
    if let Some(k) = glass_key() {
        return k;
    }
    sankasi_ui::theme::window_canvas(base, theme.dark && !theme.hc)
}

/// A root fill colour `base` (a theme role: bg, window, panel) lifted by the window's eased focus level on dark; `base` as it is until the focus is known and on the light theme.
pub fn fill(base: [u8; 3], theme: &sankasi_ui::theme::Theme, now: Instant) -> [u8; 3] {
    let _ = now;
    if let Some(k) = glass_key() {
        return k;
    }
    sankasi_ui::theme::page_bg(base, theme.dark && !theme.hc)
}

/// The root fill of an application window for apps that draw without a clock at hand: `fill` at now. One line at the app's root clear: `buf.clear(window_focus::root(bg, theme))`.
pub fn root(base: [u8; 3], theme: &sankasi_ui::theme::Theme) -> [u8; 3] {
    fill(base, theme, Instant::now())
}

/// The pure form of the fill: `base` at focus level `level` (0 unfocused .. 1 focused) on `theme`, whatever the window's state: what the painters compute, for tests.
pub fn fill_at_level(base: [u8; 3], theme: &sankasi_ui::theme::Theme, level: f32) -> [u8; 3] {
    sankasi_ui::theme::window_bg(base, level, theme.dark && !theme.hc)
}

#[cfg(test)]
mod glass_tests {
    use super::*;

    /// BL4411: with a glass key every root fill is the key (so the black and white passes differ everywhere the root shows), and without
    /// one the fills are the theme's.
    #[test]
    fn a_glass_key_replaces_every_root_fill() {
        let theme = sankasi_ui::theme::Theme::dark();
        let now = Instant::now();
        let plain = [window_bg(&theme, now), fill(theme.bg, &theme, now), frame_fill(theme.bg, &theme, now), canvas(theme.bg, &theme), root(theme.bg, &theme)];
        assert!(plain.iter().all(|c| *c != [255, 255, 255] && *c != [0, 0, 0]));
        for key in [[0u8, 0, 0], [255, 255, 255]] {
            set_glass_key(Some(key));
            let got = [window_bg(&theme, now), fill(theme.bg, &theme, now), frame_fill(theme.bg, &theme, now), canvas(theme.bg, &theme), root(theme.bg, &theme)];
            set_glass_key(None);
            assert!(got.iter().all(|c| *c == key), "{got:?}");
        }
        assert_eq!(glass_key(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// BL4122 (addendum 4): the FRAME fill eases monotonically over 140 ms from +0.018 (focused) to +0.000 (unfocused); a page and a canvas take no lift at all, in either state, on every
    /// root role the apps clear with; the light theme is untouched.
    #[test]
    fn the_frame_eases_between_018_and_zero_and_pages_and_canvases_are_never_lifted() {
        let theme = sankasi_ui::theme::Theme::dark();
        let t0 = Instant::now();
        set_active(true);
        {
            let mut g = state().lock().unwrap();
            *g = HoverAnim::new();
            g.set(Some(0), t0);
        }
        let y = |c: [u8; 3]| sankasi_ui::theme::luminance_y(c) as f64;
        let base = theme.token("bg").unwrap_or(theme.bg);
        let focused = frame_fill(base, &theme, t0 + Duration::from_secs(1));
        assert!((y(focused) - y(base) - 0.018).abs() < 0.003, "focused frame lift: {}", y(focused) - y(base));
        state().lock().unwrap().set(None, t0 + Duration::from_secs(1));
        let mut last = y(focused);
        for ms in (0..=140).step_by(10) {
            let now = t0 + Duration::from_secs(1) + Duration::from_millis(ms);
            let v = y(frame_fill(base, &theme, now));
            assert!(v <= last + 1e-9, "monotonic at {ms} ms: {v} after {last}");
            last = v;
        }
        let settled = frame_fill(base, &theme, t0 + Duration::from_secs(2));
        assert!((y(settled) - y(base)).abs() < 0.001, "unfocused frame lift is zero: {}", y(settled) - y(base));
        for role in ["bg", "window", "panel", "surface"] {
            let b = theme.token(role).unwrap_or(theme.bg);
            assert_eq!(root(b, &theme), b, "{role}: root");
            assert_eq!(canvas(b, &theme), b, "{role}: canvas");
            // fill_at_level is the FRAME fill (window_bg, +0.018 focused), not a page fill: a page's non-lift is asserted
            // above through fill/root/canvas, which read elevation.page_bg (+0.000).
            assert_ne!(fill_at_level(b, &theme, 1.0), b, "{role}: fill_at_level is the frame fill, lifted when focused");
            assert_eq!(fill_at_level(b, &theme, 0.0), b, "{role}: the unfocused frame takes no lift");
        }
        assert_eq!(window_bg(&theme, t0), base);
        let light = sankasi_ui::theme::Theme::light();
        assert_eq!(frame_fill(light.token("bg").unwrap_or(light.bg), &light, t0 + Duration::from_secs(2)), light.token("bg").unwrap_or(light.bg));
    }
}

/// BL9387 (astra49/files-content-veil): card tint alpha corrected to 0.30/0.38
/// per card-glass.md §1.1 so card surfaces show saturated frost with visible
/// wallpaper hue instead of a heavy grey veil.
mod bl9387_tests {
    use super::*;

    /// BL9387: dark-theme card tint alpha is 0.30 per card-glass.md §1.1.
    #[test]
    fn bl9387_card_tint_alpha_dark_is_0_30() {
        assert!(
            (CARD_TINT_ALPHA_DARK - 0.30).abs() < f32::EPSILON,
            "BL9387: CARD_TINT_ALPHA_DARK must be 0.30 (was {})",
            CARD_TINT_ALPHA_DARK
        );
    }

    /// BL9387: light-theme card tint alpha is 0.38 per card-glass.md §1.1.
    #[test]
    fn bl9387_card_tint_alpha_light_is_0_38() {
        assert!(
            (CARD_TINT_ALPHA_LIGHT - 0.38).abs() < f32::EPSILON,
            "BL9387: CARD_TINT_ALPHA_LIGHT must be 0.38 (was {})",
            CARD_TINT_ALPHA_LIGHT
        );
    }

    /// BL9387: Files main.rs must NOT paint a flat fill_rect over the content
    /// area — the compositor's MATERIAL_CARD vibrancy region handles frosting.
    #[test]
    fn bl9387_no_flat_content_fill_in_files() {
        let src = include_str!("../../../apps/files/src/main.rs");
        // The old pattern painted glass_card_tint as an opaque rect over content
        assert!(
            !src.contains("buf.fill_rect(right_x, content_y, right_w as u32, content_h, right_bg)"),
            "BL9387: Files must not paint flat fill_rect over content area"
        );
        // Verify the removal comment documents the fix
        assert!(
            src.contains("BL9387") && src.contains("removed flat fill_rect"),
            "BL9387: content fill removal must be documented"
        );
    }
}

/// BL9667 (pc5audit/global-window-material): bright neutral frosted chrome
/// and card tint constants updated so window bodies read as present glass
/// surfaces rather than absent voids over saturated wallpaper.
mod bl9667_tests {
    use super::*;

    /// BL9667: dark backing is bright neutral [38,40,48] instead of saturated
    /// charcoal [28,32,40], producing readable frosted chrome over wallpaper.
    #[test]
    fn bl9667_backing_dark_is_bright_neutral() {
        assert_eq!(BACKING_DARK, [38, 40, 48],
            "BL9667: BACKING_DARK must be [38,40,48] for bright neutral frosted chrome");
    }

    /// BL9667: light backing is subtle warm-neutral [248,249,252].
    #[test]
    fn bl9667_backing_light_is_subtle_neutral() {
        assert_eq!(BACKING_LIGHT, [248, 249, 252],
            "BL9667: BACKING_LIGHT must be [248,249,252] for subtle neutral tint");
    }

    /// BL9667: dark card tint is brighter [32,34,42] for adaptive contrast.
    #[test]
    fn bl9667_card_tint_dark_is_brighter() {
        assert_eq!(CARD_TINT_DARK, [32, 34, 42],
            "BL9667: CARD_TINT_DARK must be [32,34,42] for frosted content cards");
    }

    /// BL9667: light card tint is [244,246,250] for adaptive contrast.
    #[test]
    fn bl9667_card_tint_light_is_adaptive() {
        assert_eq!(CARD_TINT_LIGHT, [244, 246, 250],
            "BL9667: CARD_TINT_LIGHT must be [244,246,250] for frosted content cards");
    }
}
