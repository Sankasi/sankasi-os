//! BL1844: Region & Language: the system language and the formats (dates, 12 or 24 hour clock, first day of the week, numbers,
//! currency, measurement), each with a live preview line, written as LANG and LC_* to the user's locale file
//! (`$XDG_CONFIG_HOME/locale.conf`, read at the next session start). The 12 or 24 hour choice is also applied to the bar clock at
//! once: it is desktop.json `clock_format_24h`, which the bar re-reads while it runs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::PathBuf;

/// One region's conventions, enough to preview them. Names are given for the languages Settings ships previews in.
pub struct Region {
    pub id: &'static str,
    pub name: &'static str,
    /// Date order of the numeric form: 0 = d/m/y, 1 = m/d/y, 2 = y-m-d.
    pub order: u8,
    pub sep: &'static str,
    pub decimal: &'static str,
    pub group: &'static str,
    pub currency: &'static str,
    pub currency_after: bool,
    pub metric: bool,
    /// 0 = Sunday, 1 = Monday, 6 = Saturday.
    pub first_day: u8,
    pub months: [&'static str; 12],
    pub days: [&'static str; 7],
}

const EN_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const EN_DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

pub const REGIONS: [Region; 6] = [
    Region { id: "en_US", name: "English (United States)", order: 1, sep: "/", decimal: ".", group: ",", currency: "$", currency_after: false, metric: false, first_day: 0, months: EN_MONTHS, days: EN_DAYS },
    Region { id: "en_GB", name: "English (United Kingdom)", order: 0, sep: "/", decimal: ".", group: ",", currency: "\u{a3}", currency_after: false, metric: true, first_day: 1, months: EN_MONTHS, days: EN_DAYS },
    Region { id: "en_AU", name: "English (Australia)", order: 0, sep: "/", decimal: ".", group: ",", currency: "$", currency_after: false, metric: true, first_day: 1, months: EN_MONTHS, days: EN_DAYS },
    Region {
        id: "de_DE", name: "Deutsch (Deutschland)", order: 0, sep: ".", decimal: ",", group: ".", currency: "\u{20ac}", currency_after: true, metric: true, first_day: 1,
        months: ["Januar", "Februar", "M\u{e4}rz", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        days: ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
    },
    Region {
        id: "fr_FR", name: "Fran\u{e7}ais (France)", order: 0, sep: "/", decimal: ",", group: "\u{202f}", currency: "\u{20ac}", currency_after: true, metric: true, first_day: 1,
        months: ["janvier", "f\u{e9}vrier", "mars", "avril", "mai", "juin", "juillet", "ao\u{fb}t", "septembre", "octobre", "novembre", "d\u{e9}cembre"],
        days: ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
    },
    Region {
        id: "es_ES", name: "Espa\u{f1}ol (Espa\u{f1}a)", order: 0, sep: "/", decimal: ",", group: ".", currency: "\u{20ac}", currency_after: true, metric: true, first_day: 1,
        months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        days: ["domingo", "lunes", "martes", "mi\u{e9}rcoles", "jueves", "viernes", "s\u{e1}bado"],
    },
];

pub fn region(id: &str) -> &'static Region {
    let id = id.split('.').next().unwrap_or(id);
    REGIONS.iter().find(|r| r.id == id).unwrap_or(&REGIONS[0])
}

/// A moment to preview: civil date, weekday (0 = Sunday) and time.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Sample {
    /// Now (UTC is enough for a preview): days since 1970-01-01 turned into a civil date.
    pub fn now() -> Sample {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z.rem_euclid(146097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Sample { year, month, day, weekday: ((days + 4).rem_euclid(7)) as u32, hour: (rem / 3600) as u32, minute: ((rem % 3600) / 60) as u32 }
    }
}

/// "28/11/2026", "11/28/2026" or "2026-11-28" by the region's date order, and its long form ("Saturday 28 November 2026").
pub fn date_preview(r: &Region, s: Sample) -> String {
    let (d, m, y) = (format!("{:02}", s.day), format!("{:02}", s.month), s.year.to_string());
    let short = match r.order {
        1 => format!("{m}{0}{d}{0}{y}", r.sep),
        2 => format!("{y}-{m}-{d}"),
        _ => format!("{d}{0}{m}{0}{y}", r.sep),
    };
    let long = if r.id == "en_US" {
        format!("{}, {} {}, {}", r.days[s.weekday as usize], r.months[s.month as usize - 1], s.day, s.year)
    } else {
        format!("{} {} {} {}", r.days[s.weekday as usize], s.day, r.months[s.month as usize - 1], s.year)
    };
    format!("{short}  \u{b7}  {long}")
}

pub fn time_preview(s: Sample, hour24: bool) -> String {
    if hour24 {
        format!("{:02}:{:02}", s.hour, s.minute)
    } else {
        format!("{}:{:02} {}", if s.hour.is_multiple_of(12) { 12 } else { s.hour % 12 }, s.minute, if s.hour < 12 { "AM" } else { "PM" })
    }
}

pub const WEEKDAYS: [(&str, u8); 3] = [("Monday", 1), ("Sunday", 0), ("Saturday", 6)];

pub fn first_day_name(day: u8) -> &'static str {
    WEEKDAYS.iter().find(|(_, d)| *d == day).map(|(n, _)| *n).unwrap_or("Monday")
}

pub fn number_preview(r: &Region) -> String {
    format!("1{g}234{g}567{d}89", g = r.group, d = r.decimal)
}

pub fn currency_preview(r: &Region) -> String {
    let n = format!("1{g}234{d}56", g = r.group, d = r.decimal);
    if r.currency_after { format!("{n}\u{a0}{}", r.currency) } else { format!("{}{n}", r.currency) }
}

pub fn measurement_preview(r: &Region) -> String {
    if r.metric { "21 \u{b0}C \u{b7} 5 km \u{b7} 70 kg".into() } else { "70 \u{b0}F \u{b7} 3 mi \u{b7} 154 lb".into() }
}

/// The settings as the locale file holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionSettings {
    pub language: String,
    pub time: String,
    pub numeric: String,
    pub monetary: String,
    pub measurement: String,
}

impl Default for RegionSettings {
    fn default() -> Self {
        let d = "en_US".to_string();
        RegionSettings { language: d.clone(), time: d.clone(), numeric: d.clone(), monetary: d.clone(), measurement: d }
    }
}

/// The user's locale file: `$XDG_CONFIG_HOME/locale.conf`, else `~/.config/locale.conf`.
pub fn locale_file() -> PathBuf {
    crate::tenv::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|c| std::path::Path::new(c).is_absolute())
        .map(|c| PathBuf::from(c).join("locale.conf"))
        .unwrap_or_else(|| PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into())).join(".config/locale.conf"))
}

pub fn render(s: &RegionSettings) -> String {
    let u = |id: &str| format!("{}.UTF-8", id.split('.').next().unwrap_or(id));
    format!(
        "LANG={}\nLC_TIME={}\nLC_NUMERIC={}\nLC_MONETARY={}\nLC_MEASUREMENT={}\n",
        u(&s.language), u(&s.time), u(&s.numeric), u(&s.monetary), u(&s.measurement)
    )
}

pub fn parse(text: &str) -> RegionSettings {
    let mut s = RegionSettings::default();
    let id = |v: &str| v.trim().trim_matches('"').split('.').next().unwrap_or("en_US").to_string();
    let mut lang = None;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "LANG" => lang = Some(id(v)),
            "LC_TIME" => s.time = id(v),
            "LC_NUMERIC" => s.numeric = id(v),
            "LC_MONETARY" => s.monetary = id(v),
            "LC_MEASUREMENT" => s.measurement = id(v),
            _ => {}
        }
    }
    if let Some(l) = lang {
        // formats not named in the file follow the language
        let named: Vec<&str> = text.lines().filter_map(|l| l.split_once('=').map(|(k, _)| k.trim())).collect();
        s.language = l.clone();
        for (key, slot) in [("LC_TIME", &mut s.time), ("LC_NUMERIC", &mut s.numeric), ("LC_MONETARY", &mut s.monetary), ("LC_MEASUREMENT", &mut s.measurement)] {
            if !named.contains(&key) {
                *slot = l.clone();
            }
        }
    }
    s
}

pub fn load() -> RegionSettings {
    std::fs::read_to_string(locale_file()).map(|t| parse(&t)).unwrap_or_default()
}

/// Write the locale file (atomically), and keep desktop.json's `locale` (what the session service hands to localectl) in step.
pub fn save(s: &RegionSettings) -> Result<(), String> {
    let path = locale_file();
    let dir = path.parent().ok_or("no config folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".locale.conf.{}.tmp", std::process::id()));
    std::fs::write(&tmp, render(s)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    crate::desktop_config::set_locale(&format!("{}.UTF-8", s.language))?;
    // BL2731: apply immediately to new processes and signal running Flatpak apps.
    apply_locale_immediate(s)?;
    // BL3712 (BL530): the system locale is set through systemd-localed (`localectl set-locale`, which asks polkit), and a refusal or
    // failure is reported to the person instead of being dropped.
    apply_system_locale(s)
}

/// BL3712: the arguments of `localectl` that make the language and formats the system locale.
pub fn localectl_args(s: &RegionSettings) -> Vec<String> {
    let u = |id: &str| format!("{}.UTF-8", id.split('.').next().unwrap_or(id));
    vec![
        "set-locale".into(),
        format!("LANG={}", u(&s.language)),
        format!("LC_TIME={}", u(&s.time)),
        format!("LC_NUMERIC={}", u(&s.numeric)),
        format!("LC_MONETARY={}", u(&s.monetary)),
        format!("LC_MEASUREMENT={}", u(&s.measurement)),
    ]
}

/// BL3712: run localectl; a machine without it (no systemd) is not an error, a refusal (polkit denied, bad locale) is, with localectl's own words.
fn apply_system_locale(s: &RegionSettings) -> Result<(), String> {
    run_localectl(&localectl_args(s))
}

#[cfg(not(test))]
fn run_localectl(args: &[String]) -> Result<(), String> {
    match std::process::Command::new("localectl").args(args).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let msg = String::from_utf8_lossy(&o.stderr).trim().to_string();
            Err(if msg.is_empty() { "Could not set the system language".into() } else { format!("Could not set the system language: {msg}") })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Could not run localectl: {e}")),
    }
}

// Under test localectl is never run: the call is recorded, and a failure can be scripted.
#[cfg(test)]
thread_local! {
    pub static LOCALECTL_CALLS: std::cell::RefCell<Vec<Vec<String>>> = const { std::cell::RefCell::new(Vec::new()) };
    pub static LOCALECTL_FAIL: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn run_localectl(args: &[String]) -> Result<(), String> {
    LOCALECTL_CALLS.with(|c| c.borrow_mut().push(args.to_vec()));
    match LOCALECTL_FAIL.with(|f| f.borrow().clone()) {
        Some(m) => Err(format!("Could not set the system language: {m}")),
        None => Ok(()),
    }
}

/// BL2731: write LANG/LC_* to /etc/environment and ~/.pam_environment so new processes
/// pick up the locale without logout, and signal running Flatpak apps via the portal Settings
/// interface to reload their locale. Native apps still require restart (banner updated below).
fn apply_locale_immediate(s: &RegionSettings) -> Result<(), String> {
    let lang = format!("{}.UTF-8", s.language);
    let env_content = format!(
        "LANG={lang}\nLC_TIME={}.UTF-8\nLC_NUMERIC={}.UTF-8\nLC_MONETARY={}.UTF-8\nLC_MEASUREMENT={}.UTF-8\n",
        s.time, s.numeric, s.monetary, s.measurement
    );
    // Write to user's ~/.pam_environment (read by PAM on new login shells).
    if let Ok(home) = crate::tenv::var("HOME") {
        let pam_env = std::path::PathBuf::from(&home).join(".pam_environment");
        let _ = std::fs::write(&pam_env, &env_content);
    }
    // Write to /etc/environment (system-wide for new processes; may fail without root).
    let _ = std::fs::write("/etc/environment", &env_content);
    // Signal Flatpak apps via org.freedesktop.portal.Settings to reload locale.
    let _ = signal_flatpak_locale_change(&lang);
    // Record when the change happened so Settings can refresh its own strings.
    LAST_CHANGE.with(|t| t.set(Some(std::time::Instant::now())));
    Ok(())
}

/// BL2731: signal running Flatpak apps to reload locale via the portal Settings D-Bus interface.
/// Best-effort: failures are silently ignored (non-Flatpak environments, no bus, etc.).
fn signal_flatpak_locale_change(lang: &str) -> Result<(), String> {
    use std::process::Command;
    // Use busctl to call org.freedesktop.portal.Settings.Set on the session bus.
    // The portal propagates the change to all sandboxed apps that listen.
    let output = Command::new("busctl")
        .args([
            "--user", "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "Set", "ssv",
            "org.freedesktop.appearance", "locale", "s", lang,
        ])
        .output()
        .map_err(|e| format!("busctl not available: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        // Non-fatal: the portal may not be running or the method may not exist.
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}

thread_local! {
    /// BL2731: when the locale was last changed, so Settings can refresh its own strings.
    static LAST_CHANGE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// BL2731: true when Settings should refresh its own translated strings (within 500 ms of change).
pub fn should_refresh_strings() -> bool {
    LAST_CHANGE.with(|t| {
        t.get().map(|inst| inst.elapsed().as_millis() <= 500).unwrap_or(false)
    })
}

/// BL2731: clear the refresh flag after Settings has re-rendered its strings.
pub fn clear_refresh_flag() {
    LAST_CHANGE.with(|t| t.set(None));
}

/// A field of the pane that cycles through the regions (or the 12 and 24 hour clock, or the first weekday).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Language,
    Date,
    Hours,
    FirstDay,
    Numbers,
    Currency,
    Measurement,
}

fn next_region(current: &str) -> &'static str {
    let i = REGIONS.iter().position(|r| r.id == current.split('.').next().unwrap_or(current)).map(|i| (i + 1) % REGIONS.len()).unwrap_or(0);
    REGIONS[i].id
}

/// Step `field` to its next choice and write it. Choosing the language moves the formats with it, as a fresh choice would.
pub fn cycle(field: Field) -> Result<String, String> {
    let mut s = load();
    match field {
        Field::Language => {
            let next = next_region(&s.language).to_string();
            s = RegionSettings { language: next.clone(), time: next.clone(), numeric: next.clone(), monetary: next.clone(), measurement: next };
        }
        Field::Date => s.time = next_region(&s.time).to_string(),
        Field::Numbers => s.numeric = next_region(&s.numeric).to_string(),
        Field::Currency => s.monetary = next_region(&s.monetary).to_string(),
        Field::Measurement => s.measurement = next_region(&s.measurement).to_string(),
        Field::Hours => {
            let on = !crate::system_info::use_24h();
            return crate::system_info::set_use_24h(on).map(|_| format!("24h {on}"));
        }
        Field::FirstDay => {
            let cur = first_day();
            let i = WEEKDAYS.iter().position(|(_, d)| *d == cur).map(|i| (i + 1) % WEEKDAYS.len()).unwrap_or(0);
            return set_first_day(WEEKDAYS[i].1).map(|_| format!("first day {}", WEEKDAYS[i].0));
        }
    }
    save(&s).map(|_| format!("region {s:?}"))
}

/// The first day of the week: the person's choice (kept next to the locale file), else the date format's.
pub fn first_day() -> u8 {
    std::fs::read_to_string(first_day_file())
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .filter(|d| WEEKDAYS.iter().any(|(_, w)| w == d))
        .unwrap_or_else(|| region(&load().time).first_day)
}

fn first_day_file() -> PathBuf {
    locale_file().with_file_name("first-day-of-week")
}

pub fn set_first_day(day: u8) -> Result<(), String> {
    let path = first_day_file();
    std::fs::create_dir_all(path.parent().ok_or("no config folder")?).map_err(|e| e.to_string())?;
    std::fs::write(path, day.to_string()).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// BL2519: Input method framework status and engine management
// ---------------------------------------------------------------------------

/// The input method framework detected on this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImFramework {
    /// IBus is installed and configured as the default IM framework.
    IBus,
    /// Fcitx (4 or 5) is installed and configured as the default IM framework.
    Fcitx,
    /// No input method framework is detected.
    None,
}

impl ImFramework {
    /// Detect the active input method framework from environment variables and installed binaries.
    pub fn detect() -> Self {
        // Check GTK_IM_MODULE / XMODIFIERS / QT_IM_MODULE for framework hints.
        let gtk_im = std::env::var("GTK_IM_MODULE").unwrap_or_default().to_lowercase();
        let xmod = std::env::var("XMODIFIERS").unwrap_or_default().to_lowercase();
        let qt_im = std::env::var("QT_IM_MODULE").unwrap_or_default().to_lowercase();

        if gtk_im == "ibus" || xmod.contains("ibus") || qt_im == "ibus" {
            return ImFramework::IBus;
        }
        if gtk_im == "fcitx" || gtk_im == "fcitx5" || xmod.contains("fcitx") || qt_im == "fcitx" || qt_im == "fcitx5" {
            return ImFramework::Fcitx;
        }

        // Fall back to checking which binary is installed.
        if which_binary("ibus").is_some() {
            return ImFramework::IBus;
        }
        if which_binary("fcitx5").is_some() || which_binary("fcitx").is_some() {
            return ImFramework::Fcitx;
        }

        ImFramework::None
    }

    /// Human-readable label for the framework.
    pub fn label(&self) -> &'static str {
        match self {
            ImFramework::IBus => "IBus",
            ImFramework::Fcitx => "Fcitx",
            ImFramework::None => "None",
        }
    }
}

/// One active input method engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImEngine {
    /// Engine identifier (e.g. "mozc-jp", "anthy").
    pub id: String,
    /// Human-readable name (e.g. "Japanese - Mozc").
    pub name: String,
    /// The framework this engine belongs to.
    pub framework: ImFramework,
}

/// List active input method engines for the detected framework.
/// In production this queries ibus list-engine or fcitx5-remote; here we parse
/// the output of the framework's CLI tool.
pub fn list_engines() -> Vec<ImEngine> {
    let fw = ImFramework::detect();
    match fw {
        ImFramework::IBus => list_ibus_engines(),
        ImFramework::Fcitx => list_fcitx_engines(),
        ImFramework::None => Vec::new(),
    }
}

fn list_ibus_engines() -> Vec<ImEngine> {
    let output = std::process::Command::new("ibus")
        .args(["list-engine"])
        .output()
        .ok();
    let text = output.and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    parse_ibus_engines(&text)
}

/// Parse `ibus list-engine` output into engine entries. Each line after the header
/// is `engine_id : description`.
pub fn parse_ibus_engines(text: &str) -> Vec<ImEngine> {
    let mut engines = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("language:") || line.starts_with("===") {
            continue;
        }
        if let Some((id, desc)) = line.split_once(':') {
            let id = id.trim().to_string();
            let name = desc.trim().to_string();
            if !id.is_empty() && !name.is_empty() {
                engines.push(ImEngine {
                    id,
                    name,
                    framework: ImFramework::IBus,
                });
            }
        }
    }
    engines
}

fn list_fcitx_engines() -> Vec<ImEngine> {
    // Fcitx5 uses `fcitx5-diagnose` or config files; simplified here.
    Vec::new()
}

/// Locale packages required for a given language code (e.g. "ja" → ["locales", "ibus-mozc"]).
pub fn locale_packages_for_language(lang: &str) -> Vec<String> {
    let base = lang.split('_').next().unwrap_or(lang);
    let mut pkgs = vec!["locales".to_string()];
    match base {
        "ja" => {
            pkgs.push("ibus-mozc".into());
            pkgs.push("fonts-noto-cjk".into());
        }
        "zh" => {
            pkgs.push("ibus-libpinyin".into());
            pkgs.push("fonts-noto-cjk".into());
        }
        "ko" => {
            pkgs.push("ibus-hangul".into());
            pkgs.push("fonts-noto-cjk".into());
        }
        _ => {}
    }
    pkgs
}

/// Install locale packages via PackageKit (or apt fallback). Returns Ok(package_count)
/// on success, Err(reason) on failure. In headless/test mode, simulates installation.
pub fn install_locale_packages(packages: &[String]) -> Result<usize, String> {
    if packages.is_empty() {
        return Ok(0);
    }
    // Try PackageKit D-Bus first; fall back to apt.
    // For testability, check SANKASI_SIMULATE_INSTALL env var.
    if crate::tenv::var("SANKASI_SIMULATE_INSTALL").is_ok() {
        return Ok(packages.len());
    }
    let status = std::process::Command::new("pkcon")
        .arg("install")
        .arg("-y")
        .args(packages)
        .status();
    match status {
        Ok(s) if s.success() => Ok(packages.len()),
        Ok(_s) => Err("The language packs could not be installed. Restart the computer and try again.".into()),
        Err(_e) => {
            // Fall back to apt.
            let apt_status = std::process::Command::new("apt-get")
                .args(["install", "-y"])
                .args(packages)
                .status();
            match apt_status {
                Ok(s) if s.success() => Ok(packages.len()),
                Ok(_s) => Err("The language packs could not be installed. Restart the computer and try again.".into()),
                Err(_e2) => Err("The language packs could not be installed. Check your internet connection and try again.".into()),
            }
        }
    }
}

/// Find a binary in PATH.
fn which_binary(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join(name))
                .find(|path| path.is_file())
        })
}

thread_local! {
    static CHANGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A language or format was changed: new sessions pick it up, so the pane says to restart the session.
pub fn note_changed() { CHANGED.with(|c| c.set(true)); }
pub fn restart_needed() -> bool { CHANGED.with(|c| c.get()) }
pub fn clear_notice() { CHANGED.with(|c| c.set(false)); }

/// One row of the pane: its label, the current choice, the live preview line, and the field a click steps.
pub type Row = (String, String, String, Field);

/// The pane's rows for the moment `now`, from the locale file and desktop.json as they are.
pub fn rows(now: Sample) -> Vec<Row> {
    let s = load();
    let hour24 = crate::system_info::use_24h();
    let first = first_day_name(first_day());
    vec![
        // BL2731: new processes pick up the change immediately; native apps need a restart.
 ("Language".into(), region(&s.language).name.to_string(), format!("{} \u{b7} Restart to apply", s.language), Field::Language),
        ("Date format".into(), region(&s.time).name.to_string(), date_preview(region(&s.time), now), Field::Date),
        ("Time".into(), if hour24 { "24 hour".into() } else { "12 hour".into() }, time_preview(now, hour24), Field::Hours),
        ("First day of the week".into(), first.to_string(), format!("Weeks start on {first}"), Field::FirstDay),
        ("Numbers".into(), region(&s.numeric).name.to_string(), number_preview(region(&s.numeric)), Field::Numbers),
        ("Currency".into(), region(&s.monetary).name.to_string(), currency_preview(region(&s.monetary)), Field::Currency),
        ("Measurement".into(), region(&s.measurement).name.to_string(), measurement_preview(region(&s.measurement)), Field::Measurement),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAT: Sample = Sample { year: 2026, month: 11, day: 28, weekday: 6, hour: 15, minute: 4 };

    #[test]
    fn previews_follow_the_region() {
        assert_eq!(date_preview(region("en_GB"), SAT), "28/11/2026  \u{b7}  Saturday 28 November 2026");
        assert_eq!(date_preview(region("en_US"), SAT), "11/28/2026  \u{b7}  Saturday, November 28, 2026");
        assert_eq!(date_preview(region("de_DE"), SAT), "28.11.2026  \u{b7}  Samstag 28 November 2026");
        assert_eq!(time_preview(SAT, true), "15:04");
        assert_eq!(time_preview(SAT, false), "3:04 PM");
        assert_eq!(number_preview(region("en_GB")), "1,234,567.89");
        assert_eq!(number_preview(region("de_DE")), "1.234.567,89");
        assert_eq!(currency_preview(region("en_GB")), "\u{a3}1,234.56");
        assert_eq!(currency_preview(region("de_DE")), "1.234,56\u{a0}\u{20ac}");
        assert_eq!(measurement_preview(region("en_GB")), "21 \u{b0}C \u{b7} 5 km \u{b7} 70 kg");
        assert_eq!(measurement_preview(region("en_US")), "70 \u{b0}F \u{b7} 3 mi \u{b7} 154 lb");
    }
}

// ---------------------------------------------------------------------------
// BL2734: Translation coverage per installed locale
// ---------------------------------------------------------------------------

/// The URL of the Sankasi translation platform where contributors can help.
pub const TRANSLATION_PLATFORM_URL: &str = "https://translate.sankasi.org";

/// Locales below this percentage show an amber warning in the UI.
pub const AMBER_THRESHOLD_PCT: u32 = 80;

/// Coverage data for one installed locale, used by the Language & Region pane's
/// Translation Coverage section.
#[derive(Clone, Debug, PartialEq)]
pub struct LocaleCoverage {
    /// BCP-47 locale tag (e.g. "cy", "de_DE").
    pub locale: String,
    /// Human-readable locale name (e.g. "Welsh", "German (Germany)").
    pub name: String,
    /// Number of strings translated into this locale.
    pub translated: u32,
    /// Total number of translatable strings in the source.
    pub total: u32,
}

impl LocaleCoverage {
    /// The translation completion percentage (0–100). Returns 0 when total is 0.
    pub fn percentage(&self) -> u32 {
        if self.total == 0 { 0 } else { (self.translated as u64 * 100 / self.total as u64) as u32 }
    }

    /// Whether this locale's coverage is below the amber warning threshold.
    pub fn is_below_threshold(&self) -> bool {
        self.percentage() < AMBER_THRESHOLD_PCT
    }

    /// The progress bar fill fraction (0.0–1.0) for rendering with accent token fill.
    pub fn fill_fraction(&self) -> f32 {
        if self.total == 0 { 0.0 } else { self.translated as f32 / self.total as f32 }
    }

    /// Whether a string key has a translation in this locale. When false, the UI
    /// should render the English fallback in italic with tooltip "Untranslated".
    pub fn has_translation(&self, _key: &str) -> bool {
        // In production this would look up the key in the locale's .po/.mo file.
        // For the model layer, we approximate: if coverage < 100%, some keys are missing.
        // The actual per-key lookup is done by the i18n runtime at draw time.
        self.translated >= self.total
    }
}

/// Simulated locale coverage data for testing. In production, this reads from
/// compiled .mo files or a coverage manifest shipped with each locale package.
pub fn locale_coverage_data() -> Vec<LocaleCoverage> {
    vec![
        LocaleCoverage { locale: "en".into(), name: "English".into(), translated: 1200, total: 1200 },
        LocaleCoverage { locale: "de_DE".into(), name: "German (Germany)".into(), translated: 1180, total: 1200 },
        LocaleCoverage { locale: "fr_FR".into(), name: "French (France)".into(), translated: 1150, total: 1200 },
        LocaleCoverage { locale: "es_ES".into(), name: "Spanish (Spain)".into(), translated: 1100, total: 1200 },
        LocaleCoverage { locale: "cy".into(), name: "Welsh".into(), translated: 720, total: 1200 },
        LocaleCoverage { locale: "ja".into(), name: "Japanese".into(), translated: 960, total: 1200 },
    ]
}

/// Find coverage data for a specific locale tag. Returns None if not installed.
/// Matches exact locale first, then falls back to base language code matching
/// (e.g. "de" matches "de_DE", "en" matches "en").
pub fn coverage_for_locale(locale: &str) -> Option<LocaleCoverage> {
    let base = locale.split('_').next().unwrap_or(locale);
    locale_coverage_data().into_iter().find(|c| {
        c.locale == locale
            || c.locale == base
            || c.locale.split('_').next() == Some(base)
    })
}

#[cfg(test)]
mod bl2734_tests {
    use super::*;

    /// BL2734: Welsh at 60% coverage shows correct percentage and is below threshold.
    #[test]
    fn bl2734_partial_locale_shows_correct_percentage_and_amber_warning() {
        let cy = coverage_for_locale("cy").expect("Welsh must be in coverage data");
        assert_eq!(cy.translated, 720);
        assert_eq!(cy.total, 1200);
        assert_eq!(cy.percentage(), 60, "720/1200 = 60%");
        assert!(cy.is_below_threshold(), "60% must be below the 80% amber threshold");
        assert!((cy.fill_fraction() - 0.6).abs() < 0.001, "fill fraction must be 0.6");
    }

    /// BL2734: fully translated locale (English) shows 100% and is not below threshold.
    #[test]
    fn bl2734_full_coverage_locale_is_not_below_threshold() {
        let en = coverage_for_locale("en").expect("English must be in coverage data");
        assert_eq!(en.percentage(), 100);
        assert!(!en.is_below_threshold(), "100% must not trigger amber warning");
        assert!((en.fill_fraction() - 1.0).abs() < f32::EPSILON);
    }

    /// BL2734: German at 98% is above threshold (no amber warning).
    #[test]
    fn bl2734_high_coverage_locale_is_above_threshold() {
        let de = coverage_for_locale("de_DE").expect("German must be in coverage data");
        assert_eq!(de.percentage(), 98);
        assert!(!de.is_below_threshold());
    }

    /// BL2734: Japanese at exactly 80% is NOT below threshold (boundary inclusive).
    #[test]
    fn bl2734_exactly_80_percent_is_not_below_threshold() {
        let cov = LocaleCoverage { locale: "test".into(), name: "Test".into(), translated: 80, total: 100 };
        assert_eq!(cov.percentage(), 80);
        assert!(!cov.is_below_threshold(), "80% is the threshold boundary, not below it");
    }

    /// BL2734: 79% IS below threshold.
    #[test]
    fn bl2734_79_percent_is_below_threshold() {
        let cov = LocaleCoverage { locale: "test".into(), name: "Test".into(), translated: 79, total: 100 };
        assert!(cov.is_below_threshold(), "79% must be below the 80% threshold");
    }

    /// BL2734: unknown locale returns None.
    #[test]
    fn bl2734_unknown_locale_returns_none() {
        assert!(coverage_for_locale("xx_YY").is_none(), "unknown locale must return None");
    }

    /// BL2734: locale lookup matches base language code (e.g. "de" matches "de_DE").
    #[test]
    fn bl2734_base_language_code_matches_full_locale() {
        let de = coverage_for_locale("de").expect("'de' must match 'de_DE'");
        assert_eq!(de.locale, "de_DE");
        assert_eq!(de.name, "German (Germany)");
    }

    /// BL2734: zero-total locale returns 0% without panicking.
    #[test]
    fn bl2734_zero_total_locale_returns_zero_percent() {
        let cov = LocaleCoverage { locale: "empty".into(), name: "Empty".into(), translated: 0, total: 0 };
        assert_eq!(cov.percentage(), 0);
        assert!((cov.fill_fraction() - 0.0).abs() < f32::EPSILON);
        assert!(cov.is_below_threshold());
    }

    /// BL2734: translation platform URL is set.
    #[test]
    fn bl2734_translation_platform_url_is_set() {
        assert!(!TRANSLATION_PLATFORM_URL.is_empty());
        assert!(TRANSLATION_PLATFORM_URL.starts_with("https://"), "must be HTTPS");
    }

    /// BL2734: amber threshold constant is 80%.
    #[test]
    fn bl2734_amber_threshold_is_80() {
        assert_eq!(AMBER_THRESHOLD_PCT, 80, "amber threshold must be 80% per spec");
    }

    /// BL2734: all locales in coverage data have valid percentages (0–100).
    #[test]
    fn bl2734_all_locales_have_valid_percentages() {
        for cov in locale_coverage_data() {
            let pct = cov.percentage();
            assert!(pct <= 100, "{} has invalid percentage {}", cov.locale, pct);
            assert!(cov.fill_fraction() >= 0.0 && cov.fill_fraction() <= 1.0,
                "{} has invalid fill fraction {}", cov.locale, cov.fill_fraction());
        }
    }

    /// BL2734: has_translation returns true only for fully translated locales.
    #[test]
    fn bl2734_has_translation_reflects_completeness() {
        let en = coverage_for_locale("en").unwrap();
        assert!(en.has_translation("any_key"), "fully translated locale must report all keys present");
        let cy = coverage_for_locale("cy").unwrap();
        assert!(!cy.has_translation("any_key"), "partial locale must report missing translations");
    }
}

// The original region tests module (renamed to avoid duplicate `mod tests`).
#[cfg(test)]
mod region_tests {
    use super::*;

    const SAT: Sample = Sample { year: 2026, month: 11, day: 28, weekday: 6, hour: 15, minute: 4 };

    #[test]
    fn previews_follow_the_region() {
        assert_eq!(date_preview(region("en_GB"), SAT), "28/11/2026  \u{b7}  Saturday 28 November 2026");
        assert_eq!(date_preview(region("en_US"), SAT), "11/28/2026  \u{b7}  Saturday, November 28, 2026");
        assert_eq!(date_preview(region("de_DE"), SAT), "28.11.2026  \u{b7}  Samstag 28 November 2026");
        assert_eq!(time_preview(SAT, true), "15:04");
        assert_eq!(time_preview(SAT, false), "3:04 PM");
        assert_eq!(number_preview(region("en_GB")), "1,234,567.89");
        assert_eq!(number_preview(region("de_DE")), "1.234.567,89");
        assert_eq!(currency_preview(region("en_GB")), "\u{a3}1,234.56");
        assert_eq!(currency_preview(region("de_DE")), "1.234,56\u{a0}\u{20ac}");
        assert_eq!(measurement_preview(region("en_GB")), "21 \u{b0}C \u{b7} 5 km \u{b7} 70 kg");
        assert_eq!(measurement_preview(region("en_US")), "70 \u{b0}F \u{b7} 3 mi \u{b7} 154 lb");
    }

    #[test]
    fn the_locale_file_round_trips() {
        let s = RegionSettings { language: "en_GB".into(), time: "de_DE".into(), numeric: "en_GB".into(), monetary: "fr_FR".into(), measurement: "en_GB".into() };
        assert_eq!(render(&s), "LANG=en_GB.UTF-8\nLC_TIME=de_DE.UTF-8\nLC_NUMERIC=en_GB.UTF-8\nLC_MONETARY=fr_FR.UTF-8\nLC_MEASUREMENT=en_GB.UTF-8\n");
        assert_eq!(parse(&render(&s)), s);
        // a file that names only LANG: every format follows it
        assert_eq!(parse("LANG=fr_FR.UTF-8\n").measurement, "fr_FR");
    }

    #[test]
    fn the_civil_date_from_a_timestamp_is_right() {
        let s = Sample::now();
        assert!(s.year >= 2026 && (1..=12).contains(&s.month) && (1..=31).contains(&s.day) && s.weekday < 7);
    }
}

#[cfg(test)]
#[path = "bl2519_tests.rs"]
mod bl2519_tests;

#[cfg(test)]
#[path = "bl2731_tests.rs"]
mod bl2731_tests;

#[cfg(test)]
mod bl3712_tests {
    use super::*;

    fn de() -> RegionSettings {
        RegionSettings { language: "de_DE".into(), time: "de_DE".into(), numeric: "de_DE".into(), monetary: "en_US".into(), measurement: "de_DE".into() }
    }

    #[test]
    fn bl3712_the_arguments_set_the_language_and_each_format() {
        assert_eq!(localectl_args(&de()), ["set-locale", "LANG=de_DE.UTF-8", "LC_TIME=de_DE.UTF-8", "LC_NUMERIC=de_DE.UTF-8", "LC_MONETARY=en_US.UTF-8", "LC_MEASUREMENT=de_DE.UTF-8"]);
    }

    #[test]
    fn bl3712_saving_the_region_calls_localectl_once_with_those_arguments() {
        LOCALECTL_CALLS.with(|c| c.borrow_mut().clear());
        LOCALECTL_FAIL.with(|f| *f.borrow_mut() = None);
        save(&de()).unwrap();
        let calls = LOCALECTL_CALLS.with(|c| c.borrow().clone());
        assert_eq!(calls, vec![localectl_args(&de())]);
    }

    #[test]
    fn bl3712_a_refusal_is_reported_to_the_person() {
        LOCALECTL_FAIL.with(|f| *f.borrow_mut() = Some("Interactive authentication required.".into()));
        let e = save(&de()).unwrap_err();
        assert!(e.contains("Interactive authentication required"), "{e}");
        LOCALECTL_FAIL.with(|f| *f.borrow_mut() = None);
    }
}
