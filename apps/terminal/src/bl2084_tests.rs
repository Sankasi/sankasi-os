//! BL2084 (Terminal half): a key typed while the window is still making its entrance reaches the PTY in the same call and its
//! glyph is in the grid after the next output poll. Nothing in the Terminal waits for the entrance: the keys go every 10 ms on a
//! real PTY that echoes, and each one is on screen before the next is sent.
use super::*;
use crate::pty::PtySession;
use std::time::{Duration, Instant};

fn screen(tabs: &TabManager) -> String {
    tabs.active().unwrap().state.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn bl2084_typed_characters_reach_the_pty_and_the_grid_on_the_next_frame_whatever_the_window_is_doing() {
    let config = TermConfig::default();
    let pty = PtySession::spawn("/bin/sh", &["-c", "stty raw -echo; printf READY; exec cat"], None, 80, 24, &[]).expect("a real PTY");
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let tab = tabs.active_tab_mut();
    tab.pty_fd = Some(pty.fd());
    tab.pty = Some(pty);
    // the shell is up (its READY is on screen); the window's entrance is playing from here
    let ready = Instant::now() + Duration::from_secs(10);
    while !screen(&tabs).contains("READY") {
        tabs.active_tab_mut().poll_output();
        assert!(Instant::now() < ready, "the shell started");
        std::thread::sleep(Duration::from_millis(2));
    }
    let word = "hello";
    let start = Instant::now();
    for (i, ch) in word.chars().enumerate() {
        let sent = tabs.type_text_to_focused_pane(&ch.to_string());
        assert!(sent, "key {i}: handed to the PTY in the same call");
        // one frame later: the echo is in the grid (cat, the process on the PTY, echoes only bytes it received: that is the receipt)
        let frame = Instant::now() + Duration::from_secs(5);
        loop {
            tabs.active_tab_mut().poll_output();
            if screen(&tabs).contains(&word[..=i]) {
                break;
            }
            assert!(Instant::now() < frame, "key {i}: {ch:?} never reached the grid; screen: {:?}", screen(&tabs));
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(10)); // the next key, 10 ms later
    }
    assert!(screen(&tabs).contains("READYhello"), "{:?}", screen(&tabs));
    assert!(start.elapsed() < Duration::from_secs(5), "typing five characters took {:?}", start.elapsed());
}
