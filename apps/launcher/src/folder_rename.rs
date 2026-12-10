//! BL2764: App folder rename validation — empty/whitespace reverts to previous
//! name with shake animation (3 cycles × 80 ms); tile labels truncate at 24
//! characters with ellipsis but store the full string. Design decision per
//! look-and-feel.md §2.2 tile label rules.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Maximum number of characters displayed in a folder tile label before
/// truncation with ellipsis. The full name is always stored.
pub const TILE_LABEL_MAX_CHARS: usize = 24;

/// Number of shake cycles when validation fails (empty or whitespace-only name).
pub const SHAKE_CYCLES: u32 = 3;

/// Duration of each shake cycle in milliseconds.
pub const SHAKE_CYCLE_MS: u32 = 80;

/// Total shake animation duration in milliseconds.
pub const SHAKE_DURATION_MS: u32 = SHAKE_CYCLES * SHAKE_CYCLE_MS;

/// Validate a proposed folder name. Returns `Ok(trimmed)` if valid, or
/// `Err(previous)` if the name is empty or whitespace-only (caller should
/// revert to `previous` and trigger the shake animation).
pub fn validate_folder_name(proposed: &str, previous: &str) -> Result<String, String> {
    let trimmed = proposed.trim();
    if trimmed.is_empty() {
        Err(previous.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

/// Truncate a folder name for tile display. Names longer than
/// `TILE_LABEL_MAX_CHARS` are truncated and appended with ellipsis. Shorter names
/// are returned unchanged. The full name is always stored separately.
pub fn tile_label(name: &str) -> String {
    if name.chars().count() > TILE_LABEL_MAX_CHARS {
        let truncated: String = name.chars().take(TILE_LABEL_MAX_CHARS).collect();
        format!("{}\u{2026}", truncated)
    } else {
        name.to_string()
    }
}

/// Compute the horizontal shake offset for a given elapsed time in
/// milliseconds. Returns 0 when the animation is complete. The shake uses a
/// sine wave with amplitude that decays linearly over the duration.
pub fn shake_offset(elapsed_ms: u32) -> i32 {
    if elapsed_ms >= SHAKE_DURATION_MS {
        return 0;
    }
    let t = elapsed_ms as f64 / SHAKE_DURATION_MS as f64;
    let decay = 1.0 - t;
    let phase = (elapsed_ms as f64 / SHAKE_CYCLE_MS as f64) * std::f64::consts::TAU;
    let amplitude = 6.0 * decay; // 6 px max displacement
    (amplitude * phase.sin()).round() as i32
}

// ---------------------------------------------------------------------------
// BL2764 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2764_tests {
    use super::*;

    /// BL2764: empty string reverts to previous name.
    #[test]
    fn bl2764_empty_reverts_to_previous() {
        let result = validate_folder_name("", "Work Apps");
        assert!(result.is_err(), "BL2764: empty name must revert");
        assert_eq!(result.unwrap_err(), "Work Apps",
            "BL2764: must revert to previous name on empty input");
    }

    /// BL2764: whitespace-only string reverts to previous name.
    #[test]
    fn bl2764_whitespace_only_reverts() {
        let result = validate_folder_name(" \t\n ", "Utilities");
        assert!(result.is_err(), "BL2764: whitespace-only name must revert");
        assert_eq!(result.unwrap_err(), "Utilities");
    }

    /// BL2764: valid name is accepted and trimmed.
    #[test]
    fn bl2764_valid_name_accepted_and_trimmed() {
        let result = validate_folder_name(" My Folder ", "Old Name");
        assert!(result.is_ok(), "BL2764: valid name must be accepted");
        assert_eq!(result.unwrap(), "My Folder",
            "BL2764: name must be trimmed of leading/trailing whitespace");
    }

    /// BL2764: single character name is valid.
    #[test]
    fn bl2764_single_char_name_valid() {
        let result = validate_folder_name("A", "Previous");
        assert_eq!(result.unwrap(), "A", "BL2764: single char name must be valid");
    }

    /// BL2764: tile label truncates at 24 characters with ellipsis.
    #[test]
    fn bl2764_tile_label_truncates_at_24_chars() {
        let long_name = "This Is A Very Long Folder Name That Exceeds Limit";
        let label = tile_label(long_name);
        assert!(label.ends_with('\u{2026}'), "BL2764: truncated label must end with ellipsis");
        assert_eq!(label.chars().count(), TILE_LABEL_MAX_CHARS + 1,
            "BL2764: truncated label must be {} chars + ellipsis", TILE_LABEL_MAX_CHARS);
    }

    /// BL2764: tile label preserves short names unchanged.
    #[test]
    fn bl2764_tile_label_preserves_short_names() {
        assert_eq!(tile_label("Work"), "Work", "BL2764: short name must be unchanged");
        assert_eq!(tile_label(""), "", "BL2764: empty label must remain empty");
    }

    /// BL2764: tile label at exactly 24 chars has no ellipsis.
    #[test]
    fn bl2764_tile_label_at_boundary_no_ellipsis() {
        let exact: String = "A".repeat(TILE_LABEL_MAX_CHARS);
        let label = tile_label(&exact);
        assert_eq!(label, exact, "BL2764: exactly {} chars must not truncate", TILE_LABEL_MAX_CHARS);
        assert!(!label.ends_with('\u{2026}'), "BL2764: boundary name must not have ellipsis");
    }

    /// BL2764: tile label at 25 chars gets ellipsis.
    #[test]
    fn bl2764_tile_label_one_over_truncates() {
        let over: String = "B".repeat(TILE_LABEL_MAX_CHARS + 1);
        let label = tile_label(&over);
        assert!(label.ends_with('\u{2026}'), "BL2764: {} chars must truncate", TILE_LABEL_MAX_CHARS + 1);
        assert_eq!(label.chars().count(), TILE_LABEL_MAX_CHARS + 1);
    }

    /// BL2764: full string is stored even when tile truncates.
    #[test]
    fn bl2764_full_string_stored_despite_truncation() {
        let full = "Development Tools And Utilities Collection";
        let display = tile_label(full);
        assert_ne!(display, full, "BL2764: display must differ from full name");
        assert!(full.len() > display.len(), "BL2764: full name must be longer than display");
        assert_eq!(full, "Development Tools And Utilities Collection",
            "BL2764: full string must be preserved for storage");
    }

    /// BL2764: shake constants match spec values.
    #[test]
    fn bl2764_shake_constants_match_spec() {
        assert_eq!(SHAKE_CYCLES, 3, "BL2764: shake must have 3 cycles");
        assert_eq!(SHAKE_CYCLE_MS, 80, "BL2764: each shake cycle must be 80 ms");
        assert_eq!(SHAKE_DURATION_MS, 240, "BL2764: total shake duration must be 240 ms");
    }

    /// BL2764: TILE_LABEL_MAX_CHARS is 24 per look-and-feel.md section 2.2.
    #[test]
    fn bl2764_tile_label_max_is_24() {
        assert_eq!(TILE_LABEL_MAX_CHARS, 24,
            "BL2764: tile label max must be 24 chars per look-and-feel.md section 2.2");
    }

    /// BL2764: shake_offset returns 0 after animation completes.
    #[test]
    fn bl2764_shake_offset_zero_after_completion() {
        assert_eq!(shake_offset(SHAKE_DURATION_MS), 0,
            "BL2764: offset must be 0 at exactly SHAKE_DURATION_MS");
        assert_eq!(shake_offset(SHAKE_DURATION_MS + 100), 0,
            "BL2764: offset must be 0 after animation ends");
    }

    /// BL2764: shake_offset produces non-zero values during animation.
    #[test]
    fn bl2764_shake_offset_nonzero_during_animation() {
        let mut has_nonzero = false;
        for ms in (0..SHAKE_DURATION_MS).step_by(5) {
            if shake_offset(ms) != 0 {
                has_nonzero = true;
                break;
            }
        }
        assert!(has_nonzero, "BL2764: shake must produce non-zero offsets during animation");
    }

    /// BL2764: unicode characters count correctly for truncation.
    #[test]
    fn bl2764_unicode_chars_count_correctly() {
        let emoji: String = "\u{1f389}".repeat(24);
        let label = tile_label(&emoji);
        assert_eq!(label, emoji, "BL2764: 24 unicode chars must not truncate");

        let emoji_over: String = "\u{1f389}".repeat(25);
        let label_over = tile_label(&emoji_over);
        assert!(label_over.ends_with('\u{2026}'), "BL2764: 25 unicode chars must truncate");
    }
}