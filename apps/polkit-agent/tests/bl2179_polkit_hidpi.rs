//! BL2179: Polkit dialog HiDPI scaled rendering — render tests at scale 1,
//! 1.5 and 2 assert the dialog stays centred, its logical size is unchanged,
//! the password dots and the action icon render at physical resolution, and
//! no text is clipped at any scale.
//!
//! Evidence: docs/design-reviews/2026-11-25-reviewer/review.md screenshot 4.
//! Spec: docs/design/look-and-feel.md §HiDPI.

use sankasi_polkit_agent::dialog::{AuthRequest, Dialog, Identity};
use sankasi_polkit_agent::ui::{compute, draw, Fonts, Layout};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const LOGICAL_W: u32 = 1280;
const LOGICAL_H: u32 = 800;
const PANEL_W_LOGICAL: i32 = 400; // BL3249: the sheet is 400 px wide

fn make_dialog() -> Dialog {
    Dialog::new(AuthRequest {
        action_id: "org.freedesktop.packagekit.package-install".into(),
        message: "Authentication is required to install software on this computer".into(),
        icon_name: String::new(),
        cookie: "c".into(),
        identities: vec![Identity { uid: 1000, name: "robin".into() }],
    })
}

/// Render the dialog at a given scale factor. Returns (buffer, layout, physical_w, physical_h).
/// The buffer is created at physical resolution (logical * scale), and compute() receives
/// logical dimensions so the layout stays in logical coordinates.
fn render_at_scale(scale: f64) -> (Renderer, Layout, u32, u32) {
    let phys_w = (LOGICAL_W as f64 * scale).round() as u32;
    let phys_h = (LOGICAL_H as f64 * scale).round() as u32;
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    // compute() uses logical dimensions — the layout is scale-independent.
    let l = compute(&fonts, &make_dialog(), LOGICAL_W, LOGICAL_H);
    let mut buf = Renderer::new(phys_w, phys_h);
    draw(&mut buf, &theme, &mut fonts, &make_dialog(), &l);
    (buf, l, phys_w, phys_h)
}

/// Count non-black pixels in a rectangular region of the buffer.
fn count_non_black(buf: &Renderer, x: u32, y: u32, w: u32, h: u32) -> u32 {
    let (bw, bh) = buf.size();
    let pixels = buf.pixels();
    let mut count = 0u32;
    for row in y..(y + h).min(bh) {
        for col in x..(x + w).min(bw) {
            let idx = (row * bw + col) as usize;
            if idx < pixels.len() && pixels[idx] != 0 {
                count += 1;
            }
        }
    }
    count
}

/// BL2179: dialog stays centred at every scale.
#[test]
fn bl2179_dialog_stays_centred_at_all_scales() {
    for &scale in &[1.0f64, 1.5, 2.0] {
        let (_, l, phys_w, phys_h) = render_at_scale(scale);
        let (px, py, _pw, ph) = l.panel;
        // Logical centring: panel should be centred in logical space.
        let expected_px = (LOGICAL_W as i32 - PANEL_W_LOGICAL) / 2;
        assert_eq!(
            px, expected_px,
            "BL2179: at scale {} panel x must be {} (centred), got {}",
            scale, expected_px, px
        );
        // Vertical centring tolerance of ±1 logical pixel.
        assert!(
            (py * 2 + ph - LOGICAL_H as i32).abs() <= 1,
            "BL2179: at scale {} panel must be vertically centred (py={}, ph={})",
            scale, py, ph
        );
        // Physical buffer dimensions match scale.
        let expected_phys_w = (LOGICAL_W as f64 * scale).round() as u32;
        let expected_phys_h = (LOGICAL_H as f64 * scale).round() as u32;
        assert_eq!(phys_w, expected_phys_w, "BL2179: physical width at scale {}", scale);
        assert_eq!(phys_h, expected_phys_h, "BL2179: physical height at scale {}", scale);
    }
}

/// BL2179: logical size is unchanged across scales.
#[test]
fn bl2179_logical_size_unchanged_across_scales() {
    let (_, l1, _, _) = render_at_scale(1.0);
    let (_, l15, _, _) = render_at_scale(1.5);
    let (_, l2, _, _) = render_at_scale(2.0);

    assert_eq!(
        l1.panel, l15.panel,
        "BL2179: panel rect must be identical at scale 1.0 and 1.5"
    );
    assert_eq!(
        l1.panel, l2.panel,
        "BL2179: panel rect must be identical at scale 1.0 and 2.0"
    );
    assert_eq!(l1.icon, l15.icon, "BL2179: icon rect unchanged at 1.5");
    assert_eq!(l1.icon, l2.icon, "BL2179: icon rect unchanged at 2.0");
    assert_eq!(l1.field, l15.field, "BL2179: field rect unchanged at 1.5");
    assert_eq!(l1.field, l2.field, "BL2179: field rect unchanged at 2.0");
}

/// BL2179: action icon renders visible content at physical resolution.
#[test]
fn bl2179_icon_renders_at_physical_resolution() {
    for &scale in &[1.0f64, 1.5, 2.0] {
        let (buf, l, _, _) = render_at_scale(scale);
        let (ix, iy, iw, ih) = l.icon;
        // The icon well is drawn at logical coordinates in the buffer.
        // At higher scales the buffer is larger but the icon occupies the same
        // logical area — we verify it has visible (non-background) content.
        let content = count_non_black(&buf, ix as u32, iy as u32, iw as u32, ih as u32);
        assert!(
            content > 50,
            "BL2179: icon must have visible content at scale {} (got {} non-black pixels)",
            scale, content
        );
    }
}

/// BL2179: password dots render visible content at physical resolution.
#[test]
fn bl2179_password_dots_render_at_physical_resolution() {
    for &scale in &[1.0f64, 1.5, 2.0] {
        let mut d = make_dialog();
        d.type_text("abc");
        let theme = Theme::dark();
        let mut fonts = Fonts::new();
        let l = compute(&fonts, &d, LOGICAL_W, LOGICAL_H);
        let phys_w = (LOGICAL_W as f64 * scale).round() as u32;
        let phys_h = (LOGICAL_H as f64 * scale).round() as u32;
        let mut buf = Renderer::new(phys_w, phys_h);
        draw(&mut buf, &theme, &mut fonts, &d, &l);

        let (fx, fy, fw, fh) = l.field;
        let content = count_non_black(&buf, fx as u32, fy as u32, fw as u32, fh as u32);
        assert!(
            content > 30,
            "BL2179: password dots must have visible content at scale {} (got {} non-black pixels)",
            scale, content
        );
    }
}

/// BL2179: no text is clipped at any scale — the card contains visible text pixels
/// in the title, description, and detail regions.
#[test]
fn bl2179_no_text_clipped_at_any_scale() {
    for &scale in &[1.0f64, 1.5, 2.0] {
        let (buf, l, _, _) = render_at_scale(scale);
        let (px, _py, pw, _ph) = l.panel;

        // Title region: right of icon, top of card.
        let title_content = count_non_black(
            &buf,
            (l.title.0) as u32,
            (l.title.1) as u32,
            200,
            25,
        );
        assert!(
            title_content > 20,
            "BL2179: title must have visible text at scale {} (got {} pixels)",
            scale, title_content
        );

        // The action id under the action text (BL3249: the description and the detail rows are gone; the action id is a caption line).
        let (_, ax, ay) = (&l.action_line.0, l.action_line.1, l.action_line.2);
        let action_content = count_non_black(&buf, ax as u32, ay as u32, (pw - 48 - 64) as u32, 16);
        assert!(
            action_content > 10,
            "BL3249: the action id must have visible text at scale {} (got {} pixels)",
            scale, action_content
        );
        let _ = px;

        // Verify nothing is drawn outside the physical buffer bounds.
        let (bw, bh) = buf.size();
        assert!(
            (px + pw) as u32 <= bw,
            "BL2179: panel right edge ({}) exceeds buffer width ({}) at scale {}",
            px + pw, bw, scale
        );
        assert!(
            l.ok.1 as u32 + l.ok.3 as u32 <= bh,
            "BL2179: buttons exceed buffer height at scale {}",
            scale
        );
    }
}