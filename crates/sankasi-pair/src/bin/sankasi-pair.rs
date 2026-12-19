//! BL10090: the `sankasi-pair` client CLI.
//!
//! This runs on the client (the test machine/the test laptop/PC5). The host side is a POSIX shell script — see
//! `tools/sankasi-pair-host-setup.sh` — because the row requires it to work on plain Debian with only waypipe
//! and openssh installed, which a packaged binary would not.
//!
//! The CLI is a thin driver over [`sankasi_pair`]: every decision it makes is a function in the library with a
//! test, and the commands that need a second machine (`apps`, `launch`, `latency`) are the only ones that
//! cannot be checked on the build host.

use std::process::{Command, Stdio};

use sankasi_pair::desktop::{self, RemoteApp};
use sankasi_pair::keys;
use sankasi_pair::latency;
use sankasi_pair::load;
use sankasi_pair::launch::{self, GpuMode, LaunchPlan, SshTarget};
use sankasi_pair::registry::{PairedHost, Registry};
use sankasi_pair::remote;

/// Where the host's helper is installed. It checks the pairing code and writes the restricted key line; the
/// forced-command wrapper it installs lives at `sankasi_pair::keys::WRAPPER_PATH`.
///
/// The environment can move it: `SANKASI_PAIR_HOST_HELPER` names the helper, which is what a check on a
/// machine where the setup script was run with --prefix, or as another user, needs.
fn host_helper() -> String {
    std::env::var("SANKASI_PAIR_HOST_HELPER")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| HOST_HELPER.to_string())
}

const HOST_HELPER: &str = "/usr/lib/sankasi/sankasi-pair-host";

fn main() {
    let code = match run(std::env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("sankasi-pair: {message}");
            1
        }
    };
    std::process::exit(code);
}

fn config_dir() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Some(std::path::PathBuf::from(dir));
        }
    }
    std::env::var("HOME").ok().map(|home| std::path::PathBuf::from(home).join(".config"))
}

fn registry_path() -> Option<std::path::PathBuf> {
    Some(config_dir()?.join("sankasi").join("pair").join("paired.json"))
}

fn usage() -> i32 {
    eprintln!(
        "usage: sankasi-pair <command>

  pair <user@host> [--name NAME] [--code CODE]   pair with a host, using the code its screen shows
  list                                          the hosts this machine is paired with
  unpair <name>                                  stop pairing with a host and revoke its key
  apps <name>                                    the applications the host offers
  launch <name> <app-id> [--document PATH] [--cpu]   run a host app as a window here
  plans <name> <app-id>                          print the launch commands without running them
  latency <name>                                measure a round trip to the host
  load <name>                                   the host's load and free memory (BL10091)
  refresh <host>                                 fetch a host's apps and cache them for the launcher
  remote [--stale]                               the cached host apps, or which lists are stale"
    );
    2
}

fn run(argv: Vec<String>) -> Result<i32, String> {
    let mut args = argv.into_iter();
    let Some(command) = args.next() else {
        return Ok(usage());
    };
    match command.as_str() {
        "pair" => cmd_pair(args.collect()),
        "list" => cmd_list(),
        "unpair" => cmd_unpair(args.collect()),
        "apps" => cmd_apps(args.collect()),
        "launch" => cmd_launch(args.collect()),
        "plans" => cmd_plans(args.collect()),
        "latency" => cmd_latency(args.collect()),
        "load" => cmd_load(args.collect()),
        "refresh" => cmd_refresh(args.collect()),
        "remote" => cmd_remote(args.collect()),
        "-h" | "--help" | "help" => Ok(usage()),
        other => Err(format!("unknown command '{other}'\n")),
    }
}

/// This machine's own name, for naming a pairing that was not given one. `None` when it cannot be read.
fn machine_name() -> Option<String> {
    let mut buf = [0u8; 255];
    // SAFETY: buf is 255 bytes and the call is told that length; a truncated name has no NUL and is dropped.
    let n = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if n != 0 {
        return None;
    }
    let name = std::ffi::CStr::from_bytes_until_nul(&buf).ok()?.to_string_lossy().trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Split a `user@host` into its parts.
fn parse_destination(text: &str) -> (String, String) {
    match text.split_once('@') {
        Some((user, host)) => (user.to_string(), host.to_string()),
        None => (String::new(), text.to_string()),
    }
}

/// The argv that hands the paired key to the host's helper: `ssh [-i KEY] [-p PORT] DEST
/// /usr/lib/sankasi/sankasi-pair-host accept CODE PUBLIC-KEY`. `identity` is None on the bootstrap retry,
/// which must be able to fall back to the machine's ordinary ssh credentials.
fn accept_argv(target: &SshTarget, identity: Option<&str>, code: &str, public_key: &str) -> Vec<String> {
    let mut argv = vec!["ssh".to_string()];
    if let Some(id) = identity {
        argv.push("-i".to_string());
        argv.push(id.to_string());
    }
    if target.port != 22 {
        argv.push("-p".to_string());
        argv.push(target.port.to_string());
    }
    argv.push(target.destination());
    argv.push(host_helper());
    argv.push("accept".to_string());
    argv.push(code.to_string());
    argv.push(public_key.to_string());
    argv
}

fn cmd_pair(mut args: Vec<String>) -> Result<i32, String> {
    let destination = args
        .iter()
        .position(|a| !a.starts_with("--"))
        .map(|i| args.remove(i))
        .ok_or_else(|| "pair needs a user@host\n".to_string())?;
    let mut name = None;
    let mut code = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" => {
                name = args.get(i + 1).cloned();
                i += 2;
            }
            "--code" => {
                code = args.get(i + 1).cloned();
                i += 2;
            }
            other => return Err(format!("pair: unknown option '{other}'\n")),
        }
    }

    let (user, host) = parse_destination(&destination);
    // BL10091: without --name the client is named after itself, not after the host. Two clients pairing with
    // one host each get a key of their own, and the host's `load` report and Settings rows say which machine
    // is which. A plain host name such as "pc6" is not a machine name either.
    let name = name.or_else(machine_name).unwrap_or_else(|| host.clone());
    let code = code
        .ok_or_else(|| "pair needs --code CODE, the six digits the host's screen shows\n".to_string())?;
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("pair: '{code}' is not a six-digit code\n"));
    }

    let dir = config_dir().ok_or_else(|| "no config directory (set HOME or XDG_CONFIG_HOME)\n".to_string())?;
    let key_path = keys::client_key_path(&dir.to_string_lossy(), &name);
    std::fs::create_dir_all(std::path::Path::new(&key_path).parent().unwrap())
        .map_err(|e| format!("pair: cannot create {}: {e}\n", key_path))?;

    // Generate the client's key if it is not there yet. An existing key is reused: re-pairing the same machine
    // should not orphan the key its other pairings point at.
    if !std::path::Path::new(&key_path).exists() {
        let status = Command::new("ssh-keygen")
            .args(keys::keygen_args(&key_path, &keys::key_tag(&name)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("pair: ssh-keygen failed to start: {e}\n"))?;
        if !status.success() {
            return Err(format!("pair: ssh-keygen exited with {status:?}\n"));
        }
    }
    let public_key = std::fs::read_to_string(format!("{key_path}.pub"))
        .map_err(|e| format!("pair: cannot read {key_path}.pub: {e}\n"))?;

    // Hand the key to the host's helper over an ssh login. The helper is what checks the code; the client
    // never writes to the host's authorized_keys itself.
    //
    // The paired key is NOT in the host's authorized_keys yet - that is the whole point of pairing - so the
    // accept login has to be able to fall back to the machine's ordinary ssh credentials (agent, default
    // identities, password); that first trust is what the person at the keyboard provides. OpenSSH's -i
    // suppresses the default identities (OpenSSH 10.0 on the test machine offered only the -i key and was denied), so the
    // paired key is passed first - it gets through on a re-pair, where the host already trusts it - and the
    // login is retried without -i when the host refuses it. Measured on the test machine -> pc6, 18 Dec.
    let target = SshTarget {
        user: user.clone(),
        host: host.clone(),
        port: 22,
        identity: key_path.clone(),
    };
    let mut refused = None;
    for identity in [Some(key_path.as_str()), None] {
        let argv = accept_argv(&target, identity, &code, public_key.trim());
        let status = Command::new(&argv[0])
            .args(&argv[1..])
            .status()
            .map_err(|e| format!("pair: ssh failed to start: {e}\n"))?;
        if status.success() {
            refused = None;
            break;
        }
        refused = Some(status);
    }
    if let Some(status) = refused {
        return Err(format!(
            "pair: the host refused the code (exit {status:?}). Check the six digits on its screen and try a new code.\n"
        ));
    }

    let mut registry = Registry::load(&registry_path().ok_or("no config directory\n")?)
        .map_err(|e| format!("pair: cannot read the paired-hosts file: {e}\n"))?;
    registry.add(PairedHost {
        name: name.clone(),
        user,
        host,
        port: 22,
        key_path,
        paired_at: now_secs(),
        last_used: None,
    });
    registry
        .save(&registry_path().ok_or("no config directory\n")?)
        .map_err(|e| format!("pair: cannot save the paired-hosts file: {e}\n"))?;
    println!("Paired with {name}. Its apps appear in Spotlight and the launcher, marked \"on {name}\".");
    Ok(0)
}

fn cmd_list() -> Result<i32, String> {
    let registry = load_registry()?;
    if registry.hosts.is_empty() {
        println!("No paired computers yet. Run: sankasi-pair pair <user@host> --code CODE");
        return Ok(0);
    }
    for host in registry.ordered() {
        let used = match host.last_used {
            Some(_) => "used".to_string(),
            None => "never used".to_string(),
        };
        println!("{}  {}  ({used})", host.name, host.tooltip());
    }
    Ok(0)
}

fn cmd_unpair(args: Vec<String>) -> Result<i32, String> {
    let name = args
        .first()
        .ok_or_else(|| "unpair needs a host name\n".to_string())?
        .clone();
    let path = registry_path().ok_or_else(|| "no config directory\n".to_string())?;
    let mut registry = Registry::load(&path).map_err(|e| format!("unpair: {e}\n"))?;
    let host = registry
        .get(&name)
        .cloned()
        .ok_or_else(|| format!("unpair: '{name}' is not a paired host\n"))?;
    if !registry.remove(&name) {
        return Err(format!("unpair: '{name}' is not a paired host\n"));
    }
    registry.save(&path).map_err(|e| format!("unpair: {e}\n"))?;

    // Revoke on the host too. Until this runs the host still accepts the client's key, so a failure here is
    // reported rather than swallowed: the maintainers asked for the pair to be gone.
    let target = SshTarget::from_host(&host, &host.key_path);
    let mut cmd = Command::new("ssh");
    cmd.arg("-i").arg(&host.key_path);
    if target.port != 22 {
        cmd.arg("-p").arg(target.port.to_string());
    }
    cmd.arg(target.destination())
        .arg(host_helper())
        .arg("unpair")
        .arg(&name);
    match cmd.status() {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!(
                "warning: {name} was removed here but the host still accepts its key (exit {status:?}). \
                 Remove the line tagged sankasi-pair@{name} from the host's ~/.ssh/authorized_keys."
            );
        }
        Err(e) => {
            eprintln!(
                "warning: {name} was removed here but the host could not be reached ({e}). \
                 Remove the line tagged sankasi-pair@{name} from the host's ~/.ssh/authorized_keys."
            );
        }
    }
    println!("Unpaired {name}.");
    Ok(0)
}

fn cmd_apps(args: Vec<String>) -> Result<i32, String> {
    let name = args
        .first()
        .ok_or_else(|| "apps needs a host name\n".to_string())?
        .clone();
    let host = paired_host(&name)?;
    let target = SshTarget::from_host(&host, &host.key_path);
    let output = Command::new("ssh")
        .arg("-i")
        .arg(&host.key_path)
        .args(target.ssh_args())
        .arg(target.destination())
        // The -- separator: OpenSSH 10 parses a command starting with -- as its own option otherwise.
        // Measured on the test machine -> pc6, 18 Dec.
        .arg("--")
        .arg("--list-apps")
        .output()
        .map_err(|e| format!("apps: ssh failed to start: {e}\n"))?;
    if !output.status.success() {
        return Err(format!(
            "apps: the host refused the request (exit {:?}). Run the host setup script on {} first.\n",
            output.status.code(),
            host.name
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut count = 0;
    for line in text.lines() {
        // The helper prints "id<TAB>Name<TAB>Icon".
        let mut fields = line.split('\t');
        let id = fields.next().unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let app_name = fields.next().unwrap_or(id).trim();
        println!("{app_name}\t{id}");
        count += 1;
    }
    if count == 0 {
        println!("The host offers no applications.");
    }
    Ok(0)
}

fn cmd_launch(args: Vec<String>) -> Result<i32, String> {
    let mut args = args.into_iter();
    let name = args.next().ok_or_else(|| "launch needs a host name and an app id\n".to_string())?;
    let app_id = args.next().ok_or_else(|| "launch needs a host name and an app id\n".to_string())?;
    let mut document = None;
    let mut cpu = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--document" => document = args.next(),
            "--cpu" => cpu = true,
            other => return Err(format!("launch: unknown option '{other}'\n")),
        }
    }

    let host = paired_host(&name)?;
    let attempts = launch_attempts(&host, &app_id, document.as_deref(), cpu)?;

    // The exit code of the last attempt that died on a signal, for the message the owner sees.
    let mut last: Option<i32> = None;
    for attempt in &attempts {
        let status = Command::new(&attempt.argv[0])
            .args(&attempt.argv[1..])
            .status()
            .map_err(|e| format!("launch: {} failed to start: {e}\n", attempt.argv[0]))?;
        let code = status.code();
        if !launch::needs_fallback(code) {
            mark_used(&host.name)?;
            return Ok(if status.success() { 0 } else { code.unwrap_or(1) });
        }
        last = code;
        eprintln!(
            "{} exited with signal ({}); retrying on the software renderer.",
            app_id,
            code.unwrap_or(0)
        );
    }
    mark_used(&host.name)?;
    Err(format!(
        "{} could not be launched on {} (last exit {:?}).\n",
        app_id,
        host.name,
        last.unwrap_or(0)
    ))
}

fn cmd_plans(args: Vec<String>) -> Result<i32, String> {
    let mut args = args.into_iter();
    let name = args.next().ok_or_else(|| "plans needs a host name and an app id\n".to_string())?;
    let app_id = args.next().ok_or_else(|| "plans needs a host name and an app id\n".to_string())?;
    let mut args2 = args;
    let mut document = None;
    let mut cpu = false;
    while let Some(arg) = args2.next() {
        match arg.as_str() {
            "--document" => document = args2.next(),
            "--cpu" => cpu = true,
            other => return Err(format!("plans: unknown option '{other}'\n")),
        }
    }
    let host = paired_host(&name)?;
    for attempt in launch_attempts(&host, &app_id, document.as_deref(), cpu)? {
        println!("[{:?}] {}", attempt.gpu, attempt.command_line());
    }
    Ok(0)
}

/// The launch attempts for an app on a paired host, best first, honouring --document and --cpu. Shared by
/// `launch` and `plans` so the printed plan is exactly the command the launch runs.
fn launch_attempts(
    host: &PairedHost,
    app_id: &str,
    document: Option<&str>,
    cpu: bool,
) -> Result<Vec<LaunchPlan>, String> {
    let app = fetch_app(host, app_id)?;
    let target = SshTarget::from_host(host, &host.key_path);
    let mut attempts = launch::attempts(&app, &target);
    if cpu {
        // the maintainers asked for the software renderer; skip the dmabuf attempt entirely.
        attempts.retain(|a| a.gpu == GpuMode::Cairo);
    }
    if let Some(path) = document {
        for attempt in attempts.iter_mut() {
            *attempt = launch::with_document(attempt.clone(), &app, path);
        }
    }
    Ok(attempts)
}

/// `load <host>`: the host's load and free memory, one line, as Settings > Paired Computers shows it.
fn cmd_load(args: Vec<String>) -> Result<i32, String> {
    let name = args
        .first()
        .ok_or_else(|| "load needs a host name\n".to_string())?
        .clone();
    let host = paired_host(&name)?;
    let target = SshTarget::from_host(&host, &host.key_path);
    let argv = load::probe_argv(&host.key_path, &target.destination());
    let output = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("load: ssh failed to start: {e}\n"))?;
    if !output.status.success() {
        return Err(format!(
            "load: {} did not answer (exit {:?}); run the host setup script on it again\n",
            host.name,
            output.status.code()
        ));
    }
    let line = String::from_utf8_lossy(&output.stdout);
    let Some(l) = load::HostLoad::parse(&host.name, line.trim()) else {
        // The host's own words, which is what says whether its helper knows `load` yet.
        let why = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "load: {} sent a line that is not a load report{}\n",
            host.name,
            if why.is_empty() { String::new() } else { format!(" ({why})") }
        ));
    };
    println!("{}: {}", host.name, l.summary());
    if let Some(w) = l.warning() {
        eprintln!("warning: {w}");
    }
    Ok(0)
}

fn cmd_latency(args: Vec<String>) -> Result<i32, String> {
    let name = args
        .first()
        .ok_or_else(|| "latency needs a host name\n".to_string())?
        .clone();
    let host = paired_host(&name)?;
    let target = SshTarget::from_host(&host, &host.key_path);
    let argv = latency::probe_argv(&host.key_path, &target.destination());
    let measurement = latency::measure(&argv, |argv| {
        Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            // Flatten: the probe wants one Result, not a Result of a Result.
            .and_then(|status| {
                if status.success() {
                    Ok(())
                } else {
                    Err(std::io::Error::other(format!(
                        "ssh exited with {status:?}"
                    )))
                }
            })
    });
    println!("{}: {}", host.name, latency::describe(&measurement));
    Ok(if measurement.rtt_ms.is_some() { 0 } else { 1 })
}

/// The app list the host offers, narrowed to one id.
///
/// The host is the only place that knows its own `.desktop` files, so the list is fetched through the
/// forced-command wrapper. A cached copy would go stale the moment the owner installs an app.
/// Ask a host for the applications it offers.
///
/// The host's wrapper prints `id<TAB>Name<TAB>Icon<TAB>Exec`, so the client never has to parse a `.desktop`
/// file it cannot see. One malformed line is skipped rather than failing the whole list.
fn fetch_apps(host: &PairedHost) -> Result<Vec<RemoteApp>, String> {
    let target = SshTarget::from_host(host, &host.key_path);
    let output = Command::new("ssh")
        .arg("-i")
        .arg(&host.key_path)
        .args(target.ssh_args())
        .arg(target.destination())
        // The -- separator: OpenSSH 10 parses a command starting with -- as its own option otherwise.
        // Measured on the test machine -> pc6, 18 Dec.
        .arg("--")
        .arg("--list-apps")
        .output()
        .map_err(|e| format!("cannot reach {}: {e}\n", host.name))?;
    if !output.status.success() {
        return Err(format!(
            "the host refused the request (exit {:?}); run the host setup script on {}\n",
            output.status.code(),
            host.name
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut apps = Vec::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        let id = fields.next().unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let app_name = fields.next().unwrap_or(id).trim().to_string();
        let icon = fields.next().unwrap_or("").trim().to_string();
        let exec = fields.next().unwrap_or("").trim().to_string();
        let (exec, takes_fields) = desktop::strip_field_codes(&exec);
        if exec.trim().is_empty() {
            continue;
        }
        apps.push(RemoteApp {
            id: id.to_string(),
            name: if app_name.is_empty() { id.to_string() } else { app_name },
            exec,
            takes_fields,
            icon,
        });
    }
    Ok(apps)
}

/// The one application with this id, from the host's list.
fn fetch_app(host: &PairedHost, app_id: &str) -> Result<RemoteApp, String> {
    fetch_apps(host)?
        .into_iter()
        .find(|app| app.id == app_id)
        .ok_or_else(|| format!("the host offers no application '{app_id}'\n"))
}

/// `refresh <host>`: fetch a host's application list and cache it for the launcher.
///
/// The launcher reads only the cache, so this is the command that keeps it current. Run it after installing an
/// app on the host, or on a schedule.
fn cmd_refresh(args: Vec<String>) -> Result<i32, String> {
    let name = args
        .first()
        .ok_or_else(|| "refresh needs a host name\n".to_string())?
        .clone();
    let host = paired_host(&name)?;
    let apps = fetch_apps(&host)?;
    let dir = config_dir().ok_or_else(|| "no config directory\n".to_string())?;
    let cached = remote::host_apps(&host.name, now_secs(), apps.clone());
    remote::write(&dir.to_string_lossy(), &cached)
        .map_err(|e| format!("refresh: cannot write the cache: {e}\n"))?;
    println!(
        "{} offers {} application(s); the launcher will show them marked \"on {}\".",
        host.name,
        apps.len(),
        host.name
    );
    Ok(0)
}

/// `remote`: the applications the paired hosts offer, as the launcher would show them.
fn cmd_remote(args: Vec<String>) -> Result<i32, String> {
    let mut only_stale = false;
    for arg in &args {
        match arg.as_str() {
            "--stale" => only_stale = true,
            other => return Err(format!("remote: unknown option '{other}'\n")),
        }
    }
    let dir = config_dir().ok_or_else(|| "no config directory\n".to_string())?;
    let config = dir.to_string_lossy().to_string();
    let now = now_secs();
    if only_stale {
        let stale = remote::cached_hosts(&config, now)
            .into_iter()
            .filter(|(_, stale)| *stale)
            .collect::<Vec<_>>();
        if stale.is_empty() {
            println!("Every cached host list is fresh.");
            return Ok(0);
        }
        for (name, _) in stale {
            println!("{name}");
        }
        return Ok(0);
    }
    let entries = remote::entries_for(&config);
    if entries.is_empty() {
        println!(
            "No cached host lists yet. Run: sankasi-pair refresh <host>\n"
        );
        return Ok(0);
    }
    for entry in &entries {
        println!("{}\t{}\t{}", entry.name, entry.app_id, entry.badge());
    }
    Ok(0)
}

fn paired_host(name: &str) -> Result<PairedHost, String> {
    let registry = load_registry()?;
    registry
        .get(name)
        .cloned()
        .ok_or_else(|| format!("'{name}' is not a paired host; run: sankasi-pair pair <user@host>\n"))
}

fn load_registry() -> Result<Registry, String> {
    let path = registry_path().ok_or_else(|| "no config directory\n".to_string())?;
    Registry::load(&path).map_err(|e| format!("cannot read the paired-hosts file: {e}\n"))
}

fn mark_used(name: &str) -> Result<(), String> {
    let path = registry_path().ok_or_else(|| "no config directory\n".to_string())?;
    let mut registry = Registry::load(&path).map_err(|e| format!("{e}\n"))?;
    registry.mark_used(name, now_secs());
    registry.save(&path).map_err(|e| format!("{e}\n"))
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn target(port: u16) -> SshTarget {
        SshTarget {
            user: "debian".to_string(),
            host: "51.81.155.224".to_string(),
            port,
            identity: "/home/u/.config/sankasi/pair/pc6-id".to_string(),
        }
    }

    #[test]
    fn the_accept_login_offers_the_paired_key_first() {
        let argv = accept_argv(&target(22), Some("/home/u/.config/sankasi/pair/pc6-id"), "313137", "ssh-ed25519 AAAx");
        assert_eq!(
            argv,
            vec![
                "ssh",
                "-i",
                "/home/u/.config/sankasi/pair/pc6-id",
                "debian@51.81.155.224",
                "/usr/lib/sankasi/sankasi-pair-host",
                "accept",
                "313137",
                "ssh-ed25519 AAAx",
            ]
        );
    }

    #[test]
    fn the_bootstrap_retry_carries_no_identity_so_ssh_falls_back_to_the_machines_own_credentials() {
        // OpenSSH 10 on the test machine: -i suppresses the default identities, so the retry that must reach the
        // agent/default keys/password carries no -i at all. Measured 18 Dec, the test machine -> pc6.
        let argv = accept_argv(&target(22), None, "313137", "ssh-ed25519 AAAx");
        assert!(!argv.contains(&"-i".to_string()), "the retry must not pin an identity: {argv:?}");
        assert_eq!(argv[1], "debian@51.81.155.224");
        assert_eq!(argv[argv.len() - 3], "accept");
    }

    #[test]
    fn a_non_default_port_is_passed_on_both_forms() {
        let with = accept_argv(&target(2222), Some("/k"), "111111", "pub");
        let without = accept_argv(&target(2222), None, "111111", "pub");
        for argv in [with, without] {
            let p = argv.iter().position(|a| a == "-p").expect("-p present");
            assert_eq!(argv[p + 1], "2222");
        }
    }
}
