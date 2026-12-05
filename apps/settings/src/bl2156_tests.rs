//! BL2156: the Users pane against AccountsService's D-Bus API as implemented by a small python-dbusmock template written here (dbusmock
//! ships none for accountsservice) and python-dbusmock's own `polkitd` template, on a private system bus (`dbusmock_harness`). Nothing
//! is the real daemon: the template does what accountsservice does through useradd and userdel on private passwd, group and
//! shadow files and a private home folder root, so "getent" here means those private files (NSS cannot be pointed elsewhere).
//! Settings' own busctl, openssl and pkcheck run for real against the bus. Automatic login is not an accountsservice feature in
//! Settings (it edits the greetd configuration through a polkit helper): it is checked through the helper's own writer on a private
//! root for the account that runs the test, because that writer asks NSS whether the account exists.
use crate::dbusmock_harness::MockBus;
use crate::panels::hits::{self, Act};
use crate::pane_clicks::{click, open, redraw};

const TEMPLATE: &str = r##"
import os
import shutil
import dbus
from dbusmock import MOCK_IFACE

BUS_NAME = "org.freedesktop.Accounts"
MAIN_OBJ = "/org/freedesktop/Accounts"
MAIN_IFACE = "org.freedesktop.Accounts"
USER_IFACE = "org.freedesktop.Accounts.User"
SYSTEM_BUS = True


def load(mock, parameters):
    mock.users = {}
    mock.next_uid = 1001
    mock.AddMethods(MAIN_IFACE, [
        ("CreateUser", "ssi", "o", "ret = self.SkCreate(args[0], args[1], args[2])"),
        ("FindUserByName", "s", "o", "ret = self.SkFind(args[0])"),
        ("ListCachedUsers", "", "ao", "ret = self.SkList()"),
        ("DeleteUser", "xb", "", "self.SkDelete(args[0], args[1])"),
    ])
    # the accounts that exist when the service starts (BL2286: the pane lists what the service reports)
    group = open(os.environ["SK_GROUP"]).read().splitlines()
    admins = [m for l in group if l.startswith("sudo:") for m in l.split(":")[3].split(",")]
    for line in open(os.environ["SK_PASSWD"]):
        f = line.strip().split(":")
        if len(f) >= 7 and int(f[2]) >= 1000:
            _register(mock, f[0], f[4].split(",")[0], int(f[2]), 1 if f[0] in admins else 0, f[5])
            mock.next_uid = max(mock.next_uid, int(f[2]) + 1)


def _path(uid):
    return "/org/freedesktop/Accounts/User%d" % uid


def _register(mock, name, real, uid, kind, home):
    path = _path(uid)
    mock.AddObject(path, USER_IFACE,
        {"UserName": name, "RealName": real, "Uid": dbus.UInt64(uid), "AccountType": dbus.Int32(kind), "HomeDirectory": home, "IconFile": "", "Locked": False, "AutomaticLogin": False, "Shell": "/bin/bash", "SystemAccount": False},
        [
            ("SetPassword", "ss", "", "import os\nopen(os.environ['SK_SHADOW'], 'a').write(self.path.rsplit('/', 1)[1] + ':' + args[0] + '\\n')"),
            ("SetIconFile", "s", "", "self.Set('org.freedesktop.Accounts.User', 'IconFile', args[0])"),
        ])
    mock.users[uid] = name
    return path


@dbus.service.method(MOCK_IFACE, in_signature="ssi", out_signature="o")
def SkCreate(self, name, real, kind):
    passwd = os.environ["SK_PASSWD"]
    if any(line.split(":")[0] == name for line in open(passwd)):
        raise dbus.exceptions.DBusException("user %s exists" % name, name="org.freedesktop.Accounts.Error.UserExists")
    uid = self.next_uid
    self.next_uid += 1
    home = os.path.join(os.environ["SK_HOME"], name)
    os.makedirs(home)
    open(os.path.join(home, ".profile"), "w").write("# home of %s\n" % name)
    open(passwd, "a").write("%s:x:%d:%d:%s,,,:%s:/bin/bash\n" % (name, uid, uid, real, home))
    if kind == 1:
        group = os.environ["SK_GROUP"]
        lines = open(group).read().splitlines()
        lines = [(l + ("," if l.rstrip().endswith(tuple("abcdefghijklmnopqrstuvwxyz0123456789")) else "") + name) if l.startswith("sudo:") else l for l in lines]
        open(group, "w").write("\n".join(lines) + "\n")
    path = _register(self, name, real, uid, kind, home)
    self.users[uid] = name
    return path


@dbus.service.method(MOCK_IFACE, in_signature="s", out_signature="o")
def SkFind(self, name):
    for uid, n in self.users.items():
        if n == name:
            return _path(uid)
    raise dbus.exceptions.DBusException("no such user", name="org.freedesktop.Accounts.Error.Failed")


@dbus.service.method(MOCK_IFACE, in_signature="", out_signature="ao")
def SkList(self):
    return [dbus.ObjectPath(_path(u)) for u in sorted(self.users)]


@dbus.service.method(MOCK_IFACE, in_signature="xb", out_signature="")
def SkDelete(self, uid, remove_files):
    name = self.users.pop(uid, None)
    if name is None:
        raise dbus.exceptions.DBusException("no such uid", name="org.freedesktop.Accounts.Error.Failed")
    passwd = os.environ["SK_PASSWD"]
    kept = [l for l in open(passwd).read().splitlines() if l.split(":")[0] != name]
    open(passwd, "w").write("\n".join(kept) + "\n")
    self.RemoveObject(_path(uid))
    if remove_files:
        shutil.rmtree(os.path.join(os.environ["SK_HOME"], name), ignore_errors=True)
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
        crate::panels::users_flow::reset();
    }
}

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

fn cached_users(bus: &MockBus) -> String {
    bus.python("a = dbus.Interface(bus.get_object('org.freedesktop.Accounts', '/org/freedesktop/Accounts'), 'org.freedesktop.Accounts')\nprint(' '.join(sorted(str(p) for p in a.ListCachedUsers())))")
}

fn current_os_user() -> String {
    let o = std::process::Command::new("whoami").output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[test]
fn bl2156_users_pane_adds_lists_sets_autologin_and_removes_with_keep_files_through_dbusmock_accountsservice() {
    let mut bus = MockBus::start();
    let dir = bus.dir().to_path_buf();
    let (passwd, group, shadow, homes, greetd) = (dir.join("passwd"), dir.join("group"), dir.join("shadow"), dir.join("home"), dir.join("greetd-root"));
    std::fs::create_dir_all(homes.join("robin")).unwrap();
    std::fs::write(&passwd, format!("robin:x:1000:1000:Robin User,,,:{}/robin:/bin/bash\n", homes.display())).unwrap();
    std::fs::write(&group, "sudo:x:27:robin\n").unwrap();
    std::fs::write(&shadow, "").unwrap();
    std::fs::create_dir_all(&greetd).unwrap();
    let template = dir.join("sk_accounts.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    bus.mock_env(
        template.to_str().unwrap(),
        "org.freedesktop.Accounts",
        &[("SK_PASSWD", passwd.to_str().unwrap()), ("SK_GROUP", group.to_str().unwrap()), ("SK_SHADOW", shadow.to_str().unwrap()), ("SK_HOME", homes.to_str().unwrap())],
    );
    bus.mock("polkitd", "org.freedesktop.PolicyKit1");
    bus.python("p = dbus.Interface(bus.get_object('org.freedesktop.PolicyKit1', '/org/freedesktop/PolicyKit1/Authority'), 'org.freedesktop.DBus.Mock')\np.SetAllowed(['org.freedesktop.accounts.user-administration'])");
    let mut env = Env(Vec::new());
    env.set("SANKASI_TEST_PASSWD", &passwd);
    env.set("SANKASI_TEST_GROUP", &group);
    env.set("SANKASI_TEST_HOME_ROOT", &homes);
    env.set("SANKASI_TEST_GREETD_ROOT", &greetd);
    env.set("LOGNAME", "robin");
    crate::accounts::remove_fake_accounts();
    crate::panels::users_flow::reset();

    // Add User: the form, then CreateUser and SetPassword on the service
    let mut s = open("Users");
    let add = hits::all().into_iter().find(|h| matches!(&h.act, Act::AddUser { username, .. } if username.is_empty())).expect("Add User");
    s.handle_click(add.x + 10, add.y + 10);
    redraw(&s);
    s.input_text("Ada Lovelace");
    assert!(click(&mut s, &Act::FlowField(2)));
    s.input_text("hunter22-ok");
    assert!(click(&mut s, &Act::FlowField(3)));
    s.input_text("hunter22-ok");
    assert!(click(&mut s, &Act::FlowAdmin));
    let done = hits::perform(&Act::FlowSubmit).expect("CreateUser through busctl");
    assert!(done.starts_with("add user ada"), "{done}");

    // the account exists as the service made it: passwd line, administrator group, private home, a crypt hash, a user object
    let entries = std::fs::read_to_string(&passwd).unwrap();
    let line = entries.lines().find(|l| l.starts_with("ada:")).expect("ada is in the passwd file");
    assert!(line.starts_with("ada:x:1001:1001:Ada Lovelace"), "{line}");
    assert!(std::fs::read_to_string(&group).unwrap().contains("sudo:x:27:robin,ada"), "type 1 is an administrator");
    assert!(homes.join("ada/.profile").exists());
    assert!(std::fs::read_to_string(&shadow).unwrap().starts_with("User1001:$6$"), "SetPassword got a crypt(3) hash");
    assert!(cached_users(&bus).contains("/org/freedesktop/Accounts/User1001"));
    // and the pane lists it without a restart
    redraw(&s);
    assert!(acts().contains(&Act::UserDetails("ada".into())), "the new account is listed");
    assert!(!acts().contains(&Act::FlowSubmit), "the form is gone");

    // Automatic login stores the choice and reads it back (the account running the test: the helper's writer asks NSS)
    let me = current_os_user();
    assert_eq!(crate::accounts::get_autologin_user(), None);
    hits::perform(&Act::Autologin(Some(me.clone()))).expect("autologin written");
    assert_eq!(crate::accounts::get_autologin_user(), Some(me.clone()));
    hits::perform(&Act::Autologin(None)).expect("autologin cleared");
    assert_eq!(crate::accounts::get_autologin_user(), None);

    // Remove with Keep files: polkit (the dbusmock polkitd allows the action), then DeleteUser(uid, false): the account goes, the home stays
    redraw(&s);
    let asked = hits::perform(&Act::UserRemoveAsk("ada".into())).expect("pkcheck through the private polkit");
    assert!(asked.contains("keep or delete"), "{asked}");
    redraw(&s);
    assert!(acts().contains(&Act::FlowKeep));
    hits::perform(&Act::FlowKeep).expect("DeleteUser through busctl");
    assert!(!std::fs::read_to_string(&passwd).unwrap().lines().any(|l| l.starts_with("ada:")), "the account is gone from passwd");
    assert!(!cached_users(&bus).contains("User1001"), "the service dropped the account");
    assert!(homes.join("ada/.profile").exists(), "Keep files leaves the home folder");
    redraw(&s);
    assert!(!acts().contains(&Act::UserDetails("ada".into())), "the list no longer shows it");
}
