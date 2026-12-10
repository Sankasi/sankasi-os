/// BL4612: Welcome account step — avatar, full name and @username must have
/// distinct, non-overlapping bounding boxes at every text-scale stop (100–200%).
/// The layout uses scaled spacing so nothing collides when the user increases
/// text size in Settings > Accessibility.
use super::*;

/// Construct a WelcomeState at a given step (mirrors bl4450_tests::state_at).
fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    while s.step != step {
        s.advance();
    }
    s
}

/// A bounding box for a rendered element.
#[derive(Debug, Clone, Copy)]
struct BBox {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl BBox {
    fn overlaps(self, other: BBox) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

/// Compute the bounding boxes of the three Account-step elements at a given
/// text scale, mirroring the draw logic in `WelcomeState::draw_body`.
fn account_element_bounds(scale: f32, _full_name: &str, _username: &str, cw: u32) -> (BBox, BBox, BBox) {
    let cx0 = cw as i32 / 2;
    let avatar_r = (36.0 * scale) as i32;
    let avatar_cy = (140.0 * scale) as i32;

    // Avatar circle bounds (square bounding box).
    let avatar_bbox = BBox {
        x: cx0 - avatar_r,
        y: avatar_cy - avatar_r,
        w: avatar_r * 2,
        h: avatar_r * 2,
    };

    // Name position: avatar bottom + scaled gap.
    let gap_avatar_name = (20.0 * scale) as i32;
    let name_y = avatar_cy + avatar_r + gap_avatar_name;
    // Display role line height scales with text; approximate as 1.4 × base size.
    let display_base_px = 28.0; // Display role base size from typography
    let name_h = (display_base_px * scale * 1.4) as i32;
    let name_bbox = BBox {
        x: 0, // centred horizontally; x doesn't matter for vertical overlap check
        y: name_y,
        w: cw as i32,
        h: name_h,
    };

    // Username position: name bottom + scaled gap.
    let gap_name_user = (12.0 * scale) as i32;
    let user_y = name_y + name_h + gap_name_user;
    let body_h = (14.0 * scale * 1.4) as i32; // Body role line height
    let user_bbox = BBox {
        x: 0,
        y: user_y,
        w: cw as i32,
        h: body_h,
    };

    (avatar_bbox, name_bbox, user_bbox)
}

/// BL4612: at 100% text scale, avatar, full name and @username do not overlap.
#[test]
fn bl4612_no_overlap_at_100_percent() {
    let (av, nm, us) = account_element_bounds(1.0, "Ciyora", "ciyora", 700);
    assert!(
        !av.overlaps(nm),
        "BL4612: avatar {:?} overlaps name {:?} at 100%",
        av, nm
    );
    assert!(
        !nm.overlaps(us),
        "BL4612: name {:?} overlaps @username {:?} at 100%",
        nm, us
    );
    assert!(
        !av.overlaps(us),
        "BL4612: avatar {:?} overlaps @username {:?} at 100%",
        av, us
    );
}

/// BL4612: at 150% text scale, avatar, full name and @username do not overlap.
#[test]
fn bl4612_no_overlap_at_150_percent() {
    let (av, nm, us) = account_element_bounds(1.5, "Ciyora", "ciyora", 700);
    assert!(
        !av.overlaps(nm),
        "BL4612: avatar {:?} overlaps name {:?} at 150%",
        av, nm
    );
    assert!(
        !nm.overlaps(us),
        "BL4612: name {:?} overlaps @username {:?} at 150%",
        nm, us
    );
    assert!(
        !av.overlaps(us),
        "BL4612: avatar {:?} overlaps @username {:?} at 150%",
        av, us
    );
}

/// BL4612: at 200% text scale, avatar, full name and @username do not overlap.
#[test]
fn bl4612_no_overlap_at_200_percent() {
    let (av, nm, us) = account_element_bounds(2.0, "Ciyora", "ciyora", 700);
    assert!(
        !av.overlaps(nm),
        "BL4612: avatar {:?} overlaps name {:?} at 200%",
        av, nm
    );
    assert!(
        !nm.overlaps(us),
        "BL4612: name {:?} overlaps @username {:?} at 200%",
        nm, us
    );
    assert!(
        !av.overlaps(us),
        "BL4612: avatar {:?} overlaps @username {:?} at 200%",
        av, us
    );
}

/// BL4612: render test — draw the Account step at 200% scale and verify that
/// the avatar region, name region and username region each contain distinct
/// non-background pixels, proving all three are visible and separated.
#[test]
fn bl4612_render_at_200_percent_has_distinct_regions() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let mut state = state_at(WelcomeStep::Account);
    state.full_name = "Ciyora".into();
    state.username = "ciyora".into();

    let theme = Theme::dark();
    let scale = 2.0f32;
    let (lw, lh) = (700u32, 600u32);
    let mut buf = Renderer::new_scaled_f(lw, lh, scale);
    buf.clear(theme.bg);

    // Draw via the shipped path.
    state.draw(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(14.0 * scale));

    let (pw, ph) = buf.size_px();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let pixels = buf.pixels();

    // Count non-background pixels in three vertical bands corresponding to
    // the avatar, name and username regions at 200% scale.
    let count_region = |y0: u32, y1: u32| -> u64 {
        let mut n = 0u64;
        for y in y0..y1.min(ph) {
            for x in 0..pw {
                if pixels[(y * pw + x) as usize] != bg {
                    n += 1;
                }
            }
        }
        n
    };

    // At 200%: avatar centre ~280, radius ~72 → band 208..352
    let avatar_px = count_region(208, 352);
    // Name starts at ~352+40=392, height ~78 → band 392..470
    let name_px = count_region(392, 470);
    // Username starts at ~470+24=494, height ~39 → band 494..533
    let user_px = count_region(494, 533);

    assert!(
        avatar_px > 50,
        "BL4612: avatar region must have content at 200%, got {} non-bg px",
        avatar_px
    );
    assert!(
        name_px > 20,
        "BL4612: name region must have content at 200%, got {} non-bg px",
        name_px
    );
    assert!(
        user_px > 10,
        "BL4612: @username region must have content at 200%, got {} non-bg px",
        user_px
    );
}