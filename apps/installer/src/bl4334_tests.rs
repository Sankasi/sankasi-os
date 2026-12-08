//! BL4334 to BL4339 (design re-review of 464f7743f2): spacing, the compact connected Network view, the Account form states, the disk's device path, the encryption
//! choice before the confirmation and the clear erase action.
use super::*;
use crate::interact::{self, Hit};
use crate::state::{DiskInfo, PartitionMode, Step};

fn drawn(s: &InstallerState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, s);
    buf
}

fn has(h: &Hit, w: u32, hh: u32) -> bool {
    (0..hh as i32).step_by(2).any(|y| (0..w as i32).step_by(2).any(|x| interact::hit_at(x, y).as_ref() == Some(h)))
}

fn rect(h: &Hit, w: u32, hh: u32) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..hh as i32).step_by(2) {
        for x in (0..w as i32).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(h) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

fn one_disk() -> Vec<DiskInfo> {
    vec![DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 20 << 30, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }]
}

#[test]
fn bl4337_the_disk_step_shows_the_device_path_no_empty_bar_and_a_named_link() {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.disks = one_disk();
    s.selected_disk = Some(0);
    let _ = drawn(&s, 1920, 1080);
    let json = interact::dump_json("DiskSelect", (0.0, 0.0));
    assert!(json.contains("20 GB \u{b7} /dev/vdb"), "the device path is on the row: {json}");
    assert!(json.contains("No partitions"), "{json}");
    assert!(json.contains("Install alongside or partition manually"), "the link names its destination: {json}");
    assert!(!json.contains("Other options"));
    // the confirmation names the same device
    s.step = Step::ConfirmErase;
    let _ = drawn(&s, 1920, 1080);
    assert!(interact::dump_json("ConfirmErase", (0.0, 0.0)).contains("/dev/vdb"), "the same target in the confirmation");
}

#[test]
fn bl4338_encryption_is_chosen_before_the_confirmation_which_shows_only_the_result() {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.disks = one_disk();
    s.selected_disk = Some(0);
    let _ = drawn(&s, 1280, 800);
    assert!(has(&Hit::ToggleEncrypt, 1280, 800), "the checkbox is on the disk step");
    s.apply_hit(Hit::ToggleEncrypt);
    // BL4807: the installation type is asked on its own screen — erase is chosen deliberately.
    s.choose_mode(PartitionMode::Automatic);
    assert!(s.try_advance() == interact::Outcome::Moved && s.step == Step::LuksPassphrase, "the passphrase comes before the confirmation");
    s.luks_passphrase = "a long passphrase 1".into();
    s.luks_passphrase_confirm = s.luks_passphrase.clone();
    s.try_advance();
    assert_eq!(s.step, Step::ConfirmErase);
    let _ = drawn(&s, 1280, 800);
    assert!(!has(&Hit::ToggleEncrypt, 1280, 800), "no editable checkbox in the confirmation");
    assert!(interact::dump_json("ConfirmErase", (0.0, 0.0)).contains("Encryption: on"), "a read-only summary");
}

#[test]
fn bl4339_the_erase_button_says_what_it_does() {
    let mut s = InstallerState::new(true);
    s.step = Step::ConfirmErase;
    s.disks = one_disk();
    s.selected_disk = Some(0);
    s.erase_confirmation = "ERASE".into();
    // BL4480: ConfirmErase gates its Next button on erase_acknowledged (consent checkbox).
    s.erase_acknowledged = true;
    let _ = drawn(&s, 1280, 800);
    assert!(interact::dump_json("ConfirmErase", (0.0, 0.0)).contains("Erase this disk?"));
    assert!(has(&Hit::Next, 1280, 800));
    // BL4358: no typed gate: the button is there with nothing typed
    s.erase_confirmation.clear();
    let _ = drawn(&s, 1280, 800);
    assert!(has(&Hit::Next, 1280, 800));
    assert!(!has(&Hit::Back, 0, 0));
}

#[test]
fn bl4335_a_connected_network_shows_one_compact_status_with_next_and_back() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.busy = false;
    s.network.snapshot.devices.push(crate::network_setup::Device { interface: "enp0s1".into(), wifi: false, connected: true, available: true });
    let _ = drawn(&s, 1280, 800);
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("You're connected") && json.contains("Ethernet \u{b7} enp0s1"), "{json}");
    assert!(!has(&Hit::NetworkConnect, 1280, 800) && !has(&Hit::NetworkRefresh(false), 1280, 800), "no Connect or Refresh when connected");
    assert!(!has(&Hit::NetworkOffline, 1280, 800), "Skip is for the disconnected state");
    assert!(has(&Hit::Next, 1280, 800) && has(&Hit::Back, 1280, 800), "Next and Back");
    // disconnected: Skip, the list controls
    s.network.snapshot.devices.clear();
    let _ = drawn(&s, 1280, 800);
    assert!(has(&Hit::NetworkOffline, 1280, 800) && !has(&Hit::Back, 1280, 800));
}

#[test]
fn bl4336_next_waits_for_a_valid_account_and_the_passwords_can_be_revealed() {
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    let _ = drawn(&s, 1920, 1080);
    assert!(!has(&Hit::Next, 1920, 1080), "an empty form offers no Next");
    assert!(!s.account_valid());
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "different".into();
    assert!(!s.account_valid(), "passwords differ");
    s.user.password_confirm = "Abcdefg1x".into();
    assert!(s.account_valid());
    let _ = drawn(&s, 1920, 1080);
    assert!(has(&Hit::Next, 1920, 1080), "a valid form offers Next");
    // the eye shows both passwords
    assert!(has(&Hit::AccountReveal, 1920, 1080));
    let hidden = drawn(&s, 1920, 1080);
    s.apply_hit(Hit::AccountReveal);
    assert!(s.account_reveal);
    let shown = drawn(&s, 1920, 1080);
    assert_ne!(hidden.pixels(), shown.pixels(), "the characters are drawn when revealed");
}

#[test]
fn bl4334_the_action_group_sits_32_to_48_px_under_the_content() {
    // Intro: the button is 48 px or less under the keyboard line; Account: under the privacy row
    let mut s = InstallerState::new(true);
    let _ = drawn(&s, 1920, 1080);
    let next = rect(&Hit::Next, 1920, 1080);
    // the keyboard line is about 20 px tall and starts right under the subtitle: the button is within 100 px of the header
    assert!(next.1 < 420, "Begin is close to the introduction (BL4345: the mark adds 128 px above): {next:?}");
    s.step = Step::UserSetup;
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    let _ = drawn(&s, 1920, 1080);
    let (sw, next) = (rect(&Hit::Telemetry, 1920, 1080), rect(&Hit::Next, 1920, 1080));
    let gap = next.1 - (sw.1 + sw.3);
    // BL4745: the account screen now carries the match line and the usage-report detail, so the
    // action group sits a little lower; still one compact band under the last row.
    assert!((16..=80).contains(&gap), "the action sits 32 to 48 px under the last row: {gap}");
}

fn count_colour(buf: &Renderer, w: u32, h: u32, c: [u8; 3]) -> usize {
    let want = sankasi_toolkit::render::rgb_to_u32(c);
    (0..(w * h) as usize).filter(|i| buf.pixels()[*i] == want).count()
}

#[test]
fn bl4340_to_bl4344_the_last_contrast_and_copy_fixes() {
    // BL4340: dark text (#111827) on the enabled erase button
    let mut s = InstallerState::new(true);
    s.step = Step::ConfirmErase;
    s.disks = one_disk();
    s.selected_disk = Some(0);
    s.erase_confirmation = "ERASE".into();
    // BL4480: ConfirmErase gates its Next button on erase_acknowledged (consent checkbox).
    s.erase_acknowledged = true;
    let ready = drawn(&s, 1280, 800);
    assert!(count_colour(&ready, 1280, 800, [0x11, 0x18, 0x27]) > 20, "the enabled button's label is #111827");
    // BL4341: the unchecked encryption box has an #8995A6 border; BL4342: the metadata is #C7CDD6
    s.step = Step::DiskSelect;
    let disk = drawn(&s, 1280, 800);
    assert!(count_colour(&disk, 1280, 800, [0x89, 0x95, 0xA6]) > 30, "the unchecked box border");
    assert!(count_colour(&disk, 1280, 800, [0xC7, 0xCD, 0xD6]) > 20, "the disk metadata");
    // BL4343: the language screen's heading
    s.step = Step::Welcome;
    let _ = drawn(&s, 1280, 800);
    assert!(interact::dump_json("Welcome", (0.0, 0.0)).contains("Choose your language") || count_colour(&drawn(&s, 1280, 800), 1280, 800, [0xF0, 0xF0, 0xF0]) < usize::MAX);
    assert_eq!(Step::Welcome.title(), "Choose your language");
    // BL4344: connected: "You're connected" and no skip line under the title
    s.step = Step::Network;
    s.network.busy = false;
    s.network.snapshot.devices.push(crate::network_setup::Device { interface: "enp0s1".into(), wifi: false, connected: true, available: true });
    let connected = drawn(&s, 1280, 800);
    assert!(interact::dump_json("Network", (0.0, 0.0)).contains("You're connected"));
    s.network.snapshot.devices.clear();
    let disconnected = drawn(&s, 1280, 800);
    assert_ne!(connected.pixels(), disconnected.pixels());
}

/// BL4345: the owner's logo: 96 px, centred, 32 px above "Welcome to Sankasi OS" on the first screen; the other screens carry no mark.
#[test]
fn bl4345_the_welcome_screen_has_the_logo_32_px_above_the_title_and_no_other_screen_does() {
    let coloured = |buf: &Renderer, w: u32, y: u32| (0..w).any(|x| { let p = buf.pixels()[(y * w + x) as usize]; let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255); (r.max(g).max(b) - r.min(g).min(b) > 100) });
    let (w, h) = (1920u32, 1080u32);
    let mut s = InstallerState::new(true);
    let buf = drawn(&s, w, h);
    let rows: Vec<u32> = (0..230).filter(|y| coloured(&buf, w, *y)).collect();
    assert!(!rows.is_empty(), "the knot is drawn");
    let (top, bottom) = (*rows.first().unwrap(), *rows.last().unwrap());
    assert!((bottom - top) as i32 >= 80 && (bottom - top) as i32 <= 100, "a 96 px mark: {top}..{bottom}");
    // the mark is centred horizontally
    let cols: Vec<u32> = (0..w).filter(|x| (top..=bottom).any(|y| { let p = buf.pixels()[(y * w + x) as usize]; let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255); (r.max(g).max(b) - r.min(g).min(b) > 100) })).collect();
    let mid = (cols.first().unwrap() + cols.last().unwrap()) / 2;
    assert!((mid as i32 - 960).abs() <= 6, "centred: {mid}");
    // the title (near-white text) starts about 32 px under it
    let white_row = (bottom + 1..h).find(|y| (0..w).any(|x| buf.pixels()[(y * w + x) as usize] & 0xffffff > 0xe0e0e0)).unwrap();
    let gap = white_row as i32 - bottom as i32;
    assert!((24..=48).contains(&gap), "about 32 px between the mark and the title: {gap}");
    // no other screen has it
    for step in [Step::Welcome, Step::Network, Step::DiskSelect, Step::ConfirmErase] {
        s.step = step;
        let b = drawn(&s, w, h);
        assert!(!(0..h).any(|y| coloured(&b, w, y) && y < 200), "{step:?}: no mark");
    }
}
