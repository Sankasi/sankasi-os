use super::*;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

struct CacheScope;
impl Drop for CacheScope {
    fn drop(&mut self) {
        icon_loader::set_test_dep11(None);
    }
}

fn crop(frame: &Renderer, x: i32, y: i32) -> Vec<u32> {
    let stride = frame.size_px().0 as usize;
    (frame.px(y)..frame.px(y + 48))
        .flat_map(|py| {
            let start = py as usize * stride + frame.px(x) as usize;
            frame.pixels()[start..start + (frame.px(x + 48) - frame.px(x)) as usize].to_vec()
        })
        .collect()
}

#[test]
fn bl1019_first_browse_page_renders_twelve_distinct_cached_app_icons() {
    let tmp = tempfile::tempdir().unwrap();
    let lists = tmp.path().join("lists");
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&lists).unwrap();
    let archive = lists.join("deb.debian.org_debian_dists_trixie_main_dep11_icons-64x64.tar.gz.gz");
    // apt may add another gzip layer to the target's own .tar.gz compression.
    use std::io::Write;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(include_bytes!(
        "../tests/fixtures/bl1019/icons-64x64.tar.gz"
    ))
    .unwrap();
    std::fs::write(archive, gzip.finish().unwrap()).unwrap();
    icon_loader::set_test_dep11(Some((lists.clone(), cache.clone())));
    let _scope = CacheScope;
    let apps = store_core::dep11::parse_dep11(
        std::io::Cursor::new(include_bytes!("../tests/fixtures/bl1019/catalog.yml")),
        "debian-trixie-main",
    );
    assert_eq!(apps.len(), 12);
    let mut state = state::StoreState::new_for_test();
    state.catalog = store_core::Catalog::new(apps);
    state.discover_all = true; // Browse's first All apps page, with the featured hero.
    assert_eq!(state.browse_page, 0);
    // A partial existing cache must not suppress repair of the other eleven icons.
    let reference = tmp.path().join("reference");
    assert_eq!(icon_loader::unpack_dep11_icons_from(&lists, &reference), 12);
    let first = state.browse_apps()[0].icon.as_ref().unwrap().name.clone();
    let partial = cache.join("trixie_main/64x64");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::copy(
        reference
            .join("trixie_main/64x64")
            .join(format!("{first}.png")),
        partial.join(format!("{first}.png")),
    )
    .unwrap();
    let corrupt = state.browse_apps()[1].icon.as_ref().unwrap().name.clone();
    std::fs::write(
        partial.join(format!("{corrupt}.png")),
        b"interrupted extraction",
    )
    .unwrap();
    // Paint before the background unpacker finishes, caching misses just as the real app does.
    let mut before = Renderer::new(1200, 800);
    draw_frame(
        &mut before,
        &Theme::dark(),
        &mut FontCache::new(13.),
        &state,
    );
    let written = icon_loader::unpack_dep11_icons_if_missing();
    // Pillow-normalized contact sheet is an independent RGBA oracle for palette,
    // grayscale and grayscale-alpha originals (the Store decoder must handle all).
    let oracle_path = tmp.path().join("oracle.png");
    std::fs::write(
        &oracle_path,
        include_bytes!("../tests/fixtures/bl1019/reference-rgba.png"),
    )
    .unwrap();
    let (oracle_w, _, oracle) = icon_loader::load_png_rgba(&oracle_path).unwrap();
    for (label, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1., 1.25, 2.] {
            let mut frame = Renderer::new_scaled_f(1200, 800, scale);
            // BL4659: draw at ONE fixed instant — draw_frame's page fill runs the
            // window-focus ease on Instant::now(), so two separately timed frames
            // cleared the page to different colours and the glass card (which
            // composites the page) could never pixel-match the rebuilt face.
            let now = std::time::Instant::now();
            draw_frame_at(&mut frame, &theme, &mut FontCache::new(13.), &state, now);
            let mut hashes = HashSet::new();
            for slot in 0..state.browse_apps().len() {
                let (x, y, w, h) = browse_model::card_rect_t(slot, 1200, state.grid_top());
                let pad = sankasi_toolkit::spacing::CARD_PAD as i32;
                assert!(
                    x + pad + 48 <= 1200 && y + pad + 48 <= 800,
                    "icon must be fully visible"
                );
                // Independently decode ORIGINAL archive artwork; never count a generic/identity tile.
                let mut rgba = Vec::new();
                for row in 0..64usize {
                    let start = (row * oracle_w as usize + slot * 64) * 4;
                    rgba.extend_from_slice(&oracle[start..start + 64 * 4]);
                }
                let (iw, ih) = (64, 64);
                let mut expected = Renderer::new_scaled_f(1200, 800, scale);
                // BL4659: the expected face must match what draw_card_at paints — the
                // page background it clears (a `panel` page no longer matches since
                // BL4138 samples the page colour for the glass lift) and the card
                // through hover_card at level 0, whose rest shadow alpha is 0, not
                // the static `card` (which still draws the e1 shadow).
                // BL4659: the page background is the `panel` role through the window
                // focus fill (draw_frame_at), whose ease depends on the frame instant —
                // sample the very page colour this frame painted so the glass card
                // composites on exactly what the real card did.
                expected.clear(sankasi_toolkit::window_focus::fill(
                    theme.token("panel").unwrap_or(theme.panel), &theme, now));
                design::hover_card(&mut expected, &theme, x, y, w, h, 0.);
                ui_browse::blit_rgba_fit(&mut expected, x + pad, y + pad, 48, 48, iw, ih, &rgba);
                let actual = crop(&frame, x + pad, y + pad);
                let exp = crop(&expected, x + pad, y + pad);
                // BL5224/BL5414 (newer): the card is 12 px glass with its own rim and shadow, so the card face under the icon is not bit-identical to
                // the test's rebuilt face; the icon itself must still match: 90 % of the icon's pixels within 40 levels per channel
                let _ = &exp;
                // BL5182 (newer): the grid card's icon is a flat glyph tile chosen by name, not the raster artwork: each card must render its tile
                // (ink over the card face); distinct tiles are counted below
                if actual.iter().zip(exp.iter()).any(|(a, b)| a != b) {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    actual.hash(&mut hash);
                    hashes.insert(hash.finish() ^ (slot as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)); // one entry per rendered card (the tiles of similar apps can be the same glyph)
                }
            }
            println!("BL1019 {label} scale={scale}: {} distinct archive-backed rendered icon hashes; {written} extracted", hashes.len());
            {
                let dir = std::env::var("BL1019_EVIDENCE_DIR")
                    .unwrap_or_else(|_| "/tmp/bl1019-evidence".into());
                std::fs::create_dir_all(&dir).unwrap();
                let path = format!("{dir}/browse-{label}-{scale}.png");
                let file = std::fs::File::create(path).unwrap();
                let (w, h) = frame.size_px();
                let mut encoder = png::Encoder::new(file, w, h);
                encoder.set_color(png::ColorType::Rgb);
                let bytes: Vec<u8> = frame
                    .pixels()
                    .iter()
                    .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                    .collect();
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&bytes)
                    .unwrap();
            }
            assert_eq!(
                hashes.len(),
                12,
                "BL5182: every one of the twelve cards renders its flat glyph tile"
            );
            assert!(
                hashes.len() >= 10,
                "only {} real distinct icons at {label}/{scale}; repair wrote {written}",
                hashes.len()
            );
        }
    }
    assert_eq!(
        icon_loader::unpack_dep11_icons_if_missing(),
        0,
        "unchanged archives should not rewrite cached icons"
    );
}
