//! BL2630 follow-up: Accessibility > Hearing > Mono audio. On: a PulseAudio / PipeWire `module-remap-sink` that feeds both outputs from
//! a mono mix (`channel_map=mono,mono`) is loaded on the default sink and made the default sink, so everything that plays follows it;
//! off: the module is unloaded and the sink that was the default comes back. The module id and the sink to go back to are kept in
//! `~/.config/sankasi/mono-audio.json`, so the module is never loaded twice and the session restores it at login (`--session-services`
//! looks every 30 s and loads it again if the audio server was restarted).
//!
//! The commands are `pactl` ones (PipeWire's pulse server answers them); `SANKASI_PACTL` names another program (tests use a fake).

use std::path::PathBuf;
use std::process::Command;

/// The name of the mono sink.
pub const SINK: &str = "sankasi_mono";

/// What is remembered between runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Remembered {
    /// the id `pactl load-module` printed
    pub module_id: Option<u32>,
    /// the default sink before the mono one took over
    pub previous_default: Option<String>,
}

fn state_path() -> Option<PathBuf> {
    Some(PathBuf::from(crate::tenv::var("HOME").ok()?).join(".config/sankasi/mono-audio.json"))
}

pub fn remembered() -> Remembered {
    state_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn remember(r: &Remembered) -> Result<(), String> {
    let Some(p) = state_path() else { return Ok(()) };
    if r.module_id.is_none() && r.previous_default.is_none() {
        let _ = std::fs::remove_file(p);
        return Ok(());
    }
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, serde_json::to_string(r).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// `pactl <args>`: its standard output, or its error.
fn pactl(args: &[&str]) -> Result<String, String> {
    let program = crate::tenv::var("SANKASI_PACTL").unwrap_or_else(|_| "pactl".into());
    // a program that was written a moment ago can be "text file busy" while another thread forks (ETXTBSY): look again
    let mut tries = 0;
    let out = loop {
        match Command::new(&program).args(args).output() {
            Ok(o) => break o,
            Err(e) if e.raw_os_error() == Some(26) && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(format!("could not run {program}: {e}")),
        }
    };
    if !out.status.success() {
        return Err(format!("{program} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Whether module `id` is loaded and is a remap sink (the id may be left over from before the audio server restarted).
fn module_loaded(id: u32) -> bool {
    pactl(&["list", "short", "modules"])
        .map(|l| l.lines().any(|line| {
            let mut f = line.split_whitespace();
            f.next().and_then(|n| n.parse::<u32>().ok()) == Some(id) && f.next() == Some("module-remap-sink")
        }))
        .unwrap_or(false)
}

/// Make the sound mono (`on`) or stereo again. Loading twice is a no-op; unloading when nothing is loaded is too.
pub fn apply(on: bool) -> Result<(), String> {
    let mut r = remembered();
    let loaded = r.module_id.is_some_and(module_loaded);
    if on {
        if loaded {
            return Ok(());
        }
        let current = pactl(&["get-default-sink"])?;
        // the sink to feed: the one that is the default now (never the mono sink itself, left over from before)
        let master = if current == SINK { r.previous_default.clone().unwrap_or(current) } else { current };
        let id = pactl(&[
            "load-module",
            "module-remap-sink",
            &format!("sink_name={SINK}"),
            "sink_properties=device.description=Mono",
            &format!("master={master}"),
            "channels=2",
            "channel_map=mono,mono",
            "master_channel_map=front-left,front-right",
            "remix=yes",
        ])?;
        let id: u32 = id.trim().parse().map_err(|_| format!("pactl load-module answered {id:?}, not a module id"))?;
        r = Remembered { module_id: Some(id), previous_default: Some(master) };
        remember(&r)?;
        pactl(&["set-default-sink", SINK])?;
        return Ok(());
    }
    // the sink to go back to only when the mono sink still is the default: a sink the person chose since stays chosen
    let mono_is_default = loaded && pactl(&["get-default-sink"]).is_ok_and(|d| d == SINK);
    if loaded {
        if let Some(id) = r.module_id {
            pactl(&["unload-module", &id.to_string()])?;
        }
    }
    if let (true, Some(prev)) = (mono_is_default, r.previous_default.as_deref()) {
        let _ = pactl(&["set-default-sink", prev]);
    }
    remember(&Remembered::default())
}

/// The session's restore: make the audio match what Settings says (`mono_audio` in accessibility.json).
pub fn sync_from_settings() -> Result<(), String> {
    let on = crate::accessibility::AccessibilityState::load(&crate::accessibility::AccessibilityState::default_config_path()).mono_audio;
    // nothing remembered and off: nothing to do, and no need to ask the audio server
    if !on && remembered() == Remembered::default() {
        return Ok(());
    }
    apply(on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fake pactl: logs every call and keeps a default sink and one loaded module in files.
    struct Fake(tempfile::TempDir);

    impl Fake {
        fn new(default_sink: &str) -> Fake {
            let d = tempfile::tempdir().unwrap();
            let dir = d.path().display().to_string();
            let script = format!(
                "#!/bin/sh\necho \"$@\" >> {dir}/log\ncase \"$1\" in\n get-default-sink) cat {dir}/default;;\n list) [ -f {dir}/module ] && printf '%s\\tmodule-remap-sink\\tsink_name=sankasi_mono\\n' \"$(cat {dir}/module)\"; exit 0;;\n load-module) echo 42 > {dir}/module; echo 42;;\n set-default-sink) echo \"$2\" > {dir}/default;;\n unload-module) rm -f {dir}/module;;\nesac\n"
            );
            let path = d.path().join("pactl");
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(d.path().join("default"), format!("{default_sink}\n")).unwrap();
            crate::tenv::set_var("SANKASI_PACTL", &path);
            Fake(d)
        }
        fn log(&self) -> Vec<String> {
            std::fs::read_to_string(self.0.path().join("log")).unwrap_or_default().lines().map(str::to_string).collect()
        }
        fn count(&self, word: &str) -> usize {
            self.log().iter().filter(|l| l.starts_with(word)).count()
        }
        fn default_sink(&self) -> String {
            std::fs::read_to_string(self.0.path().join("default")).unwrap().trim().to_string()
        }
        fn loaded(&self) -> bool {
            self.0.path().join("module").exists()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            crate::tenv::remove_var("SANKASI_PACTL");
        }
    }

    #[test]
    fn on_loads_one_mono_remap_on_the_default_sink_makes_it_the_default_and_remembers_the_module() {
        let f = Fake::new("alsa_output.pci-0000_00_1f.3.analog-stereo");
        apply(true).unwrap();
        let load = f.log().into_iter().find(|l| l.starts_with("load-module")).expect("module loaded");
        for part in ["module-remap-sink", "sink_name=sankasi_mono", "master=alsa_output.pci-0000_00_1f.3.analog-stereo", "channels=2", "channel_map=mono,mono"] {
            assert!(load.contains(part), "{part} in {load}");
        }
        assert_eq!(f.default_sink(), SINK, "made the default sink");
        assert_eq!(remembered(), Remembered { module_id: Some(42), previous_default: Some("alsa_output.pci-0000_00_1f.3.analog-stereo".into()) });
    }

    #[test]
    fn on_twice_loads_it_once() {
        let f = Fake::new("speakers");
        apply(true).unwrap();
        apply(true).unwrap();
        apply(true).unwrap();
        assert_eq!(f.count("load-module"), 1, "the remembered module id stops a second load: {:?}", f.log());
        assert_eq!(f.default_sink(), SINK);
    }

    #[test]
    fn off_unloads_the_module_and_the_old_default_comes_back_and_nothing_is_left_remembered() {
        let f = Fake::new("speakers");
        apply(true).unwrap();
        apply(false).unwrap();
        assert!(f.log().iter().any(|l| l == "unload-module 42"), "{:?}", f.log());
        assert!(!f.loaded());
        assert_eq!(f.default_sink(), "speakers");
        assert_eq!(remembered(), Remembered::default());
        // off again: nothing to unload, nothing asked of the audio server
        let calls = f.log().len();
        apply(false).unwrap();
        assert_eq!(f.log().len(), calls + 0, "no further pactl calls when nothing is loaded: {:?}", f.log());
    }

    #[test]
    fn a_sink_chosen_since_stays_when_mono_goes_off() {
        let f = Fake::new("speakers");
        apply(true).unwrap();
        std::fs::write(f.0.path().join("default"), "headphones\n").unwrap();
        apply(false).unwrap();
        assert_eq!(f.default_sink(), "headphones", "the person's later choice is not undone");
    }

    #[test]
    fn the_session_loads_it_again_after_the_audio_server_restarted() {
        let f = Fake::new("speakers");
        crate::accessibility::AccessibilityState { mono_audio: true, ..crate::accessibility::AccessibilityState::new() }.save(&crate::accessibility::AccessibilityState::default_config_path()).unwrap();
        sync_from_settings().unwrap();
        assert!(f.loaded() && f.default_sink() == SINK);
        // PipeWire restarted: the module and the default are gone, the remembered id is stale
        std::fs::remove_file(f.0.path().join("module")).unwrap();
        std::fs::write(f.0.path().join("default"), "speakers\n").unwrap();
        sync_from_settings().unwrap();
        assert!(f.loaded() && f.default_sink() == SINK, "restored at login or after a restart");
        assert_eq!(f.count("load-module"), 2);
        // off in settings: the next sync takes it away
        crate::accessibility::AccessibilityState::new().save(&crate::accessibility::AccessibilityState::default_config_path()).unwrap();
        sync_from_settings().unwrap();
        assert!(!f.loaded() && f.default_sink() == "speakers");
    }

    #[test]
    fn with_mono_off_and_nothing_remembered_the_audio_server_is_not_asked_at_all() {
        let f = Fake::new("speakers");
        sync_from_settings().unwrap();
        assert!(f.log().is_empty());
    }

    #[test]
    fn the_pane_switch_applies_it() {
        let f = Fake::new("speakers");
        let _ = std::fs::remove_file(crate::accessibility::AccessibilityState::default_config_path());
        let mut s = crate::pane_clicks::open("Accessibility");
        assert!(crate::pane_clicks::click(&mut s, &crate::panels::hits::Act::AccessToggle("mono")));
        assert!(f.loaded() && f.default_sink() == SINK, "the switch loads the mono remap");
        crate::pane_clicks::redraw(&s);
        assert!(crate::pane_clicks::click(&mut s, &crate::panels::hits::Act::AccessToggle("mono")));
        assert!(!f.loaded() && f.default_sink() == "speakers", "and off puts it back");
    }

    #[test]
    fn a_failing_pactl_keeps_the_setting_and_says_why() {
        crate::tenv::set_var("SANKASI_PACTL", "/nonexistent/pactl");
        let e = apply(true).unwrap_err();
        assert!(e.contains("could not run"), "{e}");
        crate::tenv::remove_var("SANKASI_PACTL");
    }
}
