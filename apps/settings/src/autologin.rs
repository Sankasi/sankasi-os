//! BL522: authorized greetd autologin edits. The UI only invokes pkexec; the
//! helper changes fixed paths, validates NSS users and stages atomic replacements.
use std::{
    fs,
    io::Write,
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use toml_edit::{value, DocumentMut, Item, Table};

pub const HELPER: &str = "/usr/bin/sankasi-set-autologin";
pub const CONFIG: &str = "/etc/greetd/config.toml";
pub const ACTIVE_CONFIG: &str = "/etc/greetd/sankasi.toml";
pub const FLAG: &str = "/etc/sankasi/autologin";
pub const SESSION: &str = "/usr/libexec/sankasi/start-session.sh";
const DEFAULT: &str = include_str!("../../../image/greetd/sankasi.toml");

pub fn valid_username(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && name.len() <= 256
}

pub fn request_change(
    username: Option<&str>,
    run: &dyn Fn(&[String]) -> Result<(), String>,
) -> Result<(), String> {
    if username.is_some_and(|u| !valid_username(u)) {
        return Err("invalid username".into());
    }
    let mut args = vec!["pkexec".into(), HELPER.into()];
    if let Some(user) = username {
        args.push(user.into());
    }
    run(&args)
}

pub fn run_pkexec(args: &[String]) -> Result<(), String> {
    let output = Command::new(&args[0])
        .args(&args[1..])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not request automatic login authorization: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(126) | Some(127) => {
            Err("The administrator did not approve the automatic login change".into())
        }
        _ => Err(format!(
            "Automatic login could not be changed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}
fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

pub fn read_user(root: &Path) -> Option<String> {
    let active = under(root, ACTIVE_CONFIG);
    let path = if fs::symlink_metadata(&active).is_ok() {
        active
    } else {
        under(root, CONFIG)
    };
    let document = fs::read_to_string(path).ok()?.parse::<DocumentMut>().ok()?;
    let session = document.get("initial_session")?;
    if session.get("command")?.as_str()?.trim().is_empty() {
        return None;
    }
    session
        .get("user")?
        .as_str()
        .filter(|u| valid_username(u))
        .map(str::to_string)
}

pub fn edit(content: &str, username: Option<&str>) -> Result<String, String> {
    if username.is_some_and(|u| !valid_username(u)) {
        return Err("invalid username".into());
    }
    let mut document = content
        .parse::<DocumentMut>()
        .map_err(|e| format!("Invalid greetd TOML: {e}"))?;
    if document
        .get("default_session")
        .and_then(|s| s.get("command"))
        .and_then(Item::as_str)
        .is_none()
    {
        return Err("greetd config has no default_session command; leaving it unchanged".into());
    }
    document.remove("initial_session");
    if let Some(user) = username {
        let mut session = Table::new();
        session.insert("command", value(SESSION));
        session.insert("user", value(user));
        document.insert("initial_session", Item::Table(session));
    }
    Ok(document.to_string())
}

struct Original {
    bytes: Option<Vec<u8>>,
    mode: u32,
    owner: Option<(u32, u32)>,
}
fn original(path: &Path) -> Result<Original, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err(format!("{} is not a regular file", path.display()));
            }
            Ok(Original {
                bytes: Some(fs::read(path).map_err(|e| e.to_string())?),
                mode: metadata.mode() & 0o777,
                owner: Some((metadata.uid(), metadata.gid())),
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Original {
            bytes: None,
            mode: 0o644,
            owner: None,
        }),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}
fn stage(
    path: &Path,
    bytes: &[u8],
    metadata: &Original,
) -> Result<tempfile::NamedTempFile, String> {
    let parent = path.parent().ok_or("missing config parent")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(bytes).map_err(|e| e.to_string())?;
    if let Some((uid, gid)) = metadata.owner {
        // Preserve administrator ownership; unprivileged test files have our UID.
        let rc = unsafe { libc::fchown(temp.as_file().as_raw_fd(), uid, gid) };
        if rc != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(metadata.mode))
        .map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    Ok(temp)
}
struct Change {
    path: PathBuf,
    old: Original,
    new: Option<tempfile::NamedTempFile>,
}
fn commit(change: &mut Change) -> Result<(), String> {
    if let Some(temp) = change.new.take() {
        temp.persist(&change.path).map_err(|e| e.to_string())?;
    } else if change.old.bytes.is_some() {
        fs::remove_file(&change.path).map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn restore(change: &Change) -> Result<(), String> {
    if let Some(bytes) = &change.old.bytes {
        stage(&change.path, bytes, &change.old)?
            .persist(&change.path)
            .map_err(|e| e.to_string())?;
    } else if change.path.exists() {
        fs::remove_file(&change.path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Tests pass a private filesystem root. Production always passes `/`.
pub fn apply(root: &Path, username: Option<&str>) -> Result<(), String> {
    if let Some(user) = username {
        if !valid_username(user) {
            return Err("invalid username".into());
        }
        // NSS lookup through getent passwd: no shell interpolation or caller PATH.
        let lookup = Command::new("/usr/bin/getent")
            .args(["passwd", user])
            .output()
            .map_err(|e| e.to_string())?;
        if !lookup.status.success() {
            return Err(format!("user '{user}' does not exist"));
        }
    }
    let directory = under(root, "/etc/greetd");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(directory.join(".sankasi-autologin.lock"))
        .map_err(|e| e.to_string())?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let primary = under(root, CONFIG);
    let active = under(root, ACTIVE_CONFIG);
    let active_present = match fs::symlink_metadata(&active) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.to_string()),
    };
    let mut paths = vec![primary.clone()];
    if active_present {
        paths.push(active.clone());
    }
    let mut changes = Vec::new();
    for path in paths {
        let old = original(&path)?;
        let content = match &old.bytes {
            Some(bytes) => String::from_utf8(bytes.clone()).map_err(|e| e.to_string())?,
            None if active_present => fs::read_to_string(&active).map_err(|e| e.to_string())?,
            None => DEFAULT.to_string(),
        };
        let text = edit(&content, username)?;
        let new = Some(stage(&path, text.as_bytes(), &old)?);
        changes.push(Change { path, old, new });
    }
    // This flag is consumed by package postinst; keeping it in sync preserves
    // the user's choice during upgrades. Stage every file before changing any.
    let path = under(root, FLAG);
    let old = original(&path)?;
    let new = username
        .map(|u| stage(&path, format!("{u}\n").as_bytes(), &old))
        .transpose()?;
    changes.push(Change { path, old, new });
    for index in 0..changes.len() {
        if let Err(error) = commit(&mut changes[index]) {
            let rollback: Vec<_> = changes[..index]
                .iter()
                .rev()
                .filter_map(|c| restore(c).err())
                .collect();
            return Err(format!("{error}; rollback errors: {rollback:?}"));
        }
    }
    for path in [&directory, &under(root, "/etc/sankasi")] {
        if path.exists() {
            fs::File::open(path)
                .and_then(|f| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl10106_initial_session_uses_autologin_pam_and_keeps_greeter_fallback() {
        let out = edit(DEFAULT, Some("ciyora")).unwrap();
        let doc = out.parse::<DocumentMut>().unwrap();
        assert!(doc["initial_session"]["service"].is_none(), "greetd uses general.service for initial_session");
        assert_eq!(doc["default_session"]["command"].as_str(), Some("/usr/bin/sankasi-greeter-session"));
    }
}

pub fn helper_main(args: Vec<String>) -> Result<(), String> {
    if args.len() > 1 {
        return Err("usage: sankasi-set-autologin [username]".into());
    }
    let username = args.first().map(String::as_str);
    if username.is_some_and(|u| !valid_username(u)) {
        return Err("invalid username".into());
    }
    // pkexec cleans the environment and sets PKEXEC_UID. Explicitly ignore the
    // test root in that context, even if a caller manages to preserve it.
    let root = helper_root(
        std::env::var_os("SANKASI_TEST_ROOT").map(PathBuf::from),
        std::env::var_os("PKEXEC_UID").is_some(),
        unsafe { libc::geteuid() },
    )?;
    apply(&root, username)
}

/// Resolve the privilege boundary without filesystem effects. An authorized
/// invocation never accepts filesystem paths from the calling environment.
pub fn helper_root(
    test_root: Option<PathBuf>,
    via_pkexec: bool,
    euid: u32,
) -> Result<PathBuf, String> {
    let test_root = if via_pkexec { None } else { test_root };
    if test_root
        .as_ref()
        .is_some_and(|p| !p.is_absolute() || p == Path::new("/"))
    {
        return Err("test root must be a private absolute directory".into());
    }
    if test_root.is_none() && euid != 0 {
        return Err("administrator authorization through pkexec is required".into());
    }
    Ok(test_root.unwrap_or_else(|| PathBuf::from("/")))
}
