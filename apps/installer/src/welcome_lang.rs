//! BL3510 (docs/design/installer-language-keyboard-passphrase.md section 1): the language step: a search field and the language list (native name
//! over English name, 48 px rows) on the left, the live preview of the hovered or chosen language on the right, a 1 px divider between. The
//! preview and the step's own words cross-fade over `base` (220 ms) when the language is chosen and over `fast` (140 ms) when it is hovered;
//! Arabic, Urdu and Hebrew mirror the preview. Only this step's own strings are translated (the table below): the other steps still speak English.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::interact::{self, Hit, LANGUAGES, LANG_CHANGE_TRANSITION_MS};
use crate::look;
use crate::state::InstallerState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// look-and-feel section 9 `fast`: a hovered language's preview.
pub const HOVER_TRANSITION_MS: u64 = 140;
pub const LIST_W: i32 = 320;
pub const ROW_H: i32 = 48;
pub const SEARCH_H: i32 = 36;
pub const MAX_ROWS: usize = 10;

/// The English name under the native one.
pub fn english_name(locale: &str) -> &'static str {
    match locale {
        "en_US.UTF-8" => "English (United States)",
        "en_GB.UTF-8" => "English (United Kingdom)",
        "de_DE.UTF-8" => "German",
        "es_ES.UTF-8" => "Spanish",
        "fr_FR.UTF-8" => "French",
        "pt_BR.UTF-8" => "Portuguese (Brazil)",
        "it_IT.UTF-8" => "Italian",
        "nl_NL.UTF-8" => "Dutch",
        "pl_PL.UTF-8" => "Polish",
        "ru_RU.UTF-8" => "Russian",
        "ja_JP.UTF-8" => "Japanese",
        "zh_CN.UTF-8" => "Chinese (Simplified)",
        "ko_KR.UTF-8" => "Korean",
        "ar_EG.UTF-8" => "Arabic",
        _ => "",
    }
}

/// Right-to-left languages: the preview pane mirrors for these.
pub fn is_rtl(locale: &str) -> bool {
    let lang = locale.split(['_', '.']).next().unwrap_or("");
    matches!(lang, "ar" | "he" | "ur" | "fa")
}

/// This step's own words in a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chrome {
    pub title: &'static str,
    pub search: &'static str,
    pub preview: &'static str,
    pub none: &'static str,
    pub next: &'static str,
}

pub fn chrome(locale: &str) -> Chrome {
    let c = |title, search, preview, none, next| Chrome { title, search, preview, none, next };
    match locale.split('_').next().unwrap_or("") {
        "de" => c("Willkommen bei Sankasi OS", "Sprachen suchen\u{2026}", "Vorschau", "Keine Sprachen gefunden", "Weiter"),
        "es" => c("Bienvenido a Sankasi OS", "Buscar idiomas\u{2026}", "Vista previa", "No se encontraron idiomas", "Siguiente"),
        "fr" => c("Bienvenue sur Sankasi OS", "Rechercher des langues\u{2026}", "Aper\u{e7}u", "Aucune langue trouv\u{e9}e", "Suivant"),
        "pt" => c("Bem-vindo ao Sankasi OS", "Pesquisar idiomas\u{2026}", "Pr\u{e9}-visualiza\u{e7}\u{e3}o", "Nenhum idioma encontrado", "Avan\u{e7}ar"),
        "it" => c("Benvenuto su Sankasi OS", "Cerca lingue\u{2026}", "Anteprima", "Nessuna lingua trovata", "Avanti"),
        "nl" => c("Welkom bij Sankasi OS", "Talen zoeken\u{2026}", "Voorbeeld", "Geen talen gevonden", "Volgende"),
        "pl" => c("Witamy w Sankasi OS", "Szukaj j\u{119}zyk\u{f3}w\u{2026}", "Podgl\u{105}d", "Nie znaleziono j\u{119}zyk\u{f3}w", "Dalej"),
        "ru" => c("\u{414}\u{43e}\u{431}\u{440}\u{43e} \u{43f}\u{43e}\u{436}\u{430}\u{43b}\u{43e}\u{432}\u{430}\u{442}\u{44c} \u{432} Sankasi OS", "\u{41f}\u{43e}\u{438}\u{441}\u{43a} \u{44f}\u{437}\u{44b}\u{43a}\u{43e}\u{432}\u{2026}", "\u{41f}\u{440}\u{435}\u{434}\u{43f}\u{440}\u{43e}\u{441}\u{43c}\u{43e}\u{442}\u{440}", "\u{42f}\u{437}\u{44b}\u{43a}\u{438} \u{43d}\u{435} \u{43d}\u{430}\u{439}\u{434}\u{435}\u{43d}\u{44b}", "\u{414}\u{430}\u{43b}\u{435}\u{435}"),
        "ja" => c("Sankasi OS\u{3078}\u{3088}\u{3046}\u{3053}\u{305d}", "\u{8a00}\u{8a9e}\u{3092}\u{691c}\u{7d22}\u{2026}", "\u{30d7}\u{30ec}\u{30d3}\u{30e5}\u{30fc}", "\u{8a00}\u{8a9e}\u{304c}\u{898b}\u{3064}\u{304b}\u{308a}\u{307e}\u{305b}\u{3093}", "\u{6b21}\u{3078}"),
        "zh" => c("\u{6b22}\u{8fce}\u{4f7f}\u{7528} Sankasi OS", "\u{641c}\u{7d22}\u{8bed}\u{8a00}\u{2026}", "\u{9884}\u{89c8}", "\u{672a}\u{627e}\u{5230}\u{8bed}\u{8a00}", "\u{4e0b}\u{4e00}\u{6b65}"),
        "ko" => c("Sankasi OS\u{c5d0} \u{c624}\u{c2e0} \u{ac83}\u{c744} \u{d658}\u{c601}\u{d569}\u{b2c8}\u{b2e4}", "\u{c5b8}\u{c5b4} \u{ac80}\u{c0c9}\u{2026}", "\u{bbf8}\u{b9ac}\u{bcf4}\u{ae30}", "\u{c5b8}\u{c5b4}\u{b97c} \u{cc3e}\u{c744} \u{c218} \u{c5c6}\u{c2b5}\u{b2c8}\u{b2e4}", "\u{b2e4}\u{c74c}"),
        "ar" => c("\u{645}\u{631}\u{62d}\u{628}\u{627}\u{64b} \u{628}\u{643} \u{641}\u{64a} Sankasi OS", "\u{627}\u{628}\u{62d}\u{62b} \u{639}\u{646} \u{627}\u{644}\u{644}\u{63a}\u{627}\u{62a}\u{2026}", "\u{645}\u{639}\u{627}\u{64a}\u{646}\u{629}", "\u{644}\u{645} \u{64a}\u{62a}\u{645} \u{627}\u{644}\u{639}\u{62b}\u{648}\u{631} \u{639}\u{644}\u{649} \u{644}\u{63a}\u{627}\u{62a}", "\u{627}\u{644}\u{62a}\u{627}\u{644}\u{64a}"),
        _ => c("Welcome to Sankasi OS", "Search languages\u{2026}", "Preview", "No languages found", "Next"),
    }
}

impl InstallerState {
    /// The clock of the language step's transitions (ms): a test sets `clock_override`.
    pub fn now_ms(&self) -> u64 {
        self.clock_override.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
    }

    /// The pointer is over language `i` (or none): the preview follows it after `fast`.
    pub fn set_hover_language(&mut self, i: Option<usize>) {
        if self.hover_language != i {
            self.hover_language = i;
            self.hover_since_ms = self.now_ms();
        }
    }

    /// The locale the preview shows: the hovered language, else the chosen one.
    pub fn preview_target(&self) -> String {
        self.hover_language.and_then(|i| LANGUAGES.get(i)).map(|l| l.0.to_string()).unwrap_or_else(|| self.locale.clone())
    }

    /// Advance the preview's cross-fade: a new target starts one over `fast` (it came from a hover) or `base` (the language was chosen).
    pub fn preview_tick(&mut self) {
        let target = self.preview_target();
        if target != self.preview_to {
            let now = self.now_ms();
            self.preview_from = std::mem::replace(&mut self.preview_to, target);
            self.preview_since_ms = now;
            // the most recent cause decides: a hover (or the pointer leaving a row) fades over fast, a choice over base
            self.preview_dur_ms = if self.hover_since_ms > self.lang_changed_ms { HOVER_TRANSITION_MS } else { LANG_CHANGE_TRANSITION_MS };
        }
    }

    /// 0 to 1: how far the preview's new text has come.
    pub fn preview_alpha(&self) -> f32 {
        if self.preview_dur_ms == 0 {
            return 1.0;
        }
        (self.now_ms().saturating_sub(self.preview_since_ms) as f32 / self.preview_dur_ms as f32).clamp(0.0, 1.0)
    }

    /// 0 to 1: how far the step's own words have changed to the chosen language (base, 220 ms).
    pub fn relabel_alpha(&self) -> f32 {
        if self.lang_changed_ms == 0 {
            return 1.0;
        }
        (self.now_ms().saturating_sub(self.lang_changed_ms) as f32 / LANG_CHANGE_TRANSITION_MS as f32).clamp(0.0, 1.0)
    }

    /// Whether the language step is still fading (the loop redraws each frame while true).
    pub fn language_animating(&self) -> bool {
        self.step == crate::state::Step::Welcome && (self.preview_alpha() < 1.0 || self.relabel_alpha() < 1.0)
    }

    /// Keep the chosen row in the 10 visible ones.
    pub fn language_scroll_to_selection(&mut self, rows: usize) {
        let filtered = self.filtered_languages();
        let Some(pos) = filtered.iter().position(|l| l.1 == self.locale) else { return };
        let visible = MAX_ROWS.min(rows.max(1));
        if pos < self.language_scroll {
            self.language_scroll = pos;
        } else if pos >= self.language_scroll + visible {
            self.language_scroll = pos + 1 - visible;
        }
    }
}

/// Where the language step's parts sit (logical px).
#[derive(Clone, Debug)]
pub struct LangLayout {
    pub search: (i32, i32, u32, u32),
    pub rows: Vec<(i32, i32, u32, u32, usize)>,
    pub divider: (i32, i32, i32),
    pub preview: (i32, i32, u32, u32),
}

/// 1.1: two columns in the 736 x 552 usable area: the list 320 px, a 1 px divider, the preview the rest.
pub fn lang_layout(x: i32, y: i32, w: i32, h: i32, state: &InstallerState) -> LangLayout {
    // BL4330 (design-pc4-simple 2.2): the language list is one column, the width of the 480 px column; there is no preview pane any more
    let uw = w.min(480);
    let list_w = uw;
    let cx = x + (w - uw) / 2;
    let search = (cx, y, list_w as u32, SEARCH_H as u32);
    let list_top = y + SEARCH_H + 12;
    let filtered = state.filtered_languages();
    let fit = (((h - SEARCH_H - 12) / ROW_H).max(1) as usize).min(MAX_ROWS);
    let start = state.language_scroll.min(filtered.len().saturating_sub(fit));
    let rows = filtered.iter().skip(start).take(fit).enumerate().map(|(i, l)| (cx + 8, list_top + i as i32 * ROW_H, (list_w - 16) as u32, ROW_H as u32, l.0)).collect();
    LangLayout { search, rows, divider: (cx + list_w, y, 0), preview: (0, 0, 0, 0) }
}

fn text_at(buf: &mut Renderer, font: &mut FontCache, x: i32, top: i32, s: &str, c: [u8; 3]) {
    draw_text_baseline(buf, font, x, top + font.ascent().round() as i32, s, c);
}

pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let l = lang_layout(x, y, w, h, state);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let divider = theme.token("divider").unwrap_or(border);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let muted = theme.token("text_muted").unwrap_or(secondary);
    let reduce = theme.reduce_motion;
    let ra = if reduce { 1.0 } else { state.relabel_alpha() };
    let pa = if reduce { 1.0 } else { state.preview_alpha() };
    let words_now = chrome(&state.locale);
    let words_prev = chrome(&state.lang_prev_locale);
    // the search field: pill, 1 px border, leading glyph, the placeholder fading between the two languages
    let (sx, sy, sw, sh) = l.search;
    look::blend_rounded(buf, sx, sy, sw, sh, 18, border, 1.0);
    look::blend_rounded(buf, sx + 1, sy + 1, sw - 2, sh - 2, 17, surface, 1.0);
    look::blend_rounded(buf, sx + 8 + 5, sy + 11, 10, 10, 5, muted, 1.0);
    look::blend_rounded(buf, sx + 8 + 7, sy + 13, 6, 6, 3, surface, 1.0);
    look::blend_rounded(buf, sx + 8 + 13, sy + 20, 6, 2, 1, muted, 1.0);
    if state.language_search.is_empty() {
        if ra < 1.0 && words_prev.search != words_now.search {
            text_at(buf, font, sx + 8 + 18 + 8, sy + 9, words_prev.search, look::mix_rgb(surface, muted, 1.0 - ra));
        }
        text_at(buf, font, sx + 8 + 18 + 8, sy + 9, words_now.search, look::mix_rgb(surface, muted, ra.max(if words_prev.search == words_now.search { 1.0 } else { 0.0 })));
        interact::record_label(words_now.search);
    } else {
        text_at(buf, font, sx + 8 + 18 + 8, sy + 9, &state.language_search, primary);
    }
    if state.content_focused(0) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, sx as f32, sy as f32, sw as f32, sh as f32, 18.0, theme);
    }
    interact::add_hit((sx, sy, sw, sh), Hit::Focus(0));
    // the rows: native name over English name, a divider under each but the last
    let hover_c = theme.token("hover").unwrap_or(border);
    let selected_c = theme.token("selected").unwrap_or(border);
    for (i, &(rx, ry, rw, rh, idx)) in l.rows.iter().enumerate() {
        let (loc, native, _, _) = LANGUAGES[idx];
        let on = state.locale == loc;
        let hov = state.hover_language == Some(idx);
        if on {
            look::blend_rounded(buf, rx, ry, rw, rh, 0, selected_c, 1.0);
            look::blend_rounded(buf, rx - 8, ry, 2, rh, 0, theme.accent, 1.0);
        } else if hov {
            look::blend_rounded(buf, rx, ry, rw, rh, 10, hover_c, 1.0);
        }
        look::with_fonts(|f| {
            let b1 = ry + 18 - f.headline.line_height().round() as i32 / 2 + f.headline.ascent().round() as i32 + 3;
            draw_text_baseline(buf, &mut f.headline, rx + 12, b1, native, primary);
            let b2 = ry + 36 - f.caption.line_height().round() as i32 / 2 + f.caption.ascent().round() as i32 + 1;
            draw_text_baseline(buf, &mut f.caption, rx + 12, b2, english_name(loc), secondary);
        });
        interact::record_label(native);
        if i + 1 < l.rows.len() {
            look::blend_rounded(buf, rx, ry + rh as i32 - 1, rw, 1, 0, divider, 1.0);
        }
        interact::add_hit((rx, ry, rw, rh), Hit::Language(idx));
    }
    // BL4330: no divider and no preview pane: the list is the whole screen. (The chosen language still relabels the title and the buttons.)
    if state.filtered_languages().is_empty() {
        let tw = font.measure(words_now.none) as i32;
        text_at(buf, font, l.search.0 + (l.search.2 as i32 - tw) / 2, l.search.1 + 60, words_now.none, muted);
        interact::record_label(words_now.none);
    }
    let _ = (pa, divider);
    if true {
        return;
    }
    // the preview pane (retired)
    let (px, py, pw, ph) = l.preview;
    look::blend_rounded(buf, px, py, pw, ph, 14, border, 1.0);
    look::blend_rounded(buf, px + 1, py + 1, pw - 2, ph - 2, 13, surface, 1.0);
    if state.filtered_languages().is_empty() {
        let tw = font.measure(words_now.none) as i32;
        text_at(buf, font, px + (pw as i32 - tw) / 2, py + (ph as i32 - 18) / 2, words_now.none, muted);
        interact::record_label(words_now.none);
        return;
    }
    // "Preview" label, sentence case, muted (BL4329: no capitals)
    let label = if ra < 0.5 && words_prev.preview != words_now.preview { words_prev.preview } else { words_now.preview };
    let up = label.to_string();
    let rtl_now = is_rtl(&state.preview_to);
    look::with_fonts(|f| {
        let tw = f.caption.measure(&up) as i32;
        let lx = if rtl_now { px + pw as i32 - 20 - tw } else { px + 20 };
        let b = py + 20 + f.caption.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.caption, lx, b, &up, muted);
    });
    interact::record_label(&format!("Preview: {label}"));
    // the greeting: the old one fading out and the new one in, mirrored for a right-to-left language
    let greet = |loc: &str| LANGUAGES.iter().find(|g| g.0 == loc).map(|g| g.3).unwrap_or("");
    let draw_greeting = |buf: &mut Renderer, loc: &str, a: f32| {
        if a <= 0.0 {
            return;
        }
        let text = greet(loc);
        let c = look::mix_rgb(surface, primary, a);
        look::with_fonts(|f| {
            let lines = look::wrap_text(&f.title, text, pw as f32 - 40.0);
            for (i, line) in lines.iter().take(4).enumerate() {
                let tw = f.title.measure(line) as i32;
                let lx = if is_rtl(loc) { px + pw as i32 - 20 - tw } else { px + 20 };
                let b = py + 20 + 14 + 12 + i as i32 * 24 + f.title.ascent().round() as i32;
                draw_text_baseline(buf, &mut f.title, lx, b, line, c);
            }
        });
    };
    if pa < 1.0 && !state.preview_from.is_empty() {
        draw_greeting(buf, &state.preview_from, 1.0 - pa);
    }
    draw_greeting(buf, &state.preview_to, pa);
    interact::record_label(&format!("Greeting: {}", greet(&state.preview_to)));
}
