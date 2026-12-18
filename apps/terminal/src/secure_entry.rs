//! BL10040: Secure Keyboard Entry, as in macOS Terminal's own menu: while it is on, the window tells the compositor a password
//! is being typed (toolkit `Window::set_secure_input`), so no other program can capture the window or observe its keys
//! (BL1553). The choice is kept across launches.

#[cfg(not(test))]
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub const ACTION: &str = "secure_keyboard_entry";

pub fn on() -> bool {
    #[cfg(not(test))]
    return ON.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return ON.with(|c| c.get());
}

fn set(v: bool) {
    #[cfg(not(test))]
    ON.store(v, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    ON.with(|c| c.set(v));
}

/// `$XDG_CONFIG_HOME/sankasi-terminal/secure-keyboard-entry` ("1" when on), beside profiles.toml.
pub fn path() -> std::path::PathBuf {
    crate::config::profiles_path().with_file_name("secure-keyboard-entry")
}

pub fn load_from(path: &std::path::Path) -> bool {
    let v = std::fs::read_to_string(path).is_ok_and(|s| s.trim() == "1");
    set(v);
    v
}

/// Turn it over and keep the choice in `path`; the new state.
pub fn toggle_in(path: &std::path::Path) -> bool {
    let v = !on();
    set(v);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, if v { "1" } else { "0" });
    v
}

/// The menu and the palette: turn it over (tests keep no file).
pub fn toggle() -> bool {
    if cfg!(test) {
        let v = !on();
        set(v);
        v
    } else {
        toggle_in(&path())
    }
}

/// The menu's words: checked while on, as a Mac's menu shows it.
pub fn menu_label() -> String {
    if on() { "\u{2713} Secure Keyboard Entry".into() } else { "Secure Keyboard Entry".into() }
}
