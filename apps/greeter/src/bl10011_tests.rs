//! BL10011 (owner/login-screen-not-redesigned): the five faults the PC5 capture
//! of build be61ee3 reported on the login screen - the dark ellipse behind the
//! clock with the date under the time, the name in a pill, the glass card with a
//! large white circle across it, the blue Log In button, and Sleep / Restart /
//! Shut Down drawn over Log Out / Switch User. Each test renders the shipped
//! `GreeterUi::draw` path and measures its pixels, so the acceptance stays on
//! the code the greeter actually runs.

use super::*;

const W: u32 = 1920;
const H: u32 = 1080;

fn login(password: &str) -> LoginState {
    LoginState {
        users: vec![
            GreeterUser { name: "debian".into(), uid: 1000, avatar_path: None },
            GreeterUser { name: "robin".into(), uid: 1001, avatar_path: None },
            GreeterUser { name: "sktest".into(), uid: 1002, avatar_path: None },
        ],
        selected_user: 0,
        password: password.into(),
        error: None,
        caps_lock: false,
        greetd_sock: String::new(),
        ..Default::default()
    }
}

/// The shipped path: layout, then draw.
fn render(login: &LoginState, theme: Theme, clock: &str) -> (Renderer, GreeterUi) {
    let mut ui = GreeterUi::new(login);
    ui.clock_text = clock.into();
    ui.layout(W, H, login);
    let mut buf = Renderer::new(W, H);
    let (mut fd, mut fh, mut fb, mut fc) = (
        FontCache::new(40.0),
        FontCache::new(13.0),
        FontCache::new(13.0),
        FontCache::new(12.0),
    );
    ui.draw(&mut buf, &theme, &mut fd, &mut fh, &mut fb, &mut fc, login);
    (buf, ui)
}

fn px(buf: &Renderer, x: i32, y: i32) -> u32 {
    let w = buf.size().0 as usize;
    buf.pixels()[(y as u32 * w as u32 + x as u32) as usize]
}

fn channel(p: u32, shift: u32) -> i32 {
    ((p >> shift) & 0xFF) as i32
}

fn lum(p: u32) -> i32 {
    (channel(p, 16) * 29 + channel(p, 8) * 150 + channel(p, 0) * 19) / 256
}

/// Whether two pixels are within `tol` on every channel.
fn close(a: u32, b: u32, tol: i32) -> bool {
    (0..3).all(|i| (channel(a, 16 - 8 * i) - channel(b, 16 - 8 * i)).abs() <= tol)
}

/// The rows of `buf` in `y0..y1` that differ from `bare`, as vertical clusters.
/// The wallpaper is a gradient, so a single reference pixel would call every row
/// inked; the difference has to be taken row by row.
fn ink_rows(buf: &Renderer, bare: &Renderer, x0: i32, x1: i32, y0: i32, y1: i32, tol: i32) -> Vec<(i32, i32)> {
    let w = buf.size().0 as usize;
    let mut clusters: Vec<(i32, i32)> = Vec::new();
    let mut start: Option<i32> = None;
    for y in y0..y1 {
        let mut inked = false;
        for x in (x0..x1).step_by(2) {
            let i = (y as u32 * w as u32 + x as u32) as usize;
            if !close(buf.pixels()[i], bare.pixels()[i], tol) {
                inked = true;
                break;
            }
        }
        match (inked, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                clusters.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        clusters.push((s, y1));
    }
    clusters
}

/// The same login with no clock text: the backdrop the clock is drawn on.
fn bare_render(login: &LoginState) -> Renderer {
    let mut bare = GreeterUi::new(login);
    bare.clock_text = String::new();
    bare.layout(W, H, login);
    let mut buf = Renderer::new(W, H);
    let theme = Theme::dark();
    let (mut fd, mut fh, mut fb, mut fc) = (
        FontCache::new(40.0),
        FontCache::new(13.0),
        FontCache::new(13.0),
        FontCache::new(12.0),
    );
    bare.draw(&mut buf, &theme, &mut fd, &mut fh, &mut fb, &mut fc, login);
    buf
}

/// How many pixels in a box differ from the wallpaper on their own row, sampled
/// from a column far from every control. Used where a reference render would
/// draw the same thing (the name, the bottom row's labels).
fn ink_over_wallpaper(buf: &Renderer, x0: i32, x1: i32, y0: i32, y1: i32, wall_x: i32) -> usize {
    let mut n = 0;
    for y in y0..y1 {
        let wall = px(buf, wall_x, y);
        for x in x0..x1 {
            if !close(px(buf, x, y), wall, 24) {
                n += 1;
            }
        }
    }
    n
}

/// The fault the PC5 capture reported, as pixels: a dark ellipse behind the
/// clock (macOS's old Big Sur login window, and what a scrim would look like
/// here). `GreeterUi::draw` must never paint one.
fn ellipse_behind_clock(rx: f32, ry: f32) -> Renderer {
    let (px, py) = Renderer::new(W, H).size_px();
    let l = login("");
    let mut out = render(&l, Theme::dark(), "Thursday, December 17  11:15 AM").0;
    let (cx, cy) = (px as f32 / 2.0, py as f32 * 0.12);
    out.pixels_mut().iter_mut().enumerate().for_each(|(i, p)| {
        let (x, y) = (i as u32 % px, i as u32 / px);
        let d = ((x as f32 - cx) / rx).powi(2) + ((y as f32 - cy) / ry).powi(2);
        if d <= 1.0 {
            // 45 % black over what is there
            let f = |s: u32| ((((*p >> s) & 0xff) * 14 / 10) as u32) << s;
            *p = f(16) | f(8) | f(0);
        }
    });
    out
}

/// The largest per-channel distance between two pixels.
fn chan_dist(a: u32, b: u32) -> i32 {
    (0..3).map(|i| (channel(a, 16 - 8 * i) - channel(b, 16 - 8 * i)).abs()).max().unwrap_or(0)
}

/// The wallpaper and its 15 % dim alone - the backdrop every login control is
/// drawn on - taken the same way `draw_with_fonts` takes it (the user's blurred
/// wallpaper when one loads, the colourful gradient when none does).
fn wallpaper_ref(login: &LoginState) -> Renderer {
    let ui = GreeterUi::new(login);
    let mut buf = Renderer::new(W, H);
    let loaded = ui.load_and_draw_wallpaper(&mut buf, login.selected_username());
    let (bw, bh) = buf.size_px();
    if !loaded {
        login_backdrop(&mut buf);
    } else {
        sankasi_toolkit::login_glass::vivid_backdrop_argb(buf.pixels_mut(), bw, bh);
    }
    login_mac::dim_argb(buf.pixels_mut());
    buf
}

/// 1. The clock: the date small ABOVE the large time, in the top quarter, with
/// nothing painted behind them - no dark ellipse, glass or scrim.
#[test]
fn bl10011_clock_is_date_above_time_with_no_ellipse_behind() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let l = login("");
        let (buf, ui) = render(&l, theme.clone(), "Thursday, December 17  11:15 AM");
        let cx = (W / 2) as i32;
        let bare_buf = bare_render(&l);
        let band = (cx - 620, cx + 620, 0, (H as i32) / 3);
        // Glyph-level bands: at a loose tolerance the two soft shadows bridge the
        // gap between date and time into one band, so the order is read from the
        // glyph ink itself.
        let clusters = ink_rows(&buf, &bare_buf, band.0, band.1, band.2, band.3, 30);
        assert_eq!(clusters.len(), 2, "BL10011 ({name}): the clock block is a date and a time, two rows of ink (got {clusters:?})");
        let (d0, d1) = clusters[0];
        let (t0, t1) = clusters[1];
        assert!(d1 < t0, "BL10011 ({name}): the date ({}..{}) sits above the time ({}..{})", d0, d1, t0, t1);
        let (date_h, time_h) = (d1 - d0, t1 - t0);
        assert!(date_h * 3 < time_h,
            "BL10011 ({name}): the date's band is {date_h} px and the time's {time_h} px - the date is small above a large time");
        assert!(d0 < (H as i32) / 4, "BL10011 ({name}): the clock block starts {d0} px down, in the top quarter");
        assert!(time_h > 55, "BL10011 ({name}): the time band is {time_h} px (≈96 px text)");

        // Nothing but the glyphs (and their soft shadows, 16 px around the ink)
        // differs from the bare backdrop: an ellipse or a scrim would change
        // hundreds of pixels well outside that.
        let w = buf.size().0 as usize;
        let mut outside = 0u64;
        let mut changed = 0u64;
        for y in band.2..band.3 {
            for x in (band.0..band.1).step_by(2) {
                let i = (y as u32 * w as u32 + x as u32) as usize;
                if !close(buf.pixels()[i], bare_buf.pixels()[i], 8) {
                    changed += 1;
                    if y < d0 - 16 || y > t1 + 16 {
                        outside += 1;
                    }
                }
            }
        }
        assert_eq!(outside, 0,
            "BL10011 ({name}): {outside} pixels outside the clock's own rows changed - something is painted behind the clock");
        assert!(changed > 400, "BL10011 ({name}): the clock's glyphs drew only {changed} pixels");
        assert!(!ui.clock_text.is_empty(), "BL10011 ({name}): the render had no clock text");

        // The control for this fault: a dark ellipse of the capture's size (about
        // 800x300 px at 1080p) behind the clock is clearly detectable here, so
        // "nothing behind the clock" is a measured statement, not a loose one.
        let (rx, ry) = (W as f32 * 800.0 / 1920.0 / 2.0, H as f32 * 300.0 / 1080.0 / 2.0);
        let with_ellipse = ellipse_behind_clock(rx, ry);
        let mut ellipse_seen = 0u64;
        for y in band.2..band.3 {
            for x in (band.0..band.1).step_by(2) {
                if !close(buf.pixels()[(y as usize) * w + x as usize], with_ellipse.pixels()[(y as usize) * w + x as usize], 8) {
                    ellipse_seen += 1;
                }
            }
        }
        assert!(ellipse_seen > 1000,
            "BL10011 ({name}): the control failed - an {rx:.0}x{ry:.0} ellipse behind the clock differs from the render in only {ellipse_seen} pixels, so this test could not see the fault");
    }
}

/// 2. The name is plain text: no pill or chip behind it, on either theme.
#[test]
fn bl10011_the_name_has_no_pill_background() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let l = login("");
        let (buf, ui) = render(&l, theme.clone(), "Thursday, December 17  11:15 AM");
        let cx = (W / 2) as i32;
        let name_y = ui.layout.avatar_cy + ui.layout.avatar_r as i32 + 4;
        // A column just left of the name's middle: under a pill this is pill
        // fill, and 70 px above it is bare wallpaper, so the two differ.
        let beside = px(&buf, cx - 130, name_y + 10);
        let above = px(&buf, cx - 130, name_y - 60);
        assert!(close(beside, above, 40),
            "BL10011 ({name}): beside the name reads {beside:?} and the wallpaper 70 px above reads {above:?} - the name still sits on a pill");
        let drawn = ink_over_wallpaper(&buf, cx - 90, cx + 90, name_y, name_y + 26, cx - 420);
        assert!(drawn > 40, "BL10011 ({name}): the name drew only {drawn} pixels");
    }
}

/// 3. No card, and no large circle across it: the wallpaper runs straight
/// through the account block, so nothing was painted behind the avatar - while
/// the avatar itself is there.
#[test]
fn bl10011_no_card_and_no_circle_across_the_account_block() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let l = login("");
        let (buf, ui) = render(&l, theme.clone(), "Thursday, December 17  11:15 AM");
        let cx = (W / 2) as i32;
        let y = ui.layout.avatar_cy;
        let r = ui.layout.avatar_r as i32;
        // The control: the avatar is painted - its centre is the grey disc, not
        // the wallpaper behind it. (The old design's edge-step control is gone:
        // a grey disc on a blue wallpaper is a low-luminance edge, and the test
        // would fail on the paint itself.)
        let wall = wallpaper_ref(&l);
        let centre = chan_dist(px(&buf, cx, y), px(&wall, cx, y));
        assert!(centre > 40,
            "BL10011 ({name}): the avatar's centre differs from the wallpaper by only {centre} - the avatar is not painted");
        // The biggest luminance step between neighbouring columns across a 40 px
        // band, taken just outside the avatar: the old glass card's edge was a
        // hard step, and so was the old large white circle crossing the card.
        let step_at = |x: i32| -> i32 {
            let mut worst = 0;
            for dy in -20..20 {
                let a = lum(px(&buf, x - 1, y + dy));
                let b = lum(px(&buf, x + 1, y + dy));
                worst = worst.max((a - b).abs());
            }
            worst
        };
        let beside_avatar = step_at(cx - r - 30);
        assert!(beside_avatar < 30,
            "BL10011 ({name}): a {beside_avatar} px step runs across the screen 30 px from the avatar - a card or a circle is drawn there");
        // And across the avatar's whole row: no hard edge anywhere that is not
        // one of the avatars themselves (the chosen one and the others beside it).
        let mut excluded: Vec<(i32, i32)> = vec![(cx - r - 8, cx + r + 8)];
        for &(_, tx, _ty, tw, _th) in ui.layout.avatar_row.iter() {
            excluded.push((tx - 8, tx + tw as i32 + 8));
        }
        let mut worst = 0;
        let mut worst_x = 0;
        for x in 100..(W as i32 - 100) {
            if excluded.iter().any(|&(a, b)| x >= a && x <= b) {
                continue;
            }
            let s = step_at(x);
            if s > worst {
                worst = s;
                worst_x = x;
            }
        }
        assert!(worst < 30,
            "BL10011 ({name}): a {worst} px step runs across the screen at x={worst_x} on the avatar's row - a card or a circle is drawn there");
    }
}

/// 4. No blue Log In button: the field is the one small capsule of macOS's
/// login window, nothing large is drawn under it (the old button was a 320x48
/// accent capsule below the field), and the submit is the arrow inside the
/// field's right end, there only once something is typed. (Counting accent
/// pixels is not a usable measure here: the wallpaper itself is accent blue.)
#[test]
fn bl10011_there_is_no_blue_log_in_button_and_the_arrow_appears_when_typed() {
    let cx = (W / 2) as i32;
    let empty = login("");
    let (buf, ui) = render(&empty, Theme::dark(), "Thursday, December 17  11:15 AM");
    let (fx, fy, fw, fh) = ui.layout.password_field;
    // one small centred capsule (macOS: 220x28)
    assert!(fw as i32 <= 260 && fh as i32 <= 44,
        "BL10011: the field is {fw}x{fh} - too large to be the one macOS capsule");
    assert!((fx + fw as i32 / 2 - cx).abs() <= 2,
        "BL10011: the field ({fx},{fy} {fw}x{fh}) is not centred on the screen");
    // nothing large under the field: the 340x56 region below it is bare wallpaper
    let wall = wallpaper_ref(&empty);
    let (x0, y0, x1, y1) = (cx - 170, fy + fh as i32 + 2, cx + 170, fy + fh as i32 + 58);
    let mut below = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if !close(px(&buf, x, y), px(&wall, x, y), 30) {
                below += 1;
            }
        }
    }
    assert!(below < 100,
        "BL10011: {below} pixels under the field differ from the wallpaper - a button is drawn there");
    // the arrow is the field's own right end, not a separate control below it
    let (ax, ay, aw, ah) = ui.layout.sign_in_button;
    assert!(ax + aw as i32 <= fx + fw as i32 + 1 && ay >= fy && ay + ah as i32 <= fy + fh as i32,
        "BL10011: the submit arrow ({ax},{ay} {aw}x{ah}) is inside the field ({fx},{fy} {fw}x{fh})");
    // and it appears only once something is typed
    let typed = login("secret");
    let (buf_typed, _) = render(&typed, Theme::dark(), "Thursday, December 17  11:15 AM");
    let mut arrow = 0;
    for y in ay..ay + ah as i32 {
        for x in ax..ax + aw as i32 {
            if !close(px(&buf_typed, x, y), px(&buf, x, y), 20) {
                arrow += 1;
            }
        }
    }
    assert!(arrow > 30,
        "BL10011: typing changed only {arrow} pixels of the arrow's rect - the submit arrow does not appear when typed");
}

/// 5. The bottom row: Sleep, Restart, Shut Down and Switch User are four
/// separate targets that overlap neither each other nor the account block, and
/// each carries its own label.
#[test]
fn bl10011_the_bottom_row_targets_do_not_overlap() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let l = login("");
        let (buf, ui) = render(&l, theme.clone(), "Thursday, December 17  11:15 AM");
        let labels = ["Sleep", "Restart", "Shut Down", "Switch User"];
        let mut rects: Vec<(&str, (i32, i32, u32, u32))> = vec![
            (labels[0], ui.layout.power_suspend),
            (labels[1], ui.layout.power_restart),
            (labels[2], ui.layout.power_shutdown),
        ];
        if let Some(r) = ui.layout.switch_user_button {
            rects.push((labels[3], r));
        }
        assert_eq!(rects.len(), 4, "BL10011 ({name}): the bottom row has four actions (Sleep, Restart, Shut Down, Switch User)");
        // The account block is well clear of the bottom row.
        let (_, fy, _, fh) = ui.layout.password_field;
        let account_bottom = fy + fh as i32 + 24;
        for (label, (rx, ry, rw, rh)) in &rects {
            assert!(*ry > account_bottom,
                "BL10011 ({name}): {label} (y={ry}) is drawn over the account block (which ends at {account_bottom})");
            assert!(*ry + *rh as i32 <= H as i32, "BL10011 ({name}): {label} runs off the bottom of the screen");
            // its own label is drawn under it
            let drawn = ink_over_wallpaper(&buf, *rx - 24, *rx + *rw as i32 + 24, *ry, *ry + *rh as i32, (W / 2) as i32 - 700);
            assert!(drawn > 40, "BL10011 ({name}): {label} draws nothing");
        }
        // no two targets overlap
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let (a, b) = (rects[i].1, rects[j].1);
                let overlap_x = a.0 < b.0 + b.2 as i32 && b.0 < a.0 + a.2 as i32;
                let overlap_y = a.1 < b.1 + b.3 as i32 && b.1 < a.1 + a.3 as i32;
                assert!(!(overlap_x && overlap_y),
                    "BL10011 ({name}): {} and {} overlap - one is drawn over the other", rects[i].0, rects[j].0);
            }
        }
        // and the greeter no longer offers a Log Out at all
        for (label, _) in &tree_labels(&ui, &l) {
            assert!(!label.contains("Log Out"), "BL10011 ({name}): '{}' is still offered on the login screen", label);
        }
    }
}

fn tree_labels(ui: &GreeterUi, l: &LoginState) -> Vec<(String, (i32, i32, u32, u32))> {
    ui.a11y_tree(l).into_iter().map(|(_, label, rect)| (label, rect)).collect()
}
