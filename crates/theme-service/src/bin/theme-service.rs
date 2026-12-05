//! Platform Theme Service binary (row 927).
//!
//! Boot order per owner decision 3 Nov:
//! kernel -> systemd -> sankasi-platform.target -> compositor.
//! This service is PartOf=sankasi-platform.target and starts BEFORE
//! the compositor. It resolves the active theme, writes the cache
//! at /run/sankasi/theme.json, and emits theme.changed events.

use sankasi_theme_service::{resolve_active_theme, theme_hash, write_cache, THEME_CACHE_PATH};
use std::path::Path;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    info!("theme-service starting (row 927)");

    // Resolve and materialize the active theme on boot.
    let theme = resolve_active_theme();
    let hash = theme_hash(&theme);
    info!(
        theme_id = %theme.id,
        variant = %theme.variant,
        hash = %hash,
        "Resolved active theme"
    );

    let cache_path = Path::new(THEME_CACHE_PATH);
    if let Err(e) = write_cache(&theme, cache_path) {
        error!(error = %e, "Failed to write theme cache");
        // Non-fatal: compositor falls back to built-in default.
    }

    // TODO(step 2): subscribe to platform event bus for live changes.
    // For now, keep the process alive so systemd considers the service active.
    // The service will be extended to watch for override file changes and
    // emit theme.changed events via the platform bus (row 926 dependency).
    info!("theme-service ready, waiting for shutdown signal");
    tokio::signal::ctrl_c().await?;
    info!("theme-service shutting down");

    Ok(())
}
