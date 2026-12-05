//! BL3510 (docs/design/installer-language-keyboard-passphrase.md section 1): the language step drawn into real frames: the 320 px list of
//! 48 px rows (native name over English name), the preview pane that follows the hovered or chosen language, the 220 ms and 140 ms
//! cross-fades, the step's own words in the chosen language and the mirrored preview for Arabic.
use crate::interact::{self, Hit, LANGUAGES};
use crate::state::{InstallerState, Step};
use crate::welcome_lang::{chrome, draw, english_name, is_rtl, lang_layout};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 800;
const H: u32 = 600;

fn state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::Welcome;
    s.clock_override = Some(1_000_000);
    s
}

fn frame(s: &InstallerState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.token("surface").unwrap_or(theme.panel));
    interact::clear_hits();
    draw(&mut buf, &theme, &mut font, 0, 0, W as i32, 552, s);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> u32 {
    b.pixels()[y as usize * W as usize + x as usize]
}

fn near(p: u32, c: [u8; 3], tol: i32) -> bool {
    let (r, g, b) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
    (r - c[0] as i32).abs() <= tol && (g - c[1] as i32).abs() <= tol && (b - c[2] as i32).abs() <= tol
}

fn idx(loc: &str) -> usize {
    LANGUAGES.iter().position(|l| l.0 == loc).expect("a language")
}

fn lay(s: &InstallerState) -> crate::welcome_lang::LangLayout {
    lang_layout(0, 0, W as i32, 552, s)
}

#[test]
fn the_list_is_one_480_px_column_with_48_px_rows_and_a_pill_search() {
    // BL4330 (design-pc4-simple 2.2): the language list is the whole screen: a 480 px column, no divider, no preview pane
    let s = state();
    let l = lay(&s);
    assert_eq!((l.search.2, l.search.3), (480, 36), "the search field is the column's width and 36 px high");
    assert!(l.rows.len() <= 10, "ten rows at most are visible");
    assert!(l.rows.iter().all(|r| r.3 == 48 && r.2 == 464), "48 px rows, 8 px in from each side of the 480 px column");
    assert_eq!(l.rows[1].1 - l.rows[0].1, 48, "no gap between rows");
    assert_eq!(l.preview, (0, 0, 0, 0), "no preview pane");
    let theme = Theme::dark();
    let b = frame(&s);
    let border = theme.token("border").unwrap_or(theme.line);
    // the search is a pill: its corner pixel is not the border colour, its middle edge is
    assert!(near(px(&b, l.search.0 + 150, l.search.1), border, 6));
    assert!(!near(px(&b, l.search.0, l.search.1), border, 6));
}

#[test]
fn each_row_has_the_native_name_over_the_english_name() {
    let s = state();
    let _ = frame(&s);
    let json = interact::dump_json("Welcome", (0.0, 0.0));
    assert!(json.contains("Deutsch") && json.contains("Fran\u{e7}ais") && json.contains("\u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}"), "native names are drawn: {json}");
    assert_eq!(english_name("de_DE.UTF-8"), "German");
    assert_eq!(english_name("ja_JP.UTF-8"), "Japanese");
    assert_eq!(english_name("ar_EG.UTF-8"), "Arabic");
    for l in LANGUAGES.iter() {
        assert!(!english_name(l.0).is_empty(), "{} has an English name", l.0);
    }
    // two lines of ink in a row, native above English
    let theme = Theme::dark();
    let l = lay(&s);
    let b = frame(&s);
    let row = l.rows[2];
    let ink_rows: Vec<i32> = (row.1..row.1 + 48).filter(|&y| (row.0 + 12..row.0 + 150).any(|x| near(px(&b, x, y), theme.token("text_primary").unwrap_or(theme.fg), 30) || near(px(&b, x, y), theme.token("text_secondary").unwrap_or(theme.mut_), 30))).collect();
    assert!(ink_rows.first().unwrap() < &(row.1 + 24) && ink_rows.last().unwrap() > &(row.1 + 28), "ink in the upper and the lower half: {ink_rows:?}");
}

#[test]
fn the_list_scrolls_past_ten_rows_and_follows_the_chosen_language() {
    let mut s = state();
    assert_eq!(lay(&s).rows.len(), 10);
    assert_eq!(lay(&s).rows[0].4, 0);
    let last = LANGUAGES.len() - 1;
    s.set_language(last, 1_000_000);
    let l = lay(&s);
    assert_eq!(l.rows.last().unwrap().4, last, "Arabic, the last, is in view");
    assert_eq!(l.rows.len(), 10);
    s.set_language(0, 1_000_100);
    assert_eq!(lay(&s).rows[0].4, 0, "and back at the top");
}

#[test]
fn the_selected_row_has_the_selected_fill_and_an_accent_bar_and_a_hovered_one_the_hover_fill() {
    let theme = Theme::dark();
    let mut s = state();
    s.set_language(idx("de_DE.UTF-8"), 1_000_000);
    s.set_hover_language(Some(idx("fr_FR.UTF-8")));
    let l = lay(&s);
    let b = frame(&s);
    let sel = l.rows.iter().find(|r| r.4 == idx("de_DE.UTF-8")).unwrap();
    let hov = l.rows.iter().find(|r| r.4 == idx("fr_FR.UTF-8")).unwrap();
    assert!(near(px(&b, sel.0 + 200, sel.1 + 4), theme.token("selected").unwrap_or(theme.line), 4), "selected fill");
    assert!(near(px(&b, sel.0 - 7, sel.1 + 20), theme.accent, 4), "the 2 px accent bar at the left edge");
    assert!(near(px(&b, hov.0 + 200, hov.1 + 4), theme.token("hover").unwrap_or(theme.line), 4), "hover fill");
    assert_eq!(interact::hit_at(sel.0 + 50, sel.1 + 10), Some(Hit::Language(idx("de_DE.UTF-8"))));
}

#[test]
fn choosing_japanese_relabels_within_220_ms_and_the_preview_shows_the_japanese_greeting() {
    let t0 = 1_000_000;
    let mut s = state();
    let ja = idx("ja_JP.UTF-8");
    s.clock_override = Some(t0);
    s.set_language(ja, t0);
    s.preview_tick();
    assert_eq!(s.preview_to, "ja_JP.UTF-8");
    assert_eq!(s.preview_dur_ms, 220, "a choice fades over base");
    assert_eq!(s.relabel_alpha(), 0.0);
    let at = |ms: u64, s: &mut InstallerState| {
        s.clock_override = Some(t0 + ms);
        (s.relabel_alpha(), s.preview_alpha())
    };
    let (r, p) = at(110, &mut s);
    assert!((r - 0.5).abs() < 0.01 && (p - 0.5).abs() < 0.01, "half way at 110 ms: {r} {p}");
    let (r, p) = at(190, &mut s);
    assert!(r > 0.85 && p > 0.85, "within 220 - 30 ms it is all but there");
    let (r, p) = at(250, &mut s);
    assert_eq!((r, p), (1.0, 1.0), "done by 220 + 30 ms");
    assert!(!s.language_animating());
    // the words are Japanese and the preview holds the Japanese greeting
    assert_eq!(chrome("ja_JP.UTF-8").next, "\u{6b21}\u{3078}");
    assert_ne!(chrome("ja_JP.UTF-8").search, chrome("en_US.UTF-8").search);
    let _ = frame(&s);
    let json = interact::dump_json("Welcome", (0.0, 0.0));
    assert!(json.contains(chrome("ja_JP.UTF-8").search), "the step's own words are Japanese");
    // at the instant of the choice the old words still show, at the end the new ones: the frames differ
    s.clock_override = Some(t0);
    let early = frame(&s);
    s.clock_override = Some(t0 + 300);
    let late = frame(&s);
    assert_ne!(early.pixels(), late.pixels());
}

#[test]
fn hovering_a_language_previews_it_over_140_ms_and_leaving_goes_back() {
    let t0 = 2_000_000;
    let mut s = state();
    s.clock_override = Some(t0);
    s.set_hover_language(Some(idx("de_DE.UTF-8")));
    s.preview_tick();
    assert_eq!(s.preview_to, "de_DE.UTF-8", "the preview follows the pointer");
    assert_eq!(s.preview_dur_ms, 140, "a hover fades over fast");
    s.clock_override = Some(t0 + 70);
    assert!((s.preview_alpha() - 0.5).abs() < 0.01);
    s.clock_override = Some(t0 + 140);
    assert_eq!(s.preview_alpha(), 1.0);
    assert_eq!(s.locale, "en_US.UTF-8", "nothing was chosen");
    s.clock_override = Some(t0 + 500);
    s.set_hover_language(None);
    s.preview_tick();
    assert_eq!(s.preview_to, "en_US.UTF-8", "back to the chosen language");
    assert_eq!(s.preview_dur_ms, 140);
}

#[test]
fn right_to_left_languages_are_known() {
    assert!(is_rtl("ar_EG.UTF-8") && is_rtl("he_IL.UTF-8") && is_rtl("ur_PK.UTF-8") && !is_rtl("en_US.UTF-8") && !is_rtl("ja_JP.UTF-8"));
}

#[test]
fn the_search_filters_by_native_or_english_name_and_an_empty_result_says_so() {
    let mut s = state();
    s.language_search = "japan".into();
    let f = s.filtered_languages();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].1, "ja_JP.UTF-8");
    s.language_search = "zzzz".into();
    assert!(s.filtered_languages().is_empty());
    assert!(lay(&s).rows.is_empty());
    let _ = frame(&s);
    assert!(interact::dump_json("Welcome", (0.0, 0.0)).contains("No languages found"));
    s.set_language(idx("ja_JP.UTF-8"), 1_000_000);
    s.clock_override = Some(1_001_000);
    let _ = frame(&s);
    assert!(interact::dump_json("Welcome", (0.0, 0.0)).contains(chrome("ja_JP.UTF-8").none), "the empty state is in the chosen language");
}
