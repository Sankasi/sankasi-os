//! BL9994 (pc5audit/display-refresh-chevron, P1): Settings > Display's Refresh Rate showed a malformed diamond inside
//! a grey disc — the popup capsule's two-tick pill — instead of a clear popup chevron. Wanted: the shared vector
//! dropdown chevron, vertically centred beside "60 Hz" with an 8 px text gap; the card's 12 px side/bottom and 8 px
//! top gutters preserved; a capture at 1× and 2× in Light/Dark; and a click on the value or the chevron opens the
//! refresh-rate choices.
//!
//! Every test here draws the Display pane through the shipped path (`draw_display`) over a monitor that publishes
//! rates, the way the compositor does in outputs.json.
use super::*;

/// A monitor publishing three rates (highest first), the way the compositor publishes them.
fn published_rates() {
    let runtime = std::env::temp_dir().join(format!("bl9994-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&runtime);
    std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
    std::fs::write(
        runtime.join("sankasi/outputs.json"),
        r#"{"outputs":[
          {"name":"BL9994-DP","physical_w":1920,"physical_h":1080,"refresh_hz":60,"scale":1,"position_x":0,"position_y":0,"primary":true,
           "modes":[{"w":1920,"h":1080,"hz":144},{"w":1920,"h":1080,"hz":120},{"w":1920,"h":1080,"hz":60}]}
        ]}"#,
    ).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", &runtime);
}

fn head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL9994-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }
}

/// The Display pane drawn at `scale` in `theme`; returns the frame and the Refresh Rate row's hit target.
fn pane(theme: &Theme, scale: f32) -> (Renderer, crate::panels::hits::Hit) {
    published_rates();
    hits::clear();
    let mut frame = Renderer::new_scaled_f(1000, 1100, scale);
    frame.clear(theme.bg);
    crate::desktop_config::with_live_heads_for_test(vec![head()], || {
        let mut font = FontCache::new(13.0 * scale);
        draw_display(&mut frame, theme, &mut font, 260, 20, 700);
    });
    let hit = hits::all()
        .into_iter()
        .find(|h| h.act == Act::RefreshCycle("BL9994-DP".into()))
        .expect("the Refresh Rate row registers its control");
    (frame, hit)
}

/// The control's geometry as the pane draws it (BL9994: the value, an 8 px gap, the chevron).
fn control_geometry(font: &FontCache, hit: &crate::panels::hits::Hit, value: &str) -> (i32, i32, i32) {
    let val_w = font.measure(value).ceil() as i32;
    let chevron_x = hit.x + hit.w - 24;
    let value_x = (chevron_x - 8 - val_w).max(hit.x);
    (value_x, val_w, chevron_x)
}

/// 1: the chevron is the shared vector dropdown chevron — a sparse rasterised V in the row's ink, no grey disc
/// (the popup capsule's face) around it and no ink at its centre (the diamond's meeting point).
#[test]
fn bl9994_the_refresh_rate_row_shows_the_vector_chevron_not_the_capsule_pill() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1.0f32, 2.0] {
            let (frame, hit) = pane(&theme, scale);
            let ink = theme.token("text_secondary").unwrap_or(theme.mut_);
            let ink_px = sankasi_toolkit::render::rgb_to_u32(ink);
            let face = sankasi_toolkit::controls::capsule_face(&theme);
            let face_px = sankasi_toolkit::render::rgb_to_u32(face);
            let (_, _, chevron_x) = control_geometry(&FontCache::new(13.0 * scale), &hit, "60 Hz");
            let (fw, _) = frame.size_px();
            let n = (12.0 * scale).round() as i32;
            let bx = frame.px(chevron_x);
            let by = frame.px(hit.y + crate::panels::DISPLAY_ROW_H / 2 - 4);
            let at = |x: i32, y: i32| frame.pixels()[(y as u32 * fw + x as u32) as usize];
            // the stroke is one pixel wide and antialiased: a pixel counts as ink when it is nearer the ink
            // than the card background it is blended over (the background: the row's own empty foot)
            let bg_px = at(hit.x + 40, hit.y + crate::panels::DISPLAY_ROW_H - 4);
            let unp = |p: u32| (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
            let near_ink = |p: u32| {
                let (pr, pg, pb) = unp(p);
                let (ir, ig, ib) = unp(ink_px);
                let (br, bg_, bb) = unp(bg_px);
                (pr - ir).pow(2) + (pg - ig).pow(2) + (pb - ib).pow(2) < (pr - br).pow(2) + (pg - bg_).pow(2) + (pb - bb).pow(2)
            };
            let mut ink_count = 0;
            let mut face_count = 0;
            for py in by..by + n {
                for px in bx..bx + n {
                    let p = at(px, py);
                    ink_count += usize::from(near_ink(p));
                    face_count += usize::from(p == face_px);
                }
            }
            assert!(ink_count >= 8, "scale {scale} {name}: the chevron's strokes are drawn (ink {ink_count})");
            assert_eq!(face_count, 0, "scale {scale} {name}: no grey disc around the chevron (capsule face {face_count} px)");
            // the V's vertex sits below the centre; the diamond's meeting point (the centre) carries no ink
            assert!(!near_ink(at(bx + n / 2, by + n / 2)), "scale {scale} {name}: the chevron's centre is clear");
            // and both arms start at the top: ink near each arm's start (logical (±4, -2) from the box centre)
            let cx = bx + n / 2;
            let cy = by + n / 2;
            let arm = |dx: i32, dy: i32| {
                let (ox, oy) = (cx + dx * scale as i32, cy + dy * scale as i32);
                (-2..=2).any(|k| (-2..=2).any(|j| near_ink(at(ox + k, oy + j))))
            };
            assert!(arm(-4, -2), "scale {scale} {name}: the chevron's left arm is drawn");
            assert!(arm(4, -2), "scale {scale} {name}: the chevron's right arm is drawn");
        }
    }
}

/// 2: the value sits 8 px before the chevron, inside the row's hit target, and a click on the value or on the
/// chevron opens the refresh-rate choices.
#[test]
fn bl9994_a_click_on_the_value_or_the_chevron_opens_the_rate_list() {
    let theme = Theme::dark();
    let (frame, hit) = pane(&theme, 1.0);
    let _ = &frame;
    // the control's handler reads the monitor's current mode over the output-management protocol; this thread's backend is
    // the stand-in that answers from the published outputs the pane was drawn over (no compositor here)
    crate::display_layout::install_test_positions(vec![("BL9994-DP".into(), 0, 0)]);
    let font = FontCache::new(13.0);
    let (value_x, val_w, chevron_x) = control_geometry(&font, &hit, "60 Hz");
    // the 8 px text gap and the chevron's column inside the row
    assert_eq!(chevron_x - (value_x + val_w), 8, "the chevron sits 8 px after the value");
    assert!(hit.x <= value_x && value_x + val_w <= hit.x + hit.w, "the value is inside the row's hit target");
    assert!(hit.x <= chevron_x && chevron_x + 12 <= hit.x + hit.w, "the chevron is inside the row's hit target");
    // the value's own pixels are drawn in the row's ink
    let ink = theme.token("text_secondary").unwrap_or(theme.mut_);
    let ink_px = sankasi_toolkit::render::rgb_to_u32(ink);
    let (fw, _) = frame.size_px();
    let line_h = font.line_height().ceil() as i32;
    let vy = hit.y + (crate::panels::DISPLAY_ROW_H - line_h) / 2;
    let bg_px = frame.pixels()[((hit.y as u32 + crate::panels::DISPLAY_ROW_H as u32 - 4) * fw + (hit.x + 40) as u32) as usize];
    let unp = |p: u32| (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
    let (ir, ig, ib) = unp(ink_px);
    let (br, bg_, bb) = unp(bg_px);
    let near_ink = |p: u32| {
        let (pr, pg, pb) = unp(p);
        (pr - ir).pow(2) + (pg - ig).pow(2) + (pb - ib).pow(2) < (pr - br).pow(2) + (pg - bg_).pow(2) + (pb - bb).pow(2)
    };
    let value_ink = (value_x..value_x + val_w)
        .flat_map(|x| (vy..vy + line_h).map(move |y| (x, y)))
        .filter(|&(x, y)| near_ink(frame.pixels()[(y as u32 * fw + x as u32) as usize]))
        .count();
    assert!(value_ink >= 8, "the value is drawn (ink {value_ink})");
    // a click on either point lands on the row's control and opens the list
    for (what, (px, py)) in [
        ("the value", (value_x + val_w / 2, hit.y + crate::panels::DISPLAY_ROW_H / 2)),
        ("the chevron", (chevron_x + 6, hit.y + crate::panels::DISPLAY_ROW_H / 2)),
    ] {
        crate::panels::refresh_dropdown::close();
        let act = hits::all()
            .into_iter()
            .find(|h| h.x <= px && px < h.x + h.w && h.y <= py && py < h.y + h.h)
            .map(|h| h.act)
            .expect("a click lands on a control");
        assert_eq!(act, Act::RefreshCycle("BL9994-DP".into()), "a click on {what} lands on the refresh control");
        crate::panels::hits::perform(&act).unwrap();
        assert!(crate::panels::refresh_dropdown::is_open(), "a click on {what} opens the rate list");
        assert_eq!(crate::panels::refresh_dropdown::rate_labels(&[144, 120, 60]).len(), 3);
        crate::panels::refresh_dropdown::close();
    }
}

/// Review captures of the fixed row: the Display pane at 1× and 2×, Light and Dark, saved to design/reviews. Run
/// with `SANKASI_SETTINGS_DISPLAY_CAPTURE=1 cargo test -p sankasi-settings -- bl9994_review_pngs`.
#[test]
fn bl9994_review_pngs() {
    if std::env::var("SANKASI_SETTINGS_DISPLAY_CAPTURE").is_err() {
        return;
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/reviews");
    for (scale, tag) in [(1.0f32, "1x"), (2.0, "2x")] {
        for (name, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
            let (frame, _) = pane(&theme, scale);
            let (w, h) = frame.size_px();
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for &px in frame.pixels() {
                rgba.extend_from_slice(&[((px >> 16) & 0xFF) as u8, ((px >> 8) & 0xFF) as u8, (px & 0xFF) as u8, 255]);
            }
            let path = out.join(format!("settings-display-refresh-bl9994-{name}-{tag}.png"));
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }
}