//! BL2739: the services that follow the hostname (avahi-daemon's mDNS name, Samba's NetBIOS name). A side effect on files that belong to
//! other programs: kept out of the pane's own code (BL1589 foreign-values), best effort and silent without the rights to write them.

/// Update avahi-daemon mDNS name and Samba NetBIOS name after hostname change.
pub(crate) fn update_mdns_and_netbios(name: &str) {
    use std::process::Command;
    // Update avahi-daemon mDNS host-name in /etc/avahi/avahi-daemon.conf
    let avahi_conf = "/etc/avahi/avahi-daemon.conf";
    if let Ok(contents) = std::fs::read_to_string(avahi_conf) {
        let updated = contents
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("host-name=") {
                    format!("host-name={}", name)
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(avahi_conf, updated);
        let _ = Command::new("systemctl").args(["restart", "avahi-daemon"]).output();
    }
    // Update Samba NetBIOS name in /etc/samba/smb.conf
    let smb_conf = "/etc/samba/smb.conf";
    if let Ok(contents) = std::fs::read_to_string(smb_conf) {
        let netbios = name.replace('.', "-").chars().take(15).collect::<String>();
        let updated = contents
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("netbios name") {
                    format!(" netbios name = {}", netbios)
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(smb_conf, updated);
        let _ = Command::new("systemctl").args(["restart", "smbd"]).output();
    }
}
