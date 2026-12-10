//! BL3526: Settings > Biometrics (docs/design/fingerprint-biometrics.md section 2, design). The reader's state, the enrolled fingers with Remove,
//! the inline Add fingerprint flow (idle, scanning, success, failure) and the Use fingerprint to unlock switch, through fprintd
//! (`sankasi-fprint`; tests use its fake). The host draws the pane's title and summary; this draws the body: flat rows on the pane surface.
//!
//! fprintd cannot delete a single finger, so Remove removes every print (the row says so in its accessible name and the list empties).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::{draw_text, hits, hits::Act, toggle_slot, CONTROL_ROW_HEIGHT};
use sankasi_fprint::{finger_label, next_free_finger, EnrollEvent, Fprint, Fprintd, Reader, Session};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Touches an enrolment needs (fprintd reports the real number per device; five is what most sensors ask for).
pub const STAGES: u32 = 5;
/// spec 2.3.2: "Removed" stays this long before the row goes.
pub const REMOVED_MS: u64 = 600;
/// spec 2.3.3: the success state is held this long.
pub const SUCCESS_MS: u64 = 1200;
/// spec section 3: sub-state changes crossfade over fast.
pub const FADE_MS: u64 = 140;
/// how often the reader is looked at again while the pane shows (a reader plugged in appears)
const READER_POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
pub enum Enroll {
    Idle,
    Scanning { passed: u32 },
    Success,
    Failure(String),
}

struct Bio {
    fp: Arc<dyn Fprint>,
    user: String,
    reader: Reader,
    enrolled: Vec<String>,
    /// fingers just removed: (id, when); shown as "Removed" for 600 ms
    removed: Vec<(String, Instant)>,
    enroll: Enroll,
    enroll_since: Instant,
    previous: Enroll,
    session: Option<Session<EnrollEvent>>,
    unlock: bool,
    loaded_at: Option<Instant>,
    /// the clock a test sets (None: the real one)
    clock: Option<Instant>,
}

fn user() -> String {
    std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "root".into())
}

fn default_backend() -> Arc<dyn Fprint> {
    match std::env::var("SANKASI_FPRINT_BUS") {
        Ok(a) if !a.is_empty() => Arc::new(Fprintd::on_bus(&a)),
        _ => Arc::new(Fprintd::system()),
    }
}

impl Bio {
    fn new() -> Self {
        Bio {
            fp: default_backend(),
            user: user(),
            reader: Reader::NotConnected,
            enrolled: Vec::new(),
            removed: Vec::new(),
            enroll: Enroll::Idle,
            enroll_since: Instant::now(),
            previous: Enroll::Idle,
            session: None,
            unlock: sankasi_fprint::unlock_enabled(),
            loaded_at: None,
            clock: None,
        }
    }

    fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }

    fn set_enroll(&mut self, e: Enroll) {
        self.previous = std::mem::replace(&mut self.enroll, e);
        self.enroll_since = self.now();
    }

    fn reload(&mut self) {
        self.reader = self.fp.reader();
        self.enrolled = self.fp.enrolled(&self.user).unwrap_or_default();
        self.unlock = sankasi_fprint::unlock_enabled();
        self.loaded_at = Some(self.now());
    }
}

thread_local! {
    static BIO: RefCell<Bio> = RefCell::new(Bio::new());
}

fn with<R>(f: impl FnOnce(&mut Bio) -> R) -> R {
    BIO.with(|b| f(&mut b.borrow_mut()))
}

/// Use `fp` for `user` (tests; the pane otherwise talks to fprintd on the system bus).
pub fn set_backend(fp: Arc<dyn Fprint>, user: &str) {
    with(|b| {
        *b = Bio::new();
        b.fp = fp;
        b.user = user.to_string();
    });
}

/// Tests: the pane's clock.
pub fn set_clock(now: Option<Instant>) {
    with(|b| b.clock = now);
}

/// Read the reader and the prints again.
pub fn refresh() {
    with(|b| b.reload());
}

pub fn state() -> (Reader, Vec<String>, Enroll, bool) {
    with(|b| (b.reader.clone(), b.enrolled.clone(), b.enroll.clone(), b.unlock))
}

/// What the person asked: Add fingerprint (or Try again).
pub fn add() -> Result<String, String> {
    with(|b| {
        if !matches!(b.reader, Reader::Connected(_)) {
            return Err("No fingerprint reader".to_string());
        }
        let Some(finger) = next_free_finger(&b.enrolled) else { return Err("Every finger is enrolled".to_string()) };
        match b.fp.enroll(&b.user, finger) {
            Ok(s) => {
                b.session = Some(s);
                b.set_enroll(Enroll::Scanning { passed: 0 });
                Ok(format!("enrolling {finger}"))
            }
            Err(e) => {
                b.set_enroll(Enroll::Failure(e.clone()));
                Err(e)
            }
        }
    })
}

/// Remove: fprintd offers no per-finger removal, so every print goes; each row shows "Removed" and then disappears.
pub fn remove(finger: &str) -> Result<String, String> {
    with(|b| {
        b.fp.delete_all(&b.user)?;
        let now = b.now();
        for f in std::mem::take(&mut b.enrolled) {
            b.removed.push((f, now));
        }
        if b.removed.iter().all(|(f, _)| f != finger) {
            b.removed.push((finger.to_string(), now));
        }
        Ok(format!("removed {finger}"))
    })
}

/// The unlock switch (only with a print enrolled).
pub fn toggle_unlock() -> Result<String, String> {
    with(|b| {
        if b.enrolled.is_empty() {
            return Err("No fingerprint is enrolled".to_string());
        }
        let on = !b.unlock;
        sankasi_fprint::set_unlock_enabled(on).map_err(|e| e.to_string())?;
        b.unlock = on;
        Ok(format!("fingerprint unlock {}", if on { "on" } else { "off" }))
    })
}

/// Drain the enrolment's events, end the holds, look at the reader now and then. True when something on screen changed.
pub fn poll(visible: bool) -> bool {
    with(|b| {
        let mut changed = false;
        let now = b.now();
        if visible && b.loaded_at.map_or(true, |t| now.saturating_duration_since(t) >= READER_POLL) && b.session.is_none() && b.enroll == Enroll::Idle {
            let before = (b.reader.clone(), b.enrolled.clone());
            b.reload();
            changed |= before != (b.reader.clone(), b.enrolled.clone());
        }
        let events: Vec<EnrollEvent> = b.session.as_ref().map(|s| s.events.try_iter().collect()).unwrap_or_default();
        for e in events {
            changed = true;
            match e {
                EnrollEvent::StagePassed => {
                    if let Enroll::Scanning { passed } = b.enroll {
                        b.enroll = Enroll::Scanning { passed: (passed + 1).min(STAGES) };
                    }
                }
                EnrollEvent::Retry(_) => {}
                EnrollEvent::Completed => {
                    b.session = None;
                    b.enrolled = b.fp.enrolled(&b.user).unwrap_or_default();
                    b.set_enroll(Enroll::Success);
                }
                EnrollEvent::Failed(why) => {
                    b.session = None;
                    b.set_enroll(Enroll::Failure(why));
                }
            }
        }
        if b.enroll == Enroll::Success && now.saturating_duration_since(b.enroll_since).as_millis() as u64 >= SUCCESS_MS {
            b.set_enroll(Enroll::Idle);
            changed = true;
        }
        let before = b.removed.len();
        b.removed.retain(|(_, at)| now.saturating_duration_since(*at).as_millis() as u64 <= REMOVED_MS);
        changed |= b.removed.len() != before;
        changed
    })
}

/// Whether something is still moving (the progress, a hold, a fade): redraw each frame while true.
pub fn animating() -> bool {
    with(|b| b.session.is_some() || !b.removed.is_empty() || b.enroll == Enroll::Success || b.now().saturating_duration_since(b.enroll_since).as_millis() as u64 <= FADE_MS)
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    sankasi_toolkit::anim::mix(a, b, t)
}

/// The pane body (spec 2.3). Returns the y below it.
pub(crate) fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    poll(true);
    let (reader, enrolled_now, enroll, unlock, removed, since, previous, now) = with(|b| {
        if b.loaded_at.is_none() {
            b.reload();
        }
        (b.reader.clone(), b.enrolled.clone(), b.enroll.clone(), b.unlock, b.removed.clone(), b.enroll_since, b.previous.clone(), b.now())
    });
    let bg = theme.token("surface").or_else(|| theme.token("panel")).unwrap_or(theme.bg);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.fg);
    let muted = theme.token("text_secondary").unwrap_or(secondary);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let accent = theme.accent;
    let accent_fg = theme.token("accent_fg").unwrap_or([255, 255, 255]);
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let border = theme.token("border").unwrap_or(theme.line);
    let glyph = crate::ui_glyphs::Glyph::Fingerprint;
    let mut cy = y + 24; // space.6 under the host's header
    // 2.3.1 the reader row
    crate::ui_glyphs::draw_glyph(buf, glyph, 18, x + 4, cy + (CONTROL_ROW_HEIGHT as i32 - 18) / 2, secondary, 1.0);
    draw_text(buf, font, x + 4 + 18 + 12, cy + 5, "Fingerprint reader", primary);
    let (status, colour) = match &reader {
        Reader::Connected(_) => ("Connected", accent),
        Reader::NotConnected => ("Not connected", muted),
        Reader::Error(_) => ("Error", danger),
    };
    let sw = font.measure(status) as i32;
    draw_text(buf, font, x + w as i32 - 4 - sw, cy + 5, status, colour);
    cy += CONTROL_ROW_HEIGHT as i32;
    // 2.3.2 the enrolled list
    cy += 24;
    super::draw_section_header(buf, font, x + 4, cy, "ENROLLED FINGERPRINTS", theme);
    cy += 14 + 12;
    let mut rows: Vec<(String, bool)> = enrolled_now.iter().map(|f| (f.clone(), false)).collect();
    for (f, at) in &removed {
        let _ = at;
        rows.push((f.clone(), true));
    }
    if rows.is_empty() {
        let label = "No fingerprints enrolled";
        let lw = font.measure(label) as i32;
        draw_text(buf, font, x + (w as i32 - lw) / 2, cy + (56 - 18) / 2, label, muted);
        cy += 56;
    }
    for (finger, gone) in &rows {
        crate::ui_glyphs::draw_glyph(buf, glyph, 18, x + 4, cy + (CONTROL_ROW_HEIGHT as i32 - 18) / 2, secondary, 1.0);
        if *gone {
            draw_text(buf, font, x + 4 + 18 + 12, cy + 5, "Removed", muted);
        } else {
            draw_text(buf, font, x + 4 + 18 + 12, cy + 5, &finger_label(finger), primary);
            let rw = font.measure("Remove") as i32;
            draw_text(buf, font, x + w as i32 - 4 - rw, cy + 5, "Remove", action);
            hits::add(x + w as i32 - 4 - rw - 8, cy, rw as u32 + 16, CONTROL_ROW_HEIGHT, Act::BioRemove(finger.clone()));
        }
        cy += CONTROL_ROW_HEIGHT as i32;
    }
    // 2.3.3 add a fingerprint: the sub-states crossfade over fast
    cy += 16;
    let t = if theme.reduce_motion { 1.0 } else { (now.saturating_duration_since(since).as_millis() as f32 / FADE_MS as f32).clamp(0.0, 1.0) };
    let _ = previous;
    let ink = |c: [u8; 3]| mix(bg, c, t);
    match &enroll {
        Enroll::Idle => {
            let can = matches!(reader, Reader::Connected(_)) && next_free_finger(&enrolled_now).is_some();
            let (bw, bh) = (font.measure("Add fingerprint").ceil() as i32 + 32, 36);
            let bw = bw.max(120);
            let fill = if can { ink(accent) } else { mix(bg, accent, 0.4) };
            buf.fill_rounded_rect(x + 4, cy, bw as u32, bh as u32, 10, fill);
            let lw = font.measure("Add fingerprint") as i32;
            draw_text(buf, font, x + 4 + (bw - lw) / 2, cy + (bh - 18) / 2, "Add fingerprint", if can { ink(accent_fg) } else { mix(fill, accent_fg, 0.6) });
            if can {
                hits::add(x + 4, cy, bw as u32, bh as u32, Act::BioAdd);
            }
            cy += bh;
        }
        Enroll::Scanning { passed } => {
            let (bw, bh) = (200u32, 4u32);
            buf.fill_rounded_rect(x + 4, cy + 8, bw, bh, 2, ink(border));
            let fill = (bw as f32 * (*passed as f32 / STAGES as f32)).round() as u32;
            if fill > 0 {
                buf.fill_rounded_rect(x + 4, cy + 8, fill.max(bh), bh, 2, ink(accent));
            }
            draw_text(buf, font, x + 4 + 200 + 16, cy + 1, "Touch the sensor\u{2026}", ink(secondary));
            cy += 20;
        }
        Enroll::Success => {
            crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::Check, 24, x + 4, cy, accent, t);
            draw_text(buf, font, x + 4 + 24 + 12, cy + 3, "Fingerprint added", ink(primary));
            cy += 24;
        }
        Enroll::Failure(_) => {
            crate::ui_glyphs::draw_glyph(buf, crate::ui_glyphs::Glyph::Alert, 24, x + 4, cy, danger, t);
            let msg = "Could not read fingerprint. Try again.";
            draw_text(buf, font, x + 4 + 24 + 12, cy + 3, msg, ink(primary));
            let mw = font.measure(msg) as i32;
            let tx = x + 4 + 24 + 12 + mw + 16;
            draw_text(buf, font, tx, cy + 3, "Try again", ink(action));
            hits::add(tx - 8, cy, font.measure("Try again") as u32 + 16, 28, Act::BioAdd);
            cy += 24;
        }
    }
    // 2.3.4 the unlock switch
    cy += 24;
    let can = !enrolled_now.is_empty();
    draw_text(buf, font, x + 4, cy + 5, "Use fingerprint to unlock", if can { primary } else { mix(bg, primary, 0.4) });
    let (tx, ty) = toggle_slot(x + 4, w - 8, cy, CONTROL_ROW_HEIGHT);
    super::draw_toggle(buf, tx, ty, unlock && can, theme);
    if !can {
        // 40 % opacity: the switch is dimmed and gets no target
        buf.fill_rect_alpha(tx, ty, 40, 22, bg, 153);
    } else {
        hits::add(x + 4, cy, w - 8, CONTROL_ROW_HEIGHT, Act::BioToggle);
    }
    cy += CONTROL_ROW_HEIGHT as i32;
    cy
}
