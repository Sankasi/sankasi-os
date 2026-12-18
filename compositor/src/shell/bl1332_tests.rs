//! BL1332: fixed control identities through the real SSD painter.
use super::*;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

#[test]
fn bl1332_theme_overrides_cannot_recolour_traffic_lights() {
    let mut state = CompositorState::new(OutputConfig::default());
    let id = WindowId(1332);
    crate::windows::add_window(
        &mut state,
        id,
        "Fixture".into(),
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        },
        "bl1332.fixture".into(),
    );
    let ws = state.windows.get_mut(&id).unwrap();
    ws.chrome = true;
    ws.focused = true;
    ws.focus_t = None;
    ws.focus_from = None;
    ws.focus_ms = 0;
    ws.map_anim_start = None;
    let expected = [[0xFE, 0xBC, 0x2E], [0x28, 0xC8, 0x40], [0xFF, 0x5F, 0x57]]; // BL9984 macOS set
    let baseline = SsdLook::default();
    for name in [
        "dark",
        "light",
        "hc_dark",
        "hc_light",
        "espresso-noir",
        "forest-carbon",
    ] {
        let mut theme = Theme::named_in("crystal", name);
        let mut platform = crate::theme::Theme::default();
        platform.id = name.into();
        assert_eq!(
            SsdLook::for_contrast(&platform, theme.dark, theme.hc).ctl,
            expected,
            "{name}: public cached constructor uses fixed identities"
        );
        // Deliberately hostile ctl tokens: existing bundled themes all use the same values.
        for button in ["minimize", "maximize", "close"] {
            for suffix in ["", "_hover", "_inactive"] {
                theme
                    .x
                    .insert(format!("ch_ctl_{button}{suffix}"), [7, 23, 229]);
            }
        }
        theme.x.insert("title_bar".into(), [35, 47, 61]);
        let look = look_from_theme(&theme, name, theme.dark, theme.hc);
        assert_eq!(
            look.bar_top,
            [35, 47, 61],
            "other chrome still follows the selected theme"
        );
        assert_eq!(look.ctl, expected, "{name}: resting identity is fixed");
        assert_eq!(
            look.ctl_hover, baseline.ctl_hover,
            "{name}: hover cannot change identity family"
        );
        // BL9053 (coordinator decision 12 Dec, macOS): the inactive lights are the neutral grey of the look (dark or light), still never a theme hue
        let _ = &baseline.ctl_inactive;
        assert_eq!(
            look.ctl_inactive, [super::inactive_control_grey(theme.dark); 3],
            "{name}: inactive cannot take theme hues"
        );
        for scale in [1, 2] {
            ws.focused = true;
            ws.hovered_button = None;
            ws.hover_t = None;
            ws.hover_on = false;
            ws.hover_ms = 0;
            let tb = crate::ssd::titlebar_rect(ws);
            let (w, h) = (tb.width * scale, tb.height * scale);
            let mut pixels = vec![0; (w * h * 4) as usize];
            draw_ssd_at(&mut pixels, w, h, ws, scale, (tb.x, tb.y), &look);
            for (index, rect) in crate::ssd::button_rects(ws).iter().enumerate() {
                assert!(rect.width > 0, "all three controls must be present");
                let x = (rect.x - tb.x + rect.width as i32 / 2) as u32 * scale;
                let y = (rect.y - tb.y + rect.height as i32 / 2) as u32 * scale;
                assert!(x < w && y < h);
                let at = ((y * w + x) * 4) as usize;
                assert_eq!(
                    &pixels[at..at + 3],
                    expected[index].as_slice(),
                    "{name} {scale}x control {index}"
                );
            }
        }
    }
}
