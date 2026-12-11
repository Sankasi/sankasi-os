//! BL3251: the "Unlock Keyring" prompt (docs/design/camera-settings-polkit-keyring.md Part 3): the polkit dialog's sheet (400 px, radius 20,
//! 24 px padding, `material.sheet`, e4, entering over `slow`), a 48 px accent keyring icon, the title and the explanation, a captioned
//! password field, the inline error (140 ms fade, no shake) and the buttons Cancel, Create New Keyring (ghost, danger label) and Unlock
//! (accent), right-aligned 8 px apart. Escape dismisses, Enter submits Unlock.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::WindowEvent;
use sankasi_ui::theme::Theme;

use crate::keyring::{run_submission, Focus, Keyring, KeyringDialog, Mode, Outcome};
use crate::layer::LayerWindow;
use crate::ui::{
    enter_frame, enter_progress, sheet_tint_alpha, text, to_argb_sheet, wrap, Fonts, BTN_GAP, BTN_H, FAST_MS, FIELD_H, HEAD_GAP, ICON, PAD, PANEL_W,
    RADIUS, SCRIM_ALPHA, SECTION_GAP,
};

type R = (i32, i32, i32, i32);

const MIN_BTN_W: i32 = 80;

#[derive(Debug, Clone)]
pub struct Layout {
    pub panel: R,
    pub icon: R,
    pub title: (i32, i32),
    pub body: Vec<(String, i32, i32)>,
    pub label: (i32, i32),
    pub field: R,
    pub status_y: i32,
    pub cancel: R,
    /// only in the first step
    pub create_new: Option<R>,
    pub primary: R,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Cancel,
    CreateNew,
    Primary,
    Field,
}

pub fn compute(fonts: &Fonts, d: &KeyringDialog, w: u32, h: u32) -> Layout {
    let inner = PANEL_W - 2 * PAD;
    let mut y = PAD;
    let title_y = y + (ICON - 24) / 2;
    y += ICON + SECTION_GAP;
    let body = wrap(&fonts.body, d.body(), inner as f32, 5);
    let body_y = y;
    y += body.len() as i32 * 18 + SECTION_GAP;
    let label_y = y;
    y += 16 + 4;
    let field_y = y;
    y += FIELD_H;
    let status_y = y + 4;
    if d.error.is_some() || d.busy {
        y += 4 + 16;
    }
    y += 8;
    let btn_y = y;
    let total = btn_y + BTN_H + PAD;
    let px = ((w as i32 - PANEL_W) / 2).max(0);
    let py = ((h as i32 - total) / 2).max(0);
    let bw = |s: &str| MIN_BTN_W.max(fonts.button.measure(s) as i32 + 32);
    let right = px + PANEL_W - PAD;
    let pw = bw(d.primary_label());
    let primary = (right - pw, py + btn_y, pw, BTN_H);
    // BL3523: SyncPassword mode hides Create New Keyring — the user already
    // chose to keep their secrets by entering the old password.
    let (create_new, left_edge) = if d.mode == Mode::Update {
        let cw = bw("Create New Keyring");
        let r = (primary.0 - BTN_GAP - cw, py + btn_y, cw, BTN_H);
        (Some(r), r.0)
    } else {
        (None, primary.0)
    };
    let kw = bw("Cancel");
    let cancel = (left_edge - BTN_GAP - kw, py + btn_y, kw, BTN_H);
    Layout {
        panel: (px, py, PANEL_W, total),
        icon: (px + PAD, py + PAD, ICON, ICON),
        title: (px + PAD + ICON + HEAD_GAP, py + title_y),
        body: body.into_iter().enumerate().map(|(i, l)| (l, px + PAD, py + body_y + i as i32 * 18)).collect(),
        label: (px + PAD, py + label_y),
        field: (px + PAD, py + field_y, inner, FIELD_H),
        status_y: py + status_y,
        cancel,
        create_new,
        primary,
    }
}

fn inside(r: R, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

pub fn hit_test(l: &Layout, x: i32, y: i32) -> Option<Hit> {
    if inside(l.cancel, x, y) {
        Some(Hit::Cancel)
    } else if l.create_new.is_some_and(|r| inside(r, x, y)) {
        Some(Hit::CreateNew)
    } else if inside(l.primary, x, y) {
        Some(Hit::Primary)
    } else if inside(l.field, x, y) {
        Some(Hit::Field)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UiState {
    pub hover: Option<Hit>,
    pub hover_t: f32,
    pub kbd: bool,
    pub error_alpha: f32,
}

impl UiState {
    pub fn settled() -> Self {
        UiState { hover: None, hover_t: 1.0, kbd: false, error_alpha: 1.0 }
    }
}

pub fn draw(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, d: &KeyringDialog, l: &Layout) {
    draw_state(buf, theme, fonts, d, l, &UiState::settled());
}

pub fn draw_state(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, d: &KeyringDialog, l: &Layout, st: &UiState) {
    let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let secondary = theme.token("text_secondary").or_else(|| theme.token("mut")).unwrap_or(theme.mut_);
    let muted = theme.token("text_muted").or_else(|| theme.token("faint")).unwrap_or(secondary);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let hover_c = theme.token("hover").unwrap_or(theme.hover);
    let danger = theme.token("danger").unwrap_or([0xE8, 0x94, 0x94]);
    let (accent, accent_fg, fg) = (theme.accent, theme.accent_fg, theme.fg);
    buf.clear([0, 0, 0]);
    let (px, py, pw, ph) = l.panel;
    buf.fill_rounded_rect(px, py, pw as u32, ph as u32, RADIUS, border);
    buf.fill_rounded_rect(px + 1, py + 1, (pw - 2) as u32, (ph - 2) as u32, RADIUS - 1, popover);
    // the 48 px keyring icon in `accent`: a lock in a rounded well
    let (ix, iy, iw, ih) = l.icon;
    buf.fill_rounded_rect(ix, iy, iw as u32, ih as u32, 12, accent);
    buf.fill_rect(ix + 17, iy + 9, 3, 12, accent_fg);
    buf.fill_rect(ix + 28, iy + 9, 3, 12, accent_fg);
    buf.fill_rect(ix + 17, iy + 9, 14, 3, accent_fg);
    buf.fill_rounded_rect(ix + 13, iy + 21, 22, 17, 4, accent_fg);
    buf.fill_circle(ix + 24, iy + 28, 3, accent);
    text(buf, &mut fonts.title, l.title.0, l.title.1, d.title(), fg);
    for (line, x, y) in &l.body {
        text(buf, &mut fonts.body, *x, *y, line, secondary);
    }
    // the caption above the field, the field with its placeholder, dots and ring
    text(buf, &mut fonts.detail, l.label.0, l.label.1, d.label(), muted);
    let (fx, fy, fw, fh) = l.field;
    buf.fill_rounded_rect(fx, fy, fw as u32, fh as u32, 10, border);
    buf.fill_rounded_rect(fx + 1, fy + 1, (fw - 2) as u32, (fh - 2) as u32, 9, popover);
    let dots = d.typed_len().min(((fw - 40) / 14).max(1) as usize);
    if d.typed_len() == 0 {
        text(buf, &mut fonts.body, fx + 14, fy + (fh - 18) / 2, d.placeholder(), muted);
    }
    for i in 0..dots {
        buf.fill_rounded_rect(fx + 14 + i as i32 * 14, fy + fh / 2 - 4, 8, 8, 4, fg);
    }
    if d.focus() == Focus::Field && !d.busy {
        buf.fill_rect(fx + 14 + dots as i32 * 14, fy + 9, 1, (fh - 18) as u32, accent);
    }
    if d.focus() == Focus::Field && d.outcome().is_none() {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, fx as f32, fy as f32, fw as f32, fh as f32, 9.0, theme);
    }
    if let Some(e) = &d.error {
        text(buf, &mut fonts.detail, px + PAD, l.status_y, e, sankasi_toolkit::anim::mix(popover, danger, st.error_alpha));
    } else if d.busy {
        text(buf, &mut fonts.detail, px + PAD, l.status_y, "Checking\u{2026}", secondary);
    }
    // the buttons: ghosts with a border, the primary in accent
    let ghost = |buf: &mut Renderer, fonts: &mut Fonts, r: R, label: &str, color: [u8; 3], hit: Hit| {
        buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 10, border);
        let base = if st.hover == Some(hit) { sankasi_toolkit::anim::mix(popover, hover_c, st.hover_t) } else { popover };
        buf.fill_rounded_rect(r.0 + 1, r.1 + 1, (r.2 - 2) as u32, (r.3 - 2) as u32, 9, base);
        let tw = fonts.button.measure(label) as i32;
        text(buf, &mut fonts.button, r.0 + (r.2 - tw) / 2, r.1 + (r.3 - 16) / 2, label, color);
    };
    ghost(buf, fonts, l.cancel, "Cancel", action, Hit::Cancel);
    if let Some(r) = l.create_new {
        ghost(buf, fonts, r, "Create New Keyring", danger, Hit::CreateNew);
    }
    let enabled = d.typed_len() > 0 && !d.busy;
    let accent_hover = theme.token("accent_hover").unwrap_or_else(|| sankasi_toolkit::anim::mix(accent, [255, 255, 255], 0.12));
    let base = if st.hover == Some(Hit::Primary) { sankasi_toolkit::anim::mix(accent, accent_hover, st.hover_t) } else { accent };
    let r = l.primary;
    buf.fill_rounded_rect(r.0, r.1, r.2 as u32, r.3 as u32, 10, if enabled { base } else { border });
    let label = d.primary_label();
    let tw = fonts.button.measure(label) as i32;
    text(buf, &mut fonts.button, r.0 + (r.2 - tw) / 2, r.1 + (r.3 - 16) / 2, label, if enabled { accent_fg } else { muted });
    if st.kbd && d.outcome().is_none() {
        let ring = match d.focus() {
            Focus::Create => l.create_new,
            Focus::Unlock => Some(l.primary),
            Focus::Cancel => Some(l.cancel),
            Focus::Field => None,
        };
        if let Some(r) = ring {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 9.0, theme);
        }
    }
}

/// Show the prompt and return how it ended. `keyring` is asked off the UI thread.
pub fn run_prompt(keyring: Arc<dyn Keyring + Send + Sync>) -> Outcome {
    let mut dialog = KeyringDialog::new();
    let mut window = match LayerWindow::new("sankasi-keyring-prompt") {
        Ok(w) => w,
        Err(e) => {
            log::error!("cannot open the prompt overlay: {e}");
            return Outcome::Dismissed;
        }
    };
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(1, 1);
    let (tx, rx) = std::sync::mpsc::channel::<(Mode, Result<(), crate::keyring::UnlockError>)>();
    let mut pointer = (0i32, 0i32);
    let mut layout: Option<Layout> = None;
    let (mut hover, mut hover_since, mut kbd, mut first) = (None::<Hit>, Instant::now(), true, true);
    let submit = |d: &mut KeyringDialog| {
        if let Some((mode, pw)) = d.submit() {
            let (k, tx) = (keyring.clone(), tx.clone());
            std::thread::spawn(move || {
                let _ = tx.send((mode, run_submission(k.as_ref(), mode, &pw)));
            });
        }
    };
    while dialog.outcome().is_none() && !window.is_closed() {
        let theme = sankasi_ui::theme::current_theme();
        let now = Instant::now();
        let animating = !theme.reduce_motion
            && (now.saturating_duration_since(dialog.opened) < Duration::from_millis(crate::ui::ENTER_MS)
                || dialog.error_at.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(FAST_MS))
                || (hover.is_some() && now.saturating_duration_since(hover_since) < Duration::from_millis(FAST_MS)));
        let events = window.wait_events(if animating { 16 } else { 200 });
        let mut redraw = first || events.is_empty() || animating;
        first = false;
        while let Ok((mode, r)) = rx.try_recv() {
            dialog.finish(mode, r);
            redraw = true;
        }
        for ev in &events {
            redraw |= buf.press.event(ev);
            match ev {
                WindowEvent::Resized { .. } | WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Closed => dialog.dismiss(),
                WindowEvent::TextInput { text } => dialog.type_text(text),
                WindowEvent::Key { keycode, pressed: true, modifiers, .. } => {
                    kbd = true;
                    match *keycode {
                        1 => dialog.dismiss(),
                        14 => dialog.backspace(),
                        15 => {
                            if modifiers.shift {
                                dialog.tab_backward()
                            } else {
                                dialog.tab_forward()
                            }
                        }
                        28 | 96 => match dialog.focus() {
                            Focus::Create => dialog.start_create(),
                            Focus::Cancel => dialog.dismiss(),
                            // Enter in the field and on Unlock submits
                            Focus::Field | Focus::Unlock => submit(&mut dialog),
                        },
                        _ => {}
                    }
                    redraw = true;
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    let h = layout.as_ref().and_then(|l| hit_test(l, pointer.0, pointer.1));
                    if h != hover {
                        hover = h;
                        hover_since = Instant::now();
                        redraw = true;
                    }
                }
                WindowEvent::PointerButton { button: 0x110, pressed: true } => {
                    kbd = false;
                    if let Some(l) = &layout {
                        match hit_test(l, pointer.0, pointer.1) {
                            Some(Hit::Cancel) => dialog.dismiss(),
                            Some(Hit::CreateNew) => dialog.start_create(),
                            Some(Hit::Primary) => submit(&mut dialog),
                            Some(Hit::Field) => dialog.focus_index = 0,
                            None => {}
                        }
                    }
                    redraw = true;
                }
                _ => {}
            }
        }
        if redraw && dialog.outcome().is_none() {
            let (w, h) = window.size();
            if w > 0 && h > 0 {
                if buf.size() != (w, h) {
                    buf.resize(w, h);
                }
                let l = compute(&fonts, &dialog, w, h);
                let now = Instant::now();
                let st = UiState {
                    hover,
                    hover_t: if theme.reduce_motion { 1.0 } else { (now.saturating_duration_since(hover_since).as_millis() as f32 / FAST_MS as f32).clamp(0.0, 1.0) },
                    kbd,
                    error_alpha: dialog.error_alpha(now, theme.reduce_motion),
                };
                draw_state(&mut buf, &theme, &mut fonts, &dialog, &l, &st);
                let popover = theme.token("popover").or_else(|| theme.token("raised")).unwrap_or(theme.panel);
                // BL5174: declare a frosted card region for the dialog panel so the compositor draws
                // material 4 (card glass) under it. The panel's background pixels are left transparent
                // by to_argb_sheet where the scrim is not drawn, letting the card material show through.
                if window.vibrancy_supported() {
                    let (px, py, pw, ph) = l.panel;
                    window.set_vibrancy(&[(px, py, pw as u32, ph as u32, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
                }
                let settled = to_argb_sheet(buf.pixels(), w, l.panel, popover, sheet_tint_alpha(theme.dark), SCRIM_ALPHA);
                window.present(&enter_frame(&settled, w, h, l.panel, enter_progress(now.saturating_duration_since(dialog.opened), theme.reduce_motion)));
                layout = Some(l);
            }
        }
    }
    dialog.outcome().unwrap_or(Outcome::Dismissed)
}
