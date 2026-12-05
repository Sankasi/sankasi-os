//! BL630 acceptance pixels use independent spec positions and colours, across themes and scales.
use sankasi_compositor::{
    shell::{self, ssd_paint::SsdLook},
    ssd,
    state::{CompositorState, OutputConfig, Rect, WindowId, WindowState},
    theme::Theme,
    windows,
};

// Spec §3.1: close, minimize, maximize. Do not derive these from renderer geometry or SsdLook.
// BL3569: updated for BL1688/BL2363 — 12 px discs, 28 px hit areas, 28 px step.
// Centres at x=14, 42, 70 (MACOS_BTN_MARGIN + MACOS_BTN_HIT/2 + n*MACOS_BTN_STEP).
const CONTROLS: [(usize, u32, [u8; 3]); 3] = [
    (2, 14, [232, 100, 90]),
    (0, 42, [232, 180, 74]),
    (1, 70, [90, 186, 168]),
];

fn window() -> WindowState {
    let mut state = CompositorState::new(OutputConfig::default());
    let id = WindowId(1);
    windows::add_window(
        &mut state,
        id,
        "Identity pixel fixture".into(),
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 220,
        },
        "bl630.fixture".into(),
    );
    let mut ws = state.windows[&id].clone();
    ws.focused = true;
    ws.geometry.x = -213;
    ws.geometry.y = 57;
    ws
}

fn rgb(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * width + x) * 4) as usize;
    pixels[at..at + 3].try_into().unwrap()
}

fn check_controls(ws: &WindowState, pixels: &[u8], width: u32, scale: u32, label: &str) {
    let bar = ssd::titlebar_rect(ws);
    assert_eq!(bar.height, 28);
    let rects = ssd::button_rects(ws);
    for (index, x, expected) in CONTROLS {
        let hit = rects[index];
        // BL3569: BL1688 changed hit areas from 20x20 to 28x28 (MACOS_BTN_HIT).
        assert_eq!((hit.width, hit.height), (28, 28));
        // BL3569: BL1688 hit area is 28x28, so centre offset is 14 (not 10).
        assert_eq!(
            (hit.x + 14 - bar.x, hit.y + 14 - bar.y),
            (x as i32, 14),
            "{label}: hit target moved"
        );
        assert_eq!(
            ssd::hit_test_button(ws, bar.x + x as i32, bar.y + 14),
            Some(index)
        );
        let y = 14 * scale;
        let got = rgb(pixels, width, x * scale, y);
        assert_eq!(
            got, expected,
            "{label}: wrong identity colour at x{x}, scale {scale}"
        );
        // Measure the rendered disc, independently of the diameter constant.
        // BL3569: BL1688 expanded search range for 28 px hit area (was ±9 for 20 px).
        let solid: Vec<_> = ((x - 14) * scale..(x + 14) * scale)
            .filter(|px| {
                rgb(pixels, width, *px, y)
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2)
            })
            .collect();
        assert!(!solid.is_empty(), "{label}: missing circle at x{x}");
        let diameter = solid.last().unwrap() - solid[0] + 1;
        assert!(
            (12 * scale - 2..=12 * scale + 1).contains(&diameter),
            "{label}: x{x} disc is {diameter}px at scale {scale}"
        );
        let measured_center = (solid[0] + solid.last().unwrap() + 1) as f64 / 2.0;
        assert!(
            (measured_center - (x * scale) as f64).abs() <= 1.0,
            "{label}: x{x} disc moved to {measured_center}"
        );
    }
}

fn render_themes(unified: bool) {
    ssd::set_buttons_left(true);
    let mut ws = window();
    if unified {
        ws.chrome = false;
        ws.unified_title = Some(ssd::UNIFIED_INSET);
    }
    let tokens: serde_json::Value =
        serde_json::from_str(include_str!("../../design/tokens.json")).unwrap();
    let themes = tokens["theme"].as_object().unwrap();
    assert!(!themes.is_empty());
    for (name, _) in themes {
        let mut theme = Theme::default();
        theme.id = name.clone();
        // A status-colour change must never recolour the window controls.
        theme.colours.error = "#123456".into();
        theme.colours.accent = "#654321".into();
        for dark in [true, false] {
            let look = SsdLook::for_windows(&theme, dark);
            for scale in [1, 2, 3] {
                let bar = ssd::titlebar_rect(&ws);
                let width = bar.width * scale;
                let mut pixels = vec![0; (width * bar.height * scale * 4) as usize];
                if unified {
                    shell::ssd_paint::draw_unified_controls(
                        &mut pixels,
                        width,
                        bar.height * scale,
                        &ws,
                        scale,
                        (bar.x, bar.y),
                        &look,
                    );
                } else {
                    shell::draw_ssd_at(
                        &mut pixels,
                        width,
                        bar.height * scale,
                        &ws,
                        scale,
                        (bar.x, bar.y),
                        &look,
                    );
                }
                check_controls(
                    &ws,
                    &pixels,
                    width,
                    scale,
                    &format!("{name}, dark={dark}, unified={unified}"),
                );
            }
        }
    }
}

#[test]
fn bl630_classic_titlebar_identity_positions_and_diameters_in_every_theme() {
    render_themes(false);
}

#[test]
fn bl630_unified_titlebar_identity_positions_and_diameters_in_every_theme() {
    render_themes(true);
}
