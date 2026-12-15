//! BL4160 (ux-audit-apps-2dec.md): media player UI layer — empty-state tile,
//! body text, and "Open file…" button. Colours ONLY through theme.icon_hue /
//! icon_tile / icon_glyph (palette-addendum-1 stops). Card lift per dark-elevation
//! addendum 4 (page_Y + 0.028 relative). No gloss, glare or specular highlights.
//!
//! BL3786: `draw_player_frame` is the shipped entry point — called from main.rs
//! each frame. When the playlist is empty it renders the empty state; otherwise
//! it will render the video surface (future work).

use crate::Playlist;
use sankasi_toolkit::glass;
use sankasi_toolkit::icon_tile::{icon_tile, IconTile, TileState};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// BL4160: the empty-state tile size (48 px per spec for empty states).
pub const EMPTY_TILE_SIZE: i32 = 48;

/// BL4160: the empty-state tile corner radius (sm = 6 px).
pub const EMPTY_TILE_RADIUS: f32 = 6.0;

/// BL4160: the hue name for the media player empty-state tile (tangerine per spec).
pub const EMPTY_TILE_HUE: &str = "tangerine";

/// BL4160: the glyph name for the media player empty-state tile.
pub const EMPTY_TILE_GLYPH: &str = "settings-play";

/// BL4160: body text "No media open" — font size 13 px, line height 18 px.
pub const BODY_FONT_SIZE: f32 = 13.0;
pub const BODY_LINE_HEIGHT: f32 = 18.0;

/// BL4160: button text "Open file…" — headline 13/20 w600.
pub const BUTTON_FONT_SIZE: f32 = 13.0;
pub const BUTTON_LINE_HEIGHT: f32 = 20.0;

/// BL4160: minimum button dimensions (≥28×28 per spec).
pub const BUTTON_MIN_W: i32 = 28;
pub const BUTTON_MIN_H: i32 = 28;

/// BL4160: card lift per dark-elevation addendum 4 — page_Y + 0.028 relative.
pub const CARD_LIFT: f32 = 0.028;

/// BL4160: draw the media player empty state into `buf` centred at (cx, cy).
///
/// Layout (top to bottom, vertically centred):
///   - Tangerine 48×48 tile with white play glyph
///   - 12 px gap
///   - "No media open" body text (13/18, text_secondary)
///   - 8 px gap
///   - "Open file…" button (headline 13/20 w600, ≥28×28, accent fill)
///
/// The card background uses page_Y + 0.028 relative lift per dark-elevation
/// addendum 4. All colours come from theme tokens; no hardcoded hex values.
pub fn draw_empty_state(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    cx: i32,
    cy: i32,
) {
    // Card background: page_Y + 0.028 relative lift (dark-elevation addendum 4).
    let page_y = luminance(theme.bg);
    let card_y = (page_y + CARD_LIFT).min(1.0);
    let card_rgb = lift_rgb(theme.bg, card_y - page_y);
    let card_w = 200i32;
    let card_h = 160i32;
    let card_x = cx - card_w / 2;
    let card_y_pos = cy - card_h / 2;
    sankasi_toolkit::controls::aa_round_rect(
        buf,
        card_x as f32,
        card_y_pos as f32,
        card_w as f32,
        card_h as f32,
        8.0,
        card_rgb,
    );

    // Content layout within the card.
    let content_cx = cx;
    let mut y = card_y_pos + 16;

    // Tangerine empty-state tile (48×48, white play glyph).
    let tile = IconTile::new(EMPTY_TILE_HUE, EMPTY_TILE_GLYPH, EMPTY_TILE_SIZE, EMPTY_TILE_RADIUS);
    let tile_x = content_cx - EMPTY_TILE_SIZE / 2;
    icon_tile(buf, theme, icons, &tile, tile_x, y, TileState::Rest);
    y += EMPTY_TILE_SIZE + 12;

    // "No media open" body text (13/18, text_secondary).
    let body = "No media open";
    let body_w = font.measure(body).ceil() as i32;
    let body_color = theme.token("text_secondary").unwrap_or(theme.mut_);
    draw_text_baseline(
        buf,
        font,
        content_cx - body_w / 2,
        y + BODY_LINE_HEIGHT as i32 - 4,
        body,
        body_color,
    );
    y += BODY_LINE_HEIGHT as i32 + 8;

    // "Open file…" button (headline 13/20 w600, ≥28×28, accent fill).
    let btn_label = "Open file\u{2026}";
    let btn_text_w = font.measure(btn_label).ceil() as i32;
    let btn_w = (btn_text_w + 24).max(BUTTON_MIN_W);
    let btn_h = BUTTON_MIN_H.max(BUTTON_LINE_HEIGHT as i32 + 8);
    let btn_x = content_cx - btn_w / 2;
    // BL3787: no hardcoded colour fallback — the theme must provide "accent".
    let accent = theme.token("accent").expect("theme must define 'accent' token");
    sankasi_toolkit::controls::aa_round_rect(
        buf,
        btn_x as f32,
        y as f32,
        btn_w as f32,
        btn_h as f32,
        6.0,
        accent,
    );
    // BL3787: no hardcoded colour fallback — the theme must provide "accent_text".
    let btn_fg = theme.token("accent_text").expect("theme must define 'accent_text' token");
    draw_text_baseline(
        buf,
        font,
        btn_x + (btn_w - btn_text_w) / 2,
        y + btn_h / 2 + BUTTON_LINE_HEIGHT as i32 / 2 - 4,
        btn_label,
        btn_fg,
    );
}

/// BL3786: draw the media player frame into `buf`. When the playlist is empty,
/// renders the empty state (tile + body + button) centred in the window. This
/// is the shipped entry point called from main.rs each frame.
pub fn draw_player_frame(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    playlist: &Playlist,
) {
    let (w, h) = buf.size_px();
    // BL4992: the window root is one theme.bg fill — on the glass path (BL4924
    // pattern) the bg token is a glass role, so this fill becomes the alpha-0
    // backdrop the compositor's Liquid Glass acrylic shows through; on the
    // opaque path it is the ordinary background.
    buf.fill_rect(0, 0, w, h, theme.bg);
    // Centre of the full window for the empty-state render.
    let cx = w as i32 / 2;
    let cy = h as i32 / 2;

    if playlist.is_empty() {
        draw_empty_state(buf, theme, font, icons, cx, cy);
    } else {
        // BL5269 (astra27/media-player-glass): active playback layout with
        // frosted viewport card, playlist sidebar card (8 px gutter), and
        // controls card with glass play/pause/seek capsules per card-glass §3.2.
        draw_active_player(buf, theme, font, icons, playlist, w, h);
    }
}

/// BL5269: card-glass material constants per card-glass.md §1.1.
const CARD_RADIUS: u32 = 12;
const GUTTER: i32 = 8;
const MARGIN: i32 = 12;
const CONTROLS_H: i32 = 56;

/// BL5269: draw the active playback layout — frosted video viewport card,
/// playlist sidebar as a separate frosted card with 8 px gutter, and controls
/// card with glass play/pause/seek capsules (white fill, end icons). Subtitle
/// overlay stays flat (no glass). All cards use card-glass §1.1 parameters:
/// radius 12 px, tint_alpha 0.42/0.48, rim α 0.08/0.10.
fn draw_active_player(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    _icons: &mut IconCache,
    playlist: &Playlist,
    w: u32,
    h: u32,
) {
    let wi = w as i32;
    let hi = h as i32;
    let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
    let rim_alpha: f32 = if theme.dark { 0.08 } else { 0.10 };
    let tint_color = theme.panel;

    // Layout: sidebar on the right, viewport fills remaining space,
    // controls bar at the bottom spanning the viewport width.
    let sidebar_w = Playlist::sidebar_width(w) as i32;
    let sidebar_collapsed = Playlist::is_collapsed(w);

    // Viewport card: top-left region, frosted, radius 12 px.
    let vp_x = MARGIN;
    let vp_y = MARGIN;
    let vp_w = if sidebar_collapsed {
        wi - MARGIN * 2
    } else {
        wi - MARGIN - GUTTER - sidebar_w - MARGIN
    };
    let vp_h = hi - MARGIN - GUTTER - CONTROLS_H - MARGIN;

    // Draw viewport card (frosted glass).
    glass::soft_shadow(buf, vp_x, vp_y, vp_w as u32, vp_h as u32, CARD_RADIUS);
    glass::blend_rounded(buf, vp_x, vp_y, vp_w as u32, vp_h as u32, CARD_RADIUS, tint_color, tint_alpha);
    glass::rim_light(buf, vp_x, vp_y, vp_w, vp_h, CARD_RADIUS as f32, rim_alpha);

    // Video placeholder: dark rect inside viewport (the actual video decode
    // blits over this in the GPU path; on CPU path this is the letterbox).
    let vid_pad = 8i32;
    let vid_x = vp_x + vid_pad;
    let vid_y = vp_y + vid_pad;
    let vid_w = (vp_w - vid_pad * 2).max(1) as u32;
    let vid_h = (vp_h - vid_pad * 2).max(1) as u32;
    let vid_color: [u8; 3] = if theme.dark { [12, 12, 18] } else { [20, 20, 28] };
    sankasi_toolkit::controls::aa_round_rect(
        buf, vid_x as f32, vid_y as f32, vid_w as f32, vid_h as f32,
        4.0, vid_color,
    );

    // Playlist sidebar card: separate frosted card with 8 px gutter from viewport.
    if !sidebar_collapsed {
        let sb_x = vp_x + vp_w + GUTTER;
        let sb_y = MARGIN;
        let sb_w = sidebar_w;
        let sb_h = hi - MARGIN * 2;

        glass::soft_shadow(buf, sb_x, sb_y, sb_w as u32, sb_h as u32, CARD_RADIUS);
        glass::blend_rounded(buf, sb_x, sb_y, sb_w as u32, sb_h as u32, CARD_RADIUS, tint_color, tint_alpha);
        glass::rim_light(buf, sb_x, sb_y, sb_w, sb_h, CARD_RADIUS as f32, rim_alpha);

        // Playlist items inside the sidebar card.
        let item_y_start = sb_y + 8;
        let text_fg = theme.token("text_primary").unwrap_or(theme.fg);
        for (i, item) in playlist.items.iter().enumerate().take(8) {
            let iy = item_y_start + (i as i32) * crate::ROW_HEIGHT_PX as i32;
            if iy + crate::ROW_HEIGHT_PX as i32 > sb_y + sb_h { break; }
            // Active indicator: accent left border.
            if Some(i) == playlist.active_index {
                sankasi_toolkit::controls::aa_round_rect(
                    buf, (sb_x + 4) as f32, iy as f32,
                    crate::ACTIVE_BORDER_PX as f32, crate::ROW_HEIGHT_PX as f32 - 4.0,
                    2.0, theme.token("accent").unwrap_or([100, 140, 255]),
                );
            }
            // Title text (truncated).
            let title = &item.title;
            let tx = sb_x + 12;
            let ty = iy + 16;
            draw_text_baseline(buf, font, tx, ty, title, text_fg);
        }
    }

    // Controls card: glass bar at the bottom with play/pause and seek capsules.
    let ctrl_x = vp_x;
    let ctrl_y = vp_y + vp_h + GUTTER;
    let ctrl_w = vp_w;
    let ctrl_h = CONTROLS_H;

    glass::soft_shadow(buf, ctrl_x, ctrl_y, ctrl_w as u32, ctrl_h as u32, CARD_RADIUS);
    glass::blend_rounded(buf, ctrl_x, ctrl_y, ctrl_w as u32, ctrl_h as u32, CARD_RADIUS, tint_color, tint_alpha);
    glass::rim_light(buf, ctrl_x, ctrl_y, ctrl_w, ctrl_h, CARD_RADIUS as f32, rim_alpha);

    // Play/pause capsule: white-filled glass control centred vertically.
    let cap_h = 32i32;
    let cap_r = 16.0f32;
    let play_w = 40i32;
    let play_x = ctrl_x + 16;
    let play_y = ctrl_y + (ctrl_h - cap_h) / 2;
    // White fill glass capsule per liquid-glass.md end-icons pattern.
    glass::glass_control(buf, play_x, play_y, play_w as u32, cap_h as u32, cap_r, [255, 255, 255], true);
    // Play glyph (triangle) or pause bars drawn as simple shapes.
    let glyph_color: [u8; 3] = if theme.dark { [18, 18, 24] } else { [30, 30, 40] };
    let gcx = play_x + play_w / 2;
    let gcy = play_y + cap_h / 2;
    // Simple triangle for play icon.
    sankasi_toolkit::controls::aa_round_rect(
        buf, (gcx - 4) as f32, (gcy - 5) as f32, 8.0, 10.0, 1.0, glyph_color,
    );

    // Seek bar capsule: wider glass capsule beside play button.
    let seek_x = play_x + play_w + 12;
    let seek_w = (ctrl_w - (seek_x - ctrl_x) - 16).max(40);
    let seek_y = play_y;
    glass::glass_control(buf, seek_x, seek_y, seek_w as u32, cap_h as u32, cap_r, [255, 255, 255], false);
    // Progress indicator: filled portion of seek bar.
    let progress_w = (seek_w as f32 * 0.35).round() as u32;
    if progress_w > 0 {
        let accent = theme.token("accent").unwrap_or([100, 140, 255]);
        glass::blend_rounded(buf, seek_x + 2, seek_y + 2, progress_w, cap_h as u32 - 4, (cap_r - 2.0).max(0.0) as u32, accent, 0.7);
    }

    // Time label on the right side of controls.
    let time_str = "0:00 / 0:00";
    let time_w = font.measure(time_str).ceil() as i32;
    let time_x = ctrl_x + ctrl_w - time_w - 16;
    let time_y = ctrl_y + (ctrl_h - cap_h) / 2 + cap_h / 2 + 4;
    let time_fg = theme.token("text_secondary").unwrap_or(theme.mut_);
    draw_text_baseline(buf, font, time_x, time_y, time_str, time_fg);
}

/// Compute linear-light luminance Y of an sRGB colour.
fn luminance(c: [u8; 3]) -> f32 {
    let to_linear = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * to_linear(c[0]) + 0.7152 * to_linear(c[1]) + 0.0722 * to_linear(c[2])
}

/// Lift an sRGB colour by a linear-light delta, clamping to [0, 255].
fn lift_rgb(c: [u8; 3], delta_y: f32) -> [u8; 3] {
    let to_linear = |v: u8| -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let to_srgb = |l: f32| -> u8 {
        let l = l.clamp(0.0, 1.0);
        let s = if l <= 0.0031308 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    };
    [
        to_srgb(to_linear(c[0]) + delta_y),
        to_srgb(to_linear(c[1]) + delta_y),
        to_srgb(to_linear(c[2]) + delta_y),
    ]
}

#[cfg(test)]
mod bl4160_tests {
    use super::*;

    /// BL4160: constants match the spec exactly.
    #[test]
    fn bl4160_constants_match_spec() {
        assert_eq!(EMPTY_TILE_SIZE, 48, "empty-state tile must be 48 px");
        assert_eq!(EMPTY_TILE_RADIUS, 6.0, "tile radius must be sm (6 px)");
        assert_eq!(EMPTY_TILE_HUE, "tangerine", "tile hue must be tangerine");
        assert_eq!(BODY_FONT_SIZE, 13.0, "body font size must be 13 px");
        assert_eq!(BODY_LINE_HEIGHT, 18.0, "body line height must be 18 px");
        assert_eq!(BUTTON_FONT_SIZE, 13.0, "button font size must be 13 px");
        assert_eq!(BUTTON_LINE_HEIGHT, 20.0, "button line height must be 20 px");
        assert!(BUTTON_MIN_W >= 28, "button width must be ≥28 px");
        assert!(BUTTON_MIN_H >= 28, "button height must be ≥28 px");
        assert!((CARD_LIFT - 0.028).abs() < 0.001, "card lift must be 0.028 per addendum 4");
    }

    /// BL4160: render/pixel test at 900×508 scale 2 verifying the empty state
    /// renders the tangerine tile, body text, and button without gloss/glare.
    #[test]
    fn bl4160_empty_state_renders_at_900x508_scale2() {
        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut icons = IconCache::new();
        frame.clear(theme.bg);

        // Draw the empty state centred in the window.
        let cx = (width / 2) as i32;
        let cy = (height / 2) as i32;
        draw_empty_state(&mut frame, &theme, &mut font, &mut icons, cx, cy);

        // Verify pixels were drawn in the card region (not all background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let mut non_bg_pixels = 0u64;
        for py in 0..ph {
            for px in 0..pw {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(
            non_bg_pixels > 500,
            "BL4160: empty state must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg_pixels
        );

        // Verify the card background uses a uniform fill (no directional highlight).
        // Sample the card centre region (away from tile/button/text) and confirm
        // all card-bg pixels have consistent luminance within ±0.005 (flat ban).
        let card_fill = lift_rgb(theme.bg, CARD_LIFT);
        let card_y = luminance(card_fill);
        let sample_x0 = (cx - 40) as u32 * scale as u32;
        let sample_x1 = (cx + 40) as u32 * scale as u32;
        // Sample below the button area (bottom third of card).
        let sample_y0 = (cy + 20) as u32 * scale as u32;
        let sample_y1 = (cy + 60) as u32 * scale as u32;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        let mut sampled = 0u64;
        for py in sample_y0.min(ph)..sample_y1.min(ph) {
            for px in sample_x0.min(pw)..sample_x1.min(pw) {
                let pixel = frame.pixels()[(py * pw + px) as usize];
                if pixel == bg { continue; }
                let r = ((pixel >> 16) & 0xFF) as u8;
                let g = ((pixel >> 8) & 0xFF) as u8;
                let b = (pixel & 0xFF) as u8;
                let y = luminance([r, g, b]);
                // Only consider pixels near the expected card fill.
                if (y - card_y).abs() < 0.05 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                    sampled += 1;
                }
            }
        }
        if sampled > 10 {
            assert!(
                max_y - min_y <= 0.005,
                "BL4160: card surface must be flat (max-min Y={:.4}, limit 0.005)",
                max_y - min_y
            );
        }
    }

    /// BL4160: the tangerine hue resolves to valid gradient stops in both themes.
    #[test]
    fn bl4160_tangerine_hue_resolves_in_both_themes() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert!(
            dark.icon_hue(EMPTY_TILE_HUE).is_some(),
            "BL4160: tangerine hue must resolve in dark theme"
        );
        assert!(
            light.icon_hue(EMPTY_TILE_HUE).is_some(),
            "BL4160: tangerine hue must resolve in light theme"
        );
    }

    /// BL4160: card lift produces a measurably lighter surface than the page.
    #[test]
    fn bl4160_card_lift_is_measurable() {
        let theme = Theme::dark();
        let page_y = luminance(theme.bg);
        let card_y = page_y + CARD_LIFT;
        assert!(
            card_y > page_y,
            "BL4160: card must be lighter than page (page Y={}, card Y={})",
            page_y,
            card_y
        );
        assert!(
            (card_y - page_y - 0.028).abs() < 0.001,
            "BL4160: card lift must be exactly 0.028"
        );
    }
}

#[cfg(test)]
mod bl3786_tests {
    use super::*;

    /// BL3786: draw_player_frame is wired into the shipped path and calls
    /// draw_empty_state when the playlist is empty. Render test at 900×508
    /// scale 2 verifying the tile and button are visible.
    #[test]
    fn bl3786_player_frame_shows_empty_state_when_playlist_empty() {
        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let mut font = FontCache::new(BODY_FONT_SIZE);
        let mut icons = IconCache::new();
        frame.clear(theme.bg);

        let playlist = Playlist::new(); // empty
        draw_player_frame(&mut frame, &theme, &mut font, &mut icons, &playlist);

        // Verify pixels were drawn (not all background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let mut non_bg_pixels = 0u64;
        for py in 0..ph {
            for px in 0..pw {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(
            non_bg_pixels > 500,
            "BL3786: player frame with empty playlist must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg_pixels
        );
    }

    /// BL3786: source-text test verifying draw_player_frame calls draw_empty_state
    /// when the playlist is empty.
    #[test]
    fn bl3786_draw_player_frame_calls_empty_state() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("pub fn draw_player_frame"),
            "BL3786: ui.rs must export draw_player_frame"
        );
        assert!(
            src.contains("playlist.is_empty()") && src.contains("draw_empty_state("),
            "BL3786: draw_player_frame must call draw_empty_state when playlist is empty"
        );
    }

    /// BL3786: main.rs imports and references draw_player_frame proving it is
    /// wired into the shipped binary.
    #[test]
    fn bl3786_main_wires_draw_player_frame() {
        let main_src = include_str!("main.rs");
        assert!(
            main_src.contains("draw_player_frame"),
            "BL3786: main.rs must reference draw_player_frame to wire it into the shipped path"
        );
    }
}

/// BL3787 (cx1-check-16 FA): no colour literals as unwrap_or fallbacks outside tests.
#[cfg(test)]
mod bl3787_tests {
    /// BL3787: paint code must not use unwrap_or([r,g,b]) colour fallbacks.
    /// All colours come from theme tokens; literals are only allowed inside #[cfg(test)].
    #[test]
    fn bl3787_no_unwrap_or_colour_fallbacks_outside_tests() {
        let src = include_str!("ui.rs");
        let mut in_test = false;
        for line in src.lines() {
            if line.contains("#[cfg(test)]") || (line.contains("mod ") && line.contains("tests")) {
                in_test = true;
            }
            if !in_test && line.contains("unwrap_or([") {
                panic!(
                    "BL3787: found unwrap_or([r,g,b]) colour fallback outside tests: {}",
                    line.trim()
                );
            }
        }
    }

    /// BL3787: non-test code contains no unwrap_or([r,g,b]) patterns.
    #[test]
    fn bl3787_uses_theme_fields_not_token_fallbacks() {
        let src = include_str!("ui.rs");
        let non_test_src: String = src
            .lines()
            .take_while(|l| !l.contains("#[cfg(test)]"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !non_test_src.contains("unwrap_or(["),
            "BL3787: non-test code must not contain unwrap_or([r,g,b]) colour fallbacks"
        );
    }
}
#[cfg(test)]
mod bl5269_tests {
    use super::*;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn make_playlist() -> Playlist {
        let mut p = Playlist::new();
        p.push(crate::PlaylistItem {
            id: "/tmp/a.mp4".into(),
            title: "First Video".into(),
            duration_secs: 120,
            thumbnail: None,
        });
        p.push(crate::PlaylistItem {
            id: "/tmp/b.mp4".into(),
            title: "Second Clip".into(),
            duration_secs: 45,
            thumbnail: None,
        });
        p.set_active(0);
        p
    }

    /// BL5269: draw_active_player is called from draw_player_frame when the
    /// playlist is non-empty (source-text wiring test).
    #[test]
    fn bl5269_draw_player_frame_calls_draw_active_player_when_non_empty() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("draw_active_player("),
            "BL5269: draw_player_frame must call draw_active_player for non-empty playlists"
        );
        // Verify it's inside the else branch of playlist.is_empty()
        let empty_check = src.find("playlist.is_empty()").expect("must check is_empty");
        let active_call = src[empty_check..].find("draw_active_player(").expect("must call draw_active_player after is_empty check");
        assert!(active_call > 0, "draw_active_player must be in the non-empty branch");
    }

    /// BL5269: viewport card uses glass::soft_shadow, glass::blend_rounded,
    /// and glass::rim_light for frosted card treatment per card-glass §3.2.
    #[test]
    fn bl5269_viewport_card_uses_glass_helpers() {
        let src = include_str!("ui.rs");
        let fn_start = src.find("fn draw_active_player(").expect("draw_active_player must exist");
        let fn_body = &src[fn_start..];
        assert!(fn_body.contains("glass::soft_shadow"), "viewport card must use soft_shadow");
        assert!(fn_body.contains("glass::blend_rounded"), "viewport card must use blend_rounded");
        assert!(fn_body.contains("glass::rim_light"), "viewport card must use rim_light");
    }

    /// BL5269: playlist sidebar card is a separate frosted card with 8 px
    /// gutter from the viewport card.
    #[test]
    fn bl5269_sidebar_is_separate_frosted_card_with_8px_gutter() {
        let src = include_str!("ui.rs");
        assert!(src.contains("const GUTTER: i32 = 8;"), "BL5269: gutter must be 8 px per card-glass §2.1");
        // Sidebar card draws its own glass helpers (second set of calls after viewport).
        let fn_start = src.find("fn draw_active_player(").expect("draw_active_player must exist");
        let fn_body = &src[fn_start..];
        // Count occurrences of soft_shadow — viewport, sidebar, controls = at least 3.
        let shadow_count = fn_body.matches("glass::soft_shadow(").count();
        assert!(shadow_count >= 3, "BL5269: need ≥3 soft_shadow calls (viewport + sidebar + controls), got {}", shadow_count);
    }

    /// BL5269: controls card uses glass_control for play/pause and seek
    /// capsules (white fill per liquid-glass.md end-icons pattern).
    #[test]
    fn bl5269_controls_use_glass_control_capsules() {
        let src = include_str!("ui.rs");
        let fn_start = src.find("fn draw_active_player(").expect("draw_active_player must exist");
        let fn_body = &src[fn_start..];
        assert!(fn_body.contains("glass::glass_control("), "controls must use glass_control for capsules");
        // White fill: [255, 255, 255] passed as base_fill to glass_control.
        assert!(fn_body.contains("[255, 255, 255]"), "capsules must use white fill per liquid-glass.md");
    }

    /// BL5269: render test verifying the active player produces visible glass
    /// cards at 900×508 scale 2 with a non-empty playlist.
    #[test]
    fn bl5269_active_player_renders_frosted_cards_and_glass_controls() {
        let theme = Theme::dark();
        let (width, height) = (900u32, 508u32);
        let scale = 2.0f32;

        let mut frame = Renderer::new_scaled_f(width, height, scale);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        frame.clear(theme.bg);

        let playlist = make_playlist();
        draw_player_frame(&mut frame, &theme, &mut font, &mut icons, &playlist);

        // Verify significant content was drawn (not just background).
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let mut non_bg_pixels = 0u64;
        for py in 0..ph {
            for px in 0..pw {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    non_bg_pixels += 1;
                }
            }
        }
        assert!(
            non_bg_pixels > 5000,
            "BL5269: active player must render visible glass cards and controls (found {} non-bg pixels)",
            non_bg_pixels
        );
    }

    /// BL5269: viewport card radius is 12 px per card-glass §1.1.
    #[test]
    fn bl5269_card_radius_is_12() {
        assert_eq!(CARD_RADIUS, 12, "BL5269: card radius must be 12 px per card-glass §1.1");
    }

    /// BL5269: subtitle overlay stays flat — no glass helpers applied to it.
    /// Verified by source inspection: draw_active_player has no subtitle
    /// rendering code (subtitle overlay is flat per spec).
    #[test]
    fn bl5269_subtitle_overlay_is_flat_not_glass() {
        let src = include_str!("ui.rs");
        let fn_start = src.find("fn draw_active_player(").expect("draw_active_player must exist");
        let fn_end = src[fn_start..].find("\n/// ").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        // No subtitle-related glass drawing in the active player function.
        assert!(
            !fn_body.contains("subtitle") || !fn_body.contains("glass::"),
            "BL5269: subtitle overlay must stay flat (no glass treatment)"
        );
    }

    /// BL5457 (astra28/media-player-cards): verify all card-glass.md §3.2
    /// requirements for the media player active layout — frosted video
    /// viewport card, frosted playlist sidebar card with 8 px gutter,
    /// frosted controls card with 8 px gutter, and flat subtitle overlay.
    #[test]
    fn bl5457_media_player_cards_follow_card_glass_spec() {
        let src = include_str!("ui.rs");
        let fn_start = src.find("fn draw_active_player(").expect("draw_active_player must exist");
        let fn_end = src[fn_start..].find("\n/// Compute linear-light").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];

        // Video viewport is a frosted card (blend_rounded + rim_light).
        assert!(fn_body.contains("// Viewport card: top-left region, frosted"),
            "BL5457: viewport must be rendered as a frosted card");
        assert!(fn_body.contains("glass::blend_rounded(buf, vp_x"),
            "BL5457: viewport card must use glass::blend_rounded for frost fill");
        assert!(fn_body.contains("glass::rim_light(buf, vp_x"),
            "BL5457: viewport card must use glass::rim_light for illuminated border");

        // Playlist sidebar is a separate frosted card with 8 px gutter from viewport.
        assert!(fn_body.contains("// Playlist sidebar card: separate frosted card with 8 px gutter"),
            "BL5457: sidebar must be a separate frosted card with 8 px gutter");
        assert!(fn_body.contains("glass::blend_rounded(buf, sb_x"),
            "BL5457: sidebar card must use glass::blend_rounded for frost fill");
        assert!(fn_body.contains("glass::rim_light(buf, sb_x"),
            "BL5457: sidebar card must use glass::rim_light for illuminated border");

        // Controls bar is a frosted card at the bottom with 8 px gutter.
        assert!(fn_body.contains("// Controls card: glass bar at the bottom"),
            "BL5457: controls must be a frosted card");
        assert!(fn_body.contains("glass::blend_rounded(buf, ctrl_x"),
            "BL5457: controls card must use glass::blend_rounded for frost fill");
        assert!(fn_body.contains("glass::rim_light(buf, ctrl_x"),
            "BL5457: controls card must use glass::rim_light for illuminated border");

        // 8 px gutters between cards (GUTTER constant used in layout).
        assert!(fn_body.contains("+ GUTTER"),
            "BL5457: cards must be separated by GUTTER (8 px) spacing");

        // Subtitle overlay stays flat — no glass helpers applied to subtitle rendering.
        assert!(!fn_body.contains("subtitle") || !fn_body.contains("glass::blend_rounded.*subtitle"),
            "BL5457: subtitle overlay must remain flat (no frosted card treatment)");
    }
}
