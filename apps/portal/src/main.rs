//! xdg-desktop-portal-sankasi: the Sankasi backend of xdg-desktop-portal (see lib.rs).
use anyhow::Result;
use sankasi_portal::{serve, Config};

#[tokio::main]
async fn main() -> Result<()> {
    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }
    let conn = zbus::connection::Connection::session().await?;
    let _server = serve(&conn, Config::from_env()).await?;
    log::info!("xdg-desktop-portal-sankasi running on the session bus");
    tokio::signal::ctrl_c().await?;
    Ok(())
}
