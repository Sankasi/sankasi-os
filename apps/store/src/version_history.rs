//! BL545: a bounded, scrollable history; each version expands independently.
use crate::store_core::appstream::Release;
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_top, FontCache},
};
use sankasi_ui::theme::Theme;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
};
pub type Rect = (i32, i32, i32, i32);
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Toggle(usize),
    Scroll(i32),
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
    pub label: String,
}
pub struct History {
    pub expanded: BTreeSet<usize>,
    pub scroll: Cell<i32>,
    pub max_scroll: Cell<i32>,
    pub viewport: Cell<Rect>,
    pub hits: RefCell<Vec<Hit>>,
}
impl Default for History {
    fn default() -> Self {
        Self {
            expanded: [0].into_iter().collect(),
            scroll: Cell::new(0),
            max_scroll: Cell::new(0),
            viewport: Cell::new((0, 0, 0, 0)),
            hits: Default::default(),
        }
    }
}
impl History {
    pub fn clear_hits(&self) {
        self.hits.borrow_mut().clear();
        self.viewport.set((0, 0, 0, 0));
    }
    pub fn scroll_by(&mut self, dy: i32) -> bool {
        let before = self.scroll.get();
        self.scroll
            .set(before.saturating_add(dy).clamp(0, self.max_scroll.get()));
        before != self.scroll.get()
    }

    pub fn click(&mut self, x: i32, y: i32) -> bool {
        let action = self
            .hits
            .borrow()
            .iter()
            .find(|h| crate::browse_model::in_rect(h.rect, x, y))
            .map(|h| h.action.clone());
        match action {
            Some(Action::Toggle(i)) => {
                if !self.expanded.remove(&i) {
                    self.expanded.insert(i);
                }
                true
            }
            Some(Action::Scroll(dy)) => self.scroll_by(dy),
            None => false,
        }
    }
}
// Preserve paragraph boundaries and every character of overlong words; release
// notes are never ellipsised or limited to the first three lines.
fn wrap(font: &FontCache, text: &str, width: i32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if font.measure(&candidate) <= width as f32 {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for ch in word.chars() {
                let candidate = format!("{line}{ch}");
                if !line.is_empty() && font.measure(&candidate) > width as f32 {
                    out.push(std::mem::take(&mut line));
                }
                line.push(ch);
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}
fn text(r: &mut Renderer, font: &mut FontCache, x: i32, y: i32, value: &str, color: [u8; 3]) {
    draw_text_top(r, font, x, y, value, color);
}
/// Returns the next content y. The hit registry uses the visible, clipped
/// rectangles, shared by pointer and keyboard activation.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    width: i32,
    bottom: i32,
    history: &History,
    releases: &[Release],
) -> i32 {
    history.clear_hits();
    if releases.is_empty() {
        history.max_scroll.set(0);
        history.scroll.set(0);
        return y;
    }
    let (muted, secondary) = crate::design::tones(theme);
    text(buf, font, x, y, "VERSION HISTORY", muted);
    let inner_w = (width - 24).max(1);
    let rows: Vec<_> = releases
        .iter()
        .enumerate()
        .map(|(i, rel)| {
            let line_h = font
                .metrics_for(&rel.description)
                .line_height
                .ceil()
                .max(18.0) as i32;
            let notes = if history.expanded.contains(&i) {
                wrap(
                    font,
                    if rel.description.trim().is_empty() {
                        "No release notes provided."
                    } else {
                        &rel.description
                    },
                    inner_w - 28,
                )
            } else {
                vec![]
            };
            let h = 32
                + if notes.is_empty() {
                    0
                } else {
                    notes.len() as i32 * line_h + 12
                };
            (notes, h, line_h)
        })
        .collect();
    let total: i32 = rows.iter().map(|r| r.1).sum();
    let view_h = total.min(220).min((bottom - y - 60).max(32));
    let max = (total - view_h).max(0);
    history.max_scroll.set(max);
    let scroll = history.scroll.get().clamp(0, max);
    history.scroll.set(scroll);
    if max > 0 {
        let step = 160.min((view_h - 32).max(4));
        for (bx, label, dy, enabled) in [
            (x + width - 64, "↑", -step, scroll > 0),
            (x + width - 30, "↓", step, scroll < max),
        ] {
            text(
                buf,
                font,
                bx + 6,
                y,
                label,
                if enabled { theme.fg } else { muted },
            );
            if enabled {
                history.hits.borrow_mut().push(Hit {
                    rect: (bx, y - 4, 28, 28),
                    action: Action::Scroll(dy),
                    label: if dy < 0 {
                        "Scroll history up"
                    } else {
                        "Scroll history down"
                    }
                    .into(),
                });
            }
        }
    }
    let card_y = y + 28;
    crate::design::card(buf, theme, x, card_y, width, view_h + 16, 0.0);
    let (vx, vy) = (x + 12, card_y + 8);
    history.viewport.set((vx, vy, inner_w, view_h));
    let mut pane = Renderer::new_scaled_f(inner_w as u32, view_h.max(1) as u32, buf.scale_f());
    pane.clear(sankasi_toolkit::controls::raised(theme));
    let mut cy = -scroll;
    for (i, (release, (notes, h, line_h))) in releases.iter().zip(rows).enumerate() {
        let expanded = history.expanded.contains(&i);
        let mut title = format!("v{}", release.version);
        if !release.date.is_empty() {
            title.push_str(&format!(" — {}", release.date));
        }
        if !release.release_type.is_empty() && release.release_type != "stable" {
            title.push_str(&format!(" ({})", release.release_type));
        }
        let title = crate::design::wrap_lines(font, &title, inner_w - 28, 1).join("");
        if cy + 32 > 0 && cy < view_h {
            // Font-independent disclosure chevrons; uncommon triangle glyphs
            // are missing in some of the Store's fallback font configurations.
            for step in 0..=8 {
                let d = step as f32 * 0.5;
                let (ax, ay, bx, by) = if expanded {
                    (
                        4.0 + d,
                        cy as f32 + 14.0 + d,
                        12.0 - d,
                        cy as f32 + 14.0 + d,
                    )
                } else {
                    (
                        6.0 + d,
                        cy as f32 + 12.0 + d,
                        10.0 - d,
                        cy as f32 + 16.0 + d,
                    )
                };
                sankasi_toolkit::controls::aa_circle(&mut pane, ax, ay, 0.8, theme.fg);
                sankasi_toolkit::controls::aa_circle(&mut pane, bx, by, 0.8, theme.fg);
            }
            text(&mut pane, font, 20, cy + 7, &title, theme.fg);
        }
        let top = cy.max(0);
        let bottom = (cy + 32).min(view_h);
        if bottom > top {
            history.hits.borrow_mut().push(Hit {
                rect: (vx, vy + top, inner_w, bottom - top),
                action: Action::Toggle(i),
                label: format!(
                    "{} version {}",
                    if expanded { "Collapse" } else { "Expand" },
                    release.version
                ),
            });
        }
        for (line, note) in notes.iter().enumerate() {
            let ny = cy + 32 + line as i32 * line_h;
            if ny + line_h > 0 && ny < view_h {
                text(&mut pane, font, 24, ny, note, secondary);
            }
        }
        cy += h;
        if i + 1 < releases.len() {
            pane.fill_rect(0, cy - 1, inner_w as u32, 1, theme.line);
        }
    }
    // Copy a clipped inner viewport. It sits inside the rounded card's padding,
    // so its square buffer cannot overwrite the outer corners or neighbours.
    let (pw, ph) = pane.size_px();
    let (bw, bh) = buf.size_px();
    let (dx, dy) = (buf.px(vx), buf.px(vy));
    for sy in 0..ph as i32 {
        let ty = dy + sy;
        if ty < 0 || ty >= bh as i32 {
            continue;
        }
        let left = dx.max(0);
        let right = (dx + pw as i32).min(bw as i32);
        if right <= left {
            continue;
        }
        let src = sy as usize * pw as usize + (left - dx) as usize;
        let dst = ty as usize * bw as usize + left as usize;
        buf.pixels_mut()[dst..dst + (right - left) as usize]
            .copy_from_slice(&pane.pixels()[src..src + (right - left) as usize]);
    }
    if max > 0 {
        let thumb = (view_h * view_h / total).max(16);
        let ty = vy + (view_h - thumb) * scroll / max;
        buf.fill_rounded_rect(x + width - 6, ty, 3, thumb as u32, 1, muted);
    }
    card_y + view_h + 32
}
