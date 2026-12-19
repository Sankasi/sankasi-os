//! BL522: execute the shipped native helper against real files in a private
//! filesystem root. No host greetd configuration or running session is touched.
use sankasi_settings::autologin::{self, ACTIVE_CONFIG, CONFIG, FLAG, HELPER, SESSION};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};
use toml_edit::DocumentMut;

const BASE: &str = r#"# administrator's configuration
[terminal]
vt = 9 # keep this seat
[default_session]
command = "/usr/bin/custom-greeter --message 'Welcome'"
user = "_greetd"
[general]
runfile = "/run/custom-greetd.run"
"#;
fn path(root: &Path, name: &str) -> PathBuf {
    root.join(name.trim_start_matches('/'))
}
fn write(root: &Path, name: &str, content: &str) {
    let p = path(root, name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}
fn current_user() -> String {
    let out = Command::new("id").arg("-un").output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn helper(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sankasi-autologin-helper"))
        .args(args)
        .env("SANKASI_TEST_ROOT", root)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join(".config"))
        .env_remove("PKEXEC_UID")
        .output()
        .unwrap()
}
fn success(out: Output) {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn document(root: &Path, name: &str) -> DocumentMut {
    fs::read_to_string(path(root, name))
        .unwrap()
        .parse()
        .unwrap()
}
fn unrelated(doc: &mut DocumentMut) -> String {
    doc.remove("initial_session");
    doc.to_string()
}

#[test]
fn bl522_real_helper_enable_disable_preserves_both_configs_and_upgrade_flag() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), CONFIG, BASE);
    let active=format!("{BASE}\n[initial_session] # more than three lines, with a following section\n# previous choice\nuser='old-user'\ncommand='''old command\n[not_a_section]\n'''\n\n[custom]\nvalue = [1, 2, 3]\n");
    write(root.path(), ACTIVE_CONFIG, &active);
    fs::set_permissions(path(root.path(), CONFIG), fs::Permissions::from_mode(0o640)).unwrap();
    let primary_before = unrelated(&mut document(root.path(), CONFIG));
    let active_before = unrelated(&mut document(root.path(), ACTIVE_CONFIG));
    let user = current_user();
    success(helper(root.path(), &[&user]));
    for name in [CONFIG, ACTIVE_CONFIG] {
        let doc = document(root.path(), name);
        assert_eq!(doc["initial_session"]["user"].as_str(), Some(user.as_str()));
        assert_eq!(doc["initial_session"]["command"].as_str(), Some(SESSION));
        assert_eq!(doc["initial_session"]["service"].as_str(), Some("sankasi-autologin"));
        assert_eq!(doc["terminal"]["vt"].as_integer(), Some(9));
        assert!(fs::read_to_string(path(root.path(), name))
            .unwrap()
            .contains("# keep this seat"));
    }
    assert_eq!(
        unrelated(&mut document(root.path(), CONFIG)),
        primary_before
    );
    assert_eq!(
        unrelated(&mut document(root.path(), ACTIVE_CONFIG)),
        active_before
    );
    assert_eq!(
        fs::read_to_string(path(root.path(), FLAG)).unwrap(),
        format!("{user}\n")
    );
    assert_eq!(
        fs::metadata(path(root.path(), CONFIG))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    assert_eq!(autologin::read_user(root.path()), Some(user.clone()));
    // Repeated enable must not append duplicate tables.
    success(helper(root.path(), &[&user]));
    for _ in 0..2 {
        success(helper(root.path(), &[]));
        for name in [CONFIG, ACTIVE_CONFIG] {
            assert!(document(root.path(), name).get("initial_session").is_none());
        }
        assert!(!path(root.path(), FLAG).exists());
        assert_eq!(autologin::read_user(root.path()), None);
    }
    assert_eq!(
        unrelated(&mut document(root.path(), CONFIG)),
        primary_before
    );
    assert_eq!(
        unrelated(&mut document(root.path(), ACTIVE_CONFIG)),
        active_before
    );
}

#[test]
fn bl522_real_helper_rejects_injection_unknown_accounts_and_extra_arguments_without_edits() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), CONFIG, BASE);
    for args in [
        vec![""],
        vec!["-root"],
        vec!["x\"\n[default_session]"],
        vec!["alice; touch /tmp/no"],
        vec!["../root"],
        vec!["this_bl522_account_does_not_exist"],
        vec!["alice", "extra"],
    ] {
        let out = helper(root.path(), &args);
        assert!(!out.status.success(), "accepted {args:?}");
        assert_eq!(fs::read_to_string(path(root.path(), CONFIG)).unwrap(), BASE);
        assert!(!path(root.path(), FLAG).exists());
    }
}

#[test]
fn bl522_real_helper_preflights_all_files_and_rejects_bad_toml_without_partial_change() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), CONFIG, BASE);
    write(root.path(), ACTIVE_CONFIG, "[broken");
    write(root.path(), FLAG, "original\n");
    let user = current_user();
    assert!(!helper(root.path(), &[&user]).status.success());
    assert_eq!(fs::read_to_string(path(root.path(), CONFIG)).unwrap(), BASE);
    assert_eq!(
        fs::read_to_string(path(root.path(), ACTIVE_CONFIG)).unwrap(),
        "[broken"
    );
    assert_eq!(
        fs::read_to_string(path(root.path(), FLAG)).unwrap(),
        "original\n"
    );
    write(root.path(), ACTIVE_CONFIG, BASE);
    fs::remove_file(path(root.path(), FLAG)).unwrap();
    fs::create_dir(path(root.path(), FLAG)).unwrap();
    assert!(!helper(root.path(), &[&user]).status.success());
    for name in [CONFIG, ACTIVE_CONFIG] {
        assert_eq!(fs::read_to_string(path(root.path(), name)).unwrap(), BASE);
    }
    let files: Vec<_> = fs::read_dir(path(root.path(), CONFIG).parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        files.len(),
        3,
        "only two configs and the persistent lock; staged files must be removed: {files:?}"
    );
}

#[test]
fn bl522_real_helper_refuses_symlink_config_and_creates_a_valid_missing_config() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("unrelated");
    fs::write(&outside, BASE).unwrap();
    fs::create_dir_all(path(root.path(), CONFIG).parent().unwrap()).unwrap();
    symlink(&outside, path(root.path(), CONFIG)).unwrap();
    let user = current_user();
    assert!(!helper(root.path(), &[&user]).status.success());
    assert_eq!(fs::read_to_string(&outside).unwrap(), BASE);
    fs::remove_file(path(root.path(), CONFIG)).unwrap();
    success(helper(root.path(), &[&user]));
    let doc = document(root.path(), CONFIG);
    assert_eq!(doc["initial_session"]["user"].as_str(), Some(user.as_str()));
    assert_eq!(
        doc["default_session"]["command"].as_str(),
        Some("/usr/bin/sankasi-greeter-session")
    );
}

#[test]
fn bl522_ui_requests_polkit_and_denial_never_changes_real_files() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), CONFIG, BASE);
    let user = current_user();
    let denied = autologin::request_change(Some(&user), &|args| {
        assert_eq!(args, ["pkexec", HELPER, user.as_str()]);
        Err("authorization canceled".into())
    });
    assert_eq!(denied, Err("authorization canceled".into()));
    assert_eq!(fs::read_to_string(path(root.path(), CONFIG)).unwrap(), BASE);
    assert!(autologin::request_change(Some("bad\nuser"), &|_| panic!(
        "invalid input reached authorization"
    ))
    .is_err());
    let approved = |args: &[String]| {
        assert_eq!(&args[..2], ["pkexec", HELPER]);
        let values: Vec<_> = args[2..].iter().map(String::as_str).collect();
        let out = helper(root.path(), &values);
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    };
    autologin::request_change(Some(&user), &approved).unwrap();
    assert_eq!(autologin::read_user(root.path()), Some(user));
    autologin::request_change(None, &approved).unwrap();
    assert_eq!(autologin::read_user(root.path()), None);
    assert!(autologin::run_pkexec(&["/nonexistent/pkexec".into(), HELPER.into()]).is_err());
}

#[test]
fn bl522_policy_and_both_packages_install_the_fixed_authorized_helper() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let policy = fs::read_to_string(
        repo.join("image/usr/share/polkit-1/actions/com.sankasi.autologin.policy"),
    )
    .unwrap();
    assert!(policy.contains("com.sankasi.autologin.set"));
    assert!(policy.contains(&format!(">{HELPER}<")));
    for scope in ["any", "inactive", "active"] {
        assert!(
            policy.contains(&format!("<allow_{scope}>auth_admin</allow_{scope}>")),
            "each invocation must require authorization"
        );
    }
    assert!(
        !policy.contains("auth_admin_keep")
            && !policy.contains(">yes<")
            && !policy.contains("exec.allow_gui")
    );
    let wrapper = fs::read_to_string(repo.join("image/usr/bin/sankasi-set-autologin")).unwrap();
    assert!(wrapper.contains("exec /usr/libexec/sankasi/sankasi-autologin-helper \"$@\""));
    for script in ["image/build-deb.sh", "image/build-unified-deb.sh"] {
        let source = fs::read_to_string(repo.join(script)).unwrap();
        for installed in [
            "$STG/usr/libexec/sankasi/sankasi-autologin-helper",
            "$STG/usr/bin/sankasi-set-autologin",
            "$STG/usr/share/polkit-1/actions/com.sankasi.autologin.policy",
        ] {
            assert!(
                source.contains(installed),
                "{script} must install {installed}"
            );
        }
    }
}

#[test]
fn bl522_toml_reader_handles_comments_inline_tables_and_active_config_precedence() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        CONFIG,
        "initial_session={user='alice', command='session'}\n[default_session]\ncommand='greeter'\n",
    );
    assert_eq!(autologin::read_user(root.path()), Some("alice".into()));
    write(root.path(), ACTIVE_CONFIG, BASE);
    assert_eq!(
        autologin::read_user(root.path()),
        None,
        "active config is authoritative"
    );
    let text = autologin::edit(
        &fs::read_to_string(path(root.path(), CONFIG)).unwrap(),
        None,
    )
    .unwrap();
    assert!(text
        .parse::<DocumentMut>()
        .unwrap()
        .get("initial_session")
        .is_none());
}

#[test]
fn bl522_pkexec_context_cannot_redirect_privileged_writes_to_a_test_root() {
    let root = tempfile::tempdir().unwrap();
    let path = Some(root.path().to_path_buf());
    assert_eq!(
        autologin::helper_root(path.clone(), false, 1000).unwrap(),
        root.path()
    );
    assert_eq!(
        autologin::helper_root(path.clone(), true, 0).unwrap(),
        Path::new("/")
    );
    assert!(autologin::helper_root(path, true, 1000).is_err());
    assert!(autologin::helper_root(None, false, 1000).is_err());
    for path in ["relative", "/"] {
        assert!(autologin::helper_root(Some(path.into()), false, 1000).is_err());
    }
    for code in [126, 127] {
        let error = autologin::run_pkexec(&["/bin/sh".into(), "-c".into(), format!("exit {code}")])
            .unwrap_err();
        assert!(error.contains("did not approve"));
    }
}
