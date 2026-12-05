//! BL2087, BL2088, BL2089: glass measurements taken from real captures (RGBA frames), as numbers. The review of 2026-11-28-0211 could
//! not tell whether the frost, the elevation and the small-text contrast were really on screen; these read them back from pixels:
//!
//! * frost: how the panel interior relates to the blurred and to the unblurred backdrop of a capture taken with the surface hidden;
//! * elevation: how much darker the frame is than the hidden capture at 4, 12 and 32 px outside a surface's edge;
//! * text contrast: the WCAG ratio of each small text run's ink against the background behind it.
//!
//! Every function returns its numbers. The `verdict` helpers apply a `Limits` the caller supplies; `Limits::provisional()` holds the
//! stand-in values (marked as such) until the design values are decided.
use crate::state::Rect;

/// An RGBA frame.
#[derive(Debug, Clone)]
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Capture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        Self { width, height, rgba }
    }

    pub fn px(&self, x: i32, y: i32) -> [u8; 3] {
        let (x, y) = (x.clamp(0, self.width as i32 - 1) as usize, y.clamp(0, self.height as i32 - 1) as usize);
        let i = (y * self.width as usize + x) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    pub fn luma_at(&self, x: i32, y: i32) -> f64 {
        let p = self.px(x, y);
        0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
    }
}

/// The values a verdict is judged against. NOT decided yet: `provisional` is a stand-in so the tools can run.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// an interior whose luma standard deviation is below this is a flat tint
    pub flat_stddev: f64,
    /// an interior that follows the unblurred backdrop better than the blurred one by more than this correlation is unblurred
    pub unblurred_margin: f64,
    /// a shadow layer darker than this many luma levels at its probe distance counts as detectable
    pub detect_luma: f64,
    /// WCAG ratio small text must reach (4.5 is the WCAG AA value)
    pub text_ratio: f64,
    /// text this many px tall or less is small
    pub small_px: u32,
}

impl Limits {
    /// PROVISIONAL: flat 0.5, margin 0.02, detect 0.3 are placeholders, the text values are WCAG AA and the 13 px of the row.
    pub fn provisional() -> Self {
        Limits { flat_stddev: 0.5, unblurred_margin: 0.02, detect_luma: 0.3, text_ratio: 4.5, small_px: 13 }
    }
}

// ---------------------------------------------------------------------------------------------------- frost (BL2087)

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrostScore {
    /// Pearson correlation of the panel interior with the blurred hidden backdrop (0 when the interior has no variance)
    pub corr_blurred: f64,
    /// the same with the unblurred hidden backdrop
    pub corr_unblurred: f64,
    /// standard deviation of the interior's luma
    pub interior_stddev: f64,
    /// standard deviation of the unblurred backdrop under it, for reference
    pub backdrop_stddev: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrostVerdict {
    Frosted,
    FlatTint,
    Unblurred,
}

fn box_blur(src: &[f64], w: usize, h: usize, r: usize) -> Vec<f64> {
    let pass = |src: &[f64], horizontal: bool| {
        let mut out = vec![0.0; src.len()];
        let (n, m) = if horizontal { (h, w) } else { (w, h) };
        for line in 0..n {
            for i in 0..m {
                let (lo, hi) = (i.saturating_sub(r), (i + r).min(m - 1));
                let mut sum = 0.0;
                for j in lo..=hi {
                    sum += if horizontal { src[line * w + j] } else { src[j * w + line] };
                }
                let v = sum / (hi - lo + 1) as f64;
                if horizontal { out[line * w + i] = v } else { out[i * w + line] = v }
            }
        }
        out
    };
    let mut cur = src.to_vec();
    for _ in 0..3 {
        cur = pass(&pass(&cur, true), false);
    }
    cur
}

fn pearson(a: &[f64], b: &[f64]) -> (f64, f64, f64) {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut sa, mut sb, mut sab) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        sa += (x - ma) * (x - ma);
        sb += (y - mb) * (y - mb);
        sab += (x - ma) * (y - mb);
    }
    let (sda, sdb) = ((sa / n).sqrt(), (sb / n).sqrt());
    let corr = if sa > 1e-9 && sb > 1e-9 { sab / (sa * sb).sqrt() } else { 0.0 };
    (corr, sda, sdb)
}

/// Score the interior of `panel` (inset by `inset` px, away from its edge and corners) in `shown` against `hidden`, the same frame with the
/// surface hidden, blurred with box radius `radius` (full-resolution px, three passes).
pub fn frost_score(shown: &Capture, hidden: &Capture, panel: Rect, radius: u32, inset: u32) -> FrostScore {
    let (x0, y0) = ((panel.x + inset as i32).max(0), (panel.y + inset as i32).max(0));
    let (x1, y1) = ((panel.x + panel.width as i32 - inset as i32).min(shown.width as i32), (panel.y + panel.height as i32 - inset as i32).min(shown.height as i32));
    assert!(x1 > x0 && y1 > y0, "the panel is smaller than its inset");
    // blur a window of the hidden capture wider than the interior by the blur reach, so the edges of the interior are blurred from real pixels
    let pad = 3 * radius as i32 + 2;
    let (bx0, by0) = ((x0 - pad).max(0), (y0 - pad).max(0));
    let (bx1, by1) = ((x1 + pad).min(hidden.width as i32), (y1 + pad).min(hidden.height as i32));
    let (bw, bh) = ((bx1 - bx0) as usize, (by1 - by0) as usize);
    let mut luma = Vec::with_capacity(bw * bh);
    for y in by0..by1 {
        for x in bx0..bx1 {
            luma.push(hidden.luma_at(x, y));
        }
    }
    let blurred = box_blur(&luma, bw, bh, radius as usize);
    let (mut a, mut sharp, mut soft) = (Vec::new(), Vec::new(), Vec::new());
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y - by0) as usize * bw + (x - bx0) as usize;
            a.push(shown.luma_at(x, y));
            sharp.push(luma[i]);
            soft.push(blurred[i]);
        }
    }
    let (corr_blurred, interior_stddev, _) = pearson(&a, &soft);
    let (corr_unblurred, _, backdrop_stddev) = pearson(&a, &sharp);
    FrostScore { corr_blurred, corr_unblurred, interior_stddev, backdrop_stddev }
}

pub fn frost_verdict(s: &FrostScore, l: &Limits) -> FrostVerdict {
    if s.interior_stddev < l.flat_stddev {
        FrostVerdict::FlatTint
    } else if s.corr_unblurred - s.corr_blurred > l.unblurred_margin {
        FrostVerdict::Unblurred
    } else {
        FrostVerdict::Frosted
    }
}

// ------------------------------------------------------------------------------------------------ elevation (BL2088)

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElevationScore {
    /// mean luma the frame lost against the hidden capture at 4, 12 and 32 px outside the surface edge (positive: darker)
    pub d4: f64,
    pub d12: f64,
    pub d32: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElevationVerdict {
    /// no layer detectable
    None,
    /// the contact layer (4 px) only
    ContactOnly,
    /// the contact and the ambient (32 px) layers both
    Both,
}

/// The luma lost at distance `d` outside `surface`, averaged along the middle half of each of its four sides.
fn loss_at(shown: &Capture, hidden: &Capture, surface: Rect, d: i32) -> f64 {
    let (x0, y0, x1, y1) = (surface.x, surface.y, surface.x + surface.width as i32, surface.y + surface.height as i32);
    let (mut sum, mut n) = (0.0, 0.0);
    let mut sample = |x: i32, y: i32| {
        if x >= 0 && y >= 0 && x < shown.width as i32 && y < shown.height as i32 {
            sum += hidden.luma_at(x, y) - shown.luma_at(x, y);
            n += 1.0;
        }
    };
    let (qx, qy) = (surface.width as i32 / 4, surface.height as i32 / 4);
    for x in x0 + qx..x1 - qx {
        sample(x, y0 - d);
        sample(x, y1 + d - 1);
    }
    for y in y0 + qy..y1 - qy {
        sample(x0 - d, y);
        sample(x1 + d - 1, y);
    }
    if n == 0.0 { 0.0 } else { sum / n }
}

pub fn elevation_score(shown: &Capture, hidden: &Capture, surface: Rect) -> ElevationScore {
    ElevationScore { d4: loss_at(shown, hidden, surface, 4), d12: loss_at(shown, hidden, surface, 12), d32: loss_at(shown, hidden, surface, 32) }
}

pub fn elevation_verdict(s: &ElevationScore, l: &Limits) -> ElevationVerdict {
    match (s.d4 >= l.detect_luma, s.d32 >= l.detect_luma) {
        (true, true) => ElevationVerdict::Both,
        (true, false) => ElevationVerdict::ContactOnly,
        _ => ElevationVerdict::None,
    }
}

/// A tiled or maximised window must show no shadow: true when any layer is detectable.
pub fn shows_shadow(s: &ElevationScore, l: &Limits) -> bool {
    s.d4 >= l.detect_luma || s.d12 >= l.detect_luma || s.d32 >= l.detect_luma
}

// --------------------------------------------------------------------------------------------------- contrast (BL2089)

/// A text run of a surface: its ink colour, the rectangle it covers and its height in px.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub surface: String,
    pub text: String,
    pub rect: Rect,
    pub px: u32,
    pub fg: [u8; 3],
    /// the accessible name; runs without one are not part of the gate
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunContrast {
    pub surface: String,
    pub text: String,
    pub px: u32,
    pub background: [u8; 3],
    pub ratio: f64,
    /// whether the gate looked at this run (small and named)
    pub checked: bool,
}

/// The background behind a run: the most common colour inside its rectangle (ink is the minority).
pub fn background_of(cap: &Capture, r: Rect) -> [u8; 3] {
    let mut counts: std::collections::HashMap<[u8; 3], u32> = std::collections::HashMap::new();
    for y in r.y..r.y + r.height as i32 {
        for x in r.x..r.x + r.width as i32 {
            *counts.entry(cap.px(x, y)).or_default() += 1;
        }
    }
    counts.into_iter().max_by_key(|(c, n)| (*n, *c)).map(|(c, _)| c).unwrap_or([0; 3])
}

pub fn contrast_of_runs(cap: &Capture, runs: &[TextRun], l: &Limits) -> Vec<RunContrast> {
    runs.iter()
        .map(|run| {
            let bg = background_of(cap, run.rect);
            RunContrast {
                surface: run.surface.clone(),
                text: run.text.clone(),
                px: run.px,
                background: bg,
                ratio: crate::shell::material_tier::contrast_ratio(run.fg, bg),
                checked: run.px <= l.small_px && run.name.is_some(),
            }
        })
        .collect()
}

/// The checked runs below `l.text_ratio`, in order.
pub fn contrast_failures<'a>(results: &'a [RunContrast], l: &Limits) -> Vec<&'a RunContrast> {
    results.iter().filter(|r| r.checked && r.ratio < l.text_ratio).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 400;
    const H: u32 = 300;
    const PANEL: Rect = Rect { x: 100, y: 80, width: 200, height: 140 };

    /// A stripe plate, 30 px bars: detail that a blur of radius 10 softens but does not erase.
    fn plate() -> Capture {
        let mut px = Vec::new();
        for _y in 0..H {
            for x in 0..W {
                let v = if (x / 30) % 2 == 0 { 220u8 } else { 40 };
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Capture::new(W, H, px)
    }

    /// The plate with the panel interior replaced by `f(x, y, hidden luma, blurred luma)`.
    fn with_panel(f: impl Fn(i32, i32, f64) -> f64) -> Capture {
        let mut c = plate();
        let blurred = {
            let luma: Vec<f64> = (0..H as i32).flat_map(|y| (0..W as i32).map(move |x| (x, y))).map(|(x, y)| c.luma_at(x, y)).collect();
            box_blur(&luma, W as usize, H as usize, 10)
        };
        for y in PANEL.y..PANEL.y + PANEL.height as i32 {
            for x in PANEL.x..PANEL.x + PANEL.width as i32 {
                let v = f(x, y, blurred[(y as u32 * W + x as u32) as usize]).clamp(0.0, 255.0) as u8;
                let i = ((y as u32 * W + x as u32) * 4) as usize;
                c.rgba[i..i + 3].copy_from_slice(&[v, v, v]);
            }
        }
        c
    }

    #[test]
    fn bl2087_a_flat_panel_an_unblurred_panel_and_a_blurred_panel_score_apart() {
        let hidden = plate();
        let l = Limits::provisional();
        let flat = with_panel(|_, _, _| 90.0);
        let sharp = with_panel(|x, _, _| 0.6 * if (x / 30) % 2 == 0 { 220.0 } else { 40.0 } + 0.4 * 20.0);
        let frosted = with_panel(|_, _, b| 0.6 * b + 0.4 * 20.0);
        let s_flat = frost_score(&flat, &hidden, PANEL, 10, 20);
        let s_sharp = frost_score(&sharp, &hidden, PANEL, 10, 20);
        let s_frost = frost_score(&frosted, &hidden, PANEL, 10, 20);
        assert_eq!(frost_verdict(&s_flat, &l), FrostVerdict::FlatTint);
        assert_eq!(frost_verdict(&s_sharp, &l), FrostVerdict::Unblurred);
        assert_eq!(frost_verdict(&s_frost, &l), FrostVerdict::Frosted);
        assert_eq!((s_flat.interior_stddev, s_flat.corr_blurred), (0.0, 0.0));
        assert!(s_sharp.corr_unblurred > 0.99 && s_sharp.corr_unblurred > s_sharp.corr_blurred);
        assert!(s_frost.corr_blurred > 0.99 && s_frost.corr_blurred > s_frost.corr_unblurred);
        assert!(s_frost.interior_stddev > 0.0 && s_frost.interior_stddev < s_frost.backdrop_stddev);
    }

    /// The plate with a shadow of two layers around `PANEL`: darkness `contact` * exp(-d/4) + `ambient` * exp(-d/24) at distance d.
    fn with_shadow(contact: f64, ambient: f64) -> Capture {
        let mut c = Capture::new(W, H, [200u8, 200, 200, 255].repeat((W * H) as usize));
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let dx = (PANEL.x - x).max(x - (PANEL.x + PANEL.width as i32 - 1)).max(0) as f64;
                let dy = (PANEL.y - y).max(y - (PANEL.y + PANEL.height as i32 - 1)).max(0) as f64;
                let d = dx.max(dy);
                if d > 0.0 {
                    let v = (200.0 - contact * (-d / 4.0).exp() - ambient * (-d / 24.0).exp()).round().clamp(0.0, 255.0) as u8;
                    let i = ((y as u32 * W + x as u32) * 4) as usize;
                    c.rgba[i..i + 3].copy_from_slice(&[v, v, v]);
                }
            }
        }
        c
    }

    #[test]
    fn bl2088_no_shadow_contact_only_and_both_layers_score_apart() {
        let hidden = Capture::new(W, H, [200u8, 200, 200, 255].repeat((W * H) as usize));
        let l = Limits::provisional();
        // a window in the middle of the capture, probes at 32 px stay inside it
        let none = elevation_score(&with_shadow(0.0, 0.0), &hidden, PANEL);
        let contact = elevation_score(&with_shadow(40.0, 0.0), &hidden, PANEL);
        let both = elevation_score(&with_shadow(40.0, 30.0), &hidden, PANEL);
        assert_eq!(elevation_verdict(&none, &l), ElevationVerdict::None);
        assert_eq!(elevation_verdict(&contact, &l), ElevationVerdict::ContactOnly);
        assert_eq!(elevation_verdict(&both, &l), ElevationVerdict::Both);
        assert!(both.d4 > both.d12 && both.d12 > both.d32 && both.d32 > 0.3, "{both:?}");
    }

    #[test]
    fn bl2088_a_tiled_window_with_a_faint_shadow_shows_one() {
        let hidden = Capture::new(W, H, [200u8, 200, 200, 255].repeat((W * H) as usize));
        let l = Limits::provisional();
        let clean = elevation_score(&with_shadow(0.0, 0.0), &hidden, PANEL);
        let faint = elevation_score(&with_shadow(2.0, 0.0), &hidden, PANEL);
        assert!(!shows_shadow(&clean, &l));
        assert!(shows_shadow(&faint, &l), "{faint:?}");
    }

    fn runs_capture(link_grey: u8) -> (Capture, Vec<TextRun>) {
        // white card, a link run in grey `link_grey`, a body run in near black, a 20 px heading in the same grey as the link
        let mut c = Capture::new(W, H, [255u8, 255, 255, 255].repeat((W * H) as usize));
        let mut put = |r: Rect, v: u8| {
            for y in r.y + 2..r.y + r.height as i32 - 2 {
                for x in r.x + 2..r.x + 8 {
                    let i = ((y as u32 * W + x as u32) * 4) as usize;
                    c.rgba[i..i + 3].copy_from_slice(&[v, v, v]);
                }
            }
        };
        let link = Rect { x: 20, y: 20, width: 80, height: 12 };
        let body = Rect { x: 20, y: 50, width: 80, height: 12 };
        let heading = Rect { x: 20, y: 80, width: 120, height: 20 };
        put(link, link_grey);
        put(body, 20);
        put(heading, link_grey);
        let run = |text: &str, rect: Rect, px: u32, v: u8, name: bool| TextRun { surface: "popover".into(), text: text.into(), rect, px, fg: [v, v, v], name: name.then(|| text.to_string()) };
        let runs = vec![run("Learn more", link, 12, link_grey, true), run("Body", body, 12, 20, true), run("Heading", heading, 20, link_grey, true)];
        (c, runs)
    }

    #[test]
    fn bl2089_a_link_at_3_31_to_1_fails_naming_it_all_runs_at_4_5_pass_and_large_text_is_not_checked() {
        let l = Limits::provisional();
        let white = [255u8; 3];
        let grey = (0..=255u8).min_by(|a, b| {
            let d = |v: &u8| (crate::shell::material_tier::contrast_ratio([*v; 3], white) - 3.31).abs();
            d(a).partial_cmp(&d(b)).unwrap()
        }).unwrap();
        let (cap, runs) = runs_capture(grey);
        let res = contrast_of_runs(&cap, &runs, &l);
        assert!((res[0].ratio - 3.31).abs() < 0.05, "{}", res[0].ratio);
        let bad = contrast_failures(&res, &l);
        assert_eq!(bad.len(), 1);
        assert_eq!((bad[0].surface.as_str(), bad[0].text.as_str()), ("popover", "Learn more"));
        // the 20 px heading has the same 3.31:1 and is not checked at 4.5
        assert!(!res[2].checked && res[2].ratio < 4.5);
        let (cap, runs) = runs_capture(30);
        assert!(contrast_failures(&contrast_of_runs(&cap, &runs, &l), &l).is_empty());
    }
}
