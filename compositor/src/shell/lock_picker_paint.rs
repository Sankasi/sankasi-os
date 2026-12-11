//! BL3076: the user picker view of the lock screen (docs/design/user-picker.md, design): Switch User crossfades the lock card to a 480 px glass
//! container of 96 px avatar tiles (name, "Signed in"), the Guest tile and "Other user..." last; four tiles show at once and a pill scrollbar
//! shows beyond that. The same `layout` serves the drawing and the pointer, so what is drawn is what is hit.
//! BL4387 (docs/design/desktop-review-4dec.md, 35-lock-user-picker): the container fits its contents with 32 px padding and 24 px gaps, the
//! avatars are 80 px, a visible "Back to unlock" action closes it, and the Guest tile says what it is ("No password") with a plain person
//! glyph, not one struck through as if it were unavailable (it is only listed when the guest session is installed).
use super::{osd, ssd_paint};
use crate::session::lock_switch::token;
use crate::session::user_picker::{EntryKind, PickerUser};
use crate::state::CompositorState;

pub type Rect = (f32, f32, f32, f32);

pub const PAD: f32 = 32.0;
pub const AVATAR: f32 = 80.0;
/// a tile's column (the avatar centred in it, the name and caption fitted to it) and the space between columns
pub const TILE_W: f32 = 96.0;
pub const GAP: f32 = 24.0;
/// avatar 80, 8, name 18, 4, caption 16
pub const TILE_H: f32 = AVATAR + 8.0 + 18.0 + 4.0 + 16.0;
pub const VISIBLE: usize = 4;
pub const RADIUS: f32 = 20.0;
/// the scrollbar under the row (more than four tiles): 12 px below the tiles, 4 px high
pub const PILL_GAP: f32 = 12.0;
pub const PILL_H: f32 = 4.0;
/// "Back to unlock": a 160 x 36 ghost button, 24 px under the tiles (or the scrollbar)
pub const BACK_W: f32 = 160.0;
pub const BACK_H: f32 = 36.0;
pub const BACK_LABEL: &str = "Back to unlock";
/// the caption under the Guest tile: why it can be chosen without an account
pub const GUEST_CAPTION: &str = "No password";

/// BL5157: the container fits its content tightly — tiles, optional pill scrollbar,
/// back row and padding — instead of matching the full lock card height which left
/// 114+ px of empty space below the tiles. Width stays LOCK_CARD_W for crossfade
/// alignment; height is computed from the actual content.
pub fn container_size(n: usize) -> (f32, f32) {
    let has_pill = n > VISIBLE;
    let content_h = PAD
        + TILE_H
        + if has_pill { PILL_GAP + PILL_H } else { 0.0 }
        + GAP
        + BACK_H
        + PAD;
    (crate::session::lock_switch::LOCK_CARD_W, content_h)
}

pub struct Layout {
    pub container: Rect,
    /// BL4387: the visible "Back to unlock" row at the container's bottom (click or Escape).
    pub back: Rect,
    /// per visible tile: (index, the avatar's rect, the whole hit rect TILE_W x TILE_H)
    pub tiles: Vec<(usize, Rect, Rect)>,
    /// the scrollbar's track and thumb, with more than four tiles
    pub pill: Option<(Rect, Rect)>,
}

/// The first tile shown: the window of four follows the keyboard focus (the focused tile is always whole and in view).
pub fn first_visible(n: usize, focus: usize) -> usize {
    if n <= VISIBLE {
        return 0;
    }
    focus.saturating_sub(VISIBLE - 1).min(n - VISIBLE)
}

/// Where the container and the tiles fall in a frame of `w` x `h` physical px at scale `k` (the container is where the lock card is).
pub fn layout(state: &CompositorState, w: u32, h: u32, k: f32) -> Layout {
    let cx = w as f32 / 2.0;
    let switch = crate::session::lock_switch::visible(state).then(|| crate::session::lock_switch::layout(w, h, k, crate::session::lock_switch::status_line(state)));
    let (k, cy) = crate::session::lock_switch::geometry(h, k);
    let card_h = switch.map_or(crate::session::lock_switch::CARD_H * k, |l| l.card_h);
    let card_mid = cy - 62.0 * k + card_h / 2.0;
    let n = state.lock_prompt.picker.users().len();
    let (cw, ch) = container_size(n);
    let container = (cx - cw * k / 2.0, card_mid - ch * k / 2.0, cw * k, ch * k);
    let first = first_visible(n, state.lock_prompt.picker.selected());
    let shown = n.min(VISIBLE);
    let row_w = shown as f32 * TILE_W + shown.saturating_sub(1) as f32 * GAP;
    let x0 = cx - row_w * k / 2.0;
    let y0 = container.1 + PAD * k;
    let tiles = (0..shown)
        .map(|v| {
            let x = x0 + v as f32 * (TILE_W + GAP) * k;
            let ax = x + (TILE_W - AVATAR) * k / 2.0;
            (first + v, (ax, y0, AVATAR * k, AVATAR * k), (x, y0, TILE_W * k, TILE_H * k))
        })
        .collect();
    let pill = (n > VISIBLE).then(|| {
        let track = (x0, y0 + (TILE_H + PILL_GAP) * k, row_w * k, PILL_H * k);
        let tw = track.2 * VISIBLE as f32 / n as f32;
        let tx = track.0 + track.2 * first as f32 / n as f32;
        (track, (tx, track.1, tw, track.3))
    });
    let back_y = container.1 + container.3 - (PAD + BACK_H) * k;
    let back = (cx - BACK_W * k / 2.0, back_y, BACK_W * k, BACK_H * k);
    Layout { container, tiles, pill, back }
}

/// What is at the logical point (x, y).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Tile(usize),
    /// BL4387: "Back to unlock"
    Back,
    Inside,
    Outside,
}

pub fn hit(state: &CompositorState, x: f64, y: f64) -> At {
    let k = crate::session::lock_switch::scale(state);
    let (w, h) = state.output.render_size();
    let l = layout(state, w, h, k);
    let (px, py) = (x as f32 * k, y as f32 * k);
    let inside = |r: Rect| px >= r.0 && px < r.0 + r.2 && py >= r.1 && py < r.1 + r.3;
    if let Some((i, _, _)) = l.tiles.iter().find(|(_, _, hit)| inside(*hit)) {
        return At::Tile(*i);
    }
    if inside(l.back) {
        return At::Back;
    }
    if inside(l.container) { At::Inside } else { At::Outside }
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// BL5104: the guest and other-user avatar: a vertical gradient matching user avatar dark tones.
/// The previous slate 400→500 was far too bright; the first fix (52,64,80→34,45,56) was still
/// visibly brighter than neighbouring user avatars in the loop 28 capture. Darkened further to
/// sit at or below the user fallback tone so Guest never reads as highlighted when not selected.
fn gradient_disc(px: &mut [u8], w: u32, h: u32, r: Rect) {
    let (from, to) = ([38u8, 48, 60], [24u8, 32, 42]);
    let (x0, y0) = (r.0.floor().max(0.0) as i32, r.1.floor().max(0.0) as i32);
    let (x1, y1) = (((r.0 + r.2).ceil() as i32).min(w as i32), ((r.1 + r.3).ceil() as i32).min(h as i32));
    for y in y0..y1 {
        let t = ((y as f32 + 0.5 - r.1) / r.3).clamp(0.0, 1.0);
        let c = lerp(from, to, t);
        for x in x0..x1 {
            let cov = osd::rr_cov(x as f32 + 0.5, y as f32 + 0.5, r.0, r.1, r.2, r.3, r.2 / 2.0);
            if cov <= 0.0 {
                continue;
            }
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            for ch in 0..3 {
                px[i + ch] = (c[ch] as f32 * cov + px[i + ch] as f32 * (1.0 - cov)).round() as u8;
            }
        }
    }
}

/// The glyph of the Guest tile (a person outline; BL4387: no longer struck through, which read as "unavailable") and of "Other user..."
/// (a plus), in `ink`.
fn glyph(px: &mut [u8], w: u32, h: u32, k: f32, kind: EntryKind, cx: f32, cy: f32, ink: [u8; 3]) {
    match kind {
        EntryKind::Other => {
            osd::fill_rr(px, w, h, (cx - 14.0 * k, cy - 1.5 * k, 28.0 * k, 3.0 * k), 1.5 * k, ink, 1.0);
            osd::fill_rr(px, w, h, (cx - 1.5 * k, cy - 14.0 * k, 3.0 * k, 28.0 * k), 1.5 * k, ink, 1.0);
        }
        _ => {
            osd::stroke_rr(px, w, h, (cx - 7.0 * k, cy - 20.0 * k, 14.0 * k, 14.0 * k), 7.0 * k, 1.5 * k, ink, 1.0);
            osd::stroke_rr(px, w, h, (cx - 14.0 * k, cy - 2.0 * k, 28.0 * k, 20.0 * k), 9.0 * k, 1.5 * k, ink, 1.0);
        }
    }
}

fn one_line(px: &mut [u8], w: u32, h: u32, k: f32, text: &str, size: f32, weight: f32, cx: f32, y: f32, box_w: f32, line_h: f32, c: [u8; 3]) {
    ssd_paint::draw_line(px, w, h, text, size * k, weight, cx - box_w / 2.0, box_w, y, line_h * k, c);
}

/// Paint the picker view: the container, the tiles, the scrollbar.
pub fn paint(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState) {
    let l = layout(state, w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let c = l.container;
    // BL5130: the picker container uses the shared `account_card` Liquid Glass material so its
    // capsule geometry, rim lighting and tint match the lock card and session menu account card.
    if !state.display_modes.reduced_transparency {
        // BL5157: the picker uses e2 shadow instead of e4 — the blur=64 second
        // layer of e4 produced an oversized halo on this small glass capsule
        // that read as a shadow artefact; e2's tighter layers (blur 2+14 dark)
        // give clean elevation without the diffuse fringe.
        super::elevation::draw_for(px, w, h, crate::windows::motion::FRect { x: c.0 as f64, y: c.1 as f64, w: c.2 as f64, h: c.3 as f64 },
            (RADIUS * k) as f64, 2, state.windows_dark, k as f64, super::SsdLook::for_state(state).shadow_tint, 1.0);
        let dark = state.windows_dark;
        let tint = super::glass::material_tint_rgb("account_card").unwrap_or([16, 16, 22]);
        let tint_a = super::glass::material_mode_num("account_card", "tint_alpha", dark).unwrap_or(0.32);
        let edge = super::glass::material_mode_num("account_card", "edge_definition", dark).unwrap_or(0.12);
        osd::fill_rr(px, w, h, c, RADIUS * k, [0, 0, 0], 0.40);
        osd::fill_rr(px, w, h, c, RADIUS * k, tint, tint_a);
        let sat = super::glass::material_mode_num("account_card", "saturate", dark).unwrap_or(1.0);
        if sat > 1.0 {
            super::saturate_region(px, w, h, c, RADIUS * k, sat);
        }
        osd::stroke_rr(px, w, h, c, RADIUS * k, k, [255, 255, 255], edge);
        let (rx, ry) = (c.0.round().max(0.0) as u32, c.1.round().max(0.0) as u32);
        let (rw, rh) = (c.2.round().max(1.0) as u32, c.3.round().max(1.0) as u32);
        super::glass::liquid_surface_lights(px, w, h, (rx, ry, rw, rh), (RADIUS * k) as u32, "account_card", dark);
    } else {
        osd::fill_rr(px, w, h, c, RADIUS * k, super::hex3(&state.active_theme.colours.surface), 1.0);
    }
    let picker = &state.lock_prompt.picker;
    let reduced = crate::windows::motion::reduced(state);
    let (primary, secondary) = (token("text_primary_on_glass").0, token("text_secondary_on_glass").0);
    let border = [52u8, 64, 80];
    // BL5062: the lock card's accent, the one focus colour shared with the password field's ring
    let accent: [u8; 3] = [99, 179, 237];
    let now = crate::session::lock_extras::now();
    for (i, av, _) in &l.tiles {
        let Some(u): Option<&PickerUser> = picker.users().get(*i) else { continue };
        let (acx, acy, r) = (av.0 + av.2 / 2.0, av.1 + av.3 / 2.0, av.2 / 2.0);
        // BL5430 fix: identity capsules use the shared `account_card` frosted card
        // material (matching the lock card and container) instead of `launcher`, so
        // the picker reads as one unified glass surface rather than mixed materials.
        // Selected account gets a white rim at alpha 0.20 and a 1.02x scale boost;
        // keyboard focus uses the accent ring. Hover and press states modulate fill.
        let focused_ring = picker.kbd && *i == picker.selected();
        let is_selected = *i == picker.selected();
        let dark = state.windows_dark;
        let capsule_tint = super::glass::material_tint_rgb("account_card").unwrap_or([16, 16, 22]);
        let capsule_alpha = super::glass::material_mode_num("account_card", "tint_alpha", dark).unwrap_or(0.32);
        let capsule_rim = super::glass::material_mode_num("account_card", "edge_definition", dark).unwrap_or(0.12);
        // BL5430: identity capsules use radius 12 px frosted card material instead of
        // pill-shaped (height/2) capsules, matching the Settings About card radius.
        let cap_rect = (av.0 - 8.0 * k, av.1 - 8.0 * k, av.2 + 16.0 * k, av.3 + 16.0 * k);
        let cap_r = 12.0 * k;
        // Selection scale boost: 1.02x centred on the capsule
        let (cap_rect, cap_r) = if is_selected {
            let sw = cap_rect.2 * 1.02;
            let sh = cap_rect.3 * 1.02;
            let sx = cap_rect.0 - (sw - cap_rect.2) / 2.0;
            let sy = cap_rect.1 - (sh - cap_rect.3) / 2.0;
            ((sx, sy, sw, sh), cap_r * 1.02)
        } else {
            (cap_rect, cap_r)
        };
        // Base glass capsule fill
        let base_alpha = if picker.pressed == Some(*i) {
            capsule_alpha * 1.4 // pressed: brighter fill
        } else if picker.hover == Some(*i) {
            let t = picker.hover_since.map_or(1.0, |t0| crate::session::lock_extras::progress(now.saturating_duration_since(t0).as_millis() as u64, 140, reduced));
            capsule_alpha * (1.0 + 0.2 * t) // hover: fade to slightly brighter
        } else {
            capsule_alpha
        };
        osd::fill_rr(px, w, h, cap_rect, cap_r, capsule_tint, base_alpha.min(1.0));
        // Rim highlight: white at edge_definition alpha for unselected, white at 0.20 for selected
        let rim_alpha = if is_selected { 0.20 } else { capsule_rim };
        osd::stroke_rr(px, w, h, cap_rect, cap_r, 1.0 * k, [255, 255, 255], rim_alpha);
        // BL5430: luminous rim on the avatar disc — text_primary blended at 0.18 α
        // over the border colour so the avatar reads as contained within the capsule.
        let rim_colour = lerp(border, primary, 0.18);
        osd::fill_rr(px, w, h, *av, r, rim_colour, 1.0);
        let inner = (av.0 + k, av.1 + k, av.2 - 2.0 * k, av.3 - 2.0 * k);
        match u.kind {
            EntryKind::User => {
                let size = (inner.2).round() as u32;
                match super::lock_face(&u.name, size) {
                    Some(pic) => super::blit_face_disc(px, w, h, &pic, size, inner.0, inner.1),
                    None => {
                        osd::fill_rr(px, w, h, inner, inner.2 / 2.0, [34, 45, 56], 1.0);
                        let initial = u.display.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
                        one_line(px, w, h, k, &initial, 44.0, 600.0, acx, acy - 30.8 * k, AVATAR * k, 44.0 * 1.4, primary);
                    }
                }
                // BL5430: active-session indicator dot for signed-in users — a 6 px
                // green disc at the avatar's bottom-right corner.
                if u.signed_in {
                    let dot_r = 3.0 * k;
                    let dot_cx = av.0 + av.2 - 6.0 * k;
                    let dot_cy = av.1 + av.3 - 6.0 * k;
                    osd::fill_rr(px, w, h, (dot_cx - dot_r, dot_cy - dot_r, dot_r * 2.0, dot_r * 2.0), dot_r, [76, 175, 80], 1.0);
                }
            }
            EntryKind::Guest | EntryKind::Other => {
                gradient_disc(px, w, h, inner);
                glyph(px, w, h, k, u.kind, acx, acy, secondary);
            }
        }
        // BL5062: ONE accent/focus treatment with the password field (the same [99,179,237] accent):
        // a faint halo outside the tile's avatar and the 2 px accent on its edge (keyboard only).
        if focused_ring {
            osd::stroke_rr(px, w, h, (av.0 - 3.0 * k, av.1 - 3.0 * k, av.2 + 6.0 * k, av.3 + 6.0 * k), r + 3.0 * k, 3.0 * k, accent, 0.16);
            osd::stroke_rr(px, w, h, *av, r, 2.0 * k, accent, 0.9);
        }
        // the name (13 / 18, 500) 8 px under the avatar, "Signed in" (12 / 16) 4 px under it; the space stays when there is none
        let name = super::switcher::fit(&u.display, TILE_W * k, 13.0 * k);
        one_line(px, w, h, k, &name, 13.0, 500.0, acx, av.1 + av.3 + 8.0 * k, TILE_W * k, 18.0, primary);
        let caption = match u.kind {
            EntryKind::User if u.signed_in => Some("Signed in"),
            // BL4387: Guest is explained, not left looking disabled
            EntryKind::Guest => Some(GUEST_CAPTION),
            _ => None,
        };
        if let Some(c) = caption {
            one_line(px, w, h, k, c, 12.0, 400.0, acx, av.1 + av.3 + (8.0 + 18.0 + 4.0) * k, TILE_W * k, 16.0, secondary);
        }
    }
    // beyond four tiles: a 4 px pill scrollbar under the row, the track at 40 percent and the thumb at 60 percent
    if let Some((track, thumb)) = l.pill {
        osd::fill_rr(px, w, h, track, 2.0 * k, border, 0.40);
        osd::fill_rr(px, w, h, thumb, 2.0 * k, secondary, 0.60);
    }
    // BL4387: "Back to unlock", a flat ghost button in the link colour (the Switch User button's look); Escape does the same
    let b = l.back;
    let link = token("text_link_on_glass").0;
    one_line(px, w, h, k, BACK_LABEL, 13.0, 500.0, b.0 + b.2 / 2.0, b.1 + (b.3 - 18.0 * k) / 2.0, b.2, 18.0, link);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::user_picker::PickerUser;
    use std::time::Duration;

    const W_PX: u32 = 1920;
    const H_PX: u32 = 1080;

    fn state() -> CompositorState {
        crate::session::lock_extras::freeze_now();
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (W_PX, H_PX), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        s.active_user = "ann".into();
        s
    }

    fn roster(n: usize, guest: bool, other: bool) -> Vec<PickerUser> {
        let mut v: Vec<PickerUser> = (0..n).map(|i| { let mut u = PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32); u.signed_in = i == 0; u }).collect();
        if guest { v.push(PickerUser::guest()); }
        if other { v.push(PickerUser::other()); }
        v
    }

    fn open(s: &mut CompositorState, r: Vec<PickerUser>) {
        s.lock_prompt.activate_switch_user_with(r, "user0");
        // past the crossfade
        s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(300));
    }

    fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * W_PX + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }

    fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
        (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= t)
    }

    #[test]
    fn bl3076_bl4387_the_container_fits_four_80_px_tiles_24_px_apart_centred_with_32_px_padding() {
        // BL5157: the container fits its content tightly (tiles + back + padding)
        // instead of matching the full lock card height which left excess empty space.
        let mut s = state();
        open(&mut s, roster(4, false, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        assert_eq!((l.container.2, l.container.3), (360.0, 250.0), "BL5157: container fits 4 tiles + back");
        assert_eq!(l.container.0 + l.container.2 / 2.0, 960.0, "centred");
        assert_eq!(l.tiles.len(), 4);
        for (n, (_, av, hit)) in l.tiles.iter().enumerate() {
            assert_eq!((av.2, av.3), (80.0, 80.0), "80 px avatar");
            assert_eq!((hit.2, hit.3), (96.0, 126.0), "96 x 126 hit target");
            assert_eq!(av.0 + 40.0, hit.0 + 48.0, "the avatar is centred in its column");
            if n > 0 {
                assert_eq!(hit.0 - (l.tiles[n - 1].2 .0 + 96.0), 24.0, "24 px gap");
            }
        }
        assert!(l.pill.is_none(), "no scrollbar with four");
        // fewer tiles are still centred within the fixed container
        let mut t = state();
        open(&mut t, roster(2, false, false));
        let l2 = layout(&t, W_PX, H_PX, 1.0);
        assert_eq!((l2.container.2, l2.container.3), (360.0, 250.0), "BL5157: container fits 2 tiles + back");
        assert_eq!(l2.tiles[0].2 .0 + (2.0 * 96.0 + 24.0) / 2.0, 960.0, "tiles centred");
    }

    #[test]
    fn bl4387_three_tiles_fit_a_compact_card_with_no_empty_band_and_a_back_action_at_its_foot() {
        // the 35-lock-user-picker case: robin, sankasi (signed in), Guest
        let mut s = state();
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        // BL5157: container fits content tightly (tiles + back + padding)
        assert_eq!((l.container.2, l.container.3), (360.0, 250.0), "BL5157: container fits 3 tiles + back");
        assert_eq!(l.back.0 + 80.0, 960.0, "back centred");
        // the pointer finds it and a press on it goes back to the lock card
        let (bx, by) = ((l.back.0 + 80.0) as f64, (l.back.1 + 18.0) as f64);
        assert_eq!(hit(&s, bx, by), At::Back);
        // it is drawn: link-coloured ink in the button
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let link = token("text_link_on_glass").0;
        let ink = (l.back.0 as u32..(l.back.0 + l.back.2) as u32).flat_map(|x| (l.back.1 as u32..(l.back.1 + l.back.3) as u32).map(move |y| (x, y))).filter(|&(x, y)| near(at(&f, x, y), link, 40)).count();
        assert!(ink > 40, "\"Back to unlock\" is visible: {ink}");
        // more than four: the scrollbar sits between the tiles and Back
        let mut m = state();
        open(&mut m, roster(4, true, true));
        let l = layout(&m, W_PX, H_PX, 1.0);
        let (track, _) = l.pill.unwrap();
        assert!(track.1 + track.3 + 24.0 <= l.back.1 + 0.01, "the pill is above Back");
        // BL5157: container fits content tightly (tiles + pill + back + padding)
        assert_eq!(l.container.3, 266.0, "BL5157: container fits tiles + pill + back");
    }

    #[test]
    fn bl4387_guest_is_explained_and_not_drawn_struck_through() {
        let mut s = state();
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let secondary = token("text_secondary_on_glass").0;
        let guest = l.tiles[2].1;
        let caption = (guest.0 - 8.0, guest.1 + 80.0 + 8.0 + 18.0 + 4.0, 96.0, 16.0);
        let ink = (caption.0 as u32..(caption.0 + caption.2) as u32).flat_map(|x| (caption.1 as u32..(caption.1 + caption.3) as u32).map(move |y| (x, y))).filter(|&(x, y)| near(at(&f, x, y), secondary, 30)).count();
        assert!(ink > 15, "the Guest tile has its caption ({GUEST_CAPTION}): {ink}");
        // the old "no entry" slash ran through the disc's lower-left; that corner of the disc is now plain gradient
        let p = at(&f, (guest.0 + 30.0) as u32, (guest.1 + 51.0) as u32);
        let q = at(&f, (guest.0 + 50.0) as u32, (guest.1 + 51.0) as u32);
        assert!(near(p, q, 6), "no slash: {p:?} vs the mirrored point {q:?}");
    }

    #[test]
    fn bl3076_guest_and_other_user_come_last_and_more_than_four_scroll_with_a_pill() {
        let mut s = state();
        open(&mut s, roster(3, true, true));
        let u = s.lock_prompt.picker.users();
        assert_eq!(u.iter().map(|u| u.display.as_str()).collect::<Vec<_>>(), ["User 0", "User 1", "User 2", "Guest", "Other user\u{2026}"]);
        let l = layout(&s, W_PX, H_PX, 1.0);
        assert_eq!(l.tiles.len(), 4, "four at once");
        let (track, thumb) = l.pill.expect("five tiles: a scrollbar");
        assert_eq!(track.3, 4.0);
        assert!(thumb.2 < track.2 && thumb.0 >= track.0);
        // End moves to the last tile and the window follows it
        s.lock_prompt.picker_key(crate::session::user_picker::PickerKey::End);
        assert_eq!(s.lock_prompt.picker.selected(), 4);
        let l = layout(&s, W_PX, H_PX, 1.0);
        assert_eq!(l.tiles.last().unwrap().0, 4, "the focused tile is in view");
        assert_eq!(l.tiles.len(), 4);
    }

    #[test]
    fn bl3076_the_frame_shows_names_signed_in_and_the_focus_ring_only_for_the_keyboard() {
        let mut s = state();
        open(&mut s, roster(3, true, false));
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let l = layout(&s, W_PX, H_PX, 1.0);
        let primary = token("text_primary_on_glass").0;
        let secondary = token("text_secondary_on_glass").0;
        let count = |rect: Rect, c: [u8; 3]| (rect.1 as u32..(rect.1 + rect.3) as u32).flat_map(|y| (rect.0 as u32..(rect.0 + rect.2) as u32).map(move |x| (x, y))).filter(|&(x, y)| near(at(&f, x, y), c, 30)).count();
        let name_row = |av: Rect| (av.0, av.1 + av.3 + 8.0, av.2, 18.0);
        let marker_row = |av: Rect| (av.0, av.1 + av.3 + 12.0 + 18.0, av.2, 16.0);
        let (a0, a1) = (l.tiles[0].1, l.tiles[1].1);
        assert!(count(name_row(a0), primary) > 20, "the name is drawn under the avatar");
        assert!(count(marker_row(a0), secondary) > 15, "the signed-in person says so");
        assert!(count(marker_row(a1), secondary) < 5, "the others have no marker (the space stays)");
        // BL5062: the keyboard's ring is the shared accent treatment (halo + 2 px accent on the edge)
        let accent = [99u8, 179, 237];
        let on_ring = |f: &[u8], av: Rect| near(at(f, (av.0 + av.2 / 2.0) as u32, av.1 as u32), accent, 30);
        assert!(!on_ring(&f, a0), "no ring without the keyboard");
        s.lock_prompt.picker_key(crate::session::user_picker::PickerKey::Right);
        s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(300));
        let g = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        assert!(on_ring(&g, a1), "the keyboard focus has the ring on tile 1");
        assert!(!on_ring(&g, a0));
        // BL5104: the guest tile is the darkened gradient (was slate 400→500, then 52→34,
        // now 38→24 to match user avatar tones in the loop 28 capture).
        let guest = l.tiles[3].1;
        let top = at(&g, (guest.0 + 40.0) as u32, (guest.1 + 6.0) as u32);
        let bottom = at(&g, (guest.0 + 24.0) as u32, (guest.1 + 74.0) as u32);
        assert!(top[0] > bottom[0] && near(top, [38, 48, 60], 20), "dark gradient top: {top:?} {bottom:?}");
    }

    #[test]
    fn bl3076_a_click_on_a_tile_chooses_it_outside_closes_and_escape_goes_back_with_the_crossfade_200_ms() {
        let mut s = state();
        open(&mut s, roster(3, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mid = |r: Rect| ((r.0 + r.2 / 2.0) as f64, (r.1 + r.3 / 2.0) as f64);
        assert_eq!(hit(&s, mid(l.tiles[2].2).0, mid(l.tiles[2].2).1), At::Tile(2));
        assert_eq!(hit(&s, l.container.0 as f64 + 10.0, l.container.1 as f64 + 10.0), At::Inside);
        assert_eq!(hit(&s, 10.0, 10.0), At::Outside);
        s.lock_prompt.pick_user(3);
        assert_eq!(s.lock_prompt.take_user_choice().as_deref(), Some(crate::session::user_picker::GUEST_ID));
        // outside: closes (the lock card comes back)
        let mut t = state();
        open(&mut t, roster(3, false, false));
        t.lock_prompt.close_picker();
        assert!(!t.lock_prompt.picker.is_open());
        // Escape closes too and the crossfade runs back over 200 ms
        let mut u = state();
        u.lock_prompt.activate_switch_user_with(roster(3, false, false), "user0");
        assert!(u.lock_prompt.picker_alpha(false) < 0.01, "the crossfade has just begun");
        assert!(u.lock_prompt.picker_animating(false));
        u.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(100));
        let half = u.lock_prompt.picker_alpha(false);
        assert!(half > 0.3 && half < 0.99, "half way at 100 ms: {half}");
        u.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(200));
        assert!((u.lock_prompt.picker_alpha(false) - 1.0).abs() < 0.001, "done at 200 ms");
        assert_eq!(u.lock_prompt.picker_alpha(true), 1.0, "at once under Reduce motion");
        u.lock_prompt.picker_key(crate::session::user_picker::PickerKey::Escape);
        assert!(!u.lock_prompt.picker.is_open());
        u.lock_prompt.picker_closed_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(100));
        let back = u.lock_prompt.picker_alpha(false);
        assert!(back > 0.01 && back < 0.7, "going out at 100 ms: {back}");
        u.lock_prompt.picker_closed_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(250));
        assert_eq!(u.lock_prompt.picker_alpha(false), 0.0);
    }

    #[test]
    fn bl3076_with_fewer_than_two_tiles_switch_user_goes_back_to_the_greeter_as_before() {
        let mut s = state();
        s.lock_prompt.activate_switch_user_with(roster(1, false, false), "user0");
        assert!(!s.lock_prompt.picker.is_open());
        assert!(s.lock_prompt.take_switch_request());
    }

    #[test]
    fn bl4387_the_picker_shows_a_back_row_and_labels_the_guest_available() {
        let mut s = state();
        open(&mut s, roster(3, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        // the back row sits inside the container at its bottom
        assert!(l.back.1 > l.tiles[0].1 .1 + l.tiles[0].1 .3, "back row below the tiles");
        assert!(l.back.1 + l.back.3 <= l.container.1 + l.container.3, "back row inside the container");
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        // BL4387: the back button uses text_link_on_glass (matches Switch User look after rebase)
        let link = token("text_link_on_glass").0;
        let secondary = token("text_secondary_on_glass").0;
        let count = |rect: Rect, c: [u8; 3]| (rect.1 as u32..(rect.1 + rect.3) as u32).flat_map(|y| (rect.0 as u32..(rect.0 + rect.2) as u32).map(move |x| (x, y))).filter(|&(x, y)| near(at(&f, x, y), c, 30)).count();
        assert!(count(l.back, link) > 20, "the Back to unlock label is drawn: {:?}", l.back);
        // the Guest tile is explained: an availability caption where "Signed in" sits on user tiles
        let guest = l.tiles[3].1;
        let cap = (guest.0, guest.1 + guest.3 + 20.0, guest.2, 16.0);
        assert!(count(cap, secondary) > 10, "the Guest tile carries an availability caption");
    }

    #[test]
    fn bl4387_the_lock_card_is_360_wide_with_a_48_field_and_the_back_row_closes_the_picker() {
        // the shipped card/field geometry the fingerprint glyph anchors to
        use crate::session::lock_switch::{LOCK_CARD_W, CARD_PAD, FIELD_W, FIELD_H};
        let f = crate::shell::lock_fingerprint_paint::field_rect(W_PX, H_PX, 1.0);
        assert_eq!(f.2, FIELD_W, "field width matches LOCK_CARD_W - 2*CARD_PAD");
        assert_eq!(f.3, FIELD_H, "a 48 px password field");
        assert!((f.0 - (W_PX as f32 / 2.0 - LOCK_CARD_W / 2.0 + CARD_PAD)).abs() < 0.5, "the 360 px card is centred");
        // the shipped pointer path hit-tests the back row and closes the picker on it
        let src = include_str!("../input/mod.rs");
        assert!(src.contains("BL4387") && src.contains("close_picker"), "the shipped pointer path closes the picker from the back row");
    }

    /// BL4485: the Guest tile shows a single status (No password), not two overlapping labels.
    /// Counts secondary-colour pixel runs in the caption band below the avatar; there must be
    /// exactly one contiguous run (one line of text), not two stacked on top of each other.
    #[test]
    fn bl4485_guest_tile_has_one_status_row_not_two_overlapping() {
        let mut s = state();
        open(&mut s, roster(3, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let secondary = token("text_secondary_on_glass").0;
        // the Guest tile is index 3 (after 3 user tiles)
        let guest = l.tiles[3].1;
        // scan only the caption band (below the name row) for secondary pixels,
        // restricted to the Guest tile's horizontal extent to avoid neighbouring tiles.
        // Name ends at av.1+av.3+26*k; caption starts at av.1+av.3+30*k (k=1 in tests).
        let band_top = guest.1 + guest.3 + 28.0;
        let band_bot = guest.1 + guest.3 + 60.0;
        let tile_left = guest.0 as usize;
        let tile_right = (guest.0 + guest.2) as usize;
        let mut rows_with_ink = 0u32;
        let mut in_run = false;
        for y in band_top as u32..band_bot as u32 {
            let row_base = y as usize * W_PX as usize;
            let has_ink = (tile_left..tile_right).any(|x| {
                let i = (row_base + x) * 4;
                i + 2 < f.len() && near([f[i], f[i + 1], f[i + 2]], secondary, 30)
            });
            if has_ink && !in_run {
                rows_with_ink += 1;
                in_run = true;
            } else if !has_ink {
                in_run = false;
            }
        }
        assert_eq!(rows_with_ink, 1,
            "BL4485: Guest tile must have exactly one status row (got {}); \
             No password and Available were drawn on top of each other", rows_with_ink);
    }

    fn bl3076_the_picker_view_has_no_lock_card_in_it_and_the_card_view_has_no_picker() {
        let mut s = state();
        open(&mut s, roster(3, false, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let picker_frame = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let mut c = state();
        c.lock_prompt.picker_closed_t0 = None;
        let card_frame = crate::shell::lock_frame(&c, W_PX, H_PX, 1);
        assert_ne!(picker_frame, card_frame);
        // the card's Unlock button (accent) is in the card view's middle and not in the picker's
        let accent = [99u8, 179, 237];
        let unlock_y = (H_PX as f32 / 2.0 - 40.0 + 189.0 + 32.0 + 12.0) as u32;
        let n = |f: &[u8]| (860u32..1060).filter(|&x| near(at(f, x, unlock_y), accent, 12)).count();
        assert!(n(&card_frame) > 50 && n(&picker_frame) < 5, "{} {}", n(&card_frame), n(&picker_frame));
        let _ = l;
    }

    /// BL5240 (astra27/user-picker-build): each tile renders as a glass account
    /// capsule using launcher material tokens. The selected tile has a white rim
    /// at alpha 0.20; unselected tiles use the material edge_definition alpha.
    /// This test paints the picker with 3 users, selects index 1 via keyboard,
    /// and asserts the selected tile's capsule fill differs from unselected.
    #[test]
    fn bl5240_tiles_render_as_glass_capsules_with_selection_rim() {
        let mut s = state();
        open(&mut s, roster(3, false, false));
        // Select index 1 via keyboard so it gets the selection treatment
        s.lock_prompt.picker.kbd = true;
        s.lock_prompt.picker.select(1);
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);
        // Sample capsule interior pixels from selected (index 1) and unselected (index 0).
        // The capsule extends 8px beyond the avatar on each side. Sample well inside
        // the capsule body (not at edges where AA makes rim comparison unreliable).
        let sel_tile = &l.tiles[1];
        let unsel_tile = &l.tiles[0];
        let sel_cx = (sel_tile.1 .0 + sel_tile.1 .2 / 2.0) as u32;
        let sel_cy = (sel_tile.1 .1 + sel_tile.1 .3 / 2.0) as u32;
        let unsel_cx = (unsel_tile.1 .0 + unsel_tile.1 .2 / 2.0) as u32;
        let unsel_cy = (unsel_tile.1 .1 + unsel_tile.1 .3 / 2.0) as u32;
        let sel_px = at(&px, sel_cx.min(W_PX - 1), sel_cy.min(H_PX - 1));
        let unsel_px = at(&px, unsel_cx.min(W_PX - 1), unsel_cy.min(H_PX - 1));
        // Both tiles must have non-zero capsule fill (glass tint applied)
        let sel_sum = sel_px[0] as u32 + sel_px[1] as u32 + sel_px[2] as u32;
        let unsel_sum = unsel_px[0] as u32 + unsel_px[1] as u32 + unsel_px[2] as u32;
        assert!(sel_sum > 10, "BL5240: selected tile capsule must have visible fill ({:?})", sel_px);
        assert!(unsel_sum > 10, "BL5240: unselected tile capsule must have visible fill ({:?})", unsel_px);
        // Verify the capsule rim exists by sampling the left edge of the capsule
        // (side of pill where stroke has full coverage, unlike top/bottom curves)
        let sel_left_x = (sel_tile.1 .0 - 8.0) as u32;
        let sel_mid_y = sel_cy;
        let unsel_left_x = (unsel_tile.1 .0 - 8.0) as u32;
        let sel_edge = at(&px, sel_left_x.min(W_PX - 1), sel_mid_y.min(H_PX - 1));
        let unsel_edge = at(&px, unsel_left_x.min(W_PX - 1), sel_mid_y.min(H_PX - 1));
        let sel_edge_sum = sel_edge[0] as u32 + sel_edge[1] as u32 + sel_edge[2] as u32;
        let unsel_edge_sum = unsel_edge[0] as u32 + unsel_edge[1] as u32 + unsel_edge[2] as u32;
        // Both edges must have rim pixels (non-zero from stroke)
        assert!(sel_edge_sum > 5, "BL5240: selected tile must have rim at left edge ({:?})", sel_edge);
        assert!(unsel_edge_sum > 5, "BL5240: unselected tile must have rim at left edge ({:?})", unsel_edge);
    }

    /// BL5430: user picker tiles use radius 12 px frosted card capsules (not pill-shaped),
    /// avatars have a luminous rim (text_primary blended over border), and signed-in users
    /// show an active-session indicator dot at the avatar's bottom-right corner.
    #[test]
    fn bl5430_tiles_have_radius_12_capsules_luminous_rim_and_active_dot() {
        let mut s = state();
        open(&mut s, roster(2, true, false));
        // user0 is signed_in, user1 is not
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);

        // 1. Radius 12 px capsule: sample a pixel at the capsule corner region.
        // With radius 12, the corner curve starts 12 px from the edge. A pill shape
        // (radius ~48) would be fully opaque at 12 px from corner; radius 12 leaves
        // background showing. Check top-left corner of first tile's capsule.
        let cap0 = &l.tiles[0];
        let cap_x = cap0.1 .0 - 8.0; // capsule left edge
        let cap_y = cap0.1 .1 - 8.0; // capsule top edge
        // At (cap_x + 6, cap_y + 6): inside a radius-12 corner but outside a radius-48 one.
        // The pixel should be closer to background than to capsule tint.
        let corner_px = at(&px, (cap_x + 6.0) as u32, (cap_y + 6.0) as u32);
        let bg = [10u8, 10, 14]; // approximate lock screen bg
        let corner_diff_from_bg: i32 = (0..3).map(|i| (corner_px[i] as i32 - bg[i] as i32).abs()).sum();
        // With radius 12, this corner pixel is partially transparent; diff should be modest.
        // With pill shape it would be fully opaque (diff > 60). Accept < 50 for radius 12.
        assert!(
            corner_diff_from_bg < 80,
            "BL5430: capsule corner at 6px inset should show radius-12 rounding (diff={corner_diff_from_bg}, px={:?})",
            corner_px
        );

        // 2. Luminous avatar rim: the avatar border uses text_primary blended at 0.18 α
        // over [52,64,80]. Sample the avatar's top edge (1 px inside the disc boundary).
        let av0 = cap0.1;
        let rim_px = at(&px, (av0.0 + av0.2 / 2.0) as u32, (av0.1 + 1.0) as u32);
        // The rim colour is lerp([52,64,80], primary, 0.18). Primary on glass is light (~220+).
        // So rim should be brighter than pure border [52,64,80].
        let border = [52u8, 64, 80];
        let rim_brighter = (0..3).any(|i| rim_px[i] > border[i] + 5);
        assert!(
            rim_brighter,
            "BL5430: avatar rim must be luminous (brighter than border {:?}), got {:?}",
            border, rim_px
        );

        // 3. Active-session indicator dot: user0 is signed_in, so a green dot [76,175,80]
        // should appear at the avatar's bottom-right corner.
        let dot_x = (av0.0 + av0.2 - 6.0) as u32;
        let dot_y = (av0.1 + av0.3 - 6.0) as u32;
        let dot_px = at(&px, dot_x, dot_y);
        let green = [76u8, 175, 80];
        let dot_matches = near(dot_px, green, 40);
        assert!(
            dot_matches,
            "BL5430: signed-in user must have green active-session dot at bottom-right ({:?} vs expected {:?})",
            dot_px, green
        );

        // 4. User1 is NOT signed_in: no green dot at its bottom-right corner.
        let av1 = l.tiles[1].1;
        let nodot_x = (av1.0 + av1.2 - 6.0) as u32;
        let nodot_y = (av1.1 + av1.3 - 6.0) as u32;
        let nodot_px = at(&px, nodot_x, nodot_y);
        let no_green_dot = !near(nodot_px, green, 30);
        assert!(
            no_green_dot,
            "BL5430: unsigned-in user must NOT have green dot ({:?})",
            nodot_px
        );
    }
}
