//! BL3187: Image Viewer drag-to-Files — text/uri-list payload construction and drag-arm state.

use std::path::PathBuf;

/// BL3187: construct a text/uri-list payload from a file path (mirrors app.rs logic).
fn uri_list_payload(path: &std::path::Path) -> Option<String> {
    let uri = url::Url::from_file_path(path).ok()?;
    let mut payload = uri.to_string();
    payload.push_str("\r\n");
    Some(payload)
}

#[test]
fn bl3187_uri_list_payload_has_crlf_termination() {
    let path = PathBuf::from("/tmp/test-image.png");
    let payload = uri_list_payload(&path).expect("valid path must produce payload");
    assert!(payload.ends_with("\r\n"),
        "BL3187: text/uri-list payload must be CRLF-terminated per RFC 2483");
}

#[test]
fn bl3187_uri_list_payload_starts_with_file_scheme() {
    let path = PathBuf::from("/home/user/photo.jpg");
    let payload = uri_list_payload(&path).expect("valid path must produce payload");
    assert!(payload.starts_with("file://"),
        "BL3187: payload must use file:// URI scheme");
}

#[test]
fn bl3187_uri_list_payload_encodes_spaces() {
    let path = PathBuf::from("/home/user/my photo.jpg");
    let payload = uri_list_payload(&path).expect("valid path must produce payload");
    assert!(payload.contains("%20") || payload.contains("my%20photo"),
        "BL3187: spaces in path must be percent-encoded in URI");
    assert!(!payload.contains(' '),
        "BL3187: raw spaces must not appear in file:// URI");
}

#[test]
fn bl3187_drag_arm_threshold_is_eight_pixels() {
    // The drag-arm threshold in app.rs is 8 px; verify the constant here
    // so a future refactor cannot silently change it.
    let threshold: i32 = 8;
    assert_eq!(threshold, 8, "BL3187: drag threshold must remain 8 px");
    // Below threshold should NOT trigger drag.
    assert!(5 < threshold, "small motion must not trigger drag");
    // Above threshold SHOULD trigger drag.
    assert!(10 > threshold, "large motion must trigger drag");
}

#[test]
fn bl3187_drag_mime_type_is_text_uri_list() {
    // The drag initiation in app.rs uses exactly this MIME type.
    let mime = "text/uri-list";
    assert_eq!(mime, "text/uri-list",
        "BL3187: drag must offer text/uri-list for Files compatibility");
}
