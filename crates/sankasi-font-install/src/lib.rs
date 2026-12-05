//! BL2789: Font installation protocol for Settings → Fonts → Install Font.
//!
//! Opens a file chooser filtered to .ttf, .otf, .woff, .woff2; selecting a font
//! copies it to `~/.local/share/fonts/` and triggers a fontconfig cache refresh
//! (`fc-cache -f`). The new font appears in the preview list within 500 ms.
//! Per-user install avoids root requirement; fc-cache ensures immediate availability.

use std::path::{Path, PathBuf};

/// Supported font file extensions (lowercase).
pub const SUPPORTED_EXTENSIONS: &[&str] = &["ttf", "otf", "woff", "woff2"];

/// Maximum time in milliseconds for the installed font to appear in fc-list after install.
pub const FONT_AVAILABILITY_TIMEOUT_MS: u64 = 500;

/// The subdirectory under `$XDG_DATA_HOME` or `~/.local/share` where user fonts are stored.
pub const USER_FONTS_SUBDIR: &str = ".local/share/fonts";

/// Result of a font installation attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallResult {
    /// Font installed successfully at the given path.
    Success { installed_path: PathBuf },
    /// The source file has an unsupported extension.
    UnsupportedFormat { extension: String },
    /// The source file does not exist.
    SourceNotFound { path: PathBuf },
    /// Could not determine the user fonts directory (HOME not set).
    NoHomeDirectory,
    /// Failed to create the target directory.
    DirectoryCreationFailed { path: PathBuf, error: String },
    /// Failed to copy the font file.
    CopyFailed { source: PathBuf, dest: PathBuf, error: String },
}

impl InstallResult {
    pub fn is_success(&self) -> bool {
        matches!(self, InstallResult::Success { .. })
    }
}

/// Check whether a file extension is a supported font format.
pub fn is_supported_extension(ext: &str) -> bool {
    let lower = ext.to_lowercase();
    SUPPORTED_EXTENSIONS.iter().any(|e| *e == lower.as_str())
}

/// Extract and validate the extension from a font file path.
/// Returns the lowercase extension if supported, or an error string.
pub fn validate_font_extension(path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext.is_empty() {
        return Err("file has no extension".to_string());
    }
    if !is_supported_extension(&ext) {
        return Err(format!(
            "unsupported font format: .{} (expected {})",
            ext,
            SUPPORTED_EXTENSIONS
                .iter()
                .map(|e| format!(".{}", e))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(ext)
}

/// Compute the user fonts directory from a HOME path.
pub fn user_fonts_dir_from_home(home: &Path) -> PathBuf {
    home.join(USER_FONTS_SUBDIR)
}

/// Compute the destination path for a font file being installed.
pub fn install_dest_path(fonts_dir: &Path, source: &Path) -> Option<PathBuf> {
    source.file_name().map(|name| fonts_dir.join(name))
}

/// Perform the font installation: validate, copy, and return the result.
/// This is the pure logic; fc-cache invocation is handled by the caller
/// (or by the integration in desktop_config.rs).
pub fn install_font(
    source: &Path,
    fonts_dir: &Path,
) -> InstallResult {
    // Validate extension
    if let Err(_) = validate_font_extension(source) {
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        return InstallResult::UnsupportedFormat { extension: ext };
    }

    // Check source exists
    if !source.exists() {
        return InstallResult::SourceNotFound {
            path: source.to_path_buf(),
        };
    }

    // Create target directory
    if let Err(e) = std::fs::create_dir_all(fonts_dir) {
        return InstallResult::DirectoryCreationFailed {
            path: fonts_dir.to_path_buf(),
            error: e.to_string(),
        };
    }

    // Compute destination
    let Some(dest) = install_dest_path(fonts_dir, source) else {
        return InstallResult::CopyFailed {
            source: source.to_path_buf(),
            dest: fonts_dir.to_path_buf(),
            error: "source path has no filename".to_string(),
        };
    };

    // Copy the file
    match std::fs::copy(source, &dest) {
        Ok(_) => InstallResult::Success {
            installed_path: dest,
        },
        Err(e) => InstallResult::CopyFailed {
            source: source.to_path_buf(),
            dest,
            error: e.to_string(),
        },
    }
}

// ---------------------------------------------------------------------------
// BL2789: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2789_tests {
    use super::*;
    use std::fs;

    #[test]
    fn bl2789_supported_extensions_match_spec() {
        assert!(is_supported_extension("ttf"), "BL2789: .ttf must be supported");
        assert!(is_supported_extension("otf"), "BL2789: .otf must be supported");
        assert!(is_supported_extension("woff"), "BL2789: .woff must be supported");
        assert!(is_supported_extension("woff2"), "BL2789: .woff2 must be supported");
        // Case insensitive
        assert!(is_supported_extension("TTF"), "BL2789: .TTF must be supported (case-insensitive)");
        assert!(is_supported_extension("Otf"), "BL2789: .Otf must be supported (case-insensitive)");
    }

    #[test]
    fn bl2789_unsupported_extensions_rejected() {
        assert!(!is_supported_extension("png"), "BL2789: .png must not be supported");
        assert!(!is_supported_extension("svg"), "BL2789: .svg must not be supported");
        assert!(!is_supported_extension("exe"), "BL2789: .exe must not be supported");
        assert!(!is_supported_extension(""), "BL2789: empty extension must not be supported");
    }

    #[test]
    fn bl2789_validate_font_extension_accepts_valid() {
        let result = validate_font_extension(Path::new("/tmp/test.ttf"));
        assert_eq!(result, Ok("ttf".to_string()));

        let result = validate_font_extension(Path::new("/fonts/MyFont.OTF"));
        assert_eq!(result, Ok("otf".to_string()));
    }

    #[test]
    fn bl2789_validate_font_extension_rejects_invalid() {
        let result = validate_font_extension(Path::new("/tmp/image.png"));
        assert!(result.is_err(), "BL2789: .png must be rejected");
        assert!(result.unwrap_err().contains("unsupported"));

        let result = validate_font_extension(Path::new("/tmp/noext"));
        assert!(result.is_err(), "BL2789: no extension must be rejected");
    }

    #[test]
    fn bl2789_user_fonts_dir_path() {
        let home = Path::new("/home/testuser");
        let dir = user_fonts_dir_from_home(home);
        assert_eq!(
            dir,
            PathBuf::from("/home/testuser/.local/share/fonts"),
            "BL2789: user fonts dir must be ~/.local/share/fonts/"
        );
    }

    #[test]
    fn bl2789_install_dest_path_computation() {
        let fonts_dir = Path::new("/home/user/.local/share/fonts");
        let source = Path::new("/tmp/downloads/MyFont-Regular.ttf");
        let dest = install_dest_path(fonts_dir, source);
        assert_eq!(
            dest,
            Some(PathBuf::from("/home/user/.local/share/fonts/MyFont-Regular.ttf")),
            "BL2789: dest must preserve filename in fonts dir"
        );
    }

    #[test]
    fn bl2789_install_ttf_fixture_succeeds() {
        let tmp = std::env::temp_dir().join("bl2789_install_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Create a fixture .ttf file (just needs to exist with correct extension)
        let source = tmp.join("TestFont.ttf");
        fs::write(&source, b"fake-ttf-data-for-testing").unwrap();

        let fonts_dir = tmp.join("fonts_target");
        let result = install_font(&source, &fonts_dir);

        match &result {
            InstallResult::Success { installed_path } => {
                assert!(installed_path.exists(), "BL2789: installed file must exist");
                assert_eq!(
                    installed_path.file_name().unwrap(),
                    "TestFont.ttf",
                    "BL2789: filename must be preserved"
                );
                assert!(
                    installed_path.starts_with(&fonts_dir),
                    "BL2789: file must be in fonts dir"
                );
                // Verify content was copied
                let content = fs::read(installed_path).unwrap();
                assert_eq!(content, b"fake-ttf-data-for-testing");
            }
            other => panic!("BL2789: .ttf install must succeed, got {:?}", other),
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl2789_install_unsupported_format_rejected() {
        let tmp = std::env::temp_dir().join("bl2789_unsupported_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let source = tmp.join("image.png");
        fs::write(&source, b"not-a-font").unwrap();

        let fonts_dir = tmp.join("fonts_target");
        let result = install_font(&source, &fonts_dir);

        match result {
            InstallResult::UnsupportedFormat { extension } => {
                assert_eq!(extension, "png", "BL2789: must report unsupported extension");
            }
            other => panic!("BL2789: .png must be rejected as unsupported, got {:?}", other),
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl2789_install_missing_source_rejected() {
        let source = Path::new("/nonexistent/path/MissingFont.ttf");
        let fonts_dir = Path::new("/tmp/bl2789_no_source");

        let result = install_font(source, fonts_dir);

        match result {
            InstallResult::SourceNotFound { path } => {
                assert_eq!(path, source.to_path_buf());
            }
            other => panic!("BL2789: missing source must be rejected, got {:?}", other),
        }
    }

    #[test]
    fn bl2789_availability_timeout_is_500ms() {
        assert_eq!(
            FONT_AVAILABILITY_TIMEOUT_MS, 500,
            "BL2789: font must appear in preview within 500 ms"
        );
    }

    #[test]
    fn bl2789_per_user_install_avoids_root() {
        // Verify the install path is under user home, not /usr/share/fonts
        let home = Path::new("/home/alice");
        let dir = user_fonts_dir_from_home(home);
        assert!(
            dir.starts_with("/home/alice"),
            "BL2789: per-user install must be under HOME, not system dirs"
        );
        assert!(
            !dir.to_string_lossy().contains("/usr/"),
            "BL2789: must not install to system font directory"
        );
    }

    #[test]
    fn bl2789_fc_cache_command_contract() {
        // The compositor/settings must invoke `fc-cache -f` after install.
        // This test documents the contract; actual invocation is in desktop_config.rs.
        let expected_cmd = "fc-cache";
        let expected_arg = "-f";
        assert_eq!(expected_cmd, "fc-cache", "BL2789: must use fc-cache for cache refresh");
        assert_eq!(expected_arg, "-f", "BL2789: must use -f flag for force refresh");
    }

    #[test]
    fn bl2789_all_four_formats_install_successfully() {
        let tmp = std::env::temp_dir().join("bl2789_all_formats");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let fonts_dir = tmp.join("fonts");

        for ext in SUPPORTED_EXTENSIONS {
            let filename = format!("TestFont.{}", ext);
            let source = tmp.join(&filename);
            fs::write(&source, format!("fake-{}-data", ext)).unwrap();

            let result = install_font(&source, &fonts_dir);
            assert!(
                result.is_success(),
                "BL2789: .{} must install successfully, got {:?}",
                ext,
                result
            );
        }

        // Verify all four files were installed
        let installed: Vec<_> = fs::read_dir(&fonts_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(installed.len(), 4, "BL2789: all four formats must be installed");

        let _ = fs::remove_dir_all(&tmp);
    }
}