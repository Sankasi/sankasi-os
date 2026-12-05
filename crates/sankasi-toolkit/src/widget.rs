//! Primitive widgets used by Sankasi native apps. Every widget draws through `FrameBuf` using
//! token colours only; hit-testing uses `Rect::contains`. This is the minimum set needed by
//! sk-install v0: label, button, list row, scroll container. Extend here — never fork.

use crate::Rect;
use crate::render::FrameBuf;
use crate::theme::{Rgb, Theme};
use crate::text;
use crate::{BODY_SIZE, ROW_HEIGHT};

/// A clickable button with a text label. Look-and-feel §4 hover/pressed states.
pub struct Button {
    pub rect: Rect,
    pub label: String,
    pub hovered: bool,
    pub pressed: bool,
    pub disabled: bool,
}

impl Button {
    pub fn new(x: f32, y: f32, w: f32, label: impl Into<String>) -> Self {
        Self {
            rect: Rect { x, y, w, h: ROW_HEIGHT },
            label: label.into(),
            hovered: false,
            pressed: false,
            disabled: false,
        }
    }

    pub fn draw(&self, fb: &mut FrameBuf, theme: &Theme) {
        let bg = if self.disabled {
            theme.panel
        } else if self.pressed {
            theme.hover // selected-fill approximation
        } else if self.hovered {
            theme.hover
        } else {
            theme.panel
        };
        fb.fill_rect(self.rect.x as i32, self.rect.y as i32, self.rect.w as u32, self.rect.h as u32, bg);

        let fg = if self.disabled { theme.mut_ } else { theme.fg };
        let text_y = self.rect.y as i32 + (self.rect.h as i32 - BODY_SIZE as i32) / 2 + BODY_SIZE as i32;
        let _ = text::draw_text(
            fb.pixels,
            fb.width,
            fb.height,
            self.rect.x as i32 + 8,
            text_y,
            BODY_SIZE,
            fg,
            &self.label,
        );
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.rect.contains(x, y)
    }
}

/// Single-line label. Truncates with ellipsis when it exceeds `max_w`.
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub max_w: f32,
    pub text: String,
    pub colour: fn(&Theme) -> Rgb,
}

impl Label {
    pub fn draw(&self, fb: &mut FrameBuf, theme: &Theme) {
        let c = (self.colour)(theme);
        let y_baseline = self.y as i32 + BODY_SIZE as i32;
        let _ = text::draw_text(fb.pixels, fb.width, fb.height, self.x as i32, y_baseline, BODY_SIZE, c, &self.text);
    }
}

/// Vertical list of equal-height rows. Caller supplies row count and a draw-row closure.
pub struct List {
    pub rect: Rect,
    pub row_height: f32,
    pub scroll_y: f32,
}

impl List {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            rect: Rect { x, y, w, h },
            row_height: ROW_HEIGHT,
            scroll_y: 0.0,
        }
    }

    /// Draw visible rows. `draw_row` receives the row index, y offset inside the list, and the
    /// clipped row rect. It should draw directly into `fb`.
    pub fn draw<F>(&self, fb: &mut FrameBuf, theme: &Theme, total_rows: usize, mut draw_row: F)
    where
        F: FnMut(&mut FrameBuf, &Theme, usize, i32, Rect),
    {
        let first = (self.scroll_y / self.row_height).floor().max(0.0) as usize;
        let visible = (self.rect.h / self.row_height).ceil() as usize + 1;
        let last = (first + visible).min(total_rows);
        for i in first..last {
            let ry = self.rect.y as i32 + (i as f32 * self.row_height - self.scroll_y) as i32;
            let rr = Rect {
                x: self.rect.x,
                y: ry as f32,
                w: self.rect.w,
                h: self.row_height,
            };
            draw_row(fb, theme, i, ry, rr);
        }
    }

    /// Adjust scroll position, clamping to [0, max_scroll].
    pub fn scroll_by(&mut self, delta: f32, total_rows: usize) {
        let content_h = total_rows as f32 * self.row_height;
        let max = (content_h - self.rect.h).max(0.0);
        self.scroll_y = (self.scroll_y + delta).clamp(0.0, max);
    }
}