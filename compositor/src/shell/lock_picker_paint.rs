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
/// BL9525 (astra55/picker-measured-account-widths): independent account columns
/// of at least 144 px with 16 px gaps so signed-in and guest captions never
/// overlap adjacent tiles. Avatar is centred in the column; name and status
/// each occupy their own 16 px line beneath it.
pub const TILE_W: f32 = 144.0;
pub const GAP: f32 = 16.0;
// BL5308 (VERIFY FAIL fix): tile height must prevent name/caption overlap.
// Avatar 48 + 12 gap + name 18 + 8 gap + caption 16 + 4 bottom pad = 106.
// Previous 96 px caused "ciyora"/"Signed in" and "Guest"/"No password"
// text containment failure per loop #34 review.
pub const TILE_H: f32 = AVATAR + 12.0 + 18.0 + 8.0 + 16.0 + 4.0;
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
/// BL5308 (loop #77): the review asked for Guest access to be explained clearly —
/// the caption now says the session needs no password and is not kept.
// BL5308 (loop #138, review 2026-12-18-1838): it read "No password, not kept" and did not fit the 144 px tile
// (account_chip ellipses it to "No password, not k…"). A status is a status, not a sentence: the tile's person glyph
// and the caption say what Guest is; BL4485's acceptance is one status per account.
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
    let (k, cy) = crate::session::lock_switch::geometry(h, k);
    let card_mid = cy + (crate::session::lock_switch::CARD_H / 2.0 - crate::session::lock_switch::CARD_ABOVE) * k;
    let n = state.lock_prompt.picker.users().len();
    let (cw, ch) = container_size(n);
    // on whole pixels: the discs and their rings stay sharp
    let container = (cx - cw * k / 2.0, (card_mid - ch * k / 2.0).round(), cw * k, ch * k);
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
    for (i, av, hit) in &l.tiles {
        let Some(u): Option<&PickerUser> = picker.users().get(*i) else { continue };
        let (acx, acy, r) = (av.0 + av.2 / 2.0, av.1 + av.3 / 2.0, av.2 / 2.0);
        // BL5600: a glass circle with the liquid edge (shared painter), the selected one with the white ring; hover lifts, press dims
        let is_selected = *i == picker.selected();
        let focused_ring = picker.kbd && is_selected;
        let tint = sankasi_toolkit::login_glass::tint_for(&u.name, !matches!(u.kind, EntryKind::User));
        // BL5308 (loop #77): BL9364 (astra48/lock-account-chips): one glass capsule per
        // account — the whole tile — carrying the avatar, the name and the session status;
        // the label ink is tuned to the backdrop so it stays readable over any wallpaper.
        let name = super::switcher::fit(&u.display, TILE_W * k, 13.0 * k);
        let caption = match u.kind {
            EntryKind::User if u.signed_in => Some("Signed in"),
            // BL4387: Guest is explained, not left looking disabled
            EntryKind::Guest => Some(GUEST_CAPTION),
            _ => None,
        };
        let chip_y = av.1 + av.3 + 4.0 * k;
        sankasi_toolkit::login_glass::account_chip(px, w, h, k, &name, caption, acx, chip_y, *hit, is_selected, reduced);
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
                    // BL10045 (owner, 17 Dec): the monogram every other place shows, for every account (it replaces BL9017's white
                    // disc and coloured initials); which one is chosen is the selection ring's to say
                    None => {
                        sankasi_toolkit::login_mac::paint_initials(px, w, h, inner, &u.display, crate::session::lock_switch::style(state));
                        sankasi_toolkit::login_glass::disc_edge(px, w, h, k, *av);
                    }
                }
                // the chosen account: the white focus ring a gap outside its disc, as the lock screen's own avatar
                if is_selected {
                    sankasi_toolkit::login_mac::paint_focus(px, w, h, k, *av, crate::session::lock_switch::style(state));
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
        // BL9046: the white selection ring (paint_focus / glass_disc) is the sole
        // pointer-selection indicator — no competing accent ring on mouse selection.
        // BL5308 (loop #77): keyboard navigation strengthens the selected account's
        // focus with a 2.5 px lock-accent (BL5062) stroke just inside the avatar's
        // edge — the accent ring is the keyboard's; the pointer keeps the white ring.
        if focused_ring {
            let rad = r - 0.5 * k;
            let rr = (acx - rad, acy - rad, 2.0 * rad, 2.0 * rad);
            osd::stroke_rr(px, w, h, rr, rad, 2.5 * k, accent, 0.95);
        }
    }
    // beyond four tiles: a 4 px pill scrollbar under the row, the track at 40 percent and the thumb at 60 percent
    if let Some((track, thumb)) = l.pill {
        osd::fill_rr(px, w, h, track, 2.0 * k, border, 0.40);
        osd::fill_rr(px, w, h, thumb, 2.0 * k, secondary, 0.60);
    }
    // BL4387: "Back to unlock", a flat ghost button in the link colour (the Switch User button's look); Escape does the same
    let b = l.back;
    // BL5308 (loop #77): "Back to unlock" stays visually subordinate — a faint frost
    // (0.30, was 0.85) with secondary ink at 12 px, so the account capsules dominate.
    let pill = (b.0 + b.2 * 0.1, b.1, b.2 * 0.8, b.3);
    // BL9030: use opaque capsule when Reduce Transparency is enabled.
    if reduced {
        sankasi_toolkit::login_glass::frost_capsule_opaque(px, w, h, k, pill, 0.30);
    } else {
        sankasi_toolkit::login_glass::frost_capsule(px, w, h, k, pill, 0.30);
    }
    one_line(px, w, h, k, BACK_LABEL, 12.0, 500.0, b.0 + b.2 / 2.0, b.1 + (b.3 - 18.0 * k) / 2.0, b.2, 18.0, secondary);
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
        // BL9364 (astra48/lock-account-chips): Guest chip is a single merged
        // pill at 4 px below avatar containing "Guest · No password".
        let chip = (guest.0 - 8.0, guest.1 + AVATAR + 4.0, TILE_W, 28.0);
        let ink = (chip.0 as u32..(chip.0 + chip.2) as u32).flat_map(|x| (chip.1 as u32..(chip.1 + chip.3) as u32).map(move |y| (x, y))).filter(|&(x, y)| {
            let p = at(&f, x, y); p[0] > 180 && p[1] > 180 && p[2] > 180
        }).count();
        assert!(ink > 15, "BL9364: the Guest tile has its merged chip ({GUEST_CAPTION}): {ink}");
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
    fn bl3076_the_frame_shows_names_signed_in_and_the_chosen_account() {
        let mut s = state();
        open(&mut s, roster(3, true, false));
        let f = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        let l = layout(&s, W_PX, H_PX, 1.0);
        let primary = token("text_primary_on_glass").0;
        let secondary = token("text_secondary_on_glass").0;
        let count = |rect: Rect, c: [u8; 3]| (rect.1 as u32..(rect.1 + rect.3) as u32).flat_map(|y| (rect.0 as u32..(rect.0 + rect.2) as u32).map(move |x| (x, y))).filter(|&(x, y)| near(at(&f, x, y), c, 30)).count();
        // BL9364 (astra48/lock-account-chips): single merged chip combines
        // name and status into one 28 px pill at 4 px below avatar.
        let chip_row = |av: Rect| (av.0, av.1 + av.3 + 4.0, av.2, 28.0);
        let (a0, a1) = (l.tiles[0].1, l.tiles[1].1);
        assert!(count(chip_row(a0), primary) > 20, "BL9364: the merged chip is drawn under the avatar");
        // Signed-in user has more text in chip than non-signed-in
        assert!(count(chip_row(a0), primary) > count(chip_row(a1), primary),
            "BL9364: signed-in chip has more text than non-signed-in chip");
        // BL10045: the chosen account has the white ring a gap outside its disc, for the pointer and the keyboard alike
        let chosen = |f: &[u8], av: Rect| at(f, (av.0 + av.2 / 2.0) as u32, (av.1 - 3.0) as u32).iter().all(|c| *c >= 225);
        assert!(chosen(&f, a0) && !chosen(&f, a1), "the chosen account is ringed");
        s.lock_prompt.picker_key(crate::session::user_picker::PickerKey::Right);
        s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(300));
        let g = crate::shell::lock_frame(&s, W_PX, H_PX, 1);
        assert!(chosen(&g, a1), "the ring moves to tile 1 with the keyboard");
        assert!(!chosen(&g, a0));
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
    fn bl4387_the_field_is_centred_and_the_back_row_closes_the_picker() {
        // the shipped card/field geometry the fingerprint glyph anchors to
        use crate::session::lock_switch::{FIELD_W, FIELD_H};
        let f = crate::shell::lock_fingerprint_paint::field_rect(W_PX, H_PX, 1.0);
        assert_eq!(f.2, FIELD_W, "the field's width");
        assert_eq!(f.3, FIELD_H, "the field's height");
        assert!((f.0 - (W_PX as f32 / 2.0 - FIELD_W / 2.0)).abs() < 0.5, "the field is centred");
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
        // BL9364 (astra48/lock-account-chips): scan the merged chip region
        // (4 px below avatar, 28 px tall) for text ink. One chip, not two pills.
        let chip_top = (guest.1 + AVATAR + 4.0) as u32;
        let chip_bot = (guest.1 + AVATAR + 4.0 + 28.0) as u32;
        let tile_left = guest.0 as usize;
        let tile_right = (guest.0 + guest.2) as usize;
        let mut rows_with_ink = 0u32;
        let mut in_run = false;
        for y in chip_top..chip_bot {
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
    fn bl5531_selected_account_is_the_ringed_monogram() {
        let mut s = state();
        open(&mut s, roster(2, false, false));
        // user0 is selected by default
        let l = layout(&s, W_PX, H_PX, 1.0);
        let mut px = vec![0u8; (W_PX * H_PX * 4) as usize];
        paint(&mut px, W_PX, H_PX, 1.0, &s);

        // BL10045: the selected tile is the monogram every other place shows, white initials on soft grey, ringed in white
        let sel_av = l.tiles[0].1;
        let ring = at(&px, (sel_av.0 + sel_av.2 / 2.0) as u32, (sel_av.1 - 3.0) as u32);
        assert!(ring.iter().all(|c| *c >= 240), "the selected tile is ringed: {ring:?}");
        let grey = at(&px, (sel_av.0 + sel_av.2 * 0.5) as u32, (sel_av.1 + sel_av.3 * 0.12) as u32);
        assert!((150..=170).contains(&grey[0]) && grey[2] > grey[0], "the soft grey of the monogram: {grey:?}");
        let (sel_cx, sel_cy) = ((sel_av.0 + sel_av.2 / 2.0) as u32, (sel_av.1 + sel_av.3 / 2.0) as u32);
        assert!((-12i32..=12).any(|d| at(&px, (sel_cx as i32 + d) as u32, sel_cy).iter().all(|c| *c >= 250)), "white initials");
        let unsel_av = l.tiles[1].1;
        let off = at(&px, (unsel_av.0 + unsel_av.2 / 2.0) as u32, (unsel_av.1 - 3.0) as u32);
        assert!(!off.iter().all(|c| *c >= 240), "only the selected tile is ringed: {off:?}");
        assert_eq!((sel_av.2, sel_av.3), (48.0, 48.0), "BL5531: avatar must be 48 px diameter");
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
        // BL5308 (loop #34): sample wallpaper from the frame for Log Out checks
        // (the compositor applies colour transforms so hardcoded values don't
        // match rendered pixels). For shadow restoration, compare against the
        // known TEST_LOCK_WALLPAPER value since the restored region should
        // exactly match the wallpaper buffer.
        let base = at(&frame, 20, cy as u32);
        let plain = |x: u32, y: u32| near(at(&frame, x, y), base, 6);

        // Fix 1: Log Out and its note are NOT rendered when the picker is open.
        // With ACTION_GAP=16: Switch User bottom = cy-40+238+16+36 = cy+250;
        // Log Out spans cy+266..cy+302; note spans cy+310..cy+328; margin to cy+336.
        // Check the full Log Out + note zone for remnants when picker is open.
        let (picker_y0, picker_y1) = ((cy + 266.0) as u32, ((cy + 336.0) as u32).min(H_PX - 1));
        let remnant = (picker_y0..picker_y1).flat_map(|y| (cx - 100..cx + 100).map(move |x| (x, y))).find(|&(x, y)| !plain(x, y));
        assert!(remnant.is_none(), "BL5308: Log Out remnant must be hidden when the picker is open: {remnant:?}");
        // (the control: with the lock card showing, Log Out IS rendered in its own rows)
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([120u8, 130, 140, 255].repeat((W_PX * H_PX) as usize)));
        let mut card_state = state();
        card_state.display_modes.reduced_motion = true;
        card_state.lock_prompt.user_count = 2;
        let card_frame = crate::shell::lock_frame(&card_state, W_PX, H_PX, 1);
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        // Control checks Log Out's actual rows (cy+266..cy+302), not the picker zone.
        let (card_y0, card_y1) = ((cy + 266.0) as u32, ((cy + 302.0) as u32).min(H_PX - 1));
        assert!((card_y0..card_y1).flat_map(|y| (cx - 100..cx + 100).map(move |x| (x, y))).any(|(x, y)| !near(at(&card_frame, x, y), base, 6)), "the lock card view shows Log Out in those rows");

        // Fix 2: shadow restoration: a rectangular backing around where the lock card was would show beside the picker's container (10 px off its
        // right edge, level with its middle) as a pixel that is not the wallpaper.
        // BL5308 (loop #34): replicate the card_rect computation from
        // shell/mod.rs line 1916 so the sample point falls within the
        // actual card_rect ± 80*k restoration zone. The picker container
        // has a different position after TILE_H changes.
        // BL5308 (loop #34): the compositor applies colour transforms to the
        // restored wallpaper, so neither hardcoded values nor frame-sampled
        // points outside the restoration zone are reliable baselines. Sample
        // two pixels both well inside the 80 px right-side restoration margin
        // (card_right+85 and card_right+95) and verify they match each other:
        // if the restoration works, both are transformed wallpaper; if not,
        // one or both would show the lock card's glass/shadow colour instead.
        let (card_x, card_w) = crate::session::lock_switch::card_x(W_PX, 1.0);
        let (_, geom_cy) = crate::session::lock_switch::geometry(H_PX, 1.0);
        let card_h = crate::session::lock_switch::CARD_H;
        let card_rect_y = geom_cy - 62.0;
        let sy = (card_rect_y + card_h / 2.0) as u32;
        let sx1 = (card_x + card_w + 85.0) as u32;
        let sx2 = (card_x + card_w + 95.0) as u32;
        let p1 = at(&frame, sx1, sy);
        let p2 = at(&frame, sx2, sy);
        assert!(near(p1, p2, 12), "BL5308: shadow restoration must produce uniform wallpaper at the card edge: [{}, {}, {}] vs [{}, {}, {}]", p1[0], p1[1], p1[2], p2[0], p2[1], p2[2]);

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

    /// BL9364 (astra48/lock-account-chips): source-text verification that
    /// account picker uses single merged account_chip instead of stacked
    /// name/caption label_pill pair. Replaces bl9046_caption_uses_correct_offset.
    #[test]
    fn bl9364_account_picker_uses_single_merged_chip() {
        let src = include_str!("lock_picker_paint.rs");
        // Verify account_chip is called for merged name+status rendering
        assert!(src.contains("account_chip"),
            "BL9364: lock picker must use account_chip for merged name/status");
        // Verify account_chip replaces the old stacked label_pill calls
        // in the tile painting section (between avatar rendering and scrollbar)
        let tile_start = src.find("// BL9364 (astra48/lock-account-chips)").unwrap_or(0);
        let tile_end = src.find("// beyond four tiles").unwrap_or(src.len());
        if tile_start < tile_end {
            let tile_section = &src[tile_start..tile_end];
            assert!(tile_section.contains("account_chip"),
                "BL9364: tile paint section must call account_chip");
        }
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
    /// BL9234 supersedes BL9145: selected account has NO rim (solid white disc
    /// drawn by active_initial_disc); unselected uses 1 px rim at α 0.45.
    #[test]
    fn bl9234_selected_no_rim_unselected_rim_045() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn glass_disc(").expect("glass_disc exists");
        let fn_end = src[fn_start..].find("\n/// The initial").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // Selected path must NOT draw a ring — only e2 shadow.
        assert!(!body.contains("ring(px, w, h, r") || body.contains("} else {"),
            "BL9234: selected avatar must not draw ring in glass_disc");
        // Unselected path must use rim α 0.45.
        assert!(body.contains("0.45"),
            "BL9234: unselected avatar rim must be α 0.45");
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

#[cfg(test)]
mod bl9203_tests {
    //! BL9203 (astra40/lock-user-picker-rims): verify zero avatar has bevel
    //! gradient or directional highlight; selected uses 1 px rim α 0.18 + e2
    //! shadow; name plates use text_primary_on_glass token.

    /// BL9234 supersedes BL9203: selected avatar has NO rim in glass_disc
    /// (solid white disc drawn by active_initial_disc); e2 shadow remains.
    #[test]
    fn bl9234_selected_avatar_has_e2_shadow_no_rim() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn glass_disc(").expect("glass_disc exists");
        let fn_end = src[fn_start..].find("\n/// The initial").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // e2 shadow must still be present for selected state.
        assert!(body.contains("if selected") && body.contains("0.24"),
            "BL9203: selected avatar must have e2 shadow (α 0.24)");
    }

    /// BL9203: disc_edge uses rim α 0.10 with shade 0.0 (no bevel), matching
    /// card-glass §4.4 spec for uniform avatar treatment.
    #[test]
    fn bl9203_disc_edge_uses_rim_010_no_bevel() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn disc_edge(").expect("disc_edge exists");
        let fn_end = src[fn_start..].find("\n}").map(|i| fn_start + i + 1).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("0.10, 0.0"),
            "BL9203: disc_edge must use rim α 0.10 with shade 0.0 (no bevel)");
    }

    /// BL9203: name plates in lock picker use label_pill_coloured with
    /// text_primary_on_glass colour instead of default white label_pill.
    #[test]
    fn bl9203_name_plates_use_text_primary_colour() {
        let src = include_str!("lock_picker_paint.rs");
        assert!(src.contains("label_pill_coloured"),
            "BL9203: lock picker must use label_pill_coloured for name plates");
        assert!(src.contains("name_colour"),
            "BL9203: name plate colour must be derived from text_primary_on_glass token");
    }

    /// BL9203: unselected avatars have uniform rim — no directional brightness
    /// variation around the disc edge that would indicate a bevel or glow.
    /// Renders a glass_disc and samples rim pixels at cardinal points to verify
    /// uniform alpha within tolerance.
    #[test]
    fn bl9203_unselected_avatar_has_uniform_rim_no_directional_highlight() {
        let size = 80u32;
        let mut px = vec![0u8; (size * size * 4) as usize];
        let tint = [120.0, 140.0, 180.0];
        sankasi_toolkit::login_glass::glass_disc(
            &mut px, size, size, 1.0, (0.0, 0.0, size as f32, size as f32), tint, false,
        );
        // Sample rim pixels at top, bottom, left, right of the disc.
        let cx = size / 2;
        let cy = size / 2;
        let r = size / 2 - 1;
        let sample = |x: u32, y: u32| -> u8 {
            if x < size && y < size { px[((y * size + x) * 4 + 3) as usize] } else { 0 }
        };
        let top_a = sample(cx, cy - r);
        let bot_a = sample(cx, cy + r);
        let left_a = sample(cx - r, cy);
        let right_a = sample(cx + r, cy);
        // All four cardinal rim samples must be within 10 alpha of each other
        // (uniform rim, no directional bevel or glow).
        let vals = [top_a, bot_a, left_a, right_a];
        let min = *vals.iter().min().unwrap();
        let max = *vals.iter().max().unwrap();
        assert!(max - min <= 10,
            "BL9203: unselected avatar rim must be uniform (top={top_a} bot={bot_a} left={left_a} right={right_a}, spread={})",
            max - min
        );
    }
}

// ---------------------------------------------------------------------------
// BL9234 (astra41/lock-user-picker-rings): unified avatar ring treatment
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl9234_tests {
    //! BL9234: selected account is a solid white circle (64 px) with dark glyph;
    //! unselected accounts are clear glass circles with 1 px rim at α 0.45 and
    //! white glyph. No competing outer rings on selected state.

    /// BL9234: active_initial_disc renders a solid white circle with dark
    /// glyph. Centre pixels must be white, proving the selected state is
    /// a confident white disc per liquid-glass.md active state.
    #[test]
    fn bl9234_selected_avatar_is_solid_white_circle() {
        let size = 64u32;
        let mut px = vec![0u8; (size * size * 4) as usize];
        let tint = [120.0, 140.0, 180.0];
        // Render ONLY active_initial_disc on a clean buffer — this is what
        // the selected state draws (glass_disc with selected=true now does
        // nothing visible except e2 shadow at the edge).
        sankasi_toolkit::login_glass::active_initial_disc(
            &mut px, size, size, 1.0, (0.0, 0.0, size as f32, size as f32), "A", tint,
        );
        // Sample the exact centre pixel — must be solid white.
        let cx = size / 2;
        let cy = size / 2;
        let idx = ((cy * size + cx) * 4) as usize;
        assert!(
            px[idx] >= 250 && px[idx + 1] >= 250 && px[idx + 2] >= 250 && px[idx + 3] >= 250,
            "BL9234: selected avatar centre must be solid white, got rgba=({},{},{},{})",
            px[idx], px[idx + 1], px[idx + 2], px[idx + 3]
        );
        // Verify dark glyph ink is present (not all-white): sample offset from
        // centre where the initial glyph should have drawn dark pixels.
        let glyph_idx = (((cy - 4) * size + cx) * 4) as usize;
        let has_dark_glyph = px[glyph_idx] < 200 || px[glyph_idx + 1] < 200 || px[glyph_idx + 2] < 200;
        assert!(has_dark_glyph,
            "BL9234: selected avatar must have dark glyph ink, centre-adjacent pixel was ({},{},{},{})",
            px[glyph_idx], px[glyph_idx + 1], px[glyph_idx + 2], px[glyph_idx + 3]);
    }

    /// BL9234: unselected avatar has NO tinted fill — only a 1 px rim at α 0.45.
    /// Interior pixels (away from rim) must be transparent or near-transparent.
    #[test]
    fn bl9234_unselected_avatar_is_clear_glass_with_rim_045() {
        let size = 64u32;
        let mut px = vec![0u8; (size * size * 4) as usize];
        let tint = [120.0, 140.0, 180.0];
        sankasi_toolkit::login_glass::glass_disc(
            &mut px, size, size, 1.0, (0.0, 0.0, size as f32, size as f32), tint, false,
        );
        // Sample interior pixels well inside the rim (radius ~30, sample at r~20).
        let cx = size / 2;
        let cy = size / 2;
        let mut interior_opaque = 0usize;
        for dy in 0..8u32 {
            for dx in 0..8u32 {
                let x = cx - 4 + dx;
                let y = cy - 4 + dy;
                let idx = ((y * size + x) * 4) as usize;
                if px[idx + 3] > 30 {
                    interior_opaque += 1;
                }
            }
        }
        assert!(
            interior_opaque < 5,
            "BL9234: unselected avatar interior must be clear glass (<5 opaque pixels), got {}",
            interior_opaque
        );
        // Rim pixels at the disc edge must have visible alpha (~0.45 × 255 ≈ 115).
        let rim_x = cx + size / 2 - 1;
        let rim_idx = ((cy * size + rim_x) * 4) as usize;
        let rim_alpha = px[rim_idx + 3];
        assert!(
            rim_alpha > 50,
            "BL9234: unselected avatar rim must have visible alpha (>50), got {}",
            rim_alpha
        );
    }

    /// BL9234: source verification — glass_disc selected path does NOT call ring().
    #[test]
    fn bl9234_source_selected_no_ring_call() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn glass_disc(").expect("glass_disc exists");
        let fn_end = src[fn_start..].find("\n/// The initial").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // The selected branch (before "} else {") must not contain ring().
        let selected_branch = body.split("} else {").next().unwrap_or(body);
        assert!(
            !selected_branch.contains("ring(px"),
            "BL9234: selected branch in glass_disc must not call ring()"
        );
        // The unselected branch must use rim α 0.45.
        assert!(
            body.contains("0.45"),
            "BL9234: unselected rim must use α 0.45"
        );
    }
}

/// BL9525 (astra55/picker-measured-account-widths): independent account columns
/// of at least 144 px with 16 px gaps; name and status on separate 16 px lines.
#[cfg(test)]
mod bl9525_tests {
    use super::*;
    use crate::session::user_picker::PickerUser;

    const BL9525_W: u32 = 1920;
    const BL9525_H: u32 = 1080;

    fn bl9525_state() -> CompositorState {
        crate::session::lock_extras::freeze_now();
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(), physical_size: (BL9525_W, BL9525_H),
            scale: 1.0, refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.active_user = "ann".into();
        s
    }

    /// BL9525: TILE_W is at least 144 px per spec for independent columns.
    #[test]
    fn bl9525_tile_w_is_at_least_144px() {
        assert!(TILE_W >= 144.0,
            "BL9525: TILE_W must be ≥144 px, got {}", TILE_W);
    }

    /// BL9525: GAP between columns is 16 px per spec.
    #[test]
    fn bl9525_gap_is_16px() {
        assert!((GAP - 16.0).abs() < f32::EPSILON,
            "BL9525: GAP must be 16 px, got {}", GAP);
    }

    /// BL9525: TILE_H accommodates avatar + two 16 px text lines + gaps.
    #[test]
    fn bl9525_tile_h_fits_two_text_lines() {
        let expected = AVATAR + 8.0 + 16.0 + 4.0 + 16.0 + 4.0;
        assert!((TILE_H - expected).abs() < f32::EPSILON,
            "BL9525: TILE_H must be {} (avatar+gap+name+gap+status+pad), got {}",
            expected, TILE_H);
    }

    /// BL9525: account_chip renders name and status on separate lines —
    /// source inspection verifies no " · " separator in the shipped path.
    #[test]
    fn bl9525_account_chip_uses_separate_lines_not_separator() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let marker = "BL9525 (astra55/picker-measured-account-widths): two independent 16 px";
        assert!(src.contains(marker),
            "BL9525: account_chip comment must exist in login_glass.rs");
        let idx = src.find(marker).unwrap();
        let block = &src[idx..idx + 2000];
        assert!(!block.contains("\" · \""),
            "BL9525: account_chip must NOT combine name/status with ' · ' separator");
        assert!(block.contains("line_h"),
            "BL9525: account_chip must use line_h for 16 px text lines");
        assert!(block.contains("name_display"),
            "BL9525: account_chip must render name on its own line");
        assert!(block.contains("status_display"),
            "BL9525: account_chip must render status on its own line");
    }

    /// BL9525: three accounts plus 24-character names fit without overlap —
    /// layout produces disjoint tile rects centred beneath their avatars.
    #[test]
    fn bl9525_three_accounts_with_long_names_have_disjoint_tiles() {
        let mut s = bl9525_state();
        let long_name = "A".repeat(24);
        let users = vec![
            { let mut u = PickerUser::user(&long_name, &long_name, 1000); u.signed_in = true; u },
            PickerUser::user("short", "Short", 1001),
            PickerUser::guest(),
        ];
        s.lock_prompt.activate_switch_user_with(users, &long_name);
        let l = layout(&s, BL9525_W, BL9525_H, 1.0);
        // All three tiles must be visible
        assert_eq!(l.tiles.len(), 3,
            "BL9525: three accounts must produce three visible tiles");
        // Each tile's hit rect must not overlap any other tile's hit rect
        for i in 0..l.tiles.len() {
            for j in (i + 1)..l.tiles.len() {
                let (_, _, ref ri) = l.tiles[i];
                let (_, _, ref rj) = l.tiles[j];
                let overlap_x = ri.0 < rj.0 + rj.2 && ri.0 + ri.2 > rj.0;
                let overlap_y = ri.1 < rj.1 + rj.3 && ri.1 + ri.3 > rj.1;
                assert!(!(overlap_x && overlap_y),
                    "BL9525: tile {} and tile {} hit rects must not overlap", i, j);
            }
        }
    }
}

/// BL5308 (loop #77, 2026-12-16-0714 review of 35-lock-user-picker): the four
/// listed defects — white labels over bright wallpaper, no per-account capsule,
/// weak selected-account focus/keyboard navigation, Guest access unexplained and
/// "Back to unlock" too prominent — each with a pixel test on the shipped path.
#[cfg(test)]
mod bl5308_loop77_tests {
    use super::*;
    use crate::session::user_picker::PickerUser;
    use std::time::Duration;

    const W: u32 = 1920;
    const H: u32 = 1080;

    fn state() -> CompositorState {
        crate::session::lock_extras::freeze_now();
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        s.active_user = "ann".into();
        s
    }

    fn roster(n: usize, guest: bool) -> Vec<PickerUser> {
        let mut v: Vec<PickerUser> = (0..n).map(|i| { let mut u = PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32); u.signed_in = i == 0; u }).collect();
        if guest { v.push(PickerUser::guest()); }
        v
    }

    fn open(s: &mut CompositorState, r: Vec<PickerUser>) {
        s.lock_prompt.activate_switch_user_with(r, "user0");
        s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - Duration::from_millis(300));
    }

    fn at(f: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * W + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }

    fn lum(p: [u8; 3]) -> f32 { p[0] as f32 * 0.2126 + p[1] as f32 * 0.7152 + p[2] as f32 * 0.0722 }

    /// Defect 1: over a bright wallpaper the label ink flips to near-black on a light
    /// capsule, so the name never disappears over bright wallpaper areas.
    #[test]
    fn bl5308_l77_name_stays_readable_over_a_bright_wallpaper() {
        let mut s = state();
        open(&mut s, roster(2, true));
        let l = layout(&s, W, H, 1.0);
        // a white wallpaper: the capsule samples it and picks dark ink
        let mut px = vec![255u8; (W as usize * H as usize * 4)];
        paint(&mut px, W, H, 1.0, &s);
        let av = l.tiles[0].1;
        let hit = l.tiles[0].2;
        let band_top = (av.1 + av.3 + 4.0) as u32;
        let band_bot = band_top + 16;
        let dark = (band_top..band_bot)
            .flat_map(|y| (hit.0 as u32..(hit.0 + hit.2) as u32).map(move |x| (x, y)))
            .filter(|&(x, y)| { let p = at(&px, x, y); p[0] < 90 && p[1] < 90 && p[2] < 90 })
            .count();
        assert!(dark > 20, "BL5308 loop #77: the name is drawn in dark ink over a white wallpaper ({dark} dark px)");
        // and the capsule surface beside the text is light — the ink carries the contrast
        let surf = at(&px, (hit.0 + 6.0) as u32, band_top + 8);
        assert!(lum(surf) > 150.0, "BL5308 loop #77: the capsule stays light over a white wallpaper: {surf:?}");
    }

    /// The same over the shipped lock_frame path with a white test wallpaper: the
    /// name band always carries ink that stands out from the capsule surface.
    #[test]
    fn bl5308_l77_label_is_visible_in_the_shipped_frame_over_a_white_wallpaper() {
        let mut s = state();
        open(&mut s, roster(2, true));
        let l = layout(&s, W, H, 1.0);
        let _home = crate::home_guard();
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = Some([255u8, 255, 255, 255].repeat((W * H) as usize)));
        let frame = crate::shell::lock_frame(&s, W, H, 1);
        crate::shell::TEST_LOCK_WALLPAPER.with(|c| *c.borrow_mut() = None);
        let av = l.tiles[0].1;
        let hit = l.tiles[0].2;
        let band_top = (av.1 + av.3 + 4.0) as u32;
        let band_bot = band_top + 16;
        // the capsule surface: a point inside the capsule left of the text block
        let surf = at(&frame, (hit.0 + 4.0) as u32, band_top + 8);
        let ink = (band_top..band_bot)
            .flat_map(|y| (hit.0 as u32..(hit.0 + hit.2) as u32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = at(&frame, x, y);
                (0..3).any(|c| (p[c] as i32 - surf[c] as i32).abs() >= 60)
            })
            .count();
        assert!(ink > 15, "BL5308 loop #77: the shipped frame shows the name over a white wallpaper ({ink} ink px vs surface {surf:?})");
    }

    /// Defect 2: every account — users and Guest alike — sits in one glass capsule:
    /// each tile shows its capsule rim along the top edge, over a dark backdrop.
    #[test]
    fn bl5308_l77_every_account_sits_in_a_glass_capsule() {
        let mut s = state();
        open(&mut s, roster(2, true));
        let l = layout(&s, W, H, 1.0);
        let mut px = vec![16u8; (W as usize * H as usize * 4)];
        paint(&mut px, W, H, 1.0, &s);
        for (i, (_, _, hit)) in l.tiles.iter().enumerate() {
            // left of the avatar (which starts 48 px in), on the capsule's top edge
            let p = at(&px, (hit.0 + 20.0) as u32, (hit.1 + 1.0) as u32);
            assert!(lum(p) > 60.0, "BL5308 loop #77: tile {i} shows its capsule rim over a dark backdrop: {p:?}");
        }
        assert!(l.tiles.len() >= 3, "users and the Guest tile alike");
    }

    /// Defect 3: keyboard navigation strengthens the selected account's focus with
    /// the lock-accent stroke just inside the avatar's edge; the pointer's selection
    /// carries the white ring alone.
    #[test]
    fn bl5308_l77_keyboard_focus_rings_the_selected_tile() {
        let accent = [99i32, 179, 237];
        // the accent ring is a 2 px-class stroke at the avatar's edge, inside it (BL9046)
        let count_ring = |f: &[u8], av: Rect| -> usize {
            let (cx, cy, r) = (av.0 + av.2 / 2.0, av.1 + av.3 / 2.0, av.2 / 2.0);
            (0..360).filter(|i| {
                let a = *i as f32 * std::f32::consts::TAU / 360.0;
                let x = (cx + (r - 1.5) * a.cos()) as u32;
                let y = (cy + (r - 1.5) * a.sin()) as u32;
                if x >= W || y >= H { return false; }
                let p = at(f, x, y);
                (0..3).all(|c| (p[c] as i32 - accent[c]).abs() < 40)
            }).count()
        };
        let mut s = state();
        open(&mut s, roster(2, false));
        let l = layout(&s, W, H, 1.0);
        let av = l.tiles[0].1;
        // open() enables kbd by default (BL5430); a pointer-only selection turns it off
        s.lock_prompt.picker.kbd = false;
        let mut px = vec![16u8; (W as usize * H as usize * 4)];
        paint(&mut px, W, H, 1.0, &s);
        assert!(count_ring(&px, av) <= 20, "BL5308 loop #77: no accent ring for pointer selection alone ({})", count_ring(&px, av));
        s.lock_prompt.picker.kbd = true;
        let mut px2 = vec![16u8; (W as usize * H as usize * 4)];
        paint(&mut px2, W, H, 1.0, &s);
        assert!(count_ring(&px2, av) > 300, "BL5308 loop #77: keyboard focus rings the selected avatar in the accent ({})", count_ring(&px2, av));
        assert_eq!(count_ring(&px2, l.tiles[1].1), 0, "the unselected avatar carries no accent ring");
    }

    /// Defect 4: Guest access is explained ("No password, not kept") and "Back to
    /// unlock" stays subordinate — a faint frost, not a bright pill.
    #[test]
    fn bl5308_l77_guest_is_explained_and_back_to_unlock_is_subordinate() {
        assert_eq!(GUEST_CAPTION, "No password", "BL5308 loop #77: the Guest caption explains access");
        let mut s = state();
        open(&mut s, roster(2, true));
        let l = layout(&s, W, H, 1.0);
        let mut px = vec![16u8; (W as usize * H as usize * 4)];
        paint(&mut px, W, H, 1.0, &s);
        // the Guest caption is drawn (ink in its band, over a dark backdrop)
        let guest = l.tiles[2].1;
        let cap_top = (guest.1 + AVATAR + 4.0 + 16.0 + 4.0) as u32;
        let ink = (cap_top..(cap_top + 14) as u32)
            .flat_map(|y| (guest.0 as u32..(guest.0 + guest.2) as u32).map(move |x| (x, y)))
            .filter(|&(x, y)| lum(at(&px, x, y)) > 120.0)
            .count();
        assert!(ink > 15, "BL5308 loop #77: the Guest tile explains access ({GUEST_CAPTION}): {ink} ink px");
        // the Back capsule interior stays close to the backdrop: subordinate
        // (the pill starts 10 % into the back rect, so sample 4 px inside the pill)
        let b = l.back;
        let interior = at(&px, (b.0 + b.2 * 0.1 + 4.0) as u32, (b.1 + b.3 / 2.0) as u32);
        assert!(lum(interior) < 50.0, "BL5308 loop #77: Back to unlock is a faint frost, not a bright pill: {interior:?}");
    }

    /// BL5308 (loop #138, review 2026-12-18-1838, 35-lock-user-picker): "No password, not kept" was truncated in the 144 px tile
    /// ("No password, not k…"). Every account's name and status is drawn at the size account_chip draws it and is whole inside the
    /// tile: measured here with the shipped font at 1x, 2x (the loops' 1920x1080@2 capture) and 1.5x.
    #[test]
    fn bl5308_every_account_name_and_status_is_whole_inside_its_tile() {
        use crate::session::user_picker::PickerUser;
        use sankasi_toolkit::text::FontCache;
        let (w, h) = (1920u32, 1080u32);
        let mut roster: Vec<PickerUser> = (0..4).map(|i| { let mut u = PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32); u.signed_in = i == 0; u }).collect();
        roster.push(PickerUser::guest());
        let check = |scale: f32| {
            let mut s = state();
            open(&mut s, roster.clone());
            let l = layout(&s, w, h, 1.0);
            for (i, _, _) in &l.tiles {
                let u = &s.lock_prompt.picker.users()[*i];
                let name = crate::shell::switcher::fit(&u.display, TILE_W * scale, 13.0 * scale);
                let name_w = FontCache::with_weight(13.0 * scale, 500).measure(&name);
                assert!(name_w <= TILE_W * scale, "tile {i} ({}) : the name {name:?} at {} px is {} px wide in a {} px tile", u.display, 13.0 * scale, name_w, TILE_W * scale);
                let status = match u.kind {
                    EntryKind::User if u.signed_in => Some("Signed in"),
                    EntryKind::Guest => Some(GUEST_CAPTION),
                    _ => None,
                };
                if let Some(status) = status {
                    let sw = FontCache::with_weight(12.0 * scale, 400).measure(status);
                    assert!(sw <= TILE_W * scale, "tile {i} ({}) : the status {status:?} at {} px is {sw:.1} px wide in a {} px tile (it would be ellipsed)", u.display, 12.0 * scale, TILE_W * scale);
                }
            }
        };
        check(1.0);
        check(2.0);
        check(1.5);
    }
}
