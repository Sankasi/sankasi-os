//! BL2488 (the desktop half): after the restart that applied an offline update, a brief "Updates applied" toast appears for 5 seconds,
//! once; an update that did not finish says so and stays until dealt with. The real checker binary reads PackageKit's result file
//! (`SANKASI_OFFLINE_RESULT_FILE` names a fake) at login and posts to a fake notification daemon. (The restart countdown, the Cancel
//! and logind are the Settings tests in `os_update_tests.rs`.)
#[path = "support/notify_env.rs"]
mod notify_env;
use notify_env::{Env, DAY};
use std::fs;

const RESULT_OK: &str = "[PackageKit Offline Update Results]\nSuccess=true\nPackages=libssl3;openssh-client;sudo;\n";

#[test]
fn bl2488_after_the_restart_updates_applied_shows_for_five_seconds_once() {
    let env = Env::new();
    let t0 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    env.set_updates(&[]);
    let result = env.home().join("offline-update-competed");
    fs::write(&result, RESULT_OK).unwrap();
    env.check_with(t0, &[("SANKASI_OFFLINE_RESULT_FILE", result.as_path())]);
    let toasts: Vec<_> = env.notes().into_iter().filter(|n| n["summary"] == "Updates applied").collect();
    assert_eq!(toasts.len(), 1, "one toast: {:?}", env.notes());
    let toast = &toasts[0];
    assert_eq!(toast["expire_timeout"], 5000, "it stays 5 s (5000 ms)");
    assert_eq!(toast["body"], "Updated 3 packages: libssl3, openssh-client, sudo");
    // shown once: the next login with the same result file says nothing more
    env.check_with(t0 + DAY + 3600, &[("SANKASI_OFFLINE_RESULT_FILE", result.as_path())]);
    assert_eq!(env.notes().iter().filter(|n| n["summary"] == "Updates applied").count(), 1);
}

#[test]
fn bl2488_an_update_that_did_not_finish_says_so_and_stays() {
    let env = Env::new();
    let t0 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    env.set_updates(&[]);
    let result = env.home().join("offline-update-competed");
    fs::write(&result, "[PackageKit Offline Update Results]\nSuccess=false\nErrorDetails=no space left on device\n").unwrap();
    env.check_with(t0, &[("SANKASI_OFFLINE_RESULT_FILE", result.as_path())]);
    let note = env.notes().into_iter().find(|n| n["summary"] == "Update did not finish").expect("the failure is reported");
    assert_eq!(note["expire_timeout"], -1, "not a toast: it stays");
    assert!(note["body"].as_str().unwrap().contains("no space left on device"));
}
