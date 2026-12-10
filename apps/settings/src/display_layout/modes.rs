//! Mode controls share the layout preview's confirmation, error and rollback UI.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
#[derive(Clone, Debug)]
pub enum ModeEdit {
    Resolution(u32, u32),
    Refresh(u32),
    Scale(f64),
    /// BL1523: a "Looks like W x H" mode: the logical desktop and the scale it implies on this monitor (may be fractional)
    LooksLike(u32, u32, f64),
}

pub(super) fn begin(name: String, edit: ModeEdit) -> Result<(), String> {
    if pending() {
        return Err("Keep or revert the current display preview first".into());
    }
    let previous = read(&crate::desktop_config::config_path_for_layout())?;
    let original = BACKEND.with(|b| b.borrow().settings())?;
    let mut desired = original.clone();
    let primary = crate::desktop_config::published_outputs()
        .into_iter()
        .find(|p| p.primary && desired.iter().any(|h| h.name == p.name))
        .map(|p| p.name)
        .or_else(|| desired.first().map(|h| h.name.clone()));
    let head = desired
        .iter_mut()
        .find(|h| h.name == name)
        .ok_or("The selected display disconnected")?;
    match edit {
        ModeEdit::Resolution(w, h) => {
            head.width = i32::try_from(w).map_err(|_| "Resolution too large")?;
            head.height = i32::try_from(h).map_err(|_| "Resolution too large")?;
            if let Some(published) = crate::desktop_config::published_outputs()
                .into_iter()
                .find(|o| o.name == name)
            {
                if let Some(refresh) = published
                    .modes
                    .iter()
                    .filter(|m| m.0 == w && m.1 == h)
                    .map(|m| (m.2 * 1000.0).round() as i32)
                    .filter(|hz| *hz > 0)
                    .min_by_key(|hz| (*hz as i64 - head.refresh_mhz as i64).abs())
                {
                    head.refresh_mhz = refresh;
                }
            }
        }
        ModeEdit::Refresh(hz) => {
            head.refresh_mhz = i32::try_from(hz.checked_mul(1000).ok_or("Refresh too large")?)
                .map_err(|_| "Refresh too large")?
        }
        ModeEdit::Scale(scale) => head.scale = scale,
        ModeEdit::LooksLike(_, _, scale) => head.scale = scale,
    }
    let looks_like = match &edit { ModeEdit::LooksLike(w, h, _) => Some((*w, *h)), _ => None };
    if head.width <= 0
        || head.height <= 0
        || head.refresh_mhz <= 0
        || !head.scale.is_finite()
        || (looks_like.is_none()
            && (!(1.0..=3.0).contains(&head.scale)
                || (head.scale * 4.0 - (head.scale * 4.0).round()).abs() > 0.000001))
        || (looks_like.is_some() && !(0.5..=4.0).contains(&head.scale))
    {
        return Err("Invalid display mode or scale".into());
    }
    let mut next = previous.clone();
    for key in ["output_modes", "output_scales", "output_refresh"] {
        if !next.get(key).is_some_and(Value::is_object) {
            next[key] = serde_json::json!({});
        }
    }
    next["output_modes"][&name] =
        serde_json::json!({"width":head.width,"height":head.height,"refresh_mhz":head.refresh_mhz});
    // The scan-out primary uses display_scale; preserve any legacy connector
    // entry, which must not override the primary's global choice.
    if primary.as_deref() != Some(&name) {
        next["output_scales"][&name] = serde_json::json!(head.scale);
        if !next.get("output_looks_like").is_some_and(Value::is_object) {
            next["output_looks_like"] = serde_json::json!({});
        }
        match looks_like {
            Some((w, h)) => next["output_looks_like"][&name] = serde_json::json!([w, h]),
            None => { next["output_looks_like"].as_object_mut().map(|o| o.remove(&name)); }
        }
    }
    next["output_refresh"][&name] =
        serde_json::json!((head.refresh_mhz as f64 / 1000.0).round() as u32);
    if primary.as_deref() == Some(&name) {
        next["display_width"] = serde_json::json!(head.width);
        next["display_height"] = serde_json::json!(head.height);
        next["display_refresh_hz"] =
            serde_json::json!((head.refresh_mhz as f64 / 1000.0).round() as u32);
        // the scale as a plain number for readers that do not know Looks like (never below 1: they ignore anything lower)
        next["display_scale"] = serde_json::json!(head.scale.max(1.0));
        match looks_like {
            Some((w, h)) => next["display_looks_like"] = serde_json::json!([w, h]),
            None => { next.as_object_mut().map(|o| o.remove("display_looks_like")); }
        }
    }
    BACKEND.with(|b| b.borrow().apply_settings(&desired))?;
    if let Err(error) = write_policy(&next) {
        let rollback = BACKEND.with(|b| b.borrow().apply_settings(&original));
        return Err(format!(
            "Could not save display settings: {error}; restoring displays: {rollback:?}"
        ));
    }
    ERROR.with(|e| *e.borrow_mut() = None);
    KEEP_FOCUS.with(|f| f.set(false));
    PENDING.with(|p| {
        *p.borrow_mut() = Some(Preview {
            modes: Some((original, desired)),
            previous,
            next,
            positions: Vec::new(),
            desired: Vec::new(),
            deadline: Instant::now() + TIMEOUT,
            rollback_failed: false,
        })
    });
    Ok(())
}
