//! BL3234: the files the Remote Login pane changes (sshd_config, the user's authorized_keys). A pane never writes another component's configuration
//! itself (the BL1589 rule "foreign-values"): it asks this module, as the Location pane asks `geoclue_ctl`.

/// Write `content` to the file at `path`; the error names what it was for.
pub fn write_file(path: &std::path::Path, content: &str, what: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e| format!("failed to write {what}: {e}"))
}
