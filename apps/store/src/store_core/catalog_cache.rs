//! BL580: validated catalog downloads, atomic cache replacement and offline fallback.
use super::appstream::AppInfo;
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const MAX_DOWNLOAD: u64 = 32 * 1024 * 1024;
const MAX_XML: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct CatalogStatus {
    pub fetched_at: Option<SystemTime>,
    pub refresh_error: Option<String>,
    pub refreshing: bool,
}

impl CatalogStatus {
    pub fn label(&self, now: SystemTime) -> String {
        let age = self.fetched_at.map(|time| {
            let seconds = now.duration_since(time).unwrap_or_default().as_secs();
            if seconds < 60 {
                "just now".to_string()
            } else if seconds < 3600 {
                format!("{} minutes ago", seconds / 60)
            } else if seconds < 86400 {
                format!("{} hours ago", seconds / 3600)
            } else {
                format!("{} days ago", seconds / 86400)
            }
        });
        let state = if self.refreshing {
            "Refreshing catalog"
        } else if self.refresh_error.is_some() {
            "Using cached catalog"
        } else {
            "Catalog updated"
        };
        match age {
            Some(age) => format!("{state} · last updated {age} · F5 to refresh"),
            None => {
                if self.refreshing {
                    "Refreshing catalog…".into()
                } else {
                    "Catalog unavailable — no cached copy · F5 to retry".into()
                }
            }
        }
    }
}

pub struct CatalogSnapshot {
    pub apps: Vec<AppInfo>,
    pub status: CatalogStatus,
}

#[derive(Clone)]
pub struct CatalogCache {
    pub path: PathBuf,
    pub url: String,
}

impl CatalogCache {
    pub fn system() -> Self {
        Self {
            path: super::flathub::cache_path(),
            url: super::flathub::FLATHUB_APPSTREAM_URL.into(),
        }
    }

    pub fn cached(&self) -> CatalogSnapshot {
        let cached = std::fs::File::open(&self.path).ok().and_then(|file| {
            let fetched_at = file
                .metadata()
                .ok()
                .and_then(|metadata| metadata.modified().ok());
            decode(file).ok().map(|apps| (apps, fetched_at))
        });
        let (apps, fetched_at) = cached.unwrap_or_default();
        CatalogSnapshot {
            apps,
            status: CatalogStatus {
                fetched_at,
                ..Default::default()
            },
        }
    }

    /// Flathub through the `flatpak` command: add the user remote, let flatpak refresh its AppStream, read that file.
    /// Only for the system cache (the one pointed at Flathub); None when flatpak is missing or any step fails, so the
    /// plain download below still runs.
    fn via_flatpak(&self) -> Option<(Vec<AppInfo>, Vec<u8>)> {
        if self.url != super::flathub::FLATHUB_APPSTREAM_URL || !crate::dbus::flatpak_cli::available() {
            return None;
        }
        crate::dbus::flatpak_cli::ensure_flathub().ok()?;
        crate::dbus::flatpak_cli::update_appstream().ok()?;
        let bytes = std::fs::read(crate::dbus::flatpak_cli::appstream_path()).ok()?;
        let apps = decode(bytes.as_slice()).ok()?;
        Some((apps, bytes))
    }

    pub fn refresh(&self) -> CatalogSnapshot {
        match self.via_flatpak().map_or_else(|| self.download(), Ok) {
            Ok((apps, bytes)) => {
                if let Err(error) = self.save(&bytes) {
                    log::warn!("catalog cache write failed: {error}");
                }
                CatalogSnapshot {
                    apps,
                    status: CatalogStatus {
                        fetched_at: Some(SystemTime::now()),
                        ..Default::default()
                    },
                }
            }
            Err(error) => {
                let mut snapshot = self.cached();
                snapshot.status.refresh_error = Some(error);
                snapshot
            }
        }
    }

    fn download(&self) -> Result<(Vec<AppInfo>, Vec<u8>), String> {
        let response = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .get(&self.url)
            .call()
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(MAX_DOWNLOAD + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_DOWNLOAD {
            return Err("catalog download too large".into());
        }
        let apps = decode(bytes.as_slice())?;
        Ok((apps, bytes))
    }

    fn save(&self, bytes: &[u8]) -> std::io::Result<()> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = self.path.with_extension(format!(
            "download-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            std::fs::rename(&temp, &self.path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        result
    }
}

fn decode(reader: impl Read) -> Result<Vec<AppInfo>, String> {
    let mut xml = String::new();
    flate2::read::GzDecoder::new(reader)
        .take(MAX_XML + 1)
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    if xml.len() as u64 > MAX_XML {
        return Err("catalog XML too large".into());
    }
    let apps = super::flathub::parse_flathub_xml_checked(&xml)?;
    if apps.is_empty() {
        return Err("catalog contains no applications".into());
    }
    Ok(apps)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn catalog(version: &str) -> Vec<u8> {
        let xml = format!(
            r#"<components><component type="desktop-application"><id>org.example.Editor</id><name>Editor</name><summary>A fixture editor</summary><pkgname>org.example.Editor</pkgname><version>{version}</version></component></components>"#
        );
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(xml.as_bytes()).unwrap();
        gzip.finish().unwrap()
    }

    pub fn server(responses: Vec<Option<Vec<u8>>>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/catalog.gz", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let (status, body) = response
                    .map(|body| ("200 OK", body))
                    .unwrap_or(("503 Service Unavailable", Vec::new()));
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        (url, thread)
    }

    /// BL4378: like `server`, but serves raw (non-gzip) payloads — the vendor-icon fetch test uses it.
    pub fn raw_server(responses: Vec<Option<Vec<u8>>>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/icon.png", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let body = response.unwrap_or_default();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        (url, thread)
    }

    #[test]
    fn network_toggle_preserves_cached_catalog_then_refreshes_on_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = server(vec![Some(catalog("1")), None, Some(catalog("2"))]);
        let cache = CatalogCache {
            path: dir.path().join("catalog.gz"),
            url,
        };
        assert!(cache.cached().apps.is_empty());
        let online = cache.refresh();
        assert!(online.status.refresh_error.is_none());
        assert_eq!(online.apps[0].version, "1");
        assert_eq!(online.apps[0].source, crate::store_core::AppSource::Flatpak);
        let bytes = std::fs::read(&cache.path).unwrap();
        let modified = std::fs::metadata(&cache.path).unwrap().modified().unwrap();
        let offline = cache.refresh();
        assert_eq!(offline.apps[0].version, "1");
        assert!(offline.status.refresh_error.is_some());
        assert_eq!(offline.status.fetched_at, Some(modified));
        assert_eq!(std::fs::read(&cache.path).unwrap(), bytes);
        let reconnected = cache.refresh();
        assert_eq!(reconnected.apps[0].version, "2");
        assert!(reconnected.status.refresh_error.is_none());
        assert_eq!(cache.cached().apps[0].version, "2");
        server.join().unwrap();
    }

    #[test]
    fn invalid_download_does_not_replace_last_valid_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = server(vec![Some(catalog("1")), Some(b"not gzip".to_vec())]);
        let cache = CatalogCache {
            path: dir.path().join("catalog.gz"),
            url,
        };
        cache.refresh();
        let bytes = std::fs::read(&cache.path).unwrap();
        let fallback = cache.refresh();
        assert!(fallback.status.refresh_error.is_some());
        assert_eq!(fallback.apps[0].version, "1");
        assert_eq!(std::fs::read(&cache.path).unwrap(), bytes);
        server.join().unwrap();
    }

    #[test]
    fn status_reports_cache_age_and_distinguishes_missing_cache() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let mut status = CatalogStatus {
            fetched_at: Some(time),
            refresh_error: Some("offline".into()),
            refreshing: false,
        };
        assert!(status
            .label(time + Duration::from_secs(2 * 86400))
            .contains("2 days ago"));
        status.fetched_at = None;
        assert!(status.label(time).contains("no cached copy"));
    }
}
