//! BL3340: the update channel. The choice (Stable, Testing, Development) is remembered beside the update schedule in
//! `~/.config/sankasi/auto-updates.json` (the file the Store and the background checker read) and points our apt repository at the
//! channel's suite. The suite lives behind `AptSources`: the shipped `RealSources` reads /etc/apt/sources.list.d/sankasi.sources and
//! changes it through the polkit-guarded repository helper (`pkexec /usr/libexec/sankasi-repo-helper`, op `suite`); `FixtureSources`
//! is the scripted one for the headless tests. Switching starts a check for updates at once (About's own check flow).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_updates::preferences::{self, UpdateChannel};
use std::cell::RefCell;
use std::path::Path;

pub trait AptSources {
    /// The suite the Sankasi repository follows now (None when it cannot be read).
    fn suite(&self) -> Option<String>;
    /// Point the repository at `suite`.
    fn set_suite(&mut self, suite: &str) -> Result<(), String>;
}

/// The suite of the first stanza of a deb822 sources file.
pub fn parse_suite(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix("Suites:")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub const SOURCES_FILE: &str = "/etc/apt/sources.list.d/sankasi.sources";
pub const HELPER: &str = "/usr/libexec/sankasi-repo-helper";

pub struct RealSources;

impl AptSources for RealSources {
    fn suite(&self) -> Option<String> {
        parse_suite(&std::fs::read_to_string(SOURCES_FILE).ok()?)
    }
    fn set_suite(&mut self, suite: &str) -> Result<(), String> {
        use std::io::Write;
        let mut child = std::process::Command::new("/usr/bin/pkexec")
            .arg(HELPER)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start the repository helper: {e}"))?;
        let request = serde_json::json!({"op": "suite", "suite": suite});
        child.stdin.take().ok_or("Helper input unavailable")?.write_all(request.to_string().as_bytes()).map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Authentication cancelled or repository helper unavailable")?;
        if out.status.success() {
            Ok(())
        } else {
            Err(reply["error"].as_str().unwrap_or("Authentication cancelled or the channel change failed").to_string())
        }
    }
}

/// A scripted repository for the headless tests.
pub struct FixtureSources {
    pub suite: Option<String>,
    /// When set, `set_suite` fails with this.
    pub refuse: Option<String>,
    /// Every suite `set_suite` was asked for, in order.
    pub asked: Vec<String>,
}

impl FixtureSources {
    pub fn new(suite: &str) -> Self {
        Self { suite: Some(suite.to_string()), refuse: None, asked: Vec::new() }
    }
}

impl AptSources for FixtureSources {
    fn suite(&self) -> Option<String> {
        self.suite.clone()
    }
    fn set_suite(&mut self, suite: &str) -> Result<(), String> {
        self.asked.push(suite.to_string());
        match &self.refuse {
            Some(why) => Err(why.clone()),
            None => {
                self.suite = Some(suite.to_string());
                Ok(())
            }
        }
    }
}

/// The channel in force: the one the repository's suite names, else the remembered one.
pub fn current(sources: &dyn AptSources, prefs: &Path) -> UpdateChannel {
    sources.suite().and_then(|s| UpdateChannel::from_suite(&s)).unwrap_or_else(|| preferences::load_channel(prefs))
}

/// Switch to `channel`: the repository first (when it does not already follow it; the person may refuse the authentication, and then
/// nothing is remembered), then the preference.
pub fn select(sources: &mut dyn AptSources, prefs: &Path, channel: UpdateChannel) -> Result<(), String> {
    if sources.suite().as_deref() != Some(channel.apt_suite()) {
        sources.set_suite(channel.apt_suite())?;
    }
    preferences::save_channel(prefs, channel).map_err(|e| e.to_string())
}

thread_local! {
    /// Tests: stands in for the apt repository.
    static FIXTURE: RefCell<Option<FixtureSources>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub fn install_fixture(f: Option<FixtureSources>) {
    FIXTURE.with(|x| *x.borrow_mut() = f);
}

#[cfg(test)]
pub fn fixture_asked() -> Vec<String> {
    FIXTURE.with(|x| x.borrow().as_ref().map(|f| f.asked.clone()).unwrap_or_default())
}

thread_local! {
    /// BL3340 (spec 3.4): the channel the person chose while on Stable, waiting for the Leaving-Stable answer.
    static LEAVING: RefCell<Option<UpdateChannel>> = const { RefCell::new(None) };
}

pub fn leaving() -> Option<UpdateChannel> {
    LEAVING.with(|l| *l.borrow())
}

/// A click on a radio row: leaving Stable asks first (Beta and Dev between themselves, and a return to Stable, do not); anything else
/// switches at once.
pub fn pick(channel: UpdateChannel) -> Result<String, String> {
    let now = current_real();
    if channel == now {
        return Ok(format!("update channel {}", channel.label()));
    }
    if now == UpdateChannel::Stable {
        LEAVING.with(|l| *l.borrow_mut() = Some(channel));
        return Ok(format!("switch to {}: confirm", channel.label()));
    }
    select_real(channel)
}

pub fn confirm_leave() -> Result<String, String> {
    let ch = LEAVING.with(|l| l.borrow_mut().take()).ok_or("Nothing to confirm")?;
    select_real(ch)
}

pub fn cancel_leave() -> String {
    LEAVING.with(|l| *l.borrow_mut() = None);
    "stayed on Stable".into()
}

/// The channel in force now (the production caller: the Updates pane).
pub fn current_real() -> UpdateChannel {
    let prefs = crate::update_preferences::config_path().unwrap_or_default();
    FIXTURE.with(|x| match x.borrow().as_ref() {
        Some(f) => current(f, &prefs),
        None => current(&RealSources, &prefs),
    })
}

/// Select a channel for real (the Updates pane's radio group): through the repository, remembered, and then a check for updates is
/// started at once.
pub fn select_real(channel: UpdateChannel) -> Result<String, String> {
    let prefs = crate::update_preferences::config_path()?;
    FIXTURE.with(|x| match x.borrow_mut().as_mut() {
        Some(f) => select(f, &prefs, channel),
        None => select(&mut RealSources, &prefs, channel),
    })?;
    crate::about_updates::start();
    Ok(format!("update channel {}", channel.label()))
}

#[cfg(test)]
#[path = "bl3340_tests.rs"]
mod bl3340_tests;
