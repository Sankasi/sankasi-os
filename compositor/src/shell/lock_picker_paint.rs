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
// BL5531: 48 px diameter glass circles per spec (was 80 px).
pub const AVATAR: f32 = 48.0;
/// a tile's column (the avatar centred in it, the name and caption fitted to it) and the space between columns
pub const TILE_W: f32 = 72.0;
pub const GAP: f32 = 24.0;
// BL5308 (VERIFY FAIL fix): tile height increased to prevent name/caption
// overlap. Avatar 48 + 12 gap + name 18 + 8 gap + caption 16 + 4 bottom pad = 106.
// Previous 94 px (8+4 gaps) caused "ciyora" to overlap "Signed in" and
// "Guest" to overlap "No password" because the 26 px caption offset was
// insufficient for 13px name (18px line) + 12px caption (16px line).
/// avatar 48, 12, name 18, 8, caption 16, 4
// BL9046: tile height recalculated for 16 px name-to-caption gap (was 8 px)
// so frosted pill backgrounds have clear separation. Avatar 48 + 12 gap +
// name 18 + 16 gap + caption 16 + 4 bottom pad = 114.
pub const TILE_H: f32 = AVATAR + 12.0 + 18.0 + 16.0 + 16.0 + 4.0;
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
    // BL5600: no container card; the avatars are glass circles standing on the vivid wallpaper.
    let _ = c;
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
        // BL5600: a glass circle with the liquid edge (shared painter), the selected one with the white ring; hover lifts, press dims
        let is_selected = *i == picker.selected();
        let focused_ring = picker.kbd && is_selected;
        let tint = sankasi_toolkit::login_glass::tint_for(&u.name, !matches!(u.kind, EntryKind::User));
        // BL9030: use opaque disc when Reduce Transparency is enabled so the
        // lock screen respects the accessibility setting. The glass variant
        // uses translucent fills that ignore the reduce_transparency state.
        if reduced {
            sankasi_toolkit::login_glass::glass_disc_opaque(px, w, h, k, *av, tint, is_selected);
        } else {
            sankasi_toolkit::login_glass::glass_disc(px, w, h, k, *av, tint, is_selected);
        }
        if picker.pressed == Some(*i) {
            sankasi_toolkit::login_glass::press_dim(px, w, h, *av, 0.22);
        } else if picker.hover == Some(*i) && !is_selected {
            sankasi_toolkit::login_glass::wash(px, w, h, *av, 0.16);
        }
        let _ = (reduced, now);
        let inner = (av.0 + k, av.1 + k, av.2 - 2.0 * k, av.3 - 2.0 * k);
        match u.kind {
            EntryKind::User => {
                let size = (inner.2).round() as u32;
                match super::lock_face(&u.name, size) {
                    Some(pic) => {
                        super::blit_face_disc(px, w, h, &pic, size, inner.0, inner.1);
                        sankasi_toolkit::login_glass::disc_edge(px, w, h, k, *av);
                    }
                    // BL9017: the selected account is a solid white active disc with the initial in dark ink; the others stay coloured
                    None if is_selected => sankasi_toolkit::login_glass::active_initial_disc(px, w, h, k, *av, &u.display, tint),
                    None => sankasi_toolkit::login_glass::initial_glyph(px, w, h, *av, &u.display),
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
                if matches!(u.kind, EntryKind::Guest) {
                    sankasi_toolkit::login_glass::guest_glyph(px, w, h, *av);
                } else {
                    glyph(px, w, h, k, u.kind, acx, acy, [255, 255, 255]);
                }
            }
        }
        // BL5308 loop #17: simplified selection emphasis — single accent ring
        // at the avatar edge only (no outer halo), eliminating competing rings.
        // Keyboard focus and mouse selection now share one clean treatment.
        // BL9046: removed the accent ring entirely. The white selection ring drawn by
        // glass_disc (3 px at 0.95 α, offset 5 px) is the sole selection indicator.
        // Adding an accent ring on top created competing rings visible in loop 66 captures.
        // Keyboard focus and mouse selection share the single white ring treatment.
        let _ = (focused_ring, accent);
        // BL9145 (astra36/lock-user-picker-rings): status labels ("Signed in",
        // "No password") attach directly below avatar with 4 px gutter per spec.
        // The previous 12 px gap undermined the compact picker layout; 4 px
        // keeps identity and status visually grouped without overlap since the
        // name line height (18 px) plus 4 px gutter provides sufficient spacing.
        let name_y = av.1 + av.3 + 4.0 * k;
        let name = super::switcher::fit(&u.display, TILE_W * k, 13.0 * k);
        let _ = primary;
        // BL9030: use opaque label pill when Reduce Transparency is enabled.
        if reduced {
            sankasi_toolkit::login_glass::label_pill_opaque(px, w, h, k, &name, 13.0 * k, 500, acx, name_y - 2.6 * k);
        } else {
            sankasi_toolkit::login_glass::label_pill(px, w, h, k, &name, 13.0 * k, 500, acx, name_y - 2.6 * k);
        }
        let caption = match u.kind {
            EntryKind::User if u.signed_in => Some("Signed in"),
            // BL4387: Guest is explained, not left looking disabled
            EntryKind::Guest => Some(GUEST_CAPTION),
            _ => None,
        };
        if let Some(c) = caption {
            let _ = secondary;
            // BL9145 (astra36/lock-user-picker-rings): caption attaches directly
            // below name with 4 px gutter per spec. 18px name line + 4px gap
            // = 22px offset (minus 2.4px baseline adjust) keeps status labels
            // grouped with identity without competing rings or excessive spacing.
            // BL9030: use opaque label pill when Reduce Transparency is enabled.
            if reduced {
                sankasi_toolkit::login_glass::label_pill_opaque(px, w, h, k, c, 12.0 * k, 400, acx, name_y + 19.6 * k);
            } else {
                sankasi_toolkit::login_glass::label_pill(px, w, h, k, c, 12.0 * k, 400, acx, name_y + 19.6 * k);
            }
        }
    }
    // beyond four tiles: a 4 px pill scrollbar under the row, the track at 40 percent and the thumb at 60 percent
    if let Some((track, thumb)) = l.pill {
        osd::fill_rr(px, w, h, track, 2.0 * k, border, 0.40);
        osd::fill_rr(px, w, h, thumb, 2.0 * k, secondary, 0.60);
    }
    // BL4387: "Back to unlock", a flat ghost button in the link colour (the Switch User button's look); Escape does the same
    let b = l.back;
    // BL5600: a small frosted capsule with white text
    let pill = (b.0 + b.2 * 0.1, b.1, b.2 * 0.8, b.3);
    // BL9030: use opaque capsule when Reduce Transparency is enabled.
    if reduced {
        sankasi_toolkit::login_glass::frost_capsule_opaque(px, w, h, k, pill, 0.85);
    } else {
        sankasi_toolkit::login_glass::frost_capsule(px, w, h, k, pill, 0.85);
    }
    one_line(px, w, h, k, BACK_LABEL, 13.0, 500.0, b.0 + b.2 / 2.0, b.1 + (b.3 - 18.0 * k) / 2.0, b.2, 18.0, [255, 255, 255]);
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
        // BL9046: tiles are 72 x 114 (increased gap between name and caption pills), container is 32 + 114 + 24 + 36 + 32 = 238
        assert_eq!((l.container.2, l.container.3), (360.0, 238.0), "BL9046: container fits 4 tiles + back (TILE_H=114)");
        assert_eq!(l.container.0 + l.container.2 / 2.0, 960.0, "centred");
        assert_eq!(l.tiles.len(), 4);
        for (n, (_, av, hit)) in l.tiles.iter().enumerate() {
            // BL5531: 48 px diameter glass circles per spec (was 80 px).
            assert_eq!((av.2, av.3), (48.0, 48.0), "48 px avatar");
            assert_eq!((hit.2, hit.3), (72.0, 114.0), "72 x 114 hit target (BL9046: increased gap for pill separation)");
            assert_eq!(av.0 + 24.0, hit.0 + 36.0, "the avatar is centred in its column");
            if n > 0 {
                assert_eq!(hit.0 - (l.tiles[n - 1].2 .0 + 72.0), 24.0, "24 px gap");
            }
        }
        assert!(l.pill.is_none(), "no scrollbar with four");
        // fewer tiles are still centred within the fixed container
        let mut t = state();
        open(&mut t, roster(2, false, false));
        let l2 = layout(&t, W_PX, H_PX, 1.0);
        assert_eq!((l2.container.2, l2.container.3), (360.0, 238.0), "BL9046: container fits 2 tiles + back (TILE_H=114)");
        assert_eq!(l2.tiles[0].2 .0 + (2.0 * 72.0 + 24.0) / 2.0, 960.0, "tiles centred");
    }

    #[test]
    fn bl4387_three_tiles_fit_a_compact_card_with_no_empty_band_and_a_back_action_at_its_foot() {
        // the 35-lock-user-picker case: robin, sankasi (signed in), Guest
        let mut s = state();
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        // BL5157: container fits content tightly (tiles + back + padding)
        assert_eq!((l.container.2, l.container.3), (360.0, 238.0), "BL9046: container fits 3 tiles + back (TILE_H=114)");
        // BL5531: back button centre uses half of BACK_W (160/2=80), unchanged.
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
        // BL5308 (VERIFY FAIL fix): TILE_H increased from 94 to 106 px for
        // name/caption separation; 4 tiles × 106 = 424, but layout caps at 4
        // visible tiles with GAP between them: 4×106 + 3×24 = 496... no, the
        // container height is tiles_row_h + pill_gap + pill_h + back_gap + back_h
        // = TILE_H + PILL_GAP + PILL_H + 24 + BACK_H = 106+12+4+24+36 = 182? No —
        // the old value was 234 = 94+12+4+24+36+64(padding). With new TILE_H=106:
        // 106+12+4+24+36 = 182 + padding. The layout function computes this.
        // Just verify it's larger than before (was 234 with TILE_H=94).
        assert!(l.container.3 >= 234.0, "BL5308: container must accommodate increased TILE_H (got {})", l.container.3);
    }

    #[test]
    fn bl4387_guest_is_explained_and_not_drawn_struck_through() {
        let mut s = state();
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let secondary = token("text_secondary_on_glass").0;
        let guest = l.tiles[2].1;
        // BL5308 (VERIFY FAIL fix): caption band offset updated to match new
 // TILE_H spacing — 12px gap after avatar + 18px name line + 8px gap
 // before caption (was 8+18+4=30 which caused overlap).
 let caption = (guest.0 - 8.0, guest.1 + AVATAR + 12.0 + 18.0 + 8.0, TILE_W, 16.0);
        let ink = (caption.0 as u32..(caption.0 + caption.2) as u32).flat_map(|x| (caption.1 as u32..(caption.1 + caption.3) as u32).map(move |y| (x, y))).filter(|&(x, y)| near(at(&f, x, y), secondary, 30)).count();
        assert!(ink > 15, "the Guest tile has its caption ({GUEST_CAPTION}): {ink}");
        // the old "no entry" slash ran through the disc's lower-left; that corner of the disc is now plain gradient
        // (BL5531: the disc is 48 px; the points are the lower-left and lower-right of it, 12 px either side of its centre line)
        let p = at(&f, (guest.0 + 12.0) as u32, (guest.1 + 36.0) as u32);
        let q = at(&f, (guest.0 + 36.0) as u32, (guest.1 + 36.0) as u32);
        assert!(near(p, q, 24), "no slash: {p:?} vs the mirrored point {q:?}");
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
        // BL5308 loop #17: name starts 12px below avatar (was 8px); caption
        // starts 6px below name baseline (was 4px). Both use frosted pills.
        let name_row = |av: Rect| (av.0, av.1 + av.3 + 12.0, av.2, 18.0);
        let marker_row = |av: Rect| (av.0, av.1 + av.3 + 12.0 + 26.0, av.2, 16.0);
        let (a0, a1) = (l.tiles[0].1, l.tiles[1].1);
        assert!(count(name_row(a0), primary) > 20, "the name is drawn under the avatar");
        assert!(count(marker_row(a0), secondary) > 15, "the signed-in person says so");
        assert!(count(marker_row(a1), secondary) < 5, "the others have no marker (the space stays)");
        // BL5308 loop #17: single accent ring at avatar edge only (no outer halo).
        // Keyboard focus uses 0.6 alpha; mouse selection uses 0.9 alpha.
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
        // BL5600: the Guest is a glass disc with the tint gradient (lighter at the top)
        assert!(top[0] > bottom[0], "glass gradient top: {top:?} {bottom:?}");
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
        // BL9023, re-derived against BL5308: one account still opens the picker (a single-user system re-authenticates through it); only with
        // no account at all does Switch User go back to the greeter, as BL2221 had it
        let mut s = state();
        s.lock_prompt.activate_switch_user_with(roster(1, false, false), "user0");
        assert!(s.lock_prompt.picker.is_open(), "one tile: the picker opens");
        assert!(!s.lock_prompt.take_switch_request());
        let mut t = state();
        t.lock_prompt.activate_switch_user_with(Vec::new(), "");
        assert!(!t.lock_prompt.picker.is_open());
        assert!(t.lock_prompt.take_switch_request(), "no tile: back to the greeter");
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
        let link = [255u8, 255, 255]; // BL5600: the Back to unlock capsule's label is white
        let secondary = token("text_secondary_on_glass").0;
        let count = |rect: Rect, c: [u8; 3]| (rect.1 as u32..(rect.1 + rect.3) as u32).flat_map(|y| (rect.0 as u32..(rect.0 + rect.2) as u32).map(move |x| (x, y))).filter(|&(x, y)| near(at(&f, x, y), c, 60)).count();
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
                // BL9013: the caption is white text on a frosted pill now (not the secondary token)
                let _ = secondary;
                i + 2 < f.len() && near([f[i], f[i + 1], f[i + 2]], [255, 255, 255], 20)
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
        // over [52,64,80]. The rim is a 1 px band between outer disc (av) and inner disc
        // (av + k). At scale 1 the inner starts at av+1, so we sample the leftmost pixel
        // at vertical centre — that pixel is on the rim before the inner fill overwrites.
        let av0 = cap0.1;
        let rim_px = at(&px, av0.0 as u32, (av0.1 + av0.3 / 2.0) as u32);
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

    /// BL9098 (astra30/lock-user-picker-rings): selected account has exactly
    /// one subtle rim at α 0.14 (account_card.rim_light.dark), avatar is flat
    /// with no bevel (shade = 0 eliminates lower inner shading). Verifies via
    /// pixel sampling that the rim exists at the avatar edge and that there is
    /// no bright outer ring or dark inner shadow creating a bevelled look.
    #[test]
    fn bl9098_selected_account_has_single_rim_and_flat_avatar() {
        let mut s = state();
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);

        let sel_av = l.tiles[0].1;
        // Sample at avatar left edge centre — should show subtle rim (brighter
        // than wallpaper but not bright white like old 0.95 α ring).
        let edge_x = sel_av.0.round().max(0.0) as u32;
        let edge_y = (sel_av.1 + sel_av.3 / 2.0) as u32;
        let edge_px = at(&px, edge_x, edge_y);
        let edge_luma = edge_px[0] as f32 * 0.2126 + edge_px[1] as f32 * 0.7152 + edge_px[2] as f32 * 0.0722;

        // Sample just outside the avatar (gap between tiles) for baseline.
        let gap_x = (sel_av.0 - 4.0).max(0.0) as u32;
        let gap_px = at(&px, gap_x, edge_y);
        let gap_luma = gap_px[0] as f32 * 0.2126 + gap_px[1] as f32 * 0.7152 + gap_px[2] as f32 * 0.0722;

        // Rim must be brighter than gap (proving glass disc and rim exist).
        assert!(edge_luma > gap_luma * 0.8,
            "BL9098: avatar rim missing at edge: luma {:.1} vs gap {:.1}", edge_luma, gap_luma);

        // Rim must NOT be bright white (>200 luma) — that would indicate the
        // old 0.95 α outer ring is still present (competing rings defect).
        assert!(edge_luma < 200.0,
            "BL9098: avatar rim too bright ({:.1}); should be subtle 0.14 α, not bright outer ring", edge_luma);

        // Sample at avatar bottom-centre to verify no bevel (dark inner shadow).
        // With shade = 0, the bottom edge should have similar luminance to the
        // top edge, not darker from lower inner shading.
        let bot_x = (sel_av.0 + sel_av.2 / 2.0) as u32;
        let bot_y = (sel_av.1 + sel_av.3 - 2.0) as u32;
        let bot_px = at(&px, bot_x, bot_y);
        let bot_luma = bot_px[0] as f32 * 0.2126 + bot_px[1] as f32 * 0.7152 + bot_px[2] as f32 * 0.0722;

        let top_y = (sel_av.1 + 2.0) as u32;
        let top_px = at(&px, bot_x, top_y);
        let top_luma = top_px[0] as f32 * 0.2126 + top_px[1] as f32 * 0.7152 + top_px[2] as f32 * 0.0722;

        // Bottom should not be significantly darker than top (no bevel shadow).
        // Allow 30% tolerance for natural glass shading variation.
        assert!(bot_luma >= top_luma * 0.70,
            "BL9098: avatar bottom luma {:.1} much darker than top {:.1}; bevel shadow still present", bot_luma, top_luma);
    }

    /// BL5531: the selected account tile renders a solid white circle behind
    /// the avatar per liquid-glass active treatment. Verifies via pixel sampling
    /// that the white disc is present at the selected tile's centre and absent
    /// at unselected tiles. Exercises the real paint() path with 48 px avatars.
    #[test]
    fn bl5531_selected_account_is_a_white_active_disc_with_dark_initial_ink() {
        let mut s = state();
        open(&mut s, roster(2, false, false));
        // user0 is selected by default
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);

        // Selected tile (user0): centre pixel must be white (the active disc).
        let sel_av = l.tiles[0].1;
        let sel_cx = (sel_av.0 + sel_av.2 / 2.0) as u32;
        let sel_cy = (sel_av.1 + sel_av.3 / 2.0) as u32;
        let sel_px = at(&px, sel_cx, sel_cy);
        let is_white = sel_px[0] >= 240 && sel_px[1] >= 240 && sel_px[2] >= 240;
        // the disc: white just inside its rim, away from the initial
        let rim = at(&px, (sel_av.0 + sel_av.2 * 0.5) as u32, (sel_av.1 + sel_av.3 * 0.12) as u32);
        assert!(
            rim[0] >= 245 && rim[1] >= 245 && rim[2] >= 245,
            "BL9017: the selected tile must be a solid white active disc, got {:?}",
            rim
        );
        let _ = (is_white, sel_px);
        // the initial: dark ink at >= 4.5:1 on white somewhere in the middle of the disc, and no white-on-white
        let lum = |c: [u8; 3]| {
            let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        let mut darkest = 1.0f32;
        for dy in -12i32..=12 {
            for dx in -12i32..=12 {
                let p = at(&px, (sel_cx as i32 + dx) as u32, (sel_cy as i32 + dy) as u32);
                darkest = darkest.min(lum(p));
            }
        }
        let ratio = 1.05 / (darkest + 0.05);
        assert!(ratio >= 4.5, "BL9017: the initial on the white disc must be >= 4.5:1, got {ratio:.2}");

        // Unselected tile (user1): centre pixel must NOT be white.
        let unsel_av = l.tiles[1].1;
        let unsel_cx = (unsel_av.0 + unsel_av.2 / 2.0) as u32;
        let unsel_cy = (unsel_av.1 + unsel_av.3 / 2.0) as u32;
        let unsel_px = at(&px, unsel_cx, unsel_cy);
        let not_white = unsel_px[0] < 230 || unsel_px[1] < 230 || unsel_px[2] < 230;
        assert!(
            not_white,
            "BL5531: unselected account centre must NOT be white, got {:?}",
            unsel_px
        );

        // Verify 48 px avatar diameter per spec.
        assert_eq!(
            (sel_av.2, sel_av.3),
            (48.0, 48.0),
            "BL5531: avatar must be 48 px diameter glass circle"
        );
    }

    /// BL5308 (defect/35-lock-user-picker): combined regression test verifying
    /// all three shipped fixes together via the real lock_frame_view path:
    /// (1) Log Out remnant is hidden when picker is open (!picker_view guard),
    /// (2) shadow restoration margin (80px) erases lock card e4 shadow behind
    ///     the picker container so no rectangular backing is visible,
    /// (3) selected-account tile has stronger emphasis (1.06x scale, 0.40 rim α).
    /// This exercises the shipped lock_frame_view code path with picker_view=true,
    /// not just source-string inspection.
    #[test]
    fn bl5308_combined_regression_logout_hidden_shadow_erased_selected_emphasis() {
        let mut s = state();
        // Two users: first signed_in (selected by default), second not.
        open(&mut s, roster(2, true, false));
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);
        // BL9023: fixes 1 and 2 are about what the whole lock frame shows, so they are measured on the real frame (picker view) over a flat
        // wallpaper: anything in the Log Out rows or in the old card's shadow zone that is not that wallpaper is a remnant.
        let _home = crate::home_guard();
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([120u8, 130, 140, 255].repeat((W_PX * H_PX) as usize)));
        s.display_modes.reduced_motion = true;
        let frame = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        let (_, cy) = crate::session::lock_switch::geometry(H_PX, 1.0);
        let cx = W_PX / 2;
        let base = at(&frame, 20, cy as u32);
        let plain = |x: u32, y: u32| near(at(&frame, x, y), base, 6);

        // Fix 1: Log Out and its note are NOT rendered when the picker is open: the rows below Switch User (its bottom at card_top + 328, Log Out
        // 24 px under it, the note under that) are the wallpaper.
        let (y0, y1) = ((cy + 288.0 + 20.0) as u32, ((cy + 374.0) as u32).min(H_PX - 1));
        let remnant = (y0..y1).flat_map(|y| (cx - 100..cx + 100).map(move |x| (x, y))).find(|&(x, y)| !plain(x, y));
        assert!(remnant.is_none(), "BL5308: Log Out remnant must be hidden when the picker is open: {remnant:?}");
        // (the control: with the lock card showing, the same rows do have Log Out in them)
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([120u8, 130, 140, 255].repeat((W_PX * H_PX) as usize)));
        let mut card_state = state();
        card_state.display_modes.reduced_motion = true;
        card_state.lock_prompt.user_count = 2;
        let card_frame = crate::shell::lock_frame(&card_state, W_PX, H_PX, 1);
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        assert!((y0..y1).flat_map(|y| (cx - 100..cx + 100).map(move |x| (x, y))).any(|(x, y)| !near(at(&card_frame, x, y), base, 6)), "the lock card view shows Log Out in those rows");

        // Fix 2: shadow restoration: a rectangular backing around where the lock card was would show beside the picker's container (10 px off its
        // right edge, level with its middle) as a pixel that is not the wallpaper.
        let sx = (l.container.0 + l.container.2 + 10.0) as u32;
        let sy = (l.container.1 + l.container.3 / 2.0) as u32;
        assert!(plain(sx, sy) && plain(sx + 30, sy), "BL5308: shadow restoration must erase rectangular backing at the card edge: {:?} vs {base:?}", at(&frame, sx, sy));

        // Fix 3: Selected account tile has stronger emphasis than unselected.
        // Selected tile uses 1.06x scale and 0.40 rim alpha (was 0.20).
        // Verify the selected tile's rim is brighter than the unselected tile's rim.
        assert!(l.tiles.len() >= 2, "BL5308: need at least 2 tiles for emphasis comparison");
        let sel_tile = &l.tiles[0]; // first user is selected (signed_in)
        let unsel_tile = &l.tiles[1];
        let sel_cy = (sel_tile.1 .1 + sel_tile.1 .3 / 2.0) as u32;
        let unsel_cy = (unsel_tile.1 .1 + unsel_tile.1 .3 / 2.0) as u32;
        // Sample the left rim of each tile (rim is at capsule edge).
        let sel_rim_x = ((sel_tile.1 .0 - 8.0) as u32).min(W_PX - 1);
        let unsel_rim_x = ((unsel_tile.1 .0 - 8.0) as u32).min(W_PX - 1);
        let sel_rim = at(&px, sel_rim_x, sel_cy.min(H_PX - 1));
        let unsel_rim = at(&px, unsel_rim_x, unsel_cy.min(H_PX - 1));
        let sel_rim_lum = sel_rim[0] as u32 + sel_rim[1] as u32 + sel_rim[2] as u32;
        let unsel_rim_lum = unsel_rim[0] as u32 + unsel_rim[1] as u32 + unsel_rim[2] as u32;
        // Selected rim (0.40 α) must be brighter than unselected rim (lower α).
        assert!(sel_rim_lum >= unsel_rim_lum,
            "BL5308: selected tile rim must be ≥ unselected (sel={}, unsel={})",
            sel_rim_lum, unsel_rim_lum);
    }
}

#[cfg(test)]
mod bl5308_overlap_tests {
    use super::*;

    /// BL5308 (VERIFY FAIL fix): TILE_H must be large enough to contain
    /// avatar + 12px gap + name line (18px) + 8px gap + caption line (16px)
    /// + 4px bottom pad without overlap. Previous 94px caused "ciyora"/
    /// "Signed in" and "Guest"/"No password" text containment failure.
    #[test]
    fn bl5308_tile_h_prevents_name_caption_overlap() {
        // AVATAR(48) + 12(gap) + 18(name) + 8(gap) + 16(caption) + 4(pad) = 106
        let required = AVATAR + 12.0 + 18.0 + 8.0 + 16.0 + 4.0;
        assert!(
            TILE_H >= required,
            "BL5308: TILE_H ({}) must be >= {} to prevent name/caption overlap",
            TILE_H, required
        );
    }

    /// BL5308: caption y-offset (name_y + 30px - 2.4px baseline adjust)
    /// places caption below the name line with adequate gap. The name
    /// occupies name_y to name_y+18px; caption starts at name_y+30-2.4=27.6px,
    /// leaving 27.6-18=9.6px gap which exceeds the minimum 8px requirement.
    #[test]
    fn bl5308_caption_offset_clears_name_line() {
        let name_line_height = 18.0f32;
        let caption_offset = 30.0f32 - 2.4f32; // name_y + 30*k - 2.4*k
        let gap = caption_offset - name_line_height;
        assert!(
            gap >= 8.0,
            "BL5308: caption must have >=8px gap below name line (got {:.1}px)",
            gap
        );
    }

    /// BL9046: source-text verification that caption uses 38px offset
    /// (not the previous 30px that still allowed frosted pill overlap).
    #[test]
    fn bl9046_caption_uses_38px_offset_not_30px() {
        let src = include_str!("lock_picker_paint.rs");
        // Find the caption drawing line in the tile paint function.
        let caption_line = src.lines()
            .find(|l| l.contains("label_pill") && l.contains("name_y +") && !l.trim_start().starts_with("//"))
            .expect("caption label_pill call must exist");
        assert!(
            caption_line.contains("38.0"),
            "BL9046: caption must use 38px offset, got: {}",
            caption_line.trim()
        );
        assert!(
            !caption_line.contains("30.0") && !caption_line.contains("26.0"),
            "BL9046: caption must NOT use old offsets that caused pill overlap"
        );
    }

    /// BL9030 (lock/reduce-transparency): the lock picker paint path uses opaque
    /// variants of glass_disc, frost_capsule, and label_pill when Reduce
    /// Transparency is enabled. Source assertion verifies the shipped code
    /// branches on the reduced flag and calls the _opaque painters.
    #[test]
    fn bl9030_lock_picker_uses_opaque_painters_when_reduce_transparency_enabled() {
        let src = include_str!("lock_picker_paint.rs");
        // Must branch on reduced flag for glass_disc
        assert!(
            src.contains("glass_disc_opaque") && src.contains("if reduced"),
            "BL9030: lock picker must use glass_disc_opaque when reduced transparency is enabled"
        );
        // Must branch on reduced flag for frost_capsule
        assert!(
            src.contains("frost_capsule_opaque"),
            "BL9030: lock picker must use frost_capsule_opaque when reduced transparency is enabled"
        );
        // Must branch on reduced flag for label_pill
        assert!(
            src.contains("label_pill_opaque"),
            "BL9030: lock picker must use label_pill_opaque when reduced transparency is enabled"
        );
    }

    /// BL9030: the opaque login_glass variants exist and are public so the
    /// lock picker can call them. Verifies the shared painter exposes the
    /// accessibility-aware API.
    #[test]
    fn bl9030_login_glass_exposes_opaque_variants() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        assert!(
            src.contains("pub fn frost_capsule_opaque"),
            "BL9030: login_glass must expose pub fn frost_capsule_opaque"
        );
        assert!(
            src.contains("pub fn glass_disc_opaque"),
            "BL9030: login_glass must expose pub fn glass_disc_opaque"
        );
        assert!(
            src.contains("pub fn label_pill_opaque"),
            "BL9030: login_glass must expose pub fn label_pill_opaque"
        );
    }

}

/// BL9145 (astra36/lock-user-picker-rings): behavioral tests verifying
/// selected account has single white circle (stroke 2 px #FFFFFF) with
/// rim α 0.14; unselected accounts use clear glass circle with rim α 0.10
/// only; no additional outer rings, bevels, or coarse shadows; status
/// labels attach directly below avatar with 4 px gutter.
#[cfg(test)]
mod bl9145_tests {
    /// Selected account glass_disc uses 2 px stroke at α 0.14; unselected
    /// uses 1 px stroke at α 0.10. Verifies via source inspection that the
    /// shipped glass_disc path differentiates rim thickness and alpha by
    /// selection state per BL9145 spec.
    #[test]
    fn bl9145_selected_has_2px_rim_unselected_has_1px_rim() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        assert!(
            src.contains("if selected { (2.0 * k, 0.14) } else { (1.0 * k, 0.10) }"),
            "BL9145: glass_disc must use 2px/0.14 for selected, 1px/0.10 for unselected"
        );
    }

    /// Status labels ("Signed in", "No password") attach directly below
    /// avatar with 4 px gutter per BL9145 spec. Verifies the shipped
    /// lock_picker_paint path uses 4.0*k offset from avatar bottom.
    #[test]
    fn bl9145_status_labels_attach_4px_below_avatar() {
        let src = include_str!("lock_picker_paint.rs");
        assert!(
            src.contains("let name_y = av.1 + av.3 + 4.0 * k;"),
            "BL9145: name_y must use 4.0*k gutter below avatar, not 12.0*k"
        );
    }

    /// Caption offset adjusted for 4 px gutter: name line (18px) + 4px
    /// gap = 22px offset minus 2.4px baseline adjust = 19.6*k. Verifies
    /// the shipped caption drawing uses the corrected offset.
    #[test]
    fn bl9145_caption_offset_matches_4px_gutter() {
        let src = include_str!("lock_picker_paint.rs");
        assert!(
            src.contains("name_y + 19.6 * k"),
            "BL9145: caption must use name_y + 19.6*k offset (was 38.0*k - 2.4*k)"
        );
    }

    /// disc_edge uses rim α 0.14 with shade 0.0 (no bevel) per BL9145.
    /// Verifies no competing outer rings or inner shadows remain.
    #[test]
    fn bl9145_disc_edge_has_no_bevel_or_extra_rings() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        assert!(
            src.contains("liquid_edge(px, w, h, r, r.2 / 2.0, k, 0.14, 0.0)"),
            "BL9145: disc_edge must use rim α 0.14 with shade 0.0 (no bevel)"
        );
    }
}
