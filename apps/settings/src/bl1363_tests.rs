//! BL1363: render the 900x1000 unified surface verified by the private compositor test.
use super::*;

#[test]
fn bl1363_1080p_frame_keeps_every_sidebar_row_and_first_keyboard_groups_visible() {
    let root = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", root.path());
    crate::desktop_config::save(&crate::desktop_config::DesktopConfig::default()).unwrap();
    layout::set_unified(true);
    layout::set_buttons_right(false);
    let directory = std::env::temp_dir().join("dev-bl1363");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut state = SettingsState::new();
        state.set_active_panel(
            PANELS
                .iter()
                .position(|p| matches!(p, Panel::Keyboard))
                .unwrap(),
        );
        let mut frame = Renderer::new(900, 1000);
        let mut scratch = Renderer::new(1, 1);
        let mut focus = FocusManager::new();
        paint_unified(
            &mut frame,
            &mut scratch,
            &theme,
            &mut FontCache::new(13.0),
            &mut IconCache::new(),
            &state,
            &mut focus,
            None,
            std::time::Instant::now(),
        );
        let nodes = focus.accessible_nodes();
        for i in 0..PANELS.len() {
            let (_, _, _, rect, enabled, _) = nodes
                .iter()
                .find(|(id, ..)| focus.target_key(*id) == format!("panel-{i}"))
                .expect("every navigation row has a real focus target");
            assert!(*enabled);
            assert!(
                rect.y >= 0.0 && rect.y + rect.h <= 1000.0,
                "{} must be fully visible: {rect:?}",
                PANELS[i].label()
            );
            let y = layout::ROW_H + layout::sidebar_top() + i as i32 * 36;
            let ink = sankasi_toolkit::render::rgb_to_u32(if i == state.active_panel_index() {
                sankasi_toolkit::controls::selected_row_solid_fg(&theme)
            } else {
                theme.fg
            });
            assert!(
                (y..y + 36)
                    .any(|py| (48..220)
                        .any(|x| frame.pixels()[(py as u32 * 900 + x) as usize] == ink)),
                "{} must contain painted label glyphs",
                PANELS[i].label()
            );
        }
        let hits = panels::hits::all();
        // BL3107 replaced the repeat rate and delay cycle rows with sliders (and a toggle)
        type Wanted = fn(&panels::hits::Act) -> bool;
        // BL9005 (BL5524): Delay and Rate are separate rows now and the Applications group (the terminal binding) lies below the first
        // 1000 px, so the first groups are the two repeat sliders
        let wanted_acts: [Wanted; 2] = [
            |a| matches!(a, panels::hits::Act::RepeatRateSlider { .. }),
            |a| matches!(a, panels::hits::Act::RepeatDelaySlider { .. }),
        ];
        for wanted in wanted_acts {
            // The terminal binding is in Applications, below Layouts, Repeat and System.
            let hit = hits
                .iter()
                .find(|h| wanted(&h.act))
                .expect("first content groups retain real controls");
            assert!(hit.y > 28 && hit.y + (hit.h as i32) < 1000);
        }
        let data: Vec<_> = frame
            .pixels()
            .iter()
            .flat_map(|p| {
                [
                    ((p >> 16) & 255) as u8,
                    ((p >> 8) & 255) as u8,
                    (p & 255) as u8,
                ]
            })
            .collect();
        image::save_buffer(
            directory.join(format!("{name}.png")),
            &data,
            900,
            1000,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}
