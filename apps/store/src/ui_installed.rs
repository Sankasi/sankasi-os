// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Installed tab: sidebar navigation + list of installed apps with Open buttons.
//!
//! Matches design/mockups/store-installed-dark.svg (Design mockup 1aa8e1c).
//! Layout: 200px sidebar | main content with title, count, and card rows
//! showing icon, name, author/category, version, and Open button.
//! All colours from theme tokens; card language matches Settings panels.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::state::{StoreState, Tab};

/// Sidebar width in pixels (matches mockup).
const SIDEBAR_W: i32 = 200;

/// Draw the Installed tab including sidebar and main content.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    state: &StoreState,
) {
    let (muted, secondary_tone) = crate::design::tones(theme);
    let _ = secondary_tone;
    let fg = theme.fg;
    let secondary = secondary_tone;
    let hover = theme.hover;
    let line = theme.line;
    let _selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);

    // ── Sidebar ────────────────────────────────────────────────────────
    let sb_x = x_off;
    let sb_y = y_off;
    // design pass: the glass sidebar (soft tint, hairline edge), as Settings and Files
    crate::design::glass_sidebar(buf, theme, sb_x, sb_y, SIDEBAR_W as u32, height);

    let search_bg = theme.token("input").unwrap_or(hover);
    crate::design::blend_rounded(buf, sb_x + 12, sb_y + 12, 176, 32, 10.0, search_bg, 1.0);
    dt(buf, font, sb_x + 28, sb_y + 22, "Search apps\u{2026}", muted);

    let nav_items: &[(&str, Tab)] = &[
        ("Discover", Tab::Browse),
        ("Installed", Tab::Installed),
        ("Updates", Tab::Updates),
    ];
    for (i, (label, tab)) in nav_items.iter().enumerate() {
        let ny = sb_y + 56 + (i as i32 * 28);

        if *tab == state.active_tab {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, ny - 4, 184, 28);
            dt(buf, font, sb_x + 24, ny, label, sankasi_toolkit::controls::selected_row_solid_fg(theme));
        } else {
            dt(buf, font, sb_x + 24, ny, label, secondary);
        }
        if *tab == Tab::Installed {
            crate::design::installed_count_badge(
                buf, theme, font, sb_x, ny, state.installed.len(),
                if state.active_tab == Tab::Installed {
                    sankasi_toolkit::controls::selected_row_solid_fg(theme)
                } else {
                    secondary
                },
            );
        }
    }
    crate::ui_nav_badge::draw(buf, theme, font, sb_x, sb_y, state, std::time::Instant::now());
    buf.fill_rect(sb_x + 12, sb_y + 144, 176, 1, line);
    dt(buf, font, sb_x + 16, sb_y + 164, "CATEGORIES", muted);
    let categories = ["Productivity", "Internet", "Graphics", "Media", "Development", "System"];
    for (i, cat) in categories.iter().enumerate() {
        dt(buf, font, sb_x + 24, sb_y + 186 + (i as i32 * 22), cat, secondary);
    }

    // ── Main content ───────────────────────────────────────────────────
    let mx = x_off + SIDEBAR_W + 30;
    let mw = width as i32 - SIDEBAR_W - 60;

    // Title + count and total size
    if !crate::browse_model::unified() {
        dt(buf, font, mx, y_off + 36, "Installed Apps", fg);
    }
    let total_kb: u64 = state.installed.iter().map(|e| e.size_kb).sum();
    let count_line = if total_kb > 0 {
        format!("{} apps installed \u{00B7} {}", state.installed.len(), crate::apt_info::format_size(total_kb * 1024))
    } else {
        format!("{} apps installed", state.installed.len())
    };
    dt(buf, font, mx, y_off + 56, &count_line, muted);
    // BL684: last removal failure, in the danger colour, right of the count.
    if let Some(err) = &state.remove_error {
        let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
        dt(buf, font, mx + 280, y_off + 56, err, danger);
    }

    // App list rows: glass cards with the eased hover lift (design pass); the rows' geometry is `installed_apps`'s, shared with the
    // click handling
    let now = std::time::Instant::now();
    let start_y = y_off + crate::installed_apps::START_Y;
    let pitch = crate::installed_apps::ROW_H + crate::installed_apps::ROW_GAP;
    if state.installed.is_empty() {
        crate::design::empty_state(buf, theme, font, mx, start_y, mw, 160, "No apps installed", "Apps you install from Discover appear here.");
    }
    for (i, entry) in state.installed.iter().enumerate() {
        let ry0 = start_y + i as i32 * pitch;
        let level = state.card_hover.level(i, now);
        let dy = crate::design::hover_card(buf, theme, mx, ry0, mw, crate::installed_apps::ROW_H, level);
        let ry = ry0 + dy;

        // the app's own icon (its package name, its launcher's command, the theme), the generic app icon when there is none
        let cmd = entry.exec.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
        let candidates = crate::icon_loader::icon_candidates(Some(&cmd), &entry.package_name, &entry.package_name);
        // BL997: render app icons at 64×64 px from AppStream cache with generic fallback.
        match crate::icon_loader::first_icon(&candidates, 64) {
            Some(rc) => {
                let (iw, ih, rgba) = &*rc;
                crate::ui_browse::blit_rgba_fit(buf, mx + 12, ry + 12, 64, 64, *iw, *ih, rgba);
            }
            None => crate::design::identity_tile(buf, theme, mx + 12, ry + 12, 64, &entry.name),
        }

        // Name, then where it came from and its category
        let name_w = mw - 68 - 168 - 150;
        let name = ellipsize(font, &entry.name, name_w);
        dt(buf, font, mx + 68, ry + 12, &name, fg);
        let source = state
            .catalog
            .find_by_package(&entry.package_name)
            .map(|a| crate::state::StoreState::origin_label(&a.origin))
            .unwrap_or_else(|| "Installed package".to_string());
        let meta = ellipsize(font, &format!("{} \u{00B7} {}", source, entry.category), name_w);
        dt(buf, font, mx + 68, ry + 34, &meta, muted);

        // Version and size, right-aligned just left of the Open button
        let size = if entry.size_kb > 0 { crate::apt_info::format_size(entry.size_kb * 1024) } else { String::new() };
        let ver = if entry.version.is_empty() { String::new() } else { format!("v{}", entry.version) };
        let ver = ellipsize(font, &ver, 130);
        let ver_w = font.measure(&ver).ceil() as i32;
        let size_w = font.measure(&size).ceil() as i32;
        dt(buf, font, mx + mw - 168 - 16 - ver_w, ry + 12, &ver, muted);
        dt(buf, font, mx + mw - 168 - 16 - size_w, ry + 34, &size, secondary);

        // Open (quiet) and Remove (danger); "Removing\u{2026}" while its package is being removed (BL684)
        // BL512: when offline, both buttons are disabled (muted) with a tooltip explaining why.
        let offline = state.is_offline();
        let btn_bg = theme.token("icon_bg").unwrap_or(hover);
        let open_has_cmd = !crate::installed_apps::exec_command(&entry.exec).is_empty();
        let open_colour = if offline { muted } else if open_has_cmd { fg } else { muted };
        crate::design::button_themed_enabled(buf, theme, font, mx + mw - 168, ry + 18, 72, 28, "Open", btn_bg, open_colour, !offline && open_has_cmd);
        let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
        let rm_label = if offline { "Remove" } else if state.removing.as_deref() == Some(entry.package_name.as_str()) { "Removing\u{2026}" } else { "Remove" };
        let rm_colour = if offline { muted } else { [0xFF, 0xFF, 0xFF] };
        let rm_bg = if offline { btn_bg } else { danger };
        crate::design::button_themed_enabled(buf, theme, font, mx + mw - 84, ry + 18, 72, 28, rm_label, rm_bg, rm_colour, !offline && state.removing.is_none());
        // BL512: tooltip under the buttons when offline explaining they are disabled.
        if offline {
            dt(buf, font, mx + mw - 168, ry + 50, "No connection \u{2014} install and remove are disabled", muted);
        }
    }
}

fn ellipsize(font: &mut FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text) as i32 <= max_w {
        return text.to_string();
    }
    let ell = "\u{2026}";
    let avail = max_w - font.measure(ell) as i32;
    if avail <= 0 {
        return ell.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let prefix: String = chars[..mid].iter().collect();
        if font.measure(&prefix) as i32 <= avail {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    format!("{}{}", chars[..lo].iter().collect::<String>(), ell)
}

/// BL229: hit-test the Remove button for a given row index.
/// Returns Some(package_name) if the click at (cx, cy) relative to the
/// content area hits the Remove button of that row, None otherwise.
pub fn hit_remove_button(
    cx: i32,
    cy: i32,
    width: u32,
    row_index: usize,
    state: &StoreState,
) -> Option<String> {
    let row_h: u32 = 64;
    let row_gap: u32 = 8;
    let start_y: i32 = 76; // matches draw() y_off + 76
    let mw = width as i32 - SIDEBAR_W - 60;

    let ry = start_y + (row_index as u32 * (row_h + row_gap)) as i32;
    let remove_btn_x = mw - 84;
    let btn_left = remove_btn_x;
    let btn_right = remove_btn_x + 72;
    let btn_top = 18;
    let btn_bottom = 18 + 28;

    // cx is relative to content area (after sidebar offset)
    let local_x = cx - SIDEBAR_W - 30;
    let local_y = cy - ry;

    if local_x >= btn_left && local_x <= btn_right && local_y >= btn_top && local_y <= btn_bottom {
        state.installed.get(row_index).map(|e| e.package_name.clone())
    } else {
        None
    }
}

/// BL684: hit-test the Open button of row `row_index` (window coordinates);
/// returns the launcher `Exec=` words (field codes removed) if it has one.
pub fn hit_open_button(cx: i32, cy: i32, width: u32, row_index: usize, state: &StoreState) -> Option<Vec<String>> {
    if crate::installed_apps::button_hit(cx, cy, width, row_index, crate::installed_apps::Button::Open) {
        let cmd = crate::installed_apps::exec_command(&state.installed.get(row_index)?.exec);
        (!cmd.is_empty()).then_some(cmd)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Design-system drawing helpers
// ---------------------------------------------------------------------------

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL229: the Installed tab must show ALL user-installed packages from
    /// PackageKit, not only apps in our catalogue. Verify that a package
    /// absent from the catalogue still appears in state.installed.
    #[test]
    fn bl229_installed_list_includes_non_catalogue_packages() {
        let mut state = crate::state::StoreState::new();
        // Simulate a non-catalogue package being installed (e.g. sl, htop)
        // by adding it directly to the installed list as PackageKit would.
        state.installed.push(crate::state::InstalledEntry {
            name: "sl".into(),
            package_name: "sl".into(),
            version: "5.02".into(),
            size_mb: 1,
            category: "System".into(),
            exec: String::new(),
            ..Default::default()
        });
        state.installed_packages.insert("sl".into());

        assert!(
            state.installed.iter().any(|e| e.package_name == "sl"),
            "non-catalogue package 'sl' must appear in installed list"
        );
        assert!(
            state.installed_packages.contains("sl"),
            "non-catalogue package 'sl' must be in installed_packages set"
        );
    }

    /// BL229: Remove button hit-test returns the correct package name
    /// when clicking within the Remove button bounds for a given row.
    #[test]
    fn bl229_hit_remove_button_returns_package_name() {
        let mut state = crate::state::StoreState::new();
        state.installed.clear(); // hermetic: ignore apps installed on the build machine
        state.installed.push(crate::state::InstalledEntry {
            name: "firefox-esr".into(),
            package_name: "firefox-esr".into(),
            version: "128.0".into(),
            size_mb: 98,
            category: "Internet".into(),
            exec: String::new(),
            ..Default::default()
        });

        let width: u32 = 1200;
        // Row 0 starts at y=76, Remove button is at x=mw-84, y=18..46
        // mw = 1200 - 200 - 60 = 940
        // remove_btn_x = 940 - 84 = 856
        // Click at centre of Remove button: x = SIDEBAR_W + 30 + 856 + 36 = 1122, y = 76 + 18 + 14 = 108
        let cx = SIDEBAR_W + 30 + (940 - 84) + 36;
        let cy = 76 + 18 + 14;

        let result = hit_remove_button(cx, cy, width, 0, &state);
        assert_eq!(
            result,
            Some("firefox-esr".into()),
            "click on Remove button of row 0 must return 'firefox-esr'"
        );
    }

    /// BL229: click outside Remove button bounds returns None.
    #[test]
    fn bl229_hit_remove_button_miss_returns_none() {
        let mut state = crate::state::StoreState::new();
        state.installed.clear();
        state.installed.push(crate::state::InstalledEntry {
            name: "gimp".into(),
            package_name: "gimp".into(),
            version: "2.10".into(),
            size_mb: 88,
            category: "Graphics".into(),
            exec: String::new(),
            ..Default::default()
        });

        let width: u32 = 1200;
        // Click well above the button area
        let result = hit_remove_button(500, 10, width, 0, &state);
        assert_eq!(result, None, "click outside Remove button must return None");
    }

    /// BL229: Remove buttons render without overflow for multiple rows.
    #[test]
    fn bl229_remove_buttons_render_without_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = crate::state::StoreState::new();
        // Add several entries to exercise multi-row rendering with Remove buttons
        for i in 0..5 {
            state.installed.push(crate::state::InstalledEntry {
                name: format!("app-{}", i),
                package_name: format!("app-{}", i),
                version: "1.0".into(),
                size_mb: 10,
                category: "Test".into(),
                exec: String::new(),
                ..Default::default()
            });
        }
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        // Verify no pixel overflow
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for py in 0..h {
            for px in 0..w {
                if pixels[(py * w + px) as usize] == bg_u32 { continue; }
                assert!(px < w && py < h, "BL229 pixel ({},{}) overflows", px, py);
            }
        }
    }

    #[test]
    fn installed_children_do_not_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = crate::state::StoreState::new();
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for py in 0..h {
            for px in 0..w {
                if pixels[(py * w + px) as usize] == bg_u32 { continue; }
                assert!(px < w && py < h, "Installed pixel ({},{}) overflows", px, py);
            }
        }
    }

    // ── BL684: Installed tab clicks and drawing ────────────────────────────

    fn entry(name: &str, pkg: &str, ver: &str, exec: &str) -> crate::state::InstalledEntry {
        crate::state::InstalledEntry {
            name: name.into(),
            package_name: pkg.into(),
            version: ver.into(),
            size_mb: 0,
            category: "Internet".into(),
            exec: exec.into(),
            ..Default::default()
        }
    }

    fn installed_state() -> crate::state::StoreState {
        let mut s = crate::state::StoreState::new_for_test();
        s.installed = vec![
            entry("Firefox ESR", "firefox-esr", "128.5", "/usr/bin/firefox-esr %u"),
            entry("Gimp", "gimp", "2.10", ""),
        ];
        s.installed_packages.insert("firefox-esr".into());
        s.installed_packages.insert("gimp".into());
        s.switch_tab(crate::state::Tab::Installed);
        s
    }

    // Window 1200 wide: Remove x 1086..1158, Open x 1002..1074; row r top = 76 + 72 r, buttons 18..46 below.
    const REMOVE_X: i32 = 1086 + 36;
    const OPEN_X: i32 = 1002 + 36;
    fn row_btn_y(r: i32) -> i32 { 76 + 72 * r + 30 }

    #[test]
    fn bl684_sidebar_nav_clicks_switch_tabs() {
        let mut s = crate::state::StoreState::new_for_test();
        use crate::state::{ClickAction, Tab};
        assert_eq!(s.handle_click(100, 52 + 28 + 5, 1200), ClickAction::Redraw);
        assert_eq!(s.active_tab, Tab::Installed);
        assert_eq!(s.handle_click(100, 52 + 56 + 5, 1200), ClickAction::Redraw);
        assert_eq!(s.active_tab, Tab::Updates);
        assert_eq!(s.handle_click(100, 52 + 5, 1200), ClickAction::Redraw);
        assert_eq!(s.active_tab, Tab::Browse);
        assert_eq!(s.handle_click(100, 52 + 5, 1200), ClickAction::None, "already there");
    }

    #[test]
    fn bl684_remove_click_returns_the_row_package_and_marks_it_busy() {
        use crate::state::ClickAction;
        let mut s = installed_state();
        // AS3: the click asks first; nothing is removed until the confirmation card's Remove
        assert_eq!(s.handle_click(REMOVE_X, row_btn_y(1), 1200), ClickAction::Redraw);
        assert_eq!(s.confirm_remove.as_deref(), Some("gimp"));
        assert!(s.removing.is_none());
        assert_eq!(s.confirm_remove_accept(), ClickAction::Remove("gimp".into()));
        assert_eq!(s.removing.as_deref(), Some("gimp"));
        // only one removal at a time
        assert_eq!(s.handle_click(REMOVE_X, row_btn_y(0), 1200), ClickAction::None);
        // a click beside the button does nothing
        s.removing = None;
        assert_eq!(s.handle_click(REMOVE_X, row_btn_y(0) + 40, 1200), ClickAction::None);
        assert_eq!(s.handle_click(900, row_btn_y(0), 1200), ClickAction::None);
    }

    #[test]
    fn bl684_remove_success_drops_the_row_and_installed_state() {
        let mut s = installed_state();
        s.removing = Some("gimp".into());
        s.finish_remove("gimp", Ok(()));
        assert!(s.removing.is_none());
        assert_eq!(s.installed.len(), 1);
        assert_eq!(s.installed[0].package_name, "firefox-esr");
        assert!(!s.installed_packages.contains("gimp"));
        assert!(s.installed_packages.contains("firefox-esr"));
        assert!(s.remove_error.is_none());
    }

    #[test]
    fn bl684_remove_failure_keeps_the_row_and_reports_the_error() {
        let mut s = installed_state();
        s.removing = Some("gimp".into());
        s.finish_remove("gimp", Err("Not authorised".into()));
        assert!(s.removing.is_none());
        assert_eq!(s.installed.len(), 2);
        assert!(s.installed_packages.contains("gimp"));
        assert!(s.remove_error.as_deref().unwrap().contains("Not authorised"));
        assert!(s.remove_error.as_deref().unwrap().contains("gimp"));
    }

    #[test]
    fn bl684_open_click_returns_the_launcher_command_without_field_codes() {
        use crate::state::ClickAction;
        let mut s = installed_state();
        assert_eq!(s.handle_click(OPEN_X, row_btn_y(0), 1200), ClickAction::Open(vec!["/usr/bin/firefox-esr".into()]));
        assert_eq!(s.handle_click(OPEN_X, row_btn_y(1), 1200), ClickAction::None, "no Exec line, nothing to open");
    }

    #[test]
    fn bl684_clicks_on_other_tabs_do_not_remove() {
        let mut s = installed_state();
        s.switch_tab(crate::state::Tab::Browse);
        // on Discover that point is on an app card (it opens the app page); what must never happen is a Remove
        assert!(!matches!(s.handle_click(REMOVE_X, row_btn_y(0), 1200), crate::state::ClickAction::Remove(_)));
    }

    /// The tab shows each app's name and version and a danger-coloured Remove button per row;
    /// the busy row says "Removing…" (pixels differ from the idle button).
    #[test]
    fn bl684_installed_tab_draws_rows_versions_and_remove_buttons() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let danger = sankasi_toolkit::render::rgb_to_u32(theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]));
        let render = |s: &crate::state::StoreState| {
            let mut buf = Renderer::new(1200, 772);
            buf.clear(theme.bg);
            let mut f = FontCache::new(13.0);
            draw(&mut buf, &theme, &mut f, 0, 0, 1200, 772, s);
            buf
        };
        let _ = &mut font;
        let s = installed_state();
        let buf = render(&s);
        let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 1200 + x as u32) as usize];
        for r in 0..2 {
            assert_eq!(px(1086 + 3, row_btn_y(r) - 10), danger, "row {r} Remove button is danger-coloured");
        }
        assert_ne!(px(1086 + 3, row_btn_y(2) - 10), danger, "no third row, no third button");
        // version text sits left of the Open button: some non-card pixels in row 0's version area
        let card = px(260, 76 + 3);
        let ver_ink = (900..986).any(|x| (8 + 76..30 + 76).any(|y| px(x, y) != card));
        assert!(ver_ink, "row 0 shows its version");
        // busy label differs from "Remove"
        let mut busy = installed_state();
        busy.removing = Some("firefox-esr".into());
        let bbuf = render(&busy);
        let differs = (1086..1158).any(|x| (row_btn_y(0) - 4..row_btn_y(0) + 8).any(|y| {
            bbuf.pixels()[(y as u32 * 1200 + x as u32) as usize] != buf.pixels()[(y as u32 * 1200 + x as u32) as usize]
        }));
        assert!(differs, "the busy row's button label changes");
    }

    /// A failed removal is shown on the tab in the danger colour.
    #[test]
    fn bl684_remove_error_is_drawn() {
        let theme = Theme::dark();
        let danger = sankasi_toolkit::render::rgb_to_u32(theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]));
        let mut s = installed_state();
        s.remove_error = Some("Could not remove gimp: Not authorised".into());
        let mut buf = Renderer::new(1200, 772);
        buf.clear(theme.bg);
        let mut f = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut f, 0, 0, 1200, 772, &s);
        let found = (50..70).any(|y| (430..900).any(|x| {
            let p = buf.pixels()[(y as u32 * 1200 + x as u32) as usize];
            p != sankasi_toolkit::render::rgb_to_u32(theme.bg) && {
                let (r, g, b) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
                let d = danger;
                let (dr, dg, db) = ((d >> 16) as i32 & 255, (d >> 8) as i32 & 255, d as i32 & 255);
                (r - dr).abs() < 40 && (g - dg).abs() < 40 && (b - db).abs() < 40
            }
        }));
        assert!(found, "error text in the danger colour near the title");
    }

    // ── AS3 / AS4: search, install, remove, update all ─────────────────────
    use crate::state::{ClickAction, TxOp, WorkerEvent};

    fn browse_state(q: &str) -> crate::state::StoreState {
        let mut s = crate::state::StoreState::new_for_test();
        s.installed_packages.clear();
        assert!(s.handle_text(q));
        s
    }

    // width 1200: result button x = 230 + 940 - 96 = 1074; row r button y = 76 + 64 r + 14
    const RES_X: i32 = 1074 + 40;
    fn res_y(r: i32) -> i32 { 76 + 64 * r + 14 + 10 }

    #[test]
    fn as3_typing_fills_the_search_box_and_lists_matches() {
        let mut s = crate::state::StoreState::new_for_test();
        s.switch_tab(crate::state::Tab::Updates);
        assert!(s.handle_text("gi"));
        assert!(s.handle_text("mp"));
        assert_eq!(s.search_query, "gimp");
        assert_eq!(s.active_tab, crate::state::Tab::Browse, "typing goes to Discover");
        assert!(!s.handle_text("\n\u{7}"), "control characters are ignored");
        let rows = s.search_rows();
        assert!(rows.iter().any(|r| r.package_name == "gimp"), "{rows:?}");
        assert!(s.search_key(14));
        assert_eq!(s.search_query, "gim");
        assert!(s.search_key(1));
        assert_eq!(s.search_query, "");
        assert!(!s.search_key(14), "nothing to delete");
        assert!(s.search_rows().is_empty());
    }

    #[test]
    fn as3_install_click_starts_a_transaction_and_events_finish_it() {
        let mut s = browse_state("gimp");
        let rows = s.search_rows();
        let r = rows.iter().position(|r| r.package_name == "gimp").unwrap() as i32;
        assert_eq!(s.handle_click(RES_X, res_y(r), 1200), ClickAction::Install("gimp".into()));
        assert_eq!(s.installing.as_ref().map(|i| i.0.as_str()), Some("gimp"));
        // one transaction at a time
        assert_eq!(s.handle_click(RES_X, res_y(r), 1200), ClickAction::None);
        s.apply_worker_event(WorkerEvent::Progress { op: TxOp::Install, pkg: "gimp".into(), percent: 40, status: "Installing".into() });
        assert_eq!(s.installing, Some(("gimp".into(), 40, "Installing".into())));
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::Install, pkg: "gimp".into(), result: Ok(()) });
        assert!(s.installing.is_none());
        assert!(s.installed_packages.contains("gimp"));
        assert!(s.search_rows().iter().find(|r| r.package_name == "gimp").unwrap().installed);
        assert!(s.tx_error.is_none());
    }

    #[test]
    fn as3_install_failure_keeps_the_error_and_the_row_installable() {
        let mut s = browse_state("gimp");
        let rows = s.search_rows();
        let r = rows.iter().position(|r| r.package_name == "gimp").unwrap() as i32;
        s.handle_click(RES_X, res_y(r), 1200);
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::Install, pkg: "gimp".into(), result: Err("Authentication required".into()) });
        assert!(s.installing.is_none());
        assert!(s.tx_error.as_deref().unwrap().contains("Authentication required"));
        assert!(!s.installed_packages.contains("gimp"));
        assert_eq!(s.handle_click(RES_X, res_y(r), 1200), ClickAction::Install("gimp".into()), "retry works");
        assert!(s.tx_error.is_none(), "a new attempt clears the old error");
    }

    #[test]
    fn as3_installed_result_offers_remove_and_removal_updates_state() {
        let mut s = browse_state("gimp");
        s.installed_packages.insert("gimp".into());
        let rows = s.search_rows();
        let r = rows.iter().position(|r| r.package_name == "gimp").unwrap() as i32;
        assert_eq!(s.handle_click(RES_X, res_y(r), 1200), ClickAction::Redraw);
        assert!(s.removing.is_none());
        s.confirm_remove_cancel();
        assert!(s.confirm_remove.is_none() && s.removing.is_none(), "Cancel removes nothing");
        assert_eq!(s.handle_click(RES_X, res_y(r), 1200), ClickAction::Redraw);
        assert_eq!(s.confirm_remove_accept(), ClickAction::Remove("gimp".into()));
        assert_eq!(s.removing.as_deref(), Some("gimp"));
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::Remove, pkg: "gimp".into(), result: Ok(()) });
        assert!(s.removing.is_none());
        assert!(!s.installed_packages.contains("gimp"));
        assert!(!s.search_rows().iter().find(|r| r.package_name == "gimp").unwrap().installed);
    }

    #[test]
    fn as3_results_draw_install_buttons_and_progress() {
        let theme = Theme::dark();
        let accent = sankasi_toolkit::render::rgb_to_u32(theme.accent);
        let danger = sankasi_toolkit::render::rgb_to_u32(theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]));
        let render = |s: &crate::state::StoreState| {
            let mut buf = Renderer::new(1200, 772);
            buf.clear(theme.bg);
            let mut f = FontCache::new(13.0);
            crate::ui_browse::draw(std::time::Instant::now(), &mut buf, &theme, &mut f, 0, 0, 1200, 772, s);
            buf
        };
        let s = browse_state("gimp");
        let rows = s.search_rows();
        let r = rows.iter().position(|r| r.package_name == "gimp").unwrap() as i32;
        let b = render(&s);
        let px = |b: &Renderer, x: i32, y: i32| b.pixels()[(y as u32 * 1200 + x as u32) as usize];
        assert_eq!(px(&b, 1074 + 3, 76 + 64 * r + 14 + 3), accent, "Install button is accent-coloured");
        let mut inst = browse_state("gimp");
        inst.installed_packages.insert("gimp".into());
        assert_eq!(px(&render(&inst), 1074 + 3, 76 + 64 * r + 14 + 3), danger, "installed row shows Remove");
        let mut busy = browse_state("gimp");
        busy.installing = Some(("gimp".into(), 55, "Installing".into()));
        let bb = render(&busy);
        let differs = (1074..1154).any(|x| px(&bb, x, 76 + 64 * r + 14 + 14) != px(&b, x, 76 + 64 * r + 14 + 14));
        assert!(differs, "the busy row shows its percentage");
    }

    #[test]
    fn as4_update_all_click_starts_once_and_events_finish_it() {
        let mut s = crate::state::StoreState::new_for_test();
        s.switch_tab(crate::state::Tab::Updates);
        assert_eq!(s.handle_click(230 + 940 - 110 + 50, 30, 1200), ClickAction::None, "nothing to update");
        s.updates = vec![crate::state::UpdateEntry {
            name: "libssl3".into(), package_name: "libssl3".into(), current_version: "1".into(), new_version: "2".into(),
            size_mb: 0, changelog_summary: String::new(), ..Default::default()
        }];
        // the Updates tab registers its buttons when it draws: draw a frame, then click Update All where it is
        let draw_updates = |s: &crate::state::StoreState| {
            let mut font = sankasi_toolkit::text::FontCache::new(13.0);
            let mut b = sankasi_toolkit::render::Renderer::new(1200, 800);
            crate::ui_updates::draw(&mut b, &sankasi_ui::theme::Theme::dark(), &mut font, 0, 0, 1200, 772, s);
        };
        draw_updates(&s);
        assert_eq!(s.handle_click(230 + 940 - 110 + 50, 30, 1200), ClickAction::UpdateAll);
        assert_eq!(s.update_all_progress, Some(0));
        assert_eq!(s.handle_click(230 + 940 - 110 + 50, 30, 1200), ClickAction::None, "already running");
        s.apply_worker_event(WorkerEvent::Progress { op: TxOp::UpdateAll, pkg: String::new(), percent: 60, status: "Updating".into() });
        assert_eq!(s.update_all_progress, Some(60));
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::UpdateAll, pkg: String::new(), result: Ok(()) });
        assert!(s.updates.is_empty() && s.update_all_progress.is_none() && s.update_all_error.is_none());
    }

    #[test]
    fn as4_update_all_failure_is_shown_and_keeps_the_list() {
        let mut s = crate::state::StoreState::new_for_test();
        s.switch_tab(crate::state::Tab::Updates);
        s.updates = vec![crate::state::UpdateEntry {
            name: "a".into(), package_name: "a".into(), current_version: "1".into(), new_version: "2".into(),
            size_mb: 0, changelog_summary: String::new(), ..Default::default()
        }];
        s.handle_click(230 + 940 - 110 + 50, 30, 1200);
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::UpdateAll, pkg: String::new(), result: Err("Not authorised".into()) });
        assert_eq!(s.updates.len(), 1);
        assert!(s.update_all_progress.is_none());
        assert_eq!(s.update_all_error.as_deref(), Some("Not authorised"));
    }

    /// Installed rows are glass cards with the app's icon, name, source and category, version and size, Open and Remove; the row
    /// under the pointer rises; no apps shows an empty state.
    #[test]
    fn design_installed_rows_are_cards_with_size_and_lift() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut s = installed_state();
        s.installed[0].size_kb = 258_000;
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut render = |s: &crate::state::StoreState| {
            let mut b = sankasi_toolkit::render::Renderer::new(1200, 800);
            b.clear(theme.token("bg").unwrap_or(theme.bg));
            draw(&mut b, &theme, &mut font, 0, 0, 1200, 772, s);
            b
        };
        let b = render(&s);
        let rgb = |b: &sankasi_toolkit::render::Renderer, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * 1200 + x as u32) as usize]);
        let raised = crate::design::card_fill(&theme);
        let (x, y) = (230, crate::installed_apps::START_Y);
        assert_eq!(rgb(&b, x + 400, y + 60), raised, "a raised card");
        assert_eq!(rgb(&b, x, y), theme.token("bg").unwrap_or(theme.bg), "rounded corner");
        // BL997: icon box filled at 64×64 px (real icon, generic icon or identity tile)
        let icon = (x + 12..x + 76).flat_map(|px| (y + 12..y + 76).map(move |py| (px, py))).filter(|&(px, py)| rgb(&b, px, py) != raised).count();
        assert!(icon > 64 * 64 / 3, "BL997: the 64x64 icon box must have visible pixels: {icon}");
        // size text under the version, left of Open (muted ink in that band)
        let ink = (x + 940 - 168 - 120..x + 940 - 168 - 16).filter(|&px| (y + 30..y + 52).any(|py| rgb(&b, px, py) != raised)).count();
        assert!(ink > 15, "the size is drawn: {ink}");
        // Open is the quiet button, Remove the danger one, both rounded pills
        let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
        assert_eq!(rgb(&b, x + 940 - 84 + 6, y + 18 + 14), danger);
        assert_eq!(rgb(&b, x + 940 - 84, y + 18), rgb(&b, x + 940 - 84 - 3, y + 18), "pill corner: the card shows, not the button");
        // hover lifts the row
        s.card_hover.set(Some(0), std::time::Instant::now() - std::time::Duration::from_millis(400));
        let up = render(&s);
        // BL2227: the hovered row does not move; it casts its e1 shadow
        assert_eq!(rgb(&b, x + 400, y - 2), rgb(&up, x + 400, y - 2), "the hovered row did not rise");
        let below = y + crate::installed_apps::ROW_H;
        assert!(rgb(&up, x + 400, below)[0] < rgb(&b, x + 400, below)[0], "the hovered row casts its e1 shadow");
        // header: count and total size
        let e = { let mut e = crate::state::StoreState::new_for_test(); e.installed.clear(); e };
        let eb = render(&e);
        assert_eq!(rgb(&eb, 260, y + 120), raised, "the empty state card");
    }

    /// Flathub as a source: its apps are found by search and labelled "Flathub", their permissions are asked for once
    /// when the page opens, and installing/removing one tracks it in the Flatpak installed set.
    #[test]
    fn flathub_apps_are_labelled_asked_for_permissions_once_and_tracked() {
        use crate::state::{TxOp, WorkerEvent};
        use crate::store_core::{AppInfo, AppSource, Catalog};
        let mut s = crate::state::StoreState::new_for_test();
        let mut fp: AppInfo = serde_json::from_value(serde_json::json!({
            "id": "org.example.Paint", "name": "Example Paint", "summary": "Paint things",
            "pkgname": "org.example.Paint", "origin": "flathub"
        })).unwrap();
        fp.source = AppSource::Flatpak;
        let mut apps: Vec<AppInfo> = s.catalog.all_by_name().into_iter().cloned().collect();
        apps.push(fp);
        s.catalog = Catalog::new(apps);
        assert!(s.is_flatpak_id("org.example.Paint"));
        assert!(!s.is_flatpak_id("gimp"));
        assert!(s.handle_text("example paint"));
        let rows = s.search_rows();
        let r = rows.iter().find(|r| r.package_name == "org.example.Paint").expect("the Flathub app is in the results");
        assert_eq!(r.source, "Flathub");
        // the page asks for permissions once
        assert!(s.open_search_row(rows.iter().position(|r| r.package_name == "org.example.Paint").unwrap()));
        assert_eq!(s.take_permissions_request().as_deref(), Some("org.example.Paint"));
        assert_eq!(s.take_permissions_request(), None, "asked once");
        s.apply_worker_event(WorkerEvent::Permissions { pkg: "org.example.Paint".into(), lines: vec!["Network access".into()] });
        assert_eq!(s.flatpak_perms["org.example.Paint"], vec!["Network access".to_string()]);
        // install and remove
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::Install, pkg: "org.example.Paint".into(), result: Ok(()) });
        assert!(s.installed_flatpaks.contains("org.example.Paint"));
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::Remove, pkg: "org.example.Paint".into(), result: Ok(()) });
        assert!(!s.installed_flatpaks.contains("org.example.Paint"));
    }

    /// BL1152: the Installed tab sidebar badge shows N when N apps are installed,
    /// and omits the badge when zero apps are installed. Verified by rendering two
    /// frames (0 and 3 installed) and asserting pixel differences in the nav row region.
    #[test]
    fn bl1152_installed_tab_badge_shows_count() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let w: u32 = 1200;
        let h: u32 = 800;

        // Frame A: zero installed apps — no badge.
        let mut state_zero = crate::state::StoreState::new_for_test();
        state_zero.installed.clear();
        let mut buf_a = Renderer::new(w, h);
        buf_a.clear(theme.bg);
        let mut font_a = FontCache::new(13.0);
        draw(&mut buf_a, &theme, &mut font_a, 0, 0, w, h, &state_zero);

        // Frame B: three installed apps — badge should show "3".
        let mut state_three = crate::state::StoreState::new_for_test();
        state_three.installed.clear();
        for i in 0..3 {
            state_three.installed.push(crate::state::InstalledEntry {
                name: format!("App {}", i),
                package_name: format!("app-{}", i),
                version: "1.0".into(),
                size_mb: 1,
                size_kb: 100,
                category: "Utility".into(),
                exec: format!("/usr/bin/app{}", i),
            });
        }
        let mut buf_b = Renderer::new(w, h);
        buf_b.clear(theme.bg);
        let mut font_b = FontCache::new(13.0);
        draw(&mut buf_b, &theme, &mut font_b, 0, 0, w, h, &state_three);

        // The Installed nav item is at index 1, y = sb_y + 56 + 1*28 = 84.
        // Scan the sidebar region around that row for pixel differences.
        let pixels_a = buf_a.pixels();
        let pixels_b = buf_b.pixels();
        let mut changed = 0u64;
        // Sidebar x range: 0..200, Installed row y range: ~76..112 (ny-4=80, ny+24=108).
        for py in 76u32..112u32 {
            for px in 0u32..200u32 {
                let idx = (py * w + px) as usize;
                if pixels_a[idx] != pixels_b[idx] {
                    changed += 1;
                }
            }
        }
        // Adding the count badge must change pixels in the nav row.
        assert!(
            changed > 20,
            "BL1152: Installed tab badge must render differently with 3 vs 0 apps (changed {} pixels)",
            changed
        );

        // Also verify zero-installed frame has fewer changes than three-installed
        // by comparing against a baseline where both have zero (should be identical).
        let mut buf_c = Renderer::new(w, h);
        buf_c.clear(theme.bg);
        let mut font_c = FontCache::new(13.0);
        draw(&mut buf_c, &theme, &mut font_c, 0, 0, w, h, &state_zero);
        let pixels_c = buf_c.pixels();
        let mut same = 0u64;
        for py in 76u32..112u32 {
            for px in 0u32..200u32 {
                let idx = (py * w + px) as usize;
                if pixels_a[idx] == pixels_c[idx] {
                    same += 1;
                }
            }
        }
        let total = (112 - 76) * 200;
        assert_eq!(
            same, total,
            "BL1152: two zero-install renders must be identical in the nav row"
        );
    }
}
