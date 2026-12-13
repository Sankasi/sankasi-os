//! Deterministic frame tests exercise the real pane, actions, focus and modal painter.
use super::*;
use crate::panels::{
    hits::{self, Act},
    users_motion,
};
use std::time::{Duration, Instant};

/// BL1754: the account disclosure runs on the geometry.quick spring (no overshoot), no longer on the 125 ms standard tween.
/// The expected heights come from the same helper the panel uses, stepped on its own: the layout must match them.
fn reference(open: bool, us: u64) -> sankasi_motion::micro::Disclosure {
    let mut d = sankasi_motion::micro::Disclosure::new(!open);
    d.set_open(open, false);
    d.advance(us as f64 / 1e6);
    d
}
fn open_h(us: u64) -> i32 {
    (84.0 * reference(true, us).fraction()).round() as i32
}
fn close_h(us: u64) -> i32 {
    (84.0 * reference(false, us).fraction()).round() as i32
}
/// The first whole millisecond at which an opening disclosure is at rest.
fn settle_us() -> u64 {
    (1..5000u64).map(|ms| ms * 1000).find(|&us| !reference(true, us).animating()).expect("the spring settles")
}
struct Fixture;
impl Fixture {
    fn new() -> Self {
        let fake = crate::accounts::FakeAccountsService::new();
        fake.add_user("bl1273_other", "Other Account", false)
            .unwrap();
        crate::accounts::install_fake_accounts(fake);
        crate::panels::USER_EXPANDED.with(|e| *e.borrow_mut() = None);
        crate::panels::reset_animations();
        Self
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        crate::accounts::remove_fake_accounts();
        crate::panels::USER_EXPANDED.with(|e| *e.borrow_mut() = None);
        crate::panels::reset_animations();
    }
}
fn state() -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Users")).unwrap());
    state
}
fn frame(
    state: &SettingsState,
    theme: &Theme,
    fm: &mut FocusManager,
    now: Instant,
    scale: f32,
) -> Renderer {
    let mut buf = Renderer::new_scaled_f(1040, 900, scale);
    draw_frame_hover(
        &mut buf,
        theme,
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        state,
        fm,
        None,
        now,
    );
    buf
}
fn row(name: &str) -> hits::Hit {
    hits::all()
        .into_iter()
        .find(|h| h.act == Act::UserDetails(name.into()))
        .unwrap()
}
fn add_y() -> i32 {
    hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::AddUser { .. }))
        .unwrap()
        .y
}
fn save(buf: &Renderer, name: &str) {
    let dir = std::env::temp_dir().join("sankasi-bl1273");
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let (w, h) = buf.size_px();
    let rgba: Vec<_> = buf
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = sankasi_toolkit::render::u32_to_rgb(*p);
            [c[0], c[1], c[2], 255]
        })
        .collect();
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}
#[test]
fn bl1273_real_frames_use_standard_easing_retain_focus_and_only_modal_states_dim() {
    for dark in [true, false] {
        for scale in [1.0, 1.25, 2.0] {
            let _fixture = Fixture::new();
            let mut state = state();
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let t0 = Instant::now();
            let mut fm = FocusManager::new();
            frame(&state, &theme, &mut fm, t0, scale);
            let account = row("robin");
            let key = account.key();
            assert!(fm.focus_key(&key));
            let closed = frame(&state, &theme, &mut fm, t0, scale);
            // BL9005: the account rows are 64 px apart since BL4393/BL5303 (the test assumed 56): the following account's own y in the closed frame
            let closed_next_y = row("bl1273_other").y;
            let baseline = add_y();
            let FocusAction::Activated(id) = fm.handle_key(KEY_ENTER, &Default::default()) else {
                panic!("Enter activation")
            };
            focusnav::activate(&mut state, &fm, id);
            // geometry.quick spring (BL1754): layout offsets follow the helper, and the details are interactive only once it rests.
            let settle = settle_us();
            let phases = [(0, 0), (25_000, open_h(25_000) as i32), (62_500, open_h(62_500) as i32), (settle, 84)];
            for (us, expected) in phases {
                let now = t0 + Duration::from_micros(us);
                let buf = frame(&state, &theme, &mut fm, now, scale);
                assert_eq!(
                    add_y() - baseline,
                    expected,
                    "real following-control displacement at {us}us"
                );
                assert_eq!(
                    fm.focused_key(),
                    Some(key.as_str()),
                    "account identity survives geometry updates"
                );
                assert_eq!(
                    panels::controls_animating(now),
                    us < settle,
                    "frame wake-up lifetime"
                );
                let detail = hits::all()
                    .into_iter()
                    .any(|h| h.key() == format!("{key}/Autologin"));
                assert_eq!(
                    detail,
                    us == settle,
                    "hidden/clipped details must not intercept input"
                );
                let (pw, ph) = buf.size_px();
                for y in 0..ph as usize {
                    for x in 0..pw as usize {
                        // BL1937: the Online Accounts section sits below Add User and moves down with the disclosure like every other
                        // following control, so only the sidebar and what is above the account row are compared for dimming
                        if x < buf.px(240) as usize
                            || y < buf.px(account.y - 4) as usize
                        {
                            assert_eq!(
                                buf.pixels()[y * pw as usize + x],
                                closed.pixels()[y * pw as usize + x],
                                "non-modal disclosure must not dim background at {x},{y}"
                            );
                        }
                    }
                }
                if scale != 1.25 {
                    let next = row("bl1273_other");
                    let old_y = closed_next_y;
                    // The following account must stay clean while details are
                    // clipped above it, including at intermediate frames.
                    for dy in 8..48 {
                        let new_y = buf.px(next.y + dy) as usize;
                        let old_y = buf.px(old_y + dy) as usize;
                        let left = buf.px(next.x + 12) as usize;
                        let right = buf.px(next.x + next.w - 12) as usize;
                        assert_eq!(
                            &buf.pixels()[new_y * pw as usize + left..new_y * pw as usize + right],
                            &closed.pixels()
                                [old_y * pw as usize + left..old_y * pw as usize + right],
                            "hidden detail paint must not leak into the following account (phase {us}us, dy {dy}, scale {scale}, dark {dark}, next.y {} vs {})", next.y, account.y + 56
                        );
                    }
                }
                if scale == 1.0 {
                    save(
                        &buf,
                        &format!("{}-{us:06}", if dark { "dark" } else { "light" }),
                    );
                }
            }
            let end = t0 + Duration::from_micros(settle_us() + 1_000);
            let full = frame(&state, &theme, &mut fm, end, scale);
            state.shortcut_overlay_open = true; // explicit intentional modal
            let modal = frame(&state, &theme, &mut fm, end, scale);
            let idx = (modal.px(10) * modal.size_px().0 as i32 + modal.px(10)) as usize;
            let original = sankasi_toolkit::render::u32_to_rgb(full.pixels()[idx]);
            let dim = sankasi_toolkit::render::u32_to_rgb(modal.pixels()[idx]);
            for c in 0..3 {
                assert!(
                    (dim[c] as i32 * 2 - original[c] as i32).abs() <= 2,
                    "explicit modal dims the backdrop"
                );
            }
            state.shortcut_overlay_open = false;
            let restored = frame(&state, &theme, &mut fm, end, scale);
            assert_eq!(
                restored.pixels(),
                full.pixels(),
                "closing the modal removes dimming"
            );
            if scale == 1.0 {
                save(
                    &modal,
                    &format!("{}-modal", if dark { "dark" } else { "light" }),
                );
            }
        }
    }
}
#[test]
fn bl1273_account_switch_toggle_collapse_and_refresh_preserve_navigation() {
    let _fixture = Fixture::new();
    let state = state();
    let theme = Theme::dark();
    let mut fm = FocusManager::new();
    let t0 = Instant::now();
    frame(&state, &theme, &mut fm, t0, 1.0);
    let alice = row("robin");
    let key = alice.key();
    hits::perform(&alice.act).unwrap();
    frame(&state, &theme, &mut fm, t0, 1.0);
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(settle_us()),
        1.0,
    );
    let detail = format!("{key}/Autologin");
    assert!(fm.focus_key(&detail));
    // An account value change alters its Act payload, but not its identity.
    let control = hits::all().into_iter().find(|h| h.key() == detail).unwrap();
    hits::perform(&control.act).unwrap();
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(settle_us() + 1_000),
        1.0,
    );
    assert_eq!(fm.focused_key(), Some(detail.as_str()));
    assert_eq!(a11y_tree::tree(&state, &fm).focused().unwrap().key, detail);
    let bob = row("bl1273_other");
    let bob_key = bob.key();
    hits::perform(&bob.act).unwrap();
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(settle_us() + 5_000),
        1.0,
    );
    assert_eq!(
        row("bl1273_other").y,
        bob.y,
        "retarget starts at the visible height"
    );
    assert_eq!(
        fm.focused_key(),
        Some(bob_key.as_str()),
        "removed child focus moves to the new account"
    );
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(settle_us() + 35_000),
        1.0,
    );
    assert_eq!(
        row("bl1273_other").y,
        bob.y - (84 - close_h(34_000)), // the retarget happens in the frame 4 ms after the last one, so 34 ms of closing by now
        "old details collapse smoothly while new details expand"
    );
    assert_eq!(fm.focused_key(), Some(bob_key.as_str()));
    // Interrupt by opening the first account: no first-frame jump.
    let before = row("bl1273_other").y;
    hits::perform(&alice.act).unwrap();
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(settle_us() + 35_000),
        1.0,
    );
    assert_eq!(row("bl1273_other").y, before);
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(2 * settle_us() + 35_000),
        1.0,
    );
    assert!(fm.focus_key(&detail));
    hits::perform(&alice.act).unwrap();
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(2 * settle_us() + 36_000),
        1.0,
    );
    assert_eq!(
        fm.focused_key(),
        Some(key.as_str()),
        "collapse restores parent focus"
    );
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(3 * settle_us() + 36_000),
        1.0,
    );
    let bob = row("bl1273_other");
    assert!(focusnav::account_pointer(
        &mut fm,
        &state,
        bob.x + 20,
        bob.y + 20
    ));
    assert_eq!(
        fm.focused_key(),
        Some(bob_key.as_str()),
        "pointer actions keep a navigation position"
    );
    crate::accounts::remove_user("bl1273_other").unwrap();
    frame(
        &state,
        &theme,
        &mut fm,
        t0 + Duration::from_micros(3 * settle_us() + 37_000),
        1.0,
    );
    assert_eq!(
        fm.focused_key(),
        Some(key.as_str()),
        "removed account falls back to a remaining account"
    );
    assert!(
        !fm.focus_visible,
        "pointer-origin focus recovery must not flash a keyboard ring"
    );
}
#[test]
fn bl1273_reduce_motion_settles_expansion_and_does_not_rewind_when_disabled() {
    let _fixture = Fixture::new();
    let state = state();
    let mut theme = Theme::dark();
    let mut fm = FocusManager::new();
    let t0 = Instant::now();
    frame(&state, &theme, &mut fm, t0, 1.0);
    let baseline = add_y();
    hits::perform(&row("robin").act).unwrap();
    frame(&state, &theme, &mut fm, t0, 1.0);
    frame(&state, &theme, &mut fm, t0 + Duration::from_millis(25), 1.0);
    assert_eq!(add_y() - baseline, open_h(25_000));
    theme.reduce_motion = true;
    frame(&state, &theme, &mut fm, t0 + Duration::from_millis(26), 1.0);
    assert_eq!(add_y() - baseline, 84);
    assert!(!users_motion::animating(t0 + Duration::from_millis(26)));
    theme.reduce_motion = false;
    frame(&state, &theme, &mut fm, t0 + Duration::from_millis(27), 1.0);
    assert_eq!(
        add_y() - baseline,
        84,
        "turning motion back on does not restart a settled transition"
    );
    theme.reduce_motion = true;
    hits::perform(&row("robin").act).unwrap();
    let end = t0 + Duration::from_millis(28);
    frame(&state, &theme, &mut fm, end, 1.0);
    assert_eq!(add_y(), baseline);
    assert!(!users_motion::animating(end));
}

/// BL1754: the chevron rotation and the height of the disclosed region are one progress on geometry.quick.
#[test]
fn bl1754_chevron_rotation_and_region_height_share_one_timeline_over_ten_frames() {
    let _fixture = Fixture::new();
    let state = state();
    let mut theme = Theme::dark();
    let mut fm = FocusManager::new();
    let t0 = Instant::now();
    frame(&state, &theme, &mut fm, t0, 1.0);
    let baseline = add_y();
    hits::perform(&row("robin").act).unwrap();
    let mut last = 0.0;
    for i in 0..10u64 {
        let now = t0 + Duration::from_millis(16 * i);
        frame(&state, &theme, &mut fm, now, 1.0);
        let height_fraction = (add_y() - baseline) as f64 / 84.0;
        let rotation_fraction = crate::panels::users_motion::fraction("robin", true, false, now);
        assert!(
            (rotation_fraction - height_fraction).abs() <= 0.02,
            "frame {i}: chevron {rotation_fraction} vs height {height_fraction}"
        );
        assert!(rotation_fraction >= last && rotation_fraction <= 1.0, "frame {i}: no overshoot, no step back");
        last = rotation_fraction;
    }
    assert!(last > 0.5, "the ten frames cover most of the move ({last})");
    // reduced motion: collapsing is an instant state
    theme.reduce_motion = true;
    hits::perform(&row("robin").act).unwrap();
    let now = t0 + Duration::from_millis(400);
    frame(&state, &theme, &mut fm, now, 1.0);
    assert_eq!(add_y(), baseline, "the region is gone at once");
    assert_eq!(crate::panels::users_motion::fraction("robin", false, true, now), 0.0, "and so is the chevron turn");
}
