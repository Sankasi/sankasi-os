//! BL10045: the whole way through the pages, by keys alone and by clicks alone, on the sample computer.
use super::render_all::{render_state, sample, Options};
use super::*;
use crate::interact::{FocusZone, Outcome};
use crate::network_setup::{AccessPoint, Device, Security, Snapshot};
use crate::state::PartitionMode;

const ENTER: u32 = 28;
const ESC: u32 = 1;
const TAB: u32 = 15;
const SPACE: u32 = 57;
const UP: u32 = 103;
const DOWN: u32 = 108;
const LEFT: u32 = 105;
const RIGHT: u32 = 106;

fn start(online: bool) -> InstallerState {
    let mut s = sample(Page::Welcome);
    s.user = crate::state::UserConfig { keyboard_layout: "us".into(), hostname: "sankasi-pc".into(), timezone: "America/New_York".into(), ..Default::default() };
    s.username_touched = false;
    s.partition_mode_chosen = false;
    s.encrypt = false;
    s.offline = false;
    let ap = |ssid: &str, security| AccessPoint { interface: "wlan0".into(), ssid: ssid.into(), signal: 80, security, active: false };
    s.network = Default::default();
    s.network.snapshot = Snapshot {
        devices: vec![Device { interface: "wlan0".into(), wifi: true, connected: online, available: true }],
        access_points: vec![ap("Maple Street", Security::Personal), ap("Open House", Security::Open)],
        wifi_enabled: true,
        notice: None,
    };
    s
}

fn draw(s: &InstallerState) {
    render_state(s, &Options { dir: Default::default(), dark: false, size: (1920, 1080), scale: 1.0 });
}

/// Click the middle of what does `hit`, as a person would.
fn click(s: &mut InstallerState, hit: Hit) -> Outcome {
    draw(s);
    let (r, _) = interact::all_hits().into_iter().rev().find(|(_, h)| *h == hit).unwrap_or_else(|| panic!("{hit:?} is not on {:?}", s.step));
    let mut p = Pointer::default();
    let (x, y) = (r.0 + r.2 as i32 / 2, r.1 + r.3 as i32 / 2);
    assert_eq!(interact::hit_at(x, y), Some(hit), "nothing lies over it");
    let o = p.button(s, x, y, true);
    p.button(s, x, y, false);
    o
}

fn keys(s: &mut InstallerState, k: &[u32]) {
    for c in k {
        s.setup_key(*c, false);
    }
}

#[test]
fn all_the_way_by_keys() {
    let mut s = start(true);
    s.setup_tick(std::time::Instant::now());
    assert_eq!(step_number(Page::Welcome, &s), Some((1, 7)), "connected: no Wi-Fi step");
    s.setup_text("deut");
    assert_eq!(s.locale, "de_DE.UTF-8", "the only language found is the one chosen");
    keys(&mut s, &[ENTER]);
    assert_eq!((s.step, s.user.keyboard_layout.as_str(), s.user.timezone.as_str()), (Step::KeyboardLayout, "de", "Europe/Berlin"));
    keys(&mut s, &[TAB]);
    s.setup_text("vienna");
    assert_eq!(s.user.timezone, "Europe/Vienna");
    keys(&mut s, &[ENTER]);
    assert_eq!((s.step, s.offline), (Step::DiskSelect, false));
    assert_eq!(s.partition_mode, PartitionMode::Alongside, "Windows is kept unless the person says otherwise");
    keys(&mut s, &[TAB, UP]);
    assert_eq!(s.partition_mode, PartitionMode::Automatic);
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::UserSetup);
    // Enter does not go on without an account: it goes to what is missing
    keys(&mut s, &[ENTER]);
    assert_eq!((s.step, s.focus), (Step::UserSetup, 0));
    s.setup_text("Ann Lee");
    assert_eq!(s.user.username, "ann");
    keys(&mut s, &[ENTER]);
    assert_eq!(s.focus, 2);
    s.setup_text("long enough 1");
    keys(&mut s, &[TAB]);
    s.setup_text("long enough 1");
    keys(&mut s, &[TAB]);
    s.setup_text("the usual");
    keys(&mut s, &[TAB, SPACE]);
    assert!(s.user.autologin);
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::Look);
    keys(&mut s, &[LEFT]);
    assert_eq!(s.look, Look::Dark);
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::Summary);
    // encrypt, by Tab and Space
    keys(&mut s, &[TAB, TAB, TAB, TAB, SPACE]);
    assert_eq!(s.step, Step::LuksPassphrase);
    s.setup_text("short and longer");
    keys(&mut s, &[TAB]);
    s.setup_text("short");
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::LuksPassphrase, "the two differ");
    s.setup_text(" and longer");
    keys(&mut s, &[ENTER]);
    assert!(s.step == Step::Summary && s.encrypt);
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::Progress);
    let c = s.to_install_config().unwrap();
    assert_eq!((c.look.as_str(), c.autologin, c.password_hint.as_str(), c.encrypt, c.luks_passphrase.as_str()), ("dark", true, "the usual", true, "short and longer"));
    assert!(c.avatar_png.starts_with(b"\x89PNG"), "the picture is the account's");
    assert_eq!((c.username.as_str(), c.locale.as_str(), c.keyboard.as_str(), c.timezone.as_str()), ("ann", "de_DE.UTF-8", "de", "Europe/Vienna"));
}

#[test]
fn all_the_way_back_by_esc() {
    let mut s = start(false);
    s.step = Step::Summary;
    let mut seen = Vec::new();
    while s.setup_key(ESC, false) == Outcome::Moved {
        seen.push(s.step);
    }
    assert_eq!(seen, [Step::Look, Step::UserSetup, Step::DiskSelect, Step::Network, Step::KeyboardLayout, Step::Welcome]);
    s.step = Step::DiskSelect;
    s.wifi_skipped = true;
    s.setup_key(ESC, false);
    assert_eq!(s.step, Step::KeyboardLayout);
    // nothing goes back while the disk is being written
    s.step = Step::Progress;
    s.installing = true;
    assert_eq!(s.setup_key(ESC, false), Outcome::None);
}

#[test]
fn a_secured_network_asks_for_its_password_and_an_open_one_joins() {
    let mut s = start(false);
    s.step = Step::Network;
    click(&mut s, Hit::NetworkSelect(0));
    assert!(s.wifi_sheet && !s.network.connecting);
    s.setup_text("1234567");
    assert_eq!(s.setup_key(ENTER, false), Outcome::None, "seven characters are no password");
    s.setup_text("8");
    click(&mut s, Hit::SheetOk);
    assert!(!s.wifi_sheet && s.network.connecting);
    assert!(matches!(&s.network.pending, Some(crate::network_setup::Request::Connect(_, p)) if p == "12345678"));
    // a search that is running does not lose the click
    let mut s = start(false);
    s.step = Step::Network;
    s.network.refresh(false);
    click(&mut s, Hit::NetworkSelect(1));
    assert!(s.join_waits && !s.network.connecting);
    s.network.busy = false;
    s.setup_tick(std::time::Instant::now());
    assert!(s.network.connecting);
    // and later is possible
    let mut s = start(false);
    s.step = Step::Network;
    click(&mut s, Hit::NetworkOffline);
    assert!(s.offline && s.step == Step::DiskSelect);
}

#[test]
fn the_space_for_sankasi_by_slider_keys_and_field() {
    let mut s = start(true);
    s.os_used.insert("/dev/nvme0n1p3".into(), 148_000_000_000);
    s.step = Step::DiskSelect;
    s.default_mode();
    draw(&s);
    let (left, width) = interact::all_hits().into_iter().find_map(|(_, h)| if let Hit::SpaceSlider { left, width } = h { Some((left, width)) } else { None }).unwrap();
    let (least, most, _) = pages::space_limits(&s).unwrap();
    let take = |s: &InstallerState| s.alongside_original_size() - s.alongside_resize_bytes;
    let mut p = Pointer::default();
    click(&mut s, Hit::SpaceSlider { left, width });
    p.button(&mut s, left + width / 2, interact::face_of(&Hit::SpaceSlider { left, width }).unwrap().1 + 20, true);
    p.motion(&mut s, left - 500, 0);
    assert!(take(&s).abs_diff(most) < 1 << 21, "never into the files of the other system");
    p.motion(&mut s, left + width + 500, 0);
    assert!(take(&s).abs_diff(least) < 1 << 21);
    assert_eq!(s.space_text, crate::partplan::gb_text(take(&s)));
    // typed
    click(&mut s, Hit::Focus(2));
    for _ in 0..8 {
        s.setup_key(14, false);
    }
    assert!(pages::disk_error(&s).is_some(), "empty");
    s.setup_text("120x");
    assert!(take(&s).abs_diff(120_000_000_000) < 1 << 21 && pages::disk_error(&s).is_none());
    s.setup_text("0");
    assert!(pages::disk_error(&s).unwrap().starts_with("At most"));
    assert_eq!(s.setup_key(ENTER, false), Outcome::None);
    s.setup_key(14, false);
    let before = take(&s);
    s.setup_key(UP, false);
    assert!(take(&s) > before);
    s.setup_key(RIGHT, false);
    assert!(take(&s).abs_diff(before) < 1 << 22, "right is more for the other system");
}

#[test]
fn a_plan_made_by_hand_reaches_the_engine() {
    let mut s = render_all::sample_extra("04b-manual-partition", Page::Disk);
    s.wifi_skipped = true;
    click(&mut s, Hit::Next);
    assert_eq!(s.step, Step::UserSetup);
    s.step = Step::Summary;
    s.setup_next();
    assert_eq!(s.step, Step::Progress);
    let c = s.to_install_config().unwrap();
    assert!(!c.table.token.is_empty() && c.table.create.len() == 1 && c.table.delete.is_empty());
    let crate::layout::DiskMode::Manual(specs) = &c.mode else { panic!("{:?}", c.mode) };
    assert!(specs.iter().any(|m| m.mnt == "/" && m.dev.starts_with(crate::layout::NEW)) && specs.iter().any(|m| m.mnt == "/boot/efi" && !m.format));
}

#[test]
fn the_partition_sheet_by_keys() {
    let mut s = render_all::sample_extra("04c-partition-edit", Page::Disk);
    let of = |s: &InstallerState| s.plan.as_ref().unwrap().sheet.clone().unwrap();
    for _ in 0..8 {
        s.setup_key(14, false);
    }
    s.setup_text("80");
    assert!(of(&s).size.abs_diff(80_000_000_000) < 1 << 21);
    keys(&mut s, &[UP]);
    assert!(of(&s).size > 80_500_000_000);
    keys(&mut s, &[TAB, SPACE]);
    assert_eq!(of(&s).popup, Some(0));
    keys(&mut s, &[DOWN]);
    assert_eq!(of(&s).usage, crate::partplan::Use::Efi);
    keys(&mut s, &[UP, ESC]);
    assert_eq!((of(&s).popup, of(&s).usage), (None, crate::partplan::Use::Root), "Esc closes the menu first");
    keys(&mut s, &[ENTER]);
    assert!(s.plan.as_ref().unwrap().sheet.is_none() && s.plan.as_ref().unwrap().missing().is_none());
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::UserSetup);
}

#[test]
fn tab_goes_round_and_every_stop_is_on_the_page() {
    for page in Page::ALL {
        let mut s = sample(page);
        s.focus_zone = FocusZone::Content;
        for _ in 0..12 {
            s.setup_key(TAB, false);
            draw(&s);
            let t = tree(&s);
            if !(s.stops().is_empty() && pages::primary(page, &s).is_none()) {
                assert_eq!(t.nodes.iter().filter(|n| n.focused).count(), 1, "{page:?} {:?} {}", s.focus_zone, s.focus);
            }
        }
    }
}

#[test]
fn a_screen_reader_finds_and_presses_the_controls() {
    let mut s = start(true);
    s.step = Step::Look;
    draw(&s);
    let t = tree(&s);
    let dark = t.nodes.iter().find(|n| n.name == "Dark" && n.selected == false).expect("the dark card has a name");
    assert_eq!(activate(&mut s, &dark.key.clone()), Outcome::Changed);
    assert_eq!(s.look, Look::Dark);
    // a password is never said
    let mut s = sample(Page::Account);
    s.account_reveal = true;
    draw(&s);
    let secret = s.user.password_plain.clone();
    assert!(tree(&s).nodes.iter().all(|n| !n.name.contains(&secret)));
}

#[test]
fn a_failed_install_says_so_and_can_be_tried_again() {
    let mut s = sample(Page::Installing);
    s.failed_step_index = Some(4);
    draw(&s);
    let hits: Vec<Hit> = interact::all_hits().into_iter().map(|h| h.1).collect();
    assert_eq!(hits, [Hit::SaveLog, Hit::Retry]);
    assert!(interact::labels().contains(&"Try Again".to_string()));
    assert_eq!(s.setup_key(ESC, false), Outcome::None);
    s.setup_key(ENTER, false);
    assert!(s.failed_step_index.is_none() && s.retry_resume == Some(4));
}

#[test]
fn a_password_is_typed_with_the_chosen_layout() {
    let mut s = start(true);
    s.step = Step::UserSetup;
    s.focus = 2;
    s.user.keyboard_layout = "de".into();
    let mut press = |code, shift, session: &str| {
        s.setup_key(code, shift);
        s.setup_text(session);
    };
    press(21, false, "y"); // the key right of T
    press(44, true, "Z");
    press(21, false, "Y"); // with Caps Lock
    press(39, false, ";");
    press(30, false, "a");
    assert_eq!(s.user.password_plain, "zYZ\u{f6}a");
    // a session that already types German is not changed twice
    s.user.password_plain.clear();
    s.setup_key(21, false);
    s.setup_text("z");
    assert_eq!(s.user.password_plain, "z");
    // the account name stays plain letters
    s.focus = 1;
    s.user.username.clear();
    s.setup_key(39, false);
    s.setup_text(";");
    assert_eq!(s.user.username, ";");
}

#[test]
fn lists_scroll_under_the_wheel() {
    let mut s = start(true);
    draw(&s);
    let g = geometry(1920, 1080);
    let mid = (g.body.0 + g.body.2 / 2, g.body.1 + 200);
    assert_eq!(s.setup_scroll(mid.0, mid.1, 150.0), Outcome::Changed);
    assert_eq!(s.language_scroll, 3);
    draw(&s);
    s.setup_scroll(mid.0, mid.1, 9000.0);
    draw(&s);
    assert!(interact::all_hits().iter().any(|(_, h)| *h == Hit::Language(interact::LANGUAGES.len() - 1)), "the last language can be reached without a keyboard");
    s.step = Step::KeyboardLayout;
    draw(&s);
    assert_eq!(s.setup_scroll(g.body.0 + g.body.2 - 60, mid.1, 400.0), Outcome::Changed);
    assert!(s.list_top[1].is_some() && s.list_top[0].is_none());
}

#[test]
fn a_fade_starts_at_the_old_frame_and_ends_at_the_new() {
    let (a, b) = (vec![0xFF10_2030, 0xFFFF_FFFF], vec![0xFF20_4060, 0xFF00_0000]);
    assert_eq!((mixed(&a, &b, 0.0), mixed(&a, &b, 1.0)), (a.clone(), b.clone()));
    assert_eq!(mixed(&a, &b, 0.5)[0], 0xFF18_3048);
}

#[test]
fn the_picture_sheet_by_mouse_and_keys() {
    let mut s = sample(Page::Account);
    let start = s.avatar.clone();
    s.avatar = AvatarChoice::default();
    let initials = account_picture(&s);
    s.avatar = start.clone();
    click(&mut s, Hit::AvatarToggle);
    click(&mut s, Hit::AvatarTab(3));
    click(&mut s, Hit::AvatarPick(4));
    assert_eq!(s.avatar, start, "nothing is taken before Save");
    draw(&s);
    // the slider and the preview follow the pointer, and the picture never leaves the disc
    let r = interact::face_of(&Hit::AvatarZoom).unwrap();
    let mut p = Pointer::default();
    p.button(&mut s, r.0 + 4, r.1 + 12, true);
    p.motion(&mut s, r.0 + r.2 as i32 + 40, r.1 + 12);
    let zoom = |s: &InstallerState| (s.avatar_sheet.as_ref().unwrap().choice.zoom, s.avatar_sheet.as_ref().unwrap().choice.at);
    assert_eq!(zoom(&s).0, 3.0);
    p.button(&mut s, 0, 0, false);
    let (d, _) = interact::all_hits().into_iter().find(|(_, h)| *h == Hit::AvatarMove).unwrap();
    p.button(&mut s, d.0 + 84, d.1 + 84, true);
    p.motion(&mut s, d.0 + 84 + 42, d.1 + 84);
    assert!((zoom(&s).1 .0 + 42.0 / 168.0 / 3.0).abs() < 1e-4, "it moves with the pointer: {:?}", zoom(&s));
    p.motion(&mut s, d.0 + 5000, d.1 + 84);
    assert!((zoom(&s).1 .0 + 1.0 / 3.0).abs() < 1e-4);
    click(&mut s, Hit::SheetOk);
    assert!(s.avatar_sheet.is_none() && s.avatar.zoom == 3.0 && s.step == Step::UserSetup);
    let sunflower = account_picture(&s);
    assert!(sunflower.starts_with(b"\x89PNG") && sunflower != initials);
    // by keys: the picture is the last stop of the page; Cancel keeps what was there
    s.focus = 7;
    s.focus_zone = FocusZone::Content;
    keys(&mut s, &[SPACE, TAB, RIGHT, TAB, RIGHT, RIGHT]);
    let choice = s.avatar_sheet.as_ref().unwrap().choice.clone();
    assert!(choice.kind != s.avatar.kind && choice.zoom > 1.3, "{choice:?}");
    keys(&mut s, &[ESC]);
    assert!(s.avatar_sheet.is_none() && s.avatar.zoom == 3.0);
    keys(&mut s, &[SPACE, LEFT, LEFT, ENTER]);
    assert_eq!(account_picture(&s), initials, "the monogram again");
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::Look);
}

#[test]
fn a_photo_is_read_cut_and_shown() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    // red at the left, green in the middle square, blue at the right
    image::RgbImage::from_fn(300, 100, |x, _| image::Rgb(if x < 100 { [255, 0, 0] } else if x < 200 { [0, 255, 0] } else { [0, 0, 255] })).save(&path).unwrap();
    let k = super::avatar::photo(&path).unwrap();
    let px = super::avatar::Choice::of(k).pixels("", 32);
    assert!(px.len() == 1024 && px.iter().all(|p| *p == [0, 255, 0]), "the middle square");
    std::fs::write(&path, b"not a picture").unwrap();
    assert!(super::avatar::photo(&path).is_none());
}

/// design review 17 Dec 4:10 PM: a new account's picture is one of the 12 Suggestions, a different one from install to install (as on a
/// Mac), and it is what the account gets when nobody opens the picker.
#[test]
fn a_new_account_starts_with_a_random_suggestion() {
    use sankasi_avatars::gallery::PICTURES;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..40 {
        let s = InstallerState::new(true);
        let super::avatar::Kind::Picture(i) = s.avatar.kind else { panic!("not a Suggestion: {:?}", s.avatar.kind) };
        assert!((i as usize) < PICTURES.len());
        seen.insert(i);
    }
    assert!(seen.len() > 1, "random, not always the same: {seen:?}");
    let all: std::collections::BTreeSet<_> = (0..12).map(|n| match AvatarChoice::suggested(n).kind {
        super::avatar::Kind::Picture(i) => i,
        k => panic!("{k:?}"),
    }).collect();
    assert_eq!(all.len(), 12, "every Suggestion can come up");
    let mut s = sample(Page::Account);
    let picture = account_picture(&s);
    s.avatar = AvatarChoice::default();
    assert_ne!(picture, account_picture(&s), "the account's picture is the Suggestion, not the initials");
}

/// BL10054 (the VM, wired only): Network opened from Review is called "Network", not "Connect to Wi-Fi", the step count stays
/// "of 7", and Continue comes back to Review; so does a change of the account from Review.
#[test]
fn a_change_from_review_comes_back_to_review() {
    let mut s = sample(Page::Review);
    s.network = Default::default();
    s.network.snapshot = Snapshot {
        devices: vec![Device { interface: "enp1s0".into(), wifi: false, connected: true, available: true }],
        access_points: vec![],
        wifi_enabled: false,
        notice: None,
    };
    s.wifi_skipped = true;
    assert_eq!(step_number(Page::Review, &s), Some((6, 7)));
    click(&mut s, Hit::GoTo(Step::Network));
    assert_eq!(s.step, Step::Network);
    assert_eq!(pages::copy(Page::Network, &s).0, "Network", "no Wi-Fi to connect to");
    assert_eq!(step_number(Page::Network, &s), None, "a skipped step has no number");
    assert_eq!(step_number(Page::Review, &s), Some((6, 7)), "and the count does not change");
    click(&mut s, Hit::Next);
    assert_eq!(s.step, Step::Summary, "Continue goes back to Review");
    assert_eq!(s.review_edit, None);
    click(&mut s, Hit::GoTo(Step::UserSetup));
    assert_eq!(s.step, Step::UserSetup);
    keys(&mut s, &[ENTER]);
    assert_eq!(s.step, Step::Summary, "the account changed, back to Review, not on to Choose your look");
    // and from Review, Install still installs
    assert_eq!(s.review_edit, None);
    // a computer with Wi-Fi is still asked to connect to it
    let w = start(false);
    assert_eq!(pages::copy(Page::Network, &w).0, "Connect to Wi-Fi");
}

/// BL10054: Installing (and Done) appear at once, with no fade from Review to leave a ghost behind.
#[test]
fn installing_appears_without_a_fade() {
    assert!(!fades_into(Step::Progress) && !fades_into(Step::Done));
    assert!(fades_into(Step::UserSetup) && fades_into(Step::Summary) && fades_into(Step::Look));
}

/// BL10054 (VM bug 6): every key typed in a burst right after a click lands in the field clicked, with no frame drawn between
/// the keys (the VM lost 9 of 17: QEMU's usb-kbd keeps 16 events and drops the rest, so 8 keys of a burst arrive).
#[test]
fn a_burst_of_keys_after_a_click_lands_whole() {
    let mut s = sample(Page::Account);
    s.user.password_plain.clear();
    s.user.password_confirm.clear();
    click(&mut s, Hit::Focus(2));
    let typed = "Blue-Harbor-2026!";
    for c in typed.chars() {
        s.setup_key(30, c.is_ascii_uppercase());
        s.setup_text(&c.to_string());
    }
    assert_eq!(s.user.password_plain, typed);
    click(&mut s, Hit::Focus(3));
    for c in typed.chars() {
        s.setup_text(&c.to_string());
    }
    assert_eq!((s.user.password_plain.as_str(), s.user.password_confirm.as_str()), (typed, typed), "and nothing went to the other field");
}
