//! BL3147: iTIP invitation handling — parse ATTENDEE invitations from CalDAV inbox,
//! Accept/Decline buttons send METHOD:REPLY back to organizer via CalDAV SCHEDULE-POST,
//! button press uses instant 80 ms feedback (look-and-feel.md §9).

use crate::event::{Event, Local};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

// ── Constants ───────────────────────────────────────────────────────────────

/// BL3147: instant token from look-and-feel.md §9 (80 ms) for Accept/Decline button feedback.
pub const INVITATION_BUTTON_FEEDBACK_MS: u64 = 80;

// ── Invitation status ───────────────────────────────────────────────────────

/// The RSVP status of an attendee in an iTIP invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttendeeStatus {
    /// No response yet (default for incoming invitations).
    NeedsAction,
    /// Attendee accepted the invitation.
    Accepted,
    /// Attendee declined the invitation.
    Declined,
    /// Attendee tentatively accepted.
    Tentative,
}

impl AttendeeStatus {
    /// Parse from iCalendar PARTSTAT parameter value.
    pub fn from_partstat(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "ACCEPTED" => AttendeeStatus::Accepted,
            "DECLINED" => AttendeeStatus::Declined,
            "TENTATIVE" => AttendeeStatus::Tentative,
            _ => AttendeeStatus::NeedsAction,
        }
    }

    /// Convert to iCalendar PARTSTAT parameter value.
    pub fn to_partstat(self) -> &'static str {
        match self {
            AttendeeStatus::NeedsAction => "NEEDS-ACTION",
            AttendeeStatus::Accepted => "ACCEPTED",
            AttendeeStatus::Declined => "DECLINED",
            AttendeeStatus::Tentative => "TENTATIVE",
        }
    }
}

// ── Invitation model ────────────────────────────────────────────────────────

/// An iTIP invitation parsed from a CalDAV inbox VEVENT with ATTENDEE properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invitation {
    /// The event UID this invitation refers to.
    pub uid: String,
    /// Event title (SUMMARY).
    pub title: String,
    /// Event start time.
    pub start: Local,
    /// Event end time.
    pub end: Local,
    /// The organizer's email/CUA (ORGANIZER property).
    pub organizer: String,
    /// The current user's attendee status.
    pub my_status: AttendeeStatus,
    /// Whether this invitation has been responded to locally.
    pub responded: bool,
}

// ── iTIP parsing ────────────────────────────────────────────────────────────

/// Parse an iTIP invitation from raw ICS text. Returns None if the text does not
/// contain a valid VEVENT with ORGANIZER and ATTENDEE properties.
pub fn parse_invitation(ics_text: &str, my_email: &str) -> Option<Invitation> {
    let lines: Vec<&str> = ics_text.lines().collect();
    let mut in_vevent = false;
    let mut uid = String::new();
    let mut summary = String::new();
    let mut start: Option<Local> = None;
    let mut end: Option<Local> = None;
    let mut organizer = String::new();
    let mut my_status = AttendeeStatus::NeedsAction;
    let mut has_attendee = false;

    for line in &lines {
        let line = line.trim();
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_vevent = true;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            in_vevent = false;
            continue;
        }
        if !in_vevent {
            continue;
        }

        // Parse UID
        if let Some(val) = strip_prop(line, "UID") {
            uid = val.to_string();
        }
        // Parse SUMMARY
        else if let Some(val) = strip_prop(line, "SUMMARY") {
            summary = unescape_ical(val);
        }
        // Parse DTSTART
        else if let Some(val) = strip_prop(line, "DTSTART") {
            start = parse_ical_datetime(val);
        }
        // Parse DTEND
        else if let Some(val) = strip_prop(line, "DTEND") {
            end = parse_ical_datetime(val);
        }
        // Parse ORGANIZER
        else if let Some(val) = strip_prop(line, "ORGANIZER") {
            organizer = val.strip_prefix("mailto:").unwrap_or(val).to_string();
        }
        // Parse ATTENDEE — check if it matches our email
        else if let Some(val) = strip_prop(line, "ATTENDEE") {
            let cu = val.strip_prefix("mailto:").unwrap_or(val);
            if cu.eq_ignore_ascii_case(my_email) {
                has_attendee = true;
                // Extract PARTSTAT parameter
                if let Some(params_start) = line.find(';') {
                    if let Some(params_end) = line.find(':') {
                        let params = &line[params_start + 1..params_end];
                        for param in params.split(';') {
                            if let Some((key, value)) = param.split_once('=') {
                                if key.eq_ignore_ascii_case("PARTSTAT") {
                                    my_status = AttendeeStatus::from_partstat(value);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if uid.is_empty() || organizer.is_empty() || !has_attendee || start.is_none() {
        return None;
    }

    let start = start.unwrap();
    let end = end.unwrap_or(start + chrono::Duration::hours(1));

    Some(Invitation {
        uid,
        title: if summary.is_empty() { "(no title)".into() } else { summary },
        start,
        end,
        organizer,
        my_status,
        responded: my_status != AttendeeStatus::NeedsAction,
    })
}

// ── METHOD:REPLY generation ─────────────────────────────────────────────────

/// Generate a METHOD:REPLY ICS body for accepting or declining an invitation.
/// This is sent back to the organizer via CalDAV SCHEDULE-POST.
pub fn generate_reply(invitation: &Invitation, response: AttendeeStatus, my_email: &str) -> String {
    let dtstamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let dtstart = invitation.start.format("%Y%m%dT%H%M%S");
    let dtend = invitation.end.format("%Y%m%dT%H%M%S");

    format!(
        "BEGIN:VCALENDAR\r\n\
         VERSION:2.0\r\n\
         PRODID:-//Sankasi OS//Calendar//EN\r\n\
         METHOD:REPLY\r\n\
         BEGIN:VEVENT\r\n\
         UID:{}\r\n\
         DTSTAMP:{}\r\n\
         DTSTART:{}\r\n\
         DTEND:{}\r\n\
         ORGANIZER:mailto:{}\r\n\
         ATTENDEE;PARTSTAT={}:mailto:{}\r\n\
         END:VEVENT\r\n\
         END:VCALENDAR\r\n",
        invitation.uid,
        dtstamp,
        dtstart,
        dtend,
        invitation.organizer,
        response.to_partstat(),
        my_email,
    )
}

// ── Accept/Decline actions ──────────────────────────────────────────────────

/// Result of accepting or declining an invitation.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplyResult {
    /// The METHOD:REPLY ICS body that was (or would be) sent.
    pub reply_ics: String,
    /// The new attendee status after the action.
    pub new_status: AttendeeStatus,
    /// Whether the local event should move from tentative to confirmed.
    pub confirmed: bool,
}

/// Accept an invitation: generates the METHOD:REPLY and returns the new status.
pub fn accept_invitation(invitation: &Invitation, my_email: &str) -> ReplyResult {
    let reply = generate_reply(invitation, AttendeeStatus::Accepted, my_email);
    ReplyResult {
        reply_ics: reply,
        new_status: AttendeeStatus::Accepted,
        confirmed: true,
    }
}

/// Decline an invitation: generates the METHOD:REPLY and returns the new status.
pub fn decline_invitation(invitation: &Invitation, my_email: &str) -> ReplyResult {
    let reply = generate_reply(invitation, AttendeeStatus::Declined, my_email);
    ReplyResult {
        reply_ics: reply,
        new_status: AttendeeStatus::Declined,
        confirmed: false,
    }
}

// ── Helpers ─────────────────────────────────────────────────────────────────

/// Strip an iCalendar property name prefix (e.g., "UID:value" → Some("value")).
fn strip_prop<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    // Handle both "NAME:value" and "NAME;PARAM=value:value"
    let upper = line.to_ascii_uppercase();
    let name_upper = name.to_ascii_uppercase();
    if upper.starts_with(&name_upper) {
        let rest = &line[name.len()..];
        if rest.starts_with(':') {
            return Some(&rest[1..]);
        }
        if rest.starts_with(';') {
            // Find the colon after parameters
            if let Some(colon_pos) = rest.find(':') {
                return Some(&rest[colon_pos + 1..]);
            }
        }
    }
    None
}

/// Unescape iCalendar text (\n → newline, \\ → backslash).
fn unescape_ical(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse an iCalendar datetime string (YYYYMMDDTHHMMSS or YYYYMMDDTHHMMSSZ) into a NaiveDateTime.
fn parse_ical_datetime(s: &str) -> Option<Local> {
    let s = s.trim().trim_end_matches('Z');
    NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%S").ok()
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl3147_tests {
    use super::*;
    use chrono::NaiveDate;

    const SAMPLE_INVITATION: &str = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
METHOD:REQUEST\r\n\
BEGIN:VEVENT\r\n\
UID:invite-001@example.com\r\n\
DTSTART:20261215T140000Z\r\n\
DTEND:20261215T150000Z\r\n\
SUMMARY:Team Meeting\r\n\
ORGANIZER:mailto:boss@example.com\r\n\
ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:me@example.com\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn bl3147_button_feedback_is_instant_token_80ms() {
        assert_eq!(
            INVITATION_BUTTON_FEEDBACK_MS, 80,
            "BL3147: Accept/Decline button feedback must use instant token (80 ms)"
        );
    }

    #[test]
    fn bl3147_parse_invitation_extracts_all_fields() {
        let inv = parse_invitation(SAMPLE_INVITATION, "me@example.com")
            .expect("BL3147: must parse valid invitation");
        assert_eq!(inv.uid, "invite-001@example.com");
        assert_eq!(inv.title, "Team Meeting");
        assert_eq!(inv.organizer, "boss@example.com");
        assert_eq!(inv.my_status, AttendeeStatus::NeedsAction);
        assert!(!inv.responded, "BL3147: NEEDS-ACTION must not be marked as responded");
        assert_eq!(
            inv.start,
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(14, 0, 0).unwrap()
        );
        assert_eq!(
            inv.end,
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap().and_hms_opt(15, 0, 0).unwrap()
        );
    }

    #[test]
    fn bl3147_parse_invitation_returns_none_for_non_matching_email() {
        let result = parse_invitation(SAMPLE_INVITATION, "other@example.com");
        assert!(result.is_none(), "BL3147: must return None when my email is not an ATTENDEE");
    }

    #[test]
    fn bl3147_parse_invitation_returns_none_for_invalid_ics() {
        assert!(parse_invitation("not an ics file", "me@example.com").is_none());
        assert!(parse_invitation("", "me@example.com").is_none());
    }

    #[test]
    fn bl3147_accept_generates_method_reply_with_accepted_partstat() {
        let inv = parse_invitation(SAMPLE_INVITATION, "me@example.com").unwrap();
        let result = accept_invitation(&inv, "me@example.com");

        assert_eq!(result.new_status, AttendeeStatus::Accepted);
        assert!(result.confirmed, "BL3147: accept must set confirmed=true");
        assert!(result.reply_ics.contains("METHOD:REPLY"), "BL3147: reply must contain METHOD:REPLY");
        assert!(
            result.reply_ics.contains("PARTSTAT=ACCEPTED"),
            "BL3147: reply must contain PARTSTAT=ACCEPTED"
        );
        assert!(
            result.reply_ics.contains("mailto:me@example.com"),
            "BL3147: reply must contain attendee email"
        );
        assert!(
            result.reply_ics.contains("mailto:boss@example.com"),
            "BL3147: reply must contain organizer email"
        );
        assert!(
            result.reply_ics.contains("UID:invite-001@example.com"),
            "BL3147: reply must reference original event UID"
        );
    }

    #[test]
    fn bl3147_decline_generates_method_reply_with_declined_partstat() {
        let inv = parse_invitation(SAMPLE_INVITATION, "me@example.com").unwrap();
        let result = decline_invitation(&inv, "me@example.com");

        assert_eq!(result.new_status, AttendeeStatus::Declined);
        assert!(!result.confirmed, "BL3147: decline must set confirmed=false");
        assert!(result.reply_ics.contains("METHOD:REPLY"));
        assert!(
            result.reply_ics.contains("PARTSTAT=DECLINED"),
            "BL3147: reply must contain PARTSTAT=DECLINED"
        );
    }

    #[test]
    fn bl3147_attendee_status_roundtrips_through_partstat() {
        for status in [
            AttendeeStatus::NeedsAction,
            AttendeeStatus::Accepted,
            AttendeeStatus::Declined,
            AttendeeStatus::Tentative,
        ] {
            let partstat = status.to_partstat();
            let roundtripped = AttendeeStatus::from_partstat(partstat);
            assert_eq!(
                status, roundtripped,
                "BL3147: {:?} must roundtrip through PARTSTAT '{}'",
                status, partstat
            );
        }
    }

    #[test]
    fn bl3147_parse_tentative_status() {
        let ics = SAMPLE_INVITATION.replace("NEEDS-ACTION", "TENTATIVE");
        let inv = parse_invitation(&ics, "me@example.com").unwrap();
        assert_eq!(inv.my_status, AttendeeStatus::Tentative);
        assert!(inv.responded, "BL3147: TENTATIVE must be marked as responded");
    }

    #[test]
    fn bl3147_parse_already_accepted_status() {
        let ics = SAMPLE_INVITATION.replace("NEEDS-ACTION", "ACCEPTED");
        let inv = parse_invitation(&ics, "me@example.com").unwrap();
        assert_eq!(inv.my_status, AttendeeStatus::Accepted);
        assert!(inv.responded);
    }

    #[test]
    fn bl3147_reply_ics_is_valid_vcalendar() {
        let inv = parse_invitation(SAMPLE_INVITATION, "me@example.com").unwrap();
        let reply = generate_reply(&inv, AttendeeStatus::Accepted, "me@example.com");

        assert!(reply.starts_with("BEGIN:VCALENDAR"), "BL3147: reply must start with BEGIN:VCALENDAR");
        assert!(reply.contains("END:VCALENDAR"), "BL3147: reply must end with END:VCALENDAR");
        assert!(reply.contains("BEGIN:VEVENT"), "BL3147: reply must contain BEGIN:VEVENT");
        assert!(reply.contains("END:VEVENT"), "BL3147: reply must contain END:VEVENT");
        assert!(reply.contains("VERSION:2.0"), "BL3147: reply must specify iCal version 2.0");
    }

    #[test]
    fn bl3147_event_moves_from_tentative_to_confirmed_on_accept() {
        // Simulate receiving an invitation, then accepting it.
        let inv = parse_invitation(SAMPLE_INVITATION, "me@example.com").unwrap();
        assert_eq!(inv.my_status, AttendeeStatus::NeedsAction);

        let result = accept_invitation(&inv, "me@example.com");
        assert_eq!(result.new_status, AttendeeStatus::Accepted);
        assert!(
            result.confirmed,
            "BL3147: accepting must move event from tentative to confirmed"
        );
    }
}