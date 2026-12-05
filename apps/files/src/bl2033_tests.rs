//! BL2033: Shift+Delete asks with the secure-erase eligibility line and says secure erase is not guaranteed on SSDs, copy-on-write
//! file systems or remote storage; there is no secure-erase action in the dialog. On an ext4, a btrfs and an sftp fixture.
use crate::batch2_harness::*;
use crate::controls;
use crate::dialogs::ActiveDialog;
use crate::erase::{self, Storage};
use std::fs;

#[test]
fn bl2033_shift_delete_states_the_secure_erase_caveat_and_eligibility_on_ext4_btrfs_and_sftp_and_offers_no_secure_erase() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("a.txt"), "x").unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    let fixtures = [
        ("ext4", Storage { fs: "ext4".into(), rotational: Some(true), remote: false }, "could be overwritten in place"),
        ("btrfs", Storage { fs: "btrfs".into(), rotational: Some(false), remote: false }, "copy-on-write file system (btrfs)"),
        ("sftp", Storage { fs: "fuse.sshfs".into(), rotational: None, remote: true }, "not possible on remote storage"),
    ];
    let mut eligibility = vec![];
    for (name, storage, expect) in fixtures {
        erase::set_storage_for_test(Some(storage));
        let mut w = Win::new(&home);
        let idx = w.model.entries().iter().position(|e| e.name == "a.txt").unwrap();
        w.model.select_index(idx);
        w.key(111, false, false, true); // Shift+Delete
        let Some(ActiveDialog::DeleteConfirm(dc)) = &w.model.active_dialog else { panic!("{name}: the Shift+Delete confirmation was expected") };
        assert!(dc.permanent, "{name}: permanent");
        let text = dc.erase_lines.join(" ");
        assert!(text.contains("Secure erase is not guaranteed on SSDs,") && text.contains("copy-on-write file systems or remote storage."), "{name}: the caveat: {text}");
        let line = &dc.erase_lines[0];
        assert!(line.starts_with("Secure erase check:") && line.contains(expect), "{name}: the eligibility line: {line}");
        eligibility.push(line.clone());
        // nothing in the dialog erases securely
        w.draw();
        assert!(!controls::all().iter().any(|h| format!("{:?}", h.act).to_lowercase().contains("secure") || format!("{:?}", h.act).to_lowercase().contains("shred")), "{name}: no secure-erase action");
    }
    assert_eq!(eligibility.iter().collect::<std::collections::BTreeSet<_>>().len(), 3, "each storage has its own result: {eligibility:?}");
    erase::set_storage_for_test(None);
}
