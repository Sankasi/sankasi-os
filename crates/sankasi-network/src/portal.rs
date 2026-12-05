//! BL2558: what the shell does when a captive portal is found.
//!
//! Coordinator ruling: there is no webview engine and none is added. The login page opens in the user's default browser through
//! `xdg-open`, offered by a notification titled "Network Login Required" with the action "Open Login Page"; the top bar keeps the
//! warning triangle (tooltip "Wi-Fi login required") once that notification is dismissed without logging in.
use std::{
    ffi::OsStr,
    io,
    process::{Child, Command, Stdio},
};

pub const NOTIFICATION_SUMMARY: &str = "Network Login Required";
pub const ACTION_KEY: &str = "open-login";
pub const ACTION_LABEL: &str = "Open Login Page";
pub const APP_NAME: &str = "Network";
pub const ICON: &str = "network-error-symbolic";

/// Only plain web addresses are ever handed to the browser: no other scheme, no whitespace or control characters, no option-like text.
pub fn is_openable(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://")) && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The body of the notification: the host the login page is on.
pub fn body_for(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).to_string()
}

/// Opens `url` with `opener` (`xdg-open`), detached, without any of our descriptors.
pub fn open_login_page(url: &str, opener: &OsStr) -> io::Result<Child> {
    if !is_openable(url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a web address"));
    }
    Command::new(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2558_the_notification_texts_are_astras() {
        assert_eq!(NOTIFICATION_SUMMARY, "Network Login Required");
        assert_eq!(ACTION_LABEL, "Open Login Page");
    }

    #[test]
    fn bl2558_only_web_addresses_are_opened() {
        assert!(is_openable("http://login.cafe/start?x=1"));
        assert!(is_openable("https://login.cafe/"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "--help", "http://a b/", "http://a\n/", "", "ftp://x/"] {
            assert!(!is_openable(bad), "{bad:?}");
        }
        assert_eq!(open_login_page("file:///etc/passwd", OsStr::new("true")).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn bl2558_the_body_is_the_host() {
        assert_eq!(body_for("http://login.cafe:8080/start?x=1"), "login.cafe:8080");
        assert_eq!(body_for("https://portal.example"), "portal.example");
    }
}
