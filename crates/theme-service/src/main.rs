//! Sankasi Theme Service (row 927 — P3)
//!
//! Reads signed theme packages from `/usr/share/sankasi/themes-signed-packages`,
//! applies per-user/tenant overrides from `/var/lib/sankasi/theme-service/overrides`,
//! materializes the active theme to `/run/sankasi/theme.json`, and emits
//! `sankasi.theme.changed` events on the platform bus when the result changes.
//!
//! Boot order: starts as part of sankasi-platform.target. The compositor
//! reads the cache at startup and subscribes to change events for live updates.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::net::UnixListener;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

/// Where a path comes from: the environment variable `var` when set (tests run this binary against temp folders),
/// else the platform path.
fn path_of(var: &str, default: &str) -> String {
    sankasi_env::var(var)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Materialized theme cache path consumed by the compositor.
fn theme_cache_path() -> String {
    path_of("SANKASI_THEME_CACHE", "/run/sankasi/theme.json")
}

/// Directory containing signed theme packages.
fn theme_packages_dir() -> String {
    path_of(
        "SANKASI_THEME_PACKAGES_DIR",
        "/usr/share/sankasi/themes-signed-packages",
    )
}

/// The system themes the deb installs (`default/theme.json`).
fn system_themes_dir() -> String {
    path_of(
        "SANKASI_THEME_SYSTEM_DIR",
        sankasi_theme_service::SYSTEM_THEME_DIR,
    )
}

/// Per-user/tenant override directory.
fn overrides_dir() -> String {
    path_of(
        "SANKASI_THEME_OVERRIDES_DIR",
        "/var/lib/sankasi/theme-service/overrides",
    )
}

/// Unix socket for receiving live change requests (e.g. from sankasi-theme-test-change).
fn theme_socket_path() -> String {
    path_of("SANKASI_THEME_SOCKET", "/run/sankasi/theme.sock")
}

/// Top-level structure written to the theme cache: the whole theme in the schema the compositor reads
/// (sankasi_theme_service::Theme), with the checksum, the time and the glass materials of the package.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterializedTheme {
    #[serde(flatten)]
    theme: sankasi_theme_service::Theme,
    checksum: String,
    generated_at: String,
    glass: serde_json::Value,
}

/// Commands sent to the materialization task.
#[derive(Debug)]
enum RebuildCommand {
    /// A watched file changed; re-read and re-materialize.
    FileChanged(String),
    /// An external client requested a change via the unix socket.
    SocketRequest(serde_json::Value),
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    info!(
        cache = %theme_cache_path(),
        packages = %theme_packages_dir(),
        overrides = %overrides_dir(),
        socket = %theme_socket_path(),
        "sankasi-theme-service starting (row 927, step 2)"
    );

    ensure_runtime_dirs();

    // Channel for rebuild commands from watchers and socket listener.
    let (tx, rx) = mpsc::channel::<RebuildCommand>(32);

    // Initial materialization.
    match materialize_theme(None) {
        Ok(checksum) => {
            info!(checksum = %checksum, "initial theme cache written");
        }
        Err(e) => {
            error!(error = %e, "failed to write initial theme cache");
        }
    }

    // Spawn file watchers (packages + overrides).
    let tx_watch = tx.clone();
    tokio::task::spawn_blocking(move || {
        if let Err(e) = run_file_watchers(tx_watch) {
            error!(error = %e, "file watcher failed");
        }
    });

    // Spawn unix socket listener for live change requests.
    let tx_sock = tx.clone();
    tokio::spawn(async move {
        if let Err(e) = run_socket_listener(tx_sock).await {
            error!(error = %e, "socket listener failed");
        }
    });

    // Main loop: process rebuild commands.
    info!("theme-service running (step 2: watchers + socket listener active)");
    process_rebuild_commands(rx).await;
}

fn ensure_runtime_dirs() {
    let (cache, socket, overrides) = (theme_cache_path(), theme_socket_path(), overrides_dir());
    let cache_dir = Path::new(&cache).parent().unwrap();
    let socket_dir = Path::new(&socket).parent().unwrap();
    for dir in [cache_dir, socket_dir, Path::new(&overrides)] {
        if let Err(e) = std::fs::create_dir_all(dir) {
            warn!(dir = %dir.display(), error = %e, "could not create directory");
        }
    }
    // Clean up stale socket from previous runs.
    let _ = std::fs::remove_file(&socket);
}

/// Process incoming rebuild commands, debouncing rapid file changes.
async fn process_rebuild_commands(mut rx: mpsc::Receiver<RebuildCommand>) {
    let mut pending_override: Option<serde_json::Value> = None;

    while let Some(cmd) = rx.recv().await {
        match cmd {
            RebuildCommand::FileChanged(path) => {
                info!(path = %path, "file change detected, re-materializing");
            }
            RebuildCommand::SocketRequest(value) => {
                info!(request = ?value, "socket request received");
                pending_override = Some(value);
            }
        }

        // Drain any additional commands that arrived within a short window
        // to batch rapid file changes into a single rebuild.
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        while let Ok(extra) = rx.try_recv() {
            match extra {
                RebuildCommand::FileChanged(path) => {
                    info!(path = %path, "additional file change (batched)");
                }
                RebuildCommand::SocketRequest(value) => {
                    pending_override = Some(value);
                }
            }
        }

        // Re-materialize with any pending override.
        match materialize_theme(pending_override.take()) {
            Ok(checksum) => {
                info!(checksum = %checksum, "theme cache updated");
                emit_theme_changed_event(&checksum);
            }
            Err(e) => {
                error!(error = %e, "failed to re-materialize theme cache");
            }
        }
    }

    info!("rebuild command channel closed, shutting down");
}

/// Run filesystem watchers on the theme packages and overrides directories.
fn run_file_watchers(tx: mpsc::Sender<RebuildCommand>) -> Result<(), Box<dyn std::error::Error>> {
    let (notify_tx, notify_rx) = std::sync::mpsc::channel::<notify::Result<Event>>();

    let mut watcher = RecommendedWatcher::new(
        move |res| {
            let _ = notify_tx.send(res);
        },
        notify::Config::default(),
    )?;

    // Watch theme packages directory if it exists.
    let packages = theme_packages_dir();
    let packages_path = Path::new(&packages);
    if packages_path.exists() {
        watcher.watch(packages_path, RecursiveMode::Recursive)?;
        info!(path = %packages_path.display(), "watching theme packages");
    } else {
        warn!(path = %packages_path.display(), "theme packages directory does not exist yet");
    }

    // Watch overrides directory.
    let overrides = overrides_dir();
    let overrides_path = Path::new(&overrides);
    if overrides_path.exists() {
        watcher.watch(overrides_path, RecursiveMode::Recursive)?;
        info!(path = %overrides_path.display(), "watching overrides");
    }

    // Block on notify events (this runs in a spawn_blocking task).
    for res in notify_rx {
        match res {
            Ok(event) => {
                if matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                ) {
                    for path in &event.paths {
                        let path_str = path.display().to_string();
                        if tx
                            .blocking_send(RebuildCommand::FileChanged(path_str))
                            .is_err()
                        {
                            return Ok(());
                        }
                    }
                }
            }
            Err(e) => {
                warn!(error = %e, "watcher error");
            }
        }
    }

    Ok(())
}

/// Listen on a unix socket for JSON-RPC-style change requests.
async fn run_socket_listener(
    tx: mpsc::Sender<RebuildCommand>,
) -> Result<(), Box<dyn std::error::Error>> {
    let socket = theme_socket_path();
    let listener = UnixListener::bind(&socket)?;
    // Desktop clients connect through the unit's Group=sankasi, which is the socket's group; nobody else may.
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o660))?;
    }
    info!(socket = %socket, "listening for change requests");

    loop {
        let (stream, _addr) = listener.accept().await?;
        // S1: a caller the kernel names, with a pidfd, or none at all
        if sankasi_caller_identity::CallerIdentity::of_socket(std::os::fd::AsFd::as_fd(&stream))
            .is_err()
        {
            continue;
        }
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            if let Ok(()) = stream.readable().await {
                let n = match stream.try_read(&mut buf) {
                    Ok(n) if n > 0 => n,
                    _ => return,
                };
                let data = &buf[..n];
                if let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) {
                    let _ = tx.send(RebuildCommand::SocketRequest(value)).await;
                }
            }
        });
    }
}

/// Emit a theme.changed event. In step 2 this writes a marker file that
/// the compositor's subscribe_theme_events() watches. Full D-Bus emission
/// will be added when the platform bus crate is available.
fn emit_theme_changed_event(checksum: &str) {
    let cache = theme_cache_path();
    let event_path = Path::new(&cache).with_file_name("theme.changed");
    let payload = serde_json::json!({
        "event": "sankasi.theme.changed",
        "checksum": checksum,
        "timestamp": now_rfc3339()
    });
    match std::fs::write(
        &event_path,
        serde_json::to_string(&payload).unwrap_or_default(),
    ) {
        Ok(()) => {
            info!(checksum = %checksum, "theme.changed event emitted");
        }
        Err(e) => {
            warn!(error = %e, "failed to write theme.changed event file");
        }
    }
}

/// The theme package to start from: the system default the deb installs
/// (`/usr/share/sankasi/themes/default/theme.json`, which is obsidian-black per design/tokens.json);
/// none means the built-in default (also obsidian-black/obsidian-black). Mercury stays installable
/// but is not the boot default — GD3 expects obsidian-black as the active theme on a fresh system.
fn base_theme() -> Option<serde_json::Value> {
    let candidates = [Path::new(&system_themes_dir())
        .join("default")
        .join("theme.json")];
    for path in candidates {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match serde_json::from_str(&text) {
            Ok(v) => {
                info!(path = %path.display(), "theme base");
                return Some(v);
            }
            Err(e) => warn!(path = %path.display(), error = %e, "theme base unreadable, skipped"),
        }
    }
    info!("no theme package: the built-in default");
    None
}

/// Materialize the active theme, optionally applying an override from a socket request. What is written always
/// parses as the theme schema the compositor reads (owner PC, 6 Nov: the former built-in base did not).
fn materialize_theme(
    override_value: Option<serde_json::Value>,
) -> Result<String, Box<dyn std::error::Error>> {
    let base = base_theme();
    let mut layers: Vec<serde_json::Value> = base.iter().cloned().collect();
    layers.extend(disk_overrides());
    if let Some(ov) = override_value {
        layers.push(ov.get("params").cloned().unwrap_or(ov));
    }
    let materialized = MaterializedTheme {
        theme: sankasi_theme_service::materialize(&layers),
        checksum: String::new(),
        generated_at: now_rfc3339(),
        glass: base
            .as_ref()
            .and_then(|b| b.get("glass").cloned())
            .unwrap_or(serde_json::json!({})),
    };

    let mut json_out = serde_json::to_string_pretty(&materialized)?;
    let checksum = hex::encode(Sha256::digest(json_out.as_bytes()));
    json_out = json_out.replace(
        "\"checksum\": \"\"",
        &format!("\"checksum\": \"{checksum}\""),
    );

    // Atomic write via temp file + rename.
    let cache = theme_cache_path();
    let tmp = format!("{cache}.tmp");
    std::fs::write(&tmp, &json_out)?;
    std::fs::rename(&tmp, &cache)?;

    Ok(checksum)
}

/// The JSON override files of the overrides directory, in name order.
fn disk_overrides() -> Vec<serde_json::Value> {
    let overrides = overrides_dir();
    let overrides_path = Path::new(&overrides);
    if !overrides_path.exists() {
        return Vec::new();
    }
    let mut paths: Vec<_> = match std::fs::read_dir(overrides_path) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect(),
        Err(e) => {
            warn!(error = %e, "cannot read overrides directory");
            return Vec::new();
        }
    };
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        match std::fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<serde_json::Value>(&content) {
                Ok(v) => out.push(v),
                Err(e) => {
                    warn!(path = %path.display(), error = %e, "override file is not JSON, skipped")
                }
            },
            Err(e) => warn!(path = %path.display(), error = %e, "cannot read override file"),
        }
    }
    out
}

/// Returns the current UTC time as an RFC 3339 string.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}
