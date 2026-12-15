//! BL9748 (pc5audit/settings-bottom-clipping, P1): settings.png cut off the available-network list at
//! the window bottom. The pane is a scrollable region with an always-visible scrollbar and the network
//! card keeps the card-glass 12 px bottom gutter; at max scroll the FINAL network row (name, signal and
//! action all live inside its 44 px hit rect) must be entirely above the footer band / window bottom.
//! This test drives the shipped draw_frame + scroll mechanics with a fake NetworkManager and asserts
//! the last network row is fully visible at end-of-scroll.

use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{PANELS, SettingsState};
    use crate::{draw_frame, FocusManager, IconCache};

    #[test]
    fn bl9748_last_network_scrolls_fully_into_view() {
        let net_idx = PANELS.iter().position(|p| p.label() == "Network").expect("Network pane");
        let (win_w, win_h) = (1040u32, 520u32);
        let theme = Theme::dark();
        crate::network::install_fake(crate::network::FakeNetworkManager::new());
        let mut state = SettingsState::new();
        state.set_active_panel(net_idx);
        let mut buf = Renderer::new(win_w, win_h);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        // the list overflows a 520 px window, so the pane must offer scrolling
        assert!(state.max_scroll() > 0, "the network pane must be scrollable when the list overflows");
        assert!(state.scrollbar_shown(), "an obvious scrollbar marks the scrollable region");
        let footer_top = win_h as i32 - crate::panels::links_ui::FOOTER_H;
        let is_wifi = |h: &hits::Hit| h.h == 44 && matches!(h.act, Act::WifiConnect(_) | Act::WifiJoin(_) | Act::WifiDisconnect);
        let last0 = hits::all().iter().filter(|h| is_wifi(h)).max_by_key(|h| h.y).cloned().expect("network rows at scroll 0");
        // scroll the LAST network row to just above the footer band (not the pane's absolute end,
        // which sits below the saved/proxy sections): the row must come fully into view.
        let desired = last0.y + last0.h as i32 - footer_top + 12;
        assert!(desired > 0, "the list overflows so reaching the last network needs scrolling");
        state.scroll_by(desired);
        assert!(state.scroll_offset() > 0, "the pane scrolled to bring the last network into view");
        hits::clear();
        let mut buf2 = Renderer::new(win_w, win_h);
        draw_frame(&mut buf2, &theme, &mut font, &mut icons, &state, &mut fm);
        let all = hits::all();
        // available-network rows are the 44 px pitch (saved-network rows are 28 px)
        let wifi: Vec<&hits::Hit> = all.iter().filter(|h| is_wifi(h)).collect();
        assert!(!wifi.is_empty(), "network rows register connect/join hits");
        let last = wifi.iter().max_by_key(|h| h.y).unwrap();
        assert!(last.y >= 0, "last network row top {} must be inside the viewport", last.y);
        assert!(last.y + last.h as i32 <= footer_top, "last network row bottom {} must clear the footer band {}", last.y + last.h as i32, footer_top);
        assert_eq!(last.h, 44, "the whole 44 px row (name, signal, action) is exposed");
        crate::network::remove_fake();
    }
}
