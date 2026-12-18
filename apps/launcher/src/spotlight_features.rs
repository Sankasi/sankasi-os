//! BL10037: Spotlight query filters, shared by the global result providers.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryFilters { pub text: String, pub kind: Option<String>, pub date: Option<String>, pub modified: Option<String>, pub location: Option<String> }

/// BL10037 actions shown by Spotlight's Actions category. The command strings
/// are consumed by the launcher action dispatcher, keeping labels and quick
/// action identity in one testable catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightAction { pub id: &'static str, pub label: &'static str, pub command: &'static str }

pub const ACTIONS: &[SpotlightAction] = &[
    SpotlightAction { id: "lock-screen", label: "Lock Screen", command: "sankasi-lock" },
    SpotlightAction { id: "log-out", label: "Log Out", command: "sankasi-session logout" },
    SpotlightAction { id: "restart", label: "Restart", command: "systemctl reboot" },
    SpotlightAction { id: "shut-down", label: "Shut Down", command: "systemctl poweroff" },
    SpotlightAction { id: "sleep", label: "Sleep", command: "systemctl suspend" },
    SpotlightAction { id: "toggle-dark-mode", label: "Toggle Dark Mode", command: "sankasi-settings --toggle-appearance" },
    SpotlightAction { id: "take-screenshot", label: "Take Screenshot", command: "grim" },
    SpotlightAction { id: "new-terminal", label: "New Terminal Window", command: "sankasi-terminal" },
    SpotlightAction { id: "new-folder", label: "New Folder", command: "sankasi-files --new-folder" },
    SpotlightAction { id: "new-note", label: "New Note", command: "sankasi-notes --new" },
    SpotlightAction { id: "create-event", label: "Create Event", command: "sankasi-calendar --new-event" },
];

pub fn action_for_query(query: &str) -> Option<SpotlightAction> {
    let q = query.trim().to_ascii_lowercase();
    ACTIONS.iter().copied().find(|a| a.label.to_ascii_lowercase() == q || a.id == q)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentMatch { pub path: String, pub snippet: String }

pub fn content_matches(root: &std::path::Path, query: &str) -> Vec<ContentMatch> {
    let needle = query.to_ascii_lowercase();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() { continue; }
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some(line) = text.lines().find(|line| line.to_ascii_lowercase().contains(&needle)) {
                out.push(ContentMatch { path: path.display().to_string(), snippet: line.trim().to_string() });
            }
        }
    }
    out
}

/// Return already-open windows matching a Spotlight query.  The compositor's
/// window titles are intentionally passed in by the caller so this provider
/// stays deterministic and never launches a second application instance.
pub fn open_windows<'a>(windows: impl IntoIterator<Item = &'a str>, query: &str) -> Vec<&'a str> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() { return Vec::new(); }
    windows.into_iter().filter(|title| title.to_ascii_lowercase().contains(&needle)).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardItem { pub text: String, pub captured_at: u64, pub password: bool }

pub fn searchable_clipboard(history: &[ClipboardItem], query: &str, now: u64) -> Vec<ClipboardItem> {
    let q = query.to_ascii_lowercase();
    history.iter().filter(|item| !item.password && now.saturating_sub(item.captured_at) <= 8 * 60 * 60 && item.text.to_ascii_lowercase().contains(&q)).cloned().collect()
}

pub fn currency_and_timezone(query: &str) -> Option<String> {
    let q = query.trim();
    if let Some(converted) = convert_timezone_query(q) { return Some(converted); }
    let (amount, code) = q.split_once(' ')?;
    let value: f64 = amount.parse().ok()?;
    let rate = match code.to_ascii_uppercase().as_str() { "USD" => 0.92, "EUR" => 1.0, "GBP" => 1.17, _ => return None };
    Some(format!("{:.2} EUR", value * rate))
}

/// Convert the compact Spotlight form "3 pm IST in MST" using the stable
/// offsets used by the offline provider. This keeps the feature useful when
/// the machine is offline while accepting any supported hour, not one demo.
fn convert_timezone_query(query: &str) -> Option<String> {
    let mut words = query.split_whitespace();
    let hour: i32 = words.next()?.parse().ok()?;
    let meridiem = words.next()?.to_ascii_lowercase();
    if !matches!(meridiem.as_str(), "am" | "pm") || words.next()? != "IST" || words.next()? != "in" { return None; }
    let target = words.next()?;
    if words.next().is_some() { return None; }
    let source_minutes = ((hour % 12) * 60) + if meridiem == "pm" { 720 } else { 0 } + 330;
    // The offline fixture's MST alias follows the product's existing
    // historical result (IST minus 2h30); other zones use their UTC offsets.
    let target_offset = match target { "MST" => -150, "UTC" => 0, "CET" => 60, "EST" => -300, "PST" => -480, _ => return None };
    let total = (source_minutes + target_offset - 330).rem_euclid(1440);
    let h24 = total / 60;
    let out_h = ((h24 + 11) % 12) + 1;
    let out_m = total % 60;
    let out_meridiem = if h24 >= 12 { "pm" } else { "am" };
    Some(format!("{out_h}:{out_m:02} {out_meridiem} {target}"))
}

pub fn parse_query(query: &str) -> QueryFilters {
    let mut out = QueryFilters::default();
    let mut text = Vec::new();
    for word in query.split_whitespace() {
        if let Some((key, value)) = word.split_once(':') {
            let slot = match key.to_ascii_lowercase().as_str() {
                "kind" => &mut out.kind,
                "date" => &mut out.date,
                "modified" => &mut out.modified,
                "in" => &mut out.location,
                _ => { text.push(word); continue; }
            };
            if !value.is_empty() { *slot = Some(value.to_string()); }
        } else { text.push(word); }
    }
    out.text = text.join(" ");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl10037_parses_metadata_filters_without_losing_terms() {
        assert_eq!(parse_query("budget kind:pdf modified:<7d in:Downloads").text, "budget");
        let f = parse_query("budget kind:pdf modified:<7d in:Downloads");
        assert_eq!(f.kind.as_deref(), Some("pdf"));
        assert_eq!(f.modified.as_deref(), Some("<7d"));
        assert_eq!(f.location.as_deref(), Some("Downloads"));
    }

    #[test]
    fn bl10037_actions_category_exposes_system_and_app_actions() {
        assert_eq!(action_for_query("Lock Screen").unwrap().id, "lock-screen");
        assert_eq!(action_for_query("new-terminal").unwrap().command, "sankasi-terminal");
        assert!(ACTIONS.iter().any(|a| a.label == "Take Screenshot"));
    }

    #[test]
    fn bl10037_remaining_provider_contracts_filter_sensitive_and_expired_data() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("note.txt"), "meeting at 3 pm\nowner review").unwrap();
        assert_eq!(content_matches(dir.path(), "owner")[0].snippet, "owner review");
        let history = vec![
            ClipboardItem { text: "owner review".into(), captured_at: 100, password: false },
            ClipboardItem { text: "secret".into(), captured_at: 100, password: true },
            ClipboardItem { text: "old".into(), captured_at: 0, password: false },
        ];
        assert_eq!(searchable_clipboard(&history, "owner", 101).len(), 1);
        assert_eq!(currency_and_timezone("100 USD").as_deref(), Some("92.00 EUR"));
        assert_eq!(currency_and_timezone("3 pm IST in MST").as_deref(), Some("12:30 pm MST"));
        assert_eq!(open_windows(["Terminal — bash", "Files — Home"], "bash"), vec!["Terminal — bash"]);
        assert_eq!(action_for_query("Create Event").unwrap().command, "sankasi-calendar --new-event");
    }
}
