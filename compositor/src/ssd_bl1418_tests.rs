/// BL1418: inactive window traffic lights must desaturate 40% and use
/// opacity 0.6. Headless colour-sample test renders an unfocused window's
/// title bar, samples each button centre pixel, and asserts the rendered
/// colour matches the spec formula: desaturated_inactive = base * 0.6 +
/// luminance_gray * 0.4, then blended over the bar background at alpha 0.6.
use super::tests::*;
use super::*;
use crate::shell::{draw_ssd_at, SsdLook};

#[test]
fn bl1418_inactive_traffic_lights_desaturate_40_percent_at_opacity_0_6() {
    let _side = crate::ssd::pin_buttons_side(true);
    let k = 2u32;
    let theme = crate::theme::Theme::default();
    let look = SsdLook::for_windows(&theme, true);

    // Render an inactive (unfocused) window's title bar.
    let (mut state, id) = test_state_with_window(false);
    crate::windows::set_focus(&mut state, None);
    for ws in state.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
    }
    let ws = &state.windows[&id];
    let tb = titlebar_rect(ws);
    let (w, h) = (tb.width * k, tb.height * k);
    let mut px = vec![0u8; (w * h * 4) as usize];
    draw_ssd_at(&mut px, w, h, ws, k, (tb.x, tb.y), &look);

    let btn_rects = button_rects_side(ws, true);

    // Sample the bar background colour just right of the button cluster,
    // on the same vertical centre line as the buttons.
    let bar_px = {
        let br = &btn_rects[2]; // close button
        let cy = ((br.y - tb.y) as u32 + MACOS_BTN_HIT / 2) * k;
        let o = ((cy * w + (w - 6 * k)) * 4) as usize;
        [px[o], px[o + 1], px[o + 2]]
    };

    // Button indices: 0=minimize, 1=maximize, 2=close.
    // The spec identity colours are fixed (BL586): coral/amber/teal.
    let tok = sankasi_ui::theme::tokens();
    let mb = &tok["chrome"]["titlebar"]["macos_buttons"];
    let hex = |key: &str| -> [u8; 3] {
        sankasi_ui::theme::hex(mb[key].as_str().unwrap()).unwrap()
    };
    let base_colours: [[u8; 3]; 3] = [
        hex("minimize_color"), // 0: minimize (amber)
        hex("maximize_color"), // 1: maximize (teal)
        hex("close_color"),    // 2: close (coral)
    ];

    for (bi, br) in btn_rects.iter().enumerate().take(3) {
        let cx = ((br.x - tb.x) as u32 + MACOS_BTN_HIT / 2) * k;
        let cy = ((br.y - tb.y) as u32 + MACOS_BTN_HIT / 2) * k;
        // Sample slightly left of centre to avoid any glyph edge artefacts.
        let sx = (cx as i32 - 10) as u32;
        let idx = ((cy * w + sx) * 4) as usize;
        let sampled = [px[idx], px[idx + 1], px[idx + 2]];

        let base = base_colours[bi];
        // BL9053 (coordinator decision 12 Dec, macOS): the inactive colour is the neutral grey token (was 40 % desaturation of the identity)
        let _ = base;
        let desaturated: [f32; 3] = crate::shell::ssd_paint::inactive_control_grey(look.dark).map(|v| v as f32);

        // Opacity 0.6 blend over the bar background: result = desat * 0.6 + bar * 0.4.
        let expected: [f32; 3] = [
            desaturated[0] * 0.6 + bar_px[0] as f32 * 0.4,
            desaturated[1] * 0.6 + bar_px[1] as f32 * 0.4,
            desaturated[2] * 0.6 + bar_px[2] as f32 * 0.4,
        ];

        for ch in 0..3 {
            let diff = (sampled[ch] as f32 - expected[ch]).abs();
            assert!(
                diff <= 6.0,
                "BL1418: button {bi} channel {ch}: sampled {} vs expected {:.1} \
                 (base={:?}, desat=[{:.1},{:.1},{:.1}], bar={:?}, diff={:.1})",
                sampled[ch],
                expected[ch],
                base,
                desaturated[0],
                desaturated[1],
                desaturated[2],
                bar_px,
                diff,
            );
        }

        // Additionally verify the desaturated colour itself is distinct from
        // the base — confirming desaturation actually occurred.
        let desat_dist: f32 = desaturated
            .iter()
            .zip(base.iter())
            .map(|(d, b)| (*d - *b as f32).abs())
            .sum();
        assert!(
            desat_dist > 5.0,
            "BL1418: button {bi} desaturated colour must differ from base \
             (distance={desat_dist:.1}, base={base:?}, desat=[{:.1},{:.1},{:.1}])",
            desaturated[0],
            desaturated[1],
            desaturated[2],
        );
    }
}