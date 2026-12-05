//! BL1603: indexing transparency. What is indexed, what is not, how much space it takes, what the user
//! excluded and whether indexing is paused, in plain words. Never claims to index data it does not
//! (remote and cloud locations are listed as "not indexed" until the user opts in).
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    /// The first scan is still running (searches use the folder walk meanwhile).
    Scanning,
    Active,
    PausedByUser,
    /// Paused by the battery or thermal policy; the text says why.
    PausedByPolicy(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeCoverage {
    pub label: String,
    pub root: PathBuf,
    pub indexed: bool,
    pub items: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexStatus {
    pub run: Run,
    pub volumes: Vec<VolumeCoverage>,
    pub db_bytes: u64,
    pub exclusions: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteMount {
    pub mount_point: PathBuf,
    pub label: &'static str,
}

/// Network and cloud mounts in `/proc/mounts` text: SFTP (sshfs), SMB, NFS, WebDAV, cloud (rclone).
pub fn parse_remote_mounts(mounts: &str) -> Vec<RemoteMount> {
    mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (_dev, mp, fs) = (f.next()?, f.next()?, f.next()?);
            let label = match fs {
                "fuse.sshfs" => "SFTP",
                "cifs" | "smb3" => "SMB",
                "nfs" | "nfs4" => "NFS",
                "fuse.davfs" | "davfs" => "WebDAV",
                "fuse.rclone" => "Cloud",
                _ => return None,
            };
            Some(RemoteMount { mount_point: PathBuf::from(mp.replace("\\040", " ")), label })
        })
        .collect()
}

pub fn human_bytes(n: u64) -> String {
    const K: f64 = 1024.0;
    let f = n as f64;
    if f >= K * K * K {
        format!("{:.1} GB", f / (K * K * K))
    } else if f >= K * K {
        format!("{:.1} MB", f / (K * K))
    } else if f >= K {
        format!("{:.0} KB", f / K)
    } else {
        format!("{n} B")
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("{n} {one}") } else { format!("{n} {many}") }
}

/// The one-line coverage statement shown under the search results.
pub fn coverage_line(st: &IndexStatus) -> String {
    let mut parts: Vec<String> = vec![];
    parts.push(match &st.run {
        Run::Scanning => "Indexing\u{2026}".into(),
        Run::Active => "Indexing on".into(),
        Run::PausedByUser => "Indexing paused".into(),
        Run::PausedByPolicy(why) => format!("Indexing paused ({why})"),
    });
    for v in &st.volumes {
        if v.indexed {
            parts.push(format!("{}: indexed, {}", v.label, plural(v.items, "item", "items")));
        } else {
            parts.push(format!("{}: not indexed", v.label));
        }
    }
    parts.push(format!("{} used", human_bytes(st.db_bytes)));
    if !st.exclusions.is_empty() {
        parts.push(format!("{} excluded", plural(st.exclusions.len(), "folder", "folders")));
    }
    parts.push("Full text indexing: available for supported locations".into());
    parts.join(" \u{b7} ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_mounts_are_recognised_and_local_ones_are_not() {
        let m = parse_remote_mounts("/dev/sda1 / ext4 rw 0 0\nme@host:/ /run/user/1000/sftp\\040box fuse.sshfs rw 0 0\n//nas/share /mnt/nas cifs rw 0 0\n");
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].label, m[0].mount_point.to_str().unwrap()), ("SFTP", "/run/user/1000/sftp box"));
        assert_eq!(m[1].label, "SMB");
    }
}
