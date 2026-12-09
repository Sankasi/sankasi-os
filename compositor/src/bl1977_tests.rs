//! BL1977: Default wallpaper detail gate — a tool measures luminance and colour
//! variation of the default wallpaper at 1920×1080 and fails below a minimum.
//!
//! Test: a tool test with a flat image fails, with a detailed sample image passes,
//! and the real default wallpaper is measured and its values written to the test log.

use std::path::PathBuf;
use std::process::Command;

/// The workspace root (parent of compositor/). CARGO_MANIFEST_DIR points to compositor/,
/// but tools/ and design/ live at the workspace root.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("compositor must have a parent directory")
        .to_path_buf()
}

fn run_tool(args: &[&str]) -> (bool, String) {
    let root = workspace_root();
    let output = Command::new("python3")
        .arg(root.join("tools/wallpaper-detail.py"))
        .args(args)
        .current_dir(&root)
        .output()
        .expect("failed to run wallpaper-detail.py");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined = format!("{stdout}{stderr}");
    (output.status.success(), combined)
}

/// Create a small flat PNG (192×108) using pure Python. The tool resizes to 1920×1080
/// internally, so a small fixture is sufficient and avoids slow pixel-by-pixel generation.
fn create_flat_png(path: &std::path::Path) {
    let script = format!(
        r#"
import struct, zlib
w, h = 192, 108
raw = b''
for y in range(h):
    raw += b'\x00' + bytes([128, 128, 128]) * w
compressed = zlib.compress(raw)
def chunk(ctype, data):
    c = ctype + data
    crc = struct.pack('>I', zlib.crc32(c) & 0xFFFFFFFF)
    return struct.pack('>I', len(data)) + c + crc
ihdr = struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)
with open('{}', 'wb') as f:
    f.write(b'\x89PNG\r\n\x1a\n')
    f.write(chunk(b'IHDR', ihdr))
    f.write(chunk(b'IDAT', compressed))
    f.write(chunk(b'IEND', b''))
"#,
        path.display()
    );
    let status = Command::new("python3")
        .args(["-c", &script])
        .status()
        .expect("failed to create flat test fixture");
    assert!(status.success(), "flat fixture creation failed");
}

/// Create a small detailed PNG (192×108) with gradient+noise using pure Python.
/// The tool resizes to 1920×1080 internally; variation metrics are preserved by upscaling.
fn create_detailed_png(path: &std::path::Path) {
    let script = format!(
        r#"
import struct, zlib, random
random.seed(42)
w, h = 192, 108
raw = b''
for y in range(h):
    raw += b'\x00'
    for x in range(w):
        r = int(x / w * 255)
        g = int(y / h * 255)
        b = random.randint(0, 255)
        raw += bytes([r, g, b])
compressed = zlib.compress(raw)
def chunk(ctype, data):
    c = ctype + data
    crc = struct.pack('>I', zlib.crc32(c) & 0xFFFFFFFF)
    return struct.pack('>I', len(data)) + c + crc
ihdr = struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)
with open('{}', 'wb') as f:
    f.write(b'\x89PNG\r\n\x1a\n')
    f.write(chunk(b'IHDR', ihdr))
    f.write(chunk(b'IDAT', compressed))
    f.write(chunk(b'IEND', b''))
"#,
        path.display()
    );
    let status = Command::new("python3")
        .args(["-c", &script])
        .status()
        .expect("failed to create detailed test fixture");
    assert!(status.success(), "detailed fixture creation failed");
}

/// BL1977: a flat image (solid colour) must fail the detail gate.
#[test]
fn bl1977_flat_image_fails_detail_gate() {
    let dir = tempfile::tempdir().unwrap();
    let flat_path = dir.path().join("flat.png");
    create_flat_png(&flat_path);

    let (ok, output) = run_tool(&[flat_path.to_str().unwrap()]);
    println!("BL1977 flat image output:\n{output}");
    assert!(!ok, "BL1977: flat image must FAIL the detail gate");
    assert!(
        output.contains("status=FAIL"),
        "BL1977: output must contain status=FAIL for flat image"
    );
}

/// BL1977: a detailed sample image must pass the detail gate.
#[test]
fn bl1977_detailed_image_passes_detail_gate() {
    let dir = tempfile::tempdir().unwrap();
    let detailed_path = dir.path().join("detailed.png");
    create_detailed_png(&detailed_path);

    let (ok, output) = run_tool(&[detailed_path.to_str().unwrap()]);
    println!("BL1977 detailed image output:\n{output}");
    assert!(ok, "BL1977: detailed image must PASS the detail gate");
    assert!(
        output.contains("status=PASS"),
        "BL1977: output must contain status=PASS for detailed image"
    );
}

/// BL1977: the real default wallpaper (fluid-default-dark) is measured and its
/// luminance_std and colour_std values are written to the test log.
#[test]
fn bl1977_real_default_wallpaper_is_measured_and_logged() {
    let root = workspace_root();
    let wp_path = root.join("design/wallpapers/fluid-default-dark.png");
    assert!(wp_path.exists(), "BL1977: default wallpaper must exist at {}", wp_path.display());

    let (ok, output) = run_tool(&[wp_path.to_str().unwrap()]);
    println!("BL1977 real default wallpaper measurement:\n{output}");

    assert!(ok, "BL1977: real default wallpaper must pass the detail gate");
    assert!(
        output.contains("luminance_std="),
        "BL1977: output must include luminance_std value"
    );
    assert!(
        output.contains("colour_std="),
        "BL1977: output must include colour_std value"
    );
    assert!(
        output.contains("status=PASS"),
        "BL1977: real default wallpaper must have status=PASS"
    );

    // Parse and log the actual values for auditability
    for line in output.lines() {
        if line.starts_with("luminance_std=") || line.starts_with("colour_std=") {
            println!("BL1977 MEASURED: {line}");
        }
    }
}
/// BL2354: the default wallpaper resolves in both looks (the shipped files exist for each) and its detail is measured.
/// BL4975: the shipped defaults are the sankasi-ribbon pair (compositor assets).
#[test]
fn bl2354_fluid_default_pair_is_the_shipped_default_and_measured() {
    use crate::config::platform_files as pf;
    let root = workspace_root();
    let dirs = [root.join("compositor/assets/wallpapers")];
    for (light, id) in [(false, "sankasi-ribbon-dark"), (true, "sankasi-ribbon-light")] {
        let p = pf::wallpaper_choice_themed(&dirs, None, None, light).expect("resolves");
        assert_eq!(p.file_name().unwrap().to_string_lossy(), format!("{id}.png"));
        let (ok, out) = run_tool(&[p.to_str().unwrap()]);
        println!("BL2354 {id}:\n{out}");
        // BL2355: v5's light picture clears the gate too
        assert!(ok, "BL1977 detail gate on the {id} default: {out}");
    }
}
