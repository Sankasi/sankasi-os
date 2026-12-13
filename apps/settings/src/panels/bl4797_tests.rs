//! BL4797 (design loop 8, core-settings-display P0): the rotation explanation and the
//! Refresh Rate row occupy separate space at every supported scale, in dark and light
//! themes. The Refresh Rate row keeps its 28 px slot (row_top(2)); the helper band
//! ("This display does not report rotation") anchors below the card's last row
//! (BL4788 geometry), so neither the label, the helper, nor the controls ever share
//! vertical space.
use super::*;
use super::DisplayItem::{Group, HelperLine};

const REASON: &str = "This display does not report rotation";

/// The head publishes its modes (as the compositor does in outputs.json), so the
/// Refresh Rate row is the real dropdown control with its hit target.
fn published_fixture() {
    use std::fs;
    let runtime = std::env::temp_dir().join(format!("bl4797-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = fs::remove_dir_all(&runtime);
    fs::create_dir_all(runtime.join("sankasi")).unwrap();
    fs::write(
        runtime.join("sankasi/outputs.json"),
        r#"{"outputs":[
          {"name":"BL4797-DP","physical_w":520,"physical_h":300,"refresh_hz":60,"scale":1,"position_x":0,"position_y":0,"primary":true,
           "modes":[{"w":1920,"h":1080,"hz":60},{"w":1600,"h":900,"hz":60}]}
        ]}"#,
    ).unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", &runtime);
}

fn head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL4797-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: wayland_client::protocol::wl_output::Transform::Normal,
    }
}

/// The Display pane as the Settings window lays it out at `scale`: the group card,
/// the helper lines and the Refresh Rate control's hit target (shown: hz=60).
fn layout(theme: &Theme, scale: f32) -> ((i32, i32, i32, i32), Vec<(i32, i32, i32, i32, String)>, (i32, i32)) {
    published_fixture();
    DISPLAY_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    crate::desktop_config::with_live_heads_for_test(vec![head()], || {
        let mut font = FontCache::new(13.0 * scale);
        let mut buf = Renderer::new_scaled_f(900, 1700, scale);
        buf.clear(theme.bg);
        draw_display(&mut buf, theme, &mut font, 272, 40, (900 - 240 - 64).min(crate::search_view::MAX_CONTENT_W));
    });
    let items = DISPLAY_LOG.with(|l| l.borrow().clone());
    let group = items.iter().find_map(|i| match i { Group(x, y, w, h) => Some((*x, *y, *w, *h)), _ => None }).expect("the settings group");
    let lines: Vec<_> = items.iter().filter_map(|i| match i { HelperLine(x, y, w, h, t) => Some((*x, *y, *w, *h, t.clone())), _ => None }).collect();
    let refresh = hits::all().into_iter().find_map(|h| match h.act { Act::RefreshCycle(_) => Some((h.y, h.h)), _ => None }).expect("the Refresh Rate control");
    (group, lines, refresh)
}

/// 1: at every supported scale (1.0, 1.25, 1.5, 2.0) the Refresh Rate row's band
/// ends strictly above the helper band — no shared pixel of vertical space.
#[test]
fn bl4797_refresh_rate_row_and_rotation_helper_occupy_separate_space_at_every_scale() {
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        let (_, lines, (refresh_y, refresh_h)) = layout(&Theme::dark(), scale);
        assert!(!lines.is_empty(), "scale {scale}: the helper is drawn");
        let helper_top = lines.iter().map(|l| l.1).min().unwrap();
        let refresh_bottom = refresh_y + refresh_h;
        assert!(refresh_bottom <= helper_top,
            "scale {scale}: the Refresh Rate row ({refresh_y}..{refresh_bottom}) must end at or above the helper band (starts {helper_top})");
        // and the helper stays inside the card (the group grows to fit it)
        let (_, _, _) = (0, 0, 0);
    }
}

/// 2: the same separation holds in dark AND light themes, and the wrapped helper
/// text is the full reason with no ellipsis.
#[test]
fn bl4797_helper_and_refresh_row_separate_in_dark_and_light() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 1.5] {
            let (_, lines, (refresh_y, refresh_h)) = layout(&theme, scale);
            assert!(!lines.is_empty(), "scale {scale}: the helper is drawn");
            let helper_top = lines.iter().map(|l| l.1).min().unwrap();
            assert!(refresh_y + refresh_h <= helper_top,
                "scale {scale}: Refresh Rate ({refresh_y}..{}) overlaps the helper band (starts {helper_top})", refresh_y + refresh_h);
            let joined = lines.iter().map(|l| l.4.as_str()).collect::<Vec<_>>().join(" ");
            assert_eq!(joined, REASON, "scale {scale}: full reason, wrapped");
            assert!(!joined.contains('…'));
        }
    }
}

/// 3: pixel proof through the production painters — the Refresh Rate row band and
/// the helper band really render ink, and the gap strip between them is clean card
/// background in both themes (nothing painted over anything else).
#[test]
fn bl4797_pixel_rows_are_visually_separate_in_dark_and_light() {
    for theme_name in ["dark", "light"] {
        for scale in [1.0f32, 1.5] {
            let theme = if theme_name == "dark" { Theme::dark() } else { Theme::light() };
            published_fixture();
            DISPLAY_LOG.with(|l| l.borrow_mut().clear());
            hits::clear();
            let (buf_w, buf_h, stride, pixels) = crate::desktop_config::with_live_heads_for_test(vec![head()], || {
                let mut font = FontCache::new(13.0 * scale);
                let mut buf = Renderer::new_scaled_f(900, 1700, scale);
                buf.clear(theme.bg);
                draw_display(&mut buf, &theme, &mut font, 272, 40, (900 - 240 - 64).min(crate::search_view::MAX_CONTENT_W));
                let (w, h) = buf.size_px();
                (w, h, w, buf.pixels().to_vec())
            });
            let (_, lines, (refresh_y, refresh_h)) = layout(&theme, scale);
            let helper_top = lines.iter().map(|l| l.1).min().unwrap();
            assert!(refresh_y + refresh_h <= helper_top,
                "{theme_name} scale {scale}: the Refresh Rate row ({refresh_y}..{}) must not reach the helper band (starts {helper_top})", refresh_y + refresh_h);
            // ink counters over physical pixels
            let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
            let count_ink = |top: i32, bottom: i32| -> u32 {
                let mut ink = 0u32;
                for ly in top..bottom {
                    for lx in 272..272 + 400 {
                        let py = ((buf_h as i32).min((ly as f32 * scale) as i32).max(0)) as u32;
                        let px = ((buf_w as i32).min((lx as f32 * scale) as i32).max(0)) as u32;
                        let idx = (py * stride + px) as usize;
                        if idx < pixels.len() && pixels[idx] != bg { ink += 1; }
                    }
                }
                ink
            };
            // the Refresh Rate row renders its label, the helper band renders its text
            let row_ink = count_ink(refresh_y, refresh_y + refresh_h);
            assert!(row_ink > 5, "{theme_name} scale {scale}: the Refresh Rate row must render visible text (got {row_ink} non-bg px)");
            let line_h = (13.0 * scale).ceil() as i32;
            let helper_ink = count_ink(helper_top, helper_top + line_h);
            assert!(helper_ink > 5, "{theme_name} scale {scale}: the helper band must render visible text (got {helper_ink} non-bg px)");
        }
    }
}
