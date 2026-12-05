//! Owner PC, 6 Nov (debs 0.1.2611061859): the compositor logged "theme cache JSON parse failed … missing field
//! surface" for /run/sankasi/theme.json as the installed theme service wrote it, and ran at 100 percent CPU. These
//! tests run the service binary the deb installs (`sankasi-theme`, platform/theme-service/src/main.rs, not only its
//! library) against temp folders, and parse what it writes with the compositor's own reader: with no theme package
//! (the PC), with the default the deb installs, and after a live change over its socket. A cache that never parses is
//! read with a wait that doubles, not in a loop. Needs cargo: the test builds `sankasi-theme`.
use sankasi_compositor::theme::{
    parse_theme_cache, subscribe_theme_events_at, subscribe_theme_events_with, theme_retry_delay,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn service_bin() -> PathBuf {
    let dir = repo().join("crates").join("theme-service");
    let st = Command::new(env!("CARGO"))
        .args(["build", "-j", "8", "--quiet", "--bin", "sankasi-theme", "--target-dir", "target"])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo");
    assert!(st.success(), "cargo build sankasi-theme");
    dir.join("target").join("debug").join("sankasi-theme")
}

struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The installed service, run on `tmp` with its theme base from `system_themes`; returns once it wrote the cache.
fn start(bin: &Path, tmp: &Path, system_themes: &Path) -> Service {
    let _ = std::fs::remove_dir_all(tmp);
    std::fs::create_dir_all(tmp.join("overrides")).unwrap();
    let svc = Service(
        Command::new(bin)
            .env("SANKASI_THEME_CACHE", tmp.join("theme.json"))
            .env("SANKASI_THEME_PACKAGES_DIR", tmp.join("no-packages"))
            .env("SANKASI_THEME_SYSTEM_DIR", system_themes)
            .env("SANKASI_THEME_OVERRIDES_DIR", tmp.join("overrides"))
            .env("SANKASI_THEME_SOCKET", tmp.join("theme.sock"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start sankasi-theme"),
    );
    let t0 = Instant::now();
    while !(tmp.join("theme.json").exists() && tmp.join("theme.sock").exists()) {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the service wrote no cache"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    svc
}

#[test]
fn the_installed_service_writes_a_cache_the_compositor_reads() {
    let bin = service_bin();
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("theme_service_installed");

    // the owner PC: no theme package where the service looks for one
    let tmp = base.join("no-package");
    let _svc = start(&bin, &tmp, &tmp.join("no-themes"));
    let cache = tmp.join("theme.json");
    let t = parse_theme_cache(&cache).unwrap_or_else(|e| {
        panic!(
            "{e}\n{}",
            std::fs::read_to_string(&cache).unwrap_or_default()
        )
    });
    assert!(t.colours.surface.starts_with('#') && t.colours.on_surface.starts_with('#'));

    // a live change over its socket (what Settings sends) reaches the compositor's watcher
    let rx = subscribe_theme_events_at(cache.clone(), Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(60));
    let mut s = std::os::unix::net::UnixStream::connect(tmp.join("theme.sock")).unwrap();
    std::io::Write::write_all(
        &mut s,
        br##"{"method": "theme.set", "params": {"colours": {"accent": "#3AA59D", "surface": "#1E1F24"}}}"##,
    )
    .unwrap();
    drop(s);
    let t = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the change arrives");
    assert_eq!(t.colours.accent.to_uppercase(), "#3AA59D");
    assert_eq!(t.colours.surface.to_uppercase(), "#1E1F24");
    drop(_svc);

    // the default theme the deb installs (/usr/share/sankasi/themes/default/theme.json)
    let tmp = base.join("deb-default");
    let _svc = start(
        &bin,
        &tmp,
        &repo().join("platform").join("theme-service").join("themes"),
    );
    let t = parse_theme_cache(&tmp.join("theme.json")).unwrap();
    // Obsidian Black (design review 22 Nov 03:46 MST, FX8): the menu surface and the primary text of the atlas
    assert_eq!(t.colours.surface.to_uppercase(), "#21262E");
    assert_eq!(t.colours.on_surface.to_uppercase(), "#F4F6F9");
    assert_eq!(
        (t.id.as_str(), t.variant.as_str()),
        ("obsidian-black", "dark")
    );
}

/// The file exactly as the service before this fix wrote it with no theme package (owner PC): it reads, so a PC whose
/// service is not restarted yet still gets its theme.
#[test]
fn the_cache_of_the_former_service_still_reads() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("theme_former_service");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("theme.json");
    std::fs::write(
        &f,
        r##"{
  "schema": 1,
  "id": "mercury-light",
  "variant": "light",
  "checksum": "ab",
  "generatedAt": "2026-11-06T18:59:00Z",
  "colours": {
    "accent": "#0066CC",
    "border": "#CCCCCC",
    "surface_primary": "#FFFFFF",
    "surface_secondary": "#F5F5F5",
    "text_primary": "#1A1A1A",
    "text_secondary": "#666666"
  },
  "glass": {"thin": {"opacity": 0.72, "blur": 30, "specular": 0.06}},
  "radii": {"sm": 4, "md": 8, "lg": 12, "xl": 16, "full": 9999},
  "motion": {"duration_fast_ms": 150, "easing_standard": "cubic-bezier(0.4, 0.0, 0.2, 1)"},
  "typography": {"family_sans": "Sankasi Sans", "size_base_px": 14, "line_height": 1.5}
}"##,
    )
    .unwrap();
    let t = parse_theme_cache(&f).expect("the former service's file parses");
    assert_eq!(t.colours.surface, "#FFFFFF");
    assert_eq!(t.colours.surface_alt, "#F5F5F5");
    assert_eq!(t.colours.on_surface, "#1A1A1A");
    assert_eq!(t.colours.outline, "#CCCCCC");
}

/// A cache that never parses is read again after a wait that doubles up to the longest, not at every poll and never
/// in a loop; once it is fixed, the theme arrives.
#[test]
fn a_cache_that_does_not_parse_is_retried_with_backoff() {
    let every = Duration::from_millis(10);
    let max = Duration::from_millis(160);
    assert_eq!(theme_retry_delay(every, 0, max), every);
    assert_eq!(theme_retry_delay(every, 1, max), every * 2);
    assert_eq!(theme_retry_delay(every, 3, max), every * 8);
    assert_eq!(theme_retry_delay(every, 40, max), max);
    // the compositor's own: every 2 s, at most a minute
    assert_eq!(
        theme_retry_delay(
            Duration::from_secs(2),
            30,
            sankasi_compositor::theme::THEME_RETRY_MAX
        ),
        Duration::from_secs(60)
    );

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("theme_backoff");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("theme.json");
    std::fs::write(&f, "{}").unwrap();
    let reads = Arc::new(AtomicU32::new(0));
    let r = reads.clone();
    let rx = subscribe_theme_events_with(f.clone(), every, max, move |p| {
        r.fetch_add(1, Ordering::SeqCst);
        parse_theme_cache(p)
    });
    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(&f, r##"{"schema": 1, "colours": {"accent": "#000000"}}"##).unwrap();
    std::thread::sleep(Duration::from_millis(2000));
    let n = reads.load(Ordering::SeqCst);
    // 10+20+40+80 ms, then every 160 ms: about 13 reads in 2 s; a poll at every tick would be 200, a loop thousands
    assert!((3..=20).contains(&n), "{n} reads of a broken cache in 2 s");
    assert!(rx.try_recv().is_err(), "a broken theme is never applied");

    let mut good = sankasi_compositor::theme::Theme::default();
    good.colours.accent = "#C4381F".into();
    std::fs::write(&f, serde_json::to_string(&good).unwrap()).unwrap();
    let t = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("the fixed file is applied");
    assert_eq!(t.colours.accent, "#C4381F");
    let after = reads.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        reads.load(Ordering::SeqCst) == after,
        "an unchanged file is not read again"
    );
}

/// DP1 / GD2: the theme file the deb installs (platform/theme-service/themes/default/theme.json, Obsidian Black) is what
/// the compositor reads when the service starts from it: it parses through the helper, validates, and its colours are
/// the compositor's own built-in ones, so the first frame and the cache look the same.
#[test]
fn the_shipped_default_theme_reads_and_matches_the_built_in_one() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/theme-service/themes/default/theme.json");
    let text = std::fs::read_to_string(path).unwrap();
    let theme: sankasi_compositor::theme::Theme =
        sankasi_compositor::decode::json("shipped default", &text).unwrap();
    sankasi_compositor::theme::validate_theme(&theme).unwrap();
    let built_in = sankasi_compositor::theme::Theme::default();
    assert_eq!(
        (theme.id.as_str(), theme.variant.as_str()),
        ("obsidian-black", "dark")
    );
    assert_eq!(
        theme.colours, built_in.colours,
        "the cache the service writes and the built-in theme agree"
    );
}
