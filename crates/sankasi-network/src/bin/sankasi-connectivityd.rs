//! The session's connectivity watcher: see `sankasi_network::daemon`.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let cfg = sankasi_network::daemon::Config::from_env();
    // no session bus: the state file still works, there is just no notification to offer
    let notifier = sankasi_network::notifier::Notifier::session().await.ok();
    sankasi_network::daemon::run(cfg, notifier).await;
}
