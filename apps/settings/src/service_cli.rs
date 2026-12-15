//! Service CLI boundary. Test overrides are private to a test thread; production
//! always resolves the installed service tools and uses their stable C locale.
use std::process::Command;

#[cfg(test)]
thread_local! {
    static TEST_ENV: std::cell::RefCell<Option<Vec<(String, String)>>> = const { std::cell::RefCell::new(None) };
}

/// Tests: run every service command with these extra environment variables (a private PipeWire's runtime folder and bus, see
/// `pipewire_harness`). Private to the test thread (other tests run beside it and must never reach the private PipeWire); the sound worker thread is handed a copy with `test_env()`. Production inherits
/// the real session's environment (XDG_RUNTIME_DIR, PIPEWIRE_RUNTIME_DIR, DBUS_SESSION_BUS_ADDRESS) and has no such hook.
#[cfg(test)]
pub fn set_test_env(env: Option<Vec<(String, String)>>) {
    TEST_ENV.with(|e| *e.borrow_mut() = env);
}

/// Tests: this thread's private service environment, for a worker thread that must see the same services.
#[cfg(test)]
pub fn test_env() -> Option<Vec<(String, String)>> {
    TEST_ENV.with(|e| e.borrow().clone())
}

/// Tests: whether a private service environment (a private PipeWire) is installed.
#[cfg(test)]
pub fn has_test_env() -> bool {
    TEST_ENV.with(|e| e.borrow().is_some())
}

/// Whether the service tool `name` can be run: a test override names it, or it is on the PATH.
pub fn available(name: &str) -> bool {
    #[cfg(test)]
    if crate::tenv::var(&format!("SANKASI_TEST_SERVICE_{}", name.replace('-', "_").to_ascii_uppercase())).is_ok() {
        return true;
    }
    crate::tenv::var("PATH")
        .or_else(|_| std::env::var("PATH"))
        .map(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
        .unwrap_or(false)
}

/// BL9770: where test builds point PipeWire and PulseAudio clients unless a test names its own daemon: nothing listens here.
#[cfg(test)]
pub const TEST_NO_SESSION_AUDIO: &str = "/nonexistent/sankasi-test-no-session-audio";

pub fn command(name: &str) -> Command {
    #[cfg(test)]
    let executable = crate::tenv::var(&format!(
        "SANKASI_TEST_SERVICE_{}",
        name.replace('-', "_").to_ascii_uppercase()
    ))
    .unwrap_or_else(|_| name.into());
    #[cfg(not(test))]
    let executable = name;
    let mut command = Command::new(executable);
    command.env("LC_ALL", "C");
    // BL9770: a test never talks to the session's real PipeWire or PulseAudio. Sound tests without a fake ran
    // `wpctl set-volume 50%` and `wpctl set-mute toggle` on the default sink, so a `cargo test` on PC5 left the owner's
    // speaker muted. An unreachable runtime dir by default; the private-daemon harness (and any test) still sets its own
    // PIPEWIRE_RUNTIME_DIR through TEST_ENV below, which overrides this.
    #[cfg(test)]
    {
        command.env("PIPEWIRE_RUNTIME_DIR", TEST_NO_SESSION_AUDIO).env_remove("PIPEWIRE_REMOTE");
        command.env("PULSE_SERVER", format!("unix:{TEST_NO_SESSION_AUDIO}/native"));
    }
    #[cfg(test)]
    TEST_ENV.with(|e| {
        for (k, v) in e.borrow().iter().flatten() {
            command.env(k, v);
        }
    });
    command
}
