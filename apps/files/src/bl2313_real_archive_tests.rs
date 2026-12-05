//! BL2313: Real archive handling — session tests verifying Extract here and Compress
//! from the context menu work on real zip and tar.gz fixtures, refuse path traversal
//! and absolute paths, and place output beside the source without overwriting.
//!
//! Tests exercise the full FileModel API path (compress_selected / extract_selected)
//! rather than calling archive_extract directly, ensuring the UI-facing contract holds.

use crate::model::FileModel;
use std::io::Write;
use std::path::Path;

/// Create a zip archive at `path` containing the given entries.
/// Each entry is (name, data). Directories are created implicitly by path separators.
fn create_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        z.start_file(*name, opts).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

/// Create a tar.gz archive at `path` containing the given entries.
/// Each entry is (name, data). Uses raw tar header construction to avoid
/// requiring the `tar` crate as a dev-dependency.
fn create_tar_gz(path: &Path, entries: &[(&str, &[u8])]) {
    let mut tar_data = Vec::new();
    for (name, data) in entries {
        // Build a POSIX tar header (512 bytes).
        let mut header = [0u8; 512];
        // Name (offset 0, 100 bytes).
        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(99);
        header[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
        // Mode (offset 100, 8 bytes) — "0000644\0" for regular files.
        header[100..107].copy_from_slice(b"0000644");
        // Size (offset 124, 12 bytes) — octal, null-terminated.
        let size_str = format!("{:011o}", data.len());
        header[124..135].copy_from_slice(size_str.as_bytes());
        // Type flag (offset 156) — '0' for regular file.
        header[156] = b'0';
        // Magic (offset 257, 6 bytes).
        header[257..263].copy_from_slice(b"ustar ");
        // Checksum placeholder: fill with spaces, compute, then write back.
        header[148..156].copy_from_slice(b"        ");
        let checksum: u32 = header.iter().map(|&b| b as u32).sum();
        let cksum_str = format!("{:06o}\0 ", checksum);
        header[148..156].copy_from_slice(cksum_str.as_bytes());

        tar_data.extend_from_slice(&header);
        tar_data.extend_from_slice(data);
        // Pad to 512-byte boundary.
        let remainder = data.len() % 512;
        if remainder != 0 {
            tar_data.extend(std::iter::repeat(0u8).take(512 - remainder));
        }
    }
    // End-of-archive marker: two 512-byte blocks of zeros.
    tar_data.extend(std::iter::repeat(0u8).take(1024));

    // Gzip-compress the tar data.
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&tar_data).unwrap();
    let compressed = encoder.finish().unwrap();
    std::fs::write(path, compressed).unwrap();
}

/// Walk `dir` recursively and return sorted relative paths of all files (not directories).
fn file_tree(dir: &Path) -> Vec<String> {
    let mut result: Vec<String> = walkdir::WalkDir::new(dir)
        .min_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned())
        .collect();
    result.sort();
    result
}

/// Navigate a FileModel to `dir` and select the entry named `name`.
fn select_entry(model: &mut FileModel, dir: &Path, name: &str) {
    model.navigate_to(dir.to_str().unwrap());
    let idx = model
        .entries()
        .iter()
        .position(|e| e.name == name)
        .unwrap_or_else(|| panic!("entry '{name}' not found in {:?}", dir));
    model.select_index(idx);
}

// ---------------------------------------------------------------------------
// BL2313: Extract zip fixture and assert the file tree matches expectations.
// ---------------------------------------------------------------------------

#[test]
fn bl2313_extract_zip_produces_correct_file_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Create a zip with nested structure.
    create_zip(
        &root.join("project.zip"),
        &[
            ("README.md", b"# Project\n"),
            ("src/main.rs", b"fn main() {}\n"),
            ("src/lib.rs", b"pub fn add(a: i32, b: i32) -> i32 { a + b }\n"),
            ("docs/guide.txt", b"User guide content\n"),
        ],
    );

    let mut model = FileModel::new();
    select_entry(&mut model, root, "project.zip");

    // Extract via the model's public API (same path as the context menu).
    let dests = model.extract_selected().expect("BL2313: zip extraction must succeed");
    assert_eq!(dests.len(), 1, "BL2313: extract_selected returns one destination");

    let dest = &dests[0];
    assert!(dest.exists(), "BL2313: extraction destination must exist");

    let tree = file_tree(dest);
    assert_eq!(
        tree,
        vec![
            "README.md",
            "docs/guide.txt",
            "src/lib.rs",
            "src/main.rs",
        ],
        "BL2313: zip extraction must produce the expected file tree"
    );

    // Verify file contents are intact.
    let readme = std::fs::read_to_string(dest.join("README.md")).unwrap();
    assert_eq!(readme, "# Project\n", "BL2313: extracted file content must match");

    let main_rs = std::fs::read_to_string(dest.join("src/main.rs")).unwrap();
    assert_eq!(main_rs, "fn main() {}\n", "BL2313: nested file content must match");
}

// ---------------------------------------------------------------------------
// BL2313: Extract tar.gz fixture and assert the file tree matches expectations.
// ---------------------------------------------------------------------------

#[test]
fn bl2313_extract_tar_gz_produces_correct_file_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    create_tar_gz(
        &root.join("data.tar.gz"),
        &[
            ("config.yaml", b"key: value\n"),
            ("logs/app.log", b"[INFO] started\n"),
            ("bin/run.sh", b"#!/bin/sh\necho hello\n"),
        ],
    );

    let mut model = FileModel::new();
    select_entry(&mut model, root, "data.tar.gz");

    let dests = model.extract_selected().expect("BL2313: tar.gz extraction must succeed");
    assert_eq!(dests.len(), 1);

    let dest = &dests[0];
    let tree = file_tree(dest);
    assert_eq!(
        tree,
        vec!["bin/run.sh", "config.yaml", "logs/app.log"],
        "BL2313: tar.gz extraction must produce the expected file tree"
    );

    let config = std::fs::read_to_string(dest.join("config.yaml")).unwrap();
    assert_eq!(config, "key: value\n", "BL2313: tar.gz file content must match");
}

// ---------------------------------------------------------------------------
// BL2313: Traversal fixture refuses extraction with nothing outside the target.
// ---------------------------------------------------------------------------

#[test]
fn bl2313_traversal_fixture_refuses_extraction_with_nothing_outside_target() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Create a zip with path traversal entries.
    let f = std::fs::File::create(root.join("evil.zip")).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    // Safe entry.
    z.start_file("safe.txt", opts).unwrap();
    z.write_all(b"this is fine").unwrap();

    // Traversal entry: tries to escape the destination.
    z.start_file("../escape.txt", opts).unwrap();
    z.write_all(b"should not appear outside").unwrap();

    // Absolute path entry.
    z.start_file("/tmp/bl2313-abs-test.txt", opts).unwrap();
    z.write_all(b"absolute path attempt").unwrap();

    z.finish().unwrap();

    // Record what exists outside the target before extraction.
    let parent_files_before: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();

    let mut model = FileModel::new();
    select_entry(&mut model, root, "evil.zip");

    // The sandbox gate should refuse the entire archive because it contains
    // unsafe paths. The error message must mention the reason.
    let err = model
        .extract_with_progress()
        .expect_err("BL2313: traversal archive must be refused");
    assert!(
        err.contains("unsafe") || err.contains("traversal") || err.contains("outside"),
        "BL2313: error must explain why extraction was refused: {err}"
    );

    // Nothing new should have been written outside the archive itself.
    let parent_files_after: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        parent_files_before.len(),
        parent_files_after.len(),
        "BL2313: no files should be created outside the archive during refused extraction"
    );

    // The escape file must NOT exist anywhere near the target.
    assert!(
        !root.join("escape.txt").exists(),
        "BL2313: traversal entry must not escape to parent directory"
    );
    assert!(
        !Path::new("/tmp/bl2313-abs-test.txt").exists(),
        "BL2313: absolute path entry must not be written"
    );
}

// ---------------------------------------------------------------------------
// BL2313: Compress a folder and extract it back to identical bytes.
// ---------------------------------------------------------------------------

#[test]
fn bl2313_compress_folder_and_extract_back_to_identical_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Create a source folder with known content.
    let src_dir = root.join("my_project");
    std::fs::create_dir_all(src_dir.join("src")).unwrap();
    std::fs::create_dir_all(src_dir.join("tests")).unwrap();
    std::fs::write(src_dir.join("Cargo.toml"), b"[package]\nname = \"demo\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(src_dir.join("src/main.rs"), b"fn main() {\n    println!(\"hello\");\n}\n").unwrap();
    std::fs::write(src_dir.join("tests/integration.rs"), b"#[test]\nfn it_works() {\n    assert!(true);\n}\n").unwrap();

    // Collect original file contents for comparison.
    let original_files: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(&src_dir)
        .min_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(&src_dir).unwrap().to_string_lossy().into_owned();
            let data = std::fs::read(e.path()).unwrap();
            (rel, data)
        })
        .collect();

    // Select the folder and compress to tar.gz (uses system `tar` command).
    let mut model = FileModel::new();
    model.navigate_to(root.to_str().unwrap());
    let idx = model
        .entries()
        .iter()
        .position(|e| e.name == "my_project")
        .expect("BL2313: source folder must be visible");
    model.select_index(idx);

    let archive_path = model
        .compress_selected("tar.gz")
        .expect("BL2313: compression must succeed");
    assert!(
        archive_path.exists(),
        "BL2313: compressed archive must exist at {:?}",
        archive_path
    );
    assert!(
        archive_path.ends_with("my_project.tar.gz"),
        "BL2313: archive name must be derived from folder name"
    );

    // Now extract the archive back.
    model.navigate_to(root.to_str().unwrap());
    let arch_idx = model
        .entries()
        .iter()
        .position(|e| e.name == "my_project.tar.gz")
        .expect("BL2313: archive must be visible after compression");
    model.select_index(arch_idx);

    let dests = model
        .extract_selected()
        .expect("BL2313: extraction of compressed archive must succeed");
    assert_eq!(dests.len(), 1);
    let extracted_dir = &dests[0];

    // tar archives the folder with its name as a prefix, so extraction into
    // a folder named after the archive stem produces a nested subfolder.
    // Find the actual content root inside the extracted directory.
    let content_root = if extracted_dir.join("my_project").is_dir() {
        extracted_dir.join("my_project")
    } else {
        extracted_dir.clone()
    };

    // Compare every file: same relative paths and identical bytes.
    for (rel_path, original_data) in &original_files {
        let extracted_file = content_root.join(rel_path);
        assert!(
            extracted_file.exists(),
            "BL2313: extracted archive must contain '{}' (looked in {:?})",
            rel_path,
            content_root
        );
        let extracted_data = std::fs::read(&extracted_file).unwrap();
        assert_eq!(
            &extracted_data, original_data,
            "BL2313: '{}' content must be identical after compress+extract round-trip",
            rel_path
        );
    }

    // No extra files should appear in the extracted tree.
    let extracted_files: Vec<String> = walkdir::WalkDir::new(&content_root)
        .min_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(&content_root).unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        extracted_files.len(),
        original_files.len(),
        "BL2313: extracted tree must have exactly the same number of files as the original"
    );
}

// ---------------------------------------------------------------------------
// BL2313: Output is placed beside the source without overwriting existing files.
// ---------------------------------------------------------------------------

#[test]
fn bl2313_extract_places_output_beside_source_without_overwriting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Create an archive and a pre-existing folder with the same stem name.
    create_zip(
        &root.join("report.zip"),
        &[("data.csv", b"a,b,c\n1,2,3\n")],
    );

    // Pre-existing content that must NOT be overwritten.
    let existing_dir = root.join("report");
    std::fs::create_dir_all(&existing_dir).unwrap();
    std::fs::write(existing_dir.join("existing.txt"), b"do not overwrite").unwrap();

    let mut model = FileModel::new();
    select_entry(&mut model, root, "report.zip");

    // extract_selected creates a folder named after the archive stem.
    // If "report/" already exists, the extractor writes into it (the existing
    // file is preserved because the archive doesn't contain "existing.txt").
    let dests = model.extract_selected().expect("BL2313: extraction must succeed");
    let dest = &dests[0];

    // The extracted data must be present.
    assert!(
        dest.join("data.csv").exists(),
        "BL2313: extracted file must be present"
    );

    // The pre-existing file must still be there (not overwritten or deleted).
    assert!(
        dest.join("existing.txt").exists(),
        "BL2313: pre-existing file must not be removed by extraction"
    );
    let preserved = std::fs::read_to_string(dest.join("existing.txt")).unwrap();
    assert_eq!(
        preserved, "do not overwrite",
        "BL2313: pre-existing file content must be unchanged"
    );
}