use super::*;

#[test]
fn bl1357_rendered_file_tabs_have_full_28px_close_targets() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            controls::clear();
            let mut frame = Renderer::new_scaled_f(1000, 160, scale);
            frame.clear(theme.bg);
            tabs::draw(
                &mut frame,
                &theme,
                &mut FontCache::new(13.),
                240,
                64,
                700,
                &["Home".into(), "Downloads".into()],
                0,
            );
            let hits = controls::all();
            assert!(hits.iter().all(|h| h.w >= 28 && h.h >= 28));
            for i in 0..2 {
                let close = hits
                    .iter()
                    .find(|h| h.act == controls::Act::TabClose(i))
                    .unwrap();
                let (cx, cy) = (close.x + close.w / 2, close.y + close.h / 2);
                let xs: Vec<_> = (cx - 35..cx + 35)
                    .filter(|x| controls::at(*x, cy) == Some(controls::Act::TabClose(i)))
                    .collect();
                let ys: Vec<_> = (cy - 35..cy + 35)
                    .filter(|y| controls::at(cx, *y) == Some(controls::Act::TabClose(i)))
                    .collect();
                assert!(
                    xs.len() >= 28 && ys.len() >= 28,
                    "close {i}: {}x{}",
                    xs.len(),
                    ys.len()
                );
                let mut ink = 0;
                for y in frame.px(cy - 7)..frame.px(cy + 7) {
                    for x in frame.px(cx - 7)..frame.px(cx + 7) {
                        let p =
                            frame.pixels()[y as usize * frame.size_px().0 as usize + x as usize];
                        if p == sankasi_toolkit::render::rgb_to_u32(theme.fg) {
                            ink += 1;
                        }
                    }
                }
                if i == 0 {
                    assert!(
                        ink > 3,
                        "the actual close glyph is drawn inside its expanded target"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1357_short_breadcrumbs_have_separate_28px_activation_regions() {
    controls::clear();
    let mut frame = Renderer::new(1400, 140);
    let theme = Theme::dark();
    frame.clear(theme.bg);
    Toolbar::new().draw(
        &mut frame,
        &theme,
        &mut FontCache::new(13.),
        240,
        32,
        1100,
        "/a/b/c",
        "",
    );
    let crumbs: Vec<_> = controls::all()
        .into_iter()
        .filter(|h| matches!(h.act, controls::Act::Crumb(_)))
        .collect();
    assert_eq!(
        crumbs.len(),
        3,
        "the short path is actually rendered in full"
    );
    for crumb in crumbs {
        let (cx, cy) = (crumb.x + crumb.w / 2, crumb.y + crumb.h / 2);
        let xs = (cx - 35..cx + 35)
            .filter(|x| controls::at(*x, cy) == Some(crumb.act.clone()))
            .count();
        let ys = (cy - 35..cy + 35)
            .filter(|y| controls::at(cx, *y) == Some(crumb.act.clone()))
            .count();
        assert!(xs >= 28 && ys >= 28, "short crumb {}x{}: {crumb:?}", xs, ys);
    }
}
