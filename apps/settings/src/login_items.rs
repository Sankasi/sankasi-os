//! BL9909 (owner/settings-mac-general-login-items-extensions): the Login Items & Extensions page's inventory,
//! read from the machine instead of from a captured one.
//!
//! Per the reference
//! (/srv/sankasi/design-review/mac-settings-1215/mac/general-login-items.png) the page has two sections:
//! **Open at Login** — an Item/Kind table with a bottom +/− bar — and **Background App Activity**, a list of
//! application and service rows with a secondary state line, a green dot while one runs, a right-hand switch and
//! a reveal button. The capture's title is "Login Items"; its Extensions half was never captured (the row says a
//! reference is needed), so nothing is invented for it.
//!
//! Both lists read the running machine:
//! * **Open at Login** is this session's XDG autostart entries — the very files the compositor reads at session
//!   start (`crate::autostart`, BL655/BL1839) — each with the icon and the Kind its own `.desktop` file states.
//!   A system entry can be switched off but not removed; only an entry the person made here can be removed.
//! * **Background App Activity** is the machine's real background services: the systemd **user** services that are
//!   enabled or running (`systemctl --user`, through `crate::service_cli`, so a test never reaches the session's
//!   manager) plus the autostart entries that start an agent instead of a window (`NoDisplay=true`).
//!
//! A machine with neither says so in its own words; it never shows a stand-in row. The page is drawn every frame
//! and the gather runs `systemctl --user` and reads `.desktop` files, so the lists are gathered at most once per
//! [`TTL`] and again after every change (`invalidate`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sankasi_app_discovery::autostart::desktop_key;

/// How long a gathered inventory stays current.
pub const TTL: Duration = Duration::from_secs(5);

/// What an Open at Login entry is, as its own desktop file states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A desktop file the launcher shows: the entry opens the application.
    Application,
    /// `NoDisplay=true`: it starts with the session and has no window of its own.
    Agent,
    /// A command the person typed into this pane (`sankasi-custom-*.desktop`, BL1839).
    Command,
}

impl Kind {
    /// The word the capture's Kind column shows.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Application => "Application",
            Kind::Agent => "Agent",
            Kind::Command => "Command",
        }
    }
}

/// One row of the Open at Login table.
#[derive(Clone, Debug)]
pub struct OpenAtLogin {
    pub id: String,
    pub name: String,
    /// The program `Exec` runs (field codes left in); what the agent check looks for in `/proc`.
    pub exec: String,
    /// The icon name the entry's desktop file asks for ("" when it names none; the row then draws the generic mark).
    pub icon: String,
    pub kind: Kind,
    pub enabled: bool,
    /// The person made this entry in their own autostart folder: only these the − button removes.
    pub user_created: bool,
    /// X-GNOME-Autostart-Delay, 0 to 60 (BL1839); the row shows it when it is not 0.
    pub delay_secs: u32,
    /// The desktop file that decides (the user's copy when there is one) — what the row's file is.
    pub path: PathBuf,
}

/// The Kind a desktop file states. `NoDisplay=true` is the desktop world's "starts with the session, no window of
/// its own"; a file this pane wrote is a command the person typed.
pub fn kind_of(text: &str, file_name: &str) -> Kind {
    if file_name.starts_with("sankasi-custom-") {
        return Kind::Command;
    }
    if desktop_key(text, "NoDisplay")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    {
        Kind::Agent
    } else {
        Kind::Application
    }
}

/// What the right-hand switch of a Background App Activity row turns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Switch {
    /// A systemd user unit: the switch enables or disables it (and starts or stops it now).
    Unit(String),
    /// An XDG autostart agent: the switch writes `Hidden=true` into the entry, as the Startup pane does.
    Autostart(String),
}

/// What a background app is doing, in the capture's three words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The unit is active, or the agent's program is alive now.
    Running,
    /// Not running, and nothing records that it ever ran.
    NotRunning,
    /// It ran before: microseconds since the epoch when it last started.
    LastRun(u64),
}

impl State {
    /// The capture's secondary line. `now` is passed in so a test can pin the age.
    pub fn line(&self, now: SystemTime) -> String {
        match self {
            State::Running => "Running in background".into(),
            State::NotRunning => "Not running in background".into(),
            State::LastRun(us) => {
                let started = UNIX_EPOCH + Duration::from_micros(*us);
                let age = now.duration_since(started).unwrap_or_default();
                format!("Last ran in background {}", ago(age))
            }
        }
    }
}

/// "just now", "4 minutes ago", "3 hours ago", "2 days ago", "6 weeks ago" — the capture's words.
pub fn ago(age: Duration) -> String {
    let s = age.as_secs();
    let plural = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    if s < 60 {
        "just now".into()
    } else if s < 3600 {
        plural(s / 60, "minute")
    } else if s < 86_400 {
        plural(s / 3600, "hour")
    } else if s < 7 * 86_400 {
        plural(s / 86_400, "day")
    } else {
        plural(s / (7 * 86_400), "week")
    }
}

/// One row of the Background App Activity list.
#[derive(Clone, Debug)]
pub struct BackgroundService {
    pub name: String,
    /// The icon name to draw ("" when none is known; the row then draws the generic mark).
    pub icon: String,
    pub state: State,
    /// On when the machine starts this in the background.
    pub enabled: bool,
    pub switch: Switch,
    /// What the reveal button opens: the unit's fragment, or an agent's desktop file. None when there is no file.
    pub fragment: Option<PathBuf>,
}

/// The two lists the page draws, gathered together so one TTL covers both.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    pub open_at_login: Vec<OpenAtLogin>,
    pub background: Vec<BackgroundService>,
    /// False when the machine's user service manager could not be read at all (no systemctl, or no session bus):
    /// the page says so instead of letting an empty list read as the whole truth.
    pub services_read: bool,
}

thread_local! {
    static CACHE: std::cell::RefCell<Option<(Instant, Rows)>> = const { std::cell::RefCell::new(None) };
    /// The Open at Login row the +/− bar acts on.
    static SELECTED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Whether the + button has the installed-apps list open under the table.
    static PICKER: std::cell::RefCell<bool> = const { std::cell::RefCell::new(false) };
}

/// The page's rows, gathered at most once per [`TTL`].
pub fn rows() -> Rows {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let fresh = c
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < TTL);
        if !fresh {
            let gathered = gather();
            *c = Some((Instant::now(), gathered.clone()));
        }
        c.as_ref().expect("just gathered").1.clone()
    })
}

/// Drop the gathered lists: after a change, and at the start of a test.
pub fn invalidate() {
    CACHE.with(|c| *c.borrow_mut() = None);
    SELECTED.with(|s| *s.borrow_mut() = None);
    PICKER.with(|p| *p.borrow_mut() = false);
}

/// The row the +/− bar acts on.
pub fn selected() -> Option<String> {
    SELECTED.with(|s| s.borrow().clone())
}

pub fn select(id: Option<&str>) {
    SELECTED.with(|s| *s.borrow_mut() = id.map(str::to_string));
}

/// Whether the + button has the installed-apps list open.
pub fn picker_open() -> bool {
    PICKER.with(|p| *p.borrow())
}

pub fn toggle_picker() {
    PICKER.with(|p| {
        let open = *p.borrow();
        *p.borrow_mut() = !open;
    });
}

/// The installed applications the + button can add: every one that is not already an Open at Login entry.
pub fn addable_apps() -> Vec<(String, String)> {
    let listed: Vec<String> = crate::autostart::list()
        .into_iter()
        .map(|i| i.id)
        .collect();
    crate::default_apps::scan_user_apps(&crate::default_apps::default_desktop_dirs())
        .into_iter()
        .filter(|a| !listed.contains(&a.filename.trim_end_matches(".desktop").to_string()))
        .map(|a| (a.filename, a.name))
        .collect()
}

fn gather() -> Rows {
    let mut out = Rows::default();
    out.open_at_login = crate::autostart::list()
        .into_iter()
        .map(|item| {
            let text = std::fs::read_to_string(&item.path).unwrap_or_default();
            let file_name = item
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            OpenAtLogin {
                icon: desktop_key(&text, "Icon").unwrap_or_default(),
                kind: kind_of(&text, &file_name),
                id: item.id,
                name: item.name,
                exec: item.exec,
                enabled: item.enabled,
                user_created: item.user_created,
                delay_secs: item.delay_secs,
                path: item.path,
            }
        })
        .collect();
    let (background, read) = gather_services(&out.open_at_login);
    out.background = background;
    out.services_read = read;
    out
}

/// Run `systemctl --user <args>` and return its output, or None when the manager could not be reached.
fn systemctl(args: &[&str]) -> Option<String> {
    let out = crate::service_cli::command("systemctl")
        .args(["--user"])
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `systemctl --user list-unit-files --type=service --no-legend`: (unit, file state).
pub fn parse_unit_files(text: &str) -> Vec<(String, String)> {
    const STATES: [&str; 10] = [
        "enabled",
        "enabled-runtime",
        "disabled",
        "static",
        "generated",
        "masked",
        "linked",
        "linked-runtime",
        "indirect",
        "transient",
    ];
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let unit = f.first()?;
            // UNIT [FILE] STATE [PRESET]: the state is the first known-state word after the unit — the FILE column
            // is a fragment path or "-" and never reads as a state, and a preset must not be taken for it.
            let state = f.iter().skip(1).find(|s| STATES.contains(s))?;
            Some((unit.to_string(), state.to_string()))
        })
        .collect()
}

/// `systemctl --user list-units --type=service --all --no-legend`: (unit, active state).
pub fn parse_unit_states(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            // UNIT LOAD ACTIVE SUB DESCRIPTION
            let (unit, active) = (f.first()?.to_string(), f.get(2)?.to_string());
            Some((unit, active))
        })
        .collect()
}

/// A file state the switch can turn: only these are shown as on; `static`/`generated`/`masked` units are pulled in
/// by other units and cannot be enabled themselves, so they are listed but never switched on.
fn enabled_state(state: &str) -> bool {
    matches!(
        state,
        "enabled" | "enabled-runtime" | "linked" | "linked-runtime" | "indirect" | "transient"
    )
}

fn gather_services(open: &[OpenAtLogin]) -> (Vec<BackgroundService>, bool) {
    let Some(files) =
        systemctl(&["list-unit-files", "--type=service", "--no-legend", "--no-pager"])
    else {
        return (agents(open), false);
    };
    let states: std::collections::HashMap<String, String> = systemctl(&[
        "list-units",
        "--type=service",
        "--all",
        "--no-legend",
        "--no-pager",
    ])
    .map(|t| parse_unit_states(&t).into_iter().collect())
    .unwrap_or_default();
    // an installed application whose desktop id matches the unit's name gives the row its real icon
    let icons: std::collections::HashMap<String, String> = sankasi_app_discovery::all_apps()
        .into_iter()
        .map(|a| (a.app_id, a.icon))
        .collect();
    let now = SystemTime::now();
    let mut rows = Vec::new();
    for (unit, file_state) in parse_unit_files(&files) {
        let active = states.get(&unit).map(String::as_str).unwrap_or_default();
        let enabled = enabled_state(&file_state);
        if !enabled && active.is_empty() {
            continue;
        }
        let stem = unit.trim_end_matches(".service").to_string();
        let props = systemctl(&[
            "show",
            &unit,
            "-p",
            "Description",
            "-p",
            "ExecMainStartTimestampUSec",
            "-p",
            "ActiveEnterTimestampUSec",
            "-p",
            "FragmentPath",
            "--value",
        ])
        .map(|t| {
            let mut v = t.lines();
            (
                v.next().unwrap_or_default().trim().to_string(),
                v.next().unwrap_or_default().trim().to_string(),
                v.next().unwrap_or_default().trim().to_string(),
                v.next().unwrap_or_default().trim().to_string(),
            )
        });
        let (description, exec_us, active_us, fragment) =
            props.unwrap_or((String::new(), String::new(), String::new(), String::new()));
        let state = if active == "active" || active == "activating" {
            State::Running
        } else {
            let started = [parse_usec(&exec_us), parse_usec(&active_us)]
                .into_iter()
                .flatten()
                .max()
                .unwrap_or(0);
            if started > 0 && now.duration_since(UNIX_EPOCH).is_ok() {
                State::LastRun(started)
            } else {
                State::NotRunning
            }
        };
        let name = if description.is_empty() {
            humanise(&stem)
        } else {
            description
        };
        rows.push(BackgroundService {
            name,
            icon: icons.get(&stem).cloned().unwrap_or_default(),
            state,
            enabled,
            switch: Switch::Unit(unit.clone()),
            fragment: if fragment.is_empty() {
                None
            } else {
                Some(PathBuf::from(fragment))
            },
        });
    }
    rows.extend(agents(open));
    // a unit that is running is the machine's truth even when the file list could not say so
    rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (rows, true)
}

/// The autostart entries that start an agent instead of a window: they run in the background while the session
/// lives, so they belong in the Background App Activity list with their own switch.
fn agents(open: &[OpenAtLogin]) -> Vec<BackgroundService> {
    open.iter()
        .filter(|i| i.kind == Kind::Agent)
        .map(|i| BackgroundService {
            name: i.name.clone(),
            icon: i.icon.clone(),
            state: if program_running(&i.exec, &proc_dir()) {
                State::Running
            } else {
                State::NotRunning
            },
            enabled: i.enabled,
            switch: Switch::Autostart(i.id.clone()),
            fragment: Some(i.path.clone()),
        })
        .collect()
}

fn parse_usec(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// `/proc` — overridable in tests through `SANKASI_TEST_PROC_DIR`.
fn proc_dir() -> PathBuf {
    crate::tenv::var("SANKASI_TEST_PROC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/proc"))
}

/// The first program an `Exec` line runs, with the desktop field codes (`%u`, `%i`, …) and the arguments off it.
pub fn exec_program(exec: &str) -> &str {
    let first = exec.split_whitespace().next().unwrap_or_default();
    match first.find('%') {
        Some(cut) if cut > 0 => &first[..cut],
        _ => first,
    }
}

/// Whether a process whose command line starts with this program is alive now.
pub fn program_running(exec: &str, proc: &Path) -> bool {
    let program = exec_program(exec);
    if program.is_empty() {
        return false;
    }
    let want = Path::new(program);
    let Ok(rd) = std::fs::read_dir(proc) else {
        return false;
    };
    for e in rd.flatten() {
        let name = e.file_name();
        let is_pid = name.to_string_lossy().chars().all(|c| c.is_ascii_digit()) && !name.is_empty();
        if !is_pid {
            continue;
        }
        let Ok(cmd) = std::fs::read_to_string(e.path().join("cmdline")) else {
            continue;
        };
        let argv0 = cmd.split('\0').next().unwrap_or_default();
        if argv0.is_empty() {
            continue;
        }
        let cand = Path::new(argv0);
        if cand == want
            || cand.file_name().and_then(|s| s.to_str()) == want.file_name().and_then(|s| s.to_str())
        {
            return true;
        }
    }
    false
}

/// A unit name's words for a row that has no Description of its own.
pub fn humanise(stem: &str) -> String {
    stem.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The right-hand switch of a systemd user unit: enable and start it, or disable and stop it.
pub fn set_unit_enabled(unit: &str, on: bool) -> Result<String, String> {
    let verb = if on { "enable" } else { "disable" };
    match systemctl(&[verb, "--now", unit]) {
        Some(_) => {
            invalidate();
            Ok(format!("{unit} {verb}d"))
        }
        None => Err(format!("systemctl {verb} {unit} failed")),
    }
}

/// The right-hand switch of an autostart agent: the entry's own `Hidden` key, as the Startup pane writes it.
pub fn set_agent_enabled(id: &str, on: bool) -> Result<String, String> {
    crate::autostart::set_enabled(id, on)
        .map(|_| {
            invalidate();
            format!("autostart {id} {on}")
        })
        .map_err(|e| e.to_string())
}

/// Open a row's file (a unit's fragment, an agent's desktop file) with the desktop's own handler.
pub fn reveal(path: &Path) -> Result<String, String> {
    crate::external_open::xdg_open(path)
        .map(|_| format!("opened {}", path.display()))
        .map_err(|e| format!("Could not open {}: {e}", path.display()))
}

#[cfg(test)]
mod bl9909_unit_tests {
    use super::*;

    #[test]
    fn bl9909_kind_comes_from_the_entries_own_desktop_file() {
        let app = "[Desktop Entry]\nType=Application\nName=Files\nExec=sankasi-files\n";
        assert_eq!(kind_of(app, "sankasi-files.desktop"), Kind::Application);
        let agent = "[Desktop Entry]\nType=Application\nName=Indicator\nExec=indicator\nNoDisplay=true\n";
        assert_eq!(kind_of(agent, "indicator.desktop"), Kind::Agent);
        assert_eq!(
            kind_of("[Desktop Entry]\nNoDisplay=TRUE\n", "x.desktop"),
            Kind::Agent
        );
        assert_eq!(kind_of(app, "sankasi-custom-1.desktop"), Kind::Command);
        assert_eq!(
            (Kind::Application.label(), Kind::Agent.label(), Kind::Command.label()),
            ("Application", "Agent", "Command")
        );
    }

    #[test]
    fn bl9909_systemctl_tables_parse_to_units_and_states() {
        // the columns a real `systemctl list-unit-files` prints: a blank or path FILE, the state, a preset
        let files = "pipewire.service - enabled -\nnot-configured.service disabled enabled\nsankasi-x.service static static\nweird line\n";
        assert_eq!(
            parse_unit_files(files),
            vec![
                ("pipewire.service".to_string(), "enabled".to_string()),
                ("not-configured.service".to_string(), "disabled".to_string()),
                ("sankasi-x.service".to_string(), "static".to_string()),
            ]
        );
        let units = "pipewire.service loaded active running PipeWire\nother.service loaded inactive dead Other\n";
        assert_eq!(
            parse_unit_states(units),
            vec![
                ("pipewire.service".to_string(), "active".to_string()),
                ("other.service".to_string(), "inactive".to_string()),
            ]
        );
        assert!(enabled_state("enabled") && !enabled_state("static") && !enabled_state("masked"));
    }

    #[test]
    fn bl9909_state_lines_are_the_captures_words() {
        let now_s = 1_800_000_000u64;
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(now_s);
        assert_eq!(State::Running.line(now), "Running in background");
        assert_eq!(State::NotRunning.line(now), "Not running in background");
        let day_us = 86_400u64 * 1_000_000;
        assert_eq!(
            State::LastRun(now_s * 1_000_000 - 3 * day_us).line(now),
            "Last ran in background 3 days ago"
        );
        assert_eq!(ago(Duration::from_secs(5)), "just now");
        assert_eq!(ago(Duration::from_secs(61)), "1 minute ago");
        assert_eq!(ago(Duration::from_secs(3 * 3600)), "3 hours ago");
        assert_eq!(ago(Duration::from_secs(42 * 86_400)), "6 weeks ago");
    }

    #[test]
    fn bl9909_exec_program_drops_arguments_and_field_codes() {
        assert_eq!(exec_program("/usr/bin/indicator --quiet %U"), "/usr/bin/indicator");
        assert_eq!(exec_program("sync-tool"), "sync-tool");
        assert_eq!(exec_program(""), "");
    }

    #[test]
    fn bl9909_agent_running_check_reads_a_proc_tree() {
        let root = std::env::temp_dir().join(format!("bl9909-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("4242")).unwrap();
        std::fs::write(root.join("4242/cmdline"), "/usr/bin/indicator\0--quiet\0").unwrap();
        std::fs::create_dir_all(root.join("self")).unwrap();
        std::fs::write(root.join("self/cmdline"), "not-a-pid\0").unwrap();
        assert!(program_running("indicator --quiet", &root));
        assert!(program_running("/usr/bin/indicator", &root));
        assert!(!program_running("sync-tool", &root));
        assert!(!program_running("", &root));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bl9909_unit_names_are_humanised_for_a_row_without_a_description() {
        assert_eq!(humanise("sankasi-index"), "Sankasi Index");
        assert_eq!(humanise("tracker-miner-fs"), "Tracker Miner Fs");
    }
}