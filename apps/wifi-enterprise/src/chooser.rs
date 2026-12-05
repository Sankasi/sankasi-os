//! The file chooser buttons: the person's file through the desktop portal's FileChooser (org.freedesktop.portal.FileChooser.OpenFile on the
//! session bus), the same chooser every app gets.
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, Proxy};

/// `file:///a/b%20c` into `/a/b c`.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

/// Ask for one file. `None`: cancelled, or no portal.
pub fn choose(title: &str) -> Option<PathBuf> {
    let title = title.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
        rt.block_on(async move {
            let conn = Connection::session().await.ok()?;
            let portal = Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser").await.ok()?;
            // the answer is a Response signal on the request object the call returns: listen on all of them before asking
            let request = Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.DBus.Properties").await.ok()?;
            let _ = request;
            let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.freedesktop.portal.Request").ok()?.member("Response").ok()?.build();
            let mut responses = zbus::MessageStream::for_match_rule(rule, &conn, None).await.ok()?;
            let options: HashMap<&str, Value<'_>> = HashMap::new();
            let _handle: zbus::zvariant::OwnedObjectPath = portal.call("OpenFile", &("", title.as_str(), options)).await.ok()?;
            let m = tokio::time::timeout(std::time::Duration::from_secs(600), responses.next()).await.ok()??.ok()?;
            let (code, results): (u32, HashMap<String, OwnedValue>) = m.body().deserialize().ok()?;
            if code != 0 {
                return None;
            }
            let uris: Vec<String> = results.get("uris")?.try_clone().ok()?.try_into().ok()?;
            uri_to_path(uris.first()?)
        })
    })
    .join()
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_file_uri_becomes_a_path() {
        assert_eq!(uri_to_path("file:///home/a/ca%20root.pem"), Some(PathBuf::from("/home/a/ca root.pem")));
        assert_eq!(uri_to_path("file:///x/y.pem"), Some(PathBuf::from("/x/y.pem")));
        assert_eq!(uri_to_path("http://x/y"), None);
    }
}
