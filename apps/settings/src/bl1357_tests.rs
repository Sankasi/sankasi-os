use super::*;

#[test]
fn bl1357_real_settings_frames_publish_and_activate_minimum_pointer_targets() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            for panel in [
                panels::Panel::Appearance,
                panels::Panel::MouseTouchpad,
                panels::Panel::Accessibility,
            ] {
                let mut frame = Renderer::new_scaled_f(900, 800, scale);
                frame.clear(theme.bg);
                panel.draw_with_focus(
                    &mut frame,
                    &theme,
                    &mut FontCache::new(13.),
                    272,
                    16,
                    596,
                    0,
                );
                if matches!(panel, panels::Panel::MouseTouchpad) {
                    let items = panels::extra_focus_items(panel);
                    assert!(!items.is_empty());
                    for item in items {
                        let (cx, cy) = (
                            (item.rect.x + item.rect.w / 2.) as i32,
                            (item.rect.y + item.rect.h / 2.) as i32,
                        );
                        let action = panels::mouse_control_at(cx, cy).unwrap();
                        let xs = (cx - 40..cx + 40)
                            .filter(|x| panels::mouse_control_at(*x, cy) == Some(action))
                            .count();
                        let ys = (cy - 40..cy + 40)
                            .filter(|y| panels::mouse_control_at(cx, *y) == Some(action))
                            .count();
                        assert!(xs >= 28 && ys >= 28, "actual mouse target is {xs}x{ys}");
                    }
                    continue;
                }
                let hits = panels::hits::all();
                assert!(!hits.is_empty());
                assert!(
                    hits.iter().all(|h| h.w >= 28 && h.h >= 28),
                    "{panel:?}: {hits:?}"
                );
                for hit in hits.iter().filter(|h| h.w == 28 || h.h == 28) {
                    let (cx, cy) = (hit.x + hit.w / 2, hit.y + hit.h / 2);
                    if hit.y < 0 || hit.y + hit.h > 800 {
                        continue;
                    }
                    // Click-test the actual frame's registry, including the padding around small switch/checkbox ink.
                    let xs: Vec<_> = ((cx - 40).max(0)..(cx + 40).min(900))
                        .filter(|x| panels::hits::at(*x, cy) == Some(hit.act.clone()))
                        .collect();
                    let ys: Vec<_> = ((cy - 40).max(0)..(cy + 40).min(800))
                        .filter(|y| panels::hits::at(cx, *y) == Some(hit.act.clone()))
                        .collect();
                    assert!(
                        xs.len() >= 28 && ys.len() >= 28,
                        "{panel:?}: undersized effective target {hit:?}: {}x{}",
                        xs.len(),
                        ys.len()
                    );
                }
                assert!(
                    frame
                        .pixels()
                        .iter()
                        .any(|p| *p != sankasi_toolkit::render::rgb_to_u32(theme.bg)),
                    "measure a genuinely rendered pane"
                );
            }
        }
    }
}
