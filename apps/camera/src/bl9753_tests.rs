//! BL9753 (pc5audit/camera-recovery-controls): the permission-denied state is a
//! frosted card with a prominent Open Settings action AND a visible Check Again
//! action. These tests render the shipped draw path, drive the real hit/act
//! input path, and walk the exact state sequence the window loop runs: deny →
//! Check Again → Checking → grant in Settings → live preview replaces the card.

use crate::backend::{Camera, Frame};
use crate::ui::{Access, CameraUi};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::standard::{button_face, ButtonKind, Phase};
use sankasi_ui::theme::Theme;
use std::path::Path;

const W: u32 = 800;
const H: u32 = 600;

fn denied_ui() -> (CameraUi, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let _g = crate::app::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut u = CameraUi::new(d.path().into(), d.path().into());
    u.access = Access::Denied;
    (u, d)
}

fn surface(theme: &Theme) -> [u8; 3] {
    sankasi_toolkit::window_focus::root(tok(theme, "surface"), theme)
}

/// The drawn text runs: (text, x, y, w, h).
fn draw_runs(u: &mut CameraUi, theme: &Theme, buf: &mut Renderer, w: u32, h: u32) -> Vec<(String, i32, i32, i32, i32)> {
    sankasi_toolkit::text::text_run_log_start();
    u.draw(buf, theme, &mut Fonts::new(), (w, h));
    sankasi_toolkit::text::text_run_log_take()
}

/// A real click through the shipped hover/press/release path at a hit's centre.
fn click(u: &mut CameraUi, id: &str) {
    let r = u.hits.rect_of(id).unwrap_or_else(|| panic!("no {id} hit: {:?}", u.hits.0.iter().map(|h| h.1.clone()).collect::<Vec<_>>()));
    let (x, y) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
    u.hover_at(x, y);
    u.press(x, y);
    u.release(x, y);
}

/// A camera that delivers one red/blue split frame, the seam the window uses.
struct Fake {
    frame: Frame,
    fresh: bool,
}

impl Camera for Fake {
    fn latest_frame(&self) -> Option<Frame> {
        Some(self.frame.clone())
    }
    fn take_new(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }
    fn start_recording(&mut self, _path: &Path, _bitrate_bps: u64) -> Result<(), String> {
        Ok(())
    }
    fn stop_recording(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn recording_bytes(&self) -> u64 {
        0
    }
    fn recording_ended(&mut self) -> bool {
        false
    }
}

fn split_frame() -> Frame {
    let (w, h) = (640u32, 360u32);
    let mut rgb = Vec::new();
    for _y in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(if x < w / 2 { &[220, 30, 30] } else { &[30, 30, 220] });
        }
    }
    Frame { w, h, rgb }
}

/// BL9753 headline: the denied card carries BOTH actions — a prominent primary
/// Open Settings and a visible secondary Check Again — stacked inside the
/// frosted card, each a real 36 px hit with its own accessible name.
#[test]
fn bl9753_denied_card_has_prominent_open_settings_and_visible_check_again() {
    for theme in [Theme::dark(), Theme::light()] {
        let (mut u, _d) = denied_ui();
        let mut buf = Renderer::new(W, H);
        let runs = draw_runs(&mut u, &theme, &mut buf, W, H);

        // both action labels are drawn in full
        assert!(runs.iter().any(|r| r.0 == "Open Settings"), "Open Settings is drawn: {runs:?}");
        assert!(runs.iter().any(|r| r.0 == "Check Again"), "Check Again is drawn: {runs:?}");
        // the explanation is still legible in the card
        assert!(runs.iter().any(|r| r.0 == "Camera access denied"), "the heading is drawn");

        let settings = u.hits.rect_of("settings").expect("the Open Settings hit");
        let check = u.hits.rect_of("check_again").expect("the Check Again hit");

        // both are proper 36 px actions, stacked (Check Again below Open Settings)
        assert_eq!(settings.3, 36, "Open Settings is a 36 px action");
        assert_eq!(check.3, 36, "Check Again is a 36 px action, not a tiny link");
        assert!(check.1 > settings.1, "Check Again sits below the prominent Open Settings");

        // Open Settings is the prominent primary (accent fill); Check Again is a
        // visible secondary (the ruled neutral face, not the accent)
        assert_eq!(pixel(&buf, settings.0 + 4, settings.1 + 18), tok(&theme, "accent"), "Open Settings has the primary accent fill");
        let secondary_face = button_face(ButtonKind::Secondary, Phase::Rest, theme.dark);
        assert_eq!(pixel(&buf, check.0 + 4, check.1 + 18), secondary_face, "Check Again has the secondary face");
        assert_ne!(pixel(&buf, check.0 + 4, check.1 + 18), tok(&theme, "accent"), "Check Again is not a second primary");

        // both sit on the frosted card, not the empty window: a probe in the
        // card's left padding at each button's height is frost, not surface
        let card_left = settings.0 + settings.2 / 2 - 210;
        for r in [settings, check] {
            assert_ne!(pixel(&buf, card_left + 6, r.1 + 18), surface(&theme), "the action sits on the frosted card");
        }

        // accessible names for both
        let tree = u.a11y_tree();
        assert_eq!(tree.nodes.iter().find(|n| n.key == "settings").unwrap().name, "Open Settings");
        assert_eq!(tree.nodes.iter().find(|n| n.key == "check_again").unwrap().name, "Check Again");
    }
}

/// BL9753: clicking Check Again raises the check_again request (and not
/// open_settings); clicking Open Settings still raises open_settings. Both go
/// through the real hit/act input path.
#[test]
fn bl9753_check_again_click_raises_the_recheck_request() {
    let (mut u, _d) = denied_ui();
    let mut buf = Renderer::new(W, H);
    let theme = Theme::dark();
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));

    assert!(!u.requests.check_again && !u.requests.open_settings);
    click(&mut u, "check_again");
    assert!(u.requests.check_again, "Check Again raises the re-check request");
    assert!(!u.requests.open_settings, "Check Again does not open Settings");

    // a fresh denied UI: Open Settings still works independently
    let (mut s, _d2) = denied_ui();
    let mut buf2 = Renderer::new(W, H);
    s.draw(&mut buf2, &theme, &mut Fonts::new(), (W, H));
    click(&mut s, "settings");
    assert!(s.requests.open_settings, "Open Settings raises its request");
    assert!(!s.requests.check_again, "Open Settings does not check again");
}

/// BL9753: R checks again from the denied state on the keyboard too, and Tab
/// reaches both actions.
#[test]
fn bl9753_check_again_is_reachable_by_keyboard() {
    let (mut u, _d) = denied_ui();
    let mut buf = Renderer::new(W, H);
    let theme = Theme::dark();
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    assert!(u.key(19, false), "R is taken in the denied state");
    assert!(u.requests.check_again, "R checks again");

    // Tab walks Open Settings then Check Again and comes back (no trap)
    let (mut t, _d2) = denied_ui();
    t.focus = None;
    let mut walked = Vec::new();
    for _ in 0..6 {
        let mut b = Renderer::new(W, H);
        t.draw(&mut b, &theme, &mut Fonts::new(), (W, H));
        assert!(t.key(15, false), "Tab is handled");
        let f = t.focus.clone().expect("Tab focuses a control");
        if walked.first() == Some(&f) {
            break;
        }
        walked.push(f);
    }
    assert_eq!(walked, vec!["settings".to_string(), "check_again".to_string()], "Tab reaches both actions: {walked:?}");
}

/// BL9753 headline test: deny access, grant it in Settings, and Check Again
/// replaces the denied state with a live preview. This walks the exact state
/// sequence the shipped window loop drives (requests.check_again → Checking →
/// spawn_open → Opened::Camera → go_live → Live), using the real UI methods and
/// the Camera seam the window holds.
#[test]
fn bl9753_deny_grant_then_check_again_replaces_the_state_with_a_live_preview() {
    let (mut u, _d) = denied_ui();
    let theme = Theme::dark();

    // 1. denied: the frosted card with both actions is shown, no preview
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    assert_eq!(u.access, Access::Denied);
    assert!(u.hits.rect_of("check_again").is_some(), "the denied card offers Check Again");
    assert!(u.preview_rect(W as i32, H as i32).is_none(), "no live preview while denied");

    // 2. the person presses Check Again (real input path)
    click(&mut u, "check_again");
    assert!(u.requests.check_again, "Check Again raised the request");

    // 3. the window loop consumes the request and drops into the Checking state
    //    (the shipped line: ui.access = Access::Checking; spawn_open(...))
    assert!(std::mem::take(&mut u.requests.check_again));
    u.access = Access::Checking;
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    assert!(u.hits.rect_of("check_again").is_none(), "the denied card is gone while checking");
    assert!(u.hits.rect_of("settings").is_none(), "no denied actions while checking");

    // 4. access was granted in Settings: the re-check opens the camera and the
    //    loop calls go_live (Opened::Camera). The preview runs.
    u.go_live(Box::new(Fake { frame: split_frame(), fresh: true }));
    u.tick(0);
    assert_eq!(u.access, Access::Live, "Check Again after a grant goes live");

    // 5. the live preview replaces the state: a real frame is letterboxed in,
    //    and neither denied action remains
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    assert_eq!(u.preview_rect(W as i32, H as i32), Some((0, 75, 800, 450)), "the live preview is letterboxed in");
    assert!(u.hits.rect_of("check_again").is_none(), "Check Again is gone once live");
    assert!(u.hits.rect_of("settings").is_none(), "the denied card is gone once live");
    // the shutter is back: the app is usable again
    assert!(u.hits.rect_of("shutter").is_some(), "the live controls return");
    // a preview pixel carries the frame (red left half mirrored to the right for the front camera)
    assert_ne!(pixel(&buf, 400, 300), surface(&theme), "the preview is drawn, not the empty surface");
}

/// BL9753: Check Again while still denied re-checks and stays denied (the broker
/// still says no) — the card returns rather than going live or blank.
#[test]
fn bl9753_check_again_while_still_denied_returns_the_card() {
    let (mut u, _d) = denied_ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    click(&mut u, "check_again");
    assert!(std::mem::take(&mut u.requests.check_again));
    u.access = Access::Checking;
    // the broker still denies: the loop receives Opened::Denied
    u.access = Access::Denied;
    let mut buf = Renderer::new(W, H);
    u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
    assert_eq!(u.access, Access::Denied);
    assert!(u.hits.rect_of("check_again").is_some(), "the denied card with Check Again returns");
    assert!(u.preview_rect(W as i32, H as i32).is_none(), "still no preview while denied");
}

/// BL9753: at the owner's 2x display scale both actions render at full logical
/// size and the Check Again label is legible (nothing clipped).
#[test]
fn bl9753_both_actions_are_legible_at_2x_scale() {
    let (mut u, _d) = denied_ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled_f(W, H, 2.0);
    let runs = draw_runs(&mut u, &theme, &mut buf, W, H);
    assert!(runs.iter().any(|r| r.0 == "Open Settings"), "Open Settings at 2x");
    assert!(runs.iter().any(|r| r.0 == "Check Again"), "Check Again at 2x");
    let settings = u.hits.rect_of("settings").unwrap();
    let check = u.hits.rect_of("check_again").unwrap();
    assert_eq!(settings.3, 36);
    assert_eq!(check.3, 36);
    // the primary accent fill rasterised at 2x
    assert_eq!(pixel(&buf, (settings.0 + 4) * 2, (settings.1 + 18) * 2), tok(&theme, "accent"));
    // the secondary face rasterised at 2x
    assert_eq!(pixel(&buf, (check.0 + 4) * 2, (check.1 + 18) * 2), button_face(ButtonKind::Secondary, Phase::Rest, theme.dark));
}
