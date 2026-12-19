//! BL9909 (owner/settings-mac-general-login-items-extensions): the Login Items & Extensions page over a machine's
//! own inventory — a fake autostart folder, a fake `/proc` and a fake `systemctl --user` — read through the real
//! drawing and pointer paths. The capture's rows are stand-ins on a real machine; here the fixture IS the machine.

use super::hits::{self, Act};
use crate::pane_clicks::{click, open, redraw};
use crate::state::SettingsState;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const W: u32 = 976;

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// The machine: two autostart folders, an applications folder, a `/proc` with one live agent and a `systemctl`.
struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    /// `with_services` writes the unit tables; without it there is no systemctl at all (a machine with no user
    /// service manager).
    fn new(with_services: bool) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (user, sys) = (d.join("config/autostart"), d.join("etc/autostart"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::create_dir_all(d.join("etc")).unwrap();
        std::fs::create_dir_all(d.join("data/applications")).unwrap();
        std::fs::create_dir_all(d.join("proc/4321")).unwrap();
        // the agent is alive: its pid's command line is the entry's Exec
        std::fs::write(d.join("proc/4321/cmdline"), "/usr/bin/session-indicator\0--quiet\0").unwrap();
        crate::tenv::set_var("SANKASI_TEST_PROC_DIR", d.join("proc"));
        crate::tenv::set_var("XDG_CONFIG_HOME", d.join("config"));
        crate::tenv::set_var("XDG_CONFIG_DIRS", d.join("etc"));
        crate::tenv::set_var("XDG_DATA_HOME", d.join("data"));
        crate::tenv::set_var("XDG_DATA_DIRS", d.join("etc"));
        // a system entry and an entry the person made here
        std::fs::write(
            sys.join("thunderbird.desktop"),
            "[Desktop Entry]\nType=Application\nName=Thunderbird Mail\nExec=thunderbird\nIcon=thunderbird\n",
        )
        .unwrap();
        std::fs::write(
            user.join("sankasi-custom-1.desktop"),
            "[Desktop Entry]\nType=Application\nName=My Sync\nExec=/usr/bin/mysync\n",
        )
        .unwrap();
        std::fs::write(
            user.join("indicator.desktop"),
            "[Desktop Entry]\nType=Application\nName=Session Indicator\nExec=/usr/bin/session-indicator --quiet\nNoDisplay=true\nIcon=video-display\n",
        )
        .unwrap();
        // an installed application the + button can add, and one that is already an entry
        std::fs::write(
            d.join("data/applications/fake-app.desktop"),
            "[Desktop Entry]\nType=Application\nName=Fake App\nExec=fake-app\nIcon=fake-app\n",
        )
        .unwrap();
        std::fs::write(
            d.join("data/applications/thunderbird.desktop"),
            "[Desktop Entry]\nType=Application\nName=Thunderbird Mail\nExec=thunderbird\nIcon=thunderbird\n",
        )
        .unwrap();
        if with_services {
            let three_days = (SystemTime::now() - Duration::from_secs(3 * 86_400))
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_micros()
                .to_string();
            std::fs::write(
                d.join("unitfiles"),
                "pipewire.service - enabled -\nsankasi-sync.service - enabled -\nsankasi-old.service - disabled -\n",
            )
            .unwrap();
            std::fs::write(
                d.join("unitstates"),
                "pipewire.service loaded active running PipeWire Media System\nsankasi-sync.service loaded inactive dead Sankasi Sync\n",
            )
            .unwrap();
            // Description, ExecMainStartTimestampUSec, ActiveEnterTimestampUSec, FragmentPath
            std::fs::write(
                d.join("show-pipewire.service"),
                "PipeWire Media System\n0\n0\n/usr/lib/systemd/user/pipewire.service\n",
            )
            .unwrap();
            std::fs::write(
                d.join("show-sankasi-sync.service"),
                format!("Sankasi Sync\n{three_days}\n0\n/usr/lib/systemd/user/sankasi-sync.service\n"),
            )
            .unwrap();
            std::fs::write(
                d.join("show-sankasi-old.service"),
                "Sankasi Old\n0\n0\n/usr/lib/systemd/user/sankasi-old.service\n",
            )
            .unwrap();
            let sc = script(
                d,
                "systemctl",
                &format!(
                    r#"#!/bin/sh
D={d}
[ "$1" = "--user" ] && shift
case "$1" in
  list-unit-files) cat $D/unitfiles;;
  list-units) cat $D/unitstates;;
  show) cat $D/show-$2;;
  enable) echo "enable $3" >> $D/log;;
  disable) echo "disable $3" >> $D/log;;
esac
"#,
                    d = d.display()
                ),
            );
            crate::tenv::set_var("SANKASI_TEST_SERVICE_SYSTEMCTL", sc);
            std::fs::write(d.join("log"), "").unwrap();
        } else {
            // a systemctl that refuses everything: a machine whose user manager cannot be read
            let sc = script(d, "systemctl", "#!/bin/sh\nexit 1\n");
            crate::tenv::set_var("SANKASI_TEST_SERVICE_SYSTEMCTL", sc);
        }
        crate::login_items::invalidate();
        Fixture { dir }
    }

    /// A machine with no autostart entries at all (the + button's list is still the machine's own).
    fn clear_autostart(&self) {
        for d in ["config/autostart", "etc/autostart"] {
            for e in std::fs::read_dir(self.path().join(d)).unwrap() {
                std::fs::remove_file(e.unwrap().path()).unwrap();
            }
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.path().join("log")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for k in [
            "SANKASI_TEST_SERVICE_SYSTEMCTL",
            "SANKASI_TEST_PROC_DIR",
            "XDG_CONFIG_HOME",
            "XDG_CONFIG_DIRS",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
        ] {
            crate::tenv::remove_var(k);
        }
        crate::login_items::invalidate();
    }
}

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

/// Draw the page where the app draws it and return the texts and text boxes of that frame.
fn draw_page() -> (Vec<String>, Vec<(String, i32, i32, i32, i32)>) {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut buf = sankasi_toolkit::render::Renderer::new(1280, 2400);
    buf.clear(theme.bg);
    hits::clear();
    super::clear_texts();
    super::TEXT_BOXES.with(|l| l.borrow_mut().clear());
    super::draw_login_items_extensions(&mut buf, &theme, &mut font, 272, 16, W);
    let texts = super::drawn_texts();
    let boxes = super::TEXT_BOXES.with(|l| l.borrow().clone());
    (texts, boxes)
}

#[test]
fn bl9909_the_page_draws_the_capture_sections_over_the_machines_own_rows() {
    let f = Fixture::new(true);
    let (texts, boxes) = draw_page();
    let has = |s: &str| texts.iter().any(|t| t == s);
    // the capture's two sections and their explanations, word for word
    assert!(has("Item") && has("Kind"), "the table's column heads: {texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("These items will open automatically when you log in")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("These apps can automatically run in the background")),
        "{texts:?}"
    );
    // the machine's rows: the system entry, the person's command and the agent in the table …
    assert!(has("Thunderbird Mail") && has("My Sync") && has("Session Indicator"), "{texts:?}");
    assert!(has("Application") && has("Command") && has("Agent"), "the Kind column: {texts:?}");
    // … and the agent again in the background list, running (its pid is alive) beside a unit that ran 3 days ago
    assert!(has("Running in background"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t.starts_with("Last ran in background 3 days ago")),
        "{texts:?}"
    );
    // the invented Extensions copy of the old stub is gone: the capture has no reference for it
    let src = include_str!("mod.rs");
    let body = &src[src.find("fn draw_login_items_extensions").unwrap()..];
    assert!(!body.contains("Finder and Share extensions"), "the page still invents an Extensions section");
    assert!(!body.contains("No third-party extensions installed"));
    // nothing overprints: no two texts of one line share horizontal space
    let mut by_line: std::collections::BTreeMap<i32, Vec<&(String, i32, i32, i32, i32)>> = Default::default();
    for b in &boxes {
        by_line.entry(b.2).or_default().push(b);
    }
    for (_, mut group) in by_line {
        group.sort_by_key(|b| b.1);
        for w in group.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            assert!(
                a.1 + a.3 <= b.1,
                "texts overprint on y={}: {}..{} over {}",
                a.2,
                a.0,
                a.1 + a.3,
                b.0
            );
        }
    }
    // the controls the capture has: the row selection, the +/− bar, the background switches and reveal buttons
    let a = acts();
    assert!(a.contains(&Act::LoginItemSelect("thunderbird".into())), "{a:?}");
    assert!(a.iter().any(|x| matches!(x, Act::LoginItemAdd)), "{a:?}");
    assert!(a.iter().any(|x| matches!(x, Act::LoginItemRemove)), "{a:?}");
    assert!(
        a.contains(&Act::LoginBgUnitToggle("pipewire.service".into())),
        "{a:?}"
    );
    assert!(a.contains(&Act::LoginBgAgentToggle("indicator".into())), "{a:?}");
    assert!(
        a.iter().any(|x| matches!(x, Act::LoginBgReveal(p) if p.ends_with("sankasi-sync.service")),),
        "{a:?}"
    );
    // the reveal button sits left of the switch of its row, inside the card
    let reveal = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::LoginBgReveal(_)))
        .expect("a reveal button");
    let toggle = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::LoginBgUnitToggle(_)))
        .expect("a switch");
    assert!(
        reveal.x + reveal.w <= toggle.x,
        "the reveal button {reveal:?} covers the switch {toggle:?}"
    );
    let _ = f;
}

#[test]
fn bl9909_the_inventory_is_the_machines_own_and_not_a_captured_one() {
    let f = Fixture::new(true);
    let rows = crate::login_items::rows();
    let open: Vec<_> = rows
        .open_at_login
        .iter()
        .map(|i| (i.id.as_str(), i.kind, i.icon.as_str(), i.enabled, i.user_created))
        .collect();
    assert!(
        open.contains(&("thunderbird", crate::login_items::Kind::Application, "thunderbird", true, false)),
        "{open:?}"
    );
    assert!(
        open.contains(&("sankasi-custom-1", crate::login_items::Kind::Command, "", true, true)),
        "{open:?}"
    );
    assert!(
        open.contains(&("indicator", crate::login_items::Kind::Agent, "video-display", true, true)),
        "{open:?}"
    );
    assert!(rows.services_read, "the fake systemctl was read");
    let by_name: Vec<_> = rows.background.iter().map(|r| r.name.as_str()).collect();
    assert!(by_name.contains(&"PipeWire Media System"), "{by_name:?}");
    assert!(by_name.contains(&"Sankasi Sync"), "{by_name:?}");
    assert!(by_name.contains(&"Session Indicator"), "{by_name:?}");
    // a disabled unit with nothing running is not a background app
    assert!(!by_name.contains(&"Sankasi Old"), "{by_name:?}");
    for r in &rows.background {
        match &r.switch {
            crate::login_items::Switch::Unit(u) => assert!(u.ends_with(".service"), "{r:?}"),
            crate::login_items::Switch::Autostart(id) => assert_eq!(id, "indicator"),
        }
    }
    let pipewire = rows
        .background
        .iter()
        .find(|r| r.name == "PipeWire Media System")
        .unwrap();
    assert_eq!(pipewire.state, crate::login_items::State::Running);
    let sync = rows
        .background
        .iter()
        .find(|r| r.name == "Sankasi Sync")
        .unwrap();
    assert!(
        matches!(sync.state, crate::login_items::State::LastRun(_)),
        "{sync:?}"
    );
    let agent = rows
        .background
        .iter()
        .find(|r| r.name == "Session Indicator")
        .unwrap();
    assert_eq!(agent.state, crate::login_items::State::Running, "its pid is in the fake /proc");
    assert!(agent.fragment.as_deref().unwrap().ends_with("indicator.desktop"));
    // the gather is cached: a change on disk is not seen until the page invalidates it
    std::fs::write(f.path().join("config/autostart/indicator.desktop"), "").unwrap();
    assert_eq!(crate::login_items::rows().open_at_login.len(), 3, "the cache still holds the old gather");
    crate::login_items::invalidate();
    assert_eq!(crate::login_items::rows().open_at_login.len(), 2, "after invalidate the machine is re-read");
}

#[test]
fn bl9909_the_switches_and_the_minus_bar_act_on_the_machine() {
    let f = Fixture::new(true);
    let mut state: SettingsState = open("Login Items & Extensions");
    redraw(&state);
    // select a row, then the − bar: the person's own entry goes, the system entry is refused in words
    assert!(click(&mut state, &Act::LoginItemSelect("sankasi-custom-1".into())));
    assert!(click(&mut state, &Act::LoginItemRemove));
    assert!(
        !f.path().join("config/autostart/sankasi-custom-1.desktop").exists(),
        "the entry the person made is removed"
    );
    // the − bar refuses a system entry in words (select one first: a successful removal clears the selection)
    crate::login_items::select(Some("thunderbird"));
    let err = hits::perform(&Act::LoginItemRemove).unwrap_err();
    assert!(err.contains("system entry"), "{err}");
    assert!(f.path().join("etc/autostart/thunderbird.desktop").exists());
    // the + button opens the installed-apps list; picking an app writes its autostart entry
    assert!(click(&mut state, &Act::LoginItemAdd));
    assert!(crate::login_items::picker_open());
    redraw(&state);
    let app = acts()
        .into_iter()
        .find_map(|a| match a {
            Act::LoginItemAddApp(file) => Some(file),
            _ => None,
        })
        .expect("the installed-apps list is drawn");
    assert_eq!(app, "fake-app.desktop");
    assert!(click(&mut state, &Act::LoginItemAddApp(app)));
    assert!(f.path().join("config/autostart/fake-app.desktop").exists());
    assert!(
        crate::login_items::rows()
            .open_at_login
            .iter()
            .any(|i| i.id == "fake-app"),
        "the added entry is an Open at Login item"
    );
    // a background row's switch writes the machine: the unit through systemctl, the agent through its entry
    redraw(&state);
    assert!(click(&mut state, &Act::LoginBgUnitToggle("sankasi-sync.service".into())));
    assert!(f.log().contains("disable sankasi-sync.service"), "{}", f.log());
    assert!(click(&mut state, &Act::LoginBgAgentToggle("indicator".into())));
    let hidden = std::fs::read_to_string(f.path().join("config/autostart/indicator.desktop")).unwrap();
    assert!(hidden.contains("Hidden=true"), "{hidden}");
    let _ = f;
}

#[test]
fn bl9909_a_machine_with_neither_says_so_instead_of_showing_stand_ins() {
    let f = Fixture::new(false);
    f.clear_autostart();
    crate::login_items::invalidate();
    let (texts, _) = draw_page();
    assert!(
        texts.iter().any(|t| t == "No items open at login."),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.starts_with("This machine has no user service manager")),
        "{texts:?}"
    );
    assert!(
        !acts().iter().any(|a| matches!(a, Act::LoginItemSelect(_))),
        "no row is drawn for a machine with no entries"
    );
    // the + button still works: the installed-apps list is the machine's own
    assert!(!crate::login_items::addable_apps().is_empty());
    let _ = f;
}