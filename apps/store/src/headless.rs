//! BL3468: `sankasi-store --update-all`: the Store's Update All without a window, started by the update notification's "Update All" button.
//! The package manager and the notification are parameters, so the tests run it on the fake PackageKit.

use crate::store_core::packagekit::{PackageKitBackend, UpdateOutcome};
use std::sync::atomic::AtomicBool;

pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|a| a == "--update-all")
}

/// Update `names` one by one (a failure does not stop the rest, as in the window) and say how it went through `notify(title, body)`.
pub async fn update_all(pk: &impl PackageKitBackend, names: &[String], notify: &dyn Fn(&str, &str)) -> Result<UpdateOutcome, String> {
    if names.is_empty() {
        notify("Everything is up to date", "No updates are waiting.");
        return Ok(UpdateOutcome::default());
    }
    let cancel = AtomicBool::new(false);
    let outcome = pk.update_packages(names, &cancel, |_| {}).await.map_err(|e| e.user_message())?;
    notify("Updates finished", &outcome.summary());
    Ok(outcome)
}

/// The real run: what apt lists as upgradable, through PackageKit; the exit status is 0 unless it could not run at all.
pub fn run() -> i32 {
    let names: Vec<String> = sankasi_updates::read_upgradable().unwrap_or_default().into_iter().map(|i| i.package).collect();
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("sankasi-store: {e}");
            return 1;
        }
    };
    rt.block_on(async {
        let pk = match crate::dbus::packagekit::RealPackageKit::new() {
            Ok(pk) => pk,
            Err(e) => {
                eprintln!("sankasi-store: {}", e.user_message());
                return 1;
            }
        };
        let post = |title: &str, body: &str| {
            let _ = sankasi_updates::notify::post("Store", "system-software-update", title, body, &[]);
        };
        match update_all(&pk, &names, &post).await {
            Ok(o) if o.failed.is_empty() => 0,
            Ok(_) => 1,
            Err(e) => {
                eprintln!("sankasi-store: {e}");
                post("Updates failed", &e);
                1
            }
        }
    })
}
