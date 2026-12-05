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
        }
    }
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
                was_up = up;
                if up && watcher.probe_due(now) {
                    let url = cfg.probe_url.clone();
                    let result = tokio::task::spawn_blocking(move || connectivity::probe(&url, Duration::from_secs(5))).await.unwrap_or(Probe::Unreachable);
                    effects.extend(watcher.on_probe(Instant::now(), result.clone()));
                    last_probe = Some(result);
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
                let derived = if up { presence::derive(true, last_probe.as_ref()) } else { presence::Presence::Offline };
                let _ = presence::write_state(&cfg.runtime_dir, presence::NetworkStatus::new(derived, watcher.warning()));
            }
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
                    let derived = presence::derive(presence::link_up(&cfg.sys_class_net), last_probe.as_ref());
                    let _ = presence::write_state(&cfg.runtime_dir, presence::NetworkStatus::new(derived, watcher.warning()));
                }
                _ => {}
            },
        }
    }
}
