//! The dialog as a window: a modal dialog toplevel (a finite size limit is how a client says it is a dialog), driven by pointer and
//! keyboard through the same `DialogView` the tests drive. It ends with the connection made or the dialog cancelled.
use crate::layout::{layout, Frame, Kind};
use crate::nm::{self, ConnectError};
use crate::paint::{paint, Fonts};
use crate::view::{DialogView, Focus, Menu, Outcome, WIDTH};
use sankasi_network::eap::{EapMethod, Field, InnerAuth};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::sync::mpsc;

pub const APP_ID: &str = "sankasi-wifi-enterprise";

const KEY_ESC: u32 = 1;
const KEY_BACKSPACE: u32 = 14;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_SPACE: u32 = 57;
const KEY_UP: u32 = 103;
const KEY_DOWN: u32 = 108;
const BTN_LEFT: u32 = 272;

/// A press at a point: a menu row picks, a control takes the focus (and a dropdown, file button or button acts).
pub fn press(v: &mut DialogView, f: &Frame, x: f64, y: f64) -> Outcome {
    let inside = |r: (i32, i32, i32, i32)| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64;
    if v.menu.is_some() {
        let row = f.items.iter().find(|i| matches!(i.kind, Kind::MenuRow { .. }) && inside(i.rect));
        match (row, v.menu) {
            (Some(r), Some(Menu::Method)) => v.choose_method(EapMethod::ALL[r.index]),
            (Some(r), Some(Menu::Inner)) => v.choose_inner(InnerAuth::ALL[r.index]),
            _ => v.menu = None,
        }
        return Outcome::None;
    }
    let Some(item) = f.items.iter().rev().find(|i| i.focus.is_some() && inside(i.rect)) else { return Outcome::None };
    v.focus = item.focus.unwrap();
    match v.focus {
        Focus::Method | Focus::Field(Field::InnerAuthentication) | Focus::Connect | Focus::Cancel => v.activate(),
        Focus::Field(fld) if v.is_file(fld) => v.activate(),
        Focus::Field(_) => Outcome::None,
    }
}

pub fn key(v: &mut DialogView, code: u32, shift: bool) -> Outcome {
    match code {
        KEY_ESC => v.escape(),
        KEY_TAB => {
            v.tab(shift);
            Outcome::None
        }
        KEY_ENTER => v.activate(),
        KEY_SPACE if !matches!(v.focus, Focus::Field(f) if v.is_text(f)) => v.activate(),
        KEY_DOWN => {
            v.arrow(true);
            Outcome::None
        }
        KEY_UP => {
            v.arrow(false);
            Outcome::None
        }
        KEY_BACKSPACE => {
            v.backspace();
            Outcome::None
        }
        _ => Outcome::None,
    }
}

enum Event {
    Connected,
    Failed(ConnectError),
    Chosen(Field, Option<std::path::PathBuf>),
}

/// BL4443: draw and present a frame on the shared window material (the toolkit's one glass helper); with no glass the opaque frame as before.
fn present(window: &mut Window, renderer: &mut Renderer, white: &mut Renderer, theme: &sankasi_ui::theme::Theme, fonts: &mut Fonts, view: &DialogView) -> crate::layout::Frame {
    let mut frame = None;
    if !sankasi_toolkit::vibrancy::present_glass(window, renderer, white, theme, |b, t| frame = Some(paint(b, t, fonts, view))) {
        frame = Some(paint(renderer, theme, fonts, view));
        window.present(renderer.pixels());
    }
    frame.expect("the frame was painted")
}

/// Open the dialog for `ssid` and run it: true when the connection was made.
pub fn run(ssid: &str) -> Result<bool, String> {
    let mut view = DialogView::new(ssid);
    let f0 = layout(&view);
    let max_h = 640;
    let mut window = Window::new_with_size_limits(WindowConfig { title: format!("Connect to {ssid}"), width: WIDTH as u32, height: f0.h as u32, app_id: APP_ID.into() }, (WIDTH as u32, 200), (WIDTH as u32, max_h))
        .map_err(|e| format!("the dialog window could not be opened: {e}"))?;
    window.set_modal(false);
    let mut theme = sankasi_ui::theme::current_theme();
    let mut fonts = Fonts::new();
    let mut renderer = Renderer::new_scaled_f(WIDTH as u32, f0.h as u32, window.scale_f());
    window.lend_pointer(&mut renderer);
    let mut glass_white = Renderer::new(1, 1);
    let mut frame = present(&mut window, &mut renderer, &mut glass_white, &theme, &mut fonts, &view);
    let (tx, rx) = mpsc::channel::<Event>();
    let (mut px, mut py) = (0.0f64, 0.0f64);
    while !window.is_closed() {
        let mut outcome = Outcome::None;
        let mut redraw = false;
        for ev in window.wait_events_or_fds(&[], 40) {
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
                WindowEvent::Key { keycode, pressed, modifiers } if pressed => {
                    outcome = key(&mut view, keycode, modifiers.shift);
                    redraw = true;
                }
                WindowEvent::TextInput { text } => {
                    view.text(&text);
                    redraw = true;
                }
                _ => {}
            }
            if outcome != Outcome::None {
                break;
            }
        }
        match outcome {
            Outcome::Cancel => return Ok(false),
            Outcome::Connect => {
                view.busy = true;
                view.error = None;
                let (cfg, ssid, tx) = (view.cfg.clone(), view.ssid.clone(), tx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(match nm::connect(&cfg, &ssid) {
                        Ok(()) => Event::Connected,
                        Err(e) => Event::Failed(e),
                    });
                });
                redraw = true;
            }
            Outcome::Choose(field) => {
                let tx = tx.clone();
                let title = format!("Choose {}", crate::layout::caption(field));
                std::thread::spawn(move || {
                    let _ = tx.send(Event::Chosen(field, crate::chooser::choose(&title)));
                });
            }
            Outcome::None => {}
        }
        while let Ok(e) = rx.try_recv() {
            redraw = true;
            match e {
                Event::Connected => return Ok(true),
                Event::Failed(ConnectError::Refused(m)) => view.refused(m),
                Event::Failed(ConnectError::Other(m)) => {
                    log::warn!("connecting to {}: {m}", view.ssid);
                    view.busy = false;
                }
                Event::Chosen(field, Some(path)) => view.set_path(field, path),
                Event::Chosen(_, None) => {}
            }
        }
        if redraw {
            theme = sankasi_ui::theme::current_theme();
            let want = layout(&view);
            if want.h != frame.h {
                renderer.rescale_f(WIDTH as u32, want.h as u32, window.scale_f());
            }
            // BL4410: the window's pointer reaches the renderer, so its toolkit controls hover
            window.lend_pointer(&mut renderer);
            frame = present(&mut window, &mut renderer, &mut glass_white, &theme, &mut fonts, &view);
        }
    }
    Ok(false)
}
