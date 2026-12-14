//! BL1753: the Sound pane's volume percent cross-fades from the old value to the new one on the same helper as the top bar.
use super::*;
use crate::sound::{SoundDevice, SoundState};
use std::time::{Duration, Instant};

fn state(volume: u8) -> SoundState {
    SoundState {
        volume_percent: volume,
        muted: false,
        default_output: Some("out".into()),
        default_input: None,
        outputs: vec![SoundDevice { id: "out".into(), name: "Speakers".into(), is_default: true, direction: crate::sound::SoundDirection::Output , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    }
}

const X: i32 = 272;
const Y: i32 = 60;
const W: u32 = 596;

fn render(volume: u8, scale: f32, reduce: bool, now: Instant) -> Renderer {
    users_motion::begin_frame(now);
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let mut theme = Theme::dark();
    theme.reduce_motion = reduce;
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(W + 304, 900, scale);
    buf.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut buf, &theme, &mut font, X, Y, W, &state(volume));
    buf
}

fn channels(p: u32) -> [i32; 3] {
    [(p & 0xff) as i32, ((p >> 8) & 0xff) as i32, ((p >> 16) & 0xff) as i32]
}

#[test]
fn bl1753_volume_percent_cross_fades_with_both_texts_present_and_a_small_shift() {
    for scale in [1.0f32, 2.0] {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let fresh = |v: u8| {
            value_motion::reset();
            render(v, scale, false, t0)
        };
        let (r_old, r_new) = (fresh(55), fresh(60));
        let stride = r_new.size_px().0;
        let (xs, ys) = (r_new.size_px().0, r_new.size_px().1);
        let px = |b: &Renderer, x: u32, y: u32| channels(b.pixels()[(y * stride + x) as usize]);
        // the volume card's label row
        let row_top = r_new.px(Y + section_h()) as u32;
        let row_bot = r_new.px(Y + section_h() + SOUND_ROW_HEIGHT as i32) as u32;
        // BL9005 (BL5298): the value sits left of the Mute label in the readout column: probe that stretch of the row only (the label and the
        // toggle are in the row too), against the card's padding there
        let (x_lo, x_hi) = (r_new.px(X + W as i32 - 220) as u32, r_new.px(X + W as i32 - 90) as u32);
        let bg = px(&r_new, x_lo, row_top + 2);
        let ink = |b: &Renderer, x: u32, y: u32| {
            let p = px(b, x, y);
            (0..3).map(|c| (p[c] - bg[c]).abs()).sum::<i32>()
        };
        let coords: Vec<(u32, u32)> = (row_top..row_bot).flat_map(|y| (x_lo..x_hi).map(move |x| (x, y))).collect();
        let strong = 60;
        let old_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink(&r_old, x, y) > strong && ink(&r_new, x, y) < 15).collect();
        let new_only: Vec<_> = coords.iter().copied().filter(|&(x, y)| ink(&r_new, x, y) > strong && ink(&r_old, x, y) < 15).collect();
        assert!(old_only.len() > 4 && new_only.len() > 4, "{scale}x the two values differ in some pixels ({} / {})", old_only.len(), new_only.len());

        value_motion::reset();
        render(55, scale, false, t0);
        let f0 = render(60, scale, false, at(1000));
        let mid = render(60, scale, false, at(1060));
        let at_t = |t: f64| sankasi_motion::micro::text_transition(t, false);
        let mean = |b: &Renderer, set: &[(u32, u32)], dy: f64| {
            let sh = (dy * scale as f64).round() as i32;
            set.iter().map(|&(x, y)| ink(b, x, (y as i32 + sh).clamp(0, ys as i32 - 1) as u32) as f64).sum::<f64>() / set.len() as f64
        };
        assert!(mean(&f0, &new_only, at_t(0.0).new_dy) >= 0.3 * mean(&r_new, &new_only, 0.0), "{scale}x the new text is readable at the first frame");
        assert!(mean(&mid, &old_only, at_t(60.0).old_dy) >= 0.1 * mean(&r_old, &old_only, 0.0), "{scale}x the old text is still there mid-transition");
        assert!(mean(&mid, &new_only, at_t(60.0).new_dy) >= 0.3 * mean(&r_new, &new_only, 0.0), "{scale}x and so is the new text");
        // the text never strays more than 4 px from where it finally sits
        let rows = |b: &Renderer| {
            let v: Vec<u32> = coords.iter().filter(|&&(x, y)| ink(b, x, y) > strong).map(|&(_, y)| y).collect();
            (*v.iter().min().unwrap() as f32, *v.iter().max().unwrap() as f32)
        };
        let (flo, fhi) = rows(&r_new);
        for b in [&f0, &mid] {
            let (lo, hi) = rows(b);
            assert!(flo - lo <= 4.0 * scale + 2.0 && hi - fhi <= 4.0 * scale + 2.0, "{scale}x shift within 4 px: {lo}..{hi} vs {flo}..{fhi}");
        }
        // the final frame is only the new text
        let end = render(60, scale, false, at(1121));
        assert_eq!(end.pixels(), r_new.pixels(), "{scale}x the last frame is the static 60%");
        assert!(!value_motion::animating(at(1121), false));
        // reduced motion: instant swap
        value_motion::reset();
        render(55, scale, true, t0);
        let swap = render(60, scale, true, at(1000));
        value_motion::reset();
        let want = render(60, scale, true, t0);
        assert_eq!(swap.pixels(), want.pixels(), "{scale}x reduced motion swaps at once");
    }
}
