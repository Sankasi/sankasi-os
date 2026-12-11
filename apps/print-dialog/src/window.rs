//! The dialog as a window (`sankasi-print-dialog --portal`): a modal dialog toplevel of its own, drawn with `paint`, driven by pointer and
//! keyboard events through the same `DialogView` the tests drive. The compositor gives a dialog (an xdg dialog) its material, shadow
//! and entry animation; this window only declares itself one. It ends with the person's answer.
use crate::a11y;
use crate::layout::{layout, Frame, Kind, WIDTH};
use crate::paint::paint;
use crate::view::{Answer, DialogView, Focus, Outcome, Request};
use sankasi_print::dialog::PrintDialog;
use sankasi_print::ipp::Endpoint;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};

pub const APP_ID: &str = "sankasi-print-dialog";

const KEY_ESC: u32 = 1;
const KEY_BACKSPACE: u32 = 14;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_SPACE: u32 = 57;
const KEY_UP: u32 = 103;
const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;
const KEY_DOWN: u32 = 108;
const BTN_LEFT: u32 = 272;

/// The item under a point (the last drawn wins), if it can be pressed.
fn hit<'a>(f: &'a Frame, x: f64, y: f64) -> Option<&'a crate::layout::Item> {
    f.items.iter().rev().find(|i| {
        let (rx, ry, rw, rh) = i.rect;
        i.enabled && (i.focus.is_some() || matches!(i.kind, Kind::Printer(_))) && x >= rx as f64 && x < (rx + rw) as f64 && y >= ry as f64 && y < (ry + rh) as f64
    })
}

/// A press on an item.
pub fn press(v: &mut DialogView, f: &Frame, x: f64, y: f64) -> Outcome {
    let Some(item) = hit(f, x, y) else { return Outcome::None };
    if let Kind::Printer(i) = item.kind {
        v.focus = Some(Focus::Printers);
        v.select(i);
        return Outcome::None;
    }
    let Some(focus) = item.focus else { return Outcome::None };
    v.focus = Some(focus);
    match focus {
        Focus::Paper => {
            // the list opens as a menu in a later pass: a press steps to the next size
            let sizes = v.paper_sizes();
            let at = sizes.iter().position(|p| *p == v.paper).unwrap_or(0);
            let next = sizes[(at + 1) % sizes.len()].clone();
            v.choose_paper(&next);
            Outcome::None
        }
        Focus::CopiesField | Focus::RangeField | Focus::Printers => Outcome::None,
        _ => v.activate(),
    }
}

/// A key (evdev code) while the dialog has the keyboard.
pub fn key(v: &mut DialogView, code: u32, shift: bool) -> Outcome {
    match code {
        KEY_ESC => v.escape(),
        KEY_TAB => {
            v.tab(shift);
            Outcome::None
        }
        KEY_ENTER => v.activate(),
        KEY_SPACE if v.focus != Some(Focus::RangeField) => v.activate(),
        KEY_DOWN | KEY_RIGHT if v.focus == Some(Focus::Printers) => {
            v.arrow(true);
            Outcome::None
        }
        KEY_UP | KEY_LEFT if v.focus == Some(Focus::Printers) => {
            v.arrow(false);
            Outcome::None
        }
        KEY_UP if v.focus == Some(Focus::CopiesField) => {
            v.step_copies(1);
            Outcome::None
        }
        KEY_DOWN if v.focus == Some(Focus::CopiesField) => {
            v.step_copies(-1);
            Outcome::None
        }
        KEY_BACKSPACE if v.focus == Some(Focus::RangeField) => {
            v.range_text.pop();
            Outcome::None
        }
        _ => Outcome::None,
    }
}

/// Text typed into the page range.
pub fn text(v: &mut DialogView, s: &str) {
    if v.focus == Some(Focus::RangeField) {
        v.range_text.extend(s.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | ' ')));
    }
}

/// BL4443: draw and present a frame on the shared window material (the toolkit's one glass helper: the root is transparent and the compositor's
/// acrylic lies under it); with no glass (high contrast, Reduce transparency, no vibrancy protocol) the opaque frame as before.
fn present(window: &mut Window, renderer: &mut Renderer, white: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, view: &DialogView) -> crate::layout::Frame {
    // BL5172 (owner/card-glass-adopt-system-dialogs): declare the dialog body as a frosted
    // card region (material 4) per docs/design/card-glass.md §3.2 (Dialogs: dialog body card).
    {
        let (rw, rh) = renderer.size();
        let margin_x = 12u32;
        let margin_top = 8u32;
        let margin_bottom = 12u32;
        let cw = rw.saturating_sub(margin_x * 2);
        let ch = rh.saturating_sub(margin_top + margin_bottom);
        // BL5172: declare card region only when dimensions are valid; do NOT
        // clear regions in the else branch — present_glass saves/restores
        // declared regions, and clearing here would wipe them on resize frames.
        if cw > 0 && ch > 0 {
            window.set_vibrancy(&[(margin_x as i32, margin_top as i32, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
        }
    }
    let mut frame = None;
    if !sankasi_toolkit::vibrancy::present_glass(window, renderer, white, theme, |b, t| frame = Some(paint(b, t, font, view))) {
        frame = Some(paint(renderer, theme, font, view));
        window.present(renderer.pixels());
    }
    frame.expect("the frame was painted")
}

/// Open the dialog window for `req`, run it, and return the answer.
pub fn run(req: &Request) -> Result<Answer, String> {
    let endpoint = Endpoint::parse(&req.cups).unwrap_or_else(Endpoint::system);
    let mut view = DialogView::new(PrintDialog::open(endpoint));
    view.apply_request(req);
    let f0 = layout(&view);
    let title = if req.title.is_empty() { "Print".to_string() } else { req.title.clone() };
    // a finite size limit is how a client says it is a dialog, not an app: it does not open maximized
    let mut window = Window::new_with_size_limits(WindowConfig { title, width: WIDTH as u32, height: f0.h as u32, app_id: APP_ID.into() }, (WIDTH as u32, crate::layout::MIN_H as u32), (WIDTH as u32, crate::layout::MAX_H as u32)).map_err(|e| format!("the dialog window could not be opened: {e}"))?;
    window.set_modal(req.modal);
    if !req.parent_window.is_empty() {
        window.set_parent(&req.parent_window);
    }
    let mut theme = sankasi_ui::theme::current_theme();
    let mut font = FontCache::new(13.0);
    let mut renderer = Renderer::new_scaled_f(WIDTH as u32, f0.h as u32, window.scale_f());
    window.lend_pointer(&mut renderer);
    let mut glass_white = Renderer::new(1, 1);
    let mut frame = present(&mut window, &mut renderer, &mut glass_white, &theme, &mut font, &view);
    // BL2988: publish the accessibility tree so AT-SPI can enumerate controls with correct roles.
    let mut a11y_pub = sankasi_a11y::Publisher::new();
    a11y_pub.publish(&a11y::tree(&view));
    let (mut px, mut py) = (0.0f64, 0.0f64);
    let mut shift;
    while !window.is_closed() {
        let mut outcome = Outcome::None;
        let mut redraw = false;
        for ev in window.wait_events() {
            match ev {
                WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Resized { .. } => {
                    renderer.rescale_f(WIDTH as u32, frame.h as u32, window.scale_f());
                    redraw = true;
                }
                WindowEvent::Closed => outcome = Outcome::Cancel,
                WindowEvent::PointerMotion { x, y } => (px, py) = (x, y),
                WindowEvent::PointerButton { button, pressed } if pressed && button == BTN_LEFT => {
                    outcome = press(&mut view, &frame, px, py);
                    redraw = true;
                }
                WindowEvent::Key { keycode, pressed, modifiers } => {
                    shift = modifiers.shift;
                    if pressed {
                        outcome = key(&mut view, keycode, shift);
                        redraw = true;
                    }
                }
                WindowEvent::TextInput { text: s } => {
                    text(&mut view, &s);
                    redraw = true;
                }
                _ => {}
            }
            if outcome != Outcome::None {
                break;
            }
        }
        if outcome != Outcome::None {
            return Ok(view.answer(&outcome));
        }
        if redraw {
            theme = sankasi_ui::theme::current_theme();
            // BL4410: the window's pointer reaches the renderer, so its toolkit controls hover
            window.lend_pointer(&mut renderer);
            frame = present(&mut window, &mut renderer, &mut glass_white, &theme, &mut font, &view);
            // BL2988: re-publish the accessibility tree after every redraw so AT-SPI sees updated roles/states.
            a11y_pub.publish(&a11y::tree(&view));
        }
    }
    Ok(view.answer(&Outcome::Cancel))
}
