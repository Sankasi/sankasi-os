//! BL1151: AppStream metadata through the actual detail painter and interactions.
use super::*;

/// Find the expected glyph run inside a page section. High-coverage glyph pixels
/// allow antialiasing without assuming a particular section background.
fn text_y(
    buf: &Renderer,
    font: &mut FontCache,
    x: i32,
    band: std::ops::Range<i32>,
    text: &str,
    colour: [u8; 3],
) -> i32 {
    let width = buf.size().0 as usize;
    let mut template = Renderer::new(width as u32, 32);
    template.clear([0, 0, 0]);
    sankasi_toolkit::text::draw_text_baseline(
        &mut template,
        font,
        x,
        font.ascent().round() as i32,
        text,
        [255, 255, 255],
    );

    let mask: Vec<_> = template
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| **p & 0xff >= 224)
        .map(|(i, _)| (i % width, i / width))
        .collect();
    assert!(
        mask.len() > 10,
        "template must contain actual glyph ink: {text} ({} pixels)",
        mask.len()
    );
    band.into_iter()
        .find(|&y| {
            mask.iter().all(|&(px, py)| {
                buf.pixels()
                    .get((y as usize + py) * width + px)
                    .is_some_and(|p| {
                        let actual = sankasi_toolkit::render::u32_to_rgb(*p);
                        (0..3).all(|c| (actual[c] as i32 - colour[c] as i32).abs() <= 32)
                    })
            })
        })
        .unwrap_or_else(|| panic!("missing '{text}' in its detail-page section"))
}

#[test]
fn bl1151_detail_page_renders_screenshots_description_and_candidate_version() {
    let apps = crate::store_core::appstream::parse_appstream_xml(include_str!(
        "../tests/fixtures/bl1151-details.xml"
    ))
    .expect("structured description and release notes must parse");
    assert_eq!(apps.len(), 1);
    let app = apps[0].clone();
    assert_eq!(
        app.description,
        "Compose clear documents.\n\nSave drafts.\n\nExport files."
    );
    assert_eq!(app.releases.items[0].description, "Faster search.");
    let directory = tempfile::tempdir().unwrap();
    let cache = crate::screenshot_cache::ScreenshotCache::with_root(directory.path().join("cache"));
    let colours = [[48, 130, 176], [150, 76, 154]];
    for (shot, colour) in app.gallery_screenshots().iter().zip(colours) {
        let path = directory.path().join("shot.png");
        let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 640, 360);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&colour.repeat(640 * 360))
            .unwrap();
        cache.seed_fixture(&shot.url, &path).unwrap();
    }
    let mut state = StoreState::new_for_test();
    state.catalog = crate::store_core::catalog::Catalog::new(apps);
    state.open_app_page("detail-fixture");
    state.odrs_cache.seed_offline(&app.id, "headless fixture");
    state.screenshot_cache = Some(cache);
    state.app_page_info = crate::apt_info::parse_apt_show(
        "Package: detail-fixture\nVersion: 9.8.7-2\nInstalled-Size: 12000\nSize: 4000000\n",
    );
    let mx = crate::browse_model::content_x();
    for theme in [Theme::dark(), Theme::light()] {
        state.page_scroll = 0;
        let mut buf = Renderer::new(1200, 800);
        let mut font = FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &state);
        let (muted, secondary) = crate::design::tones(&theme);
        // BL3253: the version is in the pinned header (caption under the name)
        text_y(&buf, &mut font, mx + 60, 80..110, "Version 9.8.7-2", muted);
        let shot_heading = text_y(&buf, &mut font, mx, 240..280, "SCREENSHOTS", muted);
        // scroll the carousel into view: the thumbnails select, the main image opens the viewer
        state.scroll_page(300);
        draw_frame(&mut buf, &theme, &mut font, &state);
        let hits = state.thumb_rects.borrow().clone();
        assert_eq!(hits.len(), 2, "both metadata screenshots must be present");
        for ((x, y, w, h), index) in hits {
            assert!(y >= 160 && y + h < 790, "the thumbnails are in the viewport");
            let pixel = buf.pixels()[((y + h / 2) * 1200 + x + w / 2) as usize] & 0xffffff;
            assert_eq!(
                pixel,
                sankasi_toolkit::render::pack(colours[index]) & 0xffffff,
                "decoded screenshot {index}"
            );
            state.handle_click(x + w / 2, y + h / 2, 1200);
            assert_eq!(state.shot_selected, index);
            let main = state.shot_rects.borrow()[0].0;
            state.handle_click(main.0 + 50, main.1 + main.3 - 50, 1200);
            assert_eq!(state.lightbox_index, Some(index));
            state.handle_key(1);
        }
        // BL4852: the lightbox close is an 80 ms fade (look-and-feel §9 instant); while it runs,
        // draw_viewer tints the whole buffer at 92 % and the ABOUT band cannot be found — a slow
        // run whose frames landed inside that window failed intermittently. Clear the closing
        // state so every later frame renders the settled page deterministically.
        state.lightbox_closing.set(None);
        state.lightbox_index = None;
        let _ = shot_heading;
        // the rest of the page, scrolled to the end
        state.scroll_page(i32::MAX / 2);
        draw_frame(&mut buf, &theme, &mut font, &state);
        let about = text_y(&buf, &mut font, mx, 160..700, "ABOUT", muted);
        let description = text_y(
            &buf,
            &mut font,
            mx,
            about + 15..760,
            "Compose clear documents.",
            secondary,
        );
        let details = text_y(&buf, &mut font, mx, description + 20..772, "DETAILS", muted);
        let drafts = text_y(
            &buf,
            &mut font,
            mx,
            description + 10..details,
            "Save drafts.",
            secondary,
        );
        let exports = text_y(
            &buf,
            &mut font,
            mx,
            drafts + 10..details,
            "Export files.",
            secondary,
        );
        assert!(
            about < description
                && description < drafts
                && drafts < exports
                && exports < details
        );
        text_y(
            &buf,
            &mut font,
            mx + 144,
            details + 20..details + 50,
            "9.8.7-2",
            // BL4832: the packaging values recede to the secondary tone
            secondary,
        );
        text_y(
            &buf,
            &mut font,
            mx + 144,
            details + 55..details + 95,
            "detail-fixture",
            // BL4832: the packaging values recede to the secondary tone
            secondary,
        );

        // Without apt metadata both hero and details fall back to AppStream's version.
        state.app_page_info = None;
        draw_frame(&mut buf, &theme, &mut font, &state);
        text_y(&buf, &mut font, mx + 60, 80..110, "Version 2.4.0", muted);
        text_y(
            &buf,
            &mut font,
            mx + 144,
            details + 20..details + 50,
            "2.4.0",
            // BL4832: the packaging values recede to the secondary tone
            secondary,
        );
        state.app_page_info =
            crate::apt_info::parse_apt_show("Package: detail-fixture\nVersion: 9.8.7-2\n");
    }
}
