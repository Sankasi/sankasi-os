//! BL2846: background activity limits driven from the shipped compositor path.
//! The switcher render (shell::switcher::draw) shows "Suspended to save battery"
//! after the caption of an app the BackgroundActivityManager suspended, and the
//! manager itself (the one the dispatch path drives) suspends after 5 min
//! background, exempts audio/messaging/navigation and honours the whitelist.
use sankasi_compositor::{
    session::background_activity::{BackgroundActivityManager, Exemption, BACKGROUND_SUSPEND_TIMEOUT, MAX_WHITELIST_SIZE, SUSPENDED_TOOLTIP},
    shell::switcher,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, Switcher, WindowId},
    windows,
};

fn fixture() -> (CompositorState, u32, u32) {
    let (w, h) = (1280, 800);
    let mut state = CompositorState::new(OutputConfig { physical_size: (w, h), ..Default::default() });
    let id = WindowId(1);
    windows::add_window(&mut state, id, "Editor: notes".into(), Rect { x: 20, y: 20, width: 400, height: 400 }, "org.example.Editor".into());
    state.windows.get_mut(&id).unwrap().client_pixels = Some(ClientBufferPixels {
        width: 400, height: 400, scale: 1,
        pixels: [37, 181, 107, 255].repeat(400 * 400),
    });
    state.switcher = Some(Switcher {
        order: vec![id], index: 0, from: 1, moved: None, same_app: false,
        opened: std::time::Instant::now(), peek_hover: None, peek_active: false,
    });
    (state, w, h)
}

fn cpu(state: &CompositorState, w: u32, h: u32, scale: u32) -> Vec<u8> {
    let mut frame = [42u8, 48, 61, 255].repeat((w * h) as usize);
    switcher::draw(&mut frame, w, h, state, scale);
    frame
}

/// The shipped switcher render shows the suspended tooltip after the caption of
/// a suspended app — and not for a running one.
#[test]
fn bl2846_switcher_draws_suspended_tooltip_for_suspended_app() {
    let (mut state, w, h) = fixture();
    let scale = 2;
    let (pw, ph) = (w * scale, h * scale);
    let before = cpu(&state, pw, ph, scale);
    // Suspend the app the way the shipped manager does.
    state.background_activity.record_focus("org.example.Editor", std::time::Instant::now() - BACKGROUND_SUSPEND_TIMEOUT);
    state.background_activity.tick(std::time::Instant::now());
    assert!(state.background_activity.is_suspended("org.example.Editor"), "the shipped path suspends after 5 min background");
    let after = cpu(&state, pw, ph, scale);
    // The tooltip text is drawn: measure its words in the caption band of card 0.
    let (_, cards, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), w, h);
    let card = cards[0];
    let band = |_frame: &[u8]| -> u32 {
        // Any dark-on-glass change vs the running frame inside the caption band proves the extra text painted.
        let mut changed = 0u32;
        for y in (card.y as u32 + 190) * scale..(card.y as u32 + card.height - 2) * scale {
            for x in (card.x as u32 + 20) * scale..(card.x as u32 + card.width - 20) * scale {
                let i = ((y * pw + x) * 4) as usize;
                let d: u32 = (0..4).map(|k| before[i + k].abs_diff(after[i + k]) as u32).sum();
                changed += d.min(1);
            }
        }
        changed
    };
    assert!(band(&after) > 200, "the suspended tooltip must paint extra caption text (changed {} px)", band(&after));
    assert_eq!(state.background_activity.switcher_tooltip("org.example.Editor"), Some(SUSPENDED_TOOLTIP));
}

/// The manager the dispatch path drives: focus resets, audio exempts, whitelist
/// protects, the cap is 10 apps.
#[test]
fn bl2846_focus_audio_and_whitelist_behaviour() {
    let mut mgr = BackgroundActivityManager::new();
    let now = std::time::Instant::now();
    mgr.record_focus("app.a", now);
    // 6 minutes later: suspended.
    let later = now + BACKGROUND_SUSPEND_TIMEOUT + std::time::Duration::from_secs(60);
    mgr.tick(later);
    assert!(mgr.is_suspended("app.a"));
    // Focus resumes it.
    mgr.record_focus("app.a", later);
    assert!(!mgr.is_suspended("app.a"));
    // Audio exemption keeps a music app alive across the same window.
    mgr.record_focus("app.music", now);
    mgr.set_exemption("app.music", Exemption::AudioMedia);
    mgr.tick(later);
    assert!(!mgr.is_suspended("app.music"));
    // Whitelist protects an editor.
    mgr.record_focus("app.editor", now);
    assert!(mgr.whitelist_add("app.editor"));
    mgr.tick(later);
    assert!(!mgr.is_suspended("app.editor"));
    // The cap is 10 apps total (app.editor already holds one slot); the 11th is refused.
    for i in 0..MAX_WHITELIST_SIZE - 1 {
        assert!(mgr.whitelist_add(&format!("w{i}")), "up to the 10-app cap is accepted");
    }
    assert!(mgr.whitelist_at_limit());
    assert!(!mgr.whitelist_add("w-over"), "the 11th is refused");
}
