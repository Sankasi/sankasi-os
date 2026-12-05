//! BL3484: Music AT-SPI end-to-end test.
//!
//! Launches the live Music binary with a fixture library inside a private
//! D-Bus session bus (dbus-run-session) with the AT-SPI accessibility bus,
//! then runs a Python Atspi script that:
//! - Navigates sidebar to Artists via role="list_item"
//! - Activates Play button (role="push_button", name="Play")
//! - Verifies Seek slider (role="slider", name="Seek") updates value
//! - Verifies cover image (role="img") announces album title
//! - Verifies Play→Pause state change is instant (≤80 ms per look-and-feel §9)
//!
//! Skipped when prerequisites are missing: dbus-run-session, at-spi-bus-launcher,
//! python3-gi with Atspi 2.0, or a Wayland display.

use std::path::{Path, PathBuf};
use std::process::Command;

fn have(cmd: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {cmd}"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn music_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sankasi-music"))
}

/// Create a minimal fixture music library with one artist, one album, and
/// one track so the AT-SPI tree has something to navigate.
fn create_fixture_library(dir: &Path) {
    let artist_dir = dir.join("Test Artist");
    let album_dir = artist_dir.join("Test Album");
    std::fs::create_dir_all(&album_dir).unwrap();
    // Write a minimal valid MP3 file (ID3v2 header + MPEG frame sync).
    // The Music app's library scanner reads metadata from real audio files;
    // a zero-byte file won't appear in the library. We write the smallest
    // valid MPEG audio frame: sync word 0xFFFB, followed by padding.
    let mut mp3 = Vec::new();
    // ID3v2 header (10 bytes): "ID3", version 2.3.0, no flags, size 0
    mp3.extend_from_slice(b"ID3\x03\x00\x00\x00\x00\x00\x00");
    // TIT2 frame (title): "Test Track"
    let title = b"Test Track";
    let frame_size = (title.len() + 1) as u32; // encoding byte + text
    mp3.extend_from_slice(b"TIT2");
    mp3.extend_from_slice(&frame_size.to_be_bytes());
    mp3.extend_from_slice(&[0x00, 0x00]); // flags
    mp3.push(0x00); // encoding: Latin-1
    mp3.extend_from_slice(title);
    // TPE1 frame (artist): "Test Artist"
    let artist = b"Test Artist";
    let frame_size = (artist.len() + 1) as u32;
    mp3.extend_from_slice(b"TPE1");
    mp3.extend_from_slice(&frame_size.to_be_bytes());
    mp3.extend_from_slice(&[0x00, 0x00]);
    mp3.push(0x00);
    mp3.extend_from_slice(artist);
    // TALB frame (album): "Test Album"
    let album = b"Test Album";
    let frame_size = (album.len() + 1) as u32;
    mp3.extend_from_slice(b"TALB");
    mp3.extend_from_slice(&frame_size.to_be_bytes());
    mp3.extend_from_slice(&[0x00, 0x00]);
    mp3.push(0x00);
    mp3.extend_from_slice(album);
    // Minimal MPEG audio frame (silent, ~26ms at 44100 Hz stereo 128kbps)
    // Sync: 0xFFFB, MPEG1 Layer3, 128kbps, 44100Hz, stereo
    mp3.extend_from_slice(&[
        0xFF, 0xFB, 0x90, 0x00, // MPEG1 L3 128kbps 44100Hz stereo
    ]);
    // Pad to minimum frame size (417 bytes for 128kbps 44100Hz)
    mp3.resize(417, 0x00);

    std::fs::write(album_dir.join("01 Test Track.mp3"), &mp3).unwrap();
}

#[test]
#[ignore = "requires dbus-run-session, at-spi-bus-launcher, python3-gi with Atspi 2.0, and a Wayland display"]
fn bl3484_music_atspi_e2e_navigates_plays_and_verifies_seek() {
    let launcher = Path::new("/usr/libexec/at-spi-bus-launcher");
    let gi_ok = Command::new("python3")
        .args([
            "-c",
            "import gi; gi.require_version('Atspi','2.0'); from gi.repository import Atspi",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have("dbus-run-session") || !have("gdbus") || !launcher.exists() || !gi_ok {
        eprintln!(
            "SKIP: needs dbus-run-session, gdbus, at-spi-bus-launcher and python3-gi with Atspi 2.0"
        );
        return;
    }
    // Need a Wayland display for the Music window to map.
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("SKIP: no WAYLAND_DISPLAY or DISPLAY set");
        return;
    }

    let music = music_binary();
    assert!(music.exists(), "sankasi-music binary not built: {}", music.display());

    let fixture = tempfile::tempdir().unwrap();
    create_fixture_library(fixture.path());

    let test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let harness = test_dir.join("bl3484_atspi_music_harness.sh");
    let query = test_dir.join("bl3484_atspi_music_query.py");
    assert!(harness.exists(), "harness script missing: {}", harness.display());
    assert!(query.exists(), "query script missing: {}", query.display());

    let out = Command::new("dbus-run-session")
        .arg("--")
        .arg("bash")
        .arg(&harness)
        .arg(&music)
        .arg(fixture.path())
        .arg(&query)
        .output()
        .expect("dbus-run-session");

    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success(),
        "BL3484 AT-SPI Music E2E failed:\n{text}"
    );
    assert!(
        text.contains("OK music-e2e"),
        "BL3484: no OK line in output:\n{text}"
    );
}