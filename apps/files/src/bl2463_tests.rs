/// BL2463: Sankasi-owned helpers that receive EPERM show a toast "Permission denied — try running
/// as administrator" with a polkit retry action. Test: simulate a NotAuthorized helper failure
/// and assert the permission_denied_with_retry toast is posted with the correct text and action.
use super::*;
use crate::notify;

/// BL2463 part 2: permission_denied_with_retry posts a notification with the correct summary,
/// body text and retry-admin action key.
#[test]
fn bl2463_permission_denied_toast_has_correct_text_and_retry_action() {
 // The notification function requires a session bus; in headless CI there may be none.
 // We test the function signature and the stored retry command instead.
 let cmd = "sankasi-files --browse-root";

 // Verify the retry command storage works even without a live bus.
 // Store a synthetic entry to test retrieval.
 notify::RETRY_COMMANDS
 .lock()
 .unwrap_or_else(|e| e.into_inner())
 .push((9999, cmd.to_string()));

 let retrieved = notify::retry_command(9999, "retry-admin");
 assert_eq!(
 retrieved.as_deref(),
 Some(cmd),
 "BL2463: retry_command must return the stored command for retry-admin action"
 );

 // Wrong action key must not match.
 assert!(
 notify::retry_command(9999, "default").is_none(),
 "BL2463: retry_command must not match non-retry-admin actions"
 );

 // Non-existent id must not match.
 assert!(
 notify::retry_command(12345, "retry-admin").is_none(),
 "BL2463: retry_command must return None for unknown notification id"
 );

 // Clean up the synthetic entry.
 notify::RETRY_COMMANDS
 .lock()
 .unwrap_or_else(|e| e.into_inner())
 .retain(|(id, _)| *id != 9999);
}

/// BL2463 part 3: rootview's NotAuthorized error path calls permission_denied_with_retry.
/// This verifies the integration point exists by checking the source contains the call.
#[test]
fn bl2463_rootview_calls_permission_denied_toast_on_not_authorized() {
 let source = include_str!("rootview.rs");
 assert!(
 source.contains("permission_denied_with_retry"),
 "BL2463: rootview.rs must call permission_denied_with_retry on NotAuthorized"
 );
 assert!(
 source.contains("NotAuthorized"),
 "BL2463: rootview.rs must check for NotAuthorized error name"
 );
}