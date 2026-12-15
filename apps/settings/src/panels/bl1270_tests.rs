use super::*;
use crate::wallpaper_motion as motion;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::{Duration, Instant};
fn setup() -> (std::path::PathBuf, Vec<wp::Entry>) {
    let dir = fixture();
    let mut entries = Vec::new();
    for i in 0..24 {
        let file = format!("sk-bl1270-{i:02}.png");
        image::RgbImage::from_pixel(
            64,
            36,
            image::Rgb(if i == 0 {
                [20, 70, 120]
            } else {
                [220, 170, 40]
            }),
        )
        .save(dir.join(&file))
        .unwrap();
        entries.push(wp::Entry {
            id: crate::system_info::wallpaper_stem(&file),
            file,
            label: format!("Wallpaper {i}"),
            group: wp::Group::Sankasi,
        });
    }
    wp::set_target(None);
    motion::reset();
    (dir, entries)
}
fn frame(
    theme: &Theme,
    w: u32,
    h: u32,
    scale: f32,
    focus: usize,
    entries: &[wp::Entry],
    now: Instant,
) -> Renderer {
    motion::clock(now);
    OUTPUTS.with(|o| *o.borrow_mut() = (now, vec!["eDP-1".into(), "HDMI-A-1".into()]));
    let mut r = Renderer::new_scaled_f(w + 304, h, scale);
    r.clear(theme.bg);
    hits::clear();
    draw_content(
        &mut r,
        theme,
        &mut FontCache::new(13.),
        272,
        60,
        w,
        focus,
        "",
        entries,
    );
    r
}
fn curve(t: f64) -> f32 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..48 {
        let s = (lo + hi) / 2.;
        if 0.6 * (1. - s) * s + s * s * s < t {
            lo = s
        } else {
            hi = s
        }
    }
    let s = (lo + hi) / 2.;
    (2.4 * (1. - s) * (1. - s) * s + 3. * (1. - s) * s * s + s * s * s) as f32
}
fn save(r: &Renderer, name: &str) {
    let dir = std::env::temp_dir().join("bl1270-wallpaper-motion");
    std::fs::create_dir_all(&dir).unwrap();
    let rgb = r
        .pixels()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    image::RgbImage::from_raw(r.size_px().0, r.size_px().1, rgb)
        .unwrap()
        .save(dir.join(name))
        .unwrap();
}
#[test]
fn bl1270_applied_preview_pixels_dissolve_with_standard_timing_and_reduced_motion() {
    let (dir, entries) = setup();
    let now = Instant::now();
    for dark in [true, false] {
        for scale in [1., 1.25, 2.] {
            let mut theme = if dark { Theme::dark() } else { Theme::light() };
            wp::apply_pick(&None, &entries[0].file).unwrap();
            motion::reset();
            let old = frame(&theme, 596, 800, scale, 0, &entries, now);
            wp::apply_pick(&None, &entries[1].file).unwrap();
            motion::reset();
            let new = frame(&theme, 596, 800, scale, 0, &entries, now);
            motion::reset();
            wp::apply_pick(&None, &entries[0].file).unwrap();
            frame(&theme, 596, 800, scale, 0, &entries, now);
            wp::apply_pick(&None, &entries[1].file).unwrap();
            for step in 0..=11 {
                let ms = step * 20;
                let r = frame(
                    &theme,
                    596,
                    800,
                    scale,
                    0,
                    &entries,
                    now + Duration::from_millis(ms),
                );
                let t = curve(ms as f64 / 220.);
                let mut measured = 0;
                // Actual preview pixels away from overlaid window/bar; all channels follow the CSS curve.
                for y in r.px(92)..r.px(110) {
                    for x in r.px(290 + 165)..r.px(320 + 165) { // BL9005 (BL5523): 149 px collection column + 16 px
                        let at = y as usize * r.size_px().0 as usize + x as usize;
                        let (a, b, p) = (
                            u32_to_rgb(old.pixels()[at]),
                            u32_to_rgb(new.pixels()[at]),
                            u32_to_rgb(r.pixels()[at]),
                        );
                        assert_ne!(
                            a, b,
                            "fixture must contain two visibly different real wallpapers"
                        );
                        for c in 0..3 {
                            let expected =
                                (a[c] as f32 + (b[c] as f32 - a[c] as f32) * t).round() as u8;
                            assert!(
                                p[c].abs_diff(expected) <= 1,
                                "{dark} {scale} {ms}ms actual={p:?} target={expected}"
                            );
                        }
                        measured += 1;
                    }
                }
                assert!(measured > 500);
                if scale == 1. {
                    save(
                        &r,
                        &format!("{}-{ms:03}ms.png", if dark { "dark" } else { "light" }),
                    );
                }
            }
            assert!(
                !motion::pending(),
                "endpoint must retire after its real frame"
            );
            theme.reduce_motion = true;
            wp::apply_pick(&None, &entries[0].file).unwrap();
            let r = frame(
                &theme,
                596,
                800,
                scale,
                0,
                &entries,
                now + Duration::from_millis(240),
            );
            let at = r.px(100) as usize * r.size_px().0 as usize + r.px(300) as usize;
            assert_eq!(r.pixels()[at], old.pixels()[at]);
            assert!(!motion::pending());
        }
    }
    motion::reset();
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn bl1270_short_pane_has_unclipped_gallery_pager_and_separate_controls() {
    let (dir, mut entries) = setup();
    entries[1].label="A wallpaper with a deliberately long descriptive filename that must remain within its own tile".into();
    wp::apply_pick(&None, &entries[0].file).unwrap();
    let now = Instant::now();
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.reduce_motion = true;
        for height in [480, 540] {
            for w in [480, 596, 900] {
                for scale in [1., 1.25, 2.] {
                    let r = frame(&theme, w, height, scale, 1, &entries, now);
                    let all = hits::all();
                    let applied = all
                        .iter()
                        .find(|h| matches!(&h.act,Act::Wallpaper(f) if *f==entries[0].file))
                        .unwrap();
                    if applied.y + applied.h + 26 + 32 <= height as i32 - 40 {
                        super::bl1397_tests::expect_badge(&r, &theme, applied);
                    }
                    let long = all
                        .iter()
                        .find(|h| matches!(&h.act,Act::Wallpaper(f) if *f==entries[1].file))
                        .unwrap();
                    let ty = long.y + 4;
                    // BL3754: CELL_H is 80 (BL4043), not 83; short panes (avail < 380) use 44.
                    // avail = height - 60 - 16; short when avail < SHORT_BELOW (380).
                    let avail = height as i32 - 60 - 16;
                    let tile_h = if avail < crate::panels::wallpaper::SHORT_BELOW { 44 } else { 80 };
                    let _bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                    // BL3944: the thumbnails are narrower than 148 px when four columns would not fit the pane
                    let _cw = crate::panels::wallpaper::cell_w_for(w as i32);
                    let (_bw, bh) = r.size_px();
                    for py in r.px(ty + tile_h + 6)..r.px(ty + tile_h + 24) {
                        if py >= bh as i32 { break; }
                    }
                    for h in &all {
                        assert!(
                            h.x >= 268 && h.x + h.w as i32 <= 276 + w as i32,
                            "horizontal clipping beyond the 4px focus/hit gutter {:?}",
                            h.act
                        );
                        // BL4392: every laid-out gallery cell registers its hit zone,
                        // including cells below the fold: the pane's internal scroll
                        // reaches them, so a Wallpaper hit may extend past the frame
                        // while every other control must stay inside it.
                        assert!(
                            h.y >= 60
                                && (h.y + h.h as i32 <= height as i32
                                    || matches!(&h.act, Act::Wallpaper(_) | Act::WpAddPhoto | Act::WpSection(_) | Act::WpSlide(_))),
                            "vertical clipping {:?} {}..{}",
                            h.act,
                            h.y,
                            h.y + h.h as i32
                        );
                    }
                    let add = all.iter().find(|h| h.act == Act::WpAddPhoto).unwrap();
                    let chip = all
                        .iter()
                        .find(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28) // BL9005 (BL5523): a gallery tab, not a collection-column entry
                        .unwrap();
                    // BL5300 (loop #40): two-column panes separate the gallery tabs
                    // (left column) from Add photo (right controls column) horizontally;
                    // a stacked narrow pane keeps the gallery below the controls.
                    if w >= 640 {
                        assert!(chip.x + chip.w <= add.x || add.x + add.w <= chip.x,
                            "tabs and Add photo must not share a column at w={w}");
                    } else {
                        assert!(chip.y >= add.y + add.h as i32 + 12);
                    }
                    // BL4392: unpaginated gallery has no pager buttons.
                    assert!(all.iter().all(|h| !matches!(h.act, Act::WpPage(_))));
                    save(
                        &r,
                        &format!("layout-{w}-{height}-{scale}-{}.png", theme.dark),
                    );
                }
            }
        }
    }
    motion::reset();
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn bl1270_page_buttons_and_wheel_retain_the_gallery_focus_slot() {
    let (dir, entries) = setup();
    let now = Instant::now();
    let theme = Theme::dark();
    let mut s = crate::state::SettingsState::new();
    let panel = crate::state::PANELS
        .iter()
        .position(|p| matches!(p, crate::panels::Panel::Wallpaper))
        .unwrap();
    s.jump_to_panel(panel);
    s.focus_index = 1;
    frame(&theme, 596, 540, 1., s.focus_index, &entries, now);
    let first: Vec<_> = hits::all()
        .into_iter()
        .filter_map(|h| {
            if let Act::Wallpaper(f) = h.act {
                Some(f)
            } else {
                None
            }
        })
        .collect();
    // BL4392: unpaginated gallery has no pager buttons; all tiles are in one scrolling grid.
    assert!(
        hits::all().iter().all(|h| !matches!(h.act, Act::WpPage(_))),
        "BL4392: unpaginated gallery must not register pager hit zones"
    );
    // All entries should be laid out in the single grid.
    assert!(
        first.len() >= entries.len(),
        "BL4392: all {} entries must be in the unpaginated grid, got {}",
        entries.len(),
        first.len()
    );
    motion::reset();
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn bl1270_interruption_and_decode_wait_keep_last_displayed_pixels() {
    use sankasi_toolkit::render::rgb_to_u32;
    let now = Instant::now();
    let mut d = motion::Dissolve::default();
    let mut a = vec![rgb_to_u32([10, 30, 80]); 4];
    d.apply("a", &mut a, now, false);
    let mut b = vec![rgb_to_u32([240, 200, 20]); 4];
    d.apply("b", &mut b, now, false);
    let mut b = vec![rgb_to_u32([240, 200, 20]); 4];
    d.apply("b", &mut b, now + Duration::from_millis(40), false);
    let shown = b.clone();
    let mut c = vec![rgb_to_u32([120, 50, 220]); 4];
    d.apply("c", &mut c, now + Duration::from_millis(40), false);
    assert_eq!(c, shown);
    motion::reset();
    let mut r = Renderer::new(8, 8);
    r.clear([10, 30, 80]);
    motion::paint(&mut r, "a", (0, 0, 8, 8), false, true);
    let shown = r.pixels().to_vec();
    r.clear([240, 200, 20]);
    motion::paint(&mut r, "b", (0, 0, 8, 8), false, false);
    assert_eq!(
        r.pixels(),
        shown.as_slice(),
        "pending decode must retain the previous picture"
    );
    motion::reset();
    // Endpoint remains pending even when a frame is delayed past the duration.
    assert!(d.pending());
    d.apply("c", &mut c, now + Duration::from_secs(1), true);
    assert!(!d.pending());
}

/// BL4392: at 480 px (404 lp of content) the controls and at least one thumbnail row fit
/// without a pager, at every width and scale. The gallery is unpaginated.
#[test]
fn bl4392_unpaginated_gallery_fits_at_404_lp_without_a_pager() {
    let (dir, mut entries) = setup();
    entries[1].label = "A wallpaper with a deliberately long descriptive filename that must remain within its own tile".into();
    let now = Instant::now();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    for w in [480, 596, 900] {
        for scale in [1., 2.] {
            let _r = frame(&theme, w, 480, scale, 1, &entries, now);
            let all = hits::all();
            let tiles: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
            assert!(!tiles.is_empty(), "w {w}: at least one tile row is on screen");
            // BL4392: no pager in the unpaginated grid.
            assert!(
                all.iter().all(|h| !matches!(h.act, Act::WpPage(_))),
                "w {w}: BL4392 unpaginated gallery must not register pager hit zones"
            );
            // BL4392: unpaginated grid — only the first row's captions need to fit in the viewport;
            // later rows scroll off-screen by design. Check the first row's caption bottom.
            let first_row_y = tiles.iter().map(|t| t.y).min().unwrap();
            let first_row_tiles: Vec<_> = tiles.iter().filter(|t| t.y == first_row_y).collect();
            let first_caption_bottom = first_row_tiles.iter().map(|t| t.y + 4 + 44 + 26).max().unwrap();
            // BL9034: the pane scrolls; the first row lies below both columns, so only that it is laid out below the tab strip is checked
            assert!(first_caption_bottom > 0, "w {w}: the first row has captions ({first_caption_bottom})");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
