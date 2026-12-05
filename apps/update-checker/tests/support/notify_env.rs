//! Shared by the update notification tests: the real checker binary, a fake `apt` that reads its list from a file the test edits, a stand-in
//! notification service on a private session bus (support/fake_bus.rs) that records every message, isolated HOME, XDG_CONFIG_HOME, XDG_STATE_HOME and XDG_RUNTIME_DIR.
#![allow(dead_code)]
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
#[path = "fake_bus.rs"]
mod fake_bus;

pub struct Env {
    dir: tempfile::TempDir,
    bus: fake_bus::FakeBus,
}

impl Env {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let bin = home.join("bin");
        fs::create_dir(&bin).unwrap();
        for (name, file) in [("apt", "apt-list"), ("apt-cache", "apt-show")] {
            let script = bin.join(name);
            // (PATH holds only this directory: no `cat`, so the script reads the file with the shell's own builtins)
            fs::write(&script, format!("#!/bin/sh\nwhile IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$HOME/{file}\"\n")).unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let runtime = home.join("run");
        fs::create_dir(&runtime).unwrap();
        for d in ["config/sankasi", ".local/share/sankasi", ".local/state/sankasi"] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        // the stand-in notification service: every message is one line in `notes.jsonl`
        let bus = fake_bus::FakeBus::start(&home.join("notes.jsonl"));
        Env { dir, bus }
    }

    pub fn home(&self) -> &Path {
        self.dir.path()
    }

    /// The updates apt reports: (name, size in bytes); every one is an upgrade from 1.0 to 2.0 in the stable-updates archive.
    pub fn set_updates(&self, updates: &[(&str, u64)]) {
        let mut list = String::from("Listing...\n");
        let mut show = String::new();
        for (name, size) in updates {
            list.push_str(&format!("{name}/stable-updates 2.0 amd64 [upgradable from: 1.0]\n"));
            show.push_str(&format!("Package: {name}\nVersion: 2.0\nInstalled-Size: 1024\nSize: {size}\n\n"));
        }
        fs::write(self.home().join("apt-list"), list).unwrap();
        fs::write(self.home().join("apt-show"), show).unwrap();
    }

    /// One scheduled check of the checker at `now` (seconds since the epoch).
    pub fn check(&self, now: u64) {
        self.check_with(now, &[]);
    }

    pub fn check_with(&self, now: u64, extra: &[(&str, &Path)]) {
        let home = self.home();
        let out = Command::new(env!("CARGO_BIN_EXE_sankasi-update-checker"))
            .envs(extra.iter().map(|(k, v)| (*k, *v)))
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", home.join("run"))
            .env("PATH", home.join("bin"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus.address)
            .env("SANKASI_NOW_EPOCH", now.to_string())
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .output()
            .expect("the checker runs");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    pub fn notes(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.home().join("notes.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}


pub const DAY: u64 = 24 * 3600;
