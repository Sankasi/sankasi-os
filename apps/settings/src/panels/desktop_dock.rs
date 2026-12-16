//! BL9940: Settings > Desktop & Dock > "Apps in the bar": the apps kept in the top bar (`pinned_apps` in desktop.json), in the bar's
//! order, each with Move earlier, Move later and Remove, and "Add an app" with the installed apps that are not kept yet. The bar reads
//! the same list, so a change here is in the bar within its 3 s timer, and a change made in the bar is here at the next draw.

use super::*;
use sankasi_app_discovery::pins;

const HINT: &str = "You can also do this in the bar itself: right-click an app, or drag it.";
/// The two arrow buttons of a row.
const ARROW: i32 = 28;

thread_local! { static ADDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// The kept apps' ids, in the bar's order.
pub(crate) fn list() -> Vec<String> {
    std::fs::read_to_string(crate::desktop_config::config_path()).ok().and_then(|t| pins::parse_pins(&t)).unwrap_or_default()
}

fn save(ids: &[String]) -> Result<(), String> {
    pins::write_pins(&crate::desktop_config::config_path(), ids).map_err(|e| e.to_string())
}

/// The installed app `id` names (the ids of one app differ by program: "files", "sankasi-files", "org.sankasi.Files").
fn installed(id: &str) -> Option<crate::default_apps::DesktopEntry> {
    let apps = crate::default_apps::user_apps();
    let file = format!("{id}.desktop");
    apps.iter().find(|a| a.filename == file).or_else(|| apps.iter().find(|a| pins::same_app(&a.filename, id))).cloned()
}

/// The name a kept app is shown by.
pub(crate) fn name_of(id: &str) -> String {
    installed(id).map(|a| a.name).unwrap_or_else(|| crate::default_apps::app_display_name(id))
}

/// Move `id` one place toward the start of the bar, or toward its end.
pub(crate) fn shift(id: &str, earlier: bool) -> Result<String, String> {
    let mut ids = list();
    let i = ids.iter().position(|p| p == id).ok_or("That app is not in the bar.")?;
    let to = if earlier { i.checked_sub(1) } else { Some(i + 1).filter(|n| *n < ids.len()) };
    let to = to.ok_or("That app is at the end already.")?;
    ids.swap(i, to);
    save(&ids).map(|_| format!("bar app {id} moved to {to}"))
}

/// Take `id` out of the bar; a running app stays open.
pub(crate) fn remove(id: &str) -> Result<String, String> {
    let mut ids = list();
    let before = ids.len();
    ids.retain(|p| p != id);
    if ids.len() == before {
        return Err("That app is not in the bar.".into());
    }
    save(&ids).map(|_| format!("bar app {id} removed"))
}

/// Keep the installed app `id` at the end of the bar.
pub(crate) fn add(id: &str) -> Result<String, String> {
    let mut ids = list();
    if ids.iter().any(|p| pins::same_app(p, id)) {
        return Err("That app is in the bar already.".into());
    }
    ids.push(id.to_string());
    save(&ids)?;
    ADDING.with(|a| a.set(false));
    Ok(format!("bar app {id} added"))
}

/// Show or hide the installed apps to add.
pub(crate) fn toggle_adding() {
    ADDING.with(|a| a.set(!a.get()));
}

pub(crate) fn adding() -> bool {
    ADDING.with(|a| a.get())
}

pub(super) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let accent = accent_of(theme);
    let lh = font.line_height().ceil() as i32;
    let row_h = APP_ROW_H as i32;
    draw_section_header(buf, font, x, y, "APPS IN THE BAR", theme);
    let mut cy = y + section_h();
    let ids = list();
    draw_card(buf, theme, x, cy, w, (ids.len().max(1) as i32 * row_h) as u32);
    if ids.is_empty() {
        draw_text(buf, font, x + 12, cy + (row_h - lh) / 2, "No apps are kept in the bar", muted);
        cy += row_h;
    }
    for (i, id) in ids.iter().enumerate() {
        let app = installed(id);
        let icon = app.as_ref().map(|a| a.icon.clone()).unwrap_or_default();
        draw_app_icon(buf, &icon, x + 12, cy + (row_h - 24) / 2, 24);
        // from the right: Remove, later, earlier (an arrow that can go nowhere is not there)
        let by = cy + (row_h - ARROW) / 2;
        let rw = font.measure("Remove") as i32 + 24;
        let rx = x + w as i32 - 12 - rw;
        sankasi_toolkit::controls::draw_button_body(buf, theme, rx, by, rw, ARROW);
        draw_text(buf, font, rx + 12, by + (ARROW - lh) / 2, "Remove", theme.fg);
        hits::add(rx, by, rw as u32, ARROW as u32, Act::BarAppRemove(id.clone()));
        let later = rx - 8 - ARROW;
        let earlier = later - 4 - ARROW;
        for (ax, up, there) in [(earlier, true, i > 0), (later, false, i + 1 < ids.len())] {
            if there {
                sankasi_toolkit::controls::draw_button_body(buf, theme, ax, by, ARROW, ARROW);
                draw_chevron(buf, ax + (ARROW - 12) / 2, by + (ARROW - 12) / 2, theme.fg, up);
                hits::add(ax, by, ARROW as u32, ARROW as u32, Act::BarAppMove(id.clone(), up));
            }
        }
        let name = fit_row_text(font, &name_of(id), (earlier - 12 - (x + 48)).max(40) as u32);
        draw_text(buf, font, x + 48, cy + (row_h - lh) / 2, &name, theme.fg);
        cy += row_h;
        if i + 1 < ids.len() {
            buf.fill_rect(x + 12, cy - 1, w.saturating_sub(24), 1, border);
        }
    }
    cy += 8;
    draw_text(buf, font, x + 12, cy + (row_h - lh) / 2, if adding() { "Close the list" } else { "Add an app" }, accent);
    hits::add(x, cy, w, row_h as u32, Act::BarAppAdding);
    cy += row_h;
    if adding() {
        let apps: Vec<_> = crate::default_apps::user_apps().into_iter().filter(|a| !ids.iter().any(|p| pins::same_app(p, &a.filename))).collect();
        if apps.is_empty() {
            draw_text(buf, font, x + 12, cy + (row_h - lh) / 2, "Every installed app is in the bar", muted);
            cy += row_h;
        } else {
            draw_card(buf, theme, x, cy, w, (apps.len() as i32 * row_h) as u32);
            for (i, app) in apps.iter().enumerate() {
                draw_app_icon(buf, &app.icon, x + 12, cy + (row_h - 24) / 2, 24);
                let name = fit_row_text(font, &app.name, w.saturating_sub(60));
                draw_text(buf, font, x + 48, cy + (row_h - lh) / 2, &name, theme.fg);
                hits::add(x, cy, w, row_h as u32, Act::BarAppAdd(app.filename.trim_end_matches(".desktop").to_string()));
                cy += row_h;
                if i + 1 < apps.len() {
                    buf.fill_rect(x + 12, cy - 1, w.saturating_sub(24), 1, border);
                }
            }
        }
        cy += 8;
    }
    let hint = fit_row_text(font, HINT, w.saturating_sub(24));
    draw_text(buf, font, x + 12, cy, &hint, muted);
    note_bottom(cy + lh);
}
