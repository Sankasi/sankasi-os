//! BL1587: pane-scoped failures (docs/design/settings-host.md section 10). Failure belongs to the pane, never the host.
//!
//! - A pane that panics while loading or drawing shows the failure in its own detail area; the sidebar and every
//!   other pane keep working.
//! - A slow pane's header comes from its declaration at once; only the body shows a loading state.
//! - A write the owner refuses puts the control back to its previous value, in the same call that reports why. There
//!   is no pending state.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// A pane's failure: which pane, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneFailure {
    pub pane: String,
    pub message: String,
}

impl std::fmt::Display for PaneFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "pane `{}` failed: {}", self.pane, self.message)
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "the pane stopped unexpectedly".to_string()
    }
}

/// Run a pane's code; a panic becomes that pane's failure instead of taking the host down.
pub fn guarded<T>(pane: &str, f: impl FnOnce() -> T) -> Result<T, PaneFailure> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|p| PaneFailure { pane: pane.to_string(), message: panic_message(p) })
}

/// The lines the detail area shows for a failed pane.
pub fn failure_lines(f: &PaneFailure) -> Vec<String> {
    vec![format!("{} could not be shown", f.pane), f.message.clone(), "The rest of Settings is unaffected.".to_string()]
}

/// Paint a failed pane's message in the detail area at (x, y). Returns the lines drawn.
pub fn draw_failure(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, f: &PaneFailure) -> Vec<String> {
    let lines = failure_lines(f);
    let fg = theme.token("fg_strong").unwrap_or(theme.fg);
    let muted = theme.token("fg_muted").unwrap_or(theme.fg);
    let step = font.line_height().round() as i32 + 6;
    for (i, line) in lines.iter().enumerate() {
        let baseline = y + i as i32 * step + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline, line, if i == 0 { fg } else { muted });
    }
    lines
}

/// Draw a pane's body; if it panics, show the failure in its place. Returns the failure, if any.
pub fn draw_guarded(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    pane: &str,
    body: impl FnOnce(&mut Renderer, &mut FontCache),
) -> Option<PaneFailure> {
    match guarded(pane, || body(&mut *buf, &mut *font)) {
        Ok(()) => None,
        Err(f) => {
            log::warn!("{f}");
            draw_failure(buf, theme, font, x, y, &f);
            Some(f)
        }
    }
}

/// What the header shows: declared, so it never waits on the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub title: String,
    pub symbol: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Body<T> {
    /// Scoped to the body: the header above is already real.
    Loading,
    Ready(T),
    Failed(PaneFailure),
}

/// One pane's load, running off the frame. The header is available at once.
pub struct PaneSession<T> {
    pub header: Header,
    pane: String,
    rx: Receiver<Result<T, PaneFailure>>,
    body: Body<T>,
}

impl<T: Send + 'static> PaneSession<T> {
    /// Start loading; returns immediately. A panic in `loader` becomes `Body::Failed`.
    pub fn begin(pane: &str, header: Header, loader: impl FnOnce() -> T + Send + 'static) -> PaneSession<T> {
        let (tx, rx) = channel();
        let name = pane.to_string();
        std::thread::spawn(move || {
            let r = guarded(&name, loader);
            let _ = tx.send(r);
        });
        PaneSession { header, pane: pane.to_string(), rx, body: Body::Loading }
    }

    /// A pane with nothing to load: ready at once, no worker (so the first frame is the pane, not a loading flash).
    pub fn ready(pane: &str, header: Header, value: T) -> PaneSession<T> {
        let (_tx, rx) = channel();
        PaneSession { header, pane: pane.to_string(), rx, body: Body::Ready(value) }
    }

    /// Advance to the loaded state if the pane has finished.
    pub fn poll(&mut self) -> &Body<T> {
        if matches!(self.body, Body::Loading) {
            match self.rx.try_recv() {
                Ok(Ok(v)) => self.body = Body::Ready(v),
                Ok(Err(f)) => self.body = Body::Failed(f),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.body = Body::Failed(PaneFailure { pane: self.pane.clone(), message: "the pane stopped before it finished loading".into() })
                }
            }
        }
        &self.body
    }
}

/// A control whose value is owned elsewhere. A refused write reverts it and says why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control<T: Clone> {
    pub value: T,
    /// Why the owner refused the last write; cleared by the next accepted write.
    pub error: Option<String>,
}

impl<T: Clone> Control<T> {
    pub fn new(value: T) -> Control<T> {
        Control { value, error: None }
    }

    /// Ask the owner to accept `new`. Accepted: the value changes. Refused: the value stays as it was and `error`
    /// carries the owner's reason, both settled before this returns, so the same frame shows both.
    pub fn write(&mut self, new: T, owner: impl FnOnce(&T) -> Result<(), String>) -> Result<(), String> {
        match owner(&new) {
            Ok(()) => {
                self.value = new;
                self.error = None;
                Ok(())
            }
            Err(why) => {
                self.error = Some(why.clone());
                Err(why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::declaration::PaneSet;
    use crate::host::ordering::Ordering;
    use crate::panels::Panel;
    use std::time::{Duration, Instant};

    fn quiet<T>(f: impl FnOnce() -> T) -> T {
        // a deliberate panic prints a backtrace line; keep the test output readable
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let r = f();
        std::panic::set_hook(prev);
        r
    }

    #[test]
    fn a_pane_that_panics_shows_its_error_in_the_detail_area_and_display_still_works() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(600, 300, 1.0);
        let bg = theme.token("window").unwrap_or(theme.panel);
        buf.clear(bg);
        let blank = buf.pixels().to_vec();

        // the fake pane panics while drawing
        let failure = quiet(|| draw_guarded(&mut buf, &theme, &mut font, 20, 20, "fake", |_, _| panic!("fake pane exploded on load")));
        let f = failure.expect("the panic is the pane's failure");
        assert_eq!(f.pane, "fake");
        assert!(f.message.contains("fake pane exploded on load"));
        assert_ne!(buf.pixels(), &blank[..], "the failure is painted in the detail area");
        assert!(failure_lines(&f).iter().any(|l| l.contains("fake pane exploded on load")));

        // the host survives: the sidebar order is intact and Display still draws
        let set = PaneSet::builtin();
        let order = Ordering::builtin().visible_order(&set, &|d| d.id.clone());
        assert!(order.contains(&"display".to_string()));
        let mut buf2 = Renderer::new_scaled_f(900, 700, 1.0);
        buf2.clear(bg);
        let blank2 = buf2.pixels().to_vec();
        let shown = draw_guarded(&mut buf2, &theme, &mut font, 20, 20, "display", |b, f| Panel::Display.draw_with_focus(b, &theme, f, 272, 16, 596, 0));
        assert!(shown.is_none(), "Display draws normally after another pane failed");
        assert_ne!(buf2.pixels(), &blank2[..]);
    }

    #[test]
    fn a_pane_that_panics_on_load_becomes_a_failed_body_not_a_dead_host() {
        let header = Header { title: "Fake".into(), symbol: "star".into() };
        let mut s = quiet(|| {
            let mut s: PaneSession<u8> = PaneSession::begin("fake", header.clone(), || panic!("load blew up"));
            let t = Instant::now();
            while matches!(s.poll(), Body::Loading) && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(5));
            }
            s
        });
        assert_eq!(s.header, header);
        match s.poll() {
            Body::Failed(f) => assert!(f.message.contains("load blew up")),
            other => panic!("expected a failed body, got {other:?}"),
        }
    }

    #[test]
    fn a_slow_pane_shows_its_header_at_once_and_a_body_scoped_loading_state() {
        let set = PaneSet::builtin();
        let d = set.get("display").unwrap();
        let header = Header { title: Panel::Display.label().to_string(), symbol: d.symbol.clone() };
        let t = Instant::now();
        let mut s = PaneSession::begin("display", header, || {
            std::thread::sleep(Duration::from_secs(2));
            42u32
        });
        let first_frame = t.elapsed();
        assert!(first_frame < Duration::from_millis(16), "header must not wait for the pane: {first_frame:?}");
        assert_eq!(s.header.title, "Display");
        assert_eq!(s.header.symbol, d.symbol);
        assert_eq!(*s.poll(), Body::Loading);
        let t = Instant::now();
        while matches!(s.poll(), Body::Loading) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(*s.poll(), Body::Ready(42));
    }

    #[test]
    fn a_refused_write_restores_the_previous_value_in_the_same_call_as_the_error() {
        let mut c = Control::new(true);
        let r = c.write(false, |_| Err("the owner is read-only".to_string()));
        assert_eq!(r, Err("the owner is read-only".to_string()));
        assert!(c.value, "value restored");
        assert_eq!(c.error.as_deref(), Some("the owner is read-only"));
        // an accepted write changes the value and clears the error
        assert!(c.write(false, |_| Ok(())).is_ok());
        assert!(!c.value);
        assert_eq!(c.error, None);
    }
}
