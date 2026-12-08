//! BL1937: Online Accounts for cloud storage, in the Users pane: add an account with a server address, user name and app
//! password (checked with a PROPFIND on the root before anything is saved), and remove one (asking whether to delete the
//! files already downloaded). The password lives only in the secret service; the config holds the address and the user.
//! Visuals are design-pending (the pane's own cards, field bodies and buttons).

use super::*;
use sankasi_files_cloud::{Accounts, SecretStore, SecretTool};

#[derive(Clone, Debug, Default)]
pub(crate) struct Form {
    pub url: String,
    pub user: String,
    pub password: String,
    pub focus: u8,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
enum Flow {
    None,
    Add(Form),
    Remove(String),
}

thread_local! {
    static FLOW: std::cell::RefCell<Flow> = const { std::cell::RefCell::new(Flow::None) };
    static SECRETS: std::cell::RefCell<Option<std::rc::Rc<dyn SecretStore>>> = const { std::cell::RefCell::new(None) };
}

/// A test's stand-in for the secret service.
#[cfg(test)]
pub(crate) fn set_secrets(s: Option<std::rc::Rc<dyn SecretStore>>) {
    SECRETS.with(|c| *c.borrow_mut() = s);
}

fn secrets() -> std::rc::Rc<dyn SecretStore> {
    SECRETS.with(|c| c.borrow().clone()).unwrap_or_else(|| std::rc::Rc::new(SecretTool))
}

pub(crate) fn accounts() -> Accounts {
    let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| std::path::Path::new(v).is_absolute()).unwrap_or_else(|| format!("{home}/.config"));
    let cache = crate::tenv::var("XDG_CACHE_HOME").ok().filter(|v| std::path::Path::new(v).is_absolute()).unwrap_or_else(|| format!("{home}/.cache"));
    Accounts::standard(Some(std::path::Path::new(&cfg)), Some(std::path::Path::new(&cache)))
}

pub(crate) fn reset() {
    FLOW.with(|f| *f.borrow_mut() = Flow::None);
}

pub(crate) fn begin_add() {
    FLOW.with(|f| *f.borrow_mut() = Flow::Add(Form::default()));
}

pub(crate) fn form() -> Option<Form> {
    FLOW.with(|f| match &*f.borrow() { Flow::Add(a) => Some(a.clone()), _ => None })
}

pub(crate) fn removing() -> Option<String> {
    FLOW.with(|f| match &*f.borrow() { Flow::Remove(id) => Some(id.clone()), _ => None })
}

pub(crate) fn begin_remove(id: &str) {
    FLOW.with(|f| *f.borrow_mut() = Flow::Remove(id.to_string()));
}

pub(crate) fn cancel() {
    reset();
}

pub(crate) fn focus_field(i: u8) {
    FLOW.with(|f| if let Flow::Add(a) = &mut *f.borrow_mut() { a.focus = i.min(2); });
}

/// A typed character into the form. True when the form took it.
pub(crate) fn typing(c: char) -> bool {
    FLOW.with(|f| {
        let Flow::Add(a) = &mut *f.borrow_mut() else { return false };
        if c.is_control() { return true; }
        a.error = None;
        let s = match a.focus { 0 => &mut a.url, 1 => &mut a.user, _ => &mut a.password };
        if s.chars().count() < 256 { s.push(c); }
        true
    })
}

/// Backspace, Tab, Enter and Escape. True when the form took the key.
pub(crate) fn key(code: u32) -> bool {
    if removing().is_some() {
        if code == 1 { cancel(); return true; }
        return false;
    }
    if form().is_none() { return false; }
    match code {
        14 => FLOW.with(|f| if let Flow::Add(a) = &mut *f.borrow_mut() {
            a.error = None;
            match a.focus { 0 => { a.url.pop(); } 1 => { a.user.pop(); } _ => { a.password.pop(); } }
        }),
        15 => FLOW.with(|f| if let Flow::Add(a) = &mut *f.borrow_mut() { a.focus = (a.focus + 1) % 3; }),
        28 => { let _ = submit(); }
        1 => cancel(),
        _ => {}
    }
    true
}

/// Add the account: the server must accept the credentials first; a refusal names the reason and saves nothing.
pub(crate) fn submit() -> Result<String, String> {
    let Some(a) = form() else { return Err("No form is open.".into()) };
    match accounts().add(&a.url, &a.user, &a.password, &*secrets()) {
        Ok(acct) => {
            reset();
            Ok(format!("added {}", acct.id))
        }
        Err(e) => {
            let msg = e.message();
            FLOW.with(|f| if let Flow::Add(f) = &mut *f.borrow_mut() { f.error = Some(msg.clone()); });
            Err(msg)
        }
    }
}

/// Remove the account (the person chose whether the downloaded files go too).
pub(crate) fn remove(id: &str, delete_cache: bool) -> Result<String, String> {
    accounts().remove(id, delete_cache, &*secrets()).map_err(|e| e.to_string())?;
    reset();
    Ok(format!("removed {id}"))
}

/// Draw the section at (x, y) and return its height.
pub(super) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let danger = theme.token("danger").unwrap_or([255, 116, 121]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let mut cy = y;
    draw_section_header(buf, font, x, cy, "ONLINE ACCOUNTS", theme);
    cy += section_h();
    if let Some(id) = removing() {
        draw_card(buf, theme, x, cy, w, 2 * 36);
        draw_text(buf, font, x + 12, cy + 9, &format!("Remove {id}?"), theme.fg);
        draw_text(buf, font, x + 12, cy + 36 + 9, "Also delete the files already downloaded to this computer?", muted);
        cy += 2 * 36 + 12;
        let mut bx = x;
        for (label, act) in [("Remove and delete files", Act::OnlineRemove(id.clone(), true)), ("Remove, keep files", Act::OnlineRemove(id.clone(), false)), ("Cancel", Act::OnlineCancel)] {
            let bw = font.measure(label).ceil() as u32 + 32;
            sankasi_toolkit::controls::draw_button_body(buf, theme, bx, cy, bw as i32, 36);
            draw_text(buf, font, bx + 16, cy + 10, label, theme.fg);
            hits::add(bx, cy, bw, 36, act);
            bx += bw as i32 + 8;
        }
        return cy + 36 + 24 - y;
    }
    if let Some(a) = form() {
        let row_h = 36;
        draw_card(buf, theme, x, cy, w, 3 * row_h as u32);
        let label_w = 160;
        let fw = (w as i32 - label_w - 24).clamp(120, 420);
        let fx = x + w as i32 - 12 - fw;
        let fields: [(&str, String); 3] = [("Server address", a.url.clone()), ("User name", a.user.clone()), ("App password", "\u{2022}".repeat(a.password.chars().count()))];
        for (i, (label, shown)) in fields.iter().enumerate() {
            let ry = cy + i as i32 * row_h;
            draw_text(buf, font, x + 12, ry + (row_h - font.line_height().ceil() as i32) / 2, label, theme.fg);
            let focused = a.focus as usize == i;
            sankasi_toolkit::controls::draw_field_body(buf, theme, fx, ry + 4, fw, 28, focused);
            let shown = if font.measure(shown) > (fw - 20) as f32 { let mut t: String = shown.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect(); t.insert(0, '\u{2026}'); t } else { shown.clone() };
            draw_text(buf, font, fx + 10, ry + 4 + (28 - font.line_height().ceil() as i32) / 2, &shown, theme.fg);
            if focused {
                buf.fill_rect(fx + 10 + font.measure(&shown).ceil() as i32 + 1, ry + 8, 1, 20, accent);
            }
            hits::add(fx, ry + 4, fw as u32, 28, Act::OnlineField(i as u8));
        }
        cy += 3 * row_h + 8;
        if let Some(e) = &a.error {
            draw_text(buf, font, x + 12, cy, e, danger);
            cy += 20;
        }
        cy += 4;
        let add_w = font.measure("Add account").ceil() as u32 + 32;
        draw_button(buf, font, x, cy, add_w, "Add account", theme);
        hits::add(x, cy, add_w, 36, Act::OnlineSubmit);
        let cw = font.measure("Cancel").ceil() as i32 + 32;
        sankasi_toolkit::controls::draw_button_body(buf, theme, x + add_w as i32 + 8, cy, cw, 36);
        draw_text(buf, font, x + add_w as i32 + 24, cy + 10, "Cancel", theme.fg);
        hits::add(x + add_w as i32 + 8, cy, cw as u32, 36, Act::OnlineCancel);
        return cy + 36 + 24 - y;
    }
    let list = accounts().list();
    let rows = list.len().max(1) as i32;
    draw_card(buf, theme, x, cy, w, (rows * 36) as u32);
    if list.is_empty() {
        draw_text(buf, font, x + 12, cy + 9, "No online accounts", muted);
    }
    for (i, a) in list.iter().enumerate() {
        let ry = cy + i as i32 * 36;
        draw_text(buf, font, x + 12, ry + 9, &format!("{} \u{b7} {}", a.id, a.url), theme.fg);
        let label = "Remove";
        let bw = font.measure(label).ceil() as u32 + 24;
        draw_text(buf, font, x + w as i32 - 12 - bw as i32 + 12, ry + 9, label, danger);
        hits::add(x + w as i32 - 12 - bw as i32, ry + 2, bw, 32, Act::OnlineRemoveAsk(a.id.clone()));
    }
    cy += rows * 36 + 12;
    let add_label = "Add online account";
    let bw = font.measure(add_label).ceil() as u32 + 32;
    // BL4626: check capability; render proper disabled style with reason line when
    // online accounts are not available, instead of a broken-looking control.
    let cap = crate::host::capability::control_state("users", "online.add");
    match &cap {
        crate::host::capability::ControlState::Enabled => {
            // the secondary action: "Add User" in the Users pane is the primary one (look-and-feel section 4)
            draw_secondary_button(buf, font, x, cy, bw, add_label, theme);
            hits::add(x, cy, bw, 36, Act::OnlineAdd);
            cy + 36 + 24 - y
        }
        crate::host::capability::ControlState::Disabled { reason } => {
            sankasi_toolkit::controls::draw_button_disabled(buf, theme, x, cy, bw as i32, 36);
            sankasi_toolkit::typography::with_role_scaled(
                sankasi_toolkit::typography::Role::Headline,
                font.role_scale(),
                |f| draw_text(buf, f, x + 12, cy + 10, add_label, theme.mut_),
            );
            // BL4626: reason line below the disabled button explaining why it is unavailable.
            let reason_y = cy + 36 + 4;
            // BL4730: "warning" resolves to nothing in the light theme, leaving the
            // amber fallback unreadable on the light background; use the theme's warn.
            draw_text(buf, font, x, reason_y, reason.as_str(), theme.token("warn").unwrap_or(theme.warn));
            reason_y + 18 + 24 - y
        }
    }
}
