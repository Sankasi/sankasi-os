//! BL9664 (pc5audit/settings-bottom-access, P0): the PC5 capture (settings.png) showed the
//! available-networks list clipped at the window bottom. The pane is a correctly bounded
//! scroll area, so at the audited window size the LAST network row must be fully above the
//! footer band — at the normal text size and at the larger accessibility text sizes (150 %,
//! 200 %) — and the row must be activatable there: a click on it performs its action.

use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{PANELS, SettingsState};
    use crate::{draw_frame, FocusManager, IconCache};

    #[test]
    fn bl9664_last_network_is_reachable_and_activatable_at_larger_text() {
        let net_idx = PANELS.iter().position(|p| p.label() == "Network").expect("Network pane");
        let (win_w, win_h) = (1040u32, 520u32);
        for scale in [1.0f32, 1.5, 2.0] {
            let mut theme = Theme::dark();
            theme.text_scale = scale;
            crate::network::install_fake(crate::network::FakeNetworkManager::new());
            let mut state = SettingsState::new();
            state.set_active_panel(net_idx);
            let mut buf = Renderer::new(win_w, win_h);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            // the list overflows this window, so the pane must offer scrolling
            assert!(state.max_scroll() > 0, "text {scale}: the network pane must be scrollable when the list overflows");
            let footer_top = win_h as i32 - crate::panels::links_ui::FOOTER_H;
            // available-network rows are the 44 px pitch (saved-network rows are 28 px)
            let is_net = |h: &hits::Hit| h.h == 44 && matches!(h.act, Act::WifiConnect(_) | Act::WifiJoin(_) | Act::WifiDisconnect);
            let last0 = hits::all().iter().filter(|h| is_net(h)).max_by_key(|h| h.y).cloned().expect("network rows at scroll 0");
            // scroll the pane until the last row's bottom clears the footer band with padding
            let desired = last0.y + last0.h as i32 - footer_top + 12;
            assert!(desired > 0, "text {scale}: the list overflows so reaching the last network needs scrolling");
            state.scroll_by(desired);
            hits::clear();
            let mut buf2 = Renderer::new(win_w, win_h);
            draw_frame(&mut buf2, &theme, &mut font, &mut icons, &state, &mut fm);
            let last = hits::all().iter().filter(|h| is_net(h)).max_by_key(|h| h.y).cloned().expect("network rows after scrolling");
            assert!(
                last.y + last.h as i32 <= footer_top,
                "text {scale}: the last network row (bottom {}) is clipped by the footer band / window bottom ({footer_top})",
                last.y + last.h as i32
            );
            assert_eq!(last.h, 44, "text {scale}: the whole 44 px row (name, signal, action) is exposed");
            // the row is not only reachable but activatable: a click performs its action
            let act = last.act.clone();
            assert!(crate::pane_clicks::click(&mut state, &act), "text {scale}: the last network row is clickable");
            assert_eq!(hits::performed().last(), Some(&act), "text {scale}: the click on the last network row performs its action");
            crate::network::remove_fake();
        }
    }
}