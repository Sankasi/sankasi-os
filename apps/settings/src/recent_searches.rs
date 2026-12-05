//! BL3293: recent search history — last 5 unique queries per user, stored in dconf under
//! `org.sankasi.settings.search-history`, persisted across sessions. Shown as a clickable list
//! below the search field when focused and empty; cleared via "Clear history" link.

/// Maximum number of recent searches to remember.
pub const MAX_RECENT: usize = 5;

/// The dconf/gsettings schema path for search history.
#[allow(dead_code)]
const SCHEMA: &str = "org.sankasi.settings";
#[allow(dead_code)]
const KEY: &str = "search-history";

/// Load recent searches from dconf. Returns an empty vec on any failure (first run, missing schema).
pub fn load() -> Vec<String> {
    #[cfg(test)]
    {
        return TEST_HISTORY.with(|h| h.borrow().clone());
    }
    #[cfg(not(test))]
    {
        let output = match std::process::Command::new("gsettings")
            .args(["get", SCHEMA, KEY])
            .output()
        {
            Ok(o) if o.status.success() => o,
            _ => return Vec::new(),
        };
        let raw = String::from_utf8_lossy(&output.stdout);
        parse_gsettings_string_array(&raw)
    }
}

/// Save recent searches to dconf. Silently ignores failures (read-only filesystem, missing schema).
pub fn save(history: &[String]) {
    #[cfg(test)]
    {
        TEST_HISTORY.with(|h| *h.borrow_mut() = history.to_vec());
        return;
    }
    #[cfg(not(test))]
    {
        let array = format_gsettings_string_array(history);
        let _ = std::process::Command::new("gsettings")
            .args(["set", SCHEMA, KEY, &array])
            .status();
    }
}

/// Record a query: deduplicate, move to front, cap at MAX_RECENT, persist.
pub fn record(query: &str) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut history = load();
    history.retain(|q| q != trimmed);
    history.insert(0, trimmed.to_string());
    history.truncate(MAX_RECENT);
    save(&history);
}

/// Clear all recent searches.
pub fn clear() {
    save(&[]);
}

// ---- gsettings string array parsing/formatting -----------------------------------------------

/// Parse a gsettings string array like `['foo', 'bar']` into a Vec<String>.
fn parse_gsettings_string_array(raw: &str) -> Vec<String> {
    let s = raw.trim();
    if s == "@as []" || s == "[]" {
        return Vec::new();
    }
    // Strip outer brackets
    let inner = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(s);
    let mut result = Vec::new();
    let mut chars = inner.chars().peekable();
    loop {
        // Skip whitespace and commas
        while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ',') {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        // Expect opening quote
        if chars.peek() != Some(&'\'') {
            break;
        }
        chars.next(); // consume opening '
        let mut val = String::new();
        loop {
            match chars.next() {
                Some('\\') => {
                    // Escaped character
                    if let Some(c) = chars.next() {
                        val.push(c);
                    }
                }
                Some('\'') => break,
                Some(c) => val.push(c),
                None => break,
            }
        }
        result.push(val);
    }
    result
}

/// Format a Vec<String> as a gsettings string array: `['foo', 'bar']`.
fn format_gsettings_string_array(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let escaped: Vec<String> = items
        .iter()
        .map(|s| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", escaped.join(", "))
}

// ---- test infrastructure ---------------------------------------------------------------------

#[cfg(test)]
thread_local! {
    static TEST_HISTORY: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
}

#[cfg(test)]
pub fn reset_test_history() {
    TEST_HISTORY.with(|h| h.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3293_record_caps_at_5_unique_queries() {
        reset_test_history();
        for term in ["wifi", "bluetooth", "display", "sound", "power", "keyboard"] {
            record(term);
        }
        let h = load();
        assert_eq!(h.len(), MAX_RECENT, "must cap at {MAX_RECENT}, got {}", h.len());
        // Most recent first: keyboard was added last, wifi was evicted
        assert_eq!(h[0], "keyboard");
        assert!(!h.contains(&"wifi".to_string()), "oldest query must be evicted");
    }

    #[test]
    fn bl3293_record_deduplicates_and_moves_to_front() {
        reset_test_history();
        record("wifi");
        record("bluetooth");
        record("wifi"); // duplicate: should move to front
        let h = load();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], "wifi", "duplicate must move to front");
        assert_eq!(h[1], "bluetooth");
    }

    #[test]
    fn bl3293_clear_empties_history() {
        reset_test_history();
        record("wifi");
        record("sound");
        assert_eq!(load().len(), 2);
        clear();
        assert!(load().is_empty(), "clear must empty history");
    }

    #[test]
    fn bl3293_empty_query_is_not_recorded() {
        reset_test_history();
        record("");
        record("   ");
        assert!(load().is_empty(), "empty/whitespace queries must not be recorded");
    }

    #[test]
    fn bl3293_gsettings_array_roundtrip() {
        let items = vec!["wifi".to_string(), "it's".to_string(), "back\\slash".to_string()];
        let formatted = format_gsettings_string_array(&items);
        let parsed = parse_gsettings_string_array(&formatted);
        assert_eq!(parsed, items, "roundtrip must preserve values with quotes and backslashes");
    }

    #[test]
    fn bl3293_parse_empty_array_variants() {
        assert!(parse_gsettings_string_array("@as []").is_empty());
        assert!(parse_gsettings_string_array("[]").is_empty());
        assert!(parse_gsettings_string_array("").is_empty());
    }
}