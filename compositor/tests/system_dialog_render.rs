//! The system dialog, rendered through the real compose path (TrustedFrame) for every variant: one clean surface (no
//! stacked bars), the theme's roles, a restrained scrim, the button faces, and the entrance/exit fade. Set SANKASI_SD_PNG_DIR
//! to also write each frame as a PNG (the PC-less look check).
use sankasi_compositor::consent::{ConsentSurface, Question};
use sankasi_compositor::shell::system_dialog::{DialogPose, Roles, Variant};
use sankasi_compositor::shell::{self, FrameCache};
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::theme::Theme;
use serde_json::json;
use std::time::{Duration, Instant};

const W: u32 = 1920;
const H: u32 = 1080;

fn question(
    variant: &str,
    title: &str,
    deny: &str,
    allow: &str,
    details: serde_json::Value,
    warning: &str,
) -> Question {
    Question::from_json(&json!({"id": 5, "nonce": "n", "who": "Mesh, from Sankasi OS, wants to", "what": "x", "how_long": "until you sign out",
        "app_id": "org.sankasi.mesh", "signer": "platform",
        "card": {"title": title, "glyph": "", "name": "", "lines": ["You can end it at any time from the bar at the top of the screen."],
                 "warning": warning, "note": "", "asked_by": "Asked by Mesh, from Sankasi OS", "allow": allow, "deny": deny,
                 "variant": variant, "details": details}}))
    .unwrap()
}

fn all() -> Vec<(Variant, Question)> {
    let d = json!([
        ["Device", "12e55542"],
        [
            "Access",
            "View only: it can see the screen but cannot control it"
        ],
        ["Duration", "until you sign out"]
    ]);
    vec![
        (
            Variant::Permission,
            question(
                "permission",
                "Allow Mesh to view your screen?",
                "Don't Allow",
                "Allow Screen Sharing",
                d.clone(),
                "",
            ),
        ),
        (
            Variant::Confirmation,
            question(
                "confirmation",
                "Quit Notes?",
                "Cancel",
                "Quit",
                json!([]),
                "",
            ),
        ),
        (
            Variant::Warning,
            question(
                "warning",
                "Install Demo Program?",
                "Cancel",
                "Install",
                json!([["Publisher", "Example"]]),
                "This app is not from Sankasi OS. Its installer can change system files.",
            ),
        ),
        (
            Variant::Error,
            question(
                "error",
                "Could not save",
                "",
                "OK",
                json!([]),
                "The disk is full.",
            ),
        ),
        (
            Variant::Authentication,
            question(
                "authentication",
                "Unlock Coffer?",
                "Cancel",
                "Unlock",
                json!([]),
                "",
            ),
        ),
    ]
}

fn compose(q: Question, reduced: bool) -> (CompositorState, FrameCache) {
    let out = OutputConfig {
        name: "T".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    state.active_theme = Theme::default();
    state.active_theme.motion.reduce_motion = reduced;
    let mut fc = FrameCache::default();
    state.consent.ask(q);
    sankasi_compositor::consent::step(&mut state, None, Instant::now());
    let mut f = shell::trusted_surface::TrustedFrame::default();
    f.compose(&state, &mut fc, &state.consent);
    (state, fc)
}

fn at(fc: &FrameCache, x: i32, y: i32) -> [u8; 3] {
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    [fc.pixels[i], fc.pixels[i + 1], fc.pixels[i + 2]]
}

#[test]
fn every_variant_renders_one_clean_surface_in_the_theme_roles() {
    let roles = Roles::from_theme(&Theme::default());
    for (v, q) in all() {
        let (state, fc) = compose(q, true);
        let l = state.consent.layout.as_ref().unwrap();
        assert_eq!(l.variant, v);
        let p = l.panel;
        let mid = p.0 + p.2 / 2;
        // top and bottom edges: the border, then the popover role, never a second bar
        assert_eq!(at(&fc, mid, p.1), roles.border, "{v:?} top edge");
        assert_eq!(
            at(&fc, mid, p.1 + p.3 - 1),
            roles.border,
            "{v:?} bottom edge"
        );
        for dy in 3..8 {
            assert_eq!(
                at(&fc, mid + 17, p.1 + dy),
                roles.popover,
                "{v:?} below the top edge, row {dy}"
            );
            assert_eq!(
                at(&fc, mid + 17, p.1 + p.3 - 1 - dy),
                roles.popover,
                "{v:?} above the bottom edge, row {dy}"
            );
        }
        // outside the panel and its shadow the desktop is the scrimmed one, not black
        let far = at(&fc, 4, 4);
        // the headless desktop is the plain desktop role (23, 24, 25): the scrim keeps about two thirds of it, where the old one kept 28 %
        assert!(
            far[0] >= 13 && far[0] <= 20,
            "{v:?} the scrim is restrained: {far:?}"
        );
        // 480 logical px wide, 16 px corners: the corner pixel is not the popover
        assert_eq!(p.2, 480);
        assert_ne!(at(&fc, p.0, p.1), roles.popover);
        if let Ok(dir) = sankasi_env::var("SANKASI_SD_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            image::save_buffer(
                format!("{dir}/{}.png", v.name()),
                &fc.pixels,
                W,
                H,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

#[test]
fn the_dialog_fades_in_and_out_unless_motion_is_reduced() {
    let (v, q) = all().remove(0);
    assert_eq!(v, Variant::Permission);
    let mut s = ConsentSurface::default();
    s.ask(q);
    let t0 = Instant::now();
    assert!(s.alpha(t0) < 0.1, "starts transparent");
    let enter_ms = DialogPose::duration_ms(false, false);
    assert!(
        s.alpha(t0 + Duration::from_millis(enter_ms as u64 + 10)) >= 0.999,
        "ends opaque"
    );
    s.reduced_motion = true;
    assert_eq!(s.alpha(t0), 1.0);
    assert!(!s.animating(t0));
    let reduced_end = DialogPose::at(0, true, true);
    assert_eq!(reduced_end.alpha, 0.0);
}

#[test]
fn an_answered_dialog_stays_up_for_the_fade_out_then_gives_the_screen_back() {
    use sankasi_compositor::state::SessionLockState::Unlocked;
    let (_, q) = all().remove(0);
    let mut s = ConsentSurface::default();
    s.ask(q);
    let out = OutputConfig {
        name: "T".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    sankasi_compositor::shell::trusted_surface::ensure_layout(&mut s, &out);
    let now = Instant::now();
    s.tick(Unlocked, now);
    s.tick(Unlocked, now + Duration::from_millis(900));
    s.key(1, true); // Escape
    assert_eq!(s.take_decisions().len(), 1, "Escape answers no");
    assert!(s.holds(Unlocked) && s.closing(), "fading out");
    s.tick(Unlocked, Instant::now() + Duration::from_millis(500));
    assert!(!s.holds(Unlocked), "the screen is given back");
}
