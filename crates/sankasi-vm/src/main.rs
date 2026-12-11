//! BL5271 + BL5273: sankasi-vm daemon — serves the org.sankasi.VirtualMachines
//! D-Bus interface on the session bus, managing QEMU/KVM Windows VMs with
//! Coherence mode (RemoteApp/RAIL) support.

use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("sankasi_vm=info".parse()?))
        .init();

    tracing::info!("BL5273: sankasi-vm starting (with Coherence mode)");

    // Check KVM availability at startup and log a warning if absent.
    match sankasi_vm::backend::check_kvm() {
        Ok(()) => tracing::info!("BL5271: KVM hardware acceleration available"),
        Err(e) => tracing::warn!("BL5271: {e}"),
    }

    let manager = Arc::new(sankasi_vm::backend::VmManager::new().await?);
    let coherence = Arc::new(sankasi_vm::coherence::CoherenceManager::new());
    let conn = sankasi_vm::dbus::serve(manager, coherence).await?;

    tracing::info!("BL5273: serving on {:?}", conn.unique_name());

    // Run until the connection is closed or the process is signalled.
    tokio::signal::ctrl_c().await?;
    tracing::info!("BL5273: shutting down");
    Ok(())
}