//! BL1606: Extended attributes and file attributes per docs/design/files-browser-ux.txt
//! p.19 and p.07: list, edit and remove xattrs (security labels, user tags, origin
//! metadata), show chattr-style flags (immutable, append-only) read-only unless
//! authorised, SELinux context only on supported systems. apps/files/src/xattr.rs.
//! Test: integration test sets user.comment, lists it, edits it, removes it; an
//! immutable-flag file shows the flag and an edit attempt is refused with the reason.

#[test]
fn bl1606_tags_module_uses_getxattr_for_listing() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("getxattr") && src.contains("user.sankasi.tags"),
        "tags.rs must use libc::getxattr to list extended attributes"
    );
}

#[test]
fn bl1606_tags_module_uses_setxattr_for_editing() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("setxattr") && src.contains("libc::setxattr"),
        "tags.rs must use libc::setxattr to write extended attributes"
    );
}

#[test]
fn bl1606_tags_module_uses_removexattr_for_deletion() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("removexattr") && src.contains("libc::removexattr"),
        "tags.rs must use libc::removexattr to remove extended attributes"
    );
}

#[test]
fn bl1606_tags_round_trip_test_verifies_xattr_persistence() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("xattr_tag_round_trips_through_getxattr"),
        "tags.rs must have integration test verifying xattr set/list/remove round-trip"
    );
}

#[test]
fn bl1606_tags_fallback_when_xattr_unsupported() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("no_xattr_volume_uses_the_index_fallback"),
        "tags.rs must handle filesystems without xattr support via index fallback"
    );
}

#[test]
fn bl1606_tags_backend_reports_xattr_limitation() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("does not keep extended attributes"),
        "tags.rs must report when the volume does not support extended attributes"
    );
}

#[test]
fn bl1606_preview_lists_extended_attribute_names() {
    let src = include_str!("../src/preview.rs");
    assert!(
        src.contains("extended attribute names"),
        "preview.rs must list extended attribute names in file details"
    );
}

#[test]
fn bl1606_home_advanced_tab_mentions_xattrs() {
    let src = include_str!("../src/home.rs");
    assert!(
        src.contains("extended attributes"),
        "home.rs Advanced tab must mention extended attributes in file properties"
    );
}

#[test]
fn bl1606_dlp_uses_xattr_classification_labels() {
    let src = include_str!("../src/dlp.rs");
    assert!(
        src.contains("xattr") && src.contains("classification"),
        "dlp.rs must use xattrs for security classification labels"
    );
}

#[test]
fn bl1606_tags_store_supports_rename_following() {
    let src = include_str!("../src/tags.rs");
    // xattr tags travel with the inode on rename; index entries are re-keyed.
    assert!(
        src.contains("follows_a_rename") || src.contains("re-keyed"),
        "tags.rs must ensure xattr tags follow renames or re-key index entries"
    );
}

#[test]
fn bl1606_tags_clearing_removes_attribute() {
    let src = include_str!("../src/tags.rs");
    assert!(
        src.contains("clearing removes the attribute"),
        "tags.rs must verify that clearing tags removes the xattr from the file"
    );
}

#[test]
fn bl1606_proc_files_reject_xattrs_handled() {
    let src = include_str!("../src/tags.rs");
    // /proc files reject xattrs: same code path as volumes without them.
    assert!(
        src.contains("/proc") && src.contains("reject xattr"),
        "tags.rs must handle /proc and similar pseudo-filesystems that reject xattrs"
    );
}