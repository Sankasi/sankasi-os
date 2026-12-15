//! BL9785: PC5 went offline at 07:58 on 14 Dec. The bar's Wi-Fi popover had the keyboard (it took it at 07:58:17) while the
//! owner typed "i have..." meaning another window; the compositor log has the keys: I, Space, H, A, V. Space in the popover
//! flipped the Wi-Fi radio (`nmcli radio wifi off`, NetworkManager's audit: radio-control wireless-enabled:off from the
//! bar's pid), which NetworkManager carries out as an rfkill soft block (the "hardware radio set disabled" line before the
//! audit line). Now Space flips the radio only straight after a keyboard move in the popover.
use crate::state::wifi_menu_space;

/// Feed keys through the rule as the popover's key handler does; the keys after which the radio flipped.
fn flips(keys: &[u32]) -> Vec<usize> {
    let mut armed = false;
    let mut out = Vec::new();
    for (i, &k) in keys.iter().enumerate() {
        let (flip, next) = wifi_menu_space(armed, k);
        armed = next;
        if flip {
            out.push(i);
        }
    }
    out
}

#[test]
fn bl9785_typing_into_the_wifi_popover_never_turns_wifi_off() {
    // the owner's keys at 07:58:22-23: I Space H A V E Space
    let (i, space, h, a, v, e) = (23, 57, 35, 30, 47, 18);
    assert!(flips(&[i, space, h, a, v, e, space]).is_empty(), "typing never flips the radio");
    assert!(flips(&[space]).is_empty(), "a Space that did not follow a keyboard move does nothing");
    assert!(flips(&[space, space, space]).is_empty());
}

#[test]
fn bl9785_space_after_a_keyboard_move_still_flips_the_switch() {
    let (down, up, tab, space, i) = (108, 103, 15, 57, 23);
    assert_eq!(flips(&[down, space]), vec![1], "Down then Space: the user drives the popover");
    assert_eq!(flips(&[tab, space, space]), vec![1, 2], "and Space again flips it back");
    assert_eq!(flips(&[up, i, space]), vec![] as Vec<usize>, "a typed key in between disarms it");
}
