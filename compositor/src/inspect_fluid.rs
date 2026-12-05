//! BL1637: what the inspector says about materials and motion substitutions (docs/design/fluid.md section 18, bullets 2 and 6).
//!
//! * "a surface's material is a token, and tokens are visible in the inspector": each window and shell band row of the inspect
//!   report carries its material token name (a key of design/tokens.json `material`), the cost class of that material and whether
//!   it is degraded;
//! * "under reduced motion, the inspector labels every substituted token so the substitution is auditable": the report lists every
//!   motion token (crates/motion `fluid_tokens`) with what it resolved to and, when Reduce motion substituted it, the
//!   `AccessibilitySubstituted` event (token, setting, substitute).
use crate::state::{CompositorState, ShellKind};
use sankasi_motion::fluid::{self, Family, Motion, Property, ReducedMode};
use serde_json::{json, Value};

/// The material token a window is drawn in: Aurora Glass `regular` (Windows, popovers: design/tokens.json `material.regular`).
pub const WINDOW_MATERIAL: &str = "regular";

/// The material token of a shell band: the bar material for the top bar's family (bar and its popovers), `thin` for the dock
/// (the Launch Rail), `regular` for the rest.
pub fn band_material(kind: ShellKind, namespace: &str) -> &'static str {
    if crate::shell::glass::bar_material(kind, namespace) {
        "bar"
    } else if kind == ShellKind::Dock {
        "thin"
    } else {
        "regular"
    }
}

/// The inspector's row for a surface's material: token name, cost class, blur radius and degraded state.
/// Cost class: `backdrop-blur` for a material that blurs what is under it (one blur pass of the token's radius), `flat` for one
/// that does not. Degraded: Reduce transparency swaps every material for its opaque fallback.
pub fn material_json(state: &CompositorState, token: &str) -> Value {
    let blur = crate::shell::glass::material_num(token, &["blur"]).unwrap_or(0.0);
    let degraded = state.display_modes.reduced_transparency;
    json!({
        "token": token,
        "cost_class": if blur > 0.0 { "backdrop-blur" } else { "flat" },
        "blur_px": blur,
        "degraded": degraded,
        "degraded_to": if degraded { json!("opaque-fallback") } else { Value::Null },
    })
}

/// The label of a Reduce-motion substitute, as the inspector prints it.
pub fn substitute_label(m: ReducedMode) -> &'static str {
    match m {
        ReducedMode::Same => "same",
        ReducedMode::CrossFade => "cross-fade",
        ReducedMode::Follow1To1 => "follow-1:1",
        ReducedMode::Clamp => "clamp",
        ReducedMode::Timer => "timer",
        ReducedMode::InstantSwap => "instant-swap",
    }
}

fn family_label(f: Family) -> &'static str {
    match f {
        Family::None => "instant",
        Family::Light => "light",
        Family::Geometry => "geometry",
        Family::Direct => "direct",
    }
}

fn motion_label(m: &Motion) -> &'static str {
    match m {
        Motion::Instant => "instant",
        Motion::Duration { .. } => "duration",
        Motion::Spring(_) => "spring",
        Motion::Rubber { .. } => "rubber",
        Motion::CrossFade { .. } => "cross-fade",
        Motion::FollowOneToOne => "follow-1:1",
        Motion::ClampAtLimit => "clamp",
        Motion::Timer { .. } => "timer",
        Motion::InstantSwap => "instant-swap",
    }
}

/// Every motion token with what it resolves to under the current Reduce motion setting, and the `AccessibilitySubstituted` event
/// when Reduce motion substituted it. The resolution is the runtime's own (`fluid::resolve`, which the components cannot bypass),
/// so a row here is what the compositor does, not a second opinion.
pub fn motion_tokens_json(state: &CompositorState) -> Vec<Value> {
    let reduce = crate::windows::motion::reduced(state);
    let settings = fluid::Settings { reduce_motion: reduce, ..Default::default() };
    fluid::tokens()
        .iter()
        .map(|t| {
            let property = match t.family {
                Family::Light => Property::Opacity,
                _ => Property::Position,
            };
            let r = fluid::resolve(&t.name, property, &settings);
            match r {
                Ok(res) => {
                    let mut row = json!({
                        "token": t.name,
                        "family": family_label(t.family),
                        "resolved": motion_label(&res.motion),
                        "degraded_to_fade": res.degraded_to_fade,
                        "substituted": res.substitution.is_some(),
                    });
                    if let Some(s) = &res.substitution {
                        row["event"] = json!({
                            "event": "AccessibilitySubstituted",
                            "token": s.token,
                            "setting": s.setting,
                            "substitute": substitute_label(s.substitute),
                        });
                    }
                    row
                }
                Err(e) => json!({"token": t.name, "family": family_label(t.family), "error": e}),
            }
        })
        .collect()
}

/// BL1634: record one `AccessibilitySubstituted` on the telemetry ring for every motion token Reduce motion substitutes now.
/// Call when the Reduce motion setting turns on (the ring then audits what the setting changed); returns how many were recorded.
pub fn record_substitutions(state: &mut CompositorState) -> usize {
    let settings = fluid::Settings { reduce_motion: crate::windows::motion::reduced(state), ..Default::default() };
    let mut found = Vec::new();
    for t in fluid::tokens() {
        let property = match t.family {
            Family::Light => Property::Opacity,
            _ => Property::Position,
        };
        if let Ok(res) = fluid::resolve(&t.name, property, &settings) {
            if let Some(s) = &res.substitution {
                found.push((s.token.to_string(), s.setting.to_string(), substitute_label(s.substitute).to_string()));
            }
        }
    }
    for (token, setting, substitute) in &found {
        state.telemetry.accessibility_substituted(token, setting, substitute);
    }
    found.len()
}

/// The report's `fluid` section.
pub fn fluid_json(state: &CompositorState) -> Value {
    json!({
        "reduce_motion": crate::windows::motion::reduced(state),
        "reduce_transparency": state.display_modes.reduced_transparency,
        "motion_tokens": motion_tokens_json(state),
        // BL1966: the shared-memory bytes each client's surfaces hold
        "client_shm": state.client_shm_diag.iter().map(|(label, bytes, surfaces)| json!({"client": label, "bytes": bytes, "surfaces": surfaces})).collect::<Vec<_>>(),
    })
}
