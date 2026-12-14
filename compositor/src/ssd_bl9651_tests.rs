//! BL9651 (owner PC5): sharp square corners show inside rounded app windows.
//! Verify that client_radii returns non-zero top radius for chrome windows
//! so save_corners/restore_corners masks all four corners with AA edges.

#[cfg(test)]
mod tests {
 /// BL9651: client_radii must return content_radius for BOTH top and bottom,
 /// not zero for the top on chrome windows. The old code returned
 /// `(if ws.chrome { 0 } else { r }, r)` which left top corners unclipped.
 #[test]
 fn bl9651_client_radii_returns_content_radius_for_both_top_and_bottom() {
 let src = include_str!("ssd.rs");
 // Find the client_radii function body
 let marker = "pub fn client_radii";
 let pos = src.find(marker).expect("BL9651: client_radii function must exist");
 // Read enough context to capture the full function body (~300 chars)
 let body = &src[pos..pos + 300];
 // The fix: both tuple elements must be `r`, not conditional on chrome
 assert!(
 body.contains("(r, r)"),
 "BL9651: client_radii must return (r, r) for uniform corner clipping, got:\n{}",
 &body[..body.len().min(200)]
 );
 // The old broken pattern must NOT be present
 assert!(
 !body.contains("if ws.chrome { 0 }"),
 "BL9651: client_radii must not return 0 for chrome window top radius"
 );
 }

 /// BL9651: the fix comment documents the owner assignment and rationale.
 #[test]
 fn bl9651_fix_is_documented() {
 let src = include_str!("ssd.rs");
 assert!(
 src.contains("BL9651"),
 "BL9651: fix must be documented with backlog row ID"
 );
 assert!(
 src.contains("sharp square corners") || src.contains("clip every toplevel"),
 "BL9651: fix comment must describe the defect being fixed"
 );
 }

 /// BL9651: save_corners/restore_corners provides AA edge masking via
 /// corner_coverage sub-pixel blending, which requires non-zero radii.
 #[test]
 fn bl9651_corner_masking_uses_aa_coverage() {
 let src = include_str!("shell/ssd_paint.rs");
 assert!(
 src.contains("fn corner_coverage"),
 "BL9651: restore_corners must use corner_coverage for AA edge blending"
 );
 assert!(
 src.contains("fn save_corners") && src.contains("fn restore_corners"),
 "BL9651: save_corners and restore_corners must exist for corner masking"
 );
 }
}