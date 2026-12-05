//! Portal parent identifiers become opaque xdg-foreign import handles.
pub fn import_handle(parent: &str) -> Option<String> {
    if parent.is_empty() || parent.contains('\0') || parent.len() > 4096 {
        return None;
    }
    if let Some(handle) = parent.strip_prefix("wayland:") {
        return (!handle.is_empty()).then(|| handle.to_owned());
    }
    if let Some(xid) = parent.strip_prefix("x11:") {
        let xid = u32::from_str_radix(xid.strip_prefix("0x").unwrap_or(xid), 16).ok()?;
        return (xid != 0).then(|| format!("x11:{xid:x}"));
    }
    (!parent.contains(':')).then(|| parent.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn portal_parent_handles_keep_capabilities_and_normalize_xids() {
        assert_eq!(
            super::import_handle("wayland:AbC123"),
            Some("AbC123".into())
        );
        assert_eq!(super::import_handle("AbC123"), Some("AbC123".into()));
        assert_eq!(
            super::import_handle("x11:0xABCDEF"),
            Some("x11:abcdef".into())
        );
        for invalid in [
            "",
            "wayland:",
            "x11:0",
            "x11:zz",
            "x11:100000000",
            "unknown:abc",
            "wayland:a\0b",
        ] {
            assert_eq!(super::import_handle(invalid), None, "{invalid:?}");
        }
    }
}
