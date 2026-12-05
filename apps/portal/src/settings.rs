//! `org.freedesktop.impl.portal.Settings`: the namespace `org.freedesktop.appearance` (color-scheme, accent-color,
//! contrast) follows Sankasi's theme live. The source is the person's `desktop.json` (Settings writes it): `theme_mode`
//! ("dark" / "light"), `accent_colour` ("#RRGGBB") and `increased_contrast`. The file is looked at twice a second (a stat),
//! and a change is announced with `SettingChanged`, so a browser or a GTK app re-themes without a restart.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zbus::interface;
use zbus::object_server::SignalContext;
use zbus::zvariant::{OwnedValue, Value};

pub const APPEARANCE: &str = "org.freedesktop.appearance";

/// What the appearance namespace holds now.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    /// 0 no preference, 1 prefer dark, 2 prefer light
    pub color_scheme: u32,
    /// accent colour as sRGB 0..1
    pub accent: (f64, f64, f64),
    /// 0 no preference, 1 higher contrast
    pub contrast: u32,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance { color_scheme: 1, accent: parse_hex("#3569BD").unwrap(), contrast: 0 }
    }
}

/// "#RRGGBB" (or without #) as sRGB floats.
pub fn parse_hex(s: &str) -> Option<(f64, f64, f64)> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|b| b as f64 / 255.0);
    Some((v(0)?, v(2)?, v(4)?))
}

impl Appearance {
    /// The appearance a desktop.json text says. Missing or bad values keep the defaults; "auto" or an unknown mode is
    /// "no preference".
    pub fn from_desktop_json(text: &str) -> Appearance {
        let mut a = Appearance::default();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return a };
        if let Some(mode) = v.get("theme_mode").and_then(|m| m.as_str()) {
            a.color_scheme = match mode {
                "dark" => 1,
                "light" => 2,
                _ => 0,
            };
        }
        if let Some(c) = v.get("accent_colour").and_then(|c| c.as_str()).and_then(parse_hex) {
            a.accent = c;
        }
        if let Some(b) = v.get("increased_contrast").and_then(|c| c.as_bool()) {
            a.contrast = b as u32;
        }
        a
    }

    fn entries(&self) -> Vec<(&'static str, OwnedValue)> {
        vec![
            ("color-scheme", owned(Value::from(self.color_scheme))),
            ("accent-color", owned(Value::from(self.accent))),
            ("contrast", owned(Value::from(self.contrast))),
        ]
    }
}

fn owned(v: Value<'_>) -> OwnedValue {
    OwnedValue::try_from(v).expect("a plain value")
}

/// Whether a namespace filter of ReadAll (exact, or a prefix glob "org.freedesktop.*", or empty for all) matches.
pub fn namespace_matches(filters: &[String], ns: &str) -> bool {
    filters.is_empty()
        || filters.iter().any(|f| {
            if f.is_empty() || f == "*" {
                true
            } else if let Some(p) = f.strip_suffix(".*").or_else(|| f.strip_suffix('*')) {
                ns.starts_with(p)
            } else {
                f == ns
            }
        })
}

pub struct SettingsImpl {
    pub(crate) state: Arc<Mutex<Appearance>>,
}

#[interface(name = "org.freedesktop.impl.portal.Settings")]
impl SettingsImpl {
    async fn read_all(&self, namespaces: Vec<String>) -> HashMap<String, HashMap<String, OwnedValue>> {
        let mut out = HashMap::new();
        if namespace_matches(&namespaces, APPEARANCE) {
            let a = self.state.lock().unwrap().clone();
            out.insert(APPEARANCE.to_string(), a.entries().into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        }
        out
    }

    async fn read(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
        if namespace == APPEARANCE {
            let a = self.state.lock().unwrap().clone();
            if let Some((_, v)) = a.entries().into_iter().find(|(k, _)| *k == key) {
                return Ok(v);
            }
        }
        Err(zbus::fdo::Error::Failed("Requested setting not found".into()))
    }

    #[zbus(signal)]
    pub async fn setting_changed(ctxt: &SignalContext<'_>, namespace: &str, key: &str, value: Value<'_>) -> zbus::Result<()>;

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

/// Where the person's desktop.json is: `SANKASI_DESKTOP_JSON`, else `~/.config/sankasi/desktop.json`.
pub fn desktop_json_path() -> PathBuf {
    if let Some(p) = std::env::var_os("SANKASI_DESKTOP_JSON") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join(".config/sankasi/desktop.json")
}

pub fn read_appearance(path: &std::path::Path) -> Appearance {
    std::fs::read_to_string(path).map(|t| Appearance::from_desktop_json(&t)).unwrap_or_default()
}

/// Watch the file and announce each changed value. Runs until the connection is dropped.
pub async fn watch(conn: zbus::Connection, path: PathBuf, state: Arc<Mutex<Appearance>>, every: std::time::Duration) {
    let mut last_stamp: Option<(std::time::SystemTime, u64)> = None;
    loop {
        tokio::time::sleep(every).await;
        let stamp = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok().map(|t| (t, m.len())));
        if stamp == last_stamp {
            continue;
        }
        last_stamp = stamp;
        let now = read_appearance(&path);
        let before = std::mem::replace(&mut *state.lock().unwrap(), now.clone());
        if before == now {
            continue;
        }
        let Ok(ctxt) = SignalContext::new(&conn, "/org/freedesktop/portal/desktop") else { continue };
        for ((k, old), (_, new)) in before.entries().into_iter().zip(now.entries()) {
            if old != new {
                let _ = SettingsImpl::setting_changed(&ctxt, APPEARANCE, k, Value::from(new)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_json_maps_to_the_appearance_namespace() {
        let a = Appearance::from_desktop_json(r##"{"theme_mode":"light","accent_colour":"#FF8000","increased_contrast":true}"##);
        assert_eq!(a.color_scheme, 2);
        assert_eq!(a.contrast, 1);
        assert!((a.accent.0 - 1.0).abs() < 1e-9 && (a.accent.1 - 128.0 / 255.0).abs() < 1e-9 && a.accent.2 == 0.0);
        assert_eq!(Appearance::from_desktop_json(r#"{"theme_mode":"dark"}"#).color_scheme, 1);
        assert_eq!(Appearance::from_desktop_json(r#"{"theme_mode":"auto"}"#).color_scheme, 0);
        assert_eq!(Appearance::from_desktop_json("not json"), Appearance::default());
        assert_eq!(Appearance::from_desktop_json(r#"{"accent_colour":"red"}"#).accent, Appearance::default().accent);
    }

    #[test]
    fn namespace_filters_follow_the_spec() {
        let f = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(namespace_matches(&f(&[]), APPEARANCE));
        assert!(namespace_matches(&f(&["org.freedesktop.appearance"]), APPEARANCE));
        assert!(namespace_matches(&f(&["org.freedesktop.*"]), APPEARANCE));
        assert!(!namespace_matches(&f(&["org.gnome.*"]), APPEARANCE));
        assert!(!namespace_matches(&f(&["org.freedesktop.other"]), APPEARANCE));
    }
}
