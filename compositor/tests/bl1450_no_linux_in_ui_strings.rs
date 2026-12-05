//! BL1450: audit all UI strings to ensure none contain the word "Linux".
//! Spec §0 and §12 compliance: the product name is Sankasi OS, not Linux.
//! This test walks all .rs source files in the workspace (excluding test
//! files and apps that reference third-party OS names), extracts string
//! literals, and asserts zero case-insensitive standalone-word matches
//! for "Linux" outside of allowed technical patterns.

use std::fs;
use std::path::{Path, PathBuf};

/// Directories to scan for .rs source files.
/// Only Sankasi's own UI surface code is audited; apps that interact
/// with other operating systems (installer, store ODRS) legitimately
/// reference "Linux" as a third-party OS name and are excluded.
const SCAN_DIRS: &[&str] = &[
    "compositor/src",
    "crates",
    "shell",
];

/// Sub-paths to skip entirely — these contain legitimate third-party
/// OS references or are test infrastructure, not Sankasi UI strings.
const SKIP_PATH_CONTAINS: &[&str] = &[
    "/tests/",
    "_tests.rs",
    "bl1306_ui_strings",
    "apps/installer",
    "apps/store/src/odrs",
];

/// Patterns that are technical references, not user-facing strings.
/// These are allowed to contain "linux" (case-insensitive).
const ALLOWED_PATTERNS: &[&str] = &[
    "target_os",
    "cfg(",
    "#[cfg",
    "not(target_os",
    "linux-image",
    "libc6",
    "/proc/",
    "/sys/",
    "uname",
    "kernel",
    "modprobe",
    "insmod",
    "dmesg",
    "udev",
    "systemd",
    "cgroup",
    "namespace",
    "syscall",
    "ioctl",
    "epoll",
    "inotify",
    "signalfd",
    "eventfd",
    "timerfd",
    "memfd",
    "pidfd",
    "seccomp",
    "apparmor",
    "selinux",
    "wayland",
    "xdg",
    "dbus",
    "pulseaudio",
    "pipewire",
    "alsa",
    "drm",
    "kms",
    "gbm",
    "egl",
    "gles",
    "vulkan",
    "opengl",
    // Third-party OS names referenced for compatibility
    "gnu/linux",
    "debian gnu",
    "fedora linux",
    "linux mint",
    "linux filesystem",
    // Debian firmware package names
    "firmware-linux",
    // Linux kernel header paths
    "linux/kd.h",
    "linux/input",
    "linux/uinput",
    // Third-party email addresses containing "linux"
    "vscode-linux@",
    // Platform capability descriptions
    "readable on linux",
    "detect linux",
    // Test assertion messages referencing OS detection
    "bl210:",
    // GRUB config templates
    "grub_cmdline_linux",
    // Wayland protocol names (zwp_linux_dmabuf_v1 is a spec identifier)
    "zwp_linux_dmabuf",
    "linux_dmabuf",
    // Third-party package maintainer metadata
    "chrome linux team",
];

/// Recursively collect all .rs files under a directory, skipping test dirs.
fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name == "target" || name.starts_with('.') || name == "tests" {
                        continue;
                    }
                }
                collect_rs_files(&path, out);
            } else if path.extension().map_or(false, |ext| ext == "rs") {
                out.push(path);
            }
        }
    }
}

/// Check if a path should be skipped (test files, third-party OS apps).
fn should_skip_path(path: &Path, workspace_root: &Path) -> bool {
    let rel = path.strip_prefix(workspace_root).unwrap_or(path);
    let rel_str = rel.to_string_lossy();
    SKIP_PATH_CONTAINS.iter().any(|skip| rel_str.contains(skip))
}

/// Check if a line contains an allowed technical pattern.
fn is_technical_reference(line: &str) -> bool {
    let lower = line.to_lowercase();
    ALLOWED_PATTERNS.iter().any(|p| lower.contains(p))
}

/// Check if a line is a comment (// or /* style).
fn is_comment_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*')
}

/// Extract string literals from a line (simple heuristic: content between quotes).
fn extract_string_literals(line: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == '"' {
            chars.next();
            let mut s = String::new();
            let mut escaped = false;
            while let Some(&ch) = chars.peek() {
                if escaped {
                    s.push(ch);
                    escaped = false;
                    chars.next();
                } else if ch == '\\' {
                    escaped = true;
                    chars.next();
                } else if ch == '"' {
                    chars.next();
                    break;
                } else {
                    s.push(ch);
                    chars.next();
                }
            }
            strings.push(s);
        } else {
            chars.next();
        }
    }
    strings
}

/// Check if a string contains "linux" as a standalone word (case-insensitive).
fn contains_linux_word(s: &str) -> bool {
    let lower = s.to_lowercase();
    for (i, _) in lower.match_indices("linux") {
        let before_ok = i == 0 || !lower.as_bytes()[i - 1].is_ascii_alphanumeric();
        let after_idx = i + 5;
        let after_ok = after_idx >= lower.len() || !lower.as_bytes()[after_idx].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

#[test]
fn bl1450_no_linux_in_ui_strings() {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut violations: Vec<String> = Vec::new();
    let mut files_scanned = 0u32;

    for dir in SCAN_DIRS {
        let scan_path = workspace_root.join(dir);
        if !scan_path.exists() {
            continue;
        }
        let mut rs_files = Vec::new();
        collect_rs_files(&scan_path, &mut rs_files);
        for path in rs_files {
            if should_skip_path(&path, workspace_root) {
                continue;
            }
            files_scanned += 1;
            let content = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let rel_path = path.strip_prefix(workspace_root).unwrap_or(&path);
            // BL3701: robustly skip #[cfg(test)] modules and fixtures.
            // Tracks whether the previous non-blank line was #[cfg(test)],
            // then counts braces from the mod/struct/impl line onward.
            // This handles blank lines/comments between attribute and item,
            // nested items inside test modules, and multiple test modules.
            let mut cfg_test_depth: i32 = 0;
            let mut prev_was_cfg_test = false;
            let mut in_cfg_test = false;
            for (line_num, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                // Detect #[cfg(test)] attribute (standalone or with whitespace).
                let is_cfg_test_attr = trimmed == "#[cfg(test)]"
                    || trimmed.starts_with("#[cfg(test)]");
                if is_cfg_test_attr {
                    prev_was_cfg_test = true;
                    continue;
                }
                // If previous non-blank line was #[cfg(test)] and this line
                // starts a block (mod, fn, struct, impl, etc.), enter test mode.
                if prev_was_cfg_test && !trimmed.is_empty() && !trimmed.starts_with("//") {
                    in_cfg_test = true;
                    cfg_test_depth = 0;
                    prev_was_cfg_test = false;
                } else if !trimmed.is_empty() && !trimmed.starts_with("//") {
                    prev_was_cfg_test = false;
                }
                // Track brace depth when inside a #[cfg(test)] block.
                if in_cfg_test {
                    for ch in line.chars() {
                        match ch {
                            '{' => cfg_test_depth += 1,
                            '}' => {
                                cfg_test_depth -= 1;
                                if cfg_test_depth <= 0 {
                                    in_cfg_test = false;
                                    cfg_test_depth = 0;
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    continue; // skip all lines inside #[cfg(test)] blocks
                }
                if is_comment_line(line) {
                    continue;
                }
                if is_technical_reference(line) {
                    continue;
                }
                for literal in extract_string_literals(line) {
                    if contains_linux_word(&literal) {
                        violations.push(format!(
                            "{}:{}: {:?}",
                            rel_path.display(),
                            line_num + 1,
                            literal
                        ));
                    }
                }
            }
        }
    }

    assert!(
        files_scanned > 100,
        "BL1450: must scan at least 100 source files (scanned {})",
        files_scanned
    );

    assert!(
        violations.is_empty(),
        "BL1450: found {} UI string(s) containing 'Linux' (spec §0/§12 violation):\n{}",
        violations.len(),
        violations.join("\n")
    );
}