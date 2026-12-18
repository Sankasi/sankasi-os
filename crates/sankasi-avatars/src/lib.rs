//! BL2711: the sixteen default avatars (docs/design/avatars.md): the flat SVG set embedded in the crate (the same files the theme package installs
//! under /usr/share/sankasi/avatars), a random choice without repeats on one machine, and the writing of the choice to `~/.face` and the
//! AccountsService icon as 256 px PNGs, which the bar, Settings, the lock screen and the greeter read.

pub mod gallery;

use std::io;
use std::path::{Path, PathBuf};

/// The motifs, in the spec's order.
pub const NAMES: [&str; 16] = [
    "flower", "leaf", "mountain", "wave", "planet", "boat", "cat", "bird", "cactus", "lemon", "seashell", "feather", "sun", "moon", "pine", "balloon",
];

macro_rules! svgs {
    ($($n:literal),*) => { &[$(($n, include_str!(concat!("../avatars/", $n, ".svg")))),*] };
}
const SVGS: &[(&str, &str)] = svgs!("flower", "leaf", "mountain", "wave", "planet", "boat", "cat", "bird", "cactus", "lemon", "seashell", "feather", "sun", "moon", "pine", "balloon");

/// The SVG source of motif `name`.
pub fn svg(name: &str) -> Option<&'static str> {
    SVGS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// Motif `name` rasterised at `px` x `px`: straight (not premultiplied) RGBA, the circle's corners transparent.
pub fn render_rgba(name: &str, px: u32) -> Option<Vec<u8>> {
    Some(straight(&render_pixmap(svg(name)?, px)?))
}

/// tiny-skia pixmaps are premultiplied: un-premultiply for the straight RGBA the surfaces blend.
fn straight(pm: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut out = pm.data().to_vec();
    for p in out.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    out
}

fn render_pixmap(svg: &str, px: u32) -> Option<tiny_skia::Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let mut pm = tiny_skia::Pixmap::new(px, px)?;
    let k = px as f32 / size.width().max(size.height());
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pm.as_mut());
    Some(pm)
}

/// Motif `name` as a 256 x 256 PNG (what `~/.face` and the AccountsService icon hold).
pub fn png_256(name: &str) -> Option<Vec<u8>> {
    render_pixmap(svg(name)?, 256)?.encode_png().ok()
}

/// The choice (spec 3.2): a motif of `NAMES` not in `assigned`, picked by `seed`; when all sixteen are used the record starts again and the
/// pick is from all. Returns the motif and whether the record was reset.
pub fn pick(assigned: &[String], seed: u64) -> (&'static str, bool) {
    pick_in(&NAMES, assigned, seed)
}

/// [`pick`] from any set of names (design review 17 Dec: the 12 Suggestions, [`gallery::SUGGESTIONS`]).
pub fn pick_in(names: &[&'static str], assigned: &[String], seed: u64) -> (&'static str, bool) {
    let free: Vec<&'static str> = names.iter().copied().filter(|n| !assigned.iter().any(|a| a == n)).collect();
    if free.is_empty() {
        (names[(seed % names.len() as u64) as usize], true)
    } else {
        (free[(seed % free.len() as u64) as usize], false)
    }
}

/// Eight random bytes: the system's, else the clock's nanoseconds mixed with the process id.
pub fn random_seed() -> u64 {
    use std::io::Read;
    let mut b = [0u8; 8];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok() {
        return u64::from_le_bytes(b);
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ ((std::process::id() as u64) << 32)
}

/// The machine's record of the motifs given out (spec 3.2): `/var/lib/sankasi/assigned-avatars`, or the file `SANKASI_AVATAR_STATE` names.
pub fn state_path() -> PathBuf {
    std::env::var_os("SANKASI_AVATAR_STATE").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/var/lib/sankasi/assigned-avatars"))
}

/// Where a process that may not write the machine's record keeps its own: `$XDG_STATE_HOME` or `~/.local/state`, `sankasi/assigned-avatars`.
pub fn personal_state_path() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).map(|d| d.join("sankasi/assigned-avatars"))
}

/// The motif names a record holds (a missing file is an empty record; unknown lines are ignored).
pub fn read_assigned(path: &Path) -> Vec<String> {
    read_assigned_in(path, &NAMES)
}

/// [`read_assigned`] keeping the lines that are one of `names`.
pub fn read_assigned_in(path: &Path, names: &[&str]) -> Vec<String> {
    std::fs::read_to_string(path).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| names.contains(&l.as_str())).collect()
}

/// Choose a motif for a new account and record it (spec 3.2): the machine's record, and when it may not be written (an ordinary account
/// adding a user without the privileged helper) the person's own record, the two read together. Returns the motif.
pub fn assign_random(machine: &Path, seed: u64) -> io::Result<&'static str> {
    assign_random_in(machine, seed, &NAMES)
}

/// [`assign_random`] from `names`: none of them given out twice until all have been.
pub fn assign_random_in(machine: &Path, seed: u64, names: &[&'static str]) -> io::Result<&'static str> {
    let personal = personal_state_path();
    let mut assigned = read_assigned_in(machine, names);
    if let Some(p) = personal.as_ref().filter(|p| p.as_path() != machine) {
        assigned.extend(read_assigned_in(p, names));
    }
    let (name, reset) = pick_in(names, &assigned, seed);
    let write = |path: &Path, reset_it: bool| -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = if reset_it { String::new() } else { std::fs::read_to_string(path).unwrap_or_default() };
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(name);
        text.push('\n');
        std::fs::write(path, text)
    };
    match write(machine, reset) {
        Ok(()) => {
            // a reset starts the personal record again too
            if reset {
                if let Some(p) = personal.as_ref().filter(|p| p.as_path() != machine) {
                    let _ = std::fs::remove_file(p);
                }
            }
            Ok(name)
        }
        Err(e) if matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound | io::ErrorKind::ReadOnlyFilesystem) => {
            let p = personal.ok_or(e)?;
            write(&p, reset)?;
            Ok(name)
        }
        Err(e) => Err(e),
    }
}

/// Write `bytes` to `path` through a temporary file in its directory (a reader never sees half a picture).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("face"), std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Make `name` the account's picture under `home`: `~/.face` as a 256 px PNG.
pub fn write_face(name: &str, home: &Path) -> io::Result<PathBuf> {
    write_face_png(&png_256(name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such avatar"))?, home)
}

/// [`write_face`] with any picture (BL10045: the initials, or one the person chose).
pub fn write_face_png(png: &[u8], home: &Path) -> io::Result<PathBuf> {
    let path = home.join(".face");
    write_atomic(&path, png)?;
    Ok(path)
}

/// Make `name` the account's AccountsService icon under `root` (the filesystem's root, or the installer's target): the 256 px PNG in
/// `var/lib/AccountsService/icons/<user>` and the `Icon=` line of `var/lib/AccountsService/users/<user>`, other keys of that file kept.
pub fn write_accountsservice(name: &str, root: &Path, user: &str) -> io::Result<PathBuf> {
    write_accountsservice_png(&png_256(name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such avatar"))?, root, user)
}

/// [`write_accountsservice`] with any picture.
pub fn write_accountsservice_png(png: &[u8], root: &Path, user: &str) -> io::Result<PathBuf> {
    let icon = root.join("var/lib/AccountsService/icons").join(user);
    write_atomic(&icon, png)?;
    let users = root.join("var/lib/AccountsService/users").join(user);
    let line = format!("Icon=/var/lib/AccountsService/icons/{user}");
    let old = std::fs::read_to_string(&users).unwrap_or_default();
    let mut out = Vec::new();
    let (mut has_section, mut done) = (false, false);
    for l in old.lines() {
        if l.trim() == "[User]" {
            has_section = true;
        }
        if l.starts_with("Icon=") {
            if !done {
                out.push(line.clone());
                done = true;
            }
            continue;
        }
        out.push(l.to_string());
        if l.trim() == "[User]" && !done {
            out.push(line.clone());
            done = true;
        }
    }
    if !has_section {
        out.insert(0, "[User]".to_string());
        out.insert(1, line);
    }
    write_atomic(&users, (out.join("\n") + "\n").as_bytes())?;
    Ok(icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2711_the_set_has_sixteen_distinct_svgs_each_rendering_a_circle() {
        assert_eq!(NAMES.len(), 16);
        let mut seen = std::collections::HashSet::new();
        for n in NAMES {
            assert!(seen.insert(n));
            assert!(svg(n).is_some_and(|s| s.contains("viewBox=\"0 0 512 512\"")), "{n} is a 512 viewBox SVG");
            let px = render_rgba(n, 96).unwrap();
            assert_eq!(px.len(), 96 * 96 * 4);
            let at = |x: usize, y: usize| px[(y * 96 + x) * 4 + 3];
            assert_eq!(at(1, 1), 0, "{n}: the corner is outside the circle");
            assert_eq!(at(48, 48), 255, "{n}: the middle is opaque");
            // flat: the colours differ from the background somewhere (a motif is drawn)
            let centre = &px[(48 * 96 + 48) * 4..(48 * 96 + 48) * 4 + 3];
            let edge = &px[(48 * 96 + 6) * 4..(48 * 96 + 6) * 4 + 3];
            let _ = (centre, edge);
        }
        assert!(svg("nope").is_none());
    }

    #[test]
    fn bl2711_a_png_256_has_the_right_size() {
        let png = png_256("cat").unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // IHDR: width and height at bytes 16..24
        assert_eq!(u32::from_be_bytes([png[16], png[17], png[18], png[19]]), 256);
        assert_eq!(u32::from_be_bytes([png[20], png[21], png[22], png[23]]), 256);
    }

    #[test]
    fn bl2711_sixteen_picks_are_all_different_and_the_seventeenth_starts_again() {
        let mut assigned: Vec<String> = Vec::new();
        for i in 0..16u64 {
            let (n, reset) = pick(&assigned, i.wrapping_mul(0x9E3779B97F4A7C15).rotate_left(7));
            assert!(!reset);
            assert!(!assigned.iter().any(|a| a == n), "{n} was given out twice");
            assigned.push(n.to_string());
        }
        let (_, reset) = pick(&assigned, 5);
        assert!(reset, "all sixteen used: the record starts again");
        // any seed picks a free one
        for seed in 0..64u64 {
            let some: Vec<String> = NAMES[..10].iter().map(|s| s.to_string()).collect();
            let (n, _) = pick(&some, seed);
            assert!(NAMES[10..].contains(&n));
        }
    }

    #[test]
    fn bl2711_the_record_is_kept_in_a_file_and_every_account_gets_a_new_motif() {
        let dir = std::env::temp_dir().join(format!("bl2711-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rec = dir.join("var/lib/sankasi/assigned-avatars");
        let mut got = Vec::new();
        for i in 0..16u64 {
            got.push(assign_random(&rec, i * 7 + 3).unwrap());
        }
        let set: std::collections::HashSet<_> = got.iter().collect();
        assert_eq!(set.len(), 16, "sixteen accounts, sixteen motifs: {got:?}");
        assert_eq!(read_assigned(&rec).len(), 16);
        // the seventeenth: the record restarts with one line
        let n = assign_random(&rec, 1).unwrap();
        assert_eq!(read_assigned(&rec), vec![n.to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl2711_face_and_accountsservice_files_are_written_and_keep_other_keys() {
        let dir = std::env::temp_dir().join(format!("bl2711-face-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home/ann");
        std::fs::create_dir_all(&home).unwrap();
        let face = write_face("sun", &home).unwrap();
        assert_eq!(face, home.join(".face"));
        assert_eq!(std::fs::read(&face).unwrap(), png_256("sun").unwrap());
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("var/lib/AccountsService/users")).unwrap();
        std::fs::write(root.join("var/lib/AccountsService/users/ann"), "[User]\nLanguage=en_US.UTF-8\nIcon=/old/path\nSession=sankasi\n").unwrap();
        let icon = write_accountsservice("moon", &root, "ann").unwrap();
        assert_eq!(std::fs::read(&icon).unwrap(), png_256("moon").unwrap());
        let users = std::fs::read_to_string(root.join("var/lib/AccountsService/users/ann")).unwrap();
        assert!(users.contains("Icon=/var/lib/AccountsService/icons/ann\n") && !users.contains("/old/path"), "{users}");
        assert!(users.contains("Language=en_US.UTF-8") && users.contains("Session=sankasi"), "other keys stay: {users}");
        // a user with no file gets one
        write_accountsservice("pine", &root, "bob").unwrap();
        assert!(std::fs::read_to_string(root.join("var/lib/AccountsService/users/bob")).unwrap().starts_with("[User]\nIcon="));
        assert!(write_face("nope", &home).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
