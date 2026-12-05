//! BL34 helper: resolve a package name to its first unique package-id via
//! PackageKit D-Bus, subscribing to transaction signals (Package/Finished)
//! that `gdbus call` cannot capture.
//!
//! Usage: `sankasi-store --pk-resolve <name> [--filter installed|none]`
//! Prints the first unique package-id to stdout and exits 0, or prints
//! nothing and exits 1 if no match is found.
//!
//! This exercises the real PackageKit D-Bus path (CreateTransaction →
//! Resolve → subscribe to Package signals → collect results on Finished)
//! and de-duplicates identical package-ids that the test machine returns for some packages.

use std::collections::HashSet;
use std::time::Duration;
use zbus::MessageStream;
use futures_util::StreamExt;

const PK_BUS: &str = "org.freedesktop.PackageKit";
const PK_PATH: &str = "/org/freedesktop/PackageKit";
const PK_IFACE: &str = "org.freedesktop.PackageKit";
const PK_TXN_IFACE: &str = "org.freedesktop.PackageKit.Transaction";

/// Resolve a package name via PackageKit D-Bus and return the first unique
/// package-id. Uses zbus MessageStream to subscribe to transaction signals
/// (Package/Finished) that carry the resolved package-id strings.
pub async fn resolve(name: &str, filter: &str) -> Result<Option<String>, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| format!("D-Bus system bus: {}", e))?;

    // Create a new transaction
    let txn_path: zbus::zvariant::OwnedObjectPath = conn
        .call_method(
            Some(PK_BUS),
            PK_PATH,
            Some(PK_IFACE),
            "CreateTransaction",
            &(),
        )
        .await
        .map_err(|e| format!("CreateTransaction: {}", e))?
        .body()
        .deserialize()
        .map_err(|e| format!("deserialize txn path: {}", e))?;

    // Subscribe to signals on this transaction BEFORE calling Resolve
    // so we don't miss any Package signals.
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
    .map_err(|e| format!("AddMatch: {}", e))?;

    // Create a MessageStream to receive signals from this transaction
    let stream = MessageStream::from(&conn);

    // Map filter string to PackageKit filter enum value
    let filter_val: u64 = match filter {
        "installed" => 1 << 2, // FILTER_INSTALLED
        _ => 0,                // FILTER_NONE
    };

    // Call Resolve — this triggers Package signals asynchronously
    let pk_names: Vec<String> = vec![name.to_string()];
    conn.call_method(
        Some(PK_BUS),
        txn_path.as_ref(),
        Some(PK_TXN_IFACE),
        "Resolve",
        &(filter_val, pk_names),
    )
    .await
    .map_err(|e| format!("Resolve call: {}", e))?;

    // Collect Package signals until Finished signal arrives (timeout 30s)
    let mut seen = HashSet::new();
    let mut first_id: Option<String> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);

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
                            if seen.insert(pkg_id.clone()) && first_id.is_none() {
                                first_id = Some(pkg_id);
                            }
                        }
                    }
                    "Finished" | "ErrorCode" => break,
                    _ => {}
                }
            }
            Ok(Some(Err(e))) => return Err(format!("signal receive: {}", e)),
            Ok(None) => break, // stream ended
            Err(_) => break,   // timeout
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

    Ok(first_id)
}

/// Synchronous entry point for CLI use. Blocks on the tokio runtime.
pub fn resolve_sync(name: &str, filter: &str) -> Result<Option<String>, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {}", e))?;
    rt.block_on(resolve(name, filter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_returns_error_without_dbus() {
        // In a test environment without a running D-Bus system bus,
        // resolve should return an error rather than panicking.
        let result = resolve_sync("nonexistent-package-xyz", "none");
        assert!(
            result.is_err() || result.unwrap().is_none(),
            "resolve without D-Bus should fail gracefully or return None"
        );
    }
}