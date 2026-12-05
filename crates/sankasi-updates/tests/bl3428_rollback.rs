//! BL3428: an update killed in the middle of unpacking goes back to the state before it. The same code runs at boot: `begin` before the update,
//! then the initramfs script `image/libexec/sankasi-update-rollback` on the btrfs top level. btrfs itself is a stand-in that copies directories
//! (this machine has no btrfs and no root), everything else is the real code: the real `begin`/`recover`, the real script, real `mv`.
use sankasi_updates::transaction::*;
use std::path::{Path, PathBuf};
use std::process::Command;

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image/libexec/sankasi-update-rollback")
}

/// A `btrfs` that does subvolume snapshot (cp -a) and subvolume delete (rm -rf).
fn fake_btrfs(bin: &Path) {
    std::fs::create_dir_all(bin).unwrap();
    let p = bin.join("btrfs");
    std::fs::write(&p, "#!/bin/sh\nif [ \"$1 $2\" = \"subvolume snapshot\" ]; then shift 2; [ \"$1\" = -r ] && shift; cp -a \"$1\" \"$2\"; \
        elif [ \"$1 $2\" = \"subvolume delete\" ]; then rm -rf \"$3\"; else exit 1; fi\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn put(top: &Path, rel: &str, text: &str) {
    let p = top.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn get(top: &Path, rel: &str) -> Option<String> {
    std::fs::read_to_string(top.join(rel)).ok()
}

fn cp(from: &Path, to: &Path) {
    assert!(Command::new("cp").arg("-a").arg(from).arg(to).status().unwrap().success());
}

/// The host the transaction runs on: snapshots copy @ and @var into @snapshots.
struct Fixture<'a> {
    top: &'a Path,
    audit: std::cell::RefCell<String>,
    full: bool,
}

impl Host for Fixture<'_> {
    fn can_snapshot(&self) -> bool {
        true
    }
    fn snapshot(&self, id: &str) -> Result<(), String> {
        let dst = self.top.join("@snapshots").join(id);
        std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
        cp(&self.top.join("@"), &dst.join("@"));
        cp(&self.top.join("@var"), &dst.join("@var"));
        Ok(())
    }
    fn prune(&self, _keep: usize) {}
    fn dpkg_audit(&self) -> Result<String, String> {
        Ok(self.audit.borrow().clone())
    }
    fn dpkg_configure_all(&self) -> Result<(), String> {
        Ok(())
    }
    fn disk_nearly_full(&self) -> bool {
        self.full
    }
}

fn run_script(top: &Path, bin: &Path) -> std::process::Output {
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    Command::new("sh").arg(script()).arg(top).env("PATH", path).env("SANKASI_NOW", "1234").output().unwrap()
}

fn system(top: &Path) {
    put(top, "@/usr/bin/tool", "tool v1");
    put(top, "@/etc/release", "1.0");
    put(top, "@var/lib/dpkg/status", "tool 1.0 installed");
}

#[test]
fn an_update_killed_at_half_unpack_boots_back_to_the_version_before_with_dpkg_clean_and_a_notice() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    system(&top);
    let state = top.join("@var/lib/sankasi-updates");
    let host = Fixture { top: &top, audit: Default::default(), full: false };

    // the update begins (apt Pre-Invoke) ...
    let j = begin(&state, &host, 1000).unwrap();
    assert_eq!(j.snapshot, "pre-update-1000");
    // ... unpacks half of it: a new tool, half of a library, dpkg's status says half-installed ...
    put(&top, "@/usr/bin/tool", "tool v2 (half writ");
    put(&top, "@/usr/lib/libnew.so", "partial");
    put(&top, "@/etc/release", "2.0");
    put(&top, "@var/lib/dpkg/status", "tool 2.0 half-installed");
    // ... and is killed: no Post-Invoke. Next boot, before @ is mounted:
    let out = run_script(&top, &bin);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("tool v1"), "the previous version is what runs");
    assert_eq!(get(&top, "@/etc/release").as_deref(), Some("1.0"));
    assert!(get(&top, "@/usr/lib/libnew.so").is_none(), "no partial file is left");
    assert_eq!(get(&top, "@var/lib/dpkg/status").as_deref(), Some("tool 1.0 installed"), "dpkg's database is the one from before: nothing half-installed");
    assert!(get(&top, "@var/lib/sankasi-updates/in-progress").is_none(), "the journal is gone");
    // the failed state is kept aside for a look
    assert_eq!(get(&top, "@failed-pre-update-1000/usr/bin/tool").as_deref(), Some("tool v2 (half writ"));
    // the notice says why
    let n = read_notice(&top.join("@var/lib/sankasi-updates")).expect("a rollback notice");
    assert_eq!((n.id.as_str(), n.at, n.reason, n.restored), ("pre-update-1000", 1234, Reason::Interrupted, Restored::Snapshot));
    assert_eq!(n.text().0, "Update rolled back");
    // dpkg is clean now: the boot service finds nothing to do
    assert_eq!(recover(&top.join("@var/lib/sankasi-updates"), &host, 2000).unwrap(), Some(n));
    // a second boot does nothing more
    let again = run_script(&top, &bin);
    assert!(again.status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("tool v1"));
}

#[test]
fn a_run_that_finished_is_not_rolled_back() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    system(&top);
    let state = top.join("@var/lib/sankasi-updates");
    let host = Fixture { top: &top, audit: Default::default(), full: false };
    begin(&state, &host, 1000).unwrap();
    put(&top, "@/usr/bin/tool", "tool v2");
    assert_eq!(finish(&state, &host).unwrap(), Finished::Completed);
    assert!(run_script(&top, &bin).status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("tool v2"), "the update stands");
    assert!(read_notice(&state).is_none());
}

#[test]
fn a_finished_run_that_left_packages_half_configured_rolls_back_at_the_next_boot_with_the_failed_reason() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    system(&top);
    let state = top.join("@var/lib/sankasi-updates");
    let host = Fixture { top: &top, audit: Default::default(), full: false };
    begin(&state, &host, 7).unwrap();
    put(&top, "@/usr/bin/tool", "tool v2");
    *host.audit.borrow_mut() = "half configured: tool\n".into();
    assert_eq!(finish(&state, &host).unwrap(), Finished::Kept);
    assert!(run_script(&top, &bin).status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("tool v1"));
    assert_eq!(read_notice(&top.join("@var/lib/sankasi-updates")).unwrap().reason, Reason::Failed);
}

#[test]
fn with_var_inside_the_root_subvolume_that_one_is_restored() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    put(&top, "@/usr/bin/tool", "v1");
    put(&top, "@/var/lib/dpkg/status", "1.0");
    let id = "pre-update-5";
    cp(&top.join("@"), &{ std::fs::create_dir_all(top.join("@snapshots").join(id)).unwrap(); top.join("@snapshots").join(id).join("@") });
    put(&top, "@/usr/bin/tool", "v2 half");
    put(&top, "@/var/lib/dpkg/status", "2.0 half");
    let j = Journal { id: id.into(), started_at: 5, snapshot: id.into(), audit_clean_before: true, failed: false, reason: None };
    put(&top, "@/var/lib/sankasi-updates/in-progress", &j.to_text());
    assert!(run_script(&top, &bin).status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("v1"));
    assert_eq!(get(&top, "@/var/lib/dpkg/status").as_deref(), Some("1.0"));
    assert_eq!(read_notice(&top.join("@/var/lib/sankasi-updates")).unwrap().restored, Restored::Snapshot);
}

#[test]
fn a_journal_with_no_snapshot_leaves_the_system_to_dpkg_untouched() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    system(&top);
    let j = Journal { id: "x".into(), started_at: 1, snapshot: String::new(), audit_clean_before: true, failed: false, reason: None };
    put(&top, "@var/lib/sankasi-updates/in-progress", &j.to_text());
    put(&top, "@/usr/bin/tool", "half");
    assert!(run_script(&top, &bin).status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("half"), "nothing swapped");
    assert!(get(&top, "@var/lib/sankasi-updates/in-progress").is_some(), "the journal stays for `sankasi-update-txn recover`");
}

#[test]
fn a_restore_that_fails_half_way_puts_the_system_back_as_it_was() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    system(&top);
    let state = top.join("@var/lib/sankasi-updates");
    let host = Fixture { top: &top, audit: Default::default(), full: false };
    fake_btrfs(&bin);
    begin(&state, &host, 9).unwrap();
    put(&top, "@/usr/bin/tool", "v2 half");
    // a btrfs that cannot snapshot
    std::fs::write(bin.join("btrfs"), "#!/bin/sh\nif [ \"$2\" = delete ]; then rm -rf \"$3\"; exit 0; fi\nexit 1\n").unwrap();
    let out = run_script(&top, &bin);
    assert!(out.status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("v2 half"), "as the update left it, not an empty root");
    assert!(get(&top, "@var/lib/sankasi-updates/in-progress").is_some());
}

/// BL3429: the disk fills at 99 % during the unpack: the update stops, the dialog's Roll back marks the journal, and the restart puts the system back:
/// the previous version runs, dpkg's database is the one from before, no partial file is left, and the note says the disk ran out.
#[test]
fn a_full_disk_during_an_update_rolls_back_on_request_to_a_system_apt_is_happy_with() {
    let t = tempfile::tempdir().unwrap();
    let (top, bin) = (t.path().join("top"), t.path().join("bin"));
    fake_btrfs(&bin);
    system(&top);
    let state = top.join("@var/lib/sankasi-updates");
    let host = Fixture { top: &top, audit: Default::default(), full: true };
    begin(&state, &host, 3000).unwrap();
    // the unpack runs out of space half-way through a big package
    put(&top, "@/usr/bin/tool", "tool v2 (half");
    put(&top, "@/usr/lib/bigpkg.so", "partial, the disk is full");
    put(&top, "@var/lib/dpkg/status", "tool 2.0 half-installed");
    *host.audit.borrow_mut() = "half installed: bigpkg\n".into();
    // apt's Post-Invoke still runs (dpkg stopped, it was not killed): the journal is kept and says why
    assert_eq!(finish(&state, &host).unwrap(), Finished::Kept);
    assert_eq!(read_journal(&state).unwrap().reason, Some(Reason::DiskFull));
    // the person clicks Roll back
    assert_eq!(request_rollback(&state), Ok(true));
    // the restart
    assert!(run_script(&top, &bin).status.success());
    assert_eq!(get(&top, "@/usr/bin/tool").as_deref(), Some("tool v1"));
    assert!(get(&top, "@/usr/lib/bigpkg.so").is_none());
    assert_eq!(get(&top, "@var/lib/dpkg/status").as_deref(), Some("tool 1.0 installed"), "apt-get check / dpkg --audit read this: nothing half-installed");
    let n = read_notice(&state).unwrap();
    assert_eq!((n.reason, n.restored), (Reason::DiskFull, Restored::Snapshot));
    assert!(n.text().1.contains("ran out of disk space"));
}
