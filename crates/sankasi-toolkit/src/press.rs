//! Per-renderer pointer capture for immediate, crisp pressed-state feedback.
//! Capture starts at the left-button origin, cancels visually outside the same
//! rectangle, and clears on release/close/resize. No hover tween delays the fill.
use crate::{interaction::State, window::WindowEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Press {
    pointer: Option<(f64, f64)>,
    origin: Option<(f64, f64)>,
}
impl Press {
    pub fn event(&mut self, event: &WindowEvent) -> bool {
        let previous = (self.pointer, self.origin);
        let before = self.pointer;
        match event {
            WindowEvent::PointerMotion { x, y } => self.pointer = Some((*x, *y)),
            WindowEvent::PointerButton {
                button: 0x110,
                pressed,
            } => {
                self.origin = if *pressed { self.pointer } else { None };
            }
            WindowEvent::PointerLeave | WindowEvent::Closed => {
                self.origin = None;
                self.pointer = None;
            }
            WindowEvent::Resized { .. } => self.origin = None,
            _ => {}
        }
        // Pointer location is always retained, but idle motion alone need not
        // repaint an entire app. Existing hover handlers still decide that.
        // BL4410: the pointer crossing a hover-aware element's edge repaints (its hover fill fades in or out)
        previous.1 != self.origin
            || crate::hover::crossed(before, self.pointer)
            || (self.origin.is_some() && previous.0 != self.pointer)
            || (matches!(event, WindowEvent::PointerLeave) && previous.0.is_some())
    }
    /// BL4410: no pointer over the window and no button held (also a renderer the app never fed the window's events).
    pub fn is_idle(&self) -> bool {
        self.pointer.is_none() && self.origin.is_none()
    }
    pub fn state(&self, (x, y, w, h): (i32, i32, i32, i32)) -> State {
        let inside = |point: Option<(f64, f64)>| {
            point.is_some_and(|(px, py)| {
                w > 0
                    && h > 0
                    && px >= x as f64
                    && py >= y as f64
                    && px < (x + w) as f64
                    && py < (y + h) as f64
            })
        };
        let hovered = inside(self.pointer);
        State {
            hovered,
            pressed: hovered && inside(self.origin),
            ..State::default()
        }
    }
    /// Copy input into a scratch buffer whose origin is (x,y) in its parent.
    pub fn translated(self, x: i32, y: i32) -> Self {
        let shift = |p: Option<(f64, f64)>| p.map(|(px, py)| (px - x as f64, py - y as f64));
        Self {
            pointer: shift(self.pointer),
            origin: shift(self.origin),
        }
    }
}

/// BL4410: the window follows its pointer through `events`; when it crosses the edge of a control that shows a hover, the button changes,
/// or a hover fade is running at `now`, the app is asked for a frame (a `RedrawNeeded`), so the hover shows and fades without another event.
pub(crate) fn follow(press: &mut Press, events: &mut Vec<WindowEvent>, now: std::time::Instant) {
    let mut repaint = false;
    for e in events.iter() {
        repaint |= press.event(e);
    }
    repaint |= crate::hover::animating(now);
    if repaint && !events.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)) {
        events.push(WindowEvent::RedrawNeeded);
    }
}

/// BL4410: hand the window's pointer to the app's renderer (`app`) unless the app feeds that renderer the events itself: a renderer that is
/// idle (never fed) or still holds what was lent last frame (`lent`) takes the window's; one the app moved on its own is left alone.
pub(crate) fn lend(app: &mut Press, window: Press, lent: &mut Press) {
    if app.is_idle() || *app == *lent {
        *app = window;
        *lent = window;
    }
}

/// Preserve a custom button's geometry while sharing its pressed colour rule.
/// Primary actions retain §4's explicit accent_press exception.
pub fn fill(
    buf: &crate::render::Renderer,
    theme: &crate::Theme,
    rect: (i32, i32, i32, i32),
    idle: [u8; 3],
    primary: bool,
) -> [u8; 3] {
    if !buf.press.state(rect).pressed {
        return idle;
    }
    theme
        .token(if primary { "accent_press" } else { "selected" })
        .unwrap_or(idle)
}

/// Paint the neutral pressed face before a custom button draws its ink.
pub fn draw(
    buf: &mut crate::render::Renderer,
    theme: &crate::Theme,
    rect: (i32, i32, i32, i32),
    radius: u32,
) {
    if buf.press.state(rect).pressed {
        let (x, y, w, h) = rect;
        buf.fill_rounded_rect(
            x,
            y,
            w.max(0) as u32,
            h.max(0) as u32,
            radius,
            theme.token("selected").unwrap_or(theme.hover),
        );
    }
}

/// Labels on a neutral selected face use its paired foreground role.
pub fn ink(
    buf: &crate::render::Renderer,
    theme: &crate::Theme,
    rect: (i32, i32, i32, i32),
    idle: [u8; 3],
) -> [u8; 3] {
    if buf.press.state(rect).pressed {
        theme.token("selected_fg").unwrap_or(theme.fg)
    } else {
        idle
    }
}
