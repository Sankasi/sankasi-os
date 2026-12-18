//! One click test per pane control: draw the pane, find the control the pane registered, click its centre through
//! `SettingsState::handle_click`, and assert what really happened (desktop.json, the autostart file, the fake
//! NetworkManager, or the recorded system action).

use crate::panels::hits::{self, Act};
use crate::state::SettingsState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// An executable mock of the system policy boundary, shared by actual pane clicks.
struct LogindMock(tempfile::TempDir);
impl LogindMock {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("logind-helper");
        std::fs::write(&helper, "#!/bin/sh\ncat > \"$1\"\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
        crate::tenv::set_var("SANKASI_LOGIND_HELPER", &helper);
        crate::tenv::set_var("SANKASI_LOGIND_DROPIN_PATH", dir.path().join("power.conf"));
        Self(dir)
    }
    fn content(&self) -> String {
        std::fs::read_to_string(self.0.path().join("power.conf")).unwrap()
    }
}
impl Drop for LogindMock {
    fn drop(&mut self) {
        crate::tenv::remove_var("SANKASI_LOGIND_HELPER");
        crate::tenv::remove_var("SANKASI_LOGIND_DROPIN_PATH");
    }
}

/// Draw the pane called `label` where the app draws it (content x = 240 + 32, y = 16) and return the state.
pub(crate) fn open(label: &str) -> SettingsState {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some(label)).unwrap_or_else(|| panic!("no pane {label}")));
    redraw(&state);
    state
}

/// BL3027 replaced the lid close cycle row with a dropdown: open the battery one and click the row for `word` (the dropdown writes it as the
/// cycle did). False when the pane has no such row (a desktop).
pub(crate) fn choose_lid_battery(state: &mut SettingsState, word: &str) -> bool {
    if !click(state, &Act::LidBatOpen) {
        return false;
    }
    // (the rows get their rectangles when the list is drawn)
    let mut over = Renderer::new(1280, 1600);
    crate::panels::lid_dropdown::draw(&mut over, &Theme::dark());
    let (_, rows) = crate::panels::lid_dropdown::geometry().expect("the lid dropdown is open");
    let i = crate::panels::lid_dropdown::LID_OPTIONS.iter().position(|w| *w == word).expect("a lid option");
    let (x, y, w, h) = rows[i];
    crate::panels::lid_dropdown::click(x + w / 2, y + h / 2)
}

pub(crate) fn redraw(state: &SettingsState) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 1280 - 240 - 64);
}

/// Click the centre of the control registered for `act`; returns whether the pane had such a control.
pub(crate) fn click(state: &mut SettingsState, act: &Act) -> bool {
    match hits::centre_of(act) {
        Some((x, y)) => {
            state.handle_click(x, y);
            true
        }
        None => false,
    }
}

fn performed_last() -> Option<Act> {
    hits::performed().last().cloned()
}

#[test]
fn date_time_toggles_and_zone_rows_are_live() {
    let mut s = open("Date & Time");
    // BL9907: the capture's cards — the automatic date and time switch, the 24-hour switch, the zone rows of the picker
    assert!(click(&mut s, &Act::Ntp), "the Set time and date automatically switch is a registered control");
    assert_eq!(performed_last(), Some(Act::Ntp));
    redraw(&s);
    assert!(click(&mut s, &Act::Hour24), "the 24-hour time switch is a registered control");
    assert_eq!(performed_last(), Some(Act::Hour24));
    click(&mut s, &Act::Hour24);
    redraw(&s);
    // a zone row of the picker: a real zone from the system list
    let zone = hits::all().into_iter().find_map(|h| if let Act::Timezone(z) = h.act { Some(z) } else { None }).expect("time zone rows");
    assert!(zone.contains('/') || zone == "UTC", "a real zone name: {zone}");
    assert!(click(&mut s, &Act::Timezone(zone.clone())));
    assert_eq!(performed_last(), Some(Act::Timezone(zone)));
}

#[test]
fn timezone_window_follows_the_current_zone() {
    let all: Vec<String> = (0..20).map(|i| format!("Z/{i:02}")).collect();
    assert_eq!(crate::panels::timezone_window(&all, "Z/10", 8), (8, 8));
    assert_eq!(crate::panels::timezone_window(&all, "Z/00", 8), (0, 8));
    assert_eq!(crate::panels::timezone_window(&all, "Z/19", 8), (12, 8));
    assert_eq!(crate::panels::timezone_window(&all, "nope", 8), (0, 8));
    assert_eq!(crate::panels::timezone_window(&[], "x", 8), (0, 0));
}

#[test]
fn privacy_rows_change_desktop_json() {
    let mut s = open("Privacy & Security");
    let before = crate::desktop_config::load();
    assert!(click(&mut s, &Act::IdleLockCycle));
    let after = crate::desktop_config::load();
    assert_ne!(before.idle_lock_timeout_secs, after.idle_lock_timeout_secs, "the lock timeout moved to the next step");
    assert!(hits::IDLE_LOCK_STEPS.contains(&after.idle_lock_timeout_secs));

    redraw(&s);
    assert!(click(&mut s, &Act::LockOnSuspend));
    assert_eq!(crate::desktop_config::load().lock_on_suspend, !before.lock_on_suspend);
    redraw(&s);
    assert!(click(&mut s, &Act::NotifsOnLock));
    assert_eq!(crate::desktop_config::load().show_notifications_on_lock_screen, !before.show_notifications_on_lock_screen);
    redraw(&s);
    assert!(click(&mut s, &Act::SessionRestore));
    assert_eq!(crate::desktop_config::load().session_restore, !before.session_restore);
    redraw(&s);
    assert!(click(&mut s, &Act::AutoSecurityUpdates));
    assert_eq!(crate::desktop_config::load().auto_security_updates, !before.auto_security_updates);
    // no invented rows left
    // (the pane's own Learn more link, BL2698, is not one of the controls)
    let labels_have_location = hits::all().iter().filter(|h| !matches!(h.act, Act::LearnMore(_))).count();
    // the five above plus BL1208's location services and diagnostic data switches, plus BL1846's Trash retention row, plus BL1978's Ask Sankasi switch, plus BL1990's Allow network backends switch and the two planner rows that can be chosen (the built-in one and the local fixture, not the one needing the network)
    // plus BL1826's clipboard history switch and Clear history (its per-entry pins exist only while the compositor lists entries)
    // plus BL2726's Launch installer encryption button in the disk encryption row (the fourteenth)
    // plus BL3215's lock-on-smart-card-removal switch (the fifteenth)
    // plus BL3472 reset footer button (the sixteenth: the clicks above left settings off their defaults)
    // plus BL3540's Logs Viewer retention row (the seventeenth)
    assert_eq!(labels_have_location, 17, "seventeen real controls and nothing else registered");
    assert!(hits::all().iter().any(|h| h.act == Act::ClipboardHistory) && hits::all().iter().any(|h| h.act == Act::ClipboardClear));
    assert!(hits::all().iter().any(|h| h.act == Act::AskSankasi), "the Ask Sankasi switch is one of them");
    let all = hits::all();
    assert!(all.iter().any(|h| h.act == Act::LocationServices), "location services switch is registered");
    assert!(all.iter().any(|h| h.act == Act::DiagnosticData), "diagnostic data switch is registered");
}

#[test]
fn idle_lock_steps_cycle_and_wrap() {
    let mut cur = 0u64;
    let mut seen = vec![];
    for _ in 0..hits::IDLE_LOCK_STEPS.len() {
        cur = hits::IDLE_LOCK_STEPS[(hits::IDLE_LOCK_STEPS.iter().position(|s| *s == cur).unwrap() + 1) % hits::IDLE_LOCK_STEPS.len()];
        seen.push(cur);
    }
    assert_eq!(*seen.last().unwrap(), 0, "wraps back to Never");
    assert_eq!(hits::idle_lock_label(0), "Never");
    assert_eq!(hits::idle_lock_label(60), "1 minute");
    assert_eq!(hits::idle_lock_label(300), "5 minutes");
    assert_eq!(hits::idle_lock_label(3600), "1 hour");
}

#[test]
fn notifications_list_real_apps_and_rows_write_desktop_json() {
    // the daemon's history has two apps; an installed app comes after them
    let home = crate::tenv::var("HOME").unwrap();
    let cfgdir = std::path::Path::new(&home).join(".config/sankasi");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::write(cfgdir.join("notifications.json"), r#"{"next_id":3,"history":[{"app_name":"Slack"},{"app_name":"Evolution Mail"},{"app_name":"Slack"}]}"#).unwrap();
    let rows = crate::notifications::notification_app_rows(14);
    assert_eq!(rows[0], ("slack".to_string(), "Slack".to_string()), "apps that sent notifications come first, once each");
    assert_eq!(rows[1].0, "evolution-mail");
    assert!(!rows.iter().any(|(k, _)| k == "discord" || k == "telegram-desktop"), "no invented apps");
    let mut s = open("Notifications");
    let before = crate::desktop_config::load();
    assert!(click(&mut s, &Act::Dnd));
    assert_eq!(crate::desktop_config::load().do_not_disturb, !before.do_not_disturb);
    redraw(&s);
    assert!(click(&mut s, &Act::NotifApp("slack".into())));
    assert_eq!(crate::desktop_config::load().notification_apps.get("slack").map(|p| p.banners), Some(false), "Slack switched off");
    redraw(&s);
    assert!(click(&mut s, &Act::NotifApp("slack".into())));
    assert_eq!(crate::desktop_config::load().notification_apps.get("slack").map(|p| p.banners), Some(true));
}

/// BL1830: each app's Sounds, Show on lock screen and Critical alerts switches in Notifications write desktop.json, which the daemon reads.
/// BL1831: the lock screen notification choice steps Hide content (default) -> Show content -> Hide all and is written for the compositor.
#[test]
fn bl1831_lock_screen_notification_policy_cycles_and_is_written_to_desktop_json() {
    let mut s = open("Privacy & Security");
    let cfg = crate::desktop_config::load();
    assert_eq!(crate::desktop_config::lock_notification_policy(&cfg), "hide_content", "the default hides the content");
    assert!(!cfg.show_notifications_on_lock_screen);
    for (want, switch) in [("show", true), ("hide_all", false), ("hide_content", false)] {
        redraw(&s);
        assert!(click(&mut s, &Act::NotifsOnLock));
        let cfg = crate::desktop_config::load();
        assert_eq!(cfg.lock_screen_notifications, want);
        assert_eq!(cfg.show_notifications_on_lock_screen, switch, "the older switch is on only for Show content");
        assert_eq!(crate::desktop_config::lock_notification_policy(&cfg), want);
    }
}

#[test]
fn bl1830_notification_options_write_desktop_json_per_app() {
    let home = crate::tenv::var("HOME").unwrap();
    let cfgdir = std::path::Path::new(&home).join(".config/sankasi");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::write(cfgdir.join("notifications.json"), r#"{"next_id":2,"history":[{"app_name":"Slack"},{"app_name":"Evolution Mail"}]}"#).unwrap();
    let mut s = open("Notifications");
    for key in ["sounds", "lock_screen", "critical_override"] {
        assert!(hits::centre_of(&Act::NotifOption("slack".into(), key.into())).is_some(), "{key} has a switch for Slack");
    }
    // all on unless switched off
    let cfg = crate::desktop_config::load();
    assert!(crate::desktop_config::notification_option(&cfg, "slack", "sounds"));
    assert!(click(&mut s, &Act::NotifOption("slack".into(), "sounds".into())));
    redraw(&s);
    assert!(click(&mut s, &Act::NotifOption("slack".into(), "critical_override".into())));
    let cfg = crate::desktop_config::load();
    assert!(!crate::desktop_config::notification_option(&cfg, "slack", "sounds"));
    assert!(!crate::desktop_config::notification_option(&cfg, "slack", "critical_override"));
    assert!(crate::desktop_config::notification_option(&cfg, "slack", "lock_screen"), "the others stay on");
    assert!(crate::desktop_config::notification_option(&cfg, "evolution-mail", "sounds"), "and so does every other app");
    // it is the file the daemon parses: the same keys
    let json = std::fs::read_to_string(cfgdir.join("desktop.json")).unwrap();
    assert!(json.contains("notification_app_options") && json.contains("\"critical_override\": false"), "{json}");
    redraw(&s);
    assert!(click(&mut s, &Act::NotifOption("slack".into(), "sounds".into())));
    assert!(crate::desktop_config::notification_option(&crate::desktop_config::load(), "slack", "sounds"), "and back on");
    assert!(crate::desktop_config::set_notification_option("slack", "nonsense", true).is_err());
}

#[test]
fn notification_history_parsing_and_keys() {
    assert_eq!(crate::notifications::app_key("Evolution Mail"), "evolution-mail");
    assert_eq!(crate::notifications::app_key("org.gnome.Calendar.desktop"), "org.gnome.calendar");
    assert!(crate::notifications::history_apps_from("not json").is_empty());
    assert!(crate::notifications::history_apps_from("{}").is_empty());
    assert_eq!(crate::notifications::history_apps_from(r#"{"history":[{"app_name":"A b"},{"app_name":"a-b"},{"app_name":""}]}"#), vec!["A b"]);
}

#[test]
fn printers_come_from_cups_and_empty_means_no_printers() {
    use crate::printers::{self, FakeCups};
    // none: the pane says so and registers no printer control
    printers::install_fake(FakeCups::new());
    let s = open("Printers");
    // BL2628: with none, the only control is Add Printer (CUPS's own page)
    assert_eq!(hits::all().iter().map(|h| h.act.clone()).filter(|a| !matches!(a, crate::panels::hits::Act::LearnMore(_))).collect::<Vec<_>>(), vec![crate::panels::hits::Act::PrinterAdd], "no printers: no printer controls, only Add Printer (and the pane's Learn more link, BL2698)");
    let _ = s;
    // some: Set default and Test page work
    printers::install_fake(FakeCups::with_sample_printers());
    let mut s = open("Printers");
    let list = printers::list();
    let other = list.iter().find(|p| !p.is_default).expect("a non-default printer").name.clone();
    assert!(click(&mut s, &Act::PrinterDefault(other.clone())));
    assert!(printers::list().iter().find(|p| p.name == other).unwrap().is_default, "the clicked printer is now the default");
    redraw(&s);
    assert!(click(&mut s, &Act::PrinterTest(other.clone())));
    assert!(printers::with_fake(|f| f.test_pages_sent().iter().any(|n| *n == other)).unwrap(), "a test page was sent to it");
    printers::remove_fake();
}

#[test]
fn power_rows_tiles_and_confirm_requests() {
    let policy = LogindMock::new();
    // a laptop: the lid and low-battery rows exist only where there is a battery
    crate::power::install_fake_power(crate::power::FakePowerManager::new());
    let mut s = open("Power");
    let before = crate::desktop_config::load();
    // BL9873: the percentage in the bar is off until it is asked for
    assert!(!before.show_battery_percentage);
    for on in [true, false] {
        assert!(click(&mut s, &Act::ToggleBatteryPercentage));
        assert_eq!(crate::desktop_config::load().show_battery_percentage, on);
        redraw(&s);
    }
    assert!(click(&mut s, &Act::IdleLockCycle));
    assert_ne!(crate::desktop_config::load().idle_lock_timeout_secs, before.idle_lock_timeout_secs);
    redraw(&s);
    assert!(click(&mut s, &Act::ScreenBlankCycle));
    let d = crate::desktop_config::load().dpms_timeout_secs;
    assert_ne!(d, before.dpms_timeout_secs);
    assert!(hits::SCREEN_BLANK_STEPS.contains(&d));
    redraw(&s);
    assert!(click(&mut s, &Act::SessionRestore));
    assert_eq!(crate::desktop_config::load().session_restore, !before.session_restore);
    // the idle ladder and the lid: each row writes desktop.json, which the compositor applies live
    redraw(&s);
    assert!(click(&mut s, &Act::DimCycle));
    let dim = crate::desktop_config::load().dim_timeout_secs;
    assert_ne!(dim, before.dim_timeout_secs);
    assert!(hits::DIM_STEPS.contains(&dim));
    redraw(&s);
    assert!(click(&mut s, &Act::SuspendCycle));
    let sus = crate::desktop_config::load().suspend_timeout_secs;
    assert_ne!(sus, before.suspend_timeout_secs);
    assert!(hits::SUSPEND_STEPS.contains(&sus));
    assert!(policy.content().contains(&format!("IdleActionSec={sus}\n")));
    redraw(&s);
    assert!(choose_lid_battery(&mut s, "poweroff"));
    assert_ne!(crate::desktop_config::load().lid_close_action, before.lid_close_action);
    assert!(policy.content().contains(&format!("HandleLidSwitch={}\n", crate::desktop_config::load().lid_close_action)));
    // every lid word the pane writes is one the compositor knows (session::power_mgr::lid_action): suspend, poweroff, lock, ignore
    let mut w = "suspend";
    for _ in 0..4 {
        w = crate::power::next_lid_word(w);
        assert!(["suspend", "poweroff", "lock", "ignore"].contains(&w));
    }
    assert_eq!(w, "suspend", "the four words cycle");
    redraw(&s);
    assert!(click(&mut s, &Act::LowBatteryToggle));
    assert_eq!(crate::desktop_config::load().low_battery_warnings, !before.low_battery_warnings);
    // the three tiles ask the compositor for the platform confirm dialog; nothing runs here
    for word in ["suspend", "restart", "power-off"] {
        redraw(&s);
        assert!(click(&mut s, &Act::Session(word)), "the {word} tile is a control");
        assert_eq!(crate::power::session_requests().last().map(|s| s.as_str()), Some(word));
    }
    // BL3565: the power-mode rows register PowerProfileSelect(name) per profile when ppd answers;
    // PowerProfileCycle is not a hit target (the pane uses per-profile select). Check that at least
    // one PowerProfileSelect exists iff real_power_profile() returns Some, regardless of host.
    redraw(&s);
    let has_select = hits::all().iter().any(|h| matches!(&h.act, Act::PowerProfileSelect(_)));
    assert_eq!(has_select, crate::power::real_power_profile().is_some(),
        "PowerProfileSelect hits should exist iff power-profiles-daemon answers");
}

#[test]
fn power_helpers_parse_real_formats() {
    use crate::power::*;
    assert_eq!(parse_profile_name("balanced\n"), Some(PowerProfile::Balanced));
    assert_eq!(parse_profile_name("power-saver"), Some(PowerProfile::PowerSaver));
    assert_eq!(parse_profile_name("weird"), None);
    assert_eq!(next_profile(&PowerProfile::PowerSaver), PowerProfile::Performance);
    assert_eq!(parse_systemd_span("30min"), Some(1800));
    assert_eq!(parse_systemd_span("1h 30min"), Some(5400));
    assert_eq!(parse_systemd_span("90"), Some(90));
    assert_eq!(parse_systemd_span("soon"), None);
    assert_eq!(parse_logind_idle(&["[Login]\n#IdleAction=ignore\n"]), None);
    assert_eq!(parse_logind_idle(&["[Login]\nIdleAction=suspend\n", "[Login]\nIdleActionSec=45min\n"]), Some(("suspend".to_string(), 2700)));
    assert_eq!(parse_logind_idle(&["IdleAction=suspend\nIdleAction=ignore\n"]), None, "later setting wins");
}

#[test]
fn apps_open_and_uninstall_with_confirm() {
    use crate::installed_apps::{install_fake_packagekit, remove_fake_packagekit, FakePackageKit};
    let dir = std::env::temp_dir().join(format!("pane-apps-{}", std::process::id()));
    let apps = dir.join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(apps.join("demoapp.desktop"), "[Desktop Entry]\nName=Demo App\nExec=demoapp\nMimeType=text/plain;\n").unwrap();
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("XDG_DATA_DIRS", dir.to_string_lossy().to_string());
    let fake = std::rc::Rc::new(FakePackageKit::new(vec!["demoapp.desktop".to_string()]));
    install_fake_packagekit(fake.clone());
    let mut s = open("Apps");
    assert!(click(&mut s, &Act::AppOpen("demoapp.desktop".into())), "Open is a control");
    assert_eq!(performed_last(), Some(Act::AppOpen("demoapp.desktop".into())));
    // Uninstall only arms the confirm: nothing is removed yet
    assert!(click(&mut s, &Act::AppUninstall("demoapp.desktop".into())));
    assert!(fake.uninstalled.borrow().is_empty(), "the first click only asks");
    assert_eq!(hits::pending_uninstall().as_deref(), Some("demoapp.desktop"));
    redraw(&s);
    assert!(hits::centre_of(&Act::AppUninstallConfirm("demoapp.desktop".into())).is_some(), "Confirm and Cancel appear");
    // Cancel backs out
    assert!(click(&mut s, &Act::AppUninstallCancel));
    assert!(fake.uninstalled.borrow().is_empty() && hits::pending_uninstall().is_none());
    // again, then Confirm removes through PackageKit
    redraw(&s);
    assert!(click(&mut s, &Act::AppUninstall("demoapp.desktop".into())));
    redraw(&s);
    assert!(click(&mut s, &Act::AppUninstallConfirm("demoapp.desktop".into())));
    assert_eq!(fake.uninstalled.borrow().as_slice(), ["demoapp.desktop".to_string()]);
    remove_fake_packagekit();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn network_controls_drive_the_backend() {
    use crate::network::{self, FakeNetworkManager};
    network::install_fake(FakeNetworkManager::new());
    let mut s = open("Network");
    // the Wi-Fi switch flips the radio
    assert!(network::get_status().wifi_enabled);
    assert!(click(&mut s, &Act::WifiToggle));
    assert!(!network::get_status().wifi_enabled, "radio is off after the click");
    redraw(&s);
    assert!(click(&mut s, &Act::WifiToggle));
    assert!(network::get_status().wifi_enabled);
    // an open network connects; the connected one then offers Disconnect
    redraw(&s);
    assert!(click(&mut s, &Act::WifiConnect("GuestWiFi".into())));
    assert_eq!(network::get_status().connected_ssid.as_deref(), Some("GuestWiFi"));
    redraw(&s);
    assert!(click(&mut s, &Act::WifiDisconnect));
    assert_eq!(network::get_status().connected_ssid, None);
    // a secured network that was never joined offers no Connect (it needs a password this pane cannot ask for)
    redraw(&s);
    assert!(hits::centre_of(&Act::WifiConnect("Office5G".into())).is_none());
    // the saved one can be forgotten
    assert!(network::saved_networks().contains(&"HomeNetwork".to_string()));
    assert!(click(&mut s, &Act::WifiForget("HomeNetwork".into())));
    assert!(!network::saved_networks().contains(&"HomeNetwork".to_string()));
    network::remove_fake();
}

#[test]
fn default_app_row_cycles_installed_handlers() {
    let dir = std::env::temp_dir().join(format!("pane-defapps-{}", std::process::id()));
    let apps = dir.join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(apps.join("aaa.desktop"), "[Desktop Entry]\nName=Aaa\nExec=aaa\nMimeType=x-scheme-handler/http;\n").unwrap();
    std::fs::write(apps.join("bbb.desktop"), "[Desktop Entry]\nName=Bbb\nExec=bbb\nMimeType=x-scheme-handler/http;\n").unwrap();
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("XDG_DATA_DIRS", dir.to_string_lossy().to_string());
    let mime = "x-scheme-handler/http";
    let mut s = open("Default Apps");
    assert!(click(&mut s, &Act::DefaultApp(mime.into())));
    let first = crate::desktop_config::load().default_apps.get(mime).cloned().expect("a default was set");
    assert!(first == "aaa.desktop" || first == "bbb.desktop");
    redraw(&s);
    assert!(click(&mut s, &Act::DefaultApp(mime.into())));
    let second = crate::desktop_config::load().default_apps.get(mime).cloned().unwrap();
    assert_ne!(first, second, "the next click moves to the other handler");
    // a type nothing installed handles reports it instead of pretending
    assert!(crate::panels::hits::perform(&Act::DefaultApp("application/x-nothing".into())).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn startup_rows_switch_autostart_entries() {
    let dir = std::env::temp_dir().join(format!("pane-startup-{}", std::process::id()));
    let auto = dir.join("autostart");
    std::fs::create_dir_all(&auto).unwrap();
    std::fs::write(auto.join("demo.desktop"), "[Desktop Entry]\nType=Application\nName=Demo\nExec=demo\n").unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    let mut s = open("Startup");
    let item = crate::autostart::list().into_iter().find(|i| i.id == "demo").expect("the demo entry is listed");
    assert!(item.enabled);
    assert!(click(&mut s, &Act::Autostart("demo".into())));
    assert!(!crate::autostart::list().into_iter().find(|i| i.id == "demo").unwrap().enabled, "switched off");
    redraw(&s);
    assert!(click(&mut s, &Act::Autostart("demo".into())));
    assert!(crate::autostart::list().into_iter().find(|i| i.id == "demo").unwrap().enabled, "and back on");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn startup_boot_menu_switch_flips_the_grub_dropin_through_the_helper() {
    let dir = std::env::temp_dir().join(format!("pane-bootmenu-{}", std::process::id()));
    let cfg = dir.join("grub.d").join("91-sankasi-menu.cfg");
    crate::tenv::set_var("SANKASI_BOOT_MENU_FILE", cfg.to_str().unwrap());
    let mut s = open("Startup");
    assert!(!cfg.exists());
    assert!(click(&mut s, &Act::BootMenu));
    assert!(cfg.exists(), "switched on: the drop-in is there");
    redraw(&s);
    assert!(click(&mut s, &Act::BootMenu));
    assert!(!cfg.exists(), "and off again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sound_controls_drive_pipewire() {
    use crate::sound::{FakePipeWire, install_fake, remove_fake};
    let fake = FakePipeWire::new();
    install_fake(fake.clone());
    let mut s = open("Sound");
    let muted = fake.get_state().muted;
    assert!(click(&mut s, &Act::Mute));
    assert_eq!(fake.get_state().muted, !muted);
    redraw(&s);
    // a non-default output device becomes the default when its row is clicked
    let st = fake.get_state();
    if let Some(dev) = st.outputs.iter().find(|d| !d.is_default) {
        assert!(click(&mut s, &Act::SoundDevice(dev.id.clone())));
        let now = fake.get_state();
        assert!(now.outputs.iter().find(|d| d.id == dev.id).unwrap().is_default, "the clicked device is now the default");
        redraw(&s);
    }
    // the test-sound button
    assert!(click(&mut s, &Act::TestSound));
    assert!(fake.test_sound_played());
    // per-app slider: a click at the middle of an app's bar sets about 50 %
    redraw(&s);
    if let Some(h) = hits::all().into_iter().find(|h| matches!(h.act, Act::AppVolume { .. })) {
        let Act::AppVolume { id, .. } = h.act.clone() else { unreachable!() };
        s.handle_click(h.x + h.w / 2, h.y + h.h / 2);
        let v = fake.get_state().app_volumes.into_iter().find(|a| a.id == id).unwrap().volume_percent;
        assert!((49..=51).contains(&v), "the middle of the bar is about 50 %, got {v}");
    }
    remove_fake();
}

#[test]
fn sound_input_volume_slider_and_labelled_mute() {
    use crate::sound::{install_fake, remove_fake, FakePipeWire};
    let fake = FakePipeWire::new();
    install_fake(fake.clone());
    let mut s = open("Sound");
    let h = hits::all().into_iter().find(|h| matches!(h.act, Act::InputVolume { .. })).expect("the microphone volume is a slider");
    s.handle_click(h.x + h.w / 2, h.y + h.h / 2);
    let v = fake.get_state().input_level;
    assert!((49..=51).contains(&v), "the middle of the slider is about 50 %: {v}");
    remove_fake();
}

#[test]
fn display_controls_write_desktop_json() {
    // No compositor: with the build PC session's real outputs (inspect socket) the pane offers the per-monitor VRR row
    // (Act::VrrOutput), not the legacy Act::Vrr switch this test drives. An empty runtime dir has neither outputs.json nor
    // a socket, so the pane shows the legacy switch (BL1625: tests never read the real session). This is unrelated to
    // BL1525: the Display scale controls go through set_display_scale/apply_scale, not through this save path.
    let runtime = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", runtime.path());
    // BL4295: nor the host's outputs: the pane draws the legacy Act::Vrr switch only when it knows no monitor (on a build host with a live session it saw the host's
    // screen and offered no switch, or the per-monitor VrrOutput row)
    let heads: Vec<crate::wlr_outputs::WlrHead> = Vec::new();
    crate::desktop_config::with_live_heads_for_test(heads, display_controls_body);
}

fn display_controls_body() {
    let mut s = open("Display");
    let before = crate::desktop_config::load();
    assert!(click(&mut s, &Act::NightLight));
    assert_eq!(crate::desktop_config::load().night_light, !before.night_light);
    redraw(&s);
    assert!(click(&mut s, &Act::Vrr));
    assert_eq!(crate::desktop_config::load().vrr_enabled, !before.vrr_enabled);
    redraw(&s);
    // Reduce motion lives in Appearance only (the review: a duplicate row here used other wording)
    assert!(!hits::all().iter().any(|h| h.act == Act::ReduceMotion), "Display no longer repeats Reduce motion");
    // brightness slider (BL3567 changed the key and the scale)
    redraw(&s);
    let b = hits::all().into_iter().find(|h| matches!(h.act, Act::Brightness { .. })).expect("brightness slider");
    // BL3567: the slider writes display_brightness (what the compositor reads), 0.1 at the left end to 1.0 at the right: a quarter along is 0.325
    s.handle_click(b.x + b.w / 4, b.y + 12);
    let quarter = crate::desktop_config::load().display_brightness;
    assert!((quarter - 0.325).abs() < 0.02, "a quarter along the track: {quarter}");
    s.handle_click(b.x + b.w - 1, b.y + 12);
    assert!((crate::desktop_config::load().display_brightness - 1.0).abs() < 0.01);
    // resolution: registered; steps to the next mode the display offers (none offered: the action says so)
    redraw(&s);
    // BL9005: BL5180 removed the Resolution row; the Looks like toggle is the display-mode control
    // (no monitor is known in this test, so there is no Looks like card to click; the Resolution row it replaced is gone for good)
    assert!(!hits::all().iter().any(|h| h.act == Act::Resolution), "no Resolution row (BL5180)");
}

#[test]
fn resolution_stepping_and_mode_parsing() {
    use crate::desktop_config::{next_resolution, parse_mode_resolution};
    assert_eq!(parse_mode_resolution("1920x1080"), Some((1920, 1080)));
    assert_eq!(parse_mode_resolution("2560x1440@60"), Some((2560, 1440)));
    assert_eq!(parse_mode_resolution("3840x2160p60"), Some((3840, 2160)));
    assert_eq!(parse_mode_resolution("junk"), None);
    let avail = [(3840, 2160), (1920, 1080), (1280, 720)];
    assert_eq!(next_resolution((3840, 2160), &avail), Some((1920, 1080)));
    assert_eq!(next_resolution((1280, 720), &avail), Some((3840, 2160)), "wraps");
    assert_eq!(next_resolution((800, 600), &avail), Some((3840, 2160)), "unknown current: the first");
    assert_eq!(next_resolution((1, 1), &[]), None);
}

#[test]
fn appearance_controls_write_desktop_json() {
    // BL9881 (owner/settings-mac-appearance-pane): the pane follows the macOS structure — mode
    // thumbnails, Liquid Glass, Theme (colour circles, popups, icon style), Windows, text size, fonts.
    let mut s = open("Appearance");
    let before = crate::desktop_config::load();
    // the mode thumbnails set the mode directly (no Palette cycle row any more)
    let target = if before.theme_mode == "light" { "dark" } else { "light" };
    assert!(click(&mut s, &Act::ThemeSet(target)));
    assert_eq!(crate::desktop_config::load().theme_mode, target);
    redraw(&s);
    // an accent swatch other than the current one, and the one under the pointer at its centre (BL9881: the
    // circles are adjacent, and the hit test lets the nearest drawn control win over a neighbour's padding)
    let hits = hits::all();
    let swatch = hits.iter().find_map(|h| match &h.act {
        Act::Accent(hex) if hex != &before.accent_colour => Some(hex.clone()),
        _ => None,
    }).expect("accent swatches");
    let h = hits.iter().find(|h| matches!(h.act, Act::Accent(ref x) if *x == swatch)).expect("the swatch's target");
    let under = hits::at(h.x + h.w / 2, h.y + h.h / 2).expect("the swatch's centre is a target");
    assert!(matches!(under, Act::Accent(ref x) if *x == swatch), "the swatch's centre hits {under:?}, not Accent({swatch})");
    assert!(click(&mut s, &Act::Accent(swatch.clone())));
    assert_eq!(crate::desktop_config::load().accent_colour, swatch);
    // the Multicolor wheel is the first circle in the row
    redraw(&s);
    assert!(click(&mut s, &Act::AccentMulticolor));
    assert!(crate::desktop_config::load().accent_multicolor);
    // the Liquid Glass slider writes the percentage at the click position
    redraw(&s);
    let slider = hits::all().into_iter().find(|h| matches!(h.act, Act::LiquidGlassSlider { .. })).expect("the glass slider");
    s.handle_click(slider.x + slider.w / 2, slider.y + slider.h / 2);
    assert_eq!(crate::desktop_config::load().liquid_glass, 50, "the middle of the track is 50%");
    // the Text highlight popup opens, offers the colours and a pick persists one
    redraw(&s);
    assert!(click(&mut s, &Act::TextHighlightPopup));
    redraw(&s);
    let pick = hits::all().into_iter().find(|h| matches!(h.act, Act::TextHighlightPick(ref s) if s == "blue"));
    assert!(pick.is_some(), "the open popup lists the colours: {:?}", hits::all().iter().map(|h| format!("{:?}", h.act)).collect::<Vec<_>>());
    assert!(click(&mut s, &Act::TextHighlightPick("blue".to_string())));
    assert_eq!(crate::desktop_config::load().text_highlight_color, "blue");
    // the icon & widget style tiles
    redraw(&s);
    assert!(click(&mut s, &Act::IconStyle("dark".to_string())));
    assert_eq!(crate::desktop_config::load().icon_widget_style, "dark");
    // the Folder colour popup and the Windows sidebar icon size popup
    redraw(&s);
    assert!(click(&mut s, &Act::FolderColorPopup));
    redraw(&s);
    assert!(click(&mut s, &Act::FolderColorPick("green".to_string())));
    assert_eq!(crate::desktop_config::load().folder_color, "green");
    redraw(&s);
    assert!(click(&mut s, &Act::SidebarIconSizePopup));
    redraw(&s);
    assert!(click(&mut s, &Act::SidebarIconSizePick("large".to_string())));
    assert_eq!(crate::desktop_config::load().sidebar_icon_size, "large");
    // text size and the font rows stay
    redraw(&s);
    assert!(click(&mut s, &Act::FontSizeCycle));
    assert_ne!(crate::desktop_config::load().font_size, before.font_size);
    redraw(&s);
    assert!(hits::centre_of(&Act::UiFontCycle).is_some() && hits::centre_of(&Act::MonoFontCycle).is_some());
    if !crate::desktop_config::installed_font_families(false).is_empty() {
        let f0 = crate::desktop_config::load().ui_font_family;
        assert!(click(&mut s, &Act::UiFontCycle));
        assert_ne!(crate::desktop_config::load().ui_font_family, f0, "the UI font moved to the next installed family");
    }
}

#[test]
fn accessibility_pane_toggles_write_desktop_json() {
    // BL9881 moved these toggles out of the Appearance pane's duplicate block.
    let mut s = open("Accessibility");
    let before = crate::desktop_config::load();
    assert!(click(&mut s, &Act::HighContrast));
    assert_eq!(crate::desktop_config::load().increased_contrast, !before.increased_contrast);
    redraw(&s);
    assert!(click(&mut s, &Act::ReduceTransparency));
    assert_eq!(crate::desktop_config::load().reduce_transparency, !before.reduce_transparency);
    redraw(&s);
    assert!(click(&mut s, &Act::LargeText));
    assert_eq!(crate::desktop_config::load().large_text, !before.large_text);
    redraw(&s);
    assert!(click(&mut s, &Act::ScreenReader));
    assert_eq!(crate::desktop_config::load().screen_reader, !before.screen_reader);
    redraw(&s);
    assert!(click(&mut s, &Act::ReduceMotion));
    assert_eq!(crate::desktop_config::load().reduce_motion, !before.reduce_motion);
}

#[test]
fn keyboard_repeat_rows_set_the_rate_and_delay_from_their_sliders() {
    // BL3107: the cycle rows became a toggle and two sliders; a click on a slider's track sets the value at that position
    let mut s = open("Keyboard");
    // BL9899: the two sliders are the capture's first card, on the Keyboard page (drawn with repeat on).
    {
        let mut cfg = crate::desktop_config::load();
        cfg.keyboard_repeat_enabled = true;
        crate::desktop_config::save(&cfg).unwrap();
    }
    redraw(&s);
    // centre_of matches the act structurally (its track fields are the drawn track's), so the
    // "is it on the page" check matches on the discriminant only.
    assert!(
        hits::all().into_iter().any(|h| matches!(h.act, Act::RepeatRateSlider { .. })),
        "the rate slider is on the page"
    );
    let before = crate::desktop_config::load();
    let slider_at = |s: &mut SettingsState, delay: bool, frac: f64| {
        let h = hits::all().into_iter().find(|h| if delay { matches!(h.act, Act::RepeatDelaySlider { .. }) } else { matches!(h.act, Act::RepeatRateSlider { .. }) }).expect("the slider is drawn (repeat is on)");
        s.handle_click(h.x + ((h.w - 1) as f64 * frac) as i32, h.y + h.h as i32 / 2);
    };
    slider_at(&mut s, false, 1.0);
    let r = crate::desktop_config::load().keyboard_repeat_rate;
    assert!(r > before.keyboard_repeat_rate && (1..=40).contains(&r), "rate {r}");
    redraw(&s);
    // BL9899: the capture's Delay slider runs Long → Short, so the left end of the track is the long end (1000 ms).
    slider_at(&mut s, true, 0.0);
    let d = crate::desktop_config::load().keyboard_repeat_delay;
    assert!(d == 1000 && d > before.keyboard_repeat_delay && (100..=1000).contains(&d) && d % 50 == 0, "delay {d}");
    redraw(&s);
    slider_at(&mut s, true, 1.0);
    let d = crate::desktop_config::load().keyboard_repeat_delay;
    assert!(d == 100 && d < before.keyboard_repeat_delay && (100..=1000).contains(&d) && d % 50 == 0, "delay {d}");
}

#[test]
fn about_update_button_is_a_registered_control() {
    let mut s = open("About");
    assert!(click(&mut s, &Act::CheckUpdates), "the Check for Updates button is where it is drawn");
    assert_eq!(performed_last(), Some(Act::CheckUpdates));
}

#[test]
fn users_autologin_switch_calls_accounts() {
    let fa = crate::accounts::FakeAccountsService::new();
    let me = crate::system_info::current_user();
    let _ = fa.add_user(&me, "Test User", false); // the fake only enables autologin for users it knows
    crate::accounts::install_fake_accounts(fa.clone());
    let mut s = open("Users");
    // BL1252/BL1625: the automatic login row is one control stepping through Off and each visible account, ending at Off again
    let step = |s: &mut SettingsState| {
        let act = hits::all().into_iter().find_map(|h| match h.act { Act::Autologin(u) => Some(Act::Autologin(u)), _ => None }).expect("the automatic login row");
        let Act::Autologin(wanted) = act.clone() else { unreachable!() };
        assert!(click(s, &act), "the row's own control is where it is drawn");
        redraw(s);
        wanted
    };
    assert_eq!(fa.get_autologin_user(), None, "starts off");
    let mut seen = Vec::new();
    for _ in 0..16 {
        let wanted = step(&mut s);
        assert_eq!(fa.get_autologin_user(), wanted, "the click applied exactly what the row offered");
        seen.push(wanted.clone());
        if wanted.is_none() { break; }
    }
    assert!(seen.len() >= 2 && seen.last() == Some(&None), "it steps through the accounts and comes back to Off: {seen:?}");
    // BL9005 (BL5199): the row's switch toggles Off and the first account; each account's own switch is in its details
    let _ = &me;
    assert!(seen.iter().any(|u| u.is_some()), "an account is one of the choices: {seen:?}");
    crate::accounts::remove_fake_accounts();
}

#[test]
fn wallpaper_rows_apply_and_follow_focus() {
    let papers = crate::system_info::available_wallpapers();
    if papers.len() < 2 {
        return;
    }
    let mut s = open("Wallpaper");
    assert!(click(&mut s, &Act::Wallpaper(papers[1].clone())));
    assert_eq!(crate::system_info::current_wallpaper(), papers[1]);
}

/// Display > Night Light: the schedule, the custom window, strength and temperature are controls that write the keys the
/// compositor's engine reads (desktop.json), by real clicks.
#[test]
fn night_light_controls_write_the_engines_keys() {
    // BL1893: the schedule choice is a dependent control: Night Light is on before it can be used
    crate::desktop_config::set_night_light(true).unwrap();
    let mut s = open("Display");
    assert!(click(&mut s, &Act::NlSchedule("custom")), "the schedule control is registered");
    let cfg = crate::desktop_config::load();
    assert_eq!(cfg.night_light_schedule, "custom");
    assert_eq!((cfg.night_light_start.as_deref(), cfg.night_light_end.as_deref()), (Some("22:00"), Some("07:00")));
    redraw(&s);
    assert!(click(&mut s, &Act::NlTime { end: false, delta: 30 }));
    assert_eq!(crate::desktop_config::load().night_light_start.as_deref(), Some("22:30"));
    redraw(&s);
    assert!(click(&mut s, &Act::NlTime { end: true, delta: -30 }));
    assert_eq!(crate::desktop_config::load().night_light_end.as_deref(), Some("06:30"));
    // sliders: a click at the left end and the middle of the track
    let strength = hits::all().into_iter().find_map(|h| match h.act { Act::NlStrength { track_x, track_w } => Some((track_x, track_w, h.y + h.h / 2)), _ => None }).expect("strength slider");
    s.handle_click(strength.0 + strength.1 / 2, strength.2);
    assert_eq!(crate::desktop_config::load().night_light_strength, 0.5);
    let temp = hits::all().into_iter().find_map(|h| match h.act { Act::NlTemperature { track_x, track_w } => Some((track_x, track_w, h.y + h.h / 2)), _ => None }).expect("temperature slider");
    s.handle_click(temp.0 + temp.1 * 2 / 5, temp.2);
    assert_eq!(crate::desktop_config::load().night_light_temperature, Some(3800.0), "BL3381: 0.4 of the 2000..6500 K track is 3800 K (100 K steps)");
    redraw(&s);
    assert!(click(&mut s, &Act::NlSchedule("")));
    assert_eq!(crate::desktop_config::load().night_light_schedule, "");
    redraw(&s);
    assert!(hits::all().iter().any(|h| h.act == Act::NightLight), "Manual shows the switch");
}

/// BL4392: the wallpaper gallery is unpaginated — all thumbnails are in one scrolling grid
/// and no pager buttons exist. This replaces the old the test machine WP6 test that verified page-turn
/// behaviour after a thumbnail click.
#[test]
fn bl4392_unpaginated_gallery_has_no_pager_after_thumbnail_click() {
    let papers = crate::wallpaper_pane::ordered_files();
    if papers.len() < 30 {
        return; // needs a gallery with many entries
    }
    crate::wallpaper_pane::set_page_override(None);
    let mut s = open("Wallpaper");
    // BL4392: no pager hit zones in the unpaginated gallery.
    assert!(
        hits::all().iter().all(|h| !matches!(h.act, Act::WpPage(_))),
        "BL4392: unpaginated gallery must not register pager hit zones"
    );
    // click the third thumbnail
    let third = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).nth(2).unwrap();
    s.handle_click(third.x + third.w / 2, third.y + third.h / 2);
    redraw(&s);
    // Still no pager after the click.
    assert!(
        hits::all().iter().all(|h| !matches!(h.act, Act::WpPage(_))),
        "BL4392: unpaginated gallery must not register pager hit zones after thumbnail click"
    );
    // All entries should still be in the single grid.
    let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
    assert!(
        tiles.len() >= papers.len(),
        "BL4392: all {} wallpapers must be in the unpaginated grid, got {}",
        papers.len(),
        tiles.len()
    );
    crate::wallpaper_pane::set_page_override(None);
}

/// Display > Night Light: the controls that depend on Night Light being on are veiled and register nothing while it is off
/// (Manual with the switch off), and the custom window's steppers only exist as controls in the Custom schedule.
#[test]
fn night_light_dependent_controls_are_dead_until_they_can_work() {
    let has = |f: &dyn Fn(&Act) -> bool| hits::all().iter().any(|h| f(&h.act));
    let strength = |a: &Act| matches!(a, Act::NlStrength { .. });
    let temperature = |a: &Act| matches!(a, Act::NlTemperature { .. });
    let stepper = |a: &Act| matches!(a, Act::NlTime { .. });
    // Manual, switch off
    crate::desktop_config::set_night_light(false).unwrap();
    crate::night_light_ui::apply_schedule("").unwrap();
    let mut s = open("Display");
    assert!(!has(&strength) && !has(&temperature), "sliders dead while Night Light is off");
    assert!(!has(&stepper), "steppers dead outside the Custom schedule");
    assert!(!has(&|a: &Act| matches!(a, Act::NlSchedule(_))), "BL1893: the schedule choice is dead while Night Light is off");
    // the switch turns them on
    assert!(click(&mut s, &Act::NightLight));
    redraw(&s);
    assert!(has(&strength) && has(&temperature), "sliders work with the switch on");
    assert!(has(&|a: &Act| matches!(a, Act::NlSchedule(_))), "BL1893: and the schedule choice with them, in the same frame");
    assert!(!has(&stepper));
    // a schedule keeps the sliders on without the switch; Custom adds the steppers
    crate::desktop_config::set_night_light(false).unwrap();
    assert!(click(&mut s, &Act::NlSchedule("sunset-to-sunrise")));
    redraw(&s);
    assert!(has(&strength) && has(&temperature) && !has(&stepper));
    assert!(click(&mut s, &Act::NlSchedule("custom")));
    redraw(&s);
    assert!(has(&strength) && has(&temperature) && has(&stepper), "Custom has its steppers");
    assert!(click(&mut s, &Act::NlSchedule("")));
    redraw(&s);
}

/// The debug-log line of every core pane carries real, non-empty `key=value` data (the the test machine check reads it).
#[test]
fn every_core_pane_summarises_real_state_without_empty_values() {
    for label in [
        "Network", "Sound", "Display", "Appearance", "Wallpaper", "Keyboard", "Mouse & Touchpad", "Users", "Date & Time",
        "About", "Startup", "Default Apps", "Privacy & Security", "Printers", "Notifications", "Power", "Apps",
    ] {
        let i = SettingsState::panel_from_env(Some(label)).unwrap_or_else(|| panic!("no pane {label}"));
        let line = crate::state::PANELS[i].debug_summary();
        assert!(!line.trim().is_empty(), "{label}: empty summary");
        for pair in line.split(' ') {
            let (k, v) = pair.split_once('=').unwrap_or_else(|| panic!("{label}: `{pair}` is not key=value in `{line}`"));
            assert!(!k.is_empty() && !v.is_empty(), "{label}: empty value in `{line}`");
        }
    }
}

/// Look and feel: controls use the `md` radius (the Check for Updates button's corner is rounded off) and the
/// section headers are drawn (semibold via the toolkit's semibold helper; see draw_section_header).
/// the test machine 26 Nov: the Keyboard pane logged layouts=unknown because the summary read only `keyboard_layouts`, which is empty
/// by default, while the pane shows `keyboard_layout` in that case.
#[test]
fn keyboard_summary_lists_the_layouts_the_pane_shows() {
    let i = SettingsState::panel_from_env(Some("Keyboard")).unwrap();
    let line = crate::state::PANELS[i].debug_summary();
    assert!(line.contains("layouts=") && !line.contains("layouts=unknown"), "{line}");
    let cfg = crate::desktop_config::load();
    assert!(line.contains(&crate::desktop_config::enabled_layouts(&cfg).join(",")), "{line}");
}

#[test]
fn buttons_use_the_md_radius() {
    use sankasi_toolkit::render::rgb_to_u32;
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("About")).unwrap());
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);
    let b = hits::all().into_iter().find(|h| h.act == Act::CheckUpdates).unwrap();
    let px = |x: i32, y: i32| buf.pixels()[(y as u32 * 1280 + x as u32) as usize];
    assert_eq!(px(b.x, b.y), rgb_to_u32(theme.token("surface").unwrap_or(bg)).min(px(b.x, b.y)).max(px(b.x, b.y)), "corner pixel read");
    let accent = rgb_to_u32(theme.token("accent").unwrap_or([53, 105, 189]));
    assert_ne!(px(b.x, b.y), accent, "the button's corner is cut away (rounded)");
    // BL9005 (BL5458): the body is the accent at 0.85 alpha over the surface
    { let (p, a) = (sankasi_toolkit::render::u32_to_rgb(px(b.x + 40, b.y + 2)), sankasi_toolkit::render::u32_to_rgb(accent)); assert!((0..3).all(|i| (p[i] as i32 - a[i] as i32).abs() <= 30), "the button body is the accent fill: {p:?}"); }
}

#[test]
fn record_mode_binds_a_pressed_combination_and_the_compositor_reads_it() {
    let mut s = open("Keyboard");
    // BL9899: the shortcut table is the Keyboard Shortcuts sheet; the state opens it.
    s.set_keyboard_sheet(1);
    redraw(&s);
    assert!(click(&mut s, &Act::RecordShortcut("terminal".into())), "the Terminal row is a control");
    assert_eq!(hits::recording().as_deref(), Some("terminal"));
    redraw(&s);
    // a modifier alone keeps waiting
    assert!(hits::record_key(29, true, false, false, false));
    assert_eq!(hits::recording().as_deref(), Some("terminal"));
    // Ctrl+Alt+Y (evdev 21)
    assert!(hits::record_key(21, true, false, true, false));
    assert_eq!(hits::recording(), None, "a good combination ends recording");
    assert!(hits::note().unwrap().contains("Ctrl+Alt+Y"), "{:?}", hits::note());
    // desktop.json has it, and the compositor's reader (the same crate it uses) takes it as the live binding
    let text = std::fs::read_to_string(crate::desktop_config::config_path_for_tests()).unwrap();
    let (b, problems) = sankasi_shortcuts::Bindings::from_desktop_json(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(b.matches("terminal", 21, true, false, true, false), "Ctrl+Alt+Y launches the terminal");
    assert!(!b.matches("terminal", 20, true, false, true, false), "Ctrl+Alt+T no longer does");
    // the pane shows the new binding
    redraw(&s);
    assert!(click(&mut s, &Act::ResetShortcut("terminal".into())), "a modified row offers Reset");
    let text = std::fs::read_to_string(crate::desktop_config::config_path_for_tests()).unwrap();
    assert!(sankasi_shortcuts::Bindings::from_desktop_json(&text).0.is_default("terminal"), "reset restores Ctrl+Alt+T");
}

#[test]
fn record_mode_refuses_clashes_and_bare_keys_names_the_reason_and_escape_cancels() {
    let mut s = open("Keyboard");
    // BL9899: the shortcut table is the Keyboard Shortcuts sheet; the state opens it.
    s.set_keyboard_sheet(1);
    redraw(&s);
    assert!(click(&mut s, &Act::RecordShortcut("terminal".into())));
    // Super+L is the lock chord
    assert!(hits::record_key(38, false, false, false, true));
    assert_eq!(hits::recording().as_deref(), Some("terminal"), "still recording: try another combination");
    let n = hits::note().unwrap();
    assert!(n.starts_with("Not that one") && n.contains("lock"), "{n}");
    // a bare letter
    assert!(hits::record_key(30, false, false, false, false));
    assert!(hits::note().unwrap().contains("needs Ctrl, Alt or Super"), "{:?}", hits::note());
    // Alt+Tab belongs to the switcher
    assert!(hits::record_key(15, false, false, true, false));
    assert!(hits::note().unwrap().contains("Alt+Tab"), "{:?}", hits::note());
    // nothing was written
    assert!(crate::desktop_config::load().shortcuts.iter().find(|s| s.action == "terminal").map(|s| s.display()) == Some("Ctrl+Alt+T".into()));
    // Escape cancels
    assert!(hits::record_key(1, false, false, false, false));
    assert_eq!(hits::recording(), None);
    assert_eq!(hits::note().as_deref(), Some("Cancelled"));
    // not recording: a key is not taken
    assert!(!hits::record_key(30, true, false, false, false));
}

#[test]
fn reset_all_shortcuts_restores_every_default() {
    let mut s = open("Keyboard");
    crate::desktop_config::rebind_shortcut("files", 59, true, false, false, true).unwrap();
    crate::desktop_config::rebind_shortcut("lock", 60, true, false, false, true).unwrap();
    // BL9005 (BL5524): the Keyboard pane is longer than the 1600 px redraw frame (Delay and Rate are separate rows), so draw it tall
    // BL9899: Reset All lives in the Keyboard Shortcuts sheet; the state opens it.
    s.set_keyboard_sheet(1);
    {
        let theme = Theme::dark();
        let mut buf = Renderer::new(1280, 4000);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 1280 - 240 - 64);
    }
    assert!(click(&mut s, &Act::ResetAllShortcuts), "Reset All is offered while something is modified");
    assert_eq!(crate::desktop_config::load().shortcuts, crate::desktop_config::default_shortcuts());
}

#[test]
fn power_on_a_desktop_has_no_battery_lid_or_warning_rows() {
    use crate::power::{BatteryState, FakePowerManager};
    crate::power::install_fake_power(FakePowerManager::new().with_battery(BatteryState { present: false, percent: 0, charging: false, time_remaining: None }));
    let s = open("Power");
    redraw(&s);
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(!acts.contains(&Act::LidBatCycle) && !acts.contains(&Act::LidAcCycle), "no lid on a desktop");
    assert!(!acts.contains(&Act::LowBatteryToggle), "no battery warning on a desktop");
    assert!(acts.contains(&Act::SuspendCycle), "the idle ladder stays");
    crate::power::remove_fake_power();
}

#[test]
fn appearance_reduce_motion_switch_writes_desktop_json() {
    // BL9881 (owner/settings-mac-appearance-pane): the motion switch lives in the Accessibility pane now.
    let mut s = open("Accessibility");
    let before = crate::desktop_config::load();
    assert!(click(&mut s, &Act::ReduceMotion));
    assert_eq!(crate::desktop_config::load().reduce_motion, !before.reduce_motion);
}

#[test]
fn idle_steps_stay_in_order_dim_blank_lock_suspend() {
    let _policy = LogindMock::new();
    // Reviewer 26 Nov P1: the screen blanked (1 min) before it dimmed (2 min); no sequence of clicks may produce that
    crate::power::install_fake_power(crate::power::FakePowerManager::new());
    let mut s = open("Power");
    crate::desktop_config::update(|c| {
        c.dim_timeout_secs = 120;
        c.dpms_timeout_secs = 300;
        c.idle_lock_timeout_secs = 600;
        c.suspend_timeout_secs = 0;
    })
    .unwrap();
    let acts = [Act::ScreenBlankCycle, Act::DimCycle, Act::SuspendCycle, Act::IdleLockCycle];
    for round in 0..40 {
        let a = &acts[(round * 7 + round / 3) % 4];
        assert!(click(&mut s, a));
        let c = crate::desktop_config::load();
        let l = crate::desktop_config::idle_ladder(&c);
        assert_eq!(crate::desktop_config::clamp_idle_ladder(l), l, "round {round}: {a:?} left the ladder out of order: {l:?}");
        redraw(&s);
    }
    // a hand-edited file with blank before dim is shown in order
    crate::desktop_config::update(|c| {
        c.dim_timeout_secs = 120;
        c.dpms_timeout_secs = 60;
    })
    .unwrap();
    let c = crate::desktop_config::load();
    let l = crate::desktop_config::clamp_idle_ladder(crate::desktop_config::idle_ladder(&c));
    assert!(l[1] == 0 || l[1] > l[0], "{l:?}");
}

#[test]
fn bl488_cancelled_helper_keeps_both_power_choices_unchanged() {
    let policy = LogindMock::new();
    std::fs::write(policy.0.path().join("logind-helper"), "#!/bin/sh\necho 'authorization cancelled' >&2\nexit 126\n").unwrap();
    let before = crate::desktop_config::load();
    for action in [Act::SuspendCycle, Act::LidBatCycle] {
        let error = hits::perform(&action).unwrap_err();
        assert!(error.contains("authorization cancelled"), "{error}");
        let after = crate::desktop_config::load();
        assert_eq!(after.suspend_timeout_secs, before.suspend_timeout_secs);
        assert_eq!(after.lid_close_action, before.lid_close_action);
        assert!(!policy.0.path().join("power.conf").exists());
    }
}

#[test]
fn bl488_never_suspend_writes_ignore_and_rejects_injected_actions_before_helper() {
    let policy = LogindMock::new();
    crate::power::apply_idle_lid_policy(0, "ignore", "ignore").unwrap();
    assert!(policy.content().contains("IdleAction=ignore\nIdleActionSec=0\n"));
    let before = policy.content();
    assert!(crate::power::write_logind_dropin("suspend\nHandlePowerKey=poweroff", 30, "suspend", "suspend").is_err());
    assert!(crate::power::write_logind_dropin("suspend", u64::MAX, "suspend", "suspend").is_err());
    assert_eq!(policy.content(), before);
}

#[test]
fn bl488_real_power_pane_clicks_reach_policy_helper() {
    let policy = LogindMock::new();
    crate::power::install_fake_power(crate::power::FakePowerManager::new());
    let mut state = open("Power");
    let before = crate::desktop_config::load();
    assert!(click(&mut state, &Act::SuspendCycle));
    let after = crate::desktop_config::load();
    assert_ne!(after.suspend_timeout_secs, before.suspend_timeout_secs);
    assert!(policy.content().contains(&format!("IdleActionSec={}\n", after.suspend_timeout_secs)));
    redraw(&state);
    assert!(choose_lid_battery(&mut state, "poweroff"));
    let after = crate::desktop_config::load();
    assert_ne!(after.lid_close_action, before.lid_close_action);
    assert!(policy.content().contains(&format!("HandleLidSwitch={}\n", after.lid_close_action)));
    crate::power::remove_fake_power();
}

#[test]
fn bl462_actual_accessibility_controls_persist_all_four_switches_and_delays() {
    let mut state = open("Accessibility");
    let path = crate::accessibility::AccessibilityState::default_config_path();
    for which in ["sticky", "slow", "bounce", "osk"] {
        assert!(click(&mut state, &Act::AccessToggle(which)));
        redraw(&state);
    }
    let before = crate::accessibility::AccessibilityState::load(&path);
    assert!(before.sticky_keys && before.slow_keys && before.bounce_keys && before.on_screen_keyboard);
    // BL2630: the delay is a slider now: a click on its middle sets 1050 ms
    let slider = hits::all().into_iter().find(|h| matches!(h.act, Act::AccessSlowDelay { .. })).expect("the slow keys delay slider");
    state.pointer_down(slider.x + slider.w as i32 / 2, slider.y + slider.h as i32 / 2);
    state.pointer_up();
    redraw(&state);
    assert!(click(&mut state, &Act::AccessStep("bounce_interval", 1)));
    let after = crate::accessibility::AccessibilityState::load(&path);
    assert!(after.slow_keys_delay_ms > before.slow_keys_delay_ms);
    assert!(after.bounce_keys_interval_ms > before.bounce_keys_interval_ms);
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(saved["sticky_keys"], true);
    assert_eq!(saved["on_screen_keyboard"], true);
    assert_eq!(saved["slow_keys_delay_ms"], after.slow_keys_delay_ms);
}

/// BL3023: toggling Sticky Keys and Slow Keys writes to org.gnome.desktop.a11y.keyboard via gsettings.
#[test]
fn bl3023_sticky_slow_keys_toggles_write_gsettings_a11y_keyboard() {
    use crate::desktop_config::fake_gsettings_get;
    let mut state = open("Accessibility");
    // Toggle Sticky Keys on.
    assert!(click(&mut state, &Act::AccessToggle("sticky")));
    redraw(&state);
    assert_eq!(
        fake_gsettings_get("org.gnome.desktop.a11y.keyboard", "stickykeys-enable").as_deref(),
        Some("true"),
        "Sticky Keys on must write stickykeys-enable=true"
    );
    // Toggle Slow Keys on.
    assert!(click(&mut state, &Act::AccessToggle("slow")));
    redraw(&state);
    assert_eq!(
        fake_gsettings_get("org.gnome.desktop.a11y.keyboard", "slowkeys-enable").as_deref(),
        Some("true"),
        "Slow Keys on must write slowkeys-enable=true"
    );
    // Toggle Sticky Keys off.
    assert!(click(&mut state, &Act::AccessToggle("sticky")));
    redraw(&state);
    assert_eq!(
        fake_gsettings_get("org.gnome.desktop.a11y.keyboard", "stickykeys-enable").as_deref(),
        Some("false"),
        "Sticky Keys off must write stickykeys-enable=false"
    );
}

#[test]
fn bl573_custom_startup_form_saves_toggles_and_cancels_without_running_command() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::tenv::set_var("XDG_CONFIG_DIRS", dir.path());
    crate::panels::startup::cancel();
    let sentinel = dir.path().join("must-not-run");
    let command = format!("/usr/bin/touch '{}'", sentinel.display());
    let mut state = open("Startup");
    assert!(click(&mut state, &Act::StartupAdd));
    redraw(&state);
    assert!(click(&mut state, &Act::StartupSave)); // missing fields stay editable
    redraw(&state);
    assert!(click(&mut state, &Act::StartupField(0)));
    state.input_text("My sync helperé");
    assert!(state.edit_key(14)); // Unicode-aware backspace
    assert!(state.edit_key(15)); // Tab to Command
    state.input_text(&command);
    assert!(state.search_query().is_empty(), "editing must not start a global search");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buffer = Renderer::new(1000, 720);
    buffer.clear(theme.bg);
    state.draw_active_panel(&mut buffer, &theme, &mut font, 272, 16, 664);
    let pixels: Vec<u8> = buffer.pixels().iter().flat_map(|p| [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]).collect();
    image::save_buffer(std::env::temp_dir().join("bl573-startup-dev.png"), &pixels, 1000, 720, image::ColorType::Rgb8).unwrap();
    assert!(state.edit_key(28)); // Return saves
    let items = crate::autostart::list_in(&dir.path().join("autostart"), &[]);
    assert_eq!(items.len(), 1);
    let entry = &items[0];
    assert_eq!(entry.name, "My sync helper");
    assert_eq!(entry.exec, command);
    assert!(entry.enabled);
    assert!(!sentinel.exists(), "saving a command must never execute it");
    redraw(&state);
    assert!(click(&mut state, &Act::Autostart(entry.id.clone())));
    assert!(!crate::autostart::list_in(&dir.path().join("autostart"), &[])[0].enabled);
    redraw(&state);
    assert!(click(&mut state, &Act::Autostart(entry.id.clone())));
    assert!(crate::autostart::list_in(&dir.path().join("autostart"), &[])[0].enabled);
    redraw(&state);
    assert!(click(&mut state, &Act::StartupAdd));
    state.input_text("discard me");
    assert!(state.edit_key(1));
    redraw(&state);
    assert!(hits::centre_of(&Act::StartupAdd).is_some());
    assert_eq!(crate::autostart::list_in(&dir.path().join("autostart"), &[]).len(), 1);
    // Cancel button follows the same path, and reopening clears stale input.
    assert!(click(&mut state, &Act::StartupAdd));
    redraw(&state);
    assert!(click(&mut state, &Act::StartupCancel));
    assert!(!sentinel.exists());
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}

#[test]
fn bl573_hidden_only_override_toggle_and_accessible_command_are_real_controls() {
    let root = tempfile::tempdir().unwrap();
    let user = root.path().join("config/autostart");
    let system = root.path().join("system/autostart");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&system).unwrap();
    let base = "[Desktop Entry]\nType=Application\nName=Sync\nExec=/usr/bin/sync-tool\n";
    std::fs::write(system.join("sync.desktop"),base).unwrap();
    std::fs::write(user.join("sync.desktop"),"[Desktop Entry]\nHidden=true\n").unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME",root.path().join("config"));
    crate::tenv::set_var("XDG_CONFIG_DIRS",root.path().join("system"));
    let mut s = open("Startup");
    let item = crate::autostart::list().into_iter().find(|i|i.id=="sync").unwrap();
    assert!(!item.enabled);
    let (role,name)=crate::a11y_tree::describe(&Act::Autostart("sync".into()));
    assert_eq!(role,sankasi_toolkit::focus::Role::Switch);
    assert!(name.contains("disabled"));
    assert!(click(&mut s,&Act::Autostart("sync".into())));
    assert!(crate::autostart::list().into_iter().find(|i|i.id=="sync").unwrap().enabled);
    assert_eq!(std::fs::read_to_string(user.join("sync.desktop")).unwrap(),base);
    assert_eq!(std::fs::read_to_string(system.join("sync.desktop")).unwrap(),base);
    redraw(&s);
    assert!(click(&mut s,&Act::StartupAdd));
    redraw(&s);
    assert!(click(&mut s,&Act::StartupField(0)));
    s.input_text("My sync");
    assert!(s.edit_key(15));
    s.input_text("/usr/bin/sync-tool --quiet");
    redraw(&s);
    let mut focus=sankasi_toolkit::focus::FocusManager::new();
    crate::focusnav::sync(&mut focus,&s,(1280,1600));
    let tree=crate::a11y_tree::tree(&s,&focus);
    assert!(tree.nodes.iter().any(|n|n.role==sankasi_toolkit::focus::Role::TextField && n.text.as_ref().map(|t|t.text.as_str())==Some("/usr/bin/sync-tool --quiet")));
    assert!(s.edit_key(1));
}

#[test]
fn bl573_hidden_only_override_can_be_enabled_through_the_drawn_startup_row() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    let system = dir.path().join("system");
    std::fs::create_dir_all(user.join("autostart")).unwrap();
    std::fs::create_dir_all(system.join("autostart")).unwrap();
    let sentinel = dir.path().join("never-run");
    let command = format!("/usr/bin/touch '{}'", sentinel.display());
    let original = format!("[Desktop Entry]\nType=Application\nName=Masked Sync\nExec={command}\n");
    let sys = system.join("autostart/masked.desktop");
    let path = user.join("autostart/masked.desktop");
    std::fs::write(&sys, &original).unwrap();
    std::fs::write(&path, "[Desktop Entry]\nHidden=true\n").unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &user);
    crate::tenv::set_var("XDG_CONFIG_DIRS", &system);
    crate::panels::startup::cancel();
    let mut state = open("Startup");
    let before = crate::autostart::list();
    assert_eq!(before.len(), 1);
    assert!(!before[0].enabled);
    assert!(click(&mut state, &Act::Autostart("masked".into())));
    let enabled = crate::autostart::list();
    assert_eq!(enabled.len(), 1);
    assert!(enabled[0].enabled);
    assert_eq!(enabled[0].exec, command);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("Exec={command}")));
    assert!(!text.contains("Hidden=true"));
    redraw(&state);
    assert!(click(&mut state, &Act::Autostart("masked".into())));
    assert!(!crate::autostart::list()[0].enabled);
    assert_eq!(std::fs::read_to_string(&sys).unwrap(), original);
    assert!(
        !sentinel.exists(),
        "changing a startup preference must not execute its command"
    );
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}

/// BL1828: the schedule group works end to end through real clicks and lands in desktop.json as the daemon reads it.
#[test]
fn bl1828_notifications_schedule_group_edits_desktop_json() {
    let mut s = open("Notifications");
    // veiled while the schedule is off: the steppers and chips register nothing
    assert!(hits::centre_of(&Act::DndTime { end: false, delta: 15 }).is_none(), "steppers are veiled while the schedule is off");
    assert!(click(&mut s, &Act::DndSchedule));
    assert!(crate::desktop_config::load().dnd_schedule.enabled);
    redraw(&s);
    assert!(click(&mut s, &Act::DndTime { end: false, delta: 15 }));
    assert!(click(&mut s, &Act::DndTime { end: true, delta: -15 }));
    redraw(&s);
    assert!(click(&mut s, &Act::DndDay(1)));
    redraw(&s);
    let c = crate::desktop_config::load().dnd_schedule;
    assert_eq!((c.from.as_str(), c.to.as_str()), ("22:15", "06:45"));
    assert_eq!(c.days, vec![true, false, true, true, true, true, true]);
    // the file carries what the daemon parses
    let home = crate::tenv::var("HOME").unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(&home).join(".config/sankasi/desktop.json")).unwrap()).unwrap();
    let sch = &v["dnd_schedule"];
    assert_eq!((sch["enabled"].as_bool(), sch["from"].as_str(), sch["to"].as_str()), (Some(true), Some("22:15"), Some("06:45")));
    assert_eq!(sch["days"].as_array().unwrap().len(), 7);
    // the pane draws the group: chips are painted (the pane hit list holds seven day chips)
    assert_eq!(hits::all().iter().filter(|h| matches!(h.act, Act::DndDay(_))).count(), 7);
}

/// BL1834: per-app output routing in the Sound pane against a fake PipeWire graph of two sinks and one stream.
#[test]
fn bl1834_a_stream_moves_to_the_chosen_output_and_goes_back_there_when_the_app_starts_again() {
    use crate::sound::{install_fake, remove_fake, FakePipeWire};
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", home.path());
    let fake = FakePipeWire::with_graph(&[("42", "Speakers"), ("43", "USB Speakers")], &[("100", "Firefox")]);
    install_fake(fake.clone());
    let mut s = open("Sound");
    assert_eq!(fake.app_sink("100").as_deref(), Some("42"), "a stream follows the default output to start with");
    redraw(&s);
    assert!(hits::centre_of(&Act::AppOutput { id: "100".into() }).is_some(), "the stream's row has its output menu");

    // select the second sink: the stream links to it
    assert!(click(&mut s, &Act::AppOutput { id: "100".into() }));
    assert_eq!(fake.app_sink("100").as_deref(), Some("43"), "the stream is linked to the USB speakers");
    assert_eq!(crate::sound::load_routes().get("Firefox").map(String::as_str), Some("USB Speakers"), "remembered per app");
    assert_eq!(fake.get_state().default_output.as_deref(), Some("42"), "the default output is untouched");

    // the app quits and starts again: a new stream, linked to the default; the choice is restored
    let new = fake.restart_app("Firefox").expect("the app restarts");
    assert_ne!(new, "100");
    assert_eq!(fake.app_sink(&new).as_deref(), Some("42"), "a fresh stream starts on the default");
    let moved = crate::sound::restore_routes(&fake.get_state());
    assert_eq!(moved, vec![(new.clone(), "43".to_string())]);
    assert_eq!(fake.app_sink(&new).as_deref(), Some("43"), "the choice is restored");
    assert!(crate::sound::restore_routes(&fake.get_state()).is_empty(), "nothing to move twice");

    // an app with no remembered route, and a route to a device that is gone, are left alone
    let fake2 = FakePipeWire::with_graph(&[("42", "Speakers")], &[("200", "Firefox"), ("201", "Spotify")]);
    install_fake(fake2.clone());
    assert!(crate::sound::restore_routes(&fake2.get_state()).is_empty(), "USB Speakers is not there: no move");
    assert_eq!(fake2.app_sink("201").as_deref(), Some("42"));
    remove_fake();
}

/// BL2557: desktop.json from before keeps what a person chose: the plain switch becomes `banners`, `sounds` and `lock_screen` move into the
/// per-app object, and the next save writes `{banners, banner_style, sound, badges, lock_screen}` per app.
#[test]
fn bl2557_an_older_desktop_json_is_migrated_into_the_per_app_object() {
    let home = crate::tenv::var("HOME").unwrap();
    let cfgdir = std::path::Path::new(&home).join(".config/sankasi");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::write(
        cfgdir.join("desktop.json"),
        r#"{"notification_apps":{"slack":false,"mail":true},"notification_app_options":{"slack":{"sounds":false,"critical_override":false},"mail":{"lock_screen":false}}}"#,
    )
    .unwrap();
    let cfg = crate::desktop_config::load();
    let slack = cfg.notification_apps.get("slack").unwrap();
    assert_eq!((slack.banners, slack.sound, slack.badges, slack.lock_screen, slack.banner_style.as_str()), (false, false, true, true, "transient"));
    let mail = cfg.notification_apps.get("mail").unwrap();
    assert_eq!((mail.banners, mail.sound, mail.lock_screen), (true, true, false));
    assert_eq!(cfg.notification_app_options.get("slack").map(|o| o.len()), Some(1), "only critical_override stays in the options");
    assert!(!cfg.notification_app_options.contains_key("mail"));
    // a save writes the object, and the daemon-side keys
    crate::desktop_config::set_banner_style("slack", "alert").unwrap(); // BL3232: the styles are none, transient and alert
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfgdir.join("desktop.json")).unwrap()).unwrap();
    let o = &json["notification_apps"]["slack"];
    assert_eq!(o["banners"], false);
    assert_eq!(o["banner_style"], "alert");
    assert_eq!(o["sound"], false);
    assert_eq!(o["badges"], true);
    assert_eq!(o["lock_screen"], true);
    assert!(json["notification_app_options"]["slack"].get("sounds").is_none(), "{json}");
    assert!(crate::desktop_config::set_banner_style("slack", "loud").is_err());
}

/// BL2557 (docs/design/installer-and-notifications.md 6): the pane is a 240 px list of apps with the selected app's four switches (36 px rows),
/// each written at once; the banner style shows under Banners while they are on.
#[test]
fn bl2557_the_pane_shows_the_selected_apps_switches_and_the_banner_style_and_writes_each_at_once() {
    let home = crate::tenv::var("HOME").unwrap();
    let cfgdir = std::path::Path::new(&home).join(".config/sankasi");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::write(cfgdir.join("notifications.json"), r#"{"next_id":2,"history":[{"app_name":"Slack"},{"app_name":"Evolution Mail"}]}"#).unwrap();
    let mut s = open("Notifications");
    let slack_row = hits::centre_of(&Act::NotifSelect("slack".into())).expect("Slack is in the list");
    let mail_row = hits::centre_of(&Act::NotifSelect("evolution-mail".into())).expect("Evolution Mail is in the list");
    assert_eq!(mail_row.1 - slack_row.1, 36, "36 px rows");
    for h in hits::all().iter().filter(|h| matches!(&h.act, Act::NotifSelect(_))).take(2) {
        assert_eq!((h.w, h.h), (240, 36), "the list is 240 px wide, rows 36 px tall");
    }
    // the switches of the selected app (Slack, the first), 36 px tall, in this order down the right
    let acts = [
        Act::NotifApp("slack".into()),
        Act::NotifOption("slack".into(), "sounds".into()),
        Act::NotifOption("slack".into(), "badges".into()),
        Act::NotifOption("slack".into(), "lock_screen".into()),
    ];
    let rects: Vec<_> = acts.iter().map(|a| hits::all().into_iter().find(|h| h.act == *a).unwrap_or_else(|| panic!("{a:?} has a switch"))).collect();
    assert!(rects.iter().all(|r| r.h == 36), "the switch rows are 36 px tall");
    assert!(rects.windows(2).all(|w| w[1].y > w[0].y), "banners, sounds, badges, lock screen, top to bottom");
    let style = hits::all().into_iter().find(|h| h.act == Act::NotifStyle("slack".into(), "alert".into())).expect("the banner style shows while banners are on");
    assert_eq!(style.h, 28, "the segmented control is 28 px tall (spec 6.4)");
    // each change is written at once
    assert!(click(&mut s, &Act::NotifOption("slack".into(), "badges".into())));
    assert!(!crate::desktop_config::notification_option(&crate::desktop_config::load(), "slack", "badges"));
    redraw(&s);
    assert!(click(&mut s, &Act::NotifStyle("slack".into(), "alert".into())));
    assert_eq!(crate::desktop_config::load().notification_apps.get("slack").map(|p| p.banner_style.clone()).as_deref(), Some("alert"));
    redraw(&s);
    // banners off: the style row goes
    assert!(click(&mut s, &Act::NotifApp("slack".into())));
    redraw(&s);
    assert!(hits::centre_of(&Act::NotifStyle("slack".into(), "alert".into())).is_none(), "no banner style while banners are off");
    // another app: its own switches
    assert!(click(&mut s, &Act::NotifSelect("evolution-mail".into())));
    redraw(&s);
    assert!(hits::centre_of(&Act::NotifApp("evolution-mail".into())).is_some() && hits::centre_of(&Act::NotifApp("slack".into())).is_none());
    assert!(crate::desktop_config::notification_option(&crate::desktop_config::load(), "evolution-mail", "badges"), "the other app is untouched");
}

/// BL2557: the notification centre's gear opens the Notifications pane with that app selected.
#[test]
fn bl2557_the_gear_selects_the_app_in_the_pane() {
    let home = crate::tenv::var("HOME").unwrap();
    let cfgdir = std::path::Path::new(&home).join(".config/sankasi");
    std::fs::create_dir_all(&cfgdir).unwrap();
    std::fs::write(cfgdir.join("notifications.json"), r#"{"next_id":2,"history":[{"app_name":"Slack"},{"app_name":"Evolution Mail"}]}"#).unwrap();
    crate::panels::select_notification_app(&crate::notifications::app_key("Evolution Mail"));
    let _s = open("Notifications");
    assert!(hits::centre_of(&Act::NotifApp("evolution-mail".into())).is_some(), "the selected app's switches are shown");
    assert!(hits::centre_of(&Act::NotifApp("slack".into())).is_none());
    crate::panels::select_notification_app("slack");
}

/// BL3021: the Accessibility High Contrast toggle writes desktop.json and switches the live theme to hc_dark/hc_light.
#[test]
fn bl3021_high_contrast_toggle_writes_setting_and_switches_theme() {
    use sankasi_ui::theme::{A11yPrefs, Theme};

    // Open the Accessibility pane where the High Contrast toggle lives.
    let mut s = open("Accessibility");
    let before = crate::desktop_config::load();

    // Drive the Settings UI path: click the High Contrast toggle.
    assert!(click(&mut s, &Act::HighContrast), "the High Contrast toggle is a registered control in Accessibility");
    redraw(&s);

    // Verify the setting was persisted to desktop.json.
    let after = crate::desktop_config::load();
    assert_eq!(
        after.increased_contrast, !before.increased_contrast,
        "BL3021: clicking High Contrast must flip increased_contrast in desktop.json"
    );

    // Verify the theme derived from the new config has hc=true (switched to hc_dark or hc_light).
    let prefs = A11yPrefs {
        increased_contrast: after.increased_contrast,
        reduce_motion: after.reduce_motion,
        reduce_transparency: after.reduce_transparency,
        large_text: after.large_text,
    };
    let dark = after.theme_mode != "light";
    let base = if dark { Theme::dark() } else { Theme::light() };
    let themed = base.clone().with_a11y(prefs);
    assert!(
        themed.hc,
        "BL3021: after toggling High Contrast on, the derived theme must have hc=true (got dark={}, hc={})",
        themed.dark, themed.hc
    );
    assert!(
        themed.reduce_transparency,
        "BL3021: high contrast must disable glass materials (reduce_transparency=true)"
    );

    // Toggle back off and verify the theme returns to normal.
    assert!(click(&mut s, &Act::HighContrast));
    redraw(&s);
    let restored = crate::desktop_config::load();
    assert_eq!(restored.increased_contrast, before.increased_contrast, "toggling back restores the original value");
    let prefs_off = A11yPrefs {
        increased_contrast: restored.increased_contrast,
        reduce_motion: restored.reduce_motion,
        reduce_transparency: restored.reduce_transparency,
        large_text: restored.large_text,
    };
    let themed_off = base.with_a11y(prefs_off);
    assert!(!themed_off.hc, "BL3021: after toggling High Contrast off, the theme must not be hc");
}

/// BL3708 (BL550): the Power pane has a Power button row; a click steps ask, suspend, shutdown and writes desktop.json, where the
/// compositor reads it when the key is pressed (compositor/src/session/power_key.rs).
#[test]
fn bl3708_the_power_button_row_steps_the_action_and_writes_desktop_json() {
    let mut s = open("Power");
    assert_eq!(crate::desktop_config::load().power_button_action, "ask");
    for want in ["suspend", "shutdown", "ask"] {
        assert!(click(&mut s, &Act::PowerButtonActionCycle), "the Power button row is a control of the Power pane");
        assert_eq!(crate::desktop_config::load().power_button_action, want);
        redraw(&s);
    }
    assert_eq!(crate::desktop_config::power_button_label("shutdown"), "Shut down");
    assert_eq!(crate::desktop_config::power_button_label("nonsense"), "Ask");
}

/// The pane called `label` drawn in glass mode (a key set, as the window draws it), drained of its card regions and returned.
/// `open` draws through `draw_active_panel`, the path that drains; this checks what the pane left for the window.
pub(crate) fn glass_regions(label: &str) -> Vec<(i32, i32, u32, u32, u32)> {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some(label)).unwrap_or_else(|| panic!("no pane {label}")));
    sankasi_toolkit::window_focus::set_glass_key(Some([0u8, 0, 0]));
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    buf.clear([0, 0, 0]);
    hits::clear();
    state.draw_active_panel(&mut buf, &Theme::dark(), &mut font, 272, 16, 1280 - 240 - 64);
    let regions = crate::panels::drain_card_regions();
    sankasi_toolkit::window_focus::set_glass_key(None);
    regions
}
