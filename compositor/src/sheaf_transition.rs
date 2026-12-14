//! BL1778: the compositor side of `sankasi_transition_v1` (docs/design/sheaf-transition-protocol.md): a sheaf transition the
//! client declared once. This module is the pure part: the declared cards, the clock, and the pose of every card at an
//! instant, computed from the sheaf motion tokens (`sankasi_motion::sheaf`) so it is the very frame sequence the client's own
//! model (`SheafHit::card_frame`) produces. No Wayland types here: the protocol dispatch and the subsurface placement call it.

use sankasi_motion::sheaf::{self, Direction};

/// The visible-card cap of desktop-sheaf.md 4.4.
pub const MAX_CARDS: usize = 12;

/// One declared card: start and end pose, in the parent surface's points, and the arc angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardDecl {
    pub from: (f64, f64, f64),
    pub to: (f64, f64, f64),
    pub angle_deg: f64,
}

/// Where one card is drawn at an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardPose {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub angle_deg: f64,
    pub opacity: f64,
}

/// Why a declaration was refused: the protocol errors of the XML.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclError {
    BadToken,
    BadCount,
    BadCard,
    NotAllCards,
}

/// The direction a sheaf phase token names, or None when it is not one.
pub fn direction_of(token: &str) -> Option<Direction> {
    match token {
        "sheaf.unfurl" => Some(Direction::Unfurl),
        "sheaf.gather" => Some(Direction::Gather),
        _ => None,
    }
}

/// A transition being declared and then played.
#[derive(Clone, Debug)]
pub struct Transition {
    pub dir: Direction,
    n: usize,
    cards: Vec<Option<CardDecl>>,
    /// The presentation time (ms) of the commit that started it.
    started_ms: Option<f64>,
    reduced: bool,
    /// BL2045: the tablet, when the client declared it.
    tablet: Option<TabletRun>,
}

/// BL2045: the tablet's motion: its centre, and the unfurled fraction it travels between (0 gathered, 1 unfurled).
#[derive(Clone, Copy, Debug, PartialEq)]
struct TabletRun {
    x: f64,
    y: f64,
    from_u: f64,
    to_u: f64,
    dir: Direction,
}

/// The index a tablet pose carries (it is not one of the numbered cards).
pub const TABLET_INDEX: usize = usize::MAX;

impl Transition {
    pub fn new(token: &str, card_count: u32, reduced: bool) -> Result<Transition, DeclError> {
        let dir = direction_of(token).ok_or(DeclError::BadToken)?;
        let n = card_count as usize;
        if n == 0 || n > MAX_CARDS {
            return Err(DeclError::BadCount);
        }
        Ok(Transition { dir, n, cards: vec![None; n], started_ms: None, reduced, tablet: None })
    }

    pub fn card_count(&self) -> usize {
        self.n
    }

    /// Declare card `index`; each card is declared once.
    pub fn set_card(&mut self, index: u32, decl: CardDecl) -> Result<(), DeclError> {
        let slot = self.cards.get_mut(index as usize).ok_or(DeclError::BadCard)?;
        if slot.is_some() {
            return Err(DeclError::BadCard);
        }
        *slot = Some(decl);
        Ok(())
    }

    /// BL2045: declare the tablet, its centre in the parent's points; once.
    pub fn set_tablet(&mut self, x: f64, y: f64) -> Result<(), DeclError> {
        if self.tablet.is_some() {
            return Err(DeclError::BadCard);
        }
        let (from_u, to_u) = match self.dir {
            Direction::Unfurl => (0.0, 1.0),
            Direction::Gather => (1.0, 0.0),
        };
        self.tablet = Some(TabletRun { x, y, from_u, to_u, dir: self.dir });
        Ok(())
    }

    /// The tablet's unfurled fraction `now_ms`: the sheaf token's curve between its two ends. Reduced motion: the tablet does not contract at all
    /// (desktop-sheaf.md 5.5), so it stays as it rests.
    fn tablet_u(&self, tb: &TabletRun, now_ms: f64) -> f64 {
        if self.reduced {
            return 0.0;
        }
        let t = self.started_ms.map_or(0.0, |t0| (now_ms - t0).max(0.0));
        // the fraction runs 0 -> 1 along the travel from `from_u` to `to_u`, for either direction
        let f = sheaf::tablet_unfurled_fraction(tb.dir, t);
        let e = match tb.dir {
            Direction::Unfurl => f,
            Direction::Gather => 1.0 - f,
        };
        tb.from_u + (tb.to_u - tb.from_u) * e
    }

    /// Where the tablet is drawn `now_ms`, when one was declared: scale 1.00 to 0.55 and opacity 1.00 to 0.30 by the token.
    pub fn tablet_pose(&self, now_ms: f64) -> Option<CardPose> {
        let tb = self.tablet.as_ref()?;
        let (scale, opacity) = sheaf::tablet_pose(self.tablet_u(tb, now_ms));
        Some(CardPose { index: TABLET_INDEX, x: tb.x, y: tb.y, scale, angle_deg: 0.0, opacity })
    }

    pub fn all_declared(&self) -> bool {
        self.cards.iter().all(Option::is_some)
    }

    /// The commit that starts the run, at presentation time `now_ms`.
    pub fn start(&mut self, now_ms: f64) -> Result<(), DeclError> {
        if !self.all_declared() {
            return Err(DeclError::NotAllCards);
        }
        self.started_ms = Some(now_ms);
        Ok(())
    }

    pub fn started(&self) -> bool {
        self.started_ms.is_some()
    }

    /// Length of the run, ms: the sheaf token's own length for this many cards, or the reduced cross-fade.
    pub fn total_ms(&self) -> f64 {
        if self.reduced {
            sheaf::tokens().reduced_fade_ms
        } else {
            sheaf::total_ms(self.dir, self.n)
        }
    }

    /// Has every card landed at `now_ms`?
    pub fn done(&self, now_ms: f64) -> bool {
        self.started_ms.map_or(false, |t0| now_ms - t0 >= self.total_ms())
    }

    /// Retarget (the user changed their mind): the cards continue from the poses they have at `now_ms` towards the other
    /// end. The run restarts from that pose in the new direction.
    pub fn retarget(&mut self, token: &str, now_ms: f64) -> Result<(), DeclError> {
        let dir = direction_of(token).ok_or(DeclError::BadToken)?;
        let poses = self.poses(now_ms);
        // the tablet continues from where it is towards the new end
        if let Some(tb) = self.tablet {
            let u = self.tablet_u(&tb, now_ms);
            let to_u = if dir == Direction::Unfurl { 1.0 } else { 0.0 };
            self.tablet = Some(TabletRun { x: tb.x, y: tb.y, from_u: u, to_u, dir });
        }
        for (i, p) in poses.iter().enumerate() {
            if let Some(Some(c)) = self.cards.get_mut(i) {
                let end = match dir {
                    Direction::Unfurl => c.to,
                    Direction::Gather => c.from,
                };
                // from the pose on screen to the end of the new direction; the card's own ends swap so progress 0 is "here"
                *c = CardDecl { from: (p.x, p.y, p.scale), to: end, angle_deg: c.angle_deg };
            }
        }
        // the cards now start where they are and always travel "unfurl" style from `from` to `to`
        self.dir = Direction::Unfurl;
        self.started_ms = Some(now_ms);
        Ok(())
    }

    /// The pose of every card `now_ms`: positions interpolated by the sheaf curve with its stagger, opacity by its ramp. Before
    /// the start the cards sit at their start poses, after the end at their end poses.
    pub fn poses(&self, now_ms: f64) -> Vec<CardPose> {
        let t = self.started_ms.map_or(0.0, |t0| (now_ms - t0).max(0.0));
        (0..self.n)
            .filter_map(|i| self.cards[i].map(|c| (i, c)))
            .map(|(i, c)| {
                if self.reduced {
                    // no travel: the end pose from the first frame, a cross-fade in place (section 5.5)
                    let o = sheaf::reduced_card_opacity(self.dir, t);
                    return CardPose { index: i, x: c.to.0, y: c.to.1, scale: c.to.2, angle_deg: c.angle_deg, opacity: o };
                }
                // progress runs 0 -> 1 from `from` to `to` for either direction: the declared ends already say which way
                let p = match self.dir {
                    Direction::Unfurl => sheaf::card_progress(Direction::Unfurl, i, self.n, t),
                    Direction::Gather => 1.0 - sheaf::card_progress(Direction::Gather, i, self.n, t),
                };
                let lerp = |a: f64, b: f64| a + (b - a) * p;
                CardPose {
                    index: i,
                    x: lerp(c.from.0, c.to.0),
                    y: lerp(c.from.1, c.to.1),
                    scale: lerp(c.from.2, c.to.2),
                    angle_deg: c.angle_deg,
                    opacity: sheaf::card_opacity(self.dir, i, self.n, t),
                }
            })
            .collect()
    }
}


/// A card's picture: premultiplied RGBA8, `w` x `h` buffer pixels at `scale` pixels per point.
#[derive(Clone, Debug, PartialEq)]
pub struct CardBitmap {
    pub w: u32,
    pub h: u32,
    pub scale: u32,
    pub px: Vec<u8>,
}

/// Draw `card` onto `dst` (premultiplied RGBA8, `dw` x `dh` pixels at `dst_scale` pixels per point) as `pose` says: its centre
/// at (x, y) points, turned `angle_deg` clockwise, scaled by `scale`, at `opacity`. Bilinear, premultiplied: the same placement
/// the desktop client's own painter (apps/desktop `blit_xform`) uses for the fallback path.
pub fn blit_card(dst: &mut [u8], dw: u32, dh: u32, dst_scale: f64, card: &CardBitmap, pose: &CardPose) {
    if pose.scale <= 0.0 || pose.opacity <= 0.0 || card.w == 0 || card.h == 0 {
        return;
    }
    // destination pixels per source pixel
    let f = pose.scale * dst_scale / card.scale.max(1) as f64;
    let (sw, sh) = (card.w as f64, card.h as f64);
    let a = pose.angle_deg.to_radians();
    let (sin, cos) = (a.sin(), a.cos());
    let (hw, hh) = (sw / 2.0 * f, sh / 2.0 * f);
    let (ext_x, ext_y) = (hw * cos.abs() + hh * sin.abs(), hw * sin.abs() + hh * cos.abs());
    let (cx, cy) = (pose.x * dst_scale, pose.y * dst_scale);
    let (x0, x1) = ((cx - ext_x - 2.0).floor().max(0.0) as i64, (cx + ext_x + 2.0).ceil().min(dw as f64) as i64);
    let (y0, y1) = ((cy - ext_y - 2.0).floor().max(0.0) as i64, (cy + ext_y + 2.0).ceil().min(dh as f64) as i64);
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
            let (rx, ry) = (dx * cos + dy * sin, -dx * sin + dy * cos);
            let (u, v) = (rx / f + sw / 2.0 - 0.5, ry / f + sh / 2.0 - 0.5);
            if u < -1.0 || v < -1.0 || u > sw || v > sh {
                continue;
            }
            let (ux, vy) = (u.floor(), v.floor());
            let (fx, fy) = (u - ux, v - vy);
            let mut acc = [0.0f64; 4];
            for (ox, oy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                let (sx, sy) = (ux as i64 + ox, vy as i64 + oy);
                if sx < 0 || sy < 0 || sx >= card.w as i64 || sy >= card.h as i64 {
                    continue;
                }
                let o = ((sy as u32 * card.w + sx as u32) * 4) as usize;
                for c in 0..4 {
                    acc[c] += card.px[o + c] as f64 * w;
                }
            }
            let sa = acc[3] / 255.0 * pose.opacity;
            if sa <= 0.0 {
                continue;
            }
            let o = ((y as u32 * dw + x as u32) * 4) as usize;
            for c in 0..3 {
                let s = acc[c] * pose.opacity;
                dst[o + c] = (s + dst[o + c] as f64 * (1.0 - sa)).round().clamp(0.0, 255.0) as u8;
            }
            dst[o + 3] = (sa * 255.0 + dst[o + 3] as f64 * (1.0 - sa)).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// `base` with every card drawn at its pose `now_ms` into the run: the picture the layer surface shows this frame.
pub fn compose(base: &CardBitmap, run: &Transition, cards: &[Option<CardBitmap>], now_ms: f64) -> CardBitmap {
    compose_with_tablet(base, run, None, cards, now_ms)
}

/// BL2045: `compose` with the tablet drawn first, under every card (the cards leave it and come back to it).
pub fn compose_with_tablet(base: &CardBitmap, run: &Transition, tablet: Option<&CardBitmap>, cards: &[Option<CardBitmap>], now_ms: f64) -> CardBitmap {
    let mut out = base.clone();
    if let (Some(bmp), Some(pose)) = (tablet, run.tablet_pose(now_ms)) {
        blit_card(&mut out.px, out.w, out.h, base.scale.max(1) as f64, bmp, &pose);
    }
    // the top sheet (index 0) is drawn last, on top, as the client's hit test has it
    for pose in run.poses(now_ms).iter().rev() {
        if let Some(Some(card)) = cards.get(pose.index) {
            blit_card(&mut out.px, out.w, out.h, base.scale.max(1) as f64, card, pose);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(i: usize) -> CardDecl {
        CardDecl { from: (500.0, 300.0 - 3.0 * i as f64, 0.55), to: (500.0 + 40.0 * i as f64, 100.0 + 30.0 * i as f64, 1.0), angle_deg: -48.0 + 8.0 * i as f64 }
    }

    fn run(dir_token: &str, n: u32) -> Transition {
        let mut t = Transition::new(dir_token, n, false).unwrap();
        for i in 0..n {
            t.set_card(i, decl(i as usize)).unwrap();
        }
        t.start(1000.0).unwrap();
        t
    }

    #[test]
    fn bl1778_declaration_errors_are_the_protocol_errors() {
        assert_eq!(Transition::new("window.open", 5, false).unwrap_err(), DeclError::BadToken);
        assert_eq!(Transition::new("sheaf.unfurl", 0, false).unwrap_err(), DeclError::BadCount);
        assert_eq!(Transition::new("sheaf.unfurl", 13, false).unwrap_err(), DeclError::BadCount);
        let mut t = Transition::new("sheaf.unfurl", 3, false).unwrap();
        t.set_card(0, decl(0)).unwrap();
        assert_eq!(t.set_card(0, decl(0)), Err(DeclError::BadCard), "twice");
        assert_eq!(t.set_card(3, decl(3)), Err(DeclError::BadCard), "out of range");
        assert_eq!(t.start(0.0), Err(DeclError::NotAllCards), "a commit before every card is declared");
    }

    #[test]
    fn bl1778_the_poses_are_the_motion_crate_frame_sequence() {
        let t = run("sheaf.unfurl", 12);
        for ms in [0.0, 16.0, 48.0, 100.0, 160.0, 240.0, 330.0, 400.0] {
            for p in t.poses(1000.0 + ms) {
                let prog = sheaf::card_progress(Direction::Unfurl, p.index, 12, ms);
                let c = decl(p.index);
                assert!((p.x - (c.from.0 + (c.to.0 - c.from.0) * prog)).abs() < 1e-9, "card {} at {ms} ms", p.index);
                assert!((p.y - (c.from.1 + (c.to.1 - c.from.1) * prog)).abs() < 1e-9);
                assert!((p.opacity - sheaf::card_opacity(Direction::Unfurl, p.index, 12, ms)).abs() < 1e-12);
            }
        }
        let first = t.poses(1000.0);
        assert!(first.iter().all(|p| (p.x - decl(p.index).from.0).abs() < 1e-9 && p.opacity == 0.0), "dealt from the stack, clear");
        let end = t.poses(1000.0 + t.total_ms());
        assert!(end.iter().all(|p| (p.x - decl(p.index).to.0).abs() < 1e-9 && (p.opacity - 1.0).abs() < 1e-9), "landed, opaque");
        assert!(!t.done(1000.0 + t.total_ms() - 1.0) && t.done(1000.0 + t.total_ms()));
        assert_eq!(t.total_ms(), sheaf::total_ms(Direction::Unfurl, 12));
    }

    #[test]
    fn bl1778_a_gather_runs_back_and_is_shorter() {
        let g = run("sheaf.gather", 12);
        let u = run("sheaf.unfurl", 12);
        assert!(g.total_ms() < u.total_ms(), "gathering is faster than unfurling");
        // a gather's declared ends run arc -> stack: progress 0 is the arc
        let mut t = Transition::new("sheaf.gather", 2, false).unwrap();
        for i in 0..2u32 {
            let d = decl(i as usize);
            t.set_card(i, CardDecl { from: d.to, to: d.from, angle_deg: d.angle_deg }).unwrap();
        }
        t.start(0.0).unwrap();
        let start = t.poses(0.0);
        assert!(start.iter().all(|p| (p.x - decl(p.index).to.0).abs() < 1e-9), "starts on the arc");
        let end = t.poses(t.total_ms());
        assert!(end.iter().all(|p| (p.x - decl(p.index).from.0).abs() < 1e-9), "ends on the stack");
    }

    #[test]
    fn bl1778_reduced_motion_is_the_end_pose_with_a_cross_fade() {
        let mut t = Transition::new("sheaf.unfurl", 4, true).unwrap();
        for i in 0..4u32 {
            t.set_card(i, decl(i as usize)).unwrap();
        }
        t.start(0.0).unwrap();
        for ms in [0.0, 30.0, 70.0] {
            for p in t.poses(ms) {
                assert_eq!((p.x, p.y), (decl(p.index).to.0, decl(p.index).to.1), "no travel at {ms} ms");
            }
        }
        // BL5534 (astra29/motion-reduced-material): reduced fade is instant (0 ms),
        // so opacity is always 1.0 — no intermediate cross-fade frames with grey planes.
        assert_eq!(t.poses(0.0)[0].opacity, 1.0, "BL5534: reduced-motion opacity must be 1.0 at t=0");
        assert_eq!(t.total_ms(), sheaf::tokens().reduced_fade_ms);
    }

    #[test]
    fn bl1778_a_retarget_continues_from_where_the_cards_are() {
        let mut t = run("sheaf.unfurl", 6);
        let mid = 1000.0 + 120.0;
        let before = t.poses(mid);
        t.retarget("sheaf.gather", mid).unwrap();
        let after = t.poses(mid);
        for (b, a) in before.iter().zip(&after) {
            assert!((b.x - a.x).abs() < 1e-9 && (b.y - a.y).abs() < 1e-9, "no jump at the retarget (card {})", b.index);
        }
        let later = t.poses(mid + 16.0);
        assert!(later.iter().zip(&after).any(|(l, a)| (l.x - a.x).abs() > 1e-6), "and it moves on");
        assert_eq!(t.retarget("window.open", mid), Err(DeclError::BadToken));
    }

    fn solid(w: u32, h: u32, rgba: [u8; 4]) -> CardBitmap {
        CardBitmap { w, h, scale: 1, px: rgba.repeat((w * h) as usize) }
    }
    fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let o = ((y * w + x) * 4) as usize;
        [px[o], px[o + 1], px[o + 2], px[o + 3]]
    }
    fn pose(x: f64, y: f64, scale: f64, angle: f64, opacity: f64) -> CardPose {
        CardPose { index: 0, x, y, scale, angle_deg: angle, opacity }
    }

    #[test]
    fn bl1778_a_card_lands_centred_at_its_pose_and_nowhere_else() {
        let mut dst = vec![0u8; 100 * 100 * 4];
        blit_card(&mut dst, 100, 100, 1.0, &solid(20, 10, [200, 0, 0, 255]), &pose(50.0, 40.0, 1.0, 0.0, 1.0));
        assert_eq!(at(&dst, 100, 50, 40), [200, 0, 0, 255], "the centre");
        assert_eq!(at(&dst, 100, 41, 36), [200, 0, 0, 255], "inside the 20 x 10 rectangle");
        assert_eq!(at(&dst, 100, 38, 40), [0, 0, 0, 0], "outside, left");
        assert_eq!(at(&dst, 100, 50, 33), [0, 0, 0, 0], "outside, above");
    }

    #[test]
    fn bl1778_rotation_scale_and_opacity_apply() {
        // turned a quarter: the 20 x 10 card is 10 wide and 20 tall
        let mut d = vec![0u8; 100 * 100 * 4];
        blit_card(&mut d, 100, 100, 1.0, &solid(20, 10, [0, 200, 0, 255]), &pose(50.0, 50.0, 1.0, 90.0, 1.0));
        assert_eq!(at(&d, 100, 50, 42)[3], 255, "tall now");
        assert_eq!(at(&d, 100, 58, 50)[3], 0, "and narrow");
        // half scale: 10 x 5
        let mut h = vec![0u8; 100 * 100 * 4];
        blit_card(&mut h, 100, 100, 1.0, &solid(20, 10, [0, 0, 200, 255]), &pose(50.0, 50.0, 0.5, 0.0, 1.0));
        assert_eq!(at(&h, 100, 54, 50)[3], 255);
        assert_eq!(at(&h, 100, 57, 50)[3], 0);
        // opacity halves the coverage of premultiplied pixels
        let mut o = vec![0u8; 100 * 100 * 4];
        blit_card(&mut o, 100, 100, 1.0, &solid(20, 10, [200, 100, 0, 255]), &pose(50.0, 50.0, 1.0, 0.0, 0.5));
        assert_eq!(at(&o, 100, 50, 50), [100, 50, 0, 128]);
    }

    #[test]
    fn bl1778_the_output_scale_places_in_points() {
        // at 2 pixels per point a 20 x 10 point card (40 x 20 px) centred at (30, 20) points covers px 40..80 x 30..50
        let card = CardBitmap { w: 40, h: 20, scale: 2, px: [10u8, 20, 30, 255].repeat(40 * 20) };
        let mut d = vec![0u8; 100 * 100 * 4];
        blit_card(&mut d, 100, 100, 2.0, &card, &pose(30.0, 20.0, 1.0, 0.0, 1.0));
        assert_eq!(at(&d, 100, 42, 32)[3], 255);
        assert_eq!(at(&d, 100, 78, 48)[3], 255);
        assert_eq!(at(&d, 100, 82, 40)[3], 0);
    }

    #[test]
    fn bl1778_compose_puts_the_cards_over_the_base_on_every_frame_with_no_client_commit() {
        let base = solid(800, 500, [5, 5, 5, 255]);
        let run = run("sheaf.unfurl", 3);
        let cards: Vec<Option<CardBitmap>> = (0..3).map(|i| Some(solid(30, 40, [100 + i as u8 * 40, 0, 0, 255]))).collect();
        let first = compose(&base, &run, &cards, 1000.0);
        let end = compose(&base, &run, &cards, 1000.0 + run.total_ms());
        assert_ne!(first.px, end.px, "the picture changes with the clock alone");
        // at the end card 2 sits at its place: its centre pixel is its colour
        let c = decl(2).to;
        assert_eq!(at(&end.px, 800, c.0 as u32, c.1 as u32)[0], 180);
        // halfway the cards are somewhere between: at least one pose differs from both ends
        let mid = compose(&base, &run, &cards, 1000.0 + 150.0);
        assert!(mid.px != first.px && mid.px != end.px);
        assert_eq!(base.px[0], 5, "the base itself is not touched");
    }

    // BL2045: the tablet is a moving element of the transition

    #[test]
    fn bl1985_the_tablet_contracts_with_the_token_curve_and_never_jumps() {
        let mut unfurl = run("sheaf.unfurl", 4);
        unfurl.set_tablet(300.0, 200.0).unwrap();
        assert_eq!(unfurl.set_tablet(1.0, 1.0), Err(DeclError::BadCard), "declared once");
        let p0 = unfurl.tablet_pose(1000.0).unwrap();
        assert_eq!((p0.scale, p0.opacity, p0.x, p0.y), (1.0, 1.0, 300.0, 200.0), "gathered at the start of an unfurl");
        let end = unfurl.tablet_pose(1000.0 + 1e6).unwrap();
        let (s1, o1) = sheaf::tablet_pose(1.0);
        assert!((end.scale - s1).abs() < 1e-9 && (end.opacity - o1).abs() < 1e-9, "contracted at the end");
        assert!((end.scale - 0.55).abs() < 1e-9 && (end.opacity - 0.30).abs() < 1e-9, "the spec numbers 0.55 and 0.30");
        for ms in [16.0, 80.0, 160.0, 240.0] {
            let p = unfurl.tablet_pose(1000.0 + ms).unwrap();
            let (s, o) = sheaf::tablet_pose(sheaf::tablet_unfurled_fraction(Direction::Unfurl, ms));
            assert!((p.scale - s).abs() < 1e-9 && (p.opacity - o).abs() < 1e-9, "the token curve at {ms} ms");
        }
        // a gather runs it back to the resting tablet
        let mut gather = run("sheaf.gather", 4);
        gather.set_tablet(300.0, 200.0).unwrap();
        let g0 = gather.tablet_pose(1000.0).unwrap();
        assert!((g0.scale - 0.55).abs() < 1e-9 && (g0.opacity - 0.30).abs() < 1e-9, "a gather starts contracted");
        let g1 = gather.tablet_pose(1000.0 + 1e6).unwrap();
        assert_eq!((g1.scale, g1.opacity), (1.0, 1.0));
        // no tablet declared: no pose
        assert!(run("sheaf.unfurl", 2).tablet_pose(1000.0).is_none());
    }

    #[test]
    fn bl1985_a_retarget_carries_the_tablet_on_from_where_it_is() {
        let mut t = run("sheaf.unfurl", 6);
        t.set_tablet(300.0, 200.0).unwrap();
        let mid = 1000.0 + 120.0;
        let before = t.tablet_pose(mid).unwrap();
        t.retarget("sheaf.gather", mid).unwrap();
        let after = t.tablet_pose(mid).unwrap();
        assert!((before.scale - after.scale).abs() < 1e-9 && (before.opacity - after.opacity).abs() < 1e-9, "no jump");
        assert!(t.tablet_pose(mid + 1e6).unwrap().scale > after.scale, "and it heads back to the resting tablet");
        assert!((t.tablet_pose(mid + 1e6).unwrap().scale - 1.0).abs() < 1e-9);
    }

    #[test]
    fn bl1985_reduced_motion_does_not_contract_the_tablet() {
        let mut t = Transition::new("sheaf.unfurl", 2, true).unwrap();
        t.set_card(0, decl(0)).unwrap();
        t.set_card(1, decl(1)).unwrap();
        t.set_tablet(10.0, 10.0).unwrap();
        t.start(0.0).unwrap();
        for ms in [0.0, 70.0, 1e6] {
            let p = t.tablet_pose(ms).unwrap();
            assert_eq!((p.scale, p.opacity), (1.0, 1.0), "desktop-sheaf.md 5.5: the tablet does not contract, at {ms} ms");
        }
    }

    #[test]
    fn bl1985_compose_draws_the_tablet_under_the_cards_at_its_pose() {
        let base = solid(800, 500, [5, 5, 5, 255]);
        let mut r = run("sheaf.unfurl", 2);
        r.set_tablet(400.0, 250.0).unwrap();
        let cards: Vec<Option<CardBitmap>> = (0..2).map(|_| Some(solid(10, 10, [200, 0, 0, 255]))).collect();
        let tablet = solid(100, 100, [0, 0, 200, 255]);
        // start: the tablet at full size and opacity: a 100 x 100 blue square at its centre
        let first = compose_with_tablet(&base, &r, Some(&tablet), &cards, 1000.0);
        assert_eq!(at(&first.px, 800, 400, 250)[2], 200);
        assert_eq!(at(&first.px, 800, 352, 250)[2], 200, "50 points either side at scale 1");
        // end: contracted to 0.55: the edge pixel 48 points out is the base again, and the centre is dimmer (opacity 0.30)
        let last = compose_with_tablet(&base, &r, Some(&tablet), &cards, 1000.0 + r.total_ms());
        assert_eq!(at(&last.px, 800, 352, 250), [5, 5, 5, 255], "it has shrunk away from the old edge");
        let c = at(&last.px, 800, 400, 250);
        assert!(c[2] > 5 && c[2] < 120, "30 percent blue over the base: {c:?}");
        // without a tablet picture the result is the plain compose
        assert_eq!(compose_with_tablet(&base, &r, None, &cards, 1000.0).px, compose(&base, &r, &cards, 1000.0).px);
    }
}
