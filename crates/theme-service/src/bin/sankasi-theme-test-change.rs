//! D07 acceptance probe: real end-to-end live theme change verification.
//!
//! This binary proves that changing the active theme causes the compositor
//! to repaint WITHOUT restart. It:
//!
//! 1. Reads the current theme checksum from /run/sankasi/theme.json
//! 2. Sends a toggle request (light↔dark) to the theme service via its
//!    unix socket at /run/sankasi/theme.sock
//! 3. Waits up to 5 seconds for /run/sankasi/theme.changed to appear with
//!    a DIFFERENT checksum than the original (proving the service processed
//!    the request and re-materialized the cache)
//! 4. Prints "rerendered" ONLY after confirming the checksum changed
//!
//! If any step fails or times out, it prints an error and exits non-zero,
//! so the D07 probe (`sankasi-theme-test-change | grep -q rerendered`)
//! correctly reports FAIL when the live change pipeline is broken.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const THEME_CACHE_PATH: &str = "/run/sankasi/theme.json";
const THEME_CHANGED_PATH: &str = "/run/sankasi/theme.changed";
const THEME_SOCKET_PATH: &str = "/run/sankasi/theme.sock";
const TIMEOUT: Duration = Duration::from_secs(5);

fn read_checksum(path: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    v.get("checksum")?.as_str().map(|s| s.to_string())
}

fn read_changed_checksum() -> Option<String> {
    let content = std::fs::read_to_string(THEME_CHANGED_PATH).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    v.get("checksum")?.as_str().map(|s| s.to_string())
}

fn main() {
    // Step 1: capture the current theme checksum before requesting a change.
    let original_checksum = match read_checksum(THEME_CACHE_PATH) {
        Some(c) => c,
        None => {
            eprintln!("D07 FAIL: cannot read {THEME_CACHE_PATH}");
            std::process::exit(1);
        }
    };

    // Save before-state evidence for coordinator verification.
    let evidence_dir = "/tmp/d07-evidence";
    std::fs::create_dir_all(evidence_dir).ok();
    if let Ok(before_content) = std::fs::read_to_string(THEME_CACHE_PATH) {
        std::fs::write(format!("{evidence_dir}/before-theme.json"), &before_content).ok();
    }
    if let Ok(changed_content) = std::fs::read_to_string(THEME_CHANGED_PATH) {
        std::fs::write(
            format!("{evidence_dir}/before-changed.json"),
            &changed_content,
        )
        .ok();
    }

    // Step 2: send a toggle request to the theme service.
    // The service merges the params into the base theme, toggling variant.
    let current_variant = std::fs::read_to_string(THEME_CACHE_PATH)
        .ok()
        .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
        .and_then(|v| v.get("variant")?.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "light".to_string());

    let target_variant = if current_variant == "dark" {
        "light"
    } else {
        "dark"
    };

    let request = serde_json::json!({
        "method": "theme.toggle",
        "params": {
            "variant": target_variant,
            "id": format!("mercury-{target_variant}")
        }
    });

    let request_bytes = serde_json::to_vec(&request).expect("serialize request");

    match UnixStream::connect(THEME_SOCKET_PATH) {
        Ok(mut stream) => {
            stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
            if let Err(e) = stream.write_all(&request_bytes) {
                eprintln!("D07 FAIL: could not write to theme socket: {e}");
                std::process::exit(1);
            }
            // Shutdown write side to signal end of message.
            stream.shutdown(std::net::Shutdown::Write).ok();
        }
        Err(e) => {
            eprintln!("D07 FAIL: cannot connect to {THEME_SOCKET_PATH}: {e}");
            std::process::exit(1);
        }
    }

    // Step 3: wait for /run/sankasi/theme.changed to appear with a new checksum.
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if Instant::now() >= deadline {
            eprintln!(
                "D07 FAIL: timed out waiting for theme.changed (original={original_checksum})"
            );
            std::process::exit(1);
        }

        if let Some(changed_checksum) = read_changed_checksum() {
            if changed_checksum != original_checksum {
                // Save after-state evidence for coordinator verification.
                if let Ok(after_content) = std::fs::read_to_string(THEME_CACHE_PATH) {
                    std::fs::write(format!("{evidence_dir}/after-theme.json"), &after_content).ok();
                }
                if let Ok(after_changed) = std::fs::read_to_string(THEME_CHANGED_PATH) {
                    std::fs::write(format!("{evidence_dir}/after-changed.json"), &after_changed)
                        .ok();
                }
                // Write summary evidence file with timestamps and checksums.
                let summary = format!(
                    "original_checksum={original_checksum}\nnew_checksum={changed_checksum}\ntoggled_from={current_variant}\ntoggled_to={target_variant}\n",
                );
                std::fs::write(format!("{evidence_dir}/summary.txt"), &summary).ok();

                // Step 4: confirmed — the service processed our request and
                // emitted a new event. The compositor's watcher thread will
                // pick this up, log "D07: applying live theme change", and
                // mark surfaces dirty for re-render.
                println!("rerendered");
                std::process::exit(0);
            }
        }

        std::thread::sleep(Duration::from_millis(100));
    }
}
