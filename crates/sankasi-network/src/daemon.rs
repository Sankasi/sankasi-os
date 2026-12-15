//! The session's connectivity watcher (BL2558, BL2569): probes on the interval (at once when a link comes up), keeps the portal state,
//! offers the login page through a notification, and publishes `sankasi/network-state` in the runtime directory for the top bar.
use crate::{
    connectivity::{self, Effect, PortalWatcher, Probe},
    notifier::{Event, Notifier},
    portal, presence,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct Config {
    pub probe_url: String,
    pub runtime_dir: PathBuf,
    /// Normally `/sys/class/net`.
    pub sys_class_net: PathBuf,
    pub interval: Duration,
    /// How often the loop looks at the link and the clock.
    pub tick: Duration,
    /// The program that opens the login page (`xdg-open`).
    pub opener: std::ffi::OsString,
    /// BL9788: the nmcli binary whose fresh connectivity check gates the warning.
    pub nmcli: PathBuf,
    /// BL9788: the DNS and route files whose change asks for a fresh check.
    pub resolv_conf: PathBuf,
    pub proc_route: PathBuf,
}

impl Config {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        Self {
            probe_url: std::env::var("SANKASI_PROBE_URL").unwrap_or_else(|_| connectivity::PROBE_URL.to_string()),
            runtime_dir: var("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| "/tmp".into()),
            sys_class_net: var("SANKASI_SYS_CLASS_NET").map(PathBuf::from).unwrap_or_else(|| "/sys/class/net".into()),
            interval: var("SANKASI_PROBE_INTERVAL_MS")
                .and_then(|v| v.to_str()?.parse().ok())
                .map(Duration::from_millis)
                .unwrap_or(connectivity::PROBE_INTERVAL),
            tick: Duration::from_millis(500),
            opener: "xdg-open".into(),
            nmcli: var("SANKASI_NMCLI").map(PathBuf::from).unwrap_or_else(|| "nmcli".into()),
            resolv_conf: var("SANKASI_RESOLV_CONF").map(PathBuf::from).unwrap_or_else(|| "/etc/resolv.conf".into()),
            proc_route: var("SANKASI_PROC_ROUTE").map(PathBuf::from).unwrap_or_else(|| "/proc/net/route".into()),
        }
    }
}

/// BL9788: cheap fingerprint of the DNS and default-route configuration, read from
/// files (no subprocess): a change in either asks for a fresh NM connectivity check.
fn net_fingerprint(resolv: &std::path::Path, route: &std::path::Path) -> (Vec<u8>, Vec<u8>) {
    (std::fs::read(resolv).unwrap_or_default(), std::fs::read(route).unwrap_or_default())
}

/// BL9867: say so when NetworkManager's connectivity, state or main connection changes. Without a system bus the checks by time remain.
async fn nm_changes(tx: tokio::sync::mpsc::UnboundedSender<()>) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let conn = zbus::Connection::system().await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.NetworkManager")?
        .path("/org/freedesktop/NetworkManager")?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, None).await?;
    while let Some(msg) = signals.next().await {
        let msg = msg?;
        let body = msg.body();
        let Ok((_, changed, _)) = body.deserialize::<(&str, std::collections::HashMap<&str, zbus::zvariant::Value>, Vec<&str>)>() else { continue };
        if ["Connectivity", "State", "PrimaryConnection"].iter().any(|k| changed.contains_key(k)) && tx.send(()).is_err() {
            break;
        }
    }
    Ok(())
}

pub async fn run(cfg: Config, notifier: Option<Notifier>) {
    let notifier = notifier.map(std::sync::Arc::new);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    if let Some(n) = &notifier {
        let (n, tx) = (n.clone(), tx.clone());
        tokio::spawn(async move {
            let _ = n.forward_events(tx).await;
        });
    }
    let mut watcher = PortalWatcher::with_interval(Instant::now(), cfg.interval);
    let mut shown: Option<(u32, String)> = None;
    let mut last_probe: Option<Probe> = None;
    let mut was_up = false;
    // BL9788: NM's verdict, when it was last freshly checked, and the DNS/route
    // fingerprint that check was taken at. While a warning is up the check repeats
    // every 5 s so a recovered network clears the mark promptly; at rest every 60 s.
    let mut nm: Option<connectivity::NmConnectivity> = None;
    let mut last_nm = Instant::now() - Duration::from_secs(60);
    let mut fingerprint = net_fingerprint(&cfg.resolv_conf, &cfg.proc_route);
    let (nm_tx, mut nm_rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(nm_changes(nm_tx));
    let mut nm_changed = false;
    let mut ticker = tokio::time::interval(cfg.tick);
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let now = Instant::now();
                let up = presence::link_up(&cfg.sys_class_net);
                let mut effects = Vec::new();
                if up && !was_up {
                    effects.extend(watcher.link_changed(now));
                }
                let link_changed = up != was_up;
                was_up = up;
                let mut probe_changed = false;
                if up && watcher.probe_due(now) {
                    let url = cfg.probe_url.clone();
                    // BL9794: the shipped endpoint falls back automatically when
                    // unreachable; a SANKASI_PROBE_URL override probes exactly itself.
                    let result = tokio::task::spawn_blocking(move || {
                        if url == connectivity::PROBE_URL {
                            connectivity::probe_with_fallback(Duration::from_secs(5))
                        } else {
                            connectivity::probe(&url, Duration::from_secs(5))
                        }
                    }).await.unwrap_or(Probe::Unreachable);
                    effects.extend(watcher.on_probe(Instant::now(), result.clone()));
                    probe_changed = last_probe.as_ref() != Some(&result);
                    last_probe = Some(result);
                }
                // BL9788: fresh NM connectivity check every 60 s (5 s while a warning
                // is up), on link/DNS/route changes, on a probe verdict change, and to
                // confirm a failing probe before it may warn against NM's "full".
                let fp = net_fingerprint(&cfg.resolv_conf, &cfg.proc_route);
                let warning_up = !matches!(nm, Some(connectivity::NmConnectivity::Full) | Some(connectivity::NmConnectivity::Unknown) | None);
                let nm_due = now.duration_since(last_nm) >= Duration::from_secs(if warning_up { 5 } else { 60 })
                    || fp != fingerprint
                    || link_changed
                    || std::mem::take(&mut nm_changed)
                    || probe_changed
                    || (matches!(last_probe, Some(Probe::Unreachable) | Some(Probe::DnsFailure)) && nm == Some(connectivity::NmConnectivity::Full));
                if nm_due {
                    let nmcli = cfg.nmcli.clone();
                    nm = tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || connectivity::nm_connectivity_check(&nmcli)))
                        .await
                        .ok()
                        .and_then(|r| r.ok())
                        .flatten();
                    last_nm = now;
                    fingerprint = fp;
                }
                for e in effects {
                    match e {
                        Effect::OpenLoginWindow { url } => {
                            if let Some(n) = &notifier {
                                if let Ok(id) = n.show_login(&url).await {
                                    shown = Some((id, url));
                                }
                            }
                        }
                        Effect::CloseLoginWindow => {
                            if let (Some(n), Some((id, _))) = (&notifier, shown.take()) {
                                let _ = n.close(id).await;
                            }
                        }
                        Effect::Warning(_) => {}
                    }
                }
                let derived = presence::derive_gated(up, nm, last_probe.as_ref());
                let _ = presence::write_state(&cfg.runtime_dir, presence::NetworkStatus::new(derived, watcher.warning()));
            }
            // read at the next tick: several come together
            Some(()) = nm_rx.recv() => nm_changed = true,
            Some(event) = rx.recv() => match event {
                Event::Action { id, key } if key == portal::ACTION_KEY && shown.as_ref().is_some_and(|(s, _)| *s == id) => {
                    if let Some((_, url)) = &shown {
                        let _ = portal::open_login_page(url, &cfg.opener);
                    }
                }
                // dismissed or used: the login window is gone; without a login the warning stays
                Event::Closed { id } if shown.as_ref().is_some_and(|(s, _)| *s == id) => {
                    shown = None;
                    watcher.on_window_closed();
                    let derived = presence::derive_gated(presence::link_up(&cfg.sys_class_net), nm, last_probe.as_ref());
                    let _ = presence::write_state(&cfg.runtime_dir, presence::NetworkStatus::new(derived, watcher.warning()));
                }
                _ => {}
            },
        }
    }
}
