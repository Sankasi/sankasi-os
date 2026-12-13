//! BL9022 (defect/settings-visual-top3): the Settings window as the glass pass presents it, loop 64 captures 2x-settings* (20-settings-display ..
//! 28-settings-about). Three visible defects, each measured on the shipped `glass_frame` (the black and white passes of a real window).
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The renderers a window keeps between frames (the shipped loop reuses them, which is what leaked state across frames).
struct Window {
    black: Renderer,
    white: Renderer,
    scratch: Renderer,
    theme: Theme,
    w: u32,
    s: f32,
}

impl Window {
    fn new(w: u32, h: u32, s: f32, dark: bool) -> Self {
        Window { black: Renderer::new_scaled_f(w, h, s), white: Renderer::new_scaled_f(w, h, s), scratch: Renderer::new(1, 1), theme: if dark { Theme::dark() } else { Theme::light() }, w, s }
    }
    /// One presented frame of pane `panel` (premultiplied ARGB, physical pixels).
    fn frame(&mut self, panel: usize) -> Vec<u32> {
        let mut state = crate::SettingsState::new();
        state.set_active_panel(panel);
        crate::layout::set_unified(true);
        let f = crate::glass_frame(&mut self.black, &mut self.white, &mut self.scratch, &self.theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, None, std::time::Instant::now(), None);
        crate::layout::set_unified(false);
        f
    }
    fn px(&self, v: i32) -> u32 { (v as f32 * self.s).round() as u32 }
    fn alpha(&self, f: &[u32], x: i32, y: i32) -> i32 { (f[(self.px(y) * self.black.size_px().0 + self.px(x)) as usize] >> 24) as i32 }
}

fn pane(f: fn(&crate::panels::Panel) -> bool) -> usize { crate::tests::pane_index(f) }

const LOOKS: [(u32, u32, f32); 3] = [(900, 508, 2.0), (1280, 800, 1.0), (1920, 1080, 1.0)];

/// 1. The lower sidebar band. A footer pane sets the renderer's clip ceiling while it draws and nothing cleared it, so the next frame (and the white
/// pass of every glass frame) painted the sidebar tint, its last rows and the content plane only down to the footer clearance: the bottom 52 px of the
/// window lost its frost and the sidebar's last rows were cut ("lower sidebar band", every pane in loop 64). On the second frame of a reused renderer the
/// sidebar and the content plane are as heavy at the bottom of the window as in the middle, and the last sidebar row's label is drawn.
#[test]
fn bl9022_the_sidebar_and_content_plane_keep_their_frost_to_the_bottom_on_every_frame() {
    for (w, h, s) in LOOKS {
        for dark in [true, false] {
            for (name, p) in [("power", pane(|p| matches!(p, crate::panels::Panel::Power))), ("appearance", pane(|p| matches!(p, crate::panels::Panel::Appearance))), ("keyboard", pane(|p| matches!(p, crate::panels::Panel::Keyboard)))] {
                let mut win = Window::new(w, h, s, dark);
                let _first = win.frame(p);
                let f = win.frame(p); // the second frame: the renderers carry what the first left
                let hh = h as i32;
                // the sidebar's left margin (clear of the pills and the rim): mid-window and 20 px above the bottom edge
                let (mid, low) = (win.alpha(&f, 3, hh / 2), win.alpha(&f, 3, hh - 20));
                assert!(mid > 40, "{name} {w}x{h} dark={dark}: the sidebar carries its backing at mid-height (alpha {mid})");
                assert!((mid - low).abs() <= 3, "{name} {w}x{h}@{s} dark={dark}: the sidebar's backing stops short at the bottom: alpha {mid} mid-window, {low} at {} (clip leaked from the previous frame)", hh - 20);
                // the content plane in the right margin of the page
                let x = w as i32 - 12;
                let (pm, pl) = (win.alpha(&f, x, hh / 2), win.alpha(&f, x, hh - 20));
                assert!((pm - pl).abs() <= 3, "{name} {w}x{h}@{s} dark={dark}: the content plane's backing stops short at the bottom: alpha {pm} mid-window, {pl} low");
                // and the whole second frame equals the first in the sidebar column (same state, same pixels)
                let a = win.alpha(&_first, 3, hh - 20);
                assert!((a - low).abs() <= 1, "{name} {w}x{h}: frame 1 and frame 2 differ at the sidebar's foot ({a} vs {low})");
            }
        }
    }
}

/// 2. The description under the title. It hung in the bare gutter between the header band and the page (the band ended with the row), so the wallpaper
/// ran straight through the subtitle ("the subtitle crowds the header divider" on every pane). The header band now runs down behind it: at the
/// description line the backing is the header band's, not the page's, in every pane that has a description, and a pane with none keeps the bare row.
#[test]
fn bl9022_the_header_band_holds_the_description_line() {
    for (w, h, s) in LOOKS {
        for dark in [true, false] {
            for (name, p) in [("appearance", pane(|p| matches!(p, crate::panels::Panel::Appearance))), ("power", pane(|p| matches!(p, crate::panels::Panel::Power))), ("display", pane(|p| matches!(p, crate::panels::Panel::Display))), ("network", pane(|p| matches!(p, crate::panels::Panel::Network)))] {
                let mut win = Window::new(w, h, s, dark);
                let f = win.frame(p);
                let x = w as i32 - 90; // right of the description, left of nothing: the band's own tint
                let band = win.alpha(&f, x, 12);
                let state = { let mut st = crate::SettingsState::new(); st.set_active_panel(p); st };
                let band_h = crate::title_band_h(&state);
                assert!(band_h > crate::layout::ROW_H, "{name}: the pane has a description, so the band extends below the row");
                let desc_y = crate::layout::ROW_H + crate::host::header::DESCRIPTION_LINE_DROP - 4; // the middle of the description's x-height
                let at_desc = win.alpha(&f, x, desc_y);
                assert!((at_desc - band).abs() <= 3, "{name} {w}x{h}@{s} dark={dark}: behind the description the backing is {at_desc}, the header band's is {band} (the subtitle hangs in the bare gutter)");
                // below the band the page's own, lighter backing takes over
                let below = win.alpha(&f, w as i32 - 12, band_h + 6);
                assert!(below < band, "{name} {w}x{h}@{s} dark={dark}: below the band the page is lighter ({below} < {band})");
            }
        }
    }
    // a search has no description line: the bare row
    let mut st = crate::SettingsState::new();
    st.set_search_query("wall");
    assert_eq!(crate::title_band_h(&st), crate::layout::ROW_H);
}

/// 3. Power profiles. The unselected radio filled its inside with the opaque panel colour (a dark disc, nothing of the glass through it) beside a
/// white selected one, so the three read as two different controls ("radio styling is inconsistent"). The unselected radio is a clear ring now: its
/// centre carries exactly the card's backing, and the ring around it is ink.
#[test]
fn bl9022_an_unselected_power_radio_is_a_clear_ring() {
    for (w, h, s) in [(900u32, 508u32, 2.0f32), (1280, 800, 1.0)] {
        for dark in [true, false] {
            let mut win = Window::new(w, h, s, dark);
            let p = pane(|p| matches!(p, crate::panels::Panel::Power));
            crate::panels::TEXT_BOXES.with(|b| b.borrow_mut().clear());
            let f = win.frame(p);
            let boxes = crate::panels::TEXT_BOXES.with(|b| b.borrow().clone());
            let font = FontCache::new(13.0);
            let lay = crate::panels::power_profile_row_layout(font.line_height().ceil() as i32);
            let mut checked = 0;
            for label in ["Performance", "Balanced", "Power Saver"] {
                let Some(b) = boxes.iter().find(|b| b.0 == label) else { continue };
                let cx = b.1 - lay.text_x + lay.radio_cx;
                let cy = b.2 - lay.title_y + 22 + crate::layout::ROW_H;
                let (centre, beside) = (win.alpha(&f, cx, cy), win.alpha(&f, cx - 14, cy));
                // a selected radio is the accent disc with a white dot: not this test's subject
                if centre > beside + 12 { continue; }
                // the ring: ink at its radius, heavier than the card
                let ring = win.alpha(&f, cx - 9, cy).max(win.alpha(&f, cx + 9, cy)).max(win.alpha(&f, cx, cy - 9)).max(win.alpha(&f, cx, cy + 9));
                assert!((centre - beside).abs() <= 4, "{label} {w}x{h}@{s} dark={dark}: the radio's inside is {centre}, the card's backing {beside}: it must be clear, not a filled disc");
                assert!(ring > beside + 40, "{label} {w}x{h}@{s} dark={dark}: the ring (alpha {ring}) stands out of the card's backing ({beside})");
                checked += 1;
            }
            assert!(checked >= 1, "{w}x{h}: at least one unselected radio was measured (boxes {boxes:?})");
        }
    }
}

/// 1b. The footer. The pane's clip ceiling (which keeps content out of the clearance band) was still set when the Reset footer was drawn, so the
/// footer band and its button were skipped on every pane that has one: loop 64's Power capture ends in bare wallpaper where "Reset to Defaults"
/// belongs. The footer band is heavier than the page, and its button draws ink.
#[test]
fn bl9022_the_reset_footer_is_drawn_in_its_band() {
    for (w, h, s) in LOOKS {
        for dark in [true, false] {
            let p = pane(|p| matches!(p, crate::panels::Panel::Power));
            let mut win = Window::new(w, h, s, dark);
            let f = win.frame(p);
            let band_y = h as i32 - crate::panels::links_ui::FOOTER_H / 2;
            let x = 250; // inside the footer band, right of the sidebar and left of the button
            let band = win.alpha(&f, x, band_y);
            let page = win.alpha(&f, w as i32 - 12, h as i32 / 2);
            assert!(band > page + 10, "{w}x{h}@{s} dark={dark}: the footer band (alpha {band}) is heavier than the page ({page})");
            let (bx, by, bw, bh) = crate::panels::links_ui::footer_button_rect({ let (cx, cw) = crate::layout::content_column(w); cx + cw as i32 }, h as i32, 100);
            let mut ink = 0;
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    if win.alpha(&f, xx, yy) > band + 40 {
                        ink += 1;
                    }
                }
            }
            assert!(ink > 20, "{w}x{h}@{s} dark={dark}: the Reset button draws ink ({ink} px over the band)");
        }
    }
}
