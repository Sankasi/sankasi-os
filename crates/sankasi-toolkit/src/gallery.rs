//! BL10031: the Controls Gallery. One page with every shared control in each state (normal, hover, pressed, focused, disabled), in Dark and
//! Light, painted by the same functions the apps use. Opened by `sankasi-settings --controls-gallery` and from Settings > About > Technical
//! details; the the test machine tour captures it as 50-ui-kit-dark and 51-ui-kit-light.
//!
//! A control added to the toolkit needs an entry here: `ENTRIES` names the painters each row shows, and a test reads the toolkit's sources
//! and fails for a public painter that is neither in an entry nor in `NOT_CONTROLS`.
use crate::controls::{self, spec};
use crate::controls_kit as kit;
use crate::interaction::{self, ButtonRole};
use crate::press::Press;
use crate::render::Renderer;
use crate::text::FontCache;
use crate::window::WindowEvent;
use sankasi_ui::theme::Theme;

type Rect = (i32, i32, i32, i32);

/// The states, in column order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Normal,
    Hover,
    Pressed,
    Focused,
    Disabled,
}

pub const LOOKS: [(Look, &str); 5] =
    [(Look::Normal, "Normal"), (Look::Hover, "Hover"), (Look::Pressed, "Pressed"), (Look::Focused, "Focused"), (Look::Disabled, "Disabled")];

/// Which themes the page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Both,
    Dark,
    Light,
}

impl View {
    pub const ALL: [View; 3] = [View::Both, View::Dark, View::Light];
    pub const LABELS: [&'static str; 3] = ["Side by Side", "Dark", "Light"];

    /// `dark`, `light`, anything else: both.
    pub fn parse(s: &str) -> View {
        match s {
            "dark" => View::Dark,
            "light" => View::Light,
            _ => View::Both,
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }
}

/// One cell being painted.
struct Cell<'a> {
    buf: &'a mut Renderer,
    theme: &'a Theme,
    font: &'a mut FontCache,
    look: Look,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Cell<'_> {
    fn focused(&self) -> bool {
        self.look == Look::Focused
    }

    /// A box `w` x `h` at `dx` from the cell's left edge, centred in its height.
    fn at(&self, dx: i32, w: i32, h: i32) -> Rect {
        (self.x + dx, self.y + (self.h - h) / 2, w, h)
    }

    /// Paint one control that covers `r` in the cell's state: the pointer stands on it (and is held down) for Hover and Pressed, so it answers
    /// exactly as it does in an app.
    fn control(&mut self, r: Rect, paint: impl Fn(&mut Renderer, &Theme, &mut FontCache, bool)) {
        let mut press = Press::default();
        if matches!(self.look, Look::Hover | Look::Pressed) {
            press.event(&WindowEvent::PointerMotion { x: (r.0 + r.2 / 2) as f64, y: (r.1 + r.3 / 2) as f64 });
        }
        if self.look == Look::Pressed {
            press.event(&WindowEvent::PointerButton { button: 0x110, pressed: true });
        }
        let before = std::mem::replace(&mut self.buf.press, press);
        paint(self.buf, self.theme, self.font, self.focused());
        self.buf.press = before;
    }

    /// The same, for a control with no disabled painter of its own: Disabled is the shared 40 % veil.
    fn veiled(&mut self, r: Rect, paint: impl Fn(&mut Renderer, &Theme, &mut FontCache, bool)) {
        if self.look == Look::Disabled {
            let (theme, font) = (self.theme, &mut *self.font);
            self.buf.paint_disabled((r.0 - 1, r.1 - 1, r.2 + 2, r.3 + 2), |buf| paint(buf, theme, font, false));
        } else {
            self.control(r, paint);
        }
    }

    fn button(&mut self, role: ButtonRole, label: &str, w: i32, h: i32) {
        let r = self.at(0, w, h);
        let state = interaction::State { focus_visible: self.focused(), disabled: self.look == Look::Disabled, ..Default::default() };
        self.control(r, |buf, theme, font, _| {
            let ink = interaction::draw_button(buf, theme, r, role, state);
            let tw = font.measure(label).round() as i32;
            kit::label(buf, font, r.0 + (r.2 - tw) / 2, r.1, r.3, label, ink);
        });
    }
}

fn baseline(font: &FontCache, y: i32, h: i32) -> i32 {
    y + (h - font.line_height().ceil() as i32) / 2 + font.ascent().round() as i32
}

/// One row of the gallery.
pub struct Entry {
    pub name: &'static str,
    /// The toolkit painters it shows, as `module::function`.
    pub paints: &'static [&'static str],
    h: i32,
    paint: fn(&mut Cell),
}

pub const ENTRIES: &[Entry] = &[
    Entry { name: "Push button", paints: &["interaction::draw_button"], h: ROW, paint: |c| c.button(ButtonRole::Secondary, "Choose\u{2026}", 84, 28) },
    Entry { name: "Default button", paints: &["interaction::draw_button"], h: ROW, paint: |c| c.button(ButtonRole::Primary, "Done", 84, 28) },
    Entry { name: "Destructive button", paints: &[], h: ROW, paint: |c| c.button(ButtonRole::Destructive, "Delete", 84, 28) },
    Entry { name: "Text button", paints: &[], h: ROW, paint: |c| c.button(ButtonRole::Text, "Learn more", 84, 28) },
    Entry { name: "Icon button", paints: &[], h: ROW, paint: |c| c.button(ButtonRole::Icon, "+", 28, 28) },
    Entry { name: "Help button", paints: &[], h: ROW, paint: |c| c.button(ButtonRole::Help, "?", 28, 28) },
    Entry {
        name: "Toggle",
        paints: &["controls::draw_switch", "controls::draw_switch_disabled"],
        h: ROW,
        paint: |c| {
            for (i, on) in [false, true].into_iter().enumerate() {
                let r = c.at(i as i32 * 48, controls::SWITCH_W, controls::SWITCH_H);
                let disabled = c.look == Look::Disabled;
                c.control(r, |buf, theme, _, focused| {
                    if disabled {
                        controls::draw_switch_disabled(buf, theme, r.0, r.1, on);
                    } else {
                        controls::draw_switch(buf, theme, r.0, r.1, if on { 1.0 } else { 0.0 }, focused);
                    }
                });
            }
        },
    },
    Entry {
        name: "Checkbox",
        paints: &["controls::draw_checkbox"],
        h: ROW,
        paint: |c| {
            for (i, on) in [false, true].into_iter().enumerate() {
                let r = c.at(i as i32 * 32 + 2, controls::CHECKBOX, controls::CHECKBOX);
                c.veiled(r, |buf, theme, _, focused| controls::draw_checkbox(buf, theme, r.0, r.1, on, focused));
            }
        },
    },
    Entry {
        name: "Radio button",
        paints: &["controls::draw_radio"],
        h: ROW,
        paint: |c| {
            for (i, on) in [false, true].into_iter().enumerate() {
                let r = c.at(i as i32 * 32 + 2, 14, 14);
                c.veiled(r, |buf, theme, _, focused| controls::draw_radio(buf, theme, r.0, r.1, on, focused));
            }
        },
    },
    Entry {
        name: "Segmented control",
        paints: &["controls::draw_macos_segmented"],
        h: ROW,
        paint: |c| {
            let r = c.at(0, c.w, 24);
            // the pointer is on the second segment: the first is the chosen one
            let over = (r.0 + r.2 / 2, r.1, r.2 / 2, r.3);
            let paint = |buf: &mut Renderer, theme: &Theme, font: &mut FontCache, focused: bool| controls::draw_macos_segmented(buf, theme, font, r.0, r.1, r.2, &["List", "Grid"], 0.0, focused);
            if c.look == Look::Disabled { c.veiled(r, paint) } else { c.control(over, paint) }
        },
    },
    Entry { name: "Slider", paints: &["controls::draw_slider", "controls::draw_slider_disabled"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, spec::slider_track() as i32);
        let disabled = c.look == Look::Disabled;
        c.control(r, |buf, theme, _, focused| if disabled { controls::draw_slider_disabled(buf, theme, r.0, r.1, r.2, 0.6) } else { controls::draw_slider(buf, theme, r.0, r.1, r.2, 0.6, focused); });
    } },
    Entry { name: "Slider with steps", paints: &["controls::draw_slider_mac_ticks"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, spec::slider_mac_track() as i32);
        let thumb = spec::slider_mac_thumb();
        c.veiled((r.0, r.1 - 10, r.2, 28), |buf, theme, _, focused| {
            let track = crate::anim::mix(controls::raised(theme), theme.fg, 0.2);
            let x = controls::draw_slider_mac_ticks(buf, theme, r.0, r.1, r.2, track, 0.5, 5);
            if focused {
                let cy = r.1 as f32 + spec::slider_mac_track() / 2.0;
                crate::focus::draw_focus_ring_themed(buf, x - thumb / 2.0, cy - thumb / 2.0, thumb, thumb, thumb / 2.0, theme);
            }
        });
    } },
    Entry { name: "Media slider", paints: &["controls::draw_slider_media"], h: ROW, paint: |c| {
        // it stands on the dark media panel in both themes
        let (x, y, w, h) = c.at(0, c.w, 30);
        controls::aa_round_rect(c.buf, x as f32, y as f32, w as f32, h as f32, 8.0, [30, 30, 30]);
        let r = (x + 10, c.y + (c.h - spec::slider_track() as i32) / 2, w - 20, spec::slider_track() as i32);
        c.veiled((r.0, y, r.2, h), |buf, theme, _, focused| { controls::draw_slider_media(buf, theme, r.0, r.1, r.2, 0.6, focused); });
    } },
    Entry { name: "Menu slider", paints: &["controls_skia::draw_slider_capsule"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, 28);
        c.veiled(r, |buf, theme, _, focused| {
            on_pixmap(buf, r, |pm, k| crate::controls_skia::draw_slider_capsule(pm, k, theme, 0.0, 0.0, r.2 as f32, 0.6));
            if focused {
                crate::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 14.0, theme);
            }
        });
    } },
    Entry { name: "Text field", paints: &["controls_kit::draw_text_field"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, kit::FIELD_H);
        let value = if c.look == Look::Normal { "" } else { "Sankasi" };
        c.veiled(r, |buf, theme, font, focused| kit::draw_text_field(buf, theme, font, r, value, "Name", focused));
    } },
    Entry { name: "Search field", paints: &["controls_kit::draw_search_field"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, kit::FIELD_H);
        let value = if c.look == Look::Focused { "Wi" } else { "" };
        c.veiled(r, |buf, theme, font, focused| kit::draw_search_field(buf, theme, font, r, value, "Search", focused));
    } },
    // BL10030 (design review 17 Dec "check all components"): the pop-up button is the macOS one - the field's 22 px shape, the value
    // at the left and the up/down chevrons in a 16 px accent square at the right.
    Entry { name: "Pop-up button", paints: &["fields::draw_pop_up_button", "fields::draw_pop_up_square"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, crate::fields::layout::field_h());
        let (disabled, open) = (c.look == Look::Disabled, c.look == Look::Pressed);
        c.control(r, |buf, theme, font, focused| {
            let backdrop = theme.token("window").unwrap_or(theme.bg);
            let ((tx, _ty, tw, _th, base), _square) = crate::fields::draw_pop_up_button(buf, theme, r, open, focused, backdrop);
            let ink = if disabled { controls::disabled_label(theme) } else { crate::fields::text_ink(theme, backdrop) };
            let shown = if font.measure("Auto") <= tw as f32 { "Auto".to_string() } else { String::new() };
            crate::text::draw_text_baseline(buf, font, tx, base, &shown, ink);
        });
    } },
    Entry { name: "Stepper", paints: &["controls_kit::draw_stepper"], h: ROW, paint: |c| {
        let r = c.at(0, kit::STEPPER_W, kit::STEPPER_H);
        let up = interaction::State { focus_visible: c.focused(), ..Default::default() };
        let over = (r.0, r.1, r.2, r.3 / 2);
        let paint = |buf: &mut Renderer, theme: &Theme, _: &mut FontCache, _: bool| kit::draw_stepper(buf, theme, r.0, r.1, up, interaction::State::default());
        if c.look == Look::Disabled { c.veiled(r, paint) } else { c.control(over, paint) }
    } },
    Entry { name: "Progress bar", paints: &["controls_kit::draw_progress_bar"], h: ROW, paint: |c| {
        // not interactive: the states show five values instead
        let r = c.at(0, c.w, kit::PROGRESS_H);
        let value = LOOKS.iter().position(|(l, _)| *l == c.look).unwrap_or(0) as f32 * 0.25;
        kit::draw_progress_bar(c.buf, c.theme, r.0, r.1, r.2, value);
    } },
    Entry { name: "Spinner", paints: &["controls_kit::draw_spinner", "controls::draw_arc_spinner", "controls::draw_progress_arc"], h: ROW, paint: |c| {
        let step = LOOKS.iter().position(|(l, _)| *l == c.look).unwrap_or(0);
        let r = c.at(0, kit::SPINNER, kit::SPINNER);
        kit::draw_spinner(c.buf, c.theme, r.0, r.1, step as f32 / 5.0);
        let (cy, ink) = ((r.1 + kit::SPINNER / 2) as f32, c.theme.token("text_secondary").unwrap_or(c.theme.mut_));
        controls::draw_arc_spinner(c.buf, (r.0 + 40) as f32, cy, 6.0, ink, step as f32 * 72.0);
        controls::draw_progress_arc(c.buf, (r.0 + 72) as f32, cy, 7.0, 0.2 + 0.2 * step as f64, 2.0, c.theme.token("accent").unwrap_or(c.theme.accent));
    } },
    Entry { name: "List row", paints: &["controls_kit::draw_disclosure_row"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, kit::LIST_ROW_H);
        let open = c.look == Look::Focused;
        c.veiled(r, |buf, theme, font, focused| kit::draw_disclosure_row(buf, theme, font, r, "Details", "", open, false, focused));
    } },
    Entry { name: "Selected row", paints: &["controls_kit::draw_disclosure_row"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, kit::LIST_ROW_H);
        c.veiled(r, |buf, theme, font, focused| kit::draw_disclosure_row(buf, theme, font, r, "Details", "", false, true, focused));
    } },
    Entry { name: "Sidebar selection", paints: &["controls::draw_sidebar_selected_capsule"], h: ROW, paint: |c| {
        let r = c.at(0, c.w, kit::LIST_ROW_H);
        c.veiled(r, |buf, theme, font, _| {
            controls::draw_sidebar_selected_capsule(buf, theme, r.0, r.1, r.2, r.3);
            kit::label(buf, font, r.0 + 12, r.1, r.3, "Display", controls::selected_row_solid_fg(theme));
        });
    } },
    Entry { name: "Section and group", paints: &["controls_kit::draw_section_header", "controls_kit::draw_group_box"], h: 76, paint: |c| {
        let r = (c.x, c.y + 6, c.w, 64);
        c.veiled(r, |buf, theme, font, _| {
            let used = kit::draw_section_header(buf, theme, r.0 + 2, r.1, r.2 - 4, "General") + 4;
            kit::draw_group_box(buf, theme, r.0, r.1 + used, r.2, r.3 - used);
            kit::label(buf, font, r.0 + 12, r.1 + used, r.3 - used, "Name", theme.fg);
        });
    } },
    Entry { name: "Link", paints: &["link::draw_link"], h: ROW, paint: |c| {
        use crate::link::{draw_link, LinkState};
        let (w, lh) = (c.font.measure("Show more").ceil() as i32, c.font.line_height().ceil() as i32);
        let r = c.at(0, w, lh);
        let state = if c.focused() { LinkState::Focus } else { LinkState::Rest };
        c.veiled(r, |buf, theme, font, _| {
            let base = baseline(font, r.1, r.3);
            draw_link(buf, theme, font, r.0, base, "Show more", sankasi_ui::theme::TextSurface::Opaque, state);
        });
    } },
    Entry { name: "Scrollbar", paints: &["controls::draw_solid_scrollbar"], h: 50, paint: |c| {
        // not interactive: the states show five positions instead
        let step = LOOKS.iter().position(|(l, _)| *l == c.look).unwrap_or(0) as i32;
        let (x, y) = (c.x + 8, c.y + 5);
        controls::draw_solid_scrollbar(c.buf, c.theme, x, y, 40, 16, y + step * 6, 2);
    } },
    Entry { name: "Keycap", paints: &["controls::draw_keycap"], h: ROW, paint: |c| {
        let w = controls::keycap_width(c.font, "Ctrl");
        let r = c.at(0, w, spec::keycap_height() as i32);
        c.veiled(r, |buf, theme, font, _| controls::draw_keycap(buf, theme, font, r.0, r.1, r.2, "Ctrl"));
    } },
];

/// Public painters without a row of their own, each with the reason: a part another painter draws, the same control at another size or on another
/// surface, or a painter of the old looks. A new control does not belong here: give it an entry.
pub const NOT_CONTROLS: &[(&str, &[&str])] = &[
    ("a part of the controls above", &[
        "controls::draw_field_body", "controls::draw_field_focus_ring", "controls::draw_text_caret", "controls::draw_slider_ticks", "controls::draw_popup_value",
        "controls::draw_popup_capsule", "controls::draw_popup_capsule_skia", "controls::draw_popup_text", "controls::draw_selection_bar", "controls::draw_hover_row",
        "controls::draw_focus_ring_for", "controls::draw_tile_focus_ring", "controls::draw_disabled_veil", "controls::draw_disabled_face", "controls::draw_glass_rim",
        "controls_skia::draw_disabled_veil",
    ]),
    ("the same control through another name, size or corner", &[
        "interaction::draw_primary_button", "controls::draw_button_kind", "controls::draw_dropdown", "controls::draw_dropdown_disabled", "controls::draw_popup_row",
        "controls::draw_segmented", "controls::draw_segmented_h", "controls::draw_segmented_pill", "controls::draw_segmented_pill_h", "controls::draw_slider_mac",
    ]),
    ("the selected row on one surface (a card, a tile, glass)", &[
        "controls::draw_selected_row", "controls::draw_selected_row_in_card", "controls::draw_selected_row_surface_in_card", "controls::draw_selected_tile_frame",
        "controls::draw_selected_row_solid", "controls::draw_selected_row_surface", "controls::draw_selected_row_solid_with_radius", "controls::draw_selection_tint",
        "controls::draw_acrylic_selection",
    ]),
    ("the shell's pixmap copy of a control above", &[
        "controls_skia::draw_switch", "controls_skia::draw_switch_disabled", "controls_skia::draw_slider", "controls_skia::draw_slider_disabled",
        "controls_skia::draw_selected_row", "controls_skia::draw_selected_row_solid", "controls_skia::draw_selected_row_surface", "controls_skia::draw_selected_row_colors",
        "controls_skia::draw_selected_row_solid_with_radius", "controls_skia::draw_selected_row_colors_with_radius", "controls_skia::draw_hover_row",
        "controls_skia::draw_hover_row_with_radius",
    ]),
    ("an older look that interaction::draw_button and the fields above replace (BL10028, BL10030)", &[
        "controls::draw_dropdown_sized", "controls::draw_dropdown_disabled_sized",
        "controls::draw_button_body", "controls::draw_button_hover", "controls::draw_button_disabled", "controls::draw_button_primary", "controls::draw_field_frame",
        "controls::draw_field_capsule", "controls::draw_glass_button_body", "controls::draw_glass_field_capsule", "controls::draw_glass_tab",
        "controls::draw_bl5458_primary_capsule", "controls::draw_bl5458_secondary_capsule", "controls::draw_glass_scrollbar", "widgets::Button", "widgets::InputField",
        "widgets::Card", "widgets::ScrollList",
    ]),
    ("a map marker", &["widgets::PinMarker"]),
];

const ROW: i32 = 38;
const PAD: i32 = 16;
const HEADER_H: i32 = 52;
const COLUMN_HEAD_H: i32 = 30;
const NAME_W: i32 = 120;
/// The narrowest a control's column is: two blocks of five fit the 1280 px wide screens of the test machine and PC5.
const CELL_MIN: i32 = 97;
/// The narrowest block: the control's name and a column for each state. Two blocks stand side by side from twice this on.
const BLOCK_MIN: i32 = 2 * PAD + NAME_W + LOOKS.len() as i32 * CELL_MIN;

/// Draw on a pixmap holding what `buf` shows under `r`, and put the result back.
fn on_pixmap(buf: &mut Renderer, r: Rect, paint: impl FnOnce(&mut tiny_skia::Pixmap, f32)) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(r.0), buf.px(r.1));
    let (w, h) = ((buf.px(r.0 + r.2) - x0).max(1), (buf.px(r.1 + r.3) - y0).max(1));
    let Some(mut pm) = tiny_skia::Pixmap::new(w as u32, h as u32) else { return };
    let inside = |x: i32, y: i32| x0 + x >= 0 && y0 + y >= 0 && x0 + x < bw as i32 && y0 + y < bh as i32;
    let index = |x: i32, y: i32| ((y0 + y) as u32 * bw + (x0 + x) as u32) as usize;
    let at = |x: i32, y: i32| (y * w + x) as usize * 4;
    for y in 0..h {
        for x in 0..w {
            let c = if inside(x, y) { crate::render::unpack(buf.pixels()[index(x, y)]) } else { [0; 3] };
            pm.data_mut()[at(x, y)..at(x, y) + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    paint(&mut pm, k);
    for y in 0..h {
        for x in 0..w {
            if inside(x, y) {
                let p = &pm.data()[at(x, y)..at(x, y) + 3];
                buf.pixels_mut()[index(x, y)] = crate::render::pack([p[0], p[1], p[2]]);
            }
        }
    }
}

/// The gallery's two themes, with the session's accent. Reduce motion is on, so a held hover shows at once.
pub struct Gallery {
    pub dark: Theme,
    pub light: Theme,
    pub view: View,
    pub scroll: i32,
    font: FontCache,
    strong: FontCache,
    small: FontCache,
}

/// A block of rows: which theme, where (`y` from the top of the page), and which entries.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub dark: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub entries: std::ops::Range<usize>,
}

impl Gallery {
    pub fn new(view: View) -> Self {
        let mut g = Self { dark: Theme::dark(), light: Theme::light(), view, scroll: 0, font: FontCache::new(13.0), strong: FontCache::with_weight(17.0, 600), small: FontCache::new(11.0) };
        g.dark.reduce_motion = true;
        g.light.reduce_motion = true;
        g
    }

    /// The blocks of a page `w` wide, and the page's height (without the fixed header). Side by side when there is room for two; in a
    /// narrower window the light theme follows under the dark one, and one theme is a single column.
    pub fn layout(&self, w: i32) -> (Vec<Block>, i32) {
        let n = ENTRIES.len();
        let height = |r: std::ops::Range<usize>| COLUMN_HEAD_H + ENTRIES[r].iter().map(|e| e.h).sum::<i32>() + PAD;
        let two = w >= 2 * BLOCK_MIN;
        let mut cut = 0;
        while height(0..cut) < height(0..n) / 2 {
            cut += 1;
        }
        let parts = match self.view {
            View::Both => vec![(true, 0..n), (false, 0..n)],
            v if two => vec![(v == View::Dark, 0..cut), (v == View::Dark, cut..n)],
            v => vec![(v == View::Dark, 0..n)],
        };
        let (mut blocks, mut page): (Vec<Block>, i32) = (Vec::new(), 0);
        for (i, (dark, entries)) in parts.into_iter().enumerate() {
            let h = height(entries.clone());
            let (x, y, w) = if two { (i as i32 * w / 2, 0, w / 2) } else { (0, page, w) };
            page = page.max(y + h);
            blocks.push(Block { dark, x, y, w, entries });
        }
        (blocks, page)
    }

    pub fn scroll_by(&mut self, dy: i32, w: i32, h: i32) {
        let max = (self.layout(w).1 - (h - HEADER_H)).max(0);
        self.scroll = (self.scroll + dy).clamp(0, max);
    }

    fn view_rect(w: i32) -> Rect {
        let vw = 270.min(w - 2 * PAD);
        (w - PAD - vw, (HEADER_H - 24) / 2, vw, 24)
    }

    /// A press at (x, y) in a window `w` wide: true when it chose another view.
    pub fn press(&mut self, x: f64, y: f64, w: i32) -> bool {
        let r = Self::view_rect(w);
        let (px, py) = (x as i32 - r.0, y as i32 - r.1);
        if px < 0 || py < 0 || px >= r.2 || py >= r.3 {
            return false;
        }
        let v = View::ALL[(px * 3 / r.2).clamp(0, 2) as usize];
        let changed = v != self.view;
        (self.view, self.scroll) = (v, if changed { 0 } else { self.scroll });
        changed
    }

    /// Paint the page over the whole of `buf`.
    pub fn paint(&mut self, buf: &mut Renderer, w: i32, h: i32) {
        let (blocks, _) = self.layout(w);
        for b in &blocks {
            let theme = if b.dark { &self.dark } else { &self.light };
            let top = (b.y + if b.y > 0 { HEADER_H - self.scroll } else { 0 }).clamp(0, h);
            buf.fill_rect(b.x, top, (w - b.x) as u32, (h - top) as u32, theme.bg);
        }
        for b in &blocks {
            let theme = if b.dark { &self.dark } else { &self.light };
            let quiet = theme.token("text_secondary").unwrap_or(theme.mut_);
            let cell_w = (b.w - 2 * PAD - NAME_W) / LOOKS.len() as i32;
            let mut y = HEADER_H - self.scroll + b.y;
            for (i, (_, name)) in LOOKS.iter().enumerate() {
                kit::label(buf, &mut self.small, b.x + PAD + NAME_W + i as i32 * cell_w, y, COLUMN_HEAD_H, name, quiet);
            }
            y += COLUMN_HEAD_H;
            for e in &ENTRIES[b.entries.clone()] {
                if y + e.h > HEADER_H && y < h {
                    buf.fill_rect(b.x + PAD, y, (b.w - 2 * PAD) as u32, 1, theme.token("border").unwrap_or(theme.line));
                    kit::label(buf, &mut self.font, b.x + PAD, y, e.h, e.name, theme.fg);
                    for (i, (look, _)) in LOOKS.iter().enumerate() {
                        let x = b.x + PAD + NAME_W + i as i32 * cell_w;
                        (e.paint)(&mut Cell { buf: &mut *buf, theme, font: &mut self.font, look: *look, x, y, w: (cell_w - 14).min(150), h: e.h });
                    }
                }
                y += e.h;
            }
        }
        // the header stands over the scrolled rows
        let head = if self.view == View::Light { &self.light } else { &self.dark };
        buf.fill_rect(0, 0, w as u32, HEADER_H as u32, head.bg);
        buf.fill_rect(0, HEADER_H - 1, w as u32, 1, head.token("border").unwrap_or(head.line));
        kit::label(buf, &mut self.strong, PAD, 0, HEADER_H, "Controls Gallery", head.fg);
        let r = Self::view_rect(w);
        controls::draw_macos_segmented(buf, head, &mut self.font, r.0, r.1, r.2, &View::LABELS, self.view.index() as f32, false);
    }
}

/// The gallery in its own window, until it is closed (Escape, or the window's close button).
pub fn run(view: View, app_id: &str, accent: [u8; 3]) -> Result<(), Box<dyn std::error::Error>> {
    let mut g = Gallery::new(view);
    g.dark.set_accent(accent);
    g.light.set_accent(accent);
    let mut window = crate::window::Window::new(crate::window::WindowConfig { title: "Controls Gallery".into(), width: 1440, height: 900, app_id: app_id.into() })?;
    window.request_maximized(true); // every row and both themes in one look (and in one tour capture)
    window.wait_for_configure(std::time::Duration::from_millis(500));
    let (mut w, mut h) = window.size();
    let mut buf = Renderer::new_scaled_f(w, h, window.scale_f());
    let mut at = (0.0f64, 0.0f64);
    let mut redraw = true;
    while !window.is_closed() {
        if redraw {
            (w, h) = window.size();
            buf.rescale_f(w, h, window.scale_f());
            g.scroll_by(0, w as i32, h as i32);
            g.paint(&mut buf, w as i32, h as i32);
            window.present(buf.pixels());
            redraw = false;
        }
        for e in window.wait_events() {
            match e {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => redraw = true,
                WindowEvent::Closed => return Ok(()),
                WindowEvent::PointerMotion { x, y } => at = (x, y),
                WindowEvent::PointerButton { button: 0x110, pressed: true } => redraw |= g.press(at.0, at.1, w as i32),
                WindowEvent::Scroll { dy, .. } => {
                    g.scroll_by(dy.round() as i32, w as i32, h as i32);
                    redraw = true;
                }
                WindowEvent::Key { keycode, pressed: true, .. } => {
                    let page = h as i32 - HEADER_H - ROW;
                    let dy = match keycode {
                        1 => return Ok(()), // Escape
                        103 => -ROW,
                        108 => ROW,
                        104 => -page,
                        109 => page,
                        102 => i32::MIN / 2, // Home
                        107 => i32::MAX / 2, // End
                        _ => 0,
                    };
                    g.scroll_by(dy, w as i32, h as i32);
                    redraw = true;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "gallery_tests.rs"]
mod tests;
