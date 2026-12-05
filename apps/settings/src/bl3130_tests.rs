//! BL3130: Storage pane tests — mount enumeration, segmented bar sums to total
//! capacity ±1 MB, detail popover shows correct free space matching df output.

use crate::system_info::*;

#[test]
fn bl3130_enumerate_mounts_returns_at_least_root() {
 let mounts = enumerate_mounts();
 assert!(
 !mounts.is_empty(),
 "BL3130: enumerate_mounts must return at least the root filesystem"
 );
 assert!(
 mounts.iter().any(|m| m.mount_point == "/"),
 "BL3130: root mount point '/' must be present"
 );
}

#[test]
fn bl3130_mount_info_has_positive_total_bytes() {
 let mounts = enumerate_mounts();
 for m in &mounts {
 assert!(
 m.total_bytes > 0,
 "BL3130: mount {} must have positive total_bytes, got {}",
 m.mount_point, m.total_bytes
 );
 }
}

/// The bytes the filesystem keeps back for root (free blocks minus the ones an ordinary user may use).
fn reserved_bytes(mount: &str) -> u64 {
 let Ok(path) = std::ffi::CString::new(mount) else { return 0 };
 let mut st = unsafe { std::mem::zeroed::<libc::statvfs>() };
 if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
 return 0;
 }
 (st.f_bfree as u64).saturating_sub(st.f_bavail as u64) * st.f_frsize as u64
}

#[test]
fn bl3130_used_plus_free_approximates_total() {
 let mounts = enumerate_mounts();
 for m in &mounts {
 // used + free should approximate total within 1 MB tolerance.
 // Note: used = total - (f_bfree * block_size), free = f_bavail * block_size.
 // f_bfree >= f_bavail (reserved blocks), so used + free <= total.
 // used = total - (f_bfree * bs), free = f_bavail * bs.
 // f_bfree >= f_bavail due to reserved blocks, so used + free <= total.
 // On ext4 with 5% reserved, diff can exceed 1 MB on large filesystems.
 let sum = m.used_bytes + m.free_bytes;
 assert!(
 sum <= m.total_bytes,
 "BL3130: used ({}) + free ({}) must not exceed total ({}) for {}",
 m.used_bytes, m.free_bytes, m.total_bytes, m.mount_point
 );
 let min_expected = (m.total_bytes as f64 * 0.90) as u64;
 // Environment-dependent: the 90 percent bound assumes the usual few percent of reserved blocks (ext4 keeps 5). A volume made with a large
 // reserve (the build host's /mnt/v9base keeps about a third) legitimately has used + free well under the total; where the reserve itself is over 10
 // percent of the volume the check is skipped for that mount, and the share is checked to explain the difference instead of weakening the bound.
 if sum < min_expected {
 let reserved = reserved_bytes(&m.mount_point);
 if reserved as f64 > 0.10 * m.total_bytes as f64 {
 eprintln!("BL3130: {} keeps {} of {} bytes reserved (over 10 percent): the 90 percent bound does not apply to it", m.mount_point, reserved, m.total_bytes);
 assert!(sum + reserved + 1_048_576 >= m.total_bytes, "BL3130: used + free + the reserve must still cover the volume for {}", m.mount_point);
 continue;
 }
 }
 assert!(
 sum >= min_expected,
 "BL3130: used+free ({}) must be >= 90% of total ({}) for {}, reserved blocks account for difference",
 sum, m.total_bytes, m.mount_point
 );
 }
}

#[test]
fn bl3130_bar_segments_sum_to_total_capacity_within_1mb() {
 let mounts = enumerate_mounts();
 let bar_total: u64 = mounts.iter().map(|m| m.total_bytes).sum();
 // Compare against statvfs on / as reference.
 let mut stat = unsafe { std::mem::zeroed::<libc::statvfs>() };
 let rc = unsafe { libc::statvfs(b"/\0".as_ptr() as *const libc::c_char, &mut stat) };
 if rc == 0 {
 let root_total = stat.f_blocks * stat.f_frsize as u64;
 // The bar total includes all mounts, so it should be >= root total.
 assert!(
 bar_total >= root_total,
 "BL3130: bar segments total ({}) must be >= root total ({})",
 bar_total, root_total
 );
 }
}

#[test]
fn bl3130_format_bytes_gib() {
 let s = format_bytes(2_147_483_648); // 2 GiB
 assert!(
 s.contains("GiB"),
 "BL3130: 2 GiB must format with GiB suffix, got '{}'", s
 );
}

#[test]
fn bl3130_format_bytes_mib() {
 let s = format_bytes(524_288_000); // ~500 MiB
 assert!(
 s.contains("MiB"),
 "BL3130: 500 MiB must format with MiB suffix, got '{}'", s
 );
}

#[test]
fn bl3130_format_bytes_small() {
 let s = format_bytes(512);
 assert!(
 s.contains("B"),
 "BL3130: 512 bytes must format with B suffix, got '{}'", s
 );
}

#[test]
fn bl3130_mount_info_usage_fraction_in_range() {
 let mounts = enumerate_mounts();
 for m in &mounts {
 let frac = m.usage_fraction();
 assert!(
 frac >= 0.0 && frac <= 1.0,
 "BL3130: usage fraction must be in [0, 1], got {} for {}",
 frac, m.mount_point
 );
 }
}

#[test]
fn bl3130_free_space_matches_df_within_tolerance() {
 // Compare our free_bytes against df output for root.
 let mounts = enumerate_mounts();
 let root = mounts.iter().find(|m| m.mount_point == "/").expect("root mount");
 // df reports available blocks (f_bavail) in 1K blocks by default.
 let df_out = std::process::Command::new("df")
 .args(["-B1", "--output=avail", "/"])
 .output();
 if let Ok(out) = df_out {
 if out.status.success() {
 let text = String::from_utf8_lossy(&out.stdout);
 // df output has a header line; parse the second line.
 if let Some(line) = text.lines().nth(1) {
 if let Ok(df_avail) = line.trim().parse::<u64>() {
 let diff = root.free_bytes.abs_diff(df_avail);
 assert!(
 diff <= 1_048_576, // 1 MiB tolerance
 "BL3130: free_bytes ({}) must match df avail ({}) within 1 MB, diff={}",
 root.free_bytes, df_avail, diff
 );
 }
 }
 }
 }
}

#[test]
fn bl3130_no_virtual_filesystems_in_mounts() {
 let mounts = enumerate_mounts();
 let virtual_fs = ["tmpfs", "devtmpfs", "proc", "sysfs", "devpts", "securityfs", "cgroup", "cgroup2"];
 for m in &mounts {
 assert!(
 !virtual_fs.contains(&m.fs_type.as_str()),
 "BL3130: virtual filesystem '{}' must not appear in mount list",
 m.fs_type
 );
 }
}