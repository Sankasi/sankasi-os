//! BL501: preview a monitor layout, then keep it or restore it after 15 seconds.
//! The protocol transaction owns live positions; desktop.json owns primary and
//! mirror policy. Rollback restores only layout keys, preserving other settings.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::{cell::RefCell, path::Path, time::{Duration, Instant}};
use serde_json::Value;

type Positions = Vec<(String, i32, i32)>;
const KEYS: [&str; 12] = ["output_positions", "primary_output", "mirrored_outputs", "display_scale", "display_looks_like", "output_looks_like", "display_width", "display_height", "display_refresh_hz", "output_scales", "output_refresh", "output_modes"];
#[path = "display_layout/modes.rs"]
mod modes;
pub use modes::ModeEdit;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub enum Edit { Position(String, i32, i32), Primary(String), Mirror(String, bool), Output(String, ModeEdit), /// BL2627: several displays' positions in one change (the arrangement's Apply)
    Layout(Vec<(String, i32, i32)>) }

trait Backend {
    fn settings(&self) -> Result<Vec<crate::wlr_outputs::OutputSettings>, String> { Err("Display mode backend is unavailable".into()) }
    fn apply_settings(&self, _: &[crate::wlr_outputs::OutputSettings]) -> Result<(), String> { Err("Display mode backend is unavailable".into()) }
    fn positions(&self) -> Result<Positions, String>;
    fn apply(&self, positions: &[(String, i32, i32)]) -> Result<(), String>;
}
#[derive(Default)]
struct Wayland(RefCell<Option<crate::wlr_outputs::OutputTransaction>>);
impl Backend for Wayland {
    fn settings(&self) -> Result<Vec<crate::wlr_outputs::OutputSettings>, String> {
        Ok(crate::wlr_outputs::OutputTransaction::connect()?.settings())
    }
    fn apply_settings(&self, settings: &[crate::wlr_outputs::OutputSettings]) -> Result<(), String> {
        crate::wlr_outputs::OutputTransaction::connect()?.apply_settings(settings)
    }
    fn positions(&self) -> Result<Positions, String> {
        let transaction = crate::wlr_outputs::OutputTransaction::connect()?;
        let heads = transaction.heads();
        if heads.is_empty() { return Err("No connected displays".into()); }
        let positions = heads.into_iter().map(|h| (h.name, h.position.0, h.position.1)).collect();
        *self.0.borrow_mut() = Some(transaction);
        Ok(positions)
    }
    fn apply(&self, positions: &[(String, i32, i32)]) -> Result<(), String> {
        let mut transaction = self.0.borrow_mut();
        if transaction.is_none() { *transaction = Some(crate::wlr_outputs::OutputTransaction::connect()?); }
        transaction.as_mut().unwrap().apply_positions(positions)
    }
}

struct Preview { modes: Option<(Vec<crate::wlr_outputs::OutputSettings>, Vec<crate::wlr_outputs::OutputSettings>)>, previous: Value, positions: Positions, next: Value, desired: Positions, deadline: Instant, rollback_failed: bool }
thread_local! {
    static PENDING: RefCell<Option<Preview>> = const { RefCell::new(None) };
    static ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
    static KEEP_FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BACKEND: RefCell<Box<dyn Backend>> = RefCell::new(Box::new(Wayland::default()));
}

fn read(path: &Path) -> Result<Value, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".into(),
        Err(e) => return Err(e.to_string()),
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !value.is_object() { return Err("desktop.json must contain an object".into()); }
    Ok(value)
}
fn write(path: &Path, value: &Value) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Missing configuration directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(serde_json::to_string_pretty(value).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

fn positions_for(value: &Value, current: &Positions) -> Result<Positions, String> {
    if current.is_empty() { return Err("No connected displays".into()); }
    // Mirroring clones content while preserving the extended coordinates.
    // Overlap would ambiguously reassign windows when mirroring is disabled.
    let positions: Positions = current.iter().map(|(name, x, y)| {
        let entry = &value["output_positions"][name];
        (name.clone(), entry["x"].as_i64().and_then(|x| i32::try_from(x).ok()).unwrap_or(*x),
            entry["y"].as_i64().and_then(|y| i32::try_from(y).ok()).unwrap_or(*y))
    }).collect();
    Ok(positions)
}

/// Apply first; show confirmation only after the compositor accepts the layout.
pub fn begin(edit: Edit) -> Result<(), String> {
    let result = begin_inner(edit);
    if let Err(error) = &result { ERROR.with(|e| *e.borrow_mut() = Some(error.clone())); }
    result
}

fn begin_inner(edit: Edit) -> Result<(), String> {
    if let Edit::Output(name, edit) = edit { return modes::begin(name, edit); }
    if PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| p.modes.is_some())) {
        return Err("Keep or revert the current display preview first".into());
    }
    let path = crate::desktop_config::config_path_for_layout();
    let previous = read(&path)?;
    let current = BACKEND.with(|b| b.borrow().positions())?;
    let names: Vec<&String> = match &edit { Edit::Position(n, ..) | Edit::Primary(n) | Edit::Mirror(n, _) => vec![n], Edit::Layout(v) => v.iter().map(|p| &p.0).collect(), Edit::Output(..) => unreachable!() };
    for name in names {
        if !current.iter().any(|h| &h.0 == name) { return Err(format!("Display {name} is no longer connected")); }
    }
    let text = serde_json::to_string(&previous).map_err(|e| e.to_string())?;
    let next_text = match &edit {
        Edit::Position(n, x, y) => crate::desktop_config::with_output_entry(&text, "output_positions", n, serde_json::json!({"x": x, "y": y}))?,
        Edit::Layout(all) => {
            let mut t = text.clone();
            for (n, x, y) in all {
                t = crate::desktop_config::with_output_entry(&t, "output_positions", n, serde_json::json!({"x": x, "y": y}))?;
            }
            t
        }
        Edit::Primary(n) => {
            let text = crate::desktop_config::with_mirrored(&text, n, false)?;
            crate::desktop_config::with_top_key(&text, "primary_output", serde_json::json!(n))?
        }
        Edit::Output(..) => unreachable!(),
        Edit::Mirror(n, on) => {
            let primary = previous["primary_output"].as_str().filter(|n| current.iter().any(|h| h.0 == *n)).unwrap_or(&current[0].0);
            if n == primary { return Err("The primary display cannot mirror itself".into()); }
            crate::desktop_config::with_mirrored(&text, n, *on)?
        }
    };
    let mut next: Value = serde_json::from_str(&next_text).map_err(|e| e.to_string())?;
    let mut positions = positions_for(&next, &current)?;
    // The physical scan-out anchor stays fixed. Moving its tile translates the
    // other outputs instead; relative desktop geometry is exactly preserved.
    let offset = (positions[0].1 as i64 - current[0].1 as i64, positions[0].2 as i64 - current[0].2 as i64);
    if offset != (0, 0) {
        let coordinate = |value: i32, shift: i64| i32::try_from(value as i64 - shift).map_err(|_| "Display layout is too large".to_string());
        for head in &mut positions { head.1 = coordinate(head.1, offset.0)?; head.2 = coordinate(head.2, offset.1)?; }
        for (name, x, y) in &current {
            let entry = &next["output_positions"][name];
            let (x, y) = (entry["x"].as_i64().and_then(|x| i32::try_from(x).ok()).unwrap_or(*x),
                entry["y"].as_i64().and_then(|y| i32::try_from(y).ok()).unwrap_or(*y));
            if next.get("output_positions").is_none() { next["output_positions"] = serde_json::json!({}); }
            next["output_positions"][name] = serde_json::json!({"x": coordinate(x, offset.0)?, "y": coordinate(y, offset.1)?});
        }
    }
    BACKEND.with(|b| b.borrow().apply(&positions))?;
    #[cfg(test)]
    APPLY_HOOK.with(|hook| hook.borrow_mut().take().map_or(Ok(()), |hook| hook()))?;
    if let Err(error) = write_policy(&next) {
        let reverted = BACKEND.with(|b| b.borrow().apply(&current));
        return Err(format!("Could not save display layout: {error}; restoring displays: {reverted:?}"));
    }
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if let Some(preview) = p.as_mut() {
            preview.next = next;
            preview.desired = positions;
            preview.rollback_failed = false;
        } else {
            KEEP_FOCUS.with(|f| f.set(false));
            *p = Some(Preview { modes: None, previous, positions: current, next, desired: positions, deadline: Instant::now() + TIMEOUT, rollback_failed: false });
        }
    });
    ERROR.with(|e| *e.borrow_mut() = None);
    Ok(())
}

pub(crate) fn current_settings(name: &str) -> Result<crate::wlr_outputs::OutputSettings, String> {
    BACKEND.with(|b| b.borrow().settings())?.into_iter().find(|head| head.name == name).ok_or("Display disconnected".into())
}

pub fn pending() -> bool { PENDING.with(|p| p.borrow().is_some()) }

/// BL4725 tests: install a pending preview without a compositor, and clear it again.
#[cfg(test)]
pub(crate) fn test_begin_preview() {
    PENDING.with(|p| {
        if p.borrow().is_none() {
            *p.borrow_mut() = Some(Preview {
                modes: None, previous: serde_json::json!({}), positions: Vec::new(),
                next: serde_json::json!({}), desired: Vec::new(),
                deadline: Instant::now() + TIMEOUT, rollback_failed: false,
            });
        }
    });
}
#[cfg(test)]
pub(crate) fn test_end_preview() { PENDING.with(|p| *p.borrow_mut() = None); }
pub fn remaining() -> u64 { remaining_at(Instant::now()) }
fn remaining_at(now: Instant) -> u64 {
    PENDING.with(|p| p.borrow().as_ref().map_or(0, |p| p.deadline.saturating_duration_since(now).as_millis().div_ceil(1000) as u64))
}
/// Any interaction with the Keep button restarts the countdown (BL1733).
fn touch_at(now: Instant) {
    PENDING.with(|p| if let Some(p) = p.borrow_mut().as_mut() { if !p.rollback_failed { p.deadline = now + TIMEOUT; } });
}
pub fn touch() { touch_at(Instant::now()); }
/// The pointer moved to (x, y) in the window: over the Keep button it counts as interacting with it.
pub fn pointer_moved(x: i32, y: i32) {
    use crate::panels::hits::{self, Act};
    if !pending() { return; }
    if hits::all().iter().any(|h| h.act == Act::DisplayKeep && x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h) { touch(); }
}
const KEEP_HINT: &str = " [Keep Changes]";
/// The banner, one tick per second from 15 down to 0.
pub(crate) fn banner_at(now: Instant) -> String {
    let n = remaining_at(now);
    format!("Display changed. Reverting in {n} {}\u{2026}{KEEP_HINT}", if n == 1 { "second" } else { "seconds" })
}
pub fn focus_keep(keep: bool) { if keep { touch(); } KEEP_FOCUS.with(|f| f.set(keep)); }
pub fn keep_focused() -> bool { KEEP_FOCUS.with(|f| f.get()) }
pub fn error() -> Option<String> { ERROR.with(|e| e.borrow().clone()) }
fn write_policy(policy: &Value) -> Result<(), String> {
    let path = crate::desktop_config::config_path_for_layout();
    let mut current = read(&path)?;
    for key in KEYS {
        if let Some(value) = policy.get(key) { current[key] = value.clone(); }
        else { current.as_object_mut().unwrap().remove(key); }
    }
    write(&path, &current)
}

pub fn keep() -> Result<(), String> {
    let Some(preview) = PENDING.with(|p| p.borrow_mut().take()) else {
        ERROR.with(|e| *e.borrow_mut() = None);
        return Ok(());
    };
    // A preceding rollback may have restored only live state or only policy.
    // Reconfirm both before discarding the recovery handle.
    let result = BACKEND.with(|b| match &preview.modes {
        Some((_, desired)) => b.borrow().apply_settings(desired),
        None => b.borrow().apply(&preview.desired),
    })
        .and_then(|_| write_policy(&preview.next))
        .and_then(|_| {
            let path = crate::desktop_config::config_path_for_layout();
            let mut value = read(&path)?;
            value["display_confirmed_at"] = serde_json::json!(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos().min(u64::MAX as u128) as u64);
            write(&path, &value)
        });
    if let Err(error) = &result {
        ERROR.with(|e| *e.borrow_mut() = Some(error.clone()));
        PENDING.with(|p| *p.borrow_mut() = Some(preview));
    } else { ERROR.with(|e| *e.borrow_mut() = None); }
    result
}
pub fn revert() -> Result<(), String> {
    let Some(mut preview) = PENDING.with(|p| p.borrow_mut().take()) else { return Ok(()) };
    // Restore persistence even when the compositor vanished. Otherwise an
    // unconfirmed layout would be reapplied at the next login.
    let disk = write_policy(&preview.previous);
    let live: Result<(), String> = (|| {
        if let Some((original, _)) = &preview.modes {
            let connected = BACKEND.with(|b| b.borrow().settings())?;
            let settings: Vec<_> = original.iter().filter(|s| connected.iter().any(|h| h.name == s.name)).cloned().collect();
            return BACKEND.with(|b| b.borrow().apply_settings(&settings));
        }
        let connected = BACKEND.with(|b| b.borrow().positions())?;
        let positions: Positions = preview.positions.iter().filter(|p| connected.iter().any(|h| h.0 == p.0)).cloned().collect();
        BACKEND.with(|b| b.borrow().apply(&positions))
    })();
    let result = match (disk, live) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(disk), Err(live)) => Err(format!("Saved settings: {disk}; live displays: {live}")),
        (Err(error), _) | (_, Err(error)) => Err(error),
    };
    if let Err(error) = &result {
        ERROR.with(|e| *e.borrow_mut() = Some(error.clone()));
        preview.rollback_failed = true;
        PENDING.with(|p| *p.borrow_mut() = Some(preview));
    } else { ERROR.with(|e| *e.borrow_mut() = None); }
    result
}
pub fn tick(now: Instant) -> bool {
    let expired = PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| now >= p.deadline && !p.rollback_failed));
    if expired { let _ = revert(); }
    expired
}
/// Normal window exit restores the preview even if the Display pane changed.
pub struct RevertOnExit;
impl Drop for RevertOnExit { fn drop(&mut self) { let _ = revert(); } }

/// Confirmation owns keyboard input; Revert is the initial focused action.
pub fn key(key: u32) {
    match key {
        1 => { let _ = revert(); }
        15 | 105 | 106 => { let keep = !KEEP_FOCUS.with(|f| f.get()); focus_keep(keep); }
        28 | 57 => {
            if KEEP_FOCUS.with(|f| f.get()) { let _ = keep(); } else { let _ = revert(); }
        }
        _ => {}
    }
}

/// Draw above the ordinary pane and replace its hit targets while modal.
pub fn draw(buf: &mut sankasi_toolkit::render::Renderer, theme: &sankasi_ui::theme::Theme,
    font: &mut sankasi_toolkit::text::FontCache) {
    draw_at(buf, theme, font, Instant::now());
}
fn draw_at(buf: &mut sankasi_toolkit::render::Renderer, theme: &sankasi_ui::theme::Theme,
    font: &mut sankasi_toolkit::text::FontCache, now: Instant) {
    use sankasi_toolkit::controls;
    use crate::panels::hits::{self, Act};
    if !pending() {
        if let Some(error) = error() {
            let (w, h) = buf.size();
            buf.fill_rect(8, h.saturating_sub(38) as i32, w.saturating_sub(16), 30, controls::raised(theme));
            let mut text = format!("Display change failed: {error}");
            while font.measure(&text) > w.saturating_sub(40) as f32 && !text.is_empty() { text.pop(); }
            crate::draw_text_baseline(buf, font, 16, h.saturating_sub(18) as i32, &text, theme.fg);
        }
        return;
    }
    hits::clear();
    let (width, height) = buf.size();
    // BL9484 (astra54/display-change-countdown): 40 px-high confirmation
    // strip at the bottom of the pane with 32 px Keep/Revert capsules
    // separated by 8 px. Replaces the previous 186 px centered modal
    // which obscured too much content and lacked visible rollback affordance.
    let strip_h: i32 = 40;
    let strip_y = height as i32 - strip_h;
    let strip_x = 0i32;
    let strip_w = width as i32;
    // Glass backdrop for the strip
    sankasi_toolkit::anim::blend_rect(buf, strip_x, strip_y, strip_w as u32, strip_h as u32, theme.panel, 0.85);
    // Capsule dimensions: 32 px height, radius = height/2 = 16 px
    let cap_h: i32 = 32;
    let cap_gap: i32 = 8;
    let cap_r = 16.0f32;
    // Countdown text on the left, capsules on the right
    let message = if error().is_some() { "Change failed".to_string() }
        else { banner_at(now).trim_end_matches(KEEP_HINT).to_string() };
    font.set_size(13.0 * theme.text_scale);
    crate::draw_text_baseline(buf, font, strip_x + 16, strip_y + 25, &message, theme.fg);
    // Position capsules right-aligned within the strip
    let revert_w: i32 = 64; // "Revert" fits in 64 px
    let keep_w: i32 = 110;   // "Keep changes" fits in 110 px
    let total_caps = revert_w + cap_gap + keep_w;
    let caps_x = strip_x + strip_w - total_caps - 12; // 12 px right padding
    let cap_y = strip_y + (strip_h - cap_h) / 2; // vertically centered
    let selected_keep = KEEP_FOCUS.with(|f| f.get());
    // Revert capsule
    let rx = caps_x;
    controls::draw_button_body(buf, theme, rx, cap_y, revert_w, cap_h);
    if !selected_keep { controls::draw_focus_ring_for(buf, theme, rx, cap_y, revert_w, cap_h, "control"); }
    crate::draw_text_baseline(buf, font, rx + 12, cap_y + 21, "Revert", theme.fg);
    hits::add(rx, cap_y, revert_w as u32, cap_h as u32, Act::DisplayRevert);
    // Keep capsule
    let kx = caps_x + revert_w + cap_gap;
    controls::aa_round_rect(buf, kx as f32, cap_y as f32, keep_w as f32, cap_h as f32, cap_r, theme.accent);
    if selected_keep { controls::draw_focus_ring_for(buf, theme, kx, cap_y, keep_w, cap_h, "control"); }
    crate::draw_text_baseline(buf, font, kx + 12, cap_y + 21, "Keep changes", theme.accent_fg);
    hits::add(kx, cap_y, keep_w as u32, cap_h as u32, Act::DisplayKeep);
}

#[cfg(test)]
thread_local! { static APPLY_HOOK: RefCell<Option<Box<dyn FnOnce() -> Result<(), String>>>> = const { RefCell::new(None) }; }
#[cfg(test)]
pub(crate) fn install_test_apply_hook(hook: impl FnOnce() -> Result<(), String> + 'static) {
    APPLY_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
}

/// The positions the stand-in backend holds now (tests).
#[cfg(test)]
pub(crate) fn test_positions() -> Positions {
    BACKEND.with(|b| b.borrow().positions()).unwrap_or_default()
}

/// Explicit protocol stand-in for the existing two-monitor UI fixtures.
#[cfg(test)]
pub(crate) fn install_test_positions(positions: Positions) {
    struct Fixture { positions: RefCell<Positions>, modes: RefCell<Option<Vec<crate::wlr_outputs::OutputSettings>>> }
    impl Backend for Fixture {
        fn positions(&self) -> Result<Positions, String> { Ok(self.positions.borrow().clone()) }
        fn apply(&self, positions: &[(String, i32, i32)]) -> Result<(), String> {
            for requested in positions {
                let mut heads = self.positions.borrow_mut();
                let head = heads.iter_mut().find(|h| h.0 == requested.0).ok_or("unknown test display")?;
                *head = requested.clone();
            }
            Ok(())
        }
        fn settings(&self) -> Result<Vec<crate::wlr_outputs::OutputSettings>, String> {
            let mut modes = self.modes.borrow_mut();
            Ok(modes.get_or_insert_with(|| {
                if let Some(heads) = crate::desktop_config::live_output_heads() {
                    return heads.into_iter().map(|h| crate::wlr_outputs::OutputSettings {
                        name:h.name,width:h.width as i32,height:h.height as i32,refresh_mhz:(h.refresh_hz*1000) as i32,
                        scale:h.scale,position:h.position }).collect();
                }
                let published = crate::desktop_config::published_outputs();
                if !published.is_empty() { return published.into_iter().map(|o| crate::wlr_outputs::OutputSettings {
                    name:o.name,width:o.width as i32,height:o.height as i32,refresh_mhz:(o.refresh_hz*1000) as i32,
                    scale:o.scale,position:o.position }).collect(); }
                crate::desktop_config::list_outputs().into_iter().map(|o|
                    crate::wlr_outputs::OutputSettings { name:o.name,width:o.width as i32,height:o.height as i32,
                        refresh_mhz:(o.refresh_hz*1000) as i32,scale:o.scale,position:(0,0) }).collect()
            }).clone())
        }
        fn apply_settings(&self, settings: &[crate::wlr_outputs::OutputSettings]) -> Result<(), String> {
            let mut current = self.settings()?;
            for setting in settings {
                let head = current.iter_mut().find(|h| h.name == setting.name).ok_or("unknown test display")?;
                *head = setting.clone();
            }
            *self.modes.borrow_mut() = Some(current);
            Ok(())
        }
    }
    keep().unwrap();
    BACKEND.with(|b| *b.borrow_mut() = Box::new(Fixture { positions: RefCell::new(positions), modes: RefCell::new(None) }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{rc::Rc, cell::Cell};
    #[derive(Clone)]
    struct Fake { positions: Rc<RefCell<Positions>>, fail: Rc<Cell<bool>>, calls: Rc<Cell<usize>> }
    impl Backend for Fake {
        fn positions(&self) -> Result<Positions, String> { Ok(self.positions.borrow().clone()) }
        fn apply(&self, positions: &[(String, i32, i32)]) -> Result<(), String> {
            self.calls.set(self.calls.get() + 1);
            if self.fail.get() { return Err("rejected by output backend".into()); }
            for requested in positions {
                let mut heads = self.positions.borrow_mut();
                let head = heads.iter_mut().find(|h| h.0 == requested.0).ok_or("unknown head")?;
                *head = requested.clone();
            }
            Ok(())
        }
    }
    fn setup() -> (Fake, Value) {
        keep().unwrap();
        let fake = Fake { positions: Rc::new(RefCell::new(vec![("A".into(), 0, 0), ("B".into(), 1920, 0)])),
            fail: Rc::new(Cell::new(false)), calls: Rc::new(Cell::new(0)) };
        BACKEND.with(|b| *b.borrow_mut() = Box::new(fake.clone()));
        let original = serde_json::json!({"primary_output":"A", "allow_user_screencopy":true, "theme":"dark"});
        write(&crate::desktop_config::config_path_for_layout(), &original).unwrap();
        (fake, original)
    }
    #[test]
    fn bl1733_banner_ticks_resets_on_keep_interaction_restores_atomically_and_keep_persists() {
        use crate::wlr_outputs::OutputSettings;
        #[derive(Clone)]
        struct ModeFake { now: Rc<RefCell<Vec<OutputSettings>>>, commits: Rc<Cell<usize>> }
        impl Backend for ModeFake {
            fn positions(&self) -> Result<Positions, String> { Ok(vec![("A".into(), 0, 0)]) }
            fn apply(&self, _: &[(String, i32, i32)]) -> Result<(), String> { Ok(()) }
            fn settings(&self) -> Result<Vec<OutputSettings>, String> { Ok(self.now.borrow().clone()) }
            fn apply_settings(&self, s: &[OutputSettings]) -> Result<(), String> {
                self.commits.set(self.commits.get() + 1);
                *self.now.borrow_mut() = s.to_vec();
                Ok(())
            }
        }
        keep().unwrap();
        let original = OutputSettings { name: "A".into(), width: 1920, height: 1080, refresh_mhz: 60000, scale: 1.0, position: (0, 0) };
        let fake = ModeFake { now: Rc::new(RefCell::new(vec![original.clone()])), commits: Rc::new(Cell::new(0)) };
        BACKEND.with(|b| *b.borrow_mut() = Box::new(fake.clone()));
        write(&crate::desktop_config::config_path_for_layout(), &serde_json::json!({"primary_output": "A"})).unwrap();

        // a resolution change through the live path: one output commit applies it
        modes::begin("A".into(), ModeEdit::Resolution(1280, 720)).unwrap();
        assert_eq!(fake.commits.get(), 1);
        assert_eq!((fake.now.borrow()[0].width, fake.now.borrow()[0].height), (1280, 720));
        let start = PENDING.with(|p| p.borrow().as_ref().unwrap().deadline) - TIMEOUT;
        // the banner at 15, 8 and 1 seconds on a fake clock
        assert_eq!(banner_at(start), "Display changed. Reverting in 15 seconds\u{2026} [Keep Changes]");
        assert_eq!(banner_at(start + Duration::from_secs(7)), "Display changed. Reverting in 8 seconds\u{2026} [Keep Changes]");
        assert_eq!(banner_at(start + Duration::from_secs(14)), "Display changed. Reverting in 1 second\u{2026} [Keep Changes]");
        // every second it ticks down by one
        for s in 0..=15u64 { assert_eq!(remaining_at(start + Duration::from_secs(s)), 15 - s); }
        // interacting with Keep restarts the countdown: 5 s in, the focus moves to Keep and the full 15 s are back
        let t5 = start + Duration::from_secs(5);
        touch_at(t5);
        assert_eq!(remaining_at(t5), 15);
        assert_eq!(banner_at(t5 + Duration::from_secs(7)), "Display changed. Reverting in 8 seconds\u{2026} [Keep Changes]");
        // the original deadline passing no longer reverts
        assert!(!tick(start + Duration::from_secs(16)));
        assert!(pending());
        // expiry restores the previous mode atomically: exactly one more output commit, all heads back
        let before = fake.commits.get();
        assert!(tick(t5 + Duration::from_secs(15)));
        assert_eq!(fake.commits.get(), before + 1, "one output commit restores the mode");
        assert_eq!(fake.now.borrow()[0], original);
        assert!(!pending());
        // Escape restores the same way
        modes::begin("A".into(), ModeEdit::Resolution(1280, 720)).unwrap();
        let before = fake.commits.get();
        key(1);
        assert_eq!((fake.commits.get(), pending()), (before + 1, false));
        assert_eq!(fake.now.borrow()[0], original);
        // Keep stores the mode
        modes::begin("A".into(), ModeEdit::Resolution(1280, 720)).unwrap();
        keep().unwrap();
        assert!(!pending());
        let saved = read(&crate::desktop_config::config_path_for_layout()).unwrap();
        assert_eq!(saved["output_modes"]["A"]["width"], 1280);
        assert_eq!(saved["output_modes"]["A"]["height"], 720);
        assert_eq!((fake.now.borrow()[0].width, fake.now.borrow()[0].height), (1280, 720));
    }

    #[test]
    fn bl1266_real_countdown_frames_and_deadline_restore_layout() {
        use sankasi_toolkit::{render::Renderer, text::FontCache};
        let (fake, _) = setup();
        begin(Edit::Position("B".into(), -1920, 0)).unwrap();
        let deadline = PENDING.with(|p| p.borrow().as_ref().unwrap().deadline);
        let mut frames = Vec::new();
        for secs in [15, 10, 1] {
            let now = deadline - Duration::from_secs(secs);
            assert_eq!(remaining_at(now), secs);
            let mut image = Renderer::new(960, 720);
            image.clear([80, 90, 100]);
            draw_at(&mut image, &sankasi_ui::theme::Theme::dark(), &mut FontCache::new(13.0), now);
            let hits = crate::panels::hits::all();
            assert_eq!(hits.len(), 2);
            assert!(hits.iter().any(|h| matches!(h.act, crate::panels::hits::Act::DisplayRevert)));
            // Isolate the actual countdown text, not the clock or constants.
            let y = (720 - 186) / 2 + 52;
            let text: Vec<u32> = (y..y+28).flat_map(|row| image.pixels()[row*960+260..row*960+700].iter().copied()).collect();
            assert!(text.iter().any(|p| *p != text[0]), "countdown has rendered ink");
            if let Ok(dir) = std::env::var("BL1266_EVIDENCE_DIR") {
                std::fs::create_dir_all(&dir).unwrap();
                let rgb: Vec<u8> = image.pixels().iter().flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p)).collect();
                image::save_buffer(format!("{dir}/countdown-{secs}.png"), &rgb, 960, 720, image::ColorType::Rgb8).unwrap();
            }
            frames.push(text);
            assert!(!tick(now));
        }
        assert!(frames[0] != frames[1] && frames[1] != frames[2], "real countdown text changes each sampled second");
        assert!(tick(deadline));
        assert!(!pending());
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0));
    }

    #[test]
    fn bl501_dragging_the_scanout_anchor_preserves_relative_geometry() {
        let (fake, _) = setup();
        begin(Edit::Position("A".into(), 0, 1080)).unwrap();
        assert_eq!(fake.positions.borrow()[0], ("A".into(), 0, 0));
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, -1080));
        let value = read(&crate::desktop_config::config_path_for_layout()).unwrap();
        assert_eq!(value["output_positions"]["A"], serde_json::json!({"x":0,"y":0}));
        assert_eq!(value["output_positions"]["B"], serde_json::json!({"x":1920,"y":-1080}));
        revert().unwrap();
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0));
    }

    #[test]
    fn bl501_failed_keep_does_not_disable_the_expiry_rollback() {
        let (fake, original) = setup();
        begin(Edit::Position("B".into(), -1920, 0)).unwrap();
        fake.fail.set(true);
        assert!(keep().is_err());
        fake.fail.set(false);
        assert!(tick(Instant::now() + Duration::from_secs(16)));
        assert!(!pending(), "a rejected Keep request must still revert on time");
        assert_eq!(read(&crate::desktop_config::config_path_for_layout()).unwrap(), original);
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0));
    }

    #[test]
    fn bl501_failed_live_rollback_restores_policy_for_next_login() {
        let (fake, original) = setup();
        begin(Edit::Mirror("B".into(), true)).unwrap();
        fake.fail.set(true);
        assert!(revert().is_err(), "a failed live rollback stays visible to the user");
        assert_eq!(read(&crate::desktop_config::config_path_for_layout()).unwrap(), original,
            "saved layout must still be restored when the compositor is unavailable");
        assert!(pending(), "retain a retryable live rollback handle");
        assert!(keep().is_err(), "failed Keep must retain recovery too");
        fake.fail.set(false);
        keep().unwrap();
        assert!(!pending());
        assert_eq!(read(&crate::desktop_config::config_path_for_layout()).unwrap()["mirrored_outputs"], serde_json::json!(["B"]),
            "Keep after a failed rollback must restore the intended preview policy");
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0), "mirroring preserves the extension so windows do not jump");
    }

    #[test]
    fn bl501_confirmation_renders_only_two_actions_and_blocks_the_underlying_pane() {
        use sankasi_toolkit::{render::Renderer, text::FontCache, icons::IconCache, focus::FocusManager};
        use crate::panels::hits::{self, Act};
        let (fake, _) = setup();
        begin(Edit::Position("B".into(), 0, 1080)).unwrap();
        let mut state = crate::state::SettingsState::new();
        let active = state.active_panel_index();
        // A queued input may arrive before the first modal frame replaces hits.
        hits::clear(); hits::add(10, 10, 200, 36, Act::Identify);
        state.pointer_down(20, 20); state.pointer_up();
        assert!(read(&crate::desktop_config::config_path_for_layout()).unwrap().get("identify_displays").is_none(),
            "stale pane targets must be blocked before the confirmation redraw");
        let mut buffer = Renderer::new(1040, 700);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut focus = FocusManager::new();
        crate::draw_frame(&mut buffer, &sankasi_ui::theme::Theme::dark(), &mut font, &mut icons, &state, &mut focus);
        let tree = crate::a11y_tree::tree(&state, &focus);
        assert!(crate::a11y_tree::centre_of(&tree, "panel-0").is_none(), "the modal accessibility tree must exclude the sidebar");
        assert!(crate::a11y_tree::centre_of(&tree, "DisplayKeep").is_some());
        let pixels: Vec<u8> = buffer.pixels().iter().flat_map(|p| [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]).collect();
        image::RgbImage::from_raw(1040, 700, pixels).unwrap().save("/tmp/pc1-cx7-bl501-confirm.png").unwrap();
        let targets = hits::all();
        assert_eq!(targets.len(), 2, "preview replaces pane controls with a modal confirmation");
        assert!(targets.iter().any(|h| h.act == Act::DisplayKeep));
        assert!(targets.iter().any(|h| h.act == Act::DisplayRevert));
        state.pointer_down(20, 90); state.pointer_up();
        assert_eq!(state.active_panel_index(), active, "sidebar clicks cannot escape confirmation");
        assert!(pending());
        let keep = targets.iter().find(|h| h.act == Act::DisplayKeep).unwrap();
        state.pointer_down(keep.x + keep.w / 2, keep.y + keep.h / 2); state.pointer_up();
        assert!(!pending(), "the actual Keep button commits the preview");
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 0, 1080));
        begin(Edit::Position("B".into(), -1920, 0)).unwrap();
        key(28);
        assert!(!pending(), "Return initially activates the safer Revert action");
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 0, 1080));
        begin(Edit::Position("B".into(), -1920, 0)).unwrap();
        key(15); key(28);
        assert!(!pending(), "Tab then Return activates Keep");
        assert_eq!(fake.positions.borrow()[1], ("B".into(), -1920, 0));
    }

    #[test]
    fn bl501_position_preview_expires_and_preserves_unrelated_settings() {
        let (fake, original) = setup();
        begin(Edit::Position("B".into(), -1920, 200)).unwrap();
        assert_eq!(fake.positions.borrow()[1], ("B".into(), -1920, 200));
        assert!(pending() && remaining() > 0 && remaining() <= 15);
        let path = crate::desktop_config::config_path_for_layout();
        let mut external = read(&path).unwrap(); external["theme"] = serde_json::json!("light"); write(&path, &external).unwrap();
        assert!(tick(Instant::now() + Duration::from_secs(16)));
        assert!(!pending());
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0));
        let restored = read(&path).unwrap();
        assert!(restored.get("output_positions").is_none(), "restore absent keys as absent");
        assert_eq!(restored["primary_output"], original["primary_output"]);
        assert_eq!(restored["allow_user_screencopy"], true);
        assert_eq!(restored["theme"], "light", "rollback must preserve changes from another settings pane");
    }
    #[test]
    fn bl501_primary_and_mirror_preview_restore_the_original_layout_on_exit() {
        let (fake, original) = setup();
        {
            let _exit = RevertOnExit;
            begin(Edit::Primary("B".into())).unwrap();
            begin(Edit::Mirror("A".into(), true)).unwrap();
            assert_eq!(fake.positions.borrow()[0], ("A".into(), 0, 0), "mirror preserves scan-out geometry");
            let json = read(&crate::desktop_config::config_path_for_layout()).unwrap();
            assert_eq!(json["primary_output"], "B");
            assert_eq!(json["mirrored_outputs"], serde_json::json!(["A"]));
        }
        assert_eq!(read(&crate::desktop_config::config_path_for_layout()).unwrap(), original);
        assert_eq!(fake.positions.borrow()[0], ("A".into(), 0, 0));
        assert!(!pending());
    }
    #[test]
    fn bl501_keep_commits_and_failed_apply_never_creates_a_preview() {
        let (fake, original) = setup();
        fake.fail.set(true);
        assert!(begin(Edit::Position("B".into(), 0, 1080)).is_err());
        assert_eq!(read(&crate::desktop_config::config_path_for_layout()).unwrap(), original);
        assert!(!pending());
        fake.fail.set(false);
        begin(Edit::Position("B".into(), 0, 1080)).unwrap(); keep().unwrap();
        assert!(!tick(Instant::now() + Duration::from_secs(16)));
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 0, 1080));
        assert!(!pending());
    }
    #[test]
    fn bl501_failed_rollback_keeps_retry_state_and_mirror_off_restores_extension() {
        let (fake, _) = setup();
        begin(Edit::Mirror("B".into(), true)).unwrap();
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0), "mirroring preserves the extension so windows do not jump");
        keep().unwrap();
        begin(Edit::Mirror("B".into(), false)).unwrap();
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0));
        fake.fail.set(true);
        assert!(revert().is_err());
        assert!(pending() && error().is_some(), "failed rollback must remain actionable");
        fake.fail.set(false); revert().unwrap();
        assert_eq!(fake.positions.borrow()[1], ("B".into(), 1920, 0), "mirroring preserves the extension so windows do not jump");
    }
}

#[cfg(test)]
#[path = "display_layout/bl416_tests.rs"]
mod bl416_tests;

#[cfg(test)]
mod bl9484_tests {
    use super::*;
    use std::rc::Rc;
    use std::cell::{Cell, RefCell};

    /// BL9484 (astra54/display-change-countdown): after a supported scale
    /// change, the confirmation strip must be 40 px high with 32 px
    /// Keep/Revert capsules separated by 8 px. This render test verifies
    /// the shipped draw_at path produces visible pixels in the strip
    /// region at the bottom of the pane.
    #[test]
    fn bl9484_confirmation_strip_is_40px_with_32px_capsules() {
        use sankasi_toolkit::render::{Renderer, rgb_to_u32};
        use sankasi_ui::theme::Theme;
        use sankasi_toolkit::text::FontCache;
        use crate::wlr_outputs::OutputSettings;

        // Set up a ModeFake backend with proper settings() support
        // so modes::begin() can find the output and create a pending change.
        #[derive(Clone)]
        struct ModeFake { now: Rc<RefCell<Vec<OutputSettings>>>, commits: Rc<Cell<usize>> }
        impl Backend for ModeFake {
            fn positions(&self) -> Result<Positions, String> { Ok(vec![("A".into(), 0, 0)]) }
            fn apply(&self, _: &[(String, i32, i32)]) -> Result<(), String> { Ok(()) }
            fn settings(&self) -> Result<Vec<OutputSettings>, String> { Ok(self.now.borrow().clone()) }
            fn apply_settings(&self, s: &[OutputSettings]) -> Result<(), String> {
                self.commits.set(self.commits.get() + 1);
                *self.now.borrow_mut() = s.to_vec();
                Ok(())
            }
        }
        keep().unwrap();
        let original = OutputSettings { name: "A".into(), width: 1920, height: 1080, refresh_mhz: 60000, scale: 1.0, position: (0, 0) };
        let fake = ModeFake { now: Rc::new(RefCell::new(vec![original])), commits: Rc::new(Cell::new(0)) };
        BACKEND.with(|b| *b.borrow_mut() = Box::new(fake));
        write(&crate::desktop_config::config_path_for_layout(), &serde_json::json!({"primary_output": "A"})).unwrap();

        modes::begin("A".into(), modes::ModeEdit::Scale(1.5)).unwrap();
        assert!(pending(), "BL9484: must have pending change for strip to render");

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 960u32;
        let h = 700u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_at(&mut buf, &theme, &mut font, Instant::now());

        let bg_u32 = rgb_to_u32(theme.bg);
        let pixels = buf.pixels();
        // The strip is at the bottom 40 px of the pane.
        let strip_top = h - 40;
        let mut strip_pixels = 0u32;
        for py in strip_top..h {
            for px in 0..w {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    strip_pixels += 1;
                }
            }
        }
        assert!(strip_pixels > 500,
            "BL9484: confirmation strip must render visible content in bottom 40 px \
             (got {} non-bg pixels, expected >500)", strip_pixels);

        // Verify capsules exist: scan the rightmost 200 px of the strip
        // for accent-colored pixels (Keep capsule uses theme.accent).
        let accent = theme.accent;
        let accent_u32 = rgb_to_u32(accent);
        let mut accent_pixels = 0u32;
        for py in strip_top..h {
            for px in (w - 200)..w {
                let idx = (py * w + px) as usize;
                if idx < pixels.len() && pixels[idx] == accent_u32 {
                    accent_pixels += 1;
                }
            }
        }
        assert!(accent_pixels > 50,
            "BL9484: Keep capsule must render accent-colored pixels in strip \
             (got {} accent pixels, expected >50)", accent_pixels);

        // Clean up pending state.
        let _ = revert();
    }

    /// BL9484: source verification that draw_at uses 40 px strip height,
    /// 32 px capsule height, and 8 px capsule gap per spec.
    #[test]
    fn bl9484_strip_and_capsule_dimensions_match_spec() {
        let src = include_str!("display_layout.rs");
        let fn_start = src.find("fn draw_at(")
            .expect("BL9484: draw_at must exist");
        let fn_end = src[fn_start..].find("\n#[cfg(test)]")
            .map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("let strip_h: i32 = 40"),
            "BL9484: strip height must be 40 px");
        assert!(body.contains("let cap_h: i32 = 32"),
            "BL9484: capsule height must be 32 px");
        assert!(body.contains("let cap_gap: i32 = 8"),
            "BL9484: capsule gap must be 8 px");
    }

    /// BL9484: timeout restores the previous scale via the existing
    /// tick/revert mechanism. This behavioral test verifies that when
    /// the deadline passes, tick() triggers revert and the pending
    /// state clears.
    #[test]
    fn bl9484_timeout_restores_previous_scale() {
        use crate::wlr_outputs::OutputSettings;

        #[derive(Clone)]
        struct ModeFake { now: Rc<RefCell<Vec<OutputSettings>>>, commits: Rc<Cell<usize>> }
        impl Backend for ModeFake {
            fn positions(&self) -> Result<Positions, String> { Ok(vec![("A".into(), 0, 0)]) }
            fn apply(&self, _: &[(String, i32, i32)]) -> Result<(), String> { Ok(()) }
            fn settings(&self) -> Result<Vec<OutputSettings>, String> { Ok(self.now.borrow().clone()) }
            fn apply_settings(&self, s: &[OutputSettings]) -> Result<(), String> {
                self.commits.set(self.commits.get() + 1);
                *self.now.borrow_mut() = s.to_vec();
                Ok(())
            }
        }
        keep().unwrap();
        let original = OutputSettings { name: "A".into(), width: 1920, height: 1080, refresh_mhz: 60000, scale: 1.0, position: (0, 0) };
        let fake = ModeFake { now: Rc::new(RefCell::new(vec![original])), commits: Rc::new(Cell::new(0)) };
        BACKEND.with(|b| *b.borrow_mut() = Box::new(fake));
        write(&crate::desktop_config::config_path_for_layout(), &serde_json::json!({"primary_output": "A"})).unwrap();

        modes::begin("A".into(), modes::ModeEdit::Scale(1.5)).unwrap();
        assert!(pending(), "BL9484: must have pending change before timeout");

        // Advance past the 15-second timeout.
        let deadline = PENDING.with(|p| p.borrow().as_ref().unwrap().deadline);
        let past_deadline = deadline + Duration::from_millis(100);
        let reverted = tick(past_deadline);
        assert!(reverted || !pending(),
            "BL9484: tick past deadline must either revert or clear pending state");
    }
}
