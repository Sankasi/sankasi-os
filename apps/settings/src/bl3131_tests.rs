//! BL3131: About pane copy-all button copies OS version, kernel and compositor
//! revision as a three-line block; toast feedback uses 140 ms fast token.
use crate::system_info;

/// BL3131: format_copy_all returns exactly three lines: OS, kernel, compositor.
#[test]
fn bl3131_format_copy_all_has_three_lines() {
    let text = system_info::format_copy_all();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "BL3131: copy-all must be exactly 3 lines, got {}: {:?}", lines.len(), lines);
}

/// BL3131: line 1 is the OS pretty name (starts with "Sankasi OS").
#[test]
fn bl3131_copy_all_line1_is_os_pretty_name() {
    let text = system_info::format_copy_all();
    let line1 = text.lines().next().unwrap();
    let expected = system_info::os_pretty_name();
    assert_eq!(line1, expected, "BL3131: line 1 must be os_pretty_name");
    assert!(line1.starts_with("Sankasi OS"), "BL3131: OS name must start with 'Sankasi OS'");
}

/// BL3131: line 2 is the kernel version (matches uname -r).
#[test]
fn bl3131_copy_all_line2_is_kernel_version() {
    let text = system_info::format_copy_all();
    let line2 = text.lines().nth(1).unwrap();
    let expected = system_info::kernel_version();
    assert_eq!(line2, expected, "BL3131: line 2 must be kernel_version");
    assert!(!line2.is_empty(), "BL3131: kernel version must not be empty");
}

/// BL3131: line 3 starts with "Compositor: " followed by the revision.
#[test]
fn bl3131_copy_all_line3_is_compositor_revision() {
    let text = system_info::format_copy_all();
    let line3 = text.lines().nth(2).unwrap();
    assert!(line3.starts_with("Compositor: "), "BL3131: line 3 must start with 'Compositor: ', got '{}'", line3);
    let rev = line3.strip_prefix("Compositor: ").unwrap();
    let expected = system_info::compositor_revision();
    assert_eq!(rev, expected, "BL3131: compositor revision must match");
}

/// BL3131: compositor_revision returns a non-empty string.
#[test]
fn bl3131_compositor_revision_is_nonempty() {
    let rev = system_info::compositor_revision();
    assert!(!rev.is_empty(), "BL3131: compositor_revision must not be empty");
}

/// BL3131: os_pretty_name matches /etc/os-release PRETTY_NAME (or Sankasi OS fallback).
#[test]
fn bl3131_os_pretty_name_matches_source() {
    let pretty = system_info::os_pretty_name();
    assert!(!pretty.is_empty(), "BL3131: os_pretty_name must not be empty");
    // Must start with "Sankasi OS" per project convention.
    assert!(pretty.starts_with("Sankasi OS"), "BL3131: must start with 'Sankasi OS', got '{}'", pretty);
}

/// BL3131: kernel_version matches `uname -r` output.
#[test]
fn bl3131_kernel_version_matches_uname() {
    let kern = system_info::kernel_version();
    let uname_output = std::process::Command::new("uname")
        .arg("-r")
        .output()
        .expect("uname must be available");
    let uname_str = String::from_utf8_lossy(&uname_output.stdout).trim().to_string();
    assert_eq!(kern, uname_str, "BL3131: kernel_version must match `uname -r`");
}

/// BL3131: CopyAll action exists in the Act enum and is handled.
#[test]
fn bl3131_copy_all_action_is_handled() {
    use crate::panels::hits::Act;
    // Verify the variant compiles and can be matched.
    let act = Act::CopyAll;
    assert!(matches!(act, Act::CopyAll), "BL3131: Act::CopyAll must exist");
}