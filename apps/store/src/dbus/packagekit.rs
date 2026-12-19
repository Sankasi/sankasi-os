// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Real PackageKit backend using `pkcon` CLI.
//!
//! Uses PackageKit's command-line client (`pkcon`) which handles polkit
//! authentication, transaction progress, and signal parsing internally.
//! This is more reliable than raw D-Bus signal handling in containers
//! and still exercises the real PackageKit stack end-to-end.
//!
//! For production GUI use, a future version will use zbus signal streams
//! directly for real-time progress updates without spawning processes.

use crate::store_core::packagekit::{InstallProgress, LocalDebInfo, PackageKitBackend, PackageSizes, PkError, PkResult, RemoveOptions, RemovePreview, UpdateOutcome};
use async_trait::async_trait;
use std::collections::HashSet;
use std::process::Command;
use std::time::Duration;

const PK_BUS: &str = "org.freedesktop.PackageKit";
const PK_PATH: &str = "/org/freedesktop/PackageKit";
const PK_IFACE: &str = "org.freedesktop.PackageKit";
const PK_TXN_IFACE: &str = "org.freedesktop.PackageKit.Transaction";

/// Real PackageKit backend using pkcon CLI.
pub struct RealPackageKit;

impl RealPackageKit {
 pub fn new() -> PkResult<Self> {
 // Verify pkcon is available
 Command::new("pkcon")
 .arg("--version")
 .output()
 .map_err(|e| PkError::ConnectionError(format!("pkcon not found: {}", e)))?;
 Ok(Self)
 }

 /// Run a pkcon command and return its stdout. Non-zero exit = error.
 fn pkcon(args: &[&str]) -> PkResult<String> {
 let output = Command::new("pkcon")
 .args(args)
 .env("LC_ALL", "C")
 .output()
 .map_err(|e| PkError::ConnectionError(format!("pkcon exec: {}", e)))?;

 if !output.status.success() {
 let stderr = String::from_utf8_lossy(&output.stderr);
 let stdout = String::from_utf8_lossy(&output.stdout);
 return Err(PkError::classify_pkcon_output(&stderr, &stdout));
 }

 Ok(String::from_utf8_lossy(&output.stdout).to_string())
 }

 /// Run `pkcon --plain` and hand each progress report to `on` while it runs (AS3: real progress, not 0 then 100).
 /// Non-zero exit = error, classified from pkcon's own words.
 fn pkcon_progress(args: &[&str], on: &dyn Fn(Option<u8>, String)) -> PkResult<()> {
 use std::io::{BufRead, BufReader, Read};
 let mut child = Command::new("pkcon")
 .arg("--plain")
 .args(args)
 .env("LC_ALL", "C")
 .stdout(std::process::Stdio::piped())
 .stderr(std::process::Stdio::piped())
 .spawn()
 .map_err(|e| PkError::ConnectionError(format!("pkcon exec: {}", e)))?;
 // Drain diagnostics concurrently: a large backend error must not fill stderr
 // and block the process while the UI waits for the next stdout progress line.
 let stderr = child.stderr.take().map(|mut pipe| std::thread::spawn(move || {
     let mut text = String::new();
     pipe.read_to_string(&mut text).map(|_| text)
 }));
 let mut all = String::new();
 if let Some(out) = child.stdout.take() {
 for line in BufReader::new(out).lines().map_while(Result::ok) {
 if let Some((pct, status)) = parse_progress_line(&line) {
 on(pct, status);
 }
 all.push_str(&line);
 all.push('\n');
 }
 }
 let status = child.wait().map_err(|e| PkError::ConnectionError(format!("pkcon wait: {}", e)))?;
 let err = match stderr {
     Some(reader) => reader.join()
         .map_err(|_| PkError::ConnectionError("pkcon diagnostic reader stopped".into()))?
         .map_err(|e| PkError::ConnectionError(format!("pkcon diagnostics: {e}")))?,
     None => String::new(),
 };
 if !status.success() {
 return Err(PkError::classify_pkcon_output(&err, &all));
 }
 Ok(())
 }
}

/// One line of `pkcon --plain` output: "Percentage:\t42" gives a percentage, "Status:\tDownloading" a status word.
pub fn parse_progress_line(line: &str) -> Option<(Option<u8>, String)> {
 let (key, val) = line.split_once(':')?;
 let val = val.trim();
 match key.trim() {
 "Percentage" => val.parse::<u8>().ok().map(|p| (Some(p.min(100)), String::new())),
 "Status" if !val.is_empty() => Some((None, val.to_string())),
 _ => None,
 }
}

#[async_trait]
impl PackageKitBackend for RealPackageKit {
 async fn is_installed(&self, package_name: &str) -> PkResult<bool> {
 // pkcon resolve --filter installed <name> returns package info if installed
 let output = Self::pkcon(&["resolve", "--filter", "installed", package_name])?;
 // Output contains "Installed\t<package_id>" lines when found
 Ok(output.contains("Installed"))
 }

 async fn installed_version(&self, package_name: &str) -> PkResult<Option<String>> {
 let output = Self::pkcon(&["resolve", "--filter", "installed", package_name])?;
 // Parse "Installed\tpackage;version;arch;origin\tsummary" lines
 for line in output.lines() {
 if line.starts_with("Installed") {
 let parts: Vec<&str> = line.split('\t').collect();
 if parts.len() >= 2 {
 // package_id = "name;version;arch;origin"
 let pkg_parts: Vec<&str> = parts[1].split(';').collect();
 if pkg_parts.len() >= 2 {
 return Ok(Some(pkg_parts[1].to_string()));
 }
 }
 }
 }
 Ok(None)
 }

 async fn install(
 &self,
 package_name: &str,
 progress: impl Fn(InstallProgress) + Send + Sync,
 ) -> PkResult<()> {
 progress(InstallProgress {
 percent: Some(0),
 status: "Installing".into(),
 });

 // pkcon install -y <name> handles auth, download, install
 let last = std::sync::Mutex::new(String::from("Installing"));
 Self::pkcon_progress(&["install", "-y", package_name], &|pct, status| {
 let mut l = last.lock().unwrap();
 if !status.is_empty() {
 *l = status;
 }
 progress(InstallProgress { percent: pct.or(Some(0)), status: l.clone() });
 })
 .map_err(|e| match e {
 PkError::NotFound(n) if n.is_empty() => PkError::NotFound(package_name.to_string()),
 other => other,
 })?;

 progress(InstallProgress {
 percent: Some(100),
 status: "Finished".into(),
 });
 Ok(())
 }

 async fn remove(
 &self,
 package_name: &str,
 progress: impl Fn(InstallProgress) + Send + Sync,
 ) -> PkResult<()> {
 progress(InstallProgress {
 percent: Some(0),
 status: "Removing".into(),
 });

 // pkcon remove -y <name> handles auth and removal
 let last = std::sync::Mutex::new(String::from("Removing"));
 Self::pkcon_progress(&["remove", "-y", package_name], &|pct, status| {
 let mut l = last.lock().unwrap();
 if !status.is_empty() {
 *l = status;
 }
 progress(InstallProgress { percent: pct.or(Some(0)), status: l.clone() });
 })
 .map_err(|e| match e {
 PkError::NotFound(n) if n.is_empty() => PkError::NotFound(package_name.to_string()),
 other => other,
 })?;

 progress(InstallProgress {
 percent: Some(100),
 status: "Finished".into(),
 });
 Ok(())
 }

 async fn check_updates(&self) -> PkResult<Vec<(String, String)>> {
 // pkcon get-updates returns lines like:
 // Normal\tpackage;new_version;arch;origin\tsummary
 let output = Self::pkcon(&["get-updates"])?;
 let mut updates = Vec::new();

 for line in output.lines() {
 let parts: Vec<&str> = line.split('\t').collect();
 if parts.len() >= 2 {
 // package_id = "name;version;arch;origin"
 let pkg_parts: Vec<&str> = parts[1].split(';').collect();
 if pkg_parts.len() >= 2 {
 updates.push((
 pkg_parts[0].to_string(),
 pkg_parts[1].to_string(),
 ));
 }
 }
 }

 log::info!("check_updates found {} upgradable packages", updates.len());
 Ok(updates)
 }

 async fn update_all(
 &self,
 progress: impl Fn(InstallProgress) + Send + Sync,
 ) -> PkResult<()> {
 progress(InstallProgress {
 percent: Some(0),
 status: "Updating all packages".into(),
 });

 // Stream the real transaction, retaining the last percentage on status-only
 // signals so a Downloading/Installing transition cannot reset the UI to zero.
 let last = std::sync::Mutex::new((Some(0), String::from("Updating all packages")));
 Self::pkcon_progress(&["update", "-y"], &|pct, status| {
     let mut last = last.lock().unwrap();
     if pct.is_some() { last.0 = pct; }
     if !status.is_empty() { last.1 = status; }
     progress(InstallProgress { percent: last.0, status: last.1.clone() });
 })?;

 progress(InstallProgress {
 percent: Some(100),
 status: "Finished".into(),
 });
 Ok(())
 }

 async fn refresh_cache(&self) -> PkResult<()> {
 // pkcon refresh-cache forces apt update equivalent
 Self::pkcon(&["refresh-cache"])?;
 Ok(())
 }

 async fn set_auto_security_updates(&self, enabled: bool) -> PkResult<()> {
 let value = if enabled { "1" } else { "0" };
 let script = format!(
 "set -e; tmp=$(mktemp); \
 printf '%s\\n' \
 'APT::Periodic::Update-Package-Lists \"{val}\";' \
 'APT::Periodic::Unattended-Upgrade \"{val}\";' \
 > \"$tmp\"; \
 mv \"$tmp\" /etc/apt/apt.conf.d/20auto-upgrades",
 val = value
 );
 let status = tokio::process::Command::new("pkexec")
 .args(["sh", "-c", &script])
 .status()
 .await
 .map_err(|e| PkError::ConnectionError(format!("pkexec spawn: {}", e)))?;
 if !status.success() {
 return Err(PkError::AuthCancelled);
 }
 Ok(())
 }

 async fn is_auto_security_updates_enabled(&self) -> PkResult<bool> {
 tokio::task::spawn_blocking(|| {
 std::fs::read_to_string("/etc/apt/apt.conf.d/20auto-upgrades")
 .map(|c| c.contains("Unattended-Upgrade \"1\""))
 .or_else(|e| {
 if e.kind() == std::io::ErrorKind::NotFound {
 Ok(false)
 } else {
 Err(PkError::ConnectionError(format!(
 "read 20auto-upgrades: {}",
 e
 )))
 }
 })
 })
 .await
 .map_err(|e| PkError::ConnectionError(format!("spawn: {}", e)))?
 }

    async fn cancel(&self) -> PkResult<()> {
        // BL180: send Cancel signal to any active PackageKit transaction.
        // pkcon cancel-all sends SIGTERM to pending transactions; on systems
        // without an active transaction this is a no-op (exit 0).
        let output = Command::new("pkcon")
            .args(["cancel-all"])
            .output()
            .map_err(|e| PkError::ConnectionError(format!("pkcon cancel-all: {}", e)))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // "No transactions" is benign — treat as success.
            if !stderr.contains("No transactions") && !stderr.is_empty() {
                return Err(PkError::TransactionFailed(format!(
                    "cancel failed: {}",
                    stderr.trim()
                )));
            }
        }
        Ok(())
    }

    async fn install_local_deb(
        &self,
        path: &str,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<LocalDebInfo> {
        let info = crate::local_deb::inspect(std::path::Path::new(path))?;

        progress(InstallProgress {
            percent: Some(0),
            status: "Installing local package".into(),
        });

        // PackageKit's pkcon -y explicitly disables polkit interaction, so it
        // can fail before sankasi-polkit-agent receives BeginAuthentication.
        // Use pkexec directly: it preserves the caller's logind subject and
        // presents the normal Sankasi password sheet.
        let out = tokio::process::Command::new("pkexec")
            .args(["apt-get", "-y", "install", "--", path])
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("LC_ALL", "C")
            .output()
            .await
            .map_err(|e| PkError::ConnectionError(format!("pkexec spawn: {e}")))?;
        if !out.status.success() {
            return Err(match out.status.code() {
                Some(126) | Some(127) => PkError::AuthCancelled,
                _ => PkError::classify_pkcon_output(&String::from_utf8_lossy(&out.stderr), &String::from_utf8_lossy(&out.stdout)),
            });
        }

        progress(InstallProgress {
            percent: Some(100),
            status: "Finished".into(),
        });

        Ok(info)
    }

    /// BL2214: apt's own simulation (`apt-get -s`), which is what PackageKit's apt backend resolves with: no privileges, nothing changes.
    async fn simulate_remove(&self, package_name: &str) -> PkResult<RemovePreview> {
        if package_name.is_empty() || package_name.starts_with('-') {
            return Err(PkError::NotFound(package_name.to_string()));
        }
        let out = Command::new("apt-get").args(["-s", "remove", "--auto-remove", package_name]).env("LC_ALL", "C").output().map_err(|e| PkError::ConnectionError(format!("apt-get: {e}")))?;
        if !out.status.success() {
            return Err(PkError::classify_pkcon_output(&String::from_utf8_lossy(&out.stderr), &String::from_utf8_lossy(&out.stdout)));
        }
        let names = parse_apt_removals(&String::from_utf8_lossy(&out.stdout));
        let sizes = installed_sizes(&names);
        let mut removed: Vec<(String, u64)> = names.iter().map(|n| (n.clone(), sizes.get(n).copied().unwrap_or(0))).collect();
        // the app first
        removed.sort_by_key(|(n, _)| n != package_name);
        // dependencies the app has that stay: still needed by something else
        let depends = Command::new("apt-cache").args(["depends", "--installed", "--no-recommends", "--no-suggests", "--no-conflicts", "--no-breaks", "--no-replaces", "--no-enhances", package_name]).env("LC_ALL", "C").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let kept = parse_apt_depends(&depends).into_iter().filter(|d| d != package_name && !names.contains(d)).collect();
        Ok(RemovePreview { removed, kept })
    }

    /// BL2214/BL2215: a plain remove is PackageKit's; autoremove and purge are apt's own flags through polkit (pkexec), because
    /// PackageKit's apt backend has no purge.
    async fn remove_with(
        &self,
        package_name: &str,
        options: RemoveOptions,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<()> {
        if options == RemoveOptions::default() {
            return self.remove(package_name, progress).await;
        }
        if package_name.is_empty() || package_name.starts_with('-') {
            return Err(PkError::NotFound(package_name.to_string()));
        }
        progress(InstallProgress { percent: Some(0), status: "Removing".into() });
        let mut args = vec!["apt-get".to_string(), "-y".into(), if options.purge { "purge".into() } else { "remove".into() }];
        if options.autoremove {
            args.push("--auto-remove".into());
        }
        args.push("--".into());
        args.push(package_name.to_string());
        let out = Command::new("pkexec").args(&args).env("DEBIAN_FRONTEND", "noninteractive").env("LC_ALL", "C").output().map_err(|e| PkError::ConnectionError(format!("pkexec: {e}")))?;
        if !out.status.success() {
            return Err(match out.status.code() {
                Some(126) | Some(127) => PkError::AuthCancelled,
                _ => PkError::classify_pkcon_output(&String::from_utf8_lossy(&out.stderr), &String::from_utf8_lossy(&out.stdout)),
            });
        }
        progress(InstallProgress { percent: Some(100), status: "Finished".into() });
        Ok(())
    }

    /// BL2216: one package at a time through PackageKit; a running package is not aborted (it finishes), the rest stay pending.
    async fn update_packages(
        &self,
        names: &[String],
        cancel: &std::sync::atomic::AtomicBool,
        progress: impl Fn(InstallProgress) + Send + Sync,
    ) -> PkResult<UpdateOutcome> {
        use std::sync::atomic::Ordering;
        let mut out = UpdateOutcome::default();
        for (i, name) in names.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                out.cancelled = true;
                out.pending = names[i..].to_vec();
                return Ok(out);
            }
            progress(InstallProgress { percent: Some((i * 100 / names.len().max(1)) as u8), status: format!("Updating {name}") });
            // BL3465: one package failing does not stop the others; a refused password does (every next one would ask again)
            match Self::pkcon_progress(&["update", "-y", name], &|_, _| {}) {
                Ok(_) => out.updated.push(name.clone()),
                Err(PkError::AuthCancelled) => {
                    out.pending = names[i..].to_vec();
                    return Ok(out);
                }
                Err(e) => out.failed.push((name.clone(), e.user_message())),
            }
        }
        Ok(out)
    }

    /// BL2220: the candidate's sizes from apt, the data PackageKit's apt backend reports.
    async fn package_sizes(&self, package_name: &str) -> PkResult<PackageSizes> {
        match crate::apt_info::apt_show(package_name) {
            Some(i) => Ok(PackageSizes { download: i.download_bytes, installed: i.installed_bytes }),
            None => Err(PkError::NotFound(package_name.to_string())),
        }
    }
}

/// The packages `apt-get -s remove` would remove: its `Remv name [version]` lines.
pub fn parse_apt_removals(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix("Remv ")).filter_map(|l| l.split_whitespace().next()).map(|n| n.split(':').next().unwrap_or(n).to_string()).collect()
}

/// The package names in `apt-cache depends` output (`  Depends: libfoo`).
pub fn parse_apt_depends(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.trim().strip_prefix("Depends:")).map(|n| n.trim().trim_matches(|c| c == '<' || c == '>').split(':').next().unwrap_or("").to_string()).filter(|n| !n.is_empty()).collect()
}

fn installed_sizes(names: &[String]) -> std::collections::HashMap<String, u64> {
    if names.is_empty() {
        return Default::default();
    }
    let out = Command::new("dpkg-query").args(["-W", "-f=${Package} ${Installed-Size}\n"]).args(names).output().ok();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let mut f = l.split_whitespace();
                Some((f.next()?.to_string(), f.next()?.parse::<u64>().ok()? * 1024))
            })
            .collect()
    })
    .unwrap_or_default()
}

/// List all installed packages via PackageKit D-Bus using the correct
/// CreateTransaction flow. Transaction methods must be called on a
/// transaction object path returned by CreateTransaction, NOT on the
/// daemon object at /org/freedesktop/PackageKit.
///
/// Correct flow per PackageKit D-Bus spec:
/// 1. Call CreateTransaction on /org/freedesktop/PackageKit → returns txn path
/// 2. Subscribe to signals on that txn path (AddMatch)
/// 3. Call GetPackages with FILTER_INSTALLED on the txn path
/// 4. Collect Package signals until Finished signal arrives
///
/// Returns Vec of (package_name, version, package_id).
pub async fn list_installed_packages_via_dbus() -> PkResult<Vec<(String, String, String)>> {
 use futures_util::StreamExt;

 let conn = zbus::Connection::system()
 .await
 .map_err(|e| PkError::ConnectionError(format!("D-Bus system bus: {}", e)))?;

 // Step 1: Create a new transaction — returns a unique object path
 let txn_path: zbus::zvariant::OwnedObjectPath = conn
 .call_method(
 Some(PK_BUS),
 PK_PATH,
 Some(PK_IFACE),
 "CreateTransaction",
 &(),
 )
 .await
 .map_err(|e| PkError::ConnectionError(format!("CreateTransaction: {}", e)))?
 .body()
 .deserialize()
 .map_err(|e| PkError::ConnectionError(format!("deserialize txn path: {}", e)))?;

 // Step 2: Subscribe to signals on this transaction BEFORE calling
 // GetPackages so we don't miss any Package signals.
 let rule = format!(
 "type='signal',sender='{}',path='{}'",
 PK_BUS, txn_path
 );
 conn.call_method(
 Some("org.freedesktop.DBus"),
 "/org/freedesktop/DBus",
 Some("org.freedesktop.DBus"),
 "AddMatch",
 &rule,
 )
 .await
 .map_err(|e| PkError::ConnectionError(format!("AddMatch: {}", e)))?;

 // Create a MessageStream to receive signals from this transaction
 let stream = zbus::MessageStream::from(&conn);

 // Step 3: Call GetPackages on the TRANSACTION path with FILTER_INSTALLED.
 // PackageKit filter flags: FILTER_INSTALLED = 1 << 2 = 4
 let filter_installed: u64 = 1 << 2;
 conn.call_method(
 Some(PK_BUS),
 txn_path.as_ref(),
 Some(PK_TXN_IFACE),
 "GetPackages",
 &(filter_installed,),
 )
 .await
 .map_err(|e| PkError::ConnectionError(format!("GetPackages: {}", e)))?;

 // Step 4: Collect Package signals until Finished signal arrives (timeout 60s)
 let mut seen = HashSet::new();
 let mut installed = Vec::new();
 let deadline = tokio::time::Instant::now() + Duration::from_secs(60);

 tokio::pin!(stream);

 loop {
 match tokio::time::timeout_at(deadline, stream.next()).await {
 Ok(Some(Ok(msg))) => {
 let member = msg.header().member()
 .map(|m| m.to_string())
 .unwrap_or_default();
 match member.as_str() {
 "Package" => {
 // Package signal body: (u32 info, String package_id, String summary)
 if let Ok((_info, pkg_id, _summary)) =
 msg.body().deserialize::<(u32, String, String)>()
 {
 if seen.insert(pkg_id.clone()) {
 // Parse "name;version;arch;data" format
 let parts: Vec<&str> = pkg_id.split(';').collect();
 if parts.len() >= 2 {
 installed.push((
 parts[0].to_string(),
 parts[1].to_string(),
 pkg_id,
 ));
 }
 }
 }
 }
 "Finished" | "ErrorCode" => break,
 _ => {}
 }
 }
 Ok(Some(Err(e))) => {
 return Err(PkError::ConnectionError(format!("signal receive: {}", e)));
 }
 Ok(None) => break, // stream ended
 Err(_) => break, // timeout
 }
 }

 // Clean up match rule
 let _ = conn
 .call_method(
 Some("org.freedesktop.DBus"),
 "/org/freedesktop/DBus",
 Some("org.freedesktop.DBus"),
 "RemoveMatch",
 &rule,
 )
 .await;

 log::info!(
 "list_installed_packages_via_dbus: collected {} installed packages",
 installed.len()
 );
 Ok(installed)
}

/// Synchronous entry point for startup use. Blocks on a tokio runtime.
/// Falls back to pkcon if D-Bus is unavailable.
pub fn list_installed_packages_sync() -> PkResult<Vec<(String, String, String)>> {
 // BL9366 (infra/pkcon-leak-in-tests): tests must never spawn the real
 // pkcon or build a tokio runtime for D-Bus — they exhaust system resources
 // when hundreds of test cases each launch child processes. Production code
 // uses new_for_test() which skips this path; this guard catches any test
 // that accidentally calls StoreState::new().
 #[cfg(test)]
 {
 return Ok(Vec::new());
 }
 #[cfg(not(test))]
 {
 // Try D-Bus first via a temporary runtime
 let rt = tokio::runtime::Builder::new_current_thread()
 .enable_all()
 .build()
 .map_err(|e| PkError::ConnectionError(format!("tokio runtime: {}", e)))?;

 return match rt.block_on(list_installed_packages_via_dbus()) {
 Ok(pkgs) if !pkgs.is_empty() => Ok(pkgs),
 Ok(_) => {
 // D-Bus returned empty — fall back to pkcon
 log::warn!("D-Bus GetPackages returned empty; falling back to pkcon");
 list_installed_packages_pkcon()
 }
 Err(e) => {
 log::warn!("D-Bus GetPackages failed ({}); falling back to pkcon", e.user_message());
 list_installed_packages_pkcon()
 }
 };
 }
 #[cfg(test)]
 Ok(Vec::new())
}

/// Fallback: list installed packages via pkcon CLI.
fn list_installed_packages_pkcon() -> PkResult<Vec<(String, String, String)>> {
 let output = RealPackageKit::pkcon(&["get-packages", "--filter", "installed"])?;
 let mut installed = Vec::new();

 for line in output.lines() {
 let parts: Vec<&str> = line.split('\t').collect();
 if parts.len() >= 2 && (parts[0] == "Installed" || parts[0].contains("Installed")) {
 let pkg_id = parts[1].to_string();
 let pkg_parts: Vec<&str> = pkg_id.split(';').collect();
 if pkg_parts.len() >= 2 {
 installed.push((
 pkg_parts[0].to_string(),
 pkg_parts[1].to_string(),
 pkg_id,
 ));
 }
 }
 }

 Ok(installed)
}

/// Async wrapper for list_installed_packages.
pub async fn list_installed_packages(_pk: &RealPackageKit) -> PkResult<Vec<(String, String, String)>> {
 list_installed_packages_via_dbus().await
}

/// BL181: Synchronous entry point for querying pending updates via pkcon.
/// Returns Vec of (package_name, new_version, installed_version).
/// Used at StoreState init to populate the Updates tab with real data.
/// Times out after 5 seconds to avoid blocking startup or test init.
pub fn get_updates_sync() -> PkResult<Vec<(String, String, String)>> {
 // BL9366 (reopened): tests must never spawn the real pkcon — orphaned
 // get-packages processes accumulated on the build host within minutes of test runs.
 #[cfg(test)]
 {
 return Ok(Vec::new());
 }
 #[cfg(not(test))]
 {
 let child = std::process::Command::new("pkcon")
 .args(["get-updates"])
 .env("LC_ALL", "C")
 .stdout(std::process::Stdio::piped())
 .stderr(std::process::Stdio::piped())
 .spawn()
 .map_err(|e| PkError::ConnectionError(format!("pkcon spawn: {}", e)))?;

 // Wait with a 5-second timeout to avoid blocking on slow/unavailable PackageKit
 let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
 let mut child = child;
 loop {
 match child.try_wait() {
 Ok(Some(status)) => {
 if !status.success() {
 let mut stderr = String::new();
 if let Some(mut e) = child.stderr.take() {
 use std::io::Read;
 let _ = e.read_to_string(&mut stderr);
 }
 return Err(PkError::classify_pkcon_output(&stderr, ""));
 }
 let mut stdout = String::new();
 if let Some(mut o) = child.stdout.take() {
 use std::io::Read;
 let _ = o.read_to_string(&mut stdout);
 }
 return parse_get_updates_output(&stdout);
 }
 Ok(None) => {
 if std::time::Instant::now() >= deadline {
 let _ = child.kill();
 log::warn!("get_updates_sync: pkcon timed out after 5s");
 return Ok(Vec::new());
 }
 std::thread::sleep(std::time::Duration::from_millis(50));
 }
 Err(e) => return Err(PkError::ConnectionError(format!("pkcon wait: {}", e))),
 }
 }
 } // end #[cfg(not(test))]
}

fn parse_get_updates_output(output: &str) -> PkResult<Vec<(String, String, String)>> {
 let mut updates = Vec::new();

 for line in output.lines() {
 let parts: Vec<&str> = line.split('\t').collect();
 if parts.len() >= 2 {
 // pkcon get-updates output: "Normal\tpackage;new_version;arch;origin\tsummary"
 // or sometimes just "package;new_version;arch;origin"
 let pkg_id = if parts[0] == "Normal" || parts[0] == "Important" || parts[0] == "Security" {
 parts.get(1).unwrap_or(&"")
 } else {
 parts[0]
 };
 let pkg_parts: Vec<&str> = pkg_id.split(';').collect();
 if pkg_parts.len() >= 2 {
 let name = pkg_parts[0].to_string();
 let new_version = pkg_parts[1].to_string();
 // Installed version not directly available from get-updates;
 // we'd need a separate resolve call. Use empty string as placeholder.
 updates.push((name, new_version, String::new()));
 }
 }
 }

 log::info!("get_updates_sync: found {} pending updates", updates.len());
 Ok(updates)
}

#[cfg(test)]
mod progress_tests {
 use super::parse_progress_line;

 #[test]
 fn plain_progress_lines_parse() {
 assert_eq!(parse_progress_line("Percentage:\t42"), Some((Some(42), String::new())));
 assert_eq!(parse_progress_line("Percentage:\t999"), None);
 assert_eq!(parse_progress_line("Status:\tDownloading"), Some((None, "Downloading".into())));
 assert_eq!(parse_progress_line("Transaction:\tInstalling"), None);
 assert_eq!(parse_progress_line("no colon"), None);
 }

 #[test]
 fn local_deb_install_uses_interactive_pkexec_not_pkcon_y() {
     let src = include_str!("packagekit.rs");
     assert!(src.contains("Command::new(\"pkexec\")"));
     assert!(src.contains(".args([\"apt-get\", \"-y\", \"install\", \"--\", path])"));
     assert!(!src.contains("pkcon_progress(&[\"install-local\", \"-y\""));
 }
}
