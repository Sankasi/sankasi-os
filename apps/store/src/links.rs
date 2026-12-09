// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL2219: the app page's support links. A link shows its host first; only an activation opens it, in the default browser, and
//! only http and https addresses are ever opened.

/// "example.org" of `https://example.org/app`; None when it is not an http or https address with a host.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty() && !host.contains(char::is_whitespace)).then(|| host.to_string())
}

thread_local! {
    /// Tests record what would be opened instead of starting a browser.
    static OPENER: std::cell::RefCell<Option<std::rc::Rc<dyn Fn(&str)>>> = const { std::cell::RefCell::new(None) };
}

pub fn set_test_opener(f: Option<std::rc::Rc<dyn Fn(&str)>>) {
    OPENER.with(|o| *o.borrow_mut() = f);
}

/// Open `url` in the default browser (xdg-open). Refuses anything but http and https.
pub fn open(url: &str) -> Result<(), String> {
    if host_of(url).is_none() {
        return Err(format!("Not opening {url}: only web addresses are opened from here."));
    }
    if let Some(f) = OPENER.with(|o| o.borrow().clone()) {
        f(url);
        return Ok(());
    }
    std::process::Command::new("xdg-open").arg(url).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(|_| ()).map_err(|e| format!("Could not open the browser: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_come_from_http_and_https_addresses_only() {
        assert_eq!(host_of("https://example.org/app?x=1").as_deref(), Some("example.org"));
        assert_eq!(host_of("http://user@bugs.example.org:8080/x").as_deref(), Some("bugs.example.org"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "ftp://x.org", "example.org", "https://", "https:// x"] {
            assert_eq!(host_of(bad), None, "{bad}");
        }
    }
}
