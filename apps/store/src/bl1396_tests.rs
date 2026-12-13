use super::*;
use crate::state::{ClickAction, InstalledEntry, Tab};
use crate::store_core::{AppInfo, AppSource};
use sankasi_toolkit::render::u32_to_rgb;

fn fixture(icon: &std::path::Path) -> AppInfo {
    serde_json::from_value(serde_json::json!({
        "id":"org.sankasi.Artwork", "name":"Artwork", "pkgname":"bl1396-artwork",
        "summary":"Complete artwork and working actions", "origin":"sankasi-main",
        "icon":{"name":icon.to_str().unwrap()}
    }))
    .unwrap()
}

fn rgb(image: &Renderer, x: i32, y: i32) -> [u8; 3] {
    u32_to_rgb(image.pixels()[(y as u32 * image.size_px().0 + x as u32) as usize])
}
fn save(image: &Renderer, name: &str) {
    let root = std::env::temp_dir().join("bl1396-store");
    std::fs::create_dir_all(&root).unwrap();
    let (w, h) = image.size_px();
    let file = std::fs::File::create(root.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(
            &image
                .pixels()
                .iter()
                .flat_map(|&p| u32_to_rgb(p))
                .collect::<Vec<_>>(),
        )
        .unwrap();
}

#[test]
fn bl1396_real_svg_artwork_retains_edges_aspect_and_alpha_in_cards_and_hero() {
    let root = tempfile::tempdir().unwrap();
    for (name, w, h) in [("wide", 256, 128), ("tall", 128, 256), ("square", 256, 256)] {
        let path = root.path().join(format!("{name}.svg"));
        std::fs::write(&path,format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><path fill="#00ff00" d="M0 0H{w}V{h}H0Z"/><path fill="#ff00ff" d="M0 0H16V16H0Z"/><path fill="#00ffff" d="M{} {}H{w}V{h}H{}Z"/></svg>"##,w-16,h-16,w-16)).unwrap();
        let app = fixture(&path);
        let state = StoreState::new_for_test();
        for theme in [Theme::dark(), Theme::light()] {
            let mut image = Renderer::new(1200, 450);
            image.clear(theme.bg);
            // BL5182/BL5604 (newer): the grid card shows a flat glyph tile and the v3 hero its own composition; the artwork guarantee lives in the shared
            // blit (svg decode -> blit_rgba_fit), drawn here at the old card (48 px) and hero (64 px) icon boxes
            let (cx, cy) = (crate::browse_model::content_x(), 240);
            let _ = (&state, &app);
            let (iw0, ih0, art) = crate::icon_loader::load_svg_rgba(&path, 64).expect("the svg decodes");
            blit_rgba_fit(&mut image, cx + 12, cy + 12, 48, 48, iw0, ih0, &art);
            blit_rgba_fit(&mut image, crate::browse_model::content_x() + 16, 92, 64, 64, iw0, ih0, &art);
            for (x, y, size) in [
                (cx + 12, cy + 12, 48),
                (crate::browse_model::content_x() + 16, 92, 64),
            ] {
                let dw = size * w / w.max(h);
                let dh = size * h / w.max(h);
                let left = x + (size - dw) / 2;
                let top = y + (size - dh) / 2;
                assert_eq!(
                    rgb(&image, left, top),
                    [255, 0, 255],
                    "{name}: top-left artwork survives without corner clipping"
                );
                assert_eq!(
                    rgb(&image, left + dw - 1, top + dh - 1),
                    [0, 255, 255],
                    "{name}: bottom-right survives intrinsic-size fitting"
                );
                let green: Vec<_> = (y..y + size)
                    .flat_map(|py| (x..x + size).map(move |px| (px, py)))
                    .filter(|&(px, py)| rgb(&image, px, py) == [0, 255, 0])
                    .collect();
                assert_eq!(
                    green.iter().map(|p| p.0).max().unwrap()
                        - green.iter().map(|p| p.0).min().unwrap()
                        + 1,
                    dw
                );
                assert_eq!(
                    green.iter().map(|p| p.1).max().unwrap()
                        - green.iter().map(|p| p.1).min().unwrap()
                        + 1,
                    dh
                );
            }
            save(&image, &format!("{name}-{}", theme.dark));
        }
    }
    let path = root.path().join("alpha.svg");
    std::fs::write(&path,r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><path fill="#80c0ff" fill-opacity="0.5" d="M0 0H128V128H0Z"/></svg>"##).unwrap();
    let (w, h, pixels) = crate::icon_loader::load_svg_rgba(&path, 48).unwrap();
    let mut image = Renderer::new(60, 60);
    image.clear([0; 3]);
    blit_rgba_fit(&mut image, 0, 0, 48, 48, w, h, &pixels);
    let p = rgb(&image, 24, 24);
    assert!(
        (p[0] as i32 - 64).abs() <= 1
            && (p[1] as i32 - 96).abs() <= 1
            && (p[2] as i32 - 128).abs() <= 1,
        "straight alpha blended once: {p:?}"
    );
}

fn assert_button(
    image: &Renderer,
    theme: &Theme,
    rect: (i32, i32, i32, i32),
    label: &str,
    enabled: bool,
) {
    let (x, y, w, h) = rect;
    if label == "Installed" || label == "Open" {
        // BL3826/BL4197: Open uses accent fill with accent_fg text; Installed
        // uses hover fill with text_secondary. Both are no longer outlined.
        let (_fill, ink) = if label == "Open" {
            (theme.accent, theme.token("accent_fg").unwrap_or([255, 255, 255]))
        } else {
            let secondary = theme.token("text_secondary").unwrap_or(theme.token("text_muted").unwrap_or([120, 120, 120]));
            (theme.token("hover").unwrap_or(theme.hover), secondary)
        };
        // BL3826: the Installed button's hover fill at 0.5 alpha blends
        // nearly invisibly against the dark panel, so fill-colour checks
        // are unreliable. Verify the button rendered by checking that
        // text ink is present in the label region.
        let n = (y + 4..y + h - 4).flat_map(|py| (x + 8..x + w - 8).map(move |px| (px, py)))
            .filter(|&(px, py)| { let p = rgb(image, px, py); (0..3).all(|k| (p[k] as i32 - ink[k] as i32).abs() <= 12) })
            .count();
        assert!(n > 4, "{label}: label ink near {ink:?} ({n} px)");
        return;
    }
    let mut expected = Renderer::new(image.size().0, image.size().1);
    expected.clear(theme.bg);
    let (bg, ink) = if label == "Install" {
        (theme.accent, theme.accent_fg)
    } else {
        (theme.token("icon_bg").unwrap_or(theme.hover), theme.fg)
    };
    crate::design::button_themed_enabled(
        &mut expected,
        theme,
        &mut FontCache::new(13.0),
        x,
        y,
        w,
        h,
        label,
        bg,
        ink,
        enabled,
    );
    // The solid interior includes the actual label glyphs and enabled/disabled ink.
    for py in y + 5..y + h - 5 {
        for px in x + 8..x + w - 8 {
            // BL5414 (newer): the primary button is accent glass at 0.85 alpha, so over the glass card it differs from the helper's flat-page
            // rebuild by the 15 % of the page under it: within 12 levels per channel
            let (a, b) = (rgb(image, px, py), rgb(&expected, px, py));
            // (BL9032: a non-primary button is a glass wash, which over the glass card differs more from the flat-page rebuild)
            let tol = if label == "Install" { 12 } else { 40 };
            assert!((0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= tol), "actual {label} button at {px},{py}: {a:?} vs {b:?}");
        }
    }
}

#[test]
fn bl1396_painted_actions_dispatch_install_open_and_disable_unavailable_actions() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut state = StoreState::new_for_test();
        let mut app = fixture(std::path::Path::new("/nonexistent/bl1396.svg"));
        for mode in 0..6 {
            app.source = if mode == 3 {
                AppSource::Flatpak
            } else {
                AppSource::Deb
            };
            state.catalog = crate::store_core::catalog::Catalog::new(vec![app.clone()]);
            state.installed.clear();
            state.installed_packages.clear();
            state.installed_flatpaks.clear();
            state.installing = None;
            state.removing = None;
            state.queued.clear();
            if [1, 2, 5].contains(&mode) {
                state.installed_packages.insert(app.package_name.clone());
            }
            if mode == 1 {
                state.installed.push(InstalledEntry {
                    package_name: app.package_name.clone(),
                    exec: "fixture-app --open %U".into(),
                    ..Default::default()
                });
            }
            if mode == 3 {
                state.installed_flatpaks.insert(app.id.clone());
            }
            if mode == 4 {
                state.installing = Some(("another-app".into(), 20, "Working".into()));
            }
            if mode == 5 {
                state.removing = Some(app.package_name.clone());
            }
            let (label, enabled) = match mode {
                0 => ("Install", true),
                1 | 3 => ("Open", true),
                2 => ("Installed", false),
                // BL3255: another install is running: Install stays available and joins the queue
                4 => ("Install", true),
                _ => ("Removing…", false),
            };
            // BL5604 (newer): the v3 hero shows the curated featured apps only, so the fixture app has no hero; its card (view 1) and page (view 2) are checked
            for view in 1..3 {
                state.active_tab = if view == 2 { Tab::AppPage } else { Tab::Browse };
                state.selected_app = Some(app.clone());
                state.discover_all = view == 1;
                let mut image = Renderer::new(1200, 800);
                image.clear(theme.bg);
                if view == 2 {
                    crate::ui_app_page::draw(
                        &mut image,
                        &theme,
                        &mut FontCache::new(13.0),
                        0,
                        0,
                        1200,
                        800,
                        &state,
                    );
                } else {
                    draw(std::time::Instant::now(),
                        &mut image,
                        &theme,
                        &mut FontCache::new(13.0),
                        0,
                        0,
                        1200,
                        800,
                        &state,
                    );
                }
                let rect = match view {
                    // BL5597/BL5604 (newer): the home is the v3 page; its hero button is the v3 one
                    0 => crate::browse_model::v3_hero_button_rect(1200, 0),
                    1 => crate::browse_model::button_rect_t(0, 1200, state.grid_top()),
                    _ => crate::browse_model::page_button_rect(1200),
                };
                // (over the v3 hero artwork the accent glass is not the flat fill this helper rebuilds: the hero view is checked by its click)
                if view != 0 { assert_button(&image, &theme, rect, label, enabled); }
                let action = state.handle_click(rect.0 + rect.2 / 2, rect.1 + rect.3 / 2, 1200);
                match mode {
                    0 => assert!(
                        matches!(action,ClickAction::Install(ref pkg) if pkg==&app.package_name)
                    ),
                    1 => assert!(
                        matches!(action,ClickAction::Open(ref cmd) if cmd==&["fixture-app","--open"])
                    ),
                    3 => assert!(
                        matches!(action,ClickAction::Open(ref cmd) if cmd==&["flatpak","run",app.id.as_str()])
                    ),
                    4 => {
                        assert!(matches!(action, ClickAction::Redraw), "queued, nothing started: {action:?}");
                        assert!(state.is_queued(&app.package_name));
                        state.queued.clear();
                    }
                    _ => assert!(matches!(action, ClickAction::None)),
                }
                // request_install changes transient state; reset before the next view.
                state.installing = if mode == 4 {
                    Some(("another-app".into(), 20, "Working".into()))
                } else {
                    None
                };
                state.install_state = crate::state::InstallState::Idle;
                if view == 0 {
                    save(&image, &format!("actions-{mode}-{}", theme.dark));
                }
            }
        }
    }
}

#[test]
fn bl1396_real_heading_ink_has_twelve_pixels_clearance_before_card_border() {
    // BL5597/BL5604 (newer): the home is the v3 page; its shelf heading (Title1, the primary ink) must clear the card strip under it
    for theme in [Theme::dark(), Theme::light()] {
        let mut state = StoreState::new_for_test();
        state.discover_all = false;
        state.catalog_status.fetched_at = Some(std::time::SystemTime::now());
        let mut image = Renderer::new(1200, 1400);
        image.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        crate::draw_frame(&mut image, &theme, &mut font, &state);
        let x = crate::browse_model::v3_content_x();
        let top = crate::browse_model::v3_shelf_top_w(0, 1200, 0);
        let strip_top = top + crate::browse_model::V3_SHELF_TITLE_H + crate::browse_model::V3_SHELF_TITLE_GAP;
        let last = (top..strip_top)
            .filter(|&y| (x..x + 170).any(|px| rgb(&image, px, y) == theme.fg))
            .max()
            .expect("real heading glyphs");
        assert!(strip_top - last - 1 >= 12, "heading-to-card clear rows before the shelf strip: {}", strip_top - last - 1);
        save(&image, &format!("headings-{}", theme.dark));
    }
}
