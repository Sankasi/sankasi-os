//! BL9032 (defect/store-loop65-round2): three defects from the pages BL9025 did not cover, rendered through the production frame at 1920 and 1280 in
//! both themes: capsule buttons on the search results, Installed and Updates pages; Installed rows whose icon fits the row and whose name is never
//! missing; an Updates page that does not say "up to date" before it has checked.
use crate::browse_model as bm;
use crate::state::{InstalledEntry, StoreState, Tab};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn themes() -> [Theme; 2] { [Theme::dark(), Theme::light()] }
fn sum_diff(a: [u8; 3], b: [u8; 3]) -> i32 { (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum() }

fn frame(w: u32, h: u32, theme: &Theme, state: &StoreState) -> Renderer {
    let mut font = FontCache::new(14.0);
    let mut b = Renderer::new(w, h);
    crate::draw_frame(&mut b, theme, &mut font, state);
    b
}

fn installed_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.active_tab = Tab::Installed;
    let pk: Vec<String> = s.browse_apps().iter().take(3).map(|a| a.package_name.clone()).collect();
    for (i, p) in pk.into_iter().enumerate() {
        s.installed_packages.insert(p.clone());
        // the first entry has a name, the second none (the package name is shown), the third a long one
        let name = match i { 0 => "Blender", 1 => "", _ => "An application with a very long display name that has to be cut" };
        s.installed.push(InstalledEntry { package_name: p, name: name.into(), exec: "app --open".into(), category: "Graphics".into(), ..Default::default() });
    }
    s
}

/// A capsule: the corner pixel 1 px inside the rectangle shows the page (the rectangle is rounded to h / 2), and its middle is not the page.
fn assert_capsule(buf: &Renderer, (x, y, w, h): (i32, i32, i32, i32), what: &str) {
    let (pw, _) = buf.size_px();
    let at = |xx: i32, yy: i32| u32_to_rgb(buf.pixels()[(yy as u32 * pw + xx as u32) as usize]);
    let page = at(x - 10, y + h / 2);
    assert!(sum_diff(at(x + 1, y + 1), page) <= 14, "{what}: the top-left corner is rounded away ({:?} vs page {:?})", at(x + 1, y + 1), page);
    assert!(sum_diff(at(x + w - 2, y + h - 2), page) <= 14, "{what}: the bottom-right corner is rounded away");
    assert!(sum_diff(at(x + 20, y + 2), page) > 8 || sum_diff(at(x + w / 2, y + h / 2), page) > 8, "{what}: the capsule is drawn");
}

/// 1. Search results: the Install button is a capsule, at 1920 and 1280 in both themes.
#[test]
fn bl9032_search_result_buttons_are_capsules() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let mut s = StoreState::new_for_test();
            s.search_query = "e".into();
            let b = frame(w, h, &theme, &s);
            let mw = w as i32 - bm::SIDEBAR_W - 60;
            let (bx, by) = (bm::SIDEBAR_W + 30 + mw - 96, crate::installed_apps::RES_START_Y + 14);
            assert_capsule(&b, (bx, by, 80, 28), &format!("{w}x{h} dark={} search Install", theme.dark));
        }
    }
}

/// 1. Installed: Open is a glass capsule (a wash lighter than a dark page, darker than a light one), Remove a danger-tinted capsule whose label is
/// the danger colour (it was a solid salmon rectangle with a white label).
#[test]
fn bl9032_installed_buttons_are_glass_capsules_and_remove_is_danger_tinted() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let s = installed_state();
            let b = frame(w, h, &theme, &s);
            let (pw, _) = b.size_px();
            let at = |xx: i32, yy: i32| u32_to_rgb(b.pixels()[(yy as u32 * pw + xx as u32) as usize]);
            let mx = bm::content_x();
            let mw = w as i32 - bm::SIDEBAR_W - 60;
            let ry = crate::installed_apps::START_Y;
            let (ox, oy) = (mx + mw - 168, ry + 18);
            let (rx, rry) = (mx + mw - 84, ry + 18);
            assert_capsule(&b, (ox, oy, 72, 28), "Installed Open");
            assert_capsule(&b, (rx, rry, 72, 28), "Installed Remove");
            // Open: a wash over the row, lighter on the dark theme and darker on the light one
            let (row, face) = (at(ox - 12, oy + 14), at(ox + 8, oy + 14));
            let lum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;
            if theme.dark { assert!(lum(face) > lum(row) + 6, "dark: Open is a light wash ({face:?} over {row:?})"); }
            else { assert!(lum(face) < lum(row) - 6, "light: Open is a dark wash ({face:?} over {row:?})"); }
            // Remove: the label is the danger colour, not white
            let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
            let n = (rx + 6..rx + 66).flat_map(|xx| (rry + 6..rry + 22).map(move |yy| (xx, yy))).filter(|&(xx, yy)| sum_diff(at(xx, yy), danger) < 40).count();
            let white = (rx + 6..rx + 66).flat_map(|xx| (rry + 6..rry + 22).map(move |yy| (xx, yy))).filter(|&(xx, yy)| at(xx, yy) == [255, 255, 255]).count();
            assert!(n > 12, "dark={}: the Remove label is the danger colour ({n} px)", theme.dark);
            assert_eq!(white, 0, "dark={}: no white label on the tinted capsule", theme.dark);
        }
    }
}

/// 2. Installed rows: the icon is a 40 px tile inside its 64 px row (nothing spills into the gap or the next row), and an entry without a name shows its
/// package name.
#[test]
fn bl9032_installed_rows_keep_their_icon_inside_the_row_and_always_show_a_name() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let s = installed_state();
            let b = frame(w, h, &theme, &s);
            let (pw, _) = b.size_px();
            let at = |xx: i32, yy: i32| u32_to_rgb(b.pixels()[(yy as u32 * pw + xx as u32) as usize]);
            let mx = bm::content_x();
            let (rh, gap, y0) = (crate::installed_apps::ROW_H, crate::installed_apps::ROW_GAP, crate::installed_apps::START_Y);
            for row in 0..3 {
                let top = y0 + row * (rh + gap);
                // the gap between this row and the next, over the icon column, is the page (no icon spill)
                let page = at(mx + 400, top + rh + gap / 2);
                for xx in (mx + 12..mx + 52).step_by(4) {
                    assert!(sum_diff(at(xx, top + rh + gap / 2), page) <= 16, "dark={} row {row}: the icon spills into the gap at x {xx}", theme.dark);
                    // (above row 0 is the page title, so only the gaps between rows are compared)
                    if row > 0 { assert!(sum_diff(at(xx, top - gap / 2), at(mx + 400, top - gap / 2)) <= 16, "dark={} row {row}: the icon spills above the row at x {xx}", theme.dark); }
                }
                // the icon tile is there (ink inside the row, left)
                let tile = (mx + 12..mx + 52).flat_map(|xx| (top + 12..top + 52).map(move |yy| (xx, yy))).filter(|&(xx, yy)| sum_diff(at(xx, yy), at(mx + 400, top + 8)) > 10).count();
                assert!(tile > 200, "dark={} row {row}: the 40 px icon tile is drawn ({tile} px)", theme.dark);
                // a name is drawn in the name line, also for the nameless entry
                let bgc = at(mx + 60, top + 8);
                let name_ink = (mx + 64..mx + 260).flat_map(|xx| (top + 10..top + 28).map(move |yy| (xx, yy))).filter(|&(xx, yy)| sum_diff(at(xx, yy), bgc) > 60).count();
                assert!(name_ink > 30, "dark={} row {row}: the app's name is shown ({name_ink} px)", theme.dark);
            }
        }
    }
}

/// 3. Updates: "Everything is up to date" only after a check; before it the page says it has not checked and offers the check.
#[test]
fn bl9032_updates_does_not_say_up_to_date_before_it_has_checked() {
    assert_eq!(crate::ui_updates::empty_state_text(false, "ignored").0, "Not checked yet");
    assert!(crate::ui_updates::empty_state_text(false, "").1.contains("Check now"));
    assert_eq!(crate::ui_updates::empty_state_text(true, "Last checked just now"), ("Everything is up to date", "Last checked just now".to_string()));
    // and the production page uses it: with no check yet the page is drawn (not blank) at both sizes in both themes
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in themes() {
            let mut s = StoreState::new_for_test();
            s.active_tab = Tab::Updates;
            assert!(s.update_checked_at().is_none());
            let b = frame(w, h, &theme, &s);
            let (pw, _) = b.size_px();
            let page = u32_to_rgb(b.pixels()[(700 * pw + bm::content_x() as u32 + 600) as usize]);
            let mid = (bm::content_x() + (w as i32 - bm::SIDEBAR_W - 60) / 2).max(0);
            let ink = (mid - 200..mid + 200).flat_map(|xx| (90..210).map(move |yy| (xx, yy))).filter(|&(xx, yy)| sum_diff(u32_to_rgb(b.pixels()[(yy as u32 * pw + xx as u32) as usize]), page) > 40).count();
            assert!(ink > 200, "{w}x{h} dark={}: the empty-state card text is drawn ({ink} px)", theme.dark);
        }
    }
}
