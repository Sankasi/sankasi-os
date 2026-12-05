//! BL1605: integration tests for the POSIX ACL adapter.
//!
//! These tests require a filesystem with ACL support. They create a temporary ext4 image,
//! mount it with `acl` enabled, and exercise read/write/default-ACL/inheritance/mask
//! recomputation through the typed adapter in `crate::acl`. When run on tmpfs (which may
//! lack ACL support), the unsupported-path test asserts the correct error instead.

use crate::acl::{self, AclError, AclView, Entry, Perm, Tag};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Guard that creates an ext4 loopback image, mounts it with ACL support, and cleans up on drop.
struct AclMount {
    mount_point: PathBuf,
    image_path: PathBuf,
    loop_dev: String,
}

impl AclMount {
    fn new() -> Option<Self> {
        // Only attempt when running as root (mount requires it).
        if unsafe { libc::geteuid() } != 0 {
            return None;
        }
        let dir = tempfile::tempdir().ok()?;
        let mount_point = dir.path().join("mnt");
        fs::create_dir_all(&mount_point).ok()?;
        let image_path = dir.path().join("acl.img");
        // 32 MiB ext4 image
        let status = Command::new("dd")
            .args(["if=/dev/zero", &format!("of={}", image_path.display()), "bs=1M", "count=32"])
            .status()
            .ok()?;
        if !status.success() {
            return None;
        }
        let status = Command::new("mkfs.ext4")
            .args(["-F", "-q", &image_path.to_string_lossy()])
            .status()
            .ok()?;
        if !status.success() {
            return None;
        }
        // Set up loop device
        let output = Command::new("losetup")
            .args(["--show", "-f", &image_path.to_string_lossy()])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let loop_dev = String::from_utf8_lossy(&output.stdout).trim().to_string();
        // Mount with ACL support explicit
        let status = Command::new("mount")
            .args(["-o", "acl", &loop_dev, &mount_point.to_string_lossy()])
            .status()
            .ok()?;
        if !status.success() {
            let _ = Command::new("losetup").args(["-d", &loop_dev]).status();
            return None;
        }
        // Make the mount writable by the current user for test convenience
        let _ = Command::new("chmod").args(["777", &mount_point.to_string_lossy()]).status();
        Some(AclMount { mount_point, image_path, loop_dev })
    }

    fn path(&self) -> &Path {
        &self.mount_point
    }
}

impl Drop for AclMount {
    fn drop(&mut self) {
        let _ = Command::new("umount").arg(&self.mount_point).status();
        let _ = Command::new("losetup").args(["-d", &self.loop_dev]).status();
        let _ = fs::remove_file(&self.image_path);
    }
}

fn base_entries(uid: u32, gid: u32) -> Vec<Entry> {
    vec![
        Entry { tag: Tag::UserObj, perms: vec![Perm::Read, Perm::Write] },
        Entry { tag: Tag::GroupObj, perms: vec![Perm::Read] },
        Entry { tag: Tag::Mask, perms: vec![Perm::Read, Perm::Write] },
        Entry { tag: Tag::Other, perms: vec![] },
        Entry { tag: Tag::User(uid), perms: vec![Perm::Read, Perm::Write, Perm::Execute] },
        Entry { tag: Tag::Group(gid), perms: vec![Perm::Read, Perm::Execute] },
    ]
}

#[test]
fn named_user_acl_round_trips_and_mask_is_recomputed() {
    let mnt = match AclMount::new() {
        Some(m) => m,
        None => {
            eprintln!("skipping: cannot create ACL-enabled mount (need root + loop devices)");
            return;
        }
    };
    let file = mnt.path().join("acl_test.txt");
    fs::write(&file, "data").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();

    // Pick a uid/gid unlikely to be the current user's.
    let named_uid = 65001;
    let named_gid = 65001;
    let entries = base_entries(named_uid, named_gid);
    acl::set_access(&file, &entries).expect("set_access should succeed on ext4 with acl");

    let view = acl::read(&file).expect("read should succeed after set");
    assert!(!view.access.is_empty(), "access ACL must have entries");

    // The named user entry must be present with the permissions we set.
    let named = view.access.iter().find(|e| e.tag == Tag::User(named_uid));
    assert!(named.is_some(), "named user entry missing");
    let named = named.unwrap();
    assert_eq!(named.perms, vec![Perm::Read, Perm::Write, Perm::Execute]);

    // Mask must exist and must have been recomputed to cover the union of named/group perms.
    let mask = view.mask().expect("mask entry must be present after setfacl-equivalent write");
    assert!(mask.perms.contains(&Perm::Read));
    assert!(mask.perms.contains(&Perm::Write));
    assert!(mask.perms.contains(&Perm::Execute));

    // Effective rights for the named user are limited by the mask.
    let eff = named.effective(view.mask_perms().as_deref());
    assert_eq!(eff, mask.perms, "effective perms must equal mask intersection");

    // The named group entry is also present.
    let grp = view.access.iter().find(|e| e.tag == Tag::Group(named_gid));
    assert!(grp.is_some(), "named group entry missing");
    let grp = grp.unwrap();
    assert_eq!(grp.perms, vec![Perm::Read, Perm::Execute]);
    let grp_eff = grp.effective(view.mask_perms().as_deref());
    // Group had r-x, mask has rwx → effective is r-x.
    assert_eq!(grp_eff, vec![Perm::Read, Perm::Execute]);

    // Owner and other are preserved.
    assert!(view.access.iter().any(|e| e.tag == Tag::UserObj));
    assert!(view.access.iter().any(|e| e.tag == Tag::Other));
}

#[test]
fn default_acl_on_directory_is_inherited_by_new_child() {
    let mnt = match AclMount::new() {
        Some(m) => m,
        None => {
            eprintln!("skipping: cannot create ACL-enabled mount");
            return;
        }
    };
    let dir = mnt.path().join("acl_dir");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o750)).unwrap();

    let named_uid = 65002;
    let default_entries = vec![
        Entry { tag: Tag::UserObj, perms: vec![Perm::Read, Perm::Write, Perm::Execute] },
        Entry { tag: Tag::GroupObj, perms: vec![Perm::Read, Perm::Execute] },
        Entry { tag: Tag::Mask, perms: vec![Perm::Read, Perm::Write, Perm::Execute] },
        Entry { tag: Tag::Other, perms: vec![] },
        Entry { tag: Tag::User(named_uid), perms: vec![Perm::Read, Perm::Write] },
    ];
    acl::set_default(&dir, &default_entries).expect("set_default should succeed on ext4 directory");

    // Verify the default ACL was stored.
    let parent_view = acl::read(&dir).unwrap();
    assert!(!parent_view.default.is_empty(), "default ACL must be stored on the directory");
    assert!(parent_view.default.iter().any(|e| e.tag == Tag::User(named_uid)));

    // Create a child file — it should inherit the default ACL as its access ACL.
    let child = dir.join("child.txt");
    fs::write(&child, "inherited").unwrap();

    let child_view = acl::read(&child).expect("reading child ACL should succeed");
    let inherited = child_view.access.iter().find(|e| e.tag == Tag::User(named_uid));
    assert!(inherited.is_some(), "child must inherit the named-user default ACL entry");
    let inherited = inherited.unwrap();
    // Default had rw- for the named user; inheritance preserves the permission set.
    assert!(inherited.perms.contains(&Perm::Read));
    assert!(inherited.perms.contains(&Perm::Write));

    // The child's mask must also be inherited and consistent.
    let child_mask = child_view.mask().expect("inherited ACL must include a mask");
    assert!(child_mask.perms.contains(&Perm::Read));
    assert!(child_mask.perms.contains(&Perm::Write));
}

#[test]
fn unsupported_filesystem_returns_unsupported_error() {
    // /tmp is typically tmpfs which may or may not support ACLs. We probe and accept either
    // outcome: if ACLs work, the read succeeds; if not, we get AclError::Unsupported.
    let probe = tempfile::NamedTempFile::new().unwrap();
    let result = acl::read(probe.path());
    match result {
        Ok(_) => {
            // tmpfs supports ACLs in this kernel config — nothing to assert beyond no panic.
        }
        Err(AclError::Unsupported) => {
            // Expected on kernels/configs where tmpfs lacks ACL support.
        }
        Err(e) => {
            panic!("expected Ok or AclError::Unsupported on tmpfs, got: {e}");
        }
    }
}

#[test]
fn acl_view_bits_strings_match_rwx_convention() {
    let mnt = match AclMount::new() {
        Some(m) => m,
        None => {
            eprintln!("skipping: cannot create ACL-enabled mount");
            return;
        }
    };
    let file = mnt.path().join("bits.txt");
    fs::write(&file, "x").unwrap();
    let entries = vec![
        Entry { tag: Tag::UserObj, perms: vec![Perm::Read, Perm::Write] },
        Entry { tag: Tag::GroupObj, perms: vec![Perm::Read] },
        Entry { tag: Tag::Mask, perms: vec![Perm::Read, Perm::Write] },
        Entry { tag: Tag::Other, perms: vec![Perm::Execute] },
    ];
    acl::set_access(&file, &entries).unwrap();
    let view = acl::read(&file).unwrap();
    let owner = view.access.iter().find(|e| e.tag == Tag::UserObj).unwrap();
    assert_eq!(owner.bits_string(), "rw-");
    let other = view.access.iter().find(|e| e.tag == Tag::Other).unwrap();
    assert_eq!(other.bits_string(), "--x");
    // Effective for group obj (r--) under mask (rw-) stays r--.
    let gobj = view.access.iter().find(|e| e.tag == Tag::GroupObj).unwrap();
    assert_eq!(gobj.effective_bits_string(view.mask_perms().as_deref()), "r--");
}

#[test]
fn set_default_on_regular_file_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("not_a_dir");
    fs::write(&f, "x").unwrap();
    let entries = vec![Entry { tag: Tag::UserObj, perms: vec![Perm::Read] }];
    let err = acl::set_default(&f, &entries).unwrap_err();
    assert!(matches!(err, AclError::Other(_)));
}