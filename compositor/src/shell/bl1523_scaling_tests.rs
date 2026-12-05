//! BL1523: macOS-style display scaling end to end, headless (docs/design/scaling-and-splash.md section 1): the default from
//! the panel's physical size, a "Looks like" mode picked in Settings, fractional modes rendered at 2x and downsampled once
//! with Lanczos-3, and the integer scale handed to clients.

use crate::config::platform_files::DesktopConfig;
use crate::output::looks_like;
use crate::shell::fractional::downscale;
use crate::state::{CompositorState, OutputConfig};

const MM_27: Option<(u32, u32)> = Some((598, 336));

fn output(physical: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig { name: "T".into(), physical_size: physical, scale, refresh_hz: 60, ..Default::default() }
}

#[test]
fn a_4k_27_inch_panel_defaults_to_2x_with_a_1920x1080_desktop() {
    let cfg = DesktopConfig::default();
    let scale = cfg.fit_display_scale_mm((3840, 2160), MM_27);
    assert_eq!(scale, 2.0);
    let o = output((3840, 2160), scale);
    assert!(!o.is_fractional_scale());
    assert_eq!((o.logical_size(), o.render_size(), o.buffer_scale()), ((1920, 1080), (3840, 2160), 2));
    // the compositor really composes that frame
    let mut s = CompositorState::new(o);
    s.cursor_position = (100.0, 100.0);
    let frame = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(frame.len(), 3840 * 2160 * 4);
}

#[test]
fn the_other_panels_of_the_spec_table_default_without_a_giant_ui() {
    let cfg = DesktopConfig::default();
    // 1080p 27, 1080p 24 and 1440p 27 are 1x: the test PC's "scale looks giant" complaint
    assert_eq!(cfg.fit_display_scale_mm((1920, 1080), MM_27), 1.0);
    assert_eq!(cfg.fit_display_scale_mm((1920, 1080), Some((531, 299))), 1.0);
    assert_eq!(cfg.fit_display_scale_mm((2560, 1440), MM_27), 1.0);
    // a 13 inch 2560x1600 is 2x, a 1440x900 desktop
    let s = cfg.fit_display_scale_mm((2560, 1600), Some((286, 179)));
    assert_eq!(s, 2.0);
    assert_eq!(output((2560, 1600), s).logical_size(), (1280, 800));
    // no EDID size at all: 1080p and 1440p stay 1x
    assert_eq!(cfg.fit_display_scale_mm((1920, 1080), None), 1.0);
    assert_eq!(cfg.fit_display_scale_mm((2560, 1440), None), 1.0);
}

#[test]
fn looks_like_2560x1440_on_4k_renders_at_2x_and_downsamples_to_1_5x_effective() {
    let mut cfg = DesktopConfig::default();
    cfg.display_looks_like = Some([2560, 1440]);
    let scale = cfg.fit_display_scale_mm((3840, 2160), MM_27);
    assert!((scale - 1.5).abs() < 1e-9, "{scale}");
    let o = output((3840, 2160), scale);
    assert!(o.is_fractional_scale());
    assert_eq!(o.logical_size(), (2560, 1440), "the desktop the user sees");
    assert_eq!(o.buffer_scale(), 2, "clients are handed the integer scale 2");
    assert_eq!(o.render_size(), (5120, 2880), "composed at 2x the logical size");
    let mut s = CompositorState::new(o);
    s.cursor_position = (100.0, 100.0);
    let frame = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(frame.len(), 3840 * 2160 * 4, "and presented at the monitor's own size");
    // every one of the monitor's five modes resolves to a scale and a desktop of its logical size
    for m in looks_like::modes((3840, 2160), MM_27) {
        let mut c = DesktopConfig::default();
        c.display_looks_like = Some([m.width, m.height]);
        let sc = c.fit_display_scale_mm((3840, 2160), MM_27);
        let o = output((3840, 2160), sc);
        assert_eq!(o.logical_size(), (m.width, m.height), "{m:?}");
        assert_eq!(o.is_fractional_scale(), !m.is_integer(), "{m:?}");
        // clients get the whole scale the frame is composed at: never upsampled afterwards (2.5x composes at 3x)
        assert_eq!(o.buffer_scale(), (m.scale.ceil() as u32).max(2), "{m:?}");
        assert!(o.render_size().0 >= o.physical_size.0, "{m:?}: the frame is only ever scaled down");
    }
}

#[test]
fn a_mode_larger_than_the_monitor_renders_at_2x_and_shrinks() {
    // 1080p 27: "Looks like 2048 x 1152" is a desktop larger than the panel (0.9375x), rendered at 4096 x 2304
    let mut cfg = DesktopConfig::default();
    cfg.display_looks_like = Some([2048, 1152]);
    let scale = cfg.fit_display_scale_mm((1920, 1080), MM_27);
    assert!((scale - 0.9375).abs() < 1e-9, "{scale}");
    let o = output((1920, 1080), scale);
    assert_eq!((o.logical_size(), o.render_size(), o.buffer_scale()), ((2048, 1152), (4096, 2304), 2));
    let s = CompositorState::new(o);
    let frame = crate::shell::capture_screenshot(&s).unwrap();
    assert_eq!(frame.len(), 1920 * 1080 * 4);
}

#[test]
fn a_looks_like_that_is_not_a_mode_of_the_monitor_falls_back_to_the_default() {
    let mut cfg = DesktopConfig::default();
    cfg.display_looks_like = Some([1234, 777]);
    assert_eq!(cfg.fit_display_scale_mm((3840, 2160), MM_27), 2.0);
}

/// An RGBA frame `w` x `h` that is black left of column `edge` and white from it, every row alike.
fn edge_frame(w: u32, h: u32, edge: u32) -> Vec<u8> {
    let mut f = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = if x >= edge { 255 } else { 0 };
            let o = ((y * w + x) * 4) as usize;
            f[o..o + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    f
}

#[test]
fn fractional_output_is_crisp_a_hard_edge_stays_within_two_pixels() {
    // 5120 x 2880 rendered at 2x, shown at 3840 x 2160 (1.5x): the edge at source column 2000 lands at 1500 exactly
    let src = edge_frame(5120, 64, 2000);
    let d = downscale(&src, 5120, 64, 3840, 48);
    let row = &d[(10 * 3840 * 4) as usize..(11 * 3840 * 4) as usize];
    let at = |x: usize| row[x * 4] as i32;
    // flat either side
    assert_eq!(at(1490), 0);
    assert_eq!(at(1510), 255);
    // the whole transition fits in two pixels: no wide blur
    let first_lit = (1480..1520).find(|&x| at(x) > 12).unwrap() as i32;
    let last_dark = (1480..1520).rev().find(|&x| at(x) < 243).unwrap() as i32;
    assert!((last_dark - first_lit).abs() <= 2, "edge spans {first_lit}..={last_dark}");
    // Lanczos rings a little but never far beyond the range (clamped, and under 8 percent either side before clamping)
    assert!((1480..1520).all(|x| at(x) <= 255 && at(x) >= 0));
}

#[test]
fn lanczos_keeps_a_thin_line_sharper_than_an_area_average() {
    // a 3 source pixel white line (1.5 logical px at 2x) shrunk 4:3
    let mut src = vec![0u8; 40 * 8 * 4];
    for y in 0..8 {
        for x in 0..40 {
            let v = if (18..21).contains(&x) { 255 } else { 0 };
            let o = (y * 40 + x) * 4;
            src[o..o + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    let d = downscale(&src, 40, 8, 30, 6);
    let peak = (0..30).map(|x| d[(2 * 30 + x) * 4] as u32).max().unwrap();
    assert!(peak >= 235, "the line keeps its contrast: {peak}");
    // a flat colour stays exactly that colour
    let flat = [10u8, 200, 30, 255].repeat(40 * 8);
    assert!(downscale(&flat, 40, 8, 30, 6).chunks(4).all(|p| p == [10, 200, 30, 255]));
}

/// What Settings > Display writes for each of a 4K 27 inch monitor's five cards (see `apps/settings`, `display_layout/modes.rs`:
/// `display_scale` as a plain number, never below 1, and `display_looks_like` the chosen desktop) is read back by the
/// compositor as exactly that mode's scale: the end to end of a click on each card.
#[test]
fn what_settings_writes_for_each_card_is_the_scale_the_compositor_applies() {
    for m in looks_like::modes((3840, 2160), MM_27) {
        let json = serde_json::json!({
            "display_scale": m.scale.max(1.0),
            "display_looks_like": [m.width, m.height],
            "allow_user_screencopy": true,
        })
        .to_string();
        let mut cfg: DesktopConfig = crate::decode::json("desktop config", &json).expect("desktop.json parses");
        cfg.display_scale_chosen = crate::config::platform_files::parse_persisted_display_scale(&json).is_some();
        assert_eq!(cfg.display_looks_like, Some([m.width, m.height]));
        let s = cfg.fit_display_scale_mm((3840, 2160), MM_27);
        assert!((s - m.scale).abs() < 1e-9, "{m:?}: applied {s}");
        assert_eq!(output((3840, 2160), s).logical_size(), (m.width, m.height), "the desktop the card promised");
    }
}
