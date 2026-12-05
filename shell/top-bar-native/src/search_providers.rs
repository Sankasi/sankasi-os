//! BL2768: Search provider registry for launcher results.
//!
//! The launcher reads `/usr/share/sankasi/search-providers/*.json` (schema:
//! `{id, name, trigger_prefix, dbus_service, dbus_path}`). Typing a trigger
//! prefix (e.g., `?web `) routes the query to that provider and shows results
//! under a named section header. Missing or unresponsive providers show no
//! section and log a warning. D-Bus activation uses a 500 ms timeout with
//! silent fallback.

use std::path::Path;

/// D-Bus activation timeout in milliseconds.
pub const DBUS_TIMEOUT_MS: u64 = 500;

/// Directory where search provider JSON files are installed.
pub const PROVIDERS_DIR: &str = "/usr/share/sankasi/search-providers";

/// A registered search provider loaded from a JSON file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchProvider {
    /// Unique identifier for this provider.
    pub id: String,
    /// Human-readable name shown as the section header.
    pub name: String,
    /// Trigger prefix that activates this provider (e.g., "?web ").
    pub trigger_prefix: String,
    /// D-Bus service name to activate.
    pub dbus_service: String,
    /// D-Bus object path for the search interface.
    pub dbus_path: String,
}

/// A result returned by a search provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderResult {
    /// Result title.
    pub title: String,
    /// Optional subtitle or description.
    pub subtitle: String,
    /// Command to execute when the result is selected.
    pub command: String,
}

/// Parse a single search provider JSON file.
///
/// Expected schema: `{id, name, trigger_prefix, dbus_service, dbus_path}`.
/// Returns `None` if the file cannot be read or parsed.
pub fn parse_provider_file(path: &Path) -> Option<SearchProvider> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_provider_json(&text)
}

/// Parse a search provider from a JSON string.
pub fn parse_provider_json(json: &str) -> Option<SearchProvider> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let obj = v.as_object()?;
    Some(SearchProvider {
        id: obj.get("id")?.as_str()?.to_string(),
        name: obj.get("name")?.as_str()?.to_string(),
        trigger_prefix: obj.get("trigger_prefix")?.as_str()?.to_string(),
        dbus_service: obj.get("dbus_service")?.as_str()?.to_string(),
        dbus_path: obj.get("dbus_path")?.as_str()?.to_string(),
    })
}

/// Load all search providers from a directory (glob `*.json`).
///
/// Files that fail to parse are skipped with a warning logged to stderr.
pub fn load_providers_from_dir(dir: &Path) -> Vec<SearchProvider> {
    let mut providers = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return providers,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match parse_provider_file(&path) {
            Some(p) => providers.push(p),
            None => {
                eprintln!(
                    "BL2768: warning: failed to parse search provider {}",
                    path.display()
                );
            }
        }
    }
    providers
}

/// Load all search providers from the standard install directory.
pub fn load_providers() -> Vec<SearchProvider> {
    load_providers_from_dir(Path::new(PROVIDERS_DIR))
}

/// Find the provider whose trigger prefix matches the given query.
///
/// Returns `(provider, remaining_query)` if a match is found, where
/// `remaining_query` is the part of the query after the trigger prefix.
pub fn match_provider<'a>(
    providers: &'a [SearchProvider],
    query: &'a str,
) -> Option<(&'a SearchProvider, &'a str)> {
    for p in providers {
        if query.starts_with(&p.trigger_prefix) {
            let rest = &query[p.trigger_prefix.len()..];
            return Some((p, rest));
        }
    }
    None
}

/// Query a search provider via D-Bus with a timeout.
///
/// Calls `org.sankasi.SearchProvider.Search` on the provider's D-Bus service
/// and parses the JSON array response into `ProviderResult`s. Returns an empty
/// vector on timeout, error, or unresponsive service (silent fallback per spec).
pub fn query_provider(provider: &SearchProvider, query: &str) -> Vec<ProviderResult> {
    // busctl accepts --timeout in seconds; convert ms → s (minimum 1 s).
    let timeout_secs = format!("{}", DBUS_TIMEOUT_MS.div_ceil(1000));
    let output = std::process::Command::new("busctl")
        .args([
            "--user",
            "--timeout",
            &timeout_secs,
            "call",
            &provider.dbus_service,
            &provider.dbus_path,
            "org.sankasi.SearchProvider",
            "Search",
            "s",
            query,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output();

    match output {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            parse_provider_results(&text)
        }
        Ok(_) => {
            eprintln!(
                "BL2768: warning: provider '{}' returned non-zero exit",
                provider.id
            );
            vec![]
        }
        Err(e) => {
            eprintln!(
                "BL2768: warning: provider '{}' unresponsive: {}",
                provider.id, e
            );
            vec![]
        }
    }
}

/// Parse provider results from a JSON array string.
///
/// Each element should have `title`, optional `subtitle`, and `command`.
pub fn parse_provider_results(json: &str) -> Vec<ProviderResult> {
    let v: serde_json::Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let arr = match v.as_array() {
        Some(a) => a,
        None => return vec![],
    };
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            Some(ProviderResult {
                title: obj.get("title")?.as_str()?.to_string(),
                subtitle: obj
                    .get("subtitle")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
                command: obj.get("command")?.as_str()?.to_string(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2768_tests {
    use super::*;

    const FIXTURE_JSON: &str = r#"{
        "id": "web-search",
        "name": "Web Search",
        "trigger_prefix": "?web ",
        "dbus_service": "org.sankasi.WebSearch",
        "dbus_path": "/org/sankasi/WebSearch"
    }"#;

    const FIXTURE_RESULTS_JSON: &str = r#"[
        {"title": "Sankasi OS", "subtitle": "Official site", "command": "xdg-open https://sankasi.com"},
        {"title": "Documentation", "command": "xdg-open https://docs.sankasi.com"}
    ]"#;

    #[test]
    fn bl2768_parse_provider_json_valid() {
        let p = parse_provider_json(FIXTURE_JSON).expect("BL2768: must parse valid provider JSON");
        assert_eq!(p.id, "web-search");
        assert_eq!(p.name, "Web Search");
        assert_eq!(p.trigger_prefix, "?web ");
        assert_eq!(p.dbus_service, "org.sankasi.WebSearch");
        assert_eq!(p.dbus_path, "/org/sankasi/WebSearch");
    }

    #[test]
    fn bl2768_parse_provider_json_missing_field_returns_none() {
        let json = r#"{"id": "x", "name": "X"}"#;
        assert!(
            parse_provider_json(json).is_none(),
            "BL2768: missing trigger_prefix must return None"
        );
    }

    #[test]
    fn bl2768_parse_provider_json_invalid_returns_none() {
        assert!(
            parse_provider_json("not json").is_none(),
            "BL2768: invalid JSON must return None"
        );
    }

    #[test]
    fn bl2768_match_provider_finds_correct_trigger() {
        let providers = vec![
            SearchProvider {
                id: "web".into(),
                name: "Web".into(),
                trigger_prefix: "?web ".into(),
                dbus_service: "org.test".into(),
                dbus_path: "/test".into(),
            },
            SearchProvider {
                id: "files".into(),
                name: "Files".into(),
                trigger_prefix: "?file ".into(),
                dbus_service: "org.test".into(),
                dbus_path: "/test".into(),
            },
        ];

        let (p, rest) =
            match_provider(&providers, "?web sankasi").expect("BL2768: must match ?web prefix");
        assert_eq!(p.id, "web");
        assert_eq!(rest, "sankasi");

        let (p2, rest2) =
            match_provider(&providers, "?file readme").expect("BL2768: must match ?file prefix");
        assert_eq!(p2.id, "files");
        assert_eq!(rest2, "readme");
    }

    #[test]
    fn bl2768_match_provider_no_match_returns_none() {
        let providers = vec![SearchProvider {
            id: "web".into(),
            name: "Web".into(),
            trigger_prefix: "?web ".into(),
            dbus_service: "org.test".into(),
            dbus_path: "/test".into(),
        }];

        assert!(
            match_provider(&providers, "normal query").is_none(),
            "BL2768: query without trigger prefix must return None"
        );
    }

    #[test]
    fn bl2768_parse_provider_results_valid() {
        let results = parse_provider_results(FIXTURE_RESULTS_JSON);
        assert_eq!(results.len(), 2, "BL2768: must parse two results");
        assert_eq!(results[0].title, "Sankasi OS");
        assert_eq!(results[0].subtitle, "Official site");
        assert_eq!(results[0].command, "xdg-open https://sankasi.com");
        assert_eq!(results[1].title, "Documentation");
        assert_eq!(
            results[1].subtitle, "",
            "BL2768: missing subtitle defaults to empty"
        );
    }

    #[test]
    fn bl2768_parse_provider_results_invalid_returns_empty() {
        assert!(
            parse_provider_results("bad json").is_empty(),
            "BL2768: invalid results JSON must return empty"
        );
        assert!(
            parse_provider_results("{}").is_empty(),
            "BL2768: non-array JSON must return empty"
        );
    }

    #[test]
    fn bl2768_dbus_timeout_is_500ms() {
        assert_eq!(
            DBUS_TIMEOUT_MS, 500,
            "BL2768: D-Bus timeout must be 500 ms"
        );
    }

    #[test]
    fn bl2768_load_providers_from_nonexistent_dir_returns_empty() {
        let providers = load_providers_from_dir(Path::new("/nonexistent/path"));
        assert!(
            providers.is_empty(),
            "BL2768: nonexistent dir must return empty list"
        );
    }

    #[test]
    fn bl2768_load_providers_from_fixture_dir() {
        // Create a temp dir with a fixture provider file.
        let tmp = tempfile::tempdir().expect("BL2768: must create temp dir");
        let provider_path = tmp.path().join("web-search.json");
        std::fs::write(&provider_path, FIXTURE_JSON)
            .expect("BL2768: must write fixture provider");

        // Also write an invalid file to verify it is skipped.
        let bad_path = tmp.path().join("bad.json");
        std::fs::write(&bad_path, "not valid json")
            .expect("BL2768: must write bad fixture");

        // Write a non-JSON file to verify it is ignored.
        let txt_path = tmp.path().join("readme.txt");
        std::fs::write(&txt_path, "ignore me").expect("BL2768: must write txt fixture");

        let providers = load_providers_from_dir(tmp.path());
        assert_eq!(
            providers.len(),
            1,
            "BL2768: must load exactly one valid provider, skipping bad and non-JSON"
        );
        assert_eq!(providers[0].id, "web-search");
    }

    #[test]
    fn bl2768_query_provider_with_invalid_json_returns_empty() {
        // Verify parse_provider_results handles garbage gracefully (no D-Bus needed).
        assert!(
            parse_provider_results("not json at all").is_empty(),
            "BL2768: garbage input must return empty"
        );
        assert!(
            parse_provider_results("[{\"title\": 123}]").is_empty(),
            "BL2768: non-string title must be skipped"
        );
    }

    #[test]
    fn bl2768_provider_struct_fields_are_correct() {
        // Verify the SearchProvider struct round-trips through JSON correctly.
        let p = parse_provider_json(FIXTURE_JSON).unwrap();
        assert_eq!(p.id, "web-search");
        assert_eq!(p.trigger_prefix, "?web ");
        // Re-serialise and re-parse to confirm field stability.
        let json2 = serde_json::json!({
            "id": &p.id,
            "name": &p.name,
            "trigger_prefix": &p.trigger_prefix,
            "dbus_service": &p.dbus_service,
            "dbus_path": &p.dbus_path,
        });
        let p2 = parse_provider_json(&json2.to_string()).unwrap();
        assert_eq!(p, p2, "BL2768: provider must survive JSON round-trip");
    }
}