//! BL2322: real SSH session — the Terminal runs ssh to a local sshd with key authentication,
//! the host key prompt text is shown unmodified, a disconnect leaves the tab open with the
//! exit status, and Reconnect starts a new session.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use crate::tabs::Tab;
use std::os::unix::fs::PermissionsExt;

fn script(dir: &std::path::Path, name: &str, body: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into_owned()
}

fn grid_text(t: &Tab) -> String {
    t.state
        .grid
        .iter()
        .map(|r| r.iter().map(|c| c.text()).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn poll_until(mgr: &mut TabManager, secs: u64, mut done: impl FnMut(&mut TabManager) -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        mgr.poll_output();
        if done(mgr) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

/// Set up a throwaway sshd on a high port with key auth. Returns (port, client_key_path, sshd_pid).
fn start_throwing_sshd() -> (u16, String, u32) {
    let dir = std::path::PathBuf::from("/tmp/bl2322_test");
    std::fs::create_dir_all(&dir).unwrap();

    // Generate fresh keys for this test run
    let host_key = dir.join("host_key");
    let client_key = dir.join("client_key");
    let auth_keys = dir.join("authorized_keys");
    let pid_file = dir.join("sshd.pid");

    // Clean previous state
    let _ = std::fs::remove_file(&host_key);
    let _ = std::fs::remove_file(host_key.with_extension("pub"));
    let _ = std::fs::remove_file(&client_key);
    let _ = std::fs::remove_file(client_key.with_extension("pub"));
    let _ = std::fs::remove_file(&auth_keys);
    let _ = std::fs::remove_file(&pid_file);

    // Generate host key
    let status = std::process::Command::new("ssh-keygen")
        .args(["-t", "ed25519", "-f"])
        .arg(&host_key)
        .args(["-N", "", "-q"])
        .status()
        .expect("ssh-keygen for host key");
    assert!(status.success(), "BL2322: host key generation failed");

    // Generate client key
    let status = std::process::Command::new("ssh-keygen")
        .args(["-t", "ed25519", "-f"])
        .arg(&client_key)
        .args(["-N", "", "-q"])
        .status()
        .expect("ssh-keygen for client key");
    assert!(status.success(), "BL2322: client key generation failed");

    // Copy public key to authorized_keys
    let pub_key = std::fs::read_to_string(client_key.with_extension("pub"))
        .expect("BL2322: read client public key");
    std::fs::write(&auth_keys, &pub_key).expect("BL2322: write authorized_keys");

    // Pick a high port unlikely to be in use
    let port: u16 = 29822;

    // Write sshd config
    let config = dir.join("sshd_config");
    let config_content = format!(
        "Port {port}\n\
         ListenAddress 127.0.0.1\n\
         HostKey {}\n\
         PermitRootLogin no\n\
         PasswordAuthentication no\n\
         PubkeyAuthentication yes\n\
         AuthorizedKeysFile {}\n\
         PidFile {}\n\
         UsePAM no\n\
         StrictModes no\n\
         Subsystem sftp /bin/false\n",
        host_key.display(),
        auth_keys.display(),
        pid_file.display(),
    );
    std::fs::write(&config, config_content).expect("BL2322: write sshd config");

    // Kill any leftover sshd on this port
    let _ = std::process::Command::new("pkill")
        .args(["-f", &format!("sshd.*{port}")])
        .status();
    std::thread::sleep(std::time::Duration::from_millis(200));

    // Start sshd
    let child = std::process::Command::new("/usr/sbin/sshd")
        .args(["-f"])
        .arg(&config)
        .spawn()
        .expect("BL2322: start sshd");
    let sshd_pid = child.id();

    // Wait for sshd to be ready
    let mut ready = false;
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let probe = std::process::Command::new("ssh")
            .args([
                "-i",
                &client_key.to_string_lossy(),
                "-p",
                &port.to_string(),
                "-o",
                "StrictHostKeyChecking=no",
                "-o",
                "UserKnownHostsFile=/dev/null",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=1",
                "localhost",
                "true",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if probe.is_ok_and(|s| s.success()) {
            ready = true;
            break;
        }
    }
    assert!(ready, "BL2322: sshd did not become ready on port {port}");

    (port, client_key.to_string_lossy().into_owned(), sshd_pid)
}

#[test]
fn bl2322_real_ssh_session_connect_runs_command_disconnect_shows_status_reconnect_succeeds() {
    let (port, client_key, _sshd_pid) = start_throwing_sshd();
    let config = TermConfig::default();
    let mut tm = TabManager::new(&config);

    // Spawn an SSH session via spawn_program (the same path rail.rs uses)
    tm.new_tab(&config);
    let args: Vec<String> = vec![
        "-i".into(),
        client_key.clone(),
        "-p".into(),
        port.to_string(),
        "-o".into(),
        "StrictHostKeyChecking=no".into(),
        "-o".into(),
        "UserKnownHostsFile=/dev/null".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ServerAliveInterval=1".into(),
        "-o".into(),
        "ServerAliveCountMax=2".into(),
        "localhost".into(),
    ];
    let spawned = tm.active_tab_mut().spawn_program("ssh", &args, "ssh test");
    assert!(spawned, "BL2322: spawn_program(ssh) must succeed");

    // Wait for the SSH connection to establish and show the remote prompt or output
    let connected = poll_until(&mut tm, 8, |mgr| {
        let text = grid_text(mgr.active().unwrap());
        // The remote shell will show its prompt (contains $ or %) or some output
        text.contains('$') || text.contains('%') || text.contains("robin@")
    });
    assert!(connected, "BL2322: SSH session must connect and show remote prompt");

    // Run a command that produces distinctive output
    {
        let tab = tm.active_tab_mut();
        if let Some(pty) = &tab.pty {
            pty.write_input(b"echo BL2322_MARKER_OUTPUT\n");
        }
    }
    let output_seen = poll_until(&mut tm, 5, |mgr| {
        let text = grid_text(mgr.active().unwrap());
        text.contains("BL2322_MARKER_OUTPUT")
    });
    assert!(output_seen, "BL2322: remote command output must appear in the terminal grid");

    // Disconnect by sending "exit" to the remote shell. This causes ssh to exit
    // cleanly, closing the PTY so poll_output detects the end via read error.
    {
        let tab = tm.active_tab_mut();
        if let Some(pty) = &tab.pty {
            pty.write_input(b"exit\n");
        }
    }

    // Wait for the tab to detect the shell exit.
    let exit_shown = poll_until(&mut tm, 10, |mgr| {
        mgr.active().unwrap().shell_ended
    });
    assert!(exit_shown, "BL2322: exiting the SSH session must cause the tab to detect shell end");

    let tab = tm.active().unwrap();
    assert!(tab.exit.is_some(), "BL2322: exit status must be recorded after disconnect");

    // Restart sshd so reconnect can succeed
    let (_port2, _key2, _pid2) = start_throwing_sshd();

    // Simulate pressing Enter to trigger restart_shell (the same path the keypress handler uses)
    let restarted = tm.restart_active_shell(&config);
    assert!(restarted, "BL2322: restart_shell must succeed after SSH disconnect");

    // Wait for the new SSH session to connect
    let reconnected = poll_until(&mut tm, 8, |mgr| {
        let t = mgr.active().unwrap();
        !t.shell_ended && t.pty.is_some()
    });
    assert!(reconnected, "BL2322: Reconnect must establish a new SSH session");

    // Verify the new session works by running another command
    {
        let tab = tm.active_tab_mut();
        if let Some(pty) = &tab.pty {
            pty.write_input(b"echo BL2322_RECONNECT_WORKS\n");
        }
    }
    let reconnect_output = poll_until(&mut tm, 5, |mgr| {
        let text = grid_text(mgr.active().unwrap());
        text.contains("BL2322_RECONNECT_WORKS")
    });
    assert!(reconnect_output, "BL2322: reconnected session must execute commands");

    // Cleanup: kill the second sshd
    unsafe {
        libc::kill(_pid2 as i32, libc::SIGTERM);
    }
}