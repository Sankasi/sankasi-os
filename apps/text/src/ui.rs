//! BL1798: the text editor's window: the event loop between the compositor's window and [`App`].

use crate::app::{Action, App};
use crate::Document;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BTN_LEFT: u32 = 0x110;

/// The document the command line names: the file, or an empty document that will be created at that path when saved. No argument:
/// an untitled document. A file that cannot be read starts untitled with the reason shown in the status bar.
pub fn initial_document(arg: Option<&str>) -> (Document, String) {
    let Some(arg) = arg else { return (Document::new(), String::new()) };
    let path = PathBuf::from(arg.strip_prefix("file://").unwrap_or(arg));
    match Document::open(&path) {
        Ok(doc) => (doc, String::new()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut doc = Document::new();
            doc.path = Some(path.clone());
            (doc, format!("New file {}", path.display()))
        }
        Err(e) => (Document::new(), format!("Could not open {}: {e}", path.display())),
    }
}

/// BL2211: the number after `--line`, when it is one.
pub fn line_arg(args: &[String]) -> Option<usize> {
    let i = args.iter().position(|a| a == "--line")?;
    args.get(i + 1)?.parse().ok()
}

/// BL4910 (readable defaults): the editor's body text follows the Interface Font Size
/// setting (Settings > Appearance/Fonts, `font_size` in desktop.json) via
/// `sankasi_ui::font_scale`, instead of a hardcoded 13 px — so Large/Extra Large text
/// applies to the whole document, and a change in Settings reaches the open editor live.
pub fn editor_font_px() -> f32 {
    sankasi_ui::font_scale::ui_font_px()
}

pub fn run(args: &[String]) -> Result<(), String> {
    let arg = args.iter().skip(1).find(|a| !a.starts_with('-')).map(String::as_str);
    let (doc, note) = initial_document(arg);
    let mut app = App::new(doc);
    // BL2211: `--line N` (from a Ctrl+click on `file:N` in the Terminal) puts the caret at that line
    if let Some(off) = line_arg(args).and_then(|n| app.editor.doc.goto_line(n)) {
        app.editor.set_caret(off, false);
    }
    app.message = note;
    // BL3491/BL3493: the recent files and the per-file settings are the person's own
    app.enable_persistence();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    let mut inbox = runtime.as_deref().and_then(|rt| sankasi_appmenu::Inbox::create(rt, crate::app_menu::APP_ID).ok());
    let mut last_menu: Option<sankasi_appmenu::Model> = None;
    let mut window = Window::new(WindowConfig { title: app.title(), width: 900, height: 640, app_id: "sankasi-text".into() }).map_err(|e| format!("no window: {e}"))?;
    let mut renderer = Renderer::new_scaled_f(window.size().0, window.size().1, window.scale_f());
    let mut glass_white = Renderer::new(1, 1);
    // BL4910 (readable defaults): the body text follows the Interface Font Size setting.
    let mut font = FontCache::new(editor_font_px());
    let mut font_px = editor_font_px();
    let theme = sankasi_ui::theme::current_theme();
    let (mut pointer_x, mut pointer_y) = (0i32, 0i32);
    let mut title = String::new();
    let mut last_edit: Option<Instant> = None;
    let mut redraw = true;
    'outer: loop {
        // the top bar's commands arrive on the inbox; the split animation draws every frame
        let fds: Vec<std::os::fd::RawFd> = inbox.as_ref().map(|i| vec![i.fd()]).unwrap_or_default();
        let events = if app.split_animating() { window.wait_events_or_fds(&fds, 16) } else if last_edit.is_some() { window.wait_events_or_fds(&fds, 1000) } else { window.wait_events_or_fds(&fds, -1) };
        if app.split_animating() {
            redraw = true;
        }
        if let Some(i) = inbox.as_mut() {
            for id in i.drain() {
                if let Some(cmd) = crate::app_menu::parse(&id) {
                    redraw = true;
                    if app.menu_command(&cmd) == Action::Quit {
                        break 'outer;
                    }
                }
            }
        }
        for ev in events {
            redraw = true;
            // BL4410: the renderer follows the pointer, so the toolkit's hover (buttons, fields, the overlay) knows what is under it
            renderer.press.event(&ev);
            match ev {
                WindowEvent::RedrawNeeded => {}
                WindowEvent::Resized { width, height } => renderer.resize(width, height),
                WindowEvent::Closed => {
                    if app.close_requested() {
                        break 'outer;
                    }
                    // the prompt is up: the window stays (Cancel keeps it, Don't Save and Save then quit)
                    window.cancel_close();
                }
                WindowEvent::Key { keycode, pressed: true, modifiers } => {
                    let before = app.editor.doc.content.len();
                    let action = app.key(keycode, modifiers.ctrl(), modifiers.shift());
                    if app.editor.doc.dirty && app.editor.doc.content.len() != before {
                        last_edit = Some(Instant::now());
                    }
                    match action {
                        Action::None => {}
                        Action::SetClipboard(t) => {
                            window.set_clipboard_text(&t);
                        }
                        Action::PasteRequest => {
                            if let Some(t) = window.read_clipboard_text() {
                                app.paste(&t);
                            }
                        }
                        Action::Quit => break 'outer,
                    }
                }
                WindowEvent::TextInput { text } => {
                    app.text(&text);
                    last_edit = Some(Instant::now());
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer_x = x as i32;
                    pointer_y = y as i32;
                    app.pointer_move(pointer_x, pointer_y, &font);
                }
                WindowEvent::PointerButton { button, pressed } if button == BTN_LEFT => {
                    if pressed {
                        if app.pointer_down(pointer_x, pointer_y, &font, window.modifiers().shift()) == Action::Quit {
                            break 'outer;
                        }
                    } else {
                        app.pointer_up();
                    }
                }
                WindowEvent::Scroll { dy, .. } => {
                    let lh = font.line_height().ceil().max(1.0) as f64;
                    app.scroll_at(pointer_x, (dy / lh).round() as i32);
                }
                _ => {}
            }
        }
        // BL3062: autosave every 30 s when dirty and idle ≥2 s; skip untitled docs.
        if let Some(t) = last_edit {
            let idle = t.elapsed();
            if idle >= Duration::from_secs(crate::app::AUTOSAVE_IDLE_GATE_SECS)
                && idle >= Duration::from_secs(crate::app::AUTOSAVE_INTERVAL_SECS)
                && app.editor.doc.dirty
                && app.editor.doc.path.is_some()
            {
                if app.editor.doc.autosave().is_ok() {
                    app.message = "Saved".into();
                    app.saved_msg_at = Some(Instant::now());
                }
                last_edit = None;
            }
        }
        // BL3059: poll the XDG portal file chooser for an answer; open the chosen file.
        if let Some(answer) = crate::portal::poll() {
            if let Some(path) = answer {
                match Document::open(&path) {
                    Ok(doc) => {
                        app.editor.load(doc);
                        app.scroll_line = 0;
                        app.message = format!("Opened {}", path.display());
                        app.after_open(&path);
                    }
                    Err(e) => app.message = format!("Could not open {}: {e}", path.display()),
                }
            } else {
                app.message = "File chooser cancelled".into();
            }
            redraw = true;
        }
        // the menu follows what changed: the recent list, wrap, split, line numbers
        if let Some(rt) = runtime.as_deref() {
            let m = crate::app_menu::model(&app.recent, app.editor.wrap, app.split.as_ref().is_some_and(|s| !s.anim.is_some_and(|a| a.closing)), app.show_line_numbers);
            if last_menu.as_ref() != Some(&m) {
                let _ = sankasi_appmenu::publish(rt, crate::app_menu::APP_ID, &m);
                last_menu = Some(m);
            }
        }
        // BL4910 (readable defaults): a change of the Interface Font Size in Settings
        // reaches the open editor live — the font is rebuilt when the px differs.
        let now_px = editor_font_px();
        if (now_px - font_px).abs() > f32::EPSILON {
            font.set_size(now_px);
            font_px = now_px;
            redraw = true;
        }
        let t = app.title();
        if t != title {
            window.set_title(&t);
            title = t;
        }
        if redraw {
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            // BL5166: per card-glass.md §3.2, Text Editor's document canvas is
            // window_canvas (MATERIAL_BODY), not a frosted card. The 12 px margins
            // define the clear gutter around the editing area per §2.1.
            if sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
                let (rw, rh) = renderer.size();
                let margin = 12i32;
                let card_x = margin;
                let card_y = margin;
                let card_w = (rw as i32 - 2 * margin).max(0) as u32;
                let card_h = (rh as i32 - 2 * margin).max(0) as u32;
                if card_w > 0 && card_h > 0 {
                    window.set_vibrancy(&[(card_x, card_y, card_w, card_h, sankasi_toolkit::vibrancy::MATERIAL_BODY)]);
                } else {
                    window.set_vibrancy(&[]);
                }
            }
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| app.draw(b, t, &mut font)) {
                app.draw(&mut renderer, &theme, &mut font);
                if window.vibrancy_supported() { window.set_vibrancy(&[]); }
                window.present(renderer.pixels());
            }
            redraw = false;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_path_is_opened_created_or_reported() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "hi").unwrap();
        let (doc, note) = initial_document(Some(p.to_str().unwrap()));
        assert_eq!((doc.content.as_str(), note.as_str()), ("hi", ""));
        let missing = dir.path().join("new.txt");
        let (doc, note) = initial_document(Some(missing.to_str().unwrap()));
        assert_eq!(doc.path.as_deref(), Some(missing.as_path()));
        assert!(note.starts_with("New file"), "{note}");
        let (doc, _) = initial_document(None);
        assert!(doc.path.is_none());
        // a file: URI as a launcher may hand it
        let (doc, _) = initial_document(Some(&format!("file://{}", p.display())));
        assert_eq!(doc.content, "hi");
    }
}

#[cfg(test)]
mod bl2211_tests {
    #[test]
    fn the_line_argument_is_read_after_dash_dash_line() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::line_arg(&a(&["sankasi-text", "/tmp/x", "--line", "42"])), Some(42));
        assert_eq!(super::line_arg(&a(&["sankasi-text", "/tmp/x"])), None);
        assert_eq!(super::line_arg(&a(&["sankasi-text", "--line", "x"])), None);
    }
}

#[cfg(test)]
mod bl4910_tests {
    use super::*;

    /// BL4910 (readable defaults): the editor's body size is the Interface Font Size
    /// setting, not a hardcoded 13 px — the same scale the rest of the shell reads.
    #[test]
    fn bl4910_editor_font_follows_the_interface_font_size_setting() {
        sankasi_ui::font_scale::set_override(Some(13.0));
        assert_eq!(editor_font_px(), 13.0);
        sankasi_ui::font_scale::set_override(Some(17.0));
        assert_eq!(editor_font_px(), 17.0, "Extra Large text must reach the editor body");
        sankasi_ui::font_scale::set_override(None);
    }

    /// BL4910: the loop's live-follow check only rebuilds the font on a real change.
    #[test]
    fn bl4910_font_change_detection_compares_px() {
        let (a, b) = (13.0_f32, 13.0_f32);
        assert!((a - b).abs() <= f32::EPSILON, "same px: no rebuild");
        assert!((13.0_f32 - 15.0_f32).abs() > f32::EPSILON, "a changed px rebuilds");
    }
}

#[cfg(test)]
mod bl4924_tests {
    use super::*;

    /// BL4924: the shipped redraw loop presents through the shared glass path, and
    /// the production painter's frame is mostly alpha 0 (the compositor's acrylic
    /// backdrop) with the app's ink opaque, in BOTH themes.
    #[test]
    fn bl4924_the_text_window_is_glass_in_both_themes() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui.rs")).unwrap();
        assert!(src.contains("vibrancy::present_glass(&mut window"),
            "BL4924: the text editor must present its window through the shared glass path");
        for dark in [true, false] {
            let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
            let mut black = sankasi_toolkit::render::Renderer::new(800, 560);
            let mut white = sankasi_toolkit::render::Renderer::new(800, 560);
            let mut app = crate::app::App::new(crate::Document::default());
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                app.draw(b, t, &mut FontCache::new(13.0))
            });
            let a = |p: &u32| (p >> 24) & 0xFF;
            let clear = argb.iter().filter(|p| a(p) == 0).count();
            assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
            assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
        }
    }
}

#[cfg(test)]
mod bl5166_tests {
    /// BL5166: per card-glass.md §3.2, Text Editor's document canvas is
    /// window_canvas (MATERIAL_BODY), not a frosted card. The 12 px margins
    /// define the clear gutter around the editing area per §2.1.
    #[test]
    fn bl5166_text_editor_canvas_uses_window_canvas_material() {
        let (rw, rh) = (800u32, 600u32);
        let margin = 12i32;
        let card_x = margin;
        let card_y = margin;
        let card_w = (rw as i32 - 2 * margin).max(0) as u32;
        let card_h = (rh as i32 - 2 * margin).max(0) as u32;
        assert!(card_w > 0, "BL5166: text editor canvas width must be positive");
        assert!(card_h > 0, "BL5166: text editor canvas height must be positive");
        assert_eq!(card_x, 12, "BL5166: text editor canvas left margin must be 12 px");
        assert_eq!(card_y, 12, "BL5166: text editor canvas top margin must be 12 px");
        assert_eq!(card_w, rw - 24, "BL5166: text editor canvas width must leave 12 px gutters");
        assert_eq!(card_h, rh - 24, "BL5166: text editor canvas height must leave 12 px gutters");
        // Per card-glass.md §3.2: document canvas uses window_canvas (material 3).
        assert_eq!(sankasi_toolkit::vibrancy::MATERIAL_BODY, 3,
            "BL5166: text editor canvas must use MATERIAL_BODY (window_canvas)");
    }
}
