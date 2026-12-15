//! BL9721 (pc5audit/camera-permission-presentation): the camera permission
//! denial (and the shared no-camera / in-use recovery states) present as a
//! properly scaled frosted card — icon, explanation wrapped to a readable text
//! width, and the Open Settings action — not tiny floating text and a small
//! button on an empty window. These tests render the shipped draw path and
//! assert the card, its contents and their legibility at 1x and at the owner's
//! 2x display scale.

use crate::ui::{Access, CameraUi};
use sankasi_appui::{pixel, tok, Fonts};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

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

/// BL9721 headline: the denied state is a frosted card holding the icon, the
/// full explanation at a readable width, and a 36 px Open Settings action.
#[test]
fn bl9721_denied_recovery_is_a_frosted_card_with_icon_explanation_and_action() {
    for theme in [Theme::dark(), Theme::light()] {
        let (mut u, _d) = denied_ui();
        let mut buf = Renderer::new(800, 600);
        let runs = draw_runs(&mut u, &theme, &mut buf, 800, 600);

        // the heading and the FULL explanation are drawn (wrapped, not ellipsized away)
        assert!(runs.iter().any(|r| r.0 == "Camera access denied"), "the heading is drawn in full: {runs:?}");
        let body: String = runs.iter().filter(|r| r.0 != "Camera access denied" && r.0 != "Open Settings" && r.0 != "Check Again").map(|r| r.0.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(body, "Grant camera permission in Settings to use Camera.", "the whole explanation is legible, wrapped to the card's text width");
        assert!(runs.iter().any(|r| r.0 == "Open Settings"), "the action is drawn");

        // the action is a 36 px primary button with the accent fill
        let r = u.hits.rect_of("settings").expect("the Open Settings hit");
        assert_eq!(r.3, 36, "a proper 36 px action, not the old 28 px floating button");
        assert_eq!(pixel(&buf, r.0 + 4, r.1 + 18), tok(&theme, "accent"), "accent fill");

        // the card: at 800 px wide it is the 420 px clamp, centred; a probe in its
        // left padding (inside the card, clear of the content) is frosted glass,
        // not the plain window surface
        let btn_cx = r.0 + r.2 / 2;
        let card_left = btn_cx - 210;
        let frost = pixel(&buf, card_left + 6, r.1 + 18);
        assert_ne!(frost, surface(&theme), "the recovery state sits on a frosted card, not the empty window");

        // the icon sits above the heading inside the card (non-surface ink in the band above the action)
        let icon = (r.1 - 140..r.1 - 40).any(|y| (btn_cx - 24..btn_cx + 24).any(|x| pixel(&buf, x, y) != surface(&theme)));
        assert!(icon, "the icon is drawn above the heading");

        // every explanation line stays inside the card's readable text width
        // (card 420 - 2 x 24 pad = 372) and inside the card
        for run in runs.iter().filter(|r| r.0 != "Open Settings") {
            assert!(run.3 <= 372, "text run {:?} exceeds the card's readable width", run.0);
            assert!(run.1 >= card_left + 24, "text run {:?} starts inside the card padding", run.0);
        }
    }
}

/// BL9721: at the owner's 2x display scale the complete recovery state is
/// legible — the same logical layout rasterised at double size, the full texts
/// drawn, the card frosted, and nothing clipped at the window edge.
#[test]
fn bl9721_recovery_card_is_legible_at_the_owners_2x_scale() {
    let (mut u, _d) = denied_ui();
    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled_f(800, 600, 2.0);
    let runs = draw_runs(&mut u, &theme, &mut buf, 800, 600);

    assert!(runs.iter().any(|r| r.0 == "Camera access denied"), "the heading at 2x");
    let body: String = runs.iter().filter(|r| r.0 != "Camera access denied" && r.0 != "Open Settings" && r.0 != "Check Again").map(|r| r.0.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(body, "Grant camera permission in Settings to use Camera.", "the full explanation at 2x");
    assert!(runs.iter().any(|r| r.0 == "Open Settings"), "the action at 2x");

    // the hit stays the same logical 36 px button; the physical buffer is 2x
    let r = u.hits.rect_of("settings").expect("the Open Settings hit");
    assert_eq!(r.3, 36);
    assert_eq!(pixel(&buf, (r.0 + 4) * 2, (r.1 + 18) * 2), tok(&theme, "accent"), "the accent fill rasterised at 2x");
    let btn_cx = r.0 + r.2 / 2;
    let frost = pixel(&buf, (btn_cx - 210 + 6) * 2, (r.1 + 18) * 2);
    assert_ne!(frost, surface(&theme), "the frosted card at 2x");

    // no ink touches the physical window edge (the card and its shadow stay inside)
    let (pw, ph) = (1600usize, 1200usize);
    let px = buf.pixels();
    let s = surface(&theme);
    let su = ((s[0] as u32) << 16) | ((s[1] as u32) << 8) | s[2] as u32;
    for x in 0..pw {
        assert_eq!(px[x], su, "2x: ink touches the top edge at x={x}");
        assert_eq!(px[(ph - 1) * pw + x], su, "2x: ink touches the bottom edge at x={x}");
    }
    for y in 0..ph {
        assert_eq!(px[y * pw], su, "2x: ink touches the left edge at y={y}");
        assert_eq!(px[y * pw + pw - 1], su, "2x: ink touches the right edge at y={y}");
    }
}

/// BL9721: the no-camera and in-use states share the same frosted card, with
/// no action when there is nothing to open.
#[test]
fn bl9721_no_camera_and_in_use_share_the_card_without_an_action() {
    for (access, heading) in [(Access::NoCamera, "No camera detected"), (Access::InUse, "Camera in use")] {
        let d = tempfile::tempdir().unwrap();
        let _g = crate::app::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut u = CameraUi::new(d.path().into(), d.path().into());
        u.access = access;
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        let runs = draw_runs(&mut u, &theme, &mut buf, 800, 600);
        assert!(runs.iter().any(|r| r.0 == heading), "{heading} is drawn");
        assert!(u.hits.rect_of("settings").is_none(), "no action in this state");
        // the card is centred: a probe left of centre at mid-height is frost, not surface
        let frost = pixel(&buf, 400 - 210 + 6, 300);
        assert_ne!(frost, surface(&theme), "{heading}: the state sits on the frosted card");
    }
}
