//! BL9888: Settings > Desktop & Dock — the dock's own choices, stored in desktop.json under "dock" (DockConfig).
//! Card 1: the Size and Magnification sliders side by side, each with Small/Large and Off/100 % endpoint labels.
//! Card 2: Dock position on screen, Minimized window animation and Window title bar double-click action popups with
//! Minimize windows into application icon. Card 3: the four dock switches. Then Desktop & Stage Manager.
//! The handlers are in desktop_dock.rs; the accessible names are read from here by a11y_tree.rs.

use super::*;
use crate::desktop_config::DockConfig;

/// The steps of the Size slider and the word shown at the knob in each (0 and 1 are both "Small", 3 and 4 both "Large").
pub(crate) const SIZE_WORDS: [&str; 5] = ["Small", "Small", "Default", "Large", "Large"];
/// The steps of the Magnification slider: Off, then four increasing amounts.
pub(crate) const MAG_WORDS: [&str; 5] = ["Off", "25%", "50%", "75%", "100%"];
/// The gap between two cards.
pub(crate) const GAP: i32 = 8;
/// The height of a slider track's and a checkbox's clickable band.
const CONTROL_H: i32 = 28;


thread_local! {
    /// The popup whose list is drawn (its key).
    static OPEN: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The popups drawn in order: key, label, options, and the saved word they show.
    static POPUPS: std::cell::RefCell<Vec<(&'static str, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The open popup key (tests).
pub(crate) fn open_popup() -> Option<&'static str> {
    OPEN.with(|o| o.get())
}

/// The open popup key.
pub(crate) fn set_open(key: Option<&'static str>) {
    OPEN.with(|o| o.set(key));
}

/// Forget the open popup and the popups drawn (a test that draws the pane twice).
pub(crate) fn reset() {
    set_open(None);
    POPUPS.with(|p| p.borrow_mut().clear());
}

/// The popups drawn in order: (key, the value shown) (tests).
pub(crate) fn popups_drawn() -> Vec<(&'static str, String)> {
    POPUPS.with(|p| p.borrow().clone())
}

/// A popup's row name and its saved word for a key.
pub(crate) fn popup_value(key: &str, cfg: &DockConfig) -> (&'static str, String) {
    match popups(cfg).into_iter().find(|p| p.key == key) {
        Some(p) => (p.label, p.current),
        None => ("", String::new()),
    }
}

/// The saved words of `key`'s options, lower-case (the handler's choices); None when it is no popup.
pub(crate) fn option_words(key: &str) -> Option<&'static [&'static str]> {
    popups(&DockConfig::default()).into_iter().find(|p| p.key == key).map(|p| p.words)
}

/// A slider's row name and the word at each of its steps.
pub(crate) fn slider_words(key: &str) -> (&'static str, &'static [&'static str]) {
    match key {
        "size" => ("Size", &SIZE_WORDS),
        _ => ("Magnification", &MAG_WORDS),
    }
}

/// A popup row: its key, its label, its options as drawn and their saved words (lower-case, same order).
pub(crate) struct PopupDef {
    pub key: &'static str,
    pub label: &'static str,
    pub words: &'static [&'static str],
    pub options: &'static [&'static str],
    pub current: String,
}

/// The saved word of `key`.
fn cfg_value(cfg: &DockConfig, key: &str) -> String {
    match key {
        "position" => cfg.position.clone(),
        "minimized_animation" => cfg.minimized_animation.clone(),
        "titlebar_double_click" => cfg.titlebar_double_click.clone(),
        "click_wallpaper" => cfg.click_wallpaper.clone(),
        _ => String::new(),
    }
}

/// Every popup row of the pane, in order: card 2's three, then the Click wallpaper row.
fn popups(cfg: &DockConfig) -> Vec<PopupDef> {
    vec![
        PopupDef { key: "position", label: "Dock position on screen", words: &["left", "bottom", "right"], options: &["Left", "Bottom", "Right"], current: cfg.position.clone() },
        PopupDef { key: "minimized_animation", label: "Minimized window animation", words: &["genie", "scale", "none"], options: &["Genie", "Scale", "None"], current: cfg.minimized_animation.clone() },
        PopupDef { key: "titlebar_double_click", label: "Window title bar double-click action", words: &["zoom", "minimize", "show_desktop"], options: &["Zoom", "Minimize all windows to the side", "Show desktop"], current: cfg.titlebar_double_click.clone() },
        PopupDef { key: "click_wallpaper", label: "Click wallpaper to show desktop", words: &["always", "stage_manager_only"], options: &["Always", "Only in Stage Manager"], current: cfg.click_wallpaper.clone() },
    ]
}

/// The three popups of card 2, in order.
fn card2_popups(cfg: &DockConfig) -> Vec<PopupDef> {
    popups(cfg).into_iter().take(3).collect()
}

/// A switch row: its key and its label.
fn toggle_rows() -> [(&'static str, &'static str); 7] {
    [
        ("minimize_into_app_icon", "Minimize windows into application icon"),
        ("auto_hide", "Automatically hide and show the Dock"),
        ("animate_opening", "Animate opening applications"),
        ("show_indicators", "Show indicators for open applications"),
        ("show_suggested", "Show suggested and recent apps in Dock"),
        ("stage_manager", "Stage Manager"),
        ("show_recent_apps_stage_manager", "Show recent apps in Stage Manager"),
    ]
}

/// "bottom" -> "Bottom".
pub(crate) fn title(word: &str) -> String {
    let mut c = word.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// BL9968 (VERIFY FAIL of BL9888): the card corner of the Settings pane, the macOS one — 10 px
/// (look-and-feel §7, the Trackpad card's radius, BL9967). Drawn in logical pixels: the renderer scales
/// the radius once (BL9968 (1): the old code scaled it a second time, so at 2x a 14 px card came out
/// with ~28 px corners that cut into the first and last rows).
const CARD_R: u32 = 10;
/// A card's top and bottom padding (the sides keep the 12 px every row uses).
const CARD_PAD: i32 = 8;

/// BL9956 (owner, 15 Dec 9:20 PM: no glass): one solid card of the pane — the one central card material
/// (`sankasi_ui::material`): the solid card body, a 1 px hairline all round, and a soft shadow under it (the material
/// marks cards as floating surfaces). The pane registers no vibrancy region, so none of it reaches the window's
/// frosted backing. BL9968: the 10 px corners and the hairline follow the card's own rounded outline (BL9967).
fn draw_solid_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    let dark = theme.dark && !theme.hc;
    // `Material::card` answers the body, the hairline, whether it may be glass (never for a card) and whether it floats
    let card = sankasi_ui::material::Material::card(dark);
    assert!(!card.is_glass(), "a Settings card is never glass (BL9956)");
    let k = buf.scale_f().max(1.0);
    // the soft shadow: the card's shape grown a little, darkened a little, under its bottom and side edges
    if card.shadow {
        let sh = [0u8, 0, 0];
        for i in (1..=5).rev() {
            let grow = ((i * 2) as f32 * k).round() as u32;
            let a = (0.05 * (6 - i) as f32 / 5.0 * 255.0).round() as u8;
            buf.fill_rect_alpha(x - grow as i32, y - grow as i32 / 2 + grow as i32, w + grow * 2, h + grow, sh, a);
        }
    }
    // BL9968 (1): the solid body with the 10 px corners, the radius scaled once by the renderer itself
    buf.fill_rounded_rect(x, y, w.max(1), h.max(1), CARD_R, card.body);
    // the 1 px hairline all round: one rounded outline that follows the card's own corners (the Trackpad
    // card's fix, BL9967), not four straight edges with a nick at each corner
    if let Some(hc) = card.hairline {
        let a = card.hairline_alpha;
        let mix = |body: u8, line: u8| (body as f32 * (1.0 - a) + line as f32 * a).round() as u8;
        let rim = [mix(card.body[0], hc[0]), mix(card.body[1], hc[1]), mix(card.body[2], hc[2])];
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, y as f32, w as f32, h as f32, CARD_R as f32, 1.0, rim);
    }
    super::note_bottom(y + h as i32);
    // the same bookkeeping `draw_card` does for the other panes' cards: the fade-zone overlap range
    note_content_in_fade(y, y + h as i32);
}

/// Draw the Desktop & Dock pane. `apps` draws the BL9940 "Apps in the bar" card below the pane's own cards.
pub(super) fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    mut apps: impl FnMut(&mut Renderer, &Theme, &mut FontCache, i32, i32, u32),
) {
    let cfg = crate::desktop_config::load().dock;
    let row_h = CONTROL_ROW_HEIGHT as i32;
    let lh = font.line_height().ceil() as i32;
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let border = theme.token("border").unwrap_or(theme.line);
    let accent = accent_of(theme);
    // BL9968 (3): the macOS slider (BL9882) — a thin 6 px track and a white 20 px knob whose shadow ring
    // reaches `slider_mac_reach` below the track's top; the pane reserves exactly that.
    let reach = sankasi_toolkit::controls::slider_mac_reach(0);
    // BL9968 (4): the popup button's geometry (BL9882): the value right-aligned in text_secondary, ending a
    // gutter before the capsule; the capsule sits a margin inside the card's inset.
    let cap_w = sankasi_toolkit::controls::spec::popup_capsule_w();
    let cap_margin = sankasi_toolkit::controls::spec::popup_capsule_margin();
    let cap_gutter = sankasi_toolkit::controls::spec::popup_capsule_gutter();
    let inset = 12;
    let divider = |buf: &mut Renderer, yy: i32| buf.fill_rect(x + inset, yy, (w as i32 - inset * 2).max(0) as u32, 1, border);
    let mut cy = y;
    POPUPS.with(|p| p.borrow_mut().clear());

    // ---- card 1: Size and Magnification, side by side (macOS: the name above a thin slider, the step's
    // word beside the knob, the Small/Large (Off/100 %) endpoints below it).
    let half = (w as i32 - 36) / 2;
    let track_w = (half - 24).max(40);
    // a card's height is always a whole number of pixels so every row sits on a whole physical pixel
    // at every scale (2x/3x), where a row's band cannot overlap its neighbour's
    let card1_h = CARD_PAD + lh + 6 + reach + 4 + lh + CARD_PAD;
    draw_solid_card(buf, theme, x, cy, w, card1_h as u32);
    for (col, key, label, value, steps) in [
        (0, "size", "Size", cfg.size.min(4), SIZE_WORDS),
        (1, "magnification", "Magnification", cfg.magnification.min(4), MAG_WORDS),
    ] {
        let cx = x + inset + col * (half + inset);
        draw_text(buf, font, cx, cy + CARD_PAD, label, theme.fg);
        let ty = cy + CARD_PAD + lh + 6;
        let pct = value * 25;
        let thumb_x = draw_slider(buf, cx, ty, track_w as u32, 0, pct, theme);
        // the step's word beside the knob: right of the thumb when there is room, else left of it
        let word = steps[value as usize];
        let ww = font.measure(word).ceil() as i32;
        let right_side = thumb_x + 14 + ww <= cx + track_w;
        let wx = if right_side { thumb_x + 14 } else { thumb_x - 14 - ww };
        let wy = ty + (reach - lh) / 2;
        draw_text(buf, font, wx, wy, word, muted);
        let track = Act::DockSlider { key, track_x: cx, track_w };
        hits::add(cx, ty - 4, track_w as u32, (reach + 8).max(CONTROL_ROW_HEIGHT as i32) as u32, track.clone());
        hits::add_value(&track, pct as f64);
        let ey = ty + reach + 2;
        draw_text(buf, font, cx, ey, steps[0], muted);
        draw_text_right_aligned(buf, font, cx + track_w, ey, steps[4], muted);
    }
    cy += card1_h + GAP;

    // ---- a popup row (BL9968 (2) and (4)): a standard control row like a switch row — the name at the
    // left, the value and the capsule at the right inside the card's inset. Later hits win over the list
    // drawn below.
    let popup_row = |buf: &mut Renderer, font: &mut FontCache, ry: i32, p: &PopupDef| {
        let ty = ry + (row_h - lh) / 2;
        let inner_right = x + w as i32 - inset;
        let cap_x = inner_right - cap_margin - cap_w;
        let value_right = cap_x - cap_gutter;
        // the saved value keeps the row's whole width (the capsule's column aside) and is never cut; the
        // label gives way first. The row shows the option's own label ("minimize" -> "Minimize all windows
        // to the side"), the saved word read as words when it is none of them.
        let full = (value_right - (x + inset)).max(40) as u32;
        let saved = cfg_value(&cfg, p.key);
        let value = match p.words.iter().position(|word| *word == saved) {
            Some(i) => p.options[i].to_string(),
            None => saved
                .split('_')
                .flat_map(|word| word.split_whitespace())
                .map(title)
                .collect::<Vec<_>>()
                .join(" "),
        };
        let shown = fit_row_text(font, &value, full);
        let name = if font.measure(&shown) + 8.0 <= full as f32 {
            fit_row_text(font, p.label, full.saturating_sub(font.measure(&shown).ceil() as u32 + 8))
        } else {
            p.label.to_string()
        };
        draw_text(buf, font, x + inset, ty, &name, theme.fg);
        draw_text_right_aligned(buf, font, value_right, ty, &shown, muted);
        POPUPS.with(|l| l.borrow_mut().push((p.key, shown.clone())));
        // the capsule (BL9968 (4)): inside the card's inset, its chevrons no longer on the card's edge
        let ch = sankasi_toolkit::controls::spec::popup_capsule_h(row_h);
        sankasi_toolkit::controls::draw_popup_capsule(buf, theme, cap_x, ry + (row_h - ch) / 2, cap_w, ch);
        // BL9888: the row's band from the value to the card's inner inset. `hits::add` pads it to the
        // 28 px minimum target itself; padding it twice would make the target reach over the neighbouring
        // rows, which `pointer::hit_index` then prefers.
        let vx = (value_right - font.measure(&shown).ceil() as i32).max(x + inset);
        hits::add(vx, ry, (inner_right - vx) as u32, row_h as u32, Act::DockPopupOpen(p.key));
    };
    // ---- a switch row: its name and a toggle at the right
    let switch_row = |buf: &mut Renderer, font: &mut FontCache, ry: i32, key: &'static str, label: &str, on: bool| {
        let ty = ry + (row_h - lh) / 2;
        let name = fit_row_text(font, label, (w as i32 - 24 - 52).max(40) as u32);
        draw_text(buf, font, x + inset, ty, &name, theme.fg);
        let (tx, tyy) = toggle_slot(x, w, ry, CONTROL_ROW_HEIGHT);
        draw_toggle(buf, tx, tyy, on, theme);
        hits::add(x, ry, w, CONTROL_ROW_HEIGHT, Act::DockToggle(key));
    };

    // ---- card 2: the three popups and the minimize-into-app-icon switch — four rows of the one pitch
    // (BL9968 (2): the popup rows used to reserve a slider's height, leaving ~100 px of empty card under
    // "Dock position on screen" and "Minimized window animation")
    let card2 = card2_popups(&cfg);
    let card2_h = CARD_PAD + 4 * row_h + CARD_PAD;
    draw_solid_card(buf, theme, x, cy, w, card2_h as u32);
    let mut ry = cy + CARD_PAD;
    for (i, p) in card2.iter().enumerate() {
        popup_row(buf, font, ry, p);
        ry += row_h;
        if i + 1 < card2.len() {
            divider(buf, ry - 1);
        }
    }
    switch_row(buf, font, ry, "minimize_into_app_icon", "Minimize windows into application icon", cfg.minimize_into_app_icon);
    cy += card2_h + GAP;

    // ---- card 3: the four dock switches
    let keys = ["auto_hide", "animate_opening", "show_indicators", "show_suggested"];
    let states = [cfg.auto_hide, cfg.animate_opening, cfg.show_indicators, cfg.show_suggested];
    draw_solid_card(buf, theme, x, cy, w, (keys.len() as i32 * row_h) as u32);
    for (i, key) in keys.iter().enumerate() {
        let label = toggle_rows().iter().find(|(k, _)| k == key).map(|(_, l)| *l).unwrap_or("");
        switch_row(buf, font, cy + i as i32 * row_h, key, label, states[i]);
        if i + 1 < keys.len() {
            divider(buf, cy + i as i32 * row_h + row_h - 1);
        }
    }
    cy += keys.len() as i32 * row_h + GAP;

    // ---- Desktop & Stage Manager
    cy += section_h();
    draw_section_header(buf, font, x, cy, "DESKTOP & STAGE MANAGER", theme);
    cy += section_h();

    // card 4: Show items (two checkboxes), the Click wallpaper row, and the row's explanation inside the card
    let wp = &popups(&cfg)[3];
    let explain = "Click the wallpaper to show the desktop: the windows move aside and the desktop's items and widgets show.";
    let lines = text_lines_wrapped(font, explain, (w as i32 - 2 * inset).max(40), 2);
    let text_h = lines.len() as i32 * 16;
    let card4_h = CARD_PAD + 3 * row_h + row_h + 4 + text_h + CARD_PAD;
    draw_solid_card(buf, theme, x, cy, w, card4_h as u32);
    let mut ry = cy + CARD_PAD;
    draw_text(buf, font, x + inset, ry + (row_h - lh) / 2, "Show items", theme.fg);
    ry += row_h;
    // BL9968 (5): the toolkit's checkbox — an anti-aliased box with an anti-aliased check mark (the old
    // one was a 16 px block with a 3x3-pixel-per-step tick, pixelated at every scale)
    for (i, (label, on)) in [("On Desktop", cfg.show_items_on_desktop), ("In Stage Manager", cfg.show_items_in_stage_manager)].into_iter().enumerate() {
        let by = ry + (row_h - sankasi_toolkit::controls::CHECKBOX) / 2;
        sankasi_toolkit::controls::draw_checkbox(buf, theme, x + inset + 4, by, on, false);
        draw_text(buf, font, x + inset + 4 + sankasi_toolkit::controls::CHECKBOX + 8, ry + (row_h - lh) / 2, label, theme.fg);
        hits::add(x + inset, ry, (w as i32 - 2 * inset) as u32, row_h as u32, Act::DockShowItem(i == 0));
        ry += row_h;
        if i == 0 {
            divider(buf, ry - 1);
        }
    }
    popup_row(buf, font, ry, wp);
    ry += row_h + 4;
    for (i, l) in lines.iter().enumerate() {
        draw_text(buf, font, x + inset, ry + i as i32 * 16, l, muted);
    }
    cy += card4_h + GAP;

    // card 5: Stage Manager with its explanation, and Show recent apps in Stage Manager
    let card5_h = 2 * row_h;
    draw_solid_card(buf, theme, x, cy, w, card5_h as u32);
    switch_row(buf, font, cy, "stage_manager", "Stage Manager", cfg.stage_manager);
    divider(buf, cy + row_h - 1);
    switch_row(buf, font, cy + row_h, "show_recent_apps_stage_manager", "Show recent apps in Stage Manager", cfg.show_recent_apps_stage_manager);
    cy += card5_h + GAP;
    let sm = "Stage Manager keeps the windows you are using in the middle of the screen and tucks the rest into a strip at the side, so there is less to look at.";
    cy += draw_section_description(buf, font, x, cy, w, sm, theme) + GAP;

    // the open popup's list: the saved option in the accent, the others in the normal colour; each row is a control
    if let Some(key) = open_popup() {
        let p = popups(&cfg).into_iter().find(|p| p.key == key).expect("the open popup is drawn");
        let current = title(&cfg_value(&cfg, key));
        for (i, o) in p.options.iter().enumerate() {
            let ryy = cy + i as i32 * row_h;
            let tyy = ryy + (row_h - lh) / 2;
            draw_text(buf, font, x + 36, tyy, o, if current.eq_ignore_ascii_case(o) { accent } else { theme.fg });
            hits::add(x + inset, ryy, (w as i32 - 2 * inset) as u32, row_h as u32, Act::DockPopupPick(key, p.words[i].to_string()));
            if i + 1 < p.options.len() {
                divider(buf, ryy + row_h - 1);
            }
        }
        cy += p.options.len() as i32 * row_h;
    }

    apps(buf, theme, font, x, cy + GAP, w);
    note_bottom(cy + GAP + lh);
}

/// The row name of a switch key.
pub(crate) fn toggle_row_label(key: &str) -> String {
    toggle_rows().iter().find(|(k, _)| *k == key).map(|(_, l)| l.to_string()).unwrap_or_else(|| key.to_string())
}
