//! BL570: one modal renderer and geometry shared by input and focus routing.
use crate::state::{InstallState, StoreState};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

pub type Rect = (i32, i32, i32, i32);
pub struct Geometry {
    pub card: Rect,
    pub cancel: Rect,
    pub install: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub rows: usize,
}

pub fn geometry(w: u32, h: u32, count: usize) -> Geometry {
    let cw = (w as i32 - 32).clamp(280, 560);
    let desired = 248 + count.clamp(1, 9) as i32 * 26;
    let ch = (h as i32 - 32).clamp(280, desired.max(280));
    let (x, y) = ((w as i32 - cw) / 2, (h as i32 - ch) / 2);
    Geometry {
        card: (x, y, cw, ch),
        cancel: (x + cw - 244, y + ch - 58, 100, 34),
        install: (x + cw - 134, y + ch - 58, 110, 34),
        prev: (x + 24, y + ch - 140, 80, 24),
        next: (x + cw - 104, y + ch - 140, 80, 24),
        rows: ((ch - 248) / 26).max(1) as usize,
    }
}

pub fn normalize(values: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        let cleaned: String = value.chars().filter(|c| !c.is_control()).collect();
        let cleaned = cleaned.trim().to_string();
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
        }
    }
    out
}

pub fn label(value: &str) -> String {
    match value {
        "network" => "Network — access the internet".into(),
        "camera" => "Camera — capture photos or video".into(),
        "filesystem" => "Filesystem — read or write files".into(),
        other => other.into(),
    }
}

fn text(
    buf: &mut Renderer,
    font: &mut FontCache,
    x: i32,
    y: i32,
    value: &str,
    width: i32,
    colour: [u8; 3],
) {
    let mut shown = value.to_string();
    if font.measure(&shown) > width as f32 {
        while !shown.is_empty() && font.measure(&format!("{shown}…")) > width as f32 {
            shown.pop();
        }
        shown.push('…');
    }
    sankasi_toolkit::text::draw_text_baseline(
        buf,
        font,
        x,
        y + font.ascent().round() as i32,
        &shown,
        colour,
    );
}

pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState) {
    let InstallState::PermissionsReview {
        app_id,
        permissions,
    } = &state.install_state
    else {
        return;
    };
    let (w, h) = buf.size();
    state.permissions_height.set(h);
    for p in buf.pixels_mut() {
        *p = (((*p >> 16) & 255) * 45 / 100 << 16)
            | (((*p >> 8) & 255) * 45 / 100 << 8)
            | ((*p & 255) * 45 / 100);
    }
    let g = geometry(w, h, permissions.len());
    let (x, y, cw, ch) = g.card;
    let bg = sankasi_toolkit::controls::raised(theme);
    buf.fill_rounded_rect(x, y, cw as u32, ch as u32, 16, theme.line);
    buf.fill_rounded_rect(x + 1, y + 1, (cw - 2) as u32, (ch - 2) as u32, 15, bg);
    text(
        buf,
        font,
        x + 24,
        y + 20,
        "Review app permissions",
        cw - 48,
        theme.fg,
    );
    text(buf, font, x + 24, y + 46, app_id, cw - 48, theme.mut_);
    let intro = if state.permissions_loading {
        "Reading declared permissions…"
    } else if permissions.is_empty() {
        "No permissions declared in the metadata."
    } else {
        "This app declares the following access:"
    };
    text(buf, font, x + 24, y + 76, intro, cw - 48, theme.fg);
    let first = state
        .permissions_scroll
        .min(permissions.len().saturating_sub(1));
    for (row, permission) in permissions.iter().skip(first).take(g.rows).enumerate() {
        text(
            buf,
            font,
            x + 24,
            y + 104 + row as i32 * 26,
            &label(permission),
            cw - 48,
            theme.fg,
        );
    }
    if permissions.len() > g.rows {
        for (r, word) in [(g.prev, "Previous"), (g.next, "More")] {
            crate::design::button_themed(buf, theme, font, r.0, r.1, r.2, r.3, word, theme.hover, theme.fg);
        }
        let range = format!(
            "{}–{} of {}",
            first + 1,
            (first + g.rows).min(permissions.len()),
            permissions.len()
        );
        text(
            buf,
            font,
            x + 120,
            y + ch - 136,
            &range,
            cw - 240,
            theme.mut_,
        );
    }
    text(
        buf,
        font,
        x + 24,
        y + ch - 100,
        "Declarations do not restrict the app's access.",
        cw - 48,
        theme.mut_,
    );
    for (r, word, colour, fg) in [
        (g.cancel, "Cancel", theme.hover, theme.fg),
        (
            g.install,
            if state.permissions_loading {
                "Reading…"
            } else {
                "Install"
            },
            if state.permissions_loading {
                theme.hover
            } else {
                theme.accent
            },
            if state.permissions_loading {
                theme.mut_
            } else {
                theme.accent_fg
            },
        ),
    ] {
        crate::design::button_themed(buf, theme, font, r.0, r.1, r.2, r.3, word, colour, fg);
    }
}
