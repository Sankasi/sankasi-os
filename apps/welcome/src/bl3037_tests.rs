//! BL3037 (oobe/wifi, P1): the shipped first-run wizard's Wi-Fi step runs on the sankasi-oobe state machine: networks sorted by signal,
//! a password field with Show/Hide for a secured network, an open network connecting at once, the 80 ms spinner, the 5 s limit and Skip for
//! offline setup. Tested with the fake backend: the real NetworkManager path is BL2452's mock-bus test.

use crate::backends::{FakeWifiBackend, WifiBackend, WifiNetwork};
use crate::{Action, Layout, WelcomeState, WelcomeStep};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::sync::Arc;
use std::time::{Duration, Instant};

const W: u32 = 1024;
const H: u32 = 768;

fn net(ssid: &str, signal: u8, secured: bool) -> WifiNetwork {
    WifiNetwork { ssid: ssid.into(), signal_strength: signal, secured }
}

fn wifi_state() -> (WelcomeState, Arc<FakeWifiBackend>) {
    let fake = Arc::new(FakeWifiBackend::new());
    *fake.scan_result.lock().unwrap() = Some(vec![net("Guest", 40, false), net("Home", 85, true), net("Cafe", 62, true)]);
    let mut s = WelcomeState::new();
    s.wifi_backend = fake.clone();
    s.step = WelcomeStep::Wifi;
    s.scan_wifi();
    (s, fake)
}

/// Click the centre of the item with this action.
fn click_action(s: &mut WelcomeState, want: Action) {
    let l = Layout::new(W, H);
    let (cx, cy, cw, _) = l.content_rect();
    let it = s.items(WelcomeStep::Wifi, cw).into_iter().find(|i| i.action == want).unwrap_or_else(|| panic!("no item {want:?}"));
    s.click((cx + it.x + it.w as i32 / 2) as f64, (cy + it.y + it.h as i32 / 2) as f64, W, H);
}

fn wait_done(s: &mut WelcomeState) {
    let end = Instant::now() + Duration::from_secs(5);
    while s.wifi_connecting && Instant::now() < end {
        s.poll_wifi();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn frame(s: &WelcomeState) -> Vec<u32> {
    let mut buf = Renderer::new(W, H);
    s.draw(&mut buf, &Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0));
    buf.pixels().to_vec()
}

#[test]
fn bl3037_networks_are_listed_strongest_first() {
    let (s, _) = wifi_state();
    let order: Vec<&str> = s.wifi_networks.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(order, ["Home", "Cafe", "Guest"], "BL3037: sorted by signal, strongest first");
}

#[test]
fn bl3037_secured_network_asks_for_a_password_then_connects() {
    let (mut s, fake) = wifi_state();
    click_action(&mut s, Action::Wifi(0));
    assert!(s.wifi_entering(), "BL3037: a secured network opens the password field");
    assert!(fake.connected_ssid.lock().unwrap().is_none(), "no connect before the password is sent");
    assert!(s.wifi_next_blocked());
    for c in "hunter22 x".chars() {
        assert!(s.type_password_char(c));
    }
    assert!(s.password_backspace());
    assert_eq!(s.wifi_screen.password, "hunter22 ");
    // Show / Hide
    let hidden = frame(&s);
    click_action(&mut s, Action::WifiShow);
    assert_eq!(s.wifi_screen.password_visibility, sankasi_oobe::PasswordVisibility::Visible);
    assert_ne!(hidden, frame(&s), "BL3037: Show draws the characters");
    click_action(&mut s, Action::WifiShow);
    assert_eq!(s.wifi_screen.password_visibility, sankasi_oobe::PasswordVisibility::Hidden);
    s.focus = 0;
    s.enter();
    assert!(s.wifi_connecting, "Enter sends the password and connects");
    assert!(s.is_animating(), "the spinner needs a frame each 16 ms");
    wait_done(&mut s);
    assert!(!s.wifi_connecting && s.wifi_ipv4_assigned, "BL3037: connected with an address within 5 s");
    assert!(matches!(s.wifi_screen.state, sankasi_oobe::ConnectionState::Connected { .. }));
    assert_eq!(fake.connected_ssid.lock().unwrap().as_deref(), Some("Home"));
    assert_eq!(fake.last_password.lock().unwrap().as_deref(), Some("hunter22 "));
    assert!(!s.wifi_next_blocked());
    assert!(s.next_step() && s.step == WelcomeStep::Account);
}

#[test]
fn bl3037_open_network_connects_without_a_password() {
    let (mut s, fake) = wifi_state();
    click_action(&mut s, Action::Wifi(2)); // Guest
    assert!(!s.wifi_entering() && s.wifi_connecting);
    wait_done(&mut s);
    assert!(s.wifi_ipv4_assigned);
    assert_eq!(fake.connected_ssid.lock().unwrap().as_deref(), Some("Guest"));
    assert_eq!(*fake.last_password.lock().unwrap(), None);
}

#[test]
fn bl3037_skip_reaches_the_next_step_offline() {
    let (mut s, fake) = wifi_state();
    assert!(s.next_step() == false && s.step == WelcomeStep::Wifi, "Next is shut with no network");
    s.wifi_skip(); // the footer's Continue offline (BL4454)
    assert_eq!(s.step, WelcomeStep::Account, "BL3037: Skip goes on without a network");
    assert!(s.wifi_skipped && !s.wifi_ipv4_assigned);
    assert!(fake.connected_ssid.lock().unwrap().is_none());
    assert!(s.wifi_screen.can_proceed());
}

#[test]
fn bl3037_escape_closes_the_password_field_and_stays() {
    let (mut s, _) = wifi_state();
    click_action(&mut s, Action::Wifi(0));
    assert!(s.wifi_entering());
    s.escape();
    assert!(!s.wifi_entering());
    assert_eq!(s.step, WelcomeStep::Wifi);
}

struct Hang;
impl WifiBackend for Hang {
    fn scan_networks(&self) -> Result<Vec<WifiNetwork>, String> {
        Ok(vec![net("Slow", 70, false)])
    }
    fn connect(&self, _: &str, _: Option<&str>) -> Result<(), String> {
        std::thread::sleep(Duration::from_secs(8));
        Ok(())
    }
    fn has_ipv4(&self) -> bool {
        false
    }
}

#[test]
fn bl3037_connect_gives_up_after_five_seconds() {
    let mut s = WelcomeState::new();
    s.wifi_backend = Arc::new(Hang);
    s.step = WelcomeStep::Wifi;
    s.scan_wifi();
    click_action(&mut s, Action::Wifi(0));
    assert!(s.wifi_connecting);
    s.wifi_tick = Some(Instant::now() - Duration::from_secs(6));
    assert!(s.poll_wifi());
    assert!(!s.wifi_connecting, "BL3037: the 5 s limit of the model ends the attempt");
    assert_eq!(s.wifi_error.as_deref(), Some("Connection timed out"));
    assert!(s.wifi_next_blocked());
}

#[test]
fn bl3037_the_connecting_spinner_is_an_arc_turning_once_a_second_and_still_for_reduce_motion() {
    // docs/design/welcome-wifi.md section 4: not the three-dot stepper of the 80 ms token, a circular arc, one turn per 1000 ms, linear
    let (mut s, _) = wifi_state();
    s.wifi_selected = Some(0);
    s.wifi_connecting = true;
    let at = |s: &mut WelcomeState, ms: u64| {
        s.wifi_screen.state = sankasi_oobe::ConnectionState::Connecting { ssid: "Home".into(), elapsed_ms: ms };
        frame(s)
    };
    let (a, quarter, a80, full) = (at(&mut s, 0), at(&mut s, 250), at(&mut s, 80), at(&mut s, 1000));
    assert_ne!(a, quarter, "the arc turns");
    assert_ne!(a, a80, "continuously: every frame is a new angle, not a step on the 80 ms token");
    assert_eq!(a, full, "one revolution per 1000 ms");
    assert_ne!(at(&mut s, 125), at(&mut s, 250), "linear: no pause between the 80 ms steps");
    s.a11y[3] = true;
    let (r0, r1) = (at(&mut s, 0), at(&mut s, 250));
    assert_eq!(r0, r1, "Reduce Motion: no rotation");
    assert_ne!(r0, a, "and no arc: the label alone");
}

#[test]
fn bl3037_the_way_on_without_wifi_is_the_footers_primary_button_until_a_network_is_joined() {
    // BL4454: it was a bordered secondary button in the page body with Next shut beside it (design full re-review 5 Dec: "detached from navigation");
    // now the footer's primary button reads "Continue offline" and does it, and reads Next once a network is joined.
    let (mut s, _) = wifi_state();
    assert!(s.wifi_offline_footer());
    let l = Layout::new(W, H);
    let (cx, cy, cw, _) = l.content_rect();
    assert!(!s.items(WelcomeStep::Wifi, cw).iter().any(|i| i.action == Action::WifiSkip), "no second skip button in the page");
    let before = frame(&s);
    let (nx, ny, nw, nh) = l.next_rect();
    let px = |f: &Vec<u32>, dx: i32, dy: i32| f[((ny + dy) as usize) * W as usize + (nx + dx) as usize];
    // enabled: drawn in the full accent (the 40 % disabled mix is far darker)
    let accent = sankasi_ui::theme::Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let p = sankasi_toolkit::render::u32_to_rgb(px(&before, 6, 6));
    assert!((0..3).all(|c| (p[c] as i32 - accent[c] as i32).abs() <= 12), "Continue offline is live: {p:?} vs {accent:?}");
    let _ = (cx, cy, nw, nh);
    s.pointer = Some(((nx + 20) as f64, (ny + 10) as f64));
    assert_eq!(s.click((nx + 20) as f64, (ny + 10) as f64, W, H), crate::Click::Redraw);
    assert!(s.wifi_skipped && s.step != WelcomeStep::Wifi, "the footer button went on without a network");
    // once a network is joined it is Next
    let (mut s2, _) = wifi_state();
    s2.wifi_selected = Some(0);
    s2.wifi_ipv4_assigned = true;
    assert!(!s2.wifi_offline_footer());
}

fn node<'a>(t: &'a sankasi_a11y::Tree, key: &str) -> Option<&'a sankasi_a11y::Node> {
    t.nodes.iter().find(|n| n.key == key)
}

#[test]
fn bl3037_wifi_controls_are_published_to_at_spi() {
    use sankasi_toolkit::focus::Role as R;
    let (mut s, _) = wifi_state();
    let t = crate::a11y::window_tree(&s, (W, H));
    let rows: Vec<_> = t.nodes.iter().filter(|n| n.role == R::ListItem).collect();
    assert_eq!(rows.len(), 3, "a list item per network");
    assert!(rows[0].name.starts_with("Home, signal 85 percent, secured"), "{}", rows[0].name);
    assert!(rows[2].name.ends_with("open"));
    assert_eq!(node(&t, "wifi-list").unwrap().role, R::List);
    assert!(node(&t, "wifi-password").is_none(), "no password entry until a secured network is chosen");
    assert!(node(&t, "wifi-skip").is_none(), "BL4454: the way on without Wi-Fi is the footer's, not a second button");
    assert_eq!(node(&t, "step-next").unwrap().name, "Continue offline", "BL4454: the footer button is Continue offline until a network is joined");
    assert!(node(&t, "step-next").unwrap().enabled);
    // a secured network is chosen through the tree: the entry, Show and Connect appear
    assert!(crate::a11y::activate(&mut s, "wifi-row-0"));
    s.type_password_char('a');
    s.type_password_char('b');
    let t = crate::a11y::window_tree(&s, (W, H));
    assert_eq!(node(&t, "wifi-password").unwrap().role, R::TextField);
    assert_eq!(node(&t, "wifi-password").unwrap().name, "Wi-Fi password, 2 characters typed", "the characters are never in the tree");
    assert_eq!(node(&t, "wifi-show").unwrap().name, "Show password");
    assert!(node(&t, "wifi-connect").is_some());
    assert!(node(&t, "wifi-row-0").unwrap().selected);
    assert!(crate::a11y::activate(&mut s, "wifi-show"));
    assert_eq!(node(&crate::a11y::window_tree(&s, (W, H)), "wifi-show").unwrap().name, "Hide password");
    // Connect through the tree, then the status line and Next
    assert!(crate::a11y::activate(&mut s, "wifi-connect"));
    assert_eq!(node(&crate::a11y::window_tree(&s, (W, H)), "wifi-status").unwrap().name, "Connecting to Home");
    wait_done(&mut s);
    let t = crate::a11y::window_tree(&s, (W, H));
    assert_eq!(node(&t, "wifi-status").unwrap().name, "Connected to Home, IPv4 assigned");
    assert!(node(&t, "step-next").unwrap().enabled);
    assert!(crate::a11y::activate(&mut s, "step-next") && s.step == WelcomeStep::Account);
}

#[test]
fn bl3037_node_bounds_are_where_the_pointer_hits_and_skip_activates() {
    // BL4454: the way on without Wi-Fi is the footer's step-next node (named Continue offline), at the Next button's own rectangle
    let (mut s, _) = wifi_state();
    let t = crate::a11y::window_tree(&s, (W, H));
    let b = node(&t, "step-next").unwrap().bounds;
    s.click((b.x + b.w / 2.0) as f64, (b.y + b.h / 2.0) as f64, W, H);
    assert_eq!(s.step, WelcomeStep::Account, "a click at the centre of the node's bounds presses Continue offline");
    assert!(s.wifi_skipped);
    let (mut s, _) = wifi_state();
    assert!(crate::a11y::activate(&mut s, "step-next"));
    assert_eq!(s.step, WelcomeStep::Account);
    assert!(s.wifi_skipped);
}

/// BL3531 (focus-ring-and-rulings.md section 2, welcome-wifi.md section 2.3): the keyboard focus ring on a Wi-Fi row is two colours,
/// no accent ring. BL4446 (design): outside the row a 2 px clear gap, then 2 px focus_ring_inner (black), then 2 px focus_ring_outer (white).
#[test]
fn bl3531_the_keyboard_focus_ring_is_the_two_colour_pair_not_the_accent() {
    let (mut s, _) = wifi_state();
    s.kbd = true;
    s.focus = 0;
    let l = Layout::new(W, H);
    let (cx, cy, cw, _) = l.content_rect();
    let row = s.items(WelcomeStep::Wifi, cw).into_iter().find(|i| i.action == Action::Wifi(0)).unwrap();
    let f = frame(&s);
    let at = |dx: i32, dy: i32| {
        let p = f[((cy + row.y + dy) as usize) * W as usize + (cx + row.x + dx) as usize];
        [(p >> 16) as u8, (p >> 8) as u8, p as u8]
    };
    let theme = Theme::dark();
    let (outer, inner) = (theme.token("focus_ring_outer").unwrap(), theme.token("focus_ring_inner").unwrap());
    let mid = row.w as i32 / 2;
    // above the row: the gap at -1 and -2, inner at -3 and -4, outer at -5 and -6; the row's own fill starts at 0, nothing at -7
    let seen: Vec<[u8; 3]> = (1..=7).rev().map(|d| at(mid, -d)).collect();
    let (beyond, outer_rows, inner_rows, gap) = (seen[0], &seen[1..3], &seen[3..5], &seen[5..7]);
    assert_eq!(outer_rows, &[outer, outer], "the outer pixel rows: {seen:?}");
    assert_eq!(inner_rows, &[inner, inner], "the inner pixel rows: {seen:?}");
    assert!(!gap.contains(&outer) && !gap.contains(&inner), "the 2 px gap stays clear: {seen:?}");
    assert_ne!(beyond, outer, "nothing outside the pair: {seen:?}");
}
