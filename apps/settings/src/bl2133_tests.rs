//! BL2133: the Network pane's worker stopping mid-run is scoped to that pane: its detail area shows the error with Retry, the
//! sidebar still opens other panes, and Retry starts the worker again. (The worker is the pane's background thread: panes are
//! in-process in this build, see settings-host.md section 10.)
use crate::panels::hits::{self, Act};
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn draw(state: &SettingsState) {
    let mut buf = Renderer::new(1040, 700);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(sankasi_toolkit::BODY_SIZE), &mut crate::IconCache::new(), state, &mut FocusManager::new());
}

#[test]
fn bl2133_a_killed_network_worker_shows_a_scoped_error_with_retry_and_the_rest_keeps_working() {
    crate::network::use_test_bus(Some("unix:path=/nonexistent/bl2133".into()));
    let net = PANELS.iter().position(|p| matches!(p, crate::panels::Panel::Network)).expect("a Network pane");
    let mut state = SettingsState::new();
    state.set_active_panel(net);
    draw(&state);
    assert!(!hits::all().iter().any(|h| h.act == Act::NetworkRetry), "no error while the worker lives");
    // kill the worker while the pane is shown
    crate::network::crash_worker();
    let t0 = std::time::Instant::now();
    while !hits::all().iter().any(|h| h.act == Act::NetworkRetry) {
        draw(&state);
        assert!(t0.elapsed() < std::time::Duration::from_secs(5), "the pane shows the scoped error");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let snap = crate::network::pane_snapshot();
    assert!(snap.stopped && snap.message.as_deref().is_some_and(|m| m.contains("worker")));
    assert_eq!(state.active_panel_index(), net, "the sidebar selection is unchanged");
    // the sidebar still navigates three other panes, each drawing its own controls
    let others: Vec<usize> = (0..PANELS.len()).filter(|i| *i != net).take(3).collect();
    for i in &others {
        state.set_active_panel(*i);
        draw(&state);
        assert_eq!(state.active_panel_index(), *i);
        assert!(!hits::all().iter().any(|h| h.act == Act::NetworkRetry), "the error stays in the Network pane");
    }
    // back to Network: still the error; Retry restores the worker
    state.set_active_panel(net);
    draw(&state);
    assert!(hits::perform(&Act::NetworkRetry).is_ok());
    assert!(!crate::network::pane_snapshot().stopped, "Retry restarted the worker");
    draw(&state);
    assert!(!hits::all().iter().any(|h| h.act == Act::NetworkRetry), "the error is gone");
    crate::network::use_test_bus(None);
}
