//! Pixel crossfades and a clipped inline credential reveal; no layout interpolation.
use sankasi_toolkit::{
    anim::{mix, HoverAnim},
    render::{rgb_to_u32, u32_to_rgb, Renderer},
};
use std::{cell::RefCell, collections::HashMap, time::Instant};
struct Fade {
    shape: (i32, i32, i32, i32, u32),
    from: Vec<u32>,
    target: Vec<u32>,
    clock: HoverAnim,
    painted: bool,
}
impl Fade {
    fn sample(&self, now: Instant) -> Vec<u32> {
        let t = self.clock.level(0, now);
        self.from
            .iter()
            .zip(&self.target)
            .map(|(a, b)| rgb_to_u32(mix(u32_to_rgb(*a), u32_to_rgb(*b), t)))
            .collect()
    }
}
struct Reveal {
    seen: bool,
    clock: HoverAnim,
    data: Option<(String, String, Option<String>)>,
    painted: bool,
}
thread_local! {
    // BL4419: one fade per area AND per glass pass (None: the normal frame; Some(key): the black and white passes of the acrylic frame)
    static FADES:RefCell<HashMap<(&'static str,Option<[u8;3]>),Fade>>=RefCell::new(HashMap::new());
    static REVEAL:RefCell<Reveal>=RefCell::new(Reveal{seen:false,clock:HoverAnim::new(),data:None,painted:true});
}
fn area(buf: &Renderer, x: i32, y: i32, w: u32, h: i32) -> (Vec<usize>, (i32, i32, i32, i32, u32)) {
    let (pw, ph) = buf.size_px();
    let (l, r) = (
        buf.px(x).clamp(0, pw as i32),
        buf.px(x + w as i32).clamp(0, pw as i32),
    );
    let (t, b) = (
        buf.px(y).clamp(0, ph as i32),
        buf.px(y + h).clamp(0, ph as i32),
    );
    let indices = (t..b)
        .flat_map(|yy| (l..r).map(move |xx| (yy as u32 * pw + xx as u32) as usize))
        .collect();
    (indices, (l, r, t, b, pw))
}
/// BL9883: a frosted card of the Wi-Fi pane — the Network pane's card-glass recipe (card-glass §1.1: a tint
/// blended over the content at `alpha` and a uniform rim), with the pane's own registered bottom.
pub(crate) fn card(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, x: i32, y: i32, w: u32, h: u32, tint: [u8; 3], alpha: f32) {
    crate::panels::note_bottom(y + h as i32);
    crate::panels::note_content_in_fade(y, y + h as i32);
    sankasi_toolkit::glass::blend_rounded(buf, x, y, w, h, 12, tint, alpha);
    let (rim, rim_alpha) = if theme.dark { ([255u8, 255, 255], 0.45f32) } else { ([255u8, 255, 255], 0.50) };
    sankasi_toolkit::glass::uniform_rim(buf, x, y, w, h, 12, rim, rim_alpha);
    #[cfg(test)]
    crate::panels::SPACING_LOG.with(|l| l.borrow_mut().1.push((y, y + h as i32)));
}

pub(crate) fn crossfade(
    buf: &mut Renderer,
    name: &'static str,
    x: i32,
    y: i32,
    w: u32,
    h: i32,
    reduced: bool,
    paint: impl FnOnce(&mut Renderer),
) {
    paint(buf);
    let now = super::users_motion::now();
    let (indices, shape) = area(buf, x, y, w, h);
    let target: Vec<_> = indices.iter().map(|i| buf.pixels()[*i]).collect();
    FADES.with(|slot| {
        let mut all = slot.borrow_mut();
        // BL4419: Settings over the acrylic draws every frame three times (normal, then on black and on white, the pair giving the alpha). One
        // shared fade per area saw a new target on every pass and replayed the previous passs pixels: the black pass showed the white ones,
        // so the derived frame had white slabs, unreadable text and white corners. Each pass keeps its own fade on the same clock.
        let key = (name, super::glass_pass_key());
        let fade = all.entry(key).or_insert_with(|| Fade {
            shape,
            from: target.clone(),
            target: target.clone(),
            clock: HoverAnim::new(),
            painted: true,
        });
        if fade.shape != shape || reduced {
            fade.shape = shape;
            fade.from = target.clone();
            fade.target = target;
            fade.clock = HoverAnim::new();
            fade.clock.set_reduce_motion(true);
            fade.clock.set(Some(0), now);
            fade.painted = true;
        } else if fade.target != target {
            fade.from = if fade.painted {
                fade.target.clone()
            } else {
                fade.sample(now)
            };
            fade.target = target;
            fade.clock = HoverAnim::new();
            fade.clock.set(Some(0), now);
            fade.painted = false;
        }
        let values = if fade.painted {
            fade.target.clone()
        } else {
            fade.sample(now)
        };
        for (i, value) in indices.into_iter().zip(values) {
            buf.pixels_mut()[i] = value;
        }
        if !fade.clock.animating(now) {
            fade.painted = true;
        }
    });
}
pub(crate) fn disclosure(
    data: Option<(String, String, Option<String>)>,
    reduced: bool,
) -> (Option<(String, String, Option<String>)>, i32) {
    let now = super::users_motion::now();
    REVEAL.with(|slot| {
        let mut r = slot.borrow_mut();
        if !r.seen {
            r.clock.set_reduce_motion(true);
            r.clock.set(data.as_ref().map(|_| 0), now);
            r.seen = true;
        }
        r.clock.set_reduce_motion(reduced);
        if r.clock.set(data.as_ref().map(|_| 0), now) {
            r.painted = false;
        }
        if data.is_some() {
            r.data = data;
        }
        let height = (144. * r.clock.level(0, now)).round() as i32;
        if !r.clock.animating(now) {
            r.painted = true;
            if height == 0 {
                r.data = None;
            }
        }
        (r.data.clone(), height)
    })
}
/// Restore concealed rows after painting at final coordinates. Input is registered
/// separately only for fully visible controls, so hidden controls cannot activate.
pub(crate) fn clipped(
    buf: &mut Renderer,
    x: i32,
    y: i32,
    w: u32,
    visible: i32,
    paint: impl FnOnce(&mut Renderer),
) {
    let (indices, _) = area(buf, x, y + visible, w, 144 - visible);
    let saved: Vec<_> = indices.iter().map(|i| buf.pixels()[*i]).collect();
    paint(buf);
    for (i, p) in indices.into_iter().zip(saved) {
        buf.pixels_mut()[i] = p;
    }
}
pub(crate) fn hide_wifi() {
    FADES.with(|f| {
        f.borrow_mut().retain(|(name, _), _| *name != "wifi-status");
    });
    let _ = disclosure(None, true);
}
pub(crate) fn animating(_now: Instant) -> bool {
    FADES.with(|f| f.borrow().values().any(|f| !f.painted)) || REVEAL.with(|r| !r.borrow().painted)
}
#[cfg(test)]
pub(crate) fn reset() {
    FADES.with(|f| f.borrow_mut().clear());
    REVEAL.with(|r| {
        *r.borrow_mut() = Reveal {
            seen: false,
            clock: HoverAnim::new(),
            data: None,
            painted: true,
        }
    });
}
