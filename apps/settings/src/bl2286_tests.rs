//! BL2286: Settings > Users lists the accounts AccountsService reports (`ListCachedUsers` and each account's `org.freedesktop.Accounts.User`
//! properties) and reads /etc/passwd only when the daemon is absent, saying so on the pane. A python-dbusmock service written here plays
//! the daemon on a private system bus (`dbusmock_harness`, nothing is the real daemon); Settings' own busctl talks to it. System accounts
//! (uid under 1000, SystemAccount, nologin or false shells) are never listed, from either source.
use crate::accounts::{self, UsersSource};
use crate::dbusmock_harness::MockBus;
use crate::pane_clicks::{open, redraw};

const TEMPLATE: &str = r##"
import os
import dbus

BUS_NAME = "org.freedesktop.Accounts"
MAIN_OBJ = "/org/freedesktop/Accounts"
MAIN_IFACE = "org.freedesktop.Accounts"
USER_IFACE = "org.freedesktop.Accounts.User"
SYSTEM_BUS = True

# (name, real name, uid, account type, icon, locked, automatic login, shell, system account)
USERS = [
    ("robin", "Robin K", 1000, 1, os.environ.get("SK_ICON", ""), False, True, "/bin/bash", False),
    ("ana", "Ana Diaz", 1001, 0, "", True, False, "/bin/zsh", False),
    ("daemon", "daemon", 1, 1, "", False, False, "/usr/sbin/nologin", True),
    ("svc", "Service", 1002, 0, "", False, False, "/usr/sbin/nologin", False),
    ("low", "Low uid", 999, 0, "", False, False, "/bin/bash", False),
]


def load(mock, parameters):
    paths = []
    for name, real, uid, kind, icon, locked, auto, shell, system in USERS:
        path = "/org/freedesktop/Accounts/User%d" % uid
        paths.append(dbus.ObjectPath(path))
        mock.AddObject(path, USER_IFACE, {
            "UserName": name, "RealName": real, "Uid": dbus.UInt64(uid), "AccountType": dbus.Int32(kind), "IconFile": icon,
            "Locked": locked, "AutomaticLogin": auto, "Shell": shell, "SystemAccount": system,
        }, [])
    mock.AddMethods(MAIN_IFACE, [("ListCachedUsers", "", "ao", "ret = %r" % ([str(p) for p in paths],))])
"##;

struct Env(Vec<&'static str>);
impl Env {
    fn set(&mut self, key: &'static str, value: impl AsRef<std::ffi::OsStr>) {
        crate::tenv::set_var(key, value);
        self.0.push(key);
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        for k in &self.0 {
            crate::tenv::remove_var(k);
        }
    }
}

fn texts() -> Vec<String> {
    crate::panels::USERS_TEXT.with(|t| t.borrow().clone())
}

fn names(users: &[accounts::UserAccount]) -> Vec<&str> {
    users.iter().map(|u| u.username.as_str()).collect()
}

#[test]
fn bl2286_users_come_from_accountsservice_and_from_passwd_with_a_note_when_the_daemon_is_absent_and_system_accounts_are_never_listed() {
    let mut bus = MockBus::start();
    let dir = bus.dir().to_path_buf();
    let icon = dir.join("robin.png");
    std::fs::write(&icon, b"png").unwrap();
    let template = dir.join("sk_accounts_list.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    bus.mock_env(template.to_str().unwrap(), "org.freedesktop.Accounts", &[("SK_ICON", icon.to_str().unwrap())]);
    // the fallback files live outside the bus directory, which goes with the bus
    let files = tempfile::tempdir().unwrap();
    let passwd = files.path().join("passwd");
    let group = files.path().join("group");
    std::fs::write(
        &passwd,
        "root:x:0:0:root:/root:/bin/bash\ndaemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\nsvc:x:1002:1002:Service:/var/svc:/usr/sbin/nologin\n\
         low:x:999:999::/home/low:/bin/bash\nrobin:x:1000:1000:Robin K,,,:/home/robin:/bin/bash\nana:x:1001:1001:Ana Diaz,,,:/home/ana:/bin/zsh\n\
         nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n",
    )
    .unwrap();
    std::fs::write(&group, "sudo:x:27:robin\n").unwrap();
    let mut env = Env(Vec::new());
    env.set("SANKASI_TEST_PASSWD", &passwd);
    env.set("SANKASI_TEST_GROUP", &group);
    accounts::remove_fake_accounts();
    accounts::invalidate_users();

    // with the daemon: exactly its non-system accounts, with their names, types, avatars, Locked and AutomaticLogin
    let users = accounts::list_users();
    assert_eq!(accounts::users_source(), UsersSource::Daemon);
    assert_eq!(names(&users), ["robin", "ana"], "system accounts, the nologin shell and the low uid are not listed: {users:?}");
    let (robin, ana) = (&users[0], &users[1]);
    assert_eq!((robin.real_name.as_str(), robin.uid, robin.is_admin, robin.locked, robin.automatic_login), ("Robin K", 1000, true, false, true));
    assert_eq!(robin.avatar_path.as_deref(), icon.to_str(), "the avatar is the daemon's IconFile");
    assert_eq!((ana.real_name.as_str(), ana.uid, ana.is_admin, ana.locked, ana.automatic_login), ("Ana Diaz", 1001, false, true, false));
    assert_eq!(ana.avatar_path, None, "an empty IconFile is no avatar");
    // the pane lists the same people and carries no note
    let _s = open("Users");
    redraw(&_s);
    let acts: Vec<_> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&crate::panels::hits::Act::UserDetails("robin".into())) && acts.contains(&crate::panels::hits::Act::UserDetails("ana".into())));
    assert!(!acts.contains(&crate::panels::hits::Act::UserDetails("svc".into())));
    assert!(!texts().iter().any(|t| t.contains("/etc/passwd")), "no fallback note with the daemon: {:?}", texts());

    // the daemon goes away: /etc/passwd is the fallback, the same two accounts, and the pane says where the list comes from
    drop(bus);
    accounts::invalidate_users();
    let users = accounts::list_users();
    assert_eq!(accounts::users_source(), UsersSource::Passwd);
    assert_eq!(names(&users), ["robin", "ana"], "root, daemon, the nologin shell, uid 999 and nobody are not listed from passwd either: {users:?}");
    assert!(users[0].is_admin && !users[1].is_admin, "types from the sudo group");
    redraw(&_s);
    assert!(
        texts().iter().any(|t| t == "Accounts are read from /etc/passwd: the accounts service is not running."),
        "the pane says the list is /etc/passwd's: {:?}",
        texts()
    );
    for u in accounts::list_users() {
        assert!(u.uid >= 1000 && u.uid < 65534, "{u:?}");
    }
}

#[test]
fn bl2286_the_property_lines_of_an_account_are_read_as_busctl_prints_them() {
    let lines = "s \"robin\"\ns \"Robin \\\"S\\\" K\"\nt 1000\ni 1\ns \"\"\nb false\nb true\ns \"/bin/bash\"\nb false\n";
    let u = accounts::parse_user_properties_for_tests(lines).unwrap();
    assert_eq!((u.username.as_str(), u.real_name.as_str(), u.uid, u.is_admin, u.locked, u.automatic_login), ("robin", "Robin \"S\" K", 1000, true, false, true));
    assert!(accounts::parse_user_properties_for_tests(&lines.replace("t 1000", "t 999")).is_none());
    assert!(accounts::parse_user_properties_for_tests(&lines.replace("\"/bin/bash\"", "\"/usr/sbin/nologin\"")).is_none());
    assert!(accounts::parse_user_properties_for_tests("s \"x\"\n").is_none(), "a short answer is no account");
}

/// BL4373 (owner, the test laptop: "who is greetd? I dont have password"): the Users pane never lists a system account by name, whatever uid or shell it has.
#[test]
fn bl4373_a_greetd_account_is_never_listed_in_the_users_pane() {
    let lines = |name: &str, uid: &str, shell: &str| format!("s \"{name}\"\ns \"\"\nt {uid}\ni 0\ns \"\"\nb false\nb false\ns \"{shell}\"\nb false\n");
    assert!(accounts::parse_user_properties_for_tests(&lines("robin", "1000", "/bin/bash")).is_some());
    assert!(accounts::parse_user_properties_for_tests(&lines("_greetd", "1500", "/bin/bash")).is_none(), "a leading underscore");
    assert!(accounts::parse_user_properties_for_tests(&lines("greetd", "1501", "/bin/bash")).is_none());
    assert!(accounts::parse_user_properties_for_tests(&lines("sync", "1502", "/bin/sync")).is_none(), "not a login shell");
    assert!(accounts::parse_user_properties_for_tests(&lines("empty", "1503", "")).is_none(), "an empty shell");
}
