//! The Startup pane's inline custom-command editor.
use super::*;

#[derive(Clone, Default)]
struct Editor {
    open: bool,
    fields: [String; 3],
    focused: usize,
    error: Option<String>,
}
thread_local! { static EDITOR: std::cell::RefCell<Editor> = std::cell::RefCell::new(Editor::default()); }

thread_local! { static APPS_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// BL1839: add an installed app (by its desktop file name) to the startup list.
pub(crate) fn add_app(app_filename: &str) -> std::io::Result<std::path::PathBuf> {
    let app = crate::default_apps::scan_user_apps(&crate::default_apps::default_desktop_dirs())
        .into_iter()
        .find(|a| a.filename == app_filename)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "That application is not installed."))?;
    crate::autostart::add_app_in(&crate::autostart::user_dir(), &crate::autostart::system_dirs(), &app.filename, &app.name, &app.exec, 0)
}

/// BL1839: show or hide the list of installed apps to add.
pub(crate) fn toggle_apps() { APPS_OPEN.with(|a| a.set(!a.get())); }
pub(crate) fn close_apps() { APPS_OPEN.with(|a| a.set(false)); }

pub(crate) fn text(field: usize) -> Option<String> {
    EDITOR.with(|e| e.borrow().fields.get(field).cloned())
}

pub(crate) fn begin() { EDITOR.with(|e| *e.borrow_mut() = Editor { open: true, ..Editor::default() }); }
pub(crate) fn cancel() { EDITOR.with(|e| *e.borrow_mut() = Editor::default()); }
pub(crate) fn focus(field: usize) { EDITOR.with(|e| e.borrow_mut().focused = field.min(2)); }
pub(crate) fn typing(ch: char) -> bool {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        if !e.open { return false; }
        e.error = None;
        let field = e.focused;
        // the delay field takes digits only
        let allowed = if field == 2 { ch.is_ascii_digit() && e.fields[field].len() < 3 } else { !ch.is_control() && e.fields[field].len() < 4096 };
        if allowed { e.fields[field].push(ch); }
        true
    })
}
pub(crate) fn save() -> Result<String, String> {
    let fields = EDITOR.with(|e| e.borrow().fields.clone());
    // BL1839: the delay is 0 to 60 seconds; empty is none
    let delay = if fields[2].is_empty() { Ok(0) } else { fields[2].parse::<u32>().map_err(|_| "The delay is 0 to 60 seconds.".to_string()) };
    let delay = delay.and_then(|d| if d <= crate::autostart::MAX_DELAY_SECS { Ok(d) } else { Err("The delay is 0 to 60 seconds.".to_string()) });
    let delay = match delay {
        Ok(d) => d,
        Err(error) => {
            EDITOR.with(|e| e.borrow_mut().error = Some(error.clone()));
            return Err(error);
        }
    };
    match crate::autostart::add_custom_delayed(&fields[0], &fields[1], delay) {
        Ok(_) => { cancel(); Ok("Startup application added".into()) }
        Err(e) => {
            let error = e.to_string();
            EDITOR.with(|e| e.borrow_mut().error = Some(error.clone()));
            Err(error)
        }
    }
}
pub(crate) fn key(code: u32) -> bool {
    if !EDITOR.with(|e| e.borrow().open) { return false; }
    match code {
        1 => cancel(),
        14 => EDITOR.with(|e| { let mut e = e.borrow_mut(); let f = e.focused; e.fields[f].pop(); }),
        15 => EDITOR.with(|e| { let mut e = e.borrow_mut(); e.focused = (e.focused + 1) % 3; }),
        28 => { let _ = save(); }
        _ => {}
    }
    // Keep navigation and shortcuts out of the editor while typing.
    true
}

pub(super) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    let e = EDITOR.with(|e| e.borrow().clone());
    let accent = accent_of(theme);
    if !e.open {
        draw_text(buf, font, x + 12, y + 10, "Add startup application", accent);
        hits::add(x, y, w / 2, 40, Act::StartupAdd);
        draw_text(buf, font, x + (w / 2) as i32 + 12, y + 10, "Add from installed apps", accent);
        hits::add(x + (w / 2) as i32, y, w - w / 2, 40, Act::StartupAddApp);
        let mut y = y + 48;
        if APPS_OPEN.with(|a| a.get()) {
            let apps = crate::default_apps::scan_user_apps(&crate::default_apps::default_desktop_dirs());
            let listed: Vec<String> = crate::autostart::list().into_iter().map(|i| i.id).collect();
            let apps: Vec<_> = apps.into_iter().filter(|a| !listed.contains(&a.filename.trim_end_matches(".desktop").to_string())).collect();
            if apps.is_empty() {
                draw_text(buf, font, x + 12, y + 6, "Every installed application already starts, or none is installed", theme.token("muted").unwrap_or([146, 156, 168]));
                y += 32;
            } else {
                let row_h = 32u32;
                draw_card(buf, theme, x, y, w, apps.len() as u32 * row_h);
                for (i, app) in apps.iter().enumerate() {
                    let ry = y + i as i32 * row_h as i32;
                    let label = fit_row_text(font, &app.name, w.saturating_sub(24));
                    draw_text(buf, font, x + 12, ry + 8, &label, theme.fg);
                    hits::add(x, ry, w, row_h, Act::StartupPickApp(app.filename.clone()));
                }
                y += apps.len() as i32 * row_h as i32 + 8;
            }
            note_bottom(y);
        }
        return y;
    }
    for i in 0..3 {
        let cy = y + i as i32 * 60;
        draw_text(buf, font, x + 12, cy, ["Name", "Command", "Delay in seconds (0 to 60, optional)"][i], theme.fg);
        draw_card(buf, theme, x, cy + 20, w, 32);
        let value = if e.fields[i].is_empty() { ["Application name", "e.g. /usr/bin/my-app --background", "0"][i] } else { &e.fields[i] };
        let text = fit_row_text(font, value, w.saturating_sub(24));
        draw_text(buf, font, x + 12, cy + 28, &text, theme.fg);
        if e.focused == i { buf.fill_rect(x + 8, cy + 50, w.saturating_sub(16), 2, accent); }
        hits::add(x, cy + 20, w, 32, Act::StartupField(i));
    }
    draw_text(buf, font, x + 12, y + 188, "Save", accent);
    hits::add(x, y + 180, 80, 36, Act::StartupSave);
    draw_text(buf, font, x + 100, y + 188, "Cancel", theme.fg);
    hits::add(x + 88, y + 180, 96, 36, Act::StartupCancel);
    if let Some(error) = e.error {
        let text = fit_row_text(font, &error, w.saturating_sub(24));
        draw_text(buf, font, x + 12, y + 228, &text, theme.fg);
    }
    note_bottom(y + 260);
    y + 260
}
