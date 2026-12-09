//! BL4711 (loop7/apps-shared-window-material, design loop 7 on the test laptop): the shared window
//! material is the compositor's BL4477 glass, and the Welcome app must not hide it.
//!
//! The design team's the test laptop capture showed a flat grey, opaque-looking Welcome panel. The cause was
//! the app blitting the chosen wallpaper at ~65% opacity over the whole frame IN a glass
//! pass — covering the compositor's acrylic (which already shows that wallpaper through
//! the glass at the ruled 38% contribution) with a flat dim mix. Also aligns the
//! compositor's light-theme floor with the BL4477 spec (.35, not .47, which flattened
//! the backdrop midtones back into paper — the pervasive grey).
//!
//! Verified here:
//!   1. in a glass pass the wallpaper live-preview blit is skipped (the compositor's
//!      acrylic is the backdrop); the opaque fallback (no vibrancy) keeps it;
//!   2. a whole-frame render in a glass pass differs from the opaque fallback's — the
//!      glass frame's background is the glass key (alpha-0 root), not the wallpaper mix;
//!   3. the step content stays readable over the glass at both themes (dark = the test machine,
//!      light = the test laptop) and the compositor's light floor matches the BL4477 spec.

use crate::{WelcomeState, WelcomeStep};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window_focus;
use sankasi_ui::theme::Theme;

fn render_frame(theme: &Theme, step: WelcomeStep) -> Renderer {
    let mut s = WelcomeState::new();
    s.step = step;
    let mut buf = Renderer::new_scaled_f(1920, 1080, 1.0);
    s.draw(&mut buf, theme, &mut FontCache::new(13.0));
    buf
}

/// BL4711: in a glass pass the wallpaper live-preview blit is skipped — the source
/// guards it on not being a glass pass, so the compositor's acrylic is the backdrop.
#[test]
fn bl4711_the_wallpaper_blit_is_skipped_in_a_glass_pass() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    // the guard sits on the live-preview block itself, not somewhere unrelated
    let guard = "if sankasi_toolkit::window_focus::glass_key().is_none()\n            && self.step.index() >= WelcomeStep::Wallpaper.index()";
    assert!(src.contains(guard), "BL4711: the wallpaper live-preview blit must be guarded on not being a glass pass");
}

/// BL4711: a glass-pass frame of the Wallpaper step is NOT the opaque fallback's
/// flat wallpaper mix: the two frames differ materially, and the glass frame's
/// background pixels are the glass key colour (the compositor shows the acrylic).
#[test]
fn bl4711_a_glass_frame_does_not_paint_the_wallpaper_over_the_acrylic() {
    let theme = Theme::light();
    let opaque = render_frame(&theme, WelcomeStep::Wallpaper);
    window_focus::set_glass_key(Some([0, 0, 0]));
    let glass = render_frame(&theme, WelcomeStep::Wallpaper);
    window_focus::set_glass_key(None);

    // count pixels identical between the two passes: in the glass pass the whole
    // background is the key colour, so the frames cannot agree everywhere
    let (po, pg) = (opaque.pixels(), glass.pixels());
    assert_eq!(po.len(), pg.len());
    let same = po.iter().zip(pg).filter(|(a, b)| a == b).count();
    assert!(same < po.len() * 9 / 10, "BL4711: the glass pass must not reproduce the opaque wallpaper mix (same {same}/{} )", po.len());
    // the glass frame's top-left background is exactly the key colour (the acrylic shows)
    let tl = sankasi_toolkit::render::u32_to_rgb(pg[10 * 1920 + 10]);
    assert_eq!(tl, [0, 0, 0], "BL4711: the glass frame's background is the key colour, alpha 0 in the premultiplied pair");
}

/// BL4711: step content stays readable over the glass at both themes: the rendered
/// frame still carries near-ink and near-background pixels (text drew, and drew dark
/// on light / light on dark), so the glass did not swallow the content.
#[test]
fn bl4711_glass_step_content_stays_readable_at_both_themes() {
    for (theme, dark) in [(Theme::dark(), true), (Theme::light(), false)] {
        window_focus::set_glass_key(Some([255, 255, 255]));
        let buf = render_frame(&theme, WelcomeStep::Language);
        window_focus::set_glass_key(None);
        let px = buf.pixels();
        let ink = px.iter().filter(|&&p| {
            let c = sankasi_toolkit::render::u32_to_rgb(p);
            let l = (c[0] as u32 + c[1] as u32 + c[2] as u32) / 3;
            if dark { l < 60 } else { l > 195 }
        }).count();
        assert!(ink > 200, "dark={dark}: BL4711 the step content drew with its ink over the glass (ink px {ink})");
    }
}

/// BL4711: the compositor's light-theme floor is the BL4477 spec value .35 (at .47 the
/// midtones flattened back into paper — design loop 7's pervasive grey). Source-aligned
/// check so the spec and the compositor cannot drift apart again.
#[test]
fn bl4711_the_light_floor_is_the_bl4477_spec_value() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/src/window_acrylic.rs")).unwrap();
    assert!(src.contains("lum_floor: if dark { 0.0 } else { 0.35 },"), "BL4711: the light lum_floor must be the BL4477 spec .35");
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque.
#[test]
fn bl4924_the_welcome_window_is_glass() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the welcome app must present its window through the shared glass path");
    let theme = Theme::dark();
    let mut black = Renderer::new(900, 620);
    let mut white = Renderer::new(900, 620);
    let mut state = crate::WelcomeState::new();
    let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
        state.draw(b, t, &mut FontCache::new(16.0))
    });
    let a = |p: &u32| (p >> 24) & 0xFF;
    let clear = argb.iter().filter(|p| a(p) == 0).count();
    assert!(clear > 0, "the welcome glass frame leaves backdrop to the acrylic (alpha 0), got {clear}/{}", argb.len());
    assert!(argb.iter().any(|p| a(p) == 255), "the app's ink is opaque on the glass");
}
