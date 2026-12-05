use sankasi_toolkit::{
    controls, pointer,
    render::{rgb_to_u32, Renderer},
    text::FontCache,
    widgets::Button,
    Rect, Theme,
};

fn ink_bounds(image: &Renderer, background: [u8; 3]) -> (u32, u32) {
    let bg = rgb_to_u32(background);
    let stride = image.size_px().0;
    let pts: Vec<_> = image
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| **p != bg)
        .map(|(i, _)| (i as u32 % stride, i as u32 / stride))
        .collect();
    (
        pts.iter().map(|p| p.0).max().unwrap() + 1 - pts.iter().map(|p| p.0).min().unwrap(),
        pts.iter().map(|p| p.1).max().unwrap() + 1 - pts.iter().map(|p| p.1).min().unwrap(),
    )
}

#[test]
fn bl1357_small_buttons_are_rendered_and_clickable_at_28px_minimum() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let bg = [7, 11, 17];
            let mut image = Renderer::new_scaled_f(140, 120, scale);
            image.clear(bg);
            let mut button = Button::new("", 40, 40, 16, 20);
            button.hovered = true;
            button.draw(&mut image, &theme, &mut FontCache::new(13.));
            let (w, h) = ink_bounds(&image, bg);
            assert!(
                w as f32 / scale >= 27.8 && h as f32 / scale >= 27.8,
                "painted button is too small at {scale}: {w}x{h}"
            );
            // Measure the actual activation region, not the constructor constants.
            let xs: Vec<_> = (0..140).filter(|x| button.contains(*x, 50)).collect();
            let ys: Vec<_> = (0..120).filter(|y| button.contains(48, *y)).collect();
            assert!(xs.len() >= 28 && ys.len() >= 28);
            button.disabled = true;
            assert!((0..140).all(|x| !button.contains(x, 50)));
        }
    }
}

#[test]
fn bl1357_narrow_segmented_control_paints_and_hits_all_28px_segments() {
    for scale in [1., 1.25, 2.] {
        let bg = [7, 11, 17];
        let mut image = Renderer::new_scaled_f(180, 100, scale);
        image.clear(bg);
        controls::draw_segmented(
            &mut image,
            &Theme::dark(),
            &mut FontCache::new(13.),
            20,
            20,
            36,
            &["A", "B", "C"],
            0.,
            false,
        );
        let (w, h) = ink_bounds(&image, bg);
        assert!(w as f32 / scale >= 83.8 && h as f32 / scale >= 27.8);
        for segment in 0..3 {
            let xs: Vec<_> = (0..180)
                .filter(|x| controls::segment_at(*x, 38, 20, 20, 36, 3) == Some(segment))
                .collect();
            let ys: Vec<_> = (0..100)
                .filter(|y| {
                    controls::segment_at(20 + segment as i32 * 28 + 14, *y, 20, 20, 36, 3)
                        == Some(segment)
                })
                .collect();
            assert!(xs.len() >= 28 && ys.len() >= 28);
        }
    }
}

#[test]
fn bl1357_padding_does_not_steal_neighbour_ink_or_punch_through_overlays() {
    let left = Rect {
        x: 20.,
        y: 20.,
        w: 16.,
        h: 16.,
    };
    let right = Rect { x: 40., ..left };
    assert_eq!(pointer::hit_index([left, right], 35., 28.), Some(0));
    assert_eq!(pointer::hit_index([left, right], 40., 28.), Some(1));
    let parent = Rect {
        x: 10.,
        y: 10.,
        w: 120.,
        h: 36.,
    };
    assert_eq!(
        pointer::hit_index([parent, left], 17., 28.),
        Some(1),
        "child owns its expanded target inside a row"
    );
    assert_eq!(
        pointer::hit_index([left, parent], 28., 28.),
        Some(1),
        "later modal surface still covers older children"
    );
    assert_eq!(
        pointer::hit_index([Rect::default()], 0., 0.),
        None,
        "hidden controls remain non-interactive"
    );
}

#[test]
fn bl1357_button_at_surface_origin_does_not_lose_its_added_hit_area() {
    let bg = [7, 11, 17];
    let mut image = Renderer::new(64, 64);
    image.clear(bg);
    let button = Button::new("", 0, 0, 16, 16);
    button.draw(&mut image, &Theme::dark(), &mut FontCache::new(13.));
    let (w, h) = ink_bounds(&image, bg);
    assert!(w >= 28 && h >= 28);
    assert!((0..64).filter(|x| button.contains(*x, 14)).count() >= 28);
    assert!((0..64).filter(|y| button.contains(14, *y)).count() >= 28);
}
