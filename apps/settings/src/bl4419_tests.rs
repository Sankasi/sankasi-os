//! BL4419 (design review 17:39, Settings > Network 1.5/5): since Settings is whole-window glass (BL4411), every frame is
//! drawn three times: the normal frame, then on black and on white, the pair giving the premultiplied alpha frame
//! (`glass_frame`). The Network crossfades kept one state per area: each pass found a "new" target and replayed the
//! previous pass's pixels, so the black pass showed the white one's. The derived frame had pale/white slabs for the
//! status card and the wired details, unreadable text and white square corners, on every frame.
use super::*;
use crate::panels::{hits, users_motion};
use std::time::{Duration, Instant};

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// One pass of the pane, as `glass_frame` makes it: `key` is the root fill of the pass (None: the normal frame).
fn pass(snapshot: &network::Snapshot, theme: &Theme, key: Option<[u8; 3]>, t: Instant) -> Renderer {
    users_motion::begin_frame(t);
    hits::clear();
    panels::reset_content_bottom();
    sankasi_toolkit::window_focus::set_glass_key(key);
    let mut r = Renderer::new(760, 320);
    r.clear(key.unwrap_or(theme.bg));
    panels::draw_network_snapshot(&mut r, theme, &mut FontCache::new(13.), 20, 20, 700, snapshot.clone());
    sankasi_toolkit::window_focus::set_glass_key(None);
    r
}

/// The acrylic frame at `t`; `fresh`: each pass drawn with no animation history (what a settled frame must equal).
fn glass(snapshot: &network::Snapshot, theme: &Theme, t: Instant, fresh: bool) -> Vec<u32> {
    let gt = sankasi_toolkit::vibrancy::glass_theme(theme);
    if fresh {
        panels::reset_animations();
    }
    let _ = pass(snapshot, theme, None, t);
    if fresh {
        panels::reset_animations();
    }
    let b = pass(snapshot, &gt, Some(BLACK), t);
    if fresh {
        panels::reset_animations();
    }
    let w = pass(snapshot, &gt, Some(WHITE), t);
    sankasi_toolkit::vibrancy::premultiplied_from_black_white(b.pixels(), w.pixels())
}

fn wired(on: bool) -> network::Snapshot {
    let mut s = network::Snapshot { adapter: false, available: true, ..Default::default() };
    if on {
        s.status.wired_connected = true;
        s.status.wired_interface = Some("enp0s31f6".into());
        s.status.wired_ip = Some("10.10.0.32".into());
        s.status.wired_speed = Some(1000);
    }
    s
}

#[test]
fn bl4419_the_network_cards_on_glass_settle_to_the_frame_drawn_without_animation_in_light_and_dark() {
    for dark in [true, false] {
        network::join::cancel();
        panels::reset_animations();
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        theme.reduce_motion = false;
        let t = Instant::now();
        // the pane opens with no cable, then the cable comes in; frames go on long after the 140 ms crossfades end
        let _ = glass(&wired(false), &theme, t, false);
        let on = wired(true);
        let mut frame = Vec::new();
        for ms in (0..=1000).step_by(50) {
            frame = glass(&on, &theme, t + Duration::from_millis(ms), false);
        }
        let want = glass(&on, &theme, t + Duration::from_millis(1000), true);
        let differ = frame.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(
            differ, 0,
            "{} theme: {differ} pixels of the settled Network frame on glass differ from the frame drawn without animation history",
            if dark { "dark" } else { "light" }
        );
    }
    panels::reset_animations();
}
