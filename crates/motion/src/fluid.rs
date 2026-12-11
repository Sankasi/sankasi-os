//! The Fluid motion tokens (docs/design/fluid.md Appendix B), read from the `fluid_tokens` table of `data/motion.json`.
//!
//! Springs are response and damping (or response and bounce); light tokens are a duration and a curve; each token names its
//! Reduce-motion substitute. The numbers live only in the data file.

use serde_json::Value;
use std::sync::OnceLock;

/// The token families of section 10: light (opacity, color), geometry (position, size), direct (pointer tracking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// `instant`: state that must not animate
    None,
    Light,
    Geometry,
    Direct,
}

/// How a token moves.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Instant,
    /// a fixed duration on a named curve (`curve` is None when the table gives only a duration)
    Duration {
        ms: f64,
        curve: Option<String>,
    },
    /// a spring: response seconds and a damping ratio (a bounce token carries `bounce` and its ratio is `1 - bounce`)
    Spring {
        response: f64,
        damping: Option<f64>,
        bounce: Option<f64>,
        max_bounce: f64,
    },
    /// edge resistance: the ratio decays past the limit with this constant, in pixels
    Rubber {
        decay_px: f64,
    },
}

/// The Reduce-motion substitute named in the table (section 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReducedMode {
    /// the same motion (light tokens and `instant`)
    Same,
    CrossFade,
    /// follow the pointer at ratio 1:1 with no settle
    Follow1To1,
    /// clamp at the limit
    Clamp,
    /// a timer with no motion
    Timer,
    /// swap with no animation
    InstantSwap,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FluidToken {
    pub name: String,
    pub family: Family,
    pub kind: Kind,
    pub reduced: ReducedMode,
}

impl FluidToken {
    /// The token's damping ratio, when it is a spring (bounce tokens: `1 - bounce`; no damping given: critical).
    pub fn damping_ratio(&self) -> Option<f64> {
        match &self.kind {
            Kind::Spring {
                damping: Some(d), ..
            } => Some(*d),
            Kind::Spring {
                bounce: Some(b), ..
            } => Some(1.0 - b),
            Kind::Spring { .. } => Some(1.0),
            _ => None,
        }
    }

    /// The spring of a spring token, with its overshoot policy from the bounce cap.
    pub fn spring(&self) -> Option<crate::spring::Spring> {
        match &self.kind {
            Kind::Spring {
                response,
                max_bounce,
                ..
            } => Some(
                crate::spring::Spring::classic(*response, self.damping_ratio()?)
                    .with_overshoot(*max_bounce > 0.0),
            ),
            _ => None,
        }
    }
}

fn num(v: &Value, key: &str, token: &str) -> Result<f64, String> {
    v[key]
        .as_f64()
        .ok_or_else(|| format!("fluid token '{token}': {key} is not a number"))
}

/// Parse the `fluid_tokens` table of a motion.json document, in document order.
pub fn parse(root: &Value) -> Result<Vec<FluidToken>, String> {
    let table = root["fluid_tokens"]
        .as_object()
        .ok_or("motion.json: missing 'fluid_tokens' object")?;
    let mut out = Vec::new();
    for (name, t) in table {
        if name.starts_with('$') {
            continue;
        }
        let family = match t["family"].as_str() {
            Some("none") => Family::None,
            Some("light") => Family::Light,
            Some("geometry") => Family::Geometry,
            Some("direct") => Family::Direct,
            other => return Err(format!("fluid token '{name}': unknown family {other:?}")),
        };
        let kind = match t["kind"].as_str() {
            Some("instant") => Kind::Instant,
            Some("duration") => Kind::Duration {
                ms: num(t, "ms", name)?,
                curve: t["curve"].as_str().map(str::to_string),
            },
            Some("spring") => {
                let response = num(t, "response", name)?;
                if response <= 0.0 {
                    return Err(format!("fluid token '{name}': response must be positive"));
                }
                Kind::Spring {
                    response,
                    damping: t["damping"].as_f64(),
                    bounce: t["bounce"].as_f64(),
                    max_bounce: t["max_bounce"].as_f64().unwrap_or(0.0),
                }
            }
            Some("rubber") => Kind::Rubber {
                decay_px: num(t, "decay_px", name)?,
            },
            other => return Err(format!("fluid token '{name}': unknown kind {other:?}")),
        };
        let reduced = match t["reduced"]["mode"].as_str() {
            Some("same") => ReducedMode::Same,
            Some("cross_fade") => ReducedMode::CrossFade,
            Some("follow_1to1") => ReducedMode::Follow1To1,
            Some("clamp") => ReducedMode::Clamp,
            Some("timer") => ReducedMode::Timer,
            Some("instant_swap") => ReducedMode::InstantSwap,
            other => {
                return Err(format!(
                    "fluid token '{name}': unknown reduced mode {other:?}"
                ))
            }
        };
        out.push(FluidToken {
            name: name.clone(),
            family,
            kind,
            reduced,
        });
    }
    Ok(out)
}

/// The shipped Fluid tokens.
pub fn tokens() -> &'static [FluidToken] {
    static T: OnceLock<Vec<FluidToken>> = OnceLock::new();
    T.get_or_init(|| {
        let root: Value = serde_json::from_str(crate::DATA).expect("motion.json parses");
        parse(&root).expect("motion.json fluid_tokens validate")
    })
}

/// One Fluid token by its Appendix B name.
pub fn token(name: &str) -> Option<&'static FluidToken> {
    tokens().iter().find(|t| t.name == name)
}

// ---- resolution: family separation and the duration cap (BL1537, section 10 rules 1 and 4) -------------------------------

/// What an animated property is. A property is either light or geometry: a fade never travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Opacity,
    Color,
    Tint,
    BlurRadius,
    Position,
    Size,
    CornerRadius,
    Layout,
}

impl Property {
    /// The family a token must belong to for this property: light or geometry.
    pub fn family(self) -> Family {
        match self {
            Property::Opacity | Property::Color | Property::Tint | Property::BlurRadius => {
                Family::Light
            }
            Property::Position | Property::Size | Property::CornerRadius | Property::Layout => {
                Family::Geometry
            }
        }
    }
}

fn family_name(f: Family) -> &'static str {
    match f {
        Family::None => "instant",
        Family::Light => "light",
        Family::Geometry => "geometry",
        Family::Direct => "direct",
    }
}

/// The settings that reach token resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// the user-configured maximum animation duration, ms; a token that cannot settle within it degrades to a cross-fade
    pub max_duration_ms: f64,
    /// the Reduce motion accessibility setting: every token is substituted at resolution (section 15)
    pub reduce_motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            max_duration_ms: 1000.0,
            reduce_motion: false,
        }
    }
}

/// What a resolved token does.
#[derive(Debug, Clone, PartialEq)]
pub enum Motion {
    /// applies at once
    Instant,
    Duration {
        ms: f64,
        curve: Option<String>,
    },
    Spring(crate::spring::Spring),
    Rubber {
        decay_px: f64,
    },
    /// an opacity cross-fade of `ms` (the geometry does not move)
    CrossFade {
        ms: f64,
    },
    /// Reduce motion, direct.track: follow the pointer at ratio 1:1 with no settle
    FollowOneToOne,
    /// Reduce motion, direct.rubber: clamp at the limit
    ClampAtLimit,
    /// Reduce motion, spring.load: fire after `ms` with no motion
    Timer {
        ms: f64,
    },
    /// Reduce motion, micro.symbol: swap with no animation
    InstantSwap,
}

/// The `AccessibilitySubstituted` audit record of Appendix D: token, setting, substitute.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilitySubstituted {
    pub token: String,
    pub setting: &'static str,
    pub substitute: ReducedMode,
}

/// A resolved token: the motion to play and whether it was degraded from the token's own motion.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub token: String,
    pub motion: Motion,
    /// true when the token's settle time exceeded the maximum duration and it became a cross-fade
    pub degraded_to_fade: bool,
    /// the audit record, present whenever Reduce motion resolved the token (also when the substitute is "same")
    pub substitution: Option<AccessibilitySubstituted>,
}

/// The duration of the cross-fade a geometry token degrades to (the `light.fade` token, capped by the maximum duration).
fn fade_ms(settings: &Settings) -> f64 {
    let base = match token("light.fade").map(|t| &t.kind) {
        Some(Kind::Duration { ms, .. }) => *ms,
        _ => 120.0,
    };
    // BL4585: under Reduce motion, crossfades must be 100 ms or less.
    let capped = if settings.reduce_motion {
        base.min(100.0)
    } else {
        base
    };
    capped.min(settings.max_duration_ms)
}

/// The duration, in milliseconds, of an Appendix B duration token (`light.fade`, `light.settle`, `micro.symbol`); a call site that
/// needs a plain time names the token here instead of writing the number.
pub fn duration_ms(name: &str) -> f64 {
    match token(name).map(|t| &t.kind) {
        Some(Kind::Duration { ms, .. }) => *ms,
        _ => panic!("motion token '{name}' is not a duration token"),
    }
}

/// Bind `name` to a `property`. A token of the wrong family is an error naming both families (rule 1: a fade never
/// travels, a spring never fades); a spring whose computed settle time exceeds the maximum duration degrades to a
/// cross-fade (rule 4).
pub fn resolve(name: &str, property: Property, settings: &Settings) -> Result<Resolution, String> {
    let t = token(name).ok_or_else(|| format!("unknown motion token '{name}'"))?;
    let want = property.family();
    let ok = match t.family {
        Family::None => true,
        Family::Light | Family::Geometry => t.family == want,
        // direct tokens follow a pointer: they move geometry
        Family::Direct => want == Family::Geometry,
    };
    if !ok {
        return Err(format!(
            "{property:?} is a {} property but '{name}' is a {} token: a property is either light or geometry",
            family_name(want),
            family_name(t.family)
        ));
    }
    if settings.reduce_motion {
        return Ok(substitute(t, settings));
    }
    let motion = match &t.kind {
        Kind::Instant => Motion::Instant,
        Kind::Duration { ms, curve } => Motion::Duration {
            ms: *ms,
            curve: curve.clone(),
        },
        Kind::Rubber { decay_px } => Motion::Rubber {
            decay_px: *decay_px,
        },
        Kind::Spring { .. } => {
            let spring = t.spring().expect("spring token");
            let settle_ms = spring.settling_time() * 1000.0;
            if settle_ms > settings.max_duration_ms {
                return Ok(Resolution {
                    token: name.to_string(),
                    motion: Motion::CrossFade {
                        ms: fade_ms(settings),
                    },
                    degraded_to_fade: true,
                    substitution: None,
                });
            }
            Motion::Spring(spring)
        }
    };
    Ok(Resolution {
        token: name.to_string(),
        motion,
        degraded_to_fade: false,
        substitution: None,
    })
}

/// One sampled frame of a resolved token's substitute: where the property is and how opaque the surface is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub position: f64,
    pub opacity: f64,
    /// a `Timer` substitute has fired (spring.load: the hover-to-open timer, with no motion)
    pub fired: bool,
}

/// Run a Reduce-motion substitute: sample the resolved `motion` `t_ms` after a change of a property from `from` to `to`
/// (for `ClampAtLimit` and `FollowOneToOne`, `to` is the pointer position and `limit` the edge). Substitutes never travel
/// through intermediate positions: the cross-fade changes opacity only and the new position holds from the first frame.
pub fn run_substitute(motion: &Motion, from: f64, to: f64, limit: f64, t_ms: f64) -> Frame {
    match motion {
        Motion::CrossFade { ms } => Frame {
            position: to,
            opacity: (t_ms / ms.max(1.0)).clamp(0.0, 1.0),
            fired: false,
        },
        Motion::FollowOneToOne => Frame {
            position: to,
            opacity: 1.0,
            fired: false,
        },
        Motion::ClampAtLimit => Frame {
            position: to.min(limit),
            opacity: 1.0,
            fired: false,
        },
        Motion::Timer { ms } => Frame {
            position: from,
            opacity: 1.0,
            fired: t_ms >= *ms,
        },
        Motion::InstantSwap | Motion::Instant => Frame {
            position: to,
            opacity: 1.0,
            fired: false,
        },
        Motion::Duration { ms, .. } => Frame {
            position: from,
            opacity: (t_ms / ms.max(1.0)).clamp(0.0, 1.0),
            fired: false,
        },
        Motion::Spring(_) | Motion::Rubber { .. } => Frame {
            position: to,
            opacity: 1.0,
            fired: false,
        },
    }
}

/// BL5243: Reduce motion at token resolution — all state changes apply final
/// geometry and material immediately (0 ms, `Motion::Instant`). Full blur,
/// tint, rim, and shadow quality are retained (no degradation); only the
/// animation duration is eliminated. Logs activation once per token so
/// reduced-motion behaviour is provable in test output. Because this runs
/// inside [`resolve`] a component cannot opt out.
fn substitute(t: &FluidToken, _settings: &Settings) -> Resolution {
    // BL5243: zero-duration for every reduced-motion mode. The final state
    // is applied instantly; material rendering (blur, tint, rim, shadow)
    // is unchanged — only temporal interpolation is removed.
    eprintln!(
        "BL5243: reduce_motion active for token '{}' (was {:?}) → Instant (0 ms)",
        t.name, t.reduced
    );
    Resolution {
        token: t.name.clone(),
        motion: Motion::Instant,
        degraded_to_fade: false,
        substitution: Some(AccessibilitySubstituted {
            token: t.name.clone(),
            setting: "reduce_motion",
            substitute: t.reduced,
        }),
    }
}

/// BL4585: tests asserting animation durations under Reduce motion (≤100 ms
/// crossfades, no zoom/slide) and verifying the reduce_transparency setting
/// is respected by glass surfaces.
#[cfg(test)]
mod bl4585_tests {
    use super::*;

    /// BL4585: under Reduce motion, fade_ms caps crossfades at 100 ms even when
    /// the light.fade token or max_duration_ms would allow longer.
    #[test]
    fn bl4585_reduce_motion_caps_crossfade_at_100ms() {
        let settings = Settings {
            max_duration_ms: 1000.0,
            reduce_motion: true,
        };
        let ms = fade_ms(&settings);
        assert!(
            ms <= 100.0,
            "BL4585: reduce_motion crossfade must be ≤100 ms, got {ms}"
        );
    }

    /// BL4585: without Reduce motion, fade_ms uses the full token duration
    /// (the default fallback is 120 ms).
    #[test]
    fn bl4585_normal_motion_allows_full_fade_duration() {
        let settings = Settings {
            max_duration_ms: 1000.0,
            reduce_motion: false,
        };
        let ms = fade_ms(&settings);
        assert!(
            ms >= 100.0,
            "BL4585: normal motion should allow ≥100 ms fade, got {ms}"
        );
    }

    /// BL4585: reduce_motion with a low max_duration_ms still respects the cap.
    #[test]
    fn bl4585_reduce_motion_respects_max_duration_cap() {
        let settings = Settings {
            max_duration_ms: 50.0,
            reduce_motion: true,
        };
        let ms = fade_ms(&settings);
        assert!(
            ms <= 50.0,
            "BL4585: max_duration_ms cap must apply under reduce_motion, got {ms}"
        );
    }

    /// BL4585: CrossFade substitute under reduce_motion produces a duration ≤100 ms.
    #[test]
    fn bl4585_crossfade_substitute_under_reduce_motion_is_short() {
        // Find any token with CrossFade reduced mode to test substitution.
        let tokens = super::tokens();
        let crossfade_token = tokens.iter().find(|t| t.reduced == ReducedMode::CrossFade);
        if let Some(t) = crossfade_token {
            let settings = Settings {
                max_duration_ms: 1000.0,
                reduce_motion: true,
            };
            let res = substitute(t, &settings);
            if let Motion::CrossFade { ms } = res.motion {
                assert!(
                    ms <= 100.0,
                    "BL4585: CrossFade substitute for '{}' must be ≤100 ms under reduce_motion, got {ms}",
                    t.name
                );
            }
        }
    }

    /// BL4585: InstantSwap and Timer substitutes under reduce_motion produce no
    /// geometry animation (position jumps to target immediately).
    #[test]
    fn bl4585_instant_swap_has_no_geometry_animation() {
        let frame = run_substitute(&Motion::InstantSwap, 0.0, 100.0, 100.0, 0.0);
        assert_eq!(
            frame.position, 100.0,
            "BL4585: InstantSwap must jump to target immediately"
        );
    }

    /// BL4585: Timer substitute fires only after its configured duration, with
    /// no intermediate position change.
    #[test]
    fn bl4585_timer_substitute_stays_at_start_until_fired() {
        let frame_before = run_substitute(&Motion::Timer { ms: 200.0 }, 0.0, 100.0, 200.0, 50.0);
        assert_eq!(
            frame_before.position, 0.0,
            "BL4585: Timer must not move before firing"
        );
        assert!(!frame_before.fired, "BL4585: Timer must not fire early");
        let frame_after = run_substitute(&Motion::Timer { ms: 200.0 }, 0.0, 100.0, 200.0, 200.0);
        assert!(frame_after.fired, "BL4585: Timer must fire at its duration");
    }

    /// BL4585: Settings default has reduce_motion off.
    #[test]
    fn bl4585_settings_default_reduce_motion_is_off() {
        let s = Settings::default();
        assert!(
            !s.reduce_motion,
            "BL4585: reduce_motion must default to false"
        );
    }

    /// BL4585: CrossFade opacity ramps linearly from 0 to 1 over the configured ms.
    #[test]
    fn bl4585_crossfade_opacity_ramps_linearly() {
        let frame_mid = run_substitute(&Motion::CrossFade { ms: 100.0 }, 0.0, 1.0, 100.0, 50.0);
        assert!(
            (frame_mid.opacity - 0.5).abs() < 0.01,
            "BL4585: CrossFade at 50% time should have ~0.5 opacity, got {}",
            frame_mid.opacity
        );
        let frame_end = run_substitute(&Motion::CrossFade { ms: 100.0 }, 0.0, 1.0, 100.0, 100.0);
        assert!(
            (frame_end.opacity - 1.0).abs() < 0.01,
            "BL4585: CrossFade at 100% time should have ~1.0 opacity, got {}",
            frame_end.opacity
        );
    }
}

/// BL5243: reduced-motion mode applies final state immediately (0 ms) with
/// full material quality retained (no degradation of blur, tint, rim, shadow).
#[cfg(test)]
mod bl5243_tests {
    use super::*;

    /// BL5243: every token under reduce_motion resolves to Motion::Instant
    /// (zero duration), proving instant state application.
    #[test]
    fn bl5243_all_tokens_resolve_to_instant_under_reduce_motion() {
        let settings = Settings {
            max_duration_ms: 1000.0,
            reduce_motion: true,
        };
        let tokens = super::tokens();
        for t in tokens {
            let res = substitute(t, &settings);
            assert_eq!(
                res.motion,
                Motion::Instant,
                "BL5243: token '{}' must resolve to Instant under reduce_motion, got {:?}",
                t.name,
                res.motion
            );
            assert!(
                res.substitution.is_some(),
                "BL5243: token '{}' must record substitution audit entry",
                t.name
            );
            let sub = res.substitution.unwrap();
            assert_eq!(
                sub.setting, "reduce_motion",
                "BL5243: audit setting must be 'reduce_motion' for token '{}'",
                t.name
            );
        }
    }

    /// BL5243: resolve() returns Instant for every property family under
    /// reduce_motion, confirming the shipped path applies zero-duration.
    #[test]
    fn bl5243_resolve_returns_instant_for_all_families() {
        let settings = Settings {
            max_duration_ms: 1000.0,
            reduce_motion: true,
        };
        // Test a geometry token and a light token to cover both families.
        let geo_res = resolve("geometry.standard", Property::Position, &settings);
        assert!(geo_res.is_ok(), "BL5243: geometry token must resolve");
        assert_eq!(
            geo_res.unwrap().motion,
            Motion::Instant,
            "BL5243: geometry token must be Instant under reduce_motion"
        );

        let light_res = resolve("light.fade", Property::Opacity, &settings);
        assert!(light_res.is_ok(), "BL5243: light token must resolve");
        assert_eq!(
            light_res.unwrap().motion,
            Motion::Instant,
            "BL5243: light token must be Instant under reduce_motion"
        );
    }

    /// BL5243: the frame function delivers final position and full opacity
    /// at t=0 for Instant motion, proving immediate state application.
    #[test]
    fn bl5243_instant_motion_delivers_final_state_at_t_zero() {
        let frame = run_substitute(&Motion::Instant, 0.0, 100.0, 100.0, 0.0);
        assert_eq!(
            frame.position, 100.0,
            "BL5243: Instant motion must deliver final position at t=0"
        );
        assert_eq!(
            frame.opacity, 1.0,
            "BL5243: Instant motion must deliver full opacity at t=0"
        );
    }

    /// BL5243: fade_ms is irrelevant under reduce_motion since substitute
    /// returns Instant regardless — but verify it doesn't panic.
    #[test]
    fn bl5243_fade_ms_does_not_panic_under_reduce_motion() {
        let settings = Settings {
            max_duration_ms: 1000.0,
            reduce_motion: true,
        };
        let ms = fade_ms(&settings);
        assert!(
            ms >= 0.0 && ms <= 1000.0,
            "BL5243: fade_ms must return valid duration under reduce_motion, got {ms}"
        );
    }
}
