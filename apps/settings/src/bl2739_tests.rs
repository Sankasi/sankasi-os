/// BL2739: Settings About pane Device Name section with editable hostname field,
/// RFC 1123 validation on-blur, red border + helper text for invalid input,
/// Save button, and atomic avahi/Samba updates on success.
use super::*;
use crate::panels::{validate_hostname_rfc1123, HostnameUi, HOSTNAME_UI};

/// BL2739: valid hostnames pass RFC 1123 validation.
#[test]
fn bl2739_valid_hostnames_pass_validation() {
    assert!(validate_hostname_rfc1123("my-pc").is_none(), "simple hostname must be valid");
    assert!(validate_hostname_rfc1123("pc1").is_none(), "alphanumeric hostname must be valid");
    assert!(validate_hostname_rfc1123("a").is_none(), "single char hostname must be valid");
    assert!(validate_hostname_rfc1123("my-pc.local").is_none(), "dotted hostname must be valid");
    assert!(
        validate_hostname_rfc1123(&"a".repeat(63)).is_none(),
        "63-char hostname must be valid (max length)"
    );
}

/// BL2739: empty hostname is rejected.
#[test]
fn bl2739_empty_hostname_rejected() {
    let err = validate_hostname_rfc1123("").expect("empty hostname must fail");
    assert!(err.contains("empty"), "error must mention empty, got '{}'", err);
}

/// BL2739: hostname longer than 63 chars is rejected.
#[test]
fn bl2739_too_long_hostname_rejected() {
    let long = "a".repeat(64);
    let err = validate_hostname_rfc1123(&long).expect("64-char hostname must fail");
    assert!(err.contains("too long") || err.contains("63"), "error must mention length limit, got '{}'", err);
}

/// BL2739: hostname with invalid characters is rejected with correct helper text.
#[test]
fn bl2739_invalid_chars_shows_correct_helper_text() {
    let err = validate_hostname_rfc1123("my_pc").expect("underscore must fail");
    assert_eq!(err, "Use letters, numbers, hyphens only", "BL2739: helper text must match spec");

    let err2 = validate_hostname_rfc1123("my pc").expect("space must fail");
    assert_eq!(err2, "Use letters, numbers, hyphens only");

    let err3 = validate_hostname_rfc1123("my@pc").expect("@ must fail");
    assert_eq!(err3, "Use letters, numbers, hyphens only");
}

/// BL2739: hostname with leading/trailing hyphen is rejected.
#[test]
fn bl2739_leading_trailing_hyphen_rejected() {
    let err = validate_hostname_rfc1123("-mypc").expect("leading hyphen must fail");
    assert!(err.contains("hyphen"), "error must mention hyphen, got '{}'", err);

    let err2 = validate_hostname_rfc1123("mypc-").expect("trailing hyphen must fail");
    assert!(err2.contains("hyphen"), "error must mention hyphen, got '{}'", err2);
}

/// BL2739: on-blur validation stores error in HostnameUi when input is invalid.
#[test]
fn bl2739_on_blur_stores_validation_error() {
    HOSTNAME_UI.with(|h| {
        let mut h = h.borrow_mut();
        *h = HostnameUi::default();
        h.editing = Some("invalid_name".into());
        h.validation_error = None;
    });

    crate::panels::hostname_validate_on_blur();

    HOSTNAME_UI.with(|h| {
        let h = h.borrow();
        assert!(
            h.validation_error.is_some(),
            "BL2739: on-blur must store validation error for invalid input"
        );
        assert_eq!(
            h.validation_error.as_ref().unwrap(),
            "Use letters, numbers, hyphens only"
        );
    });
}

/// BL2739: on-blur validation clears error when input becomes valid.
#[test]
fn bl2739_on_blur_clears_error_for_valid_input() {
    HOSTNAME_UI.with(|h| {
        let mut h = h.borrow_mut();
        *h = HostnameUi::default();
        h.editing = Some("valid-pc".into());
        h.validation_error = Some("old error".into());
    });

    crate::panels::hostname_validate_on_blur();

    HOSTNAME_UI.with(|h| {
        let h = h.borrow();
        assert!(
            h.validation_error.is_none(),
            "BL2739: on-blur must clear error for valid input"
        );
    });
}

/// BL2739: commit rejects invalid input and does not clear editing state.
#[test]
fn bl2739_commit_rejects_invalid_and_keeps_editing() {
    HOSTNAME_UI.with(|h| {
        let mut h = h.borrow_mut();
        *h = HostnameUi::default();
        h.editing = Some("bad_name!".into());
        h.validation_error = None;
    });

    crate::panels::hostname_commit();

    HOSTNAME_UI.with(|h| {
        let h = h.borrow();
        assert!(
            h.editing.is_some(),
            "BL2739: commit must keep editing state when validation fails"
        );
        assert!(
            h.validation_error.is_some(),
            "BL2739: commit must set validation error for invalid input"
        );
    });
}

/// BL2739: HostnameUi carries validation_error field.
#[test]
fn bl2739_hostname_ui_has_validation_error_field() {
    let ui = HostnameUi::default();
    assert!(ui.validation_error.is_none(), "BL2739: default validation_error must be None");
}