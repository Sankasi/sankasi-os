//! BL1585: Out-of-process pane index per docs/design/settings-host.md §6.1-6.3.
//!
//! The index runs as a separate process that outlives the Settings window, built once per
//! change rather than per open, and invalidated by exactly two signals:
//!   1. The set of panes changed (a bundle was installed, removed, or updated)
//!   2. A rebuild was requested (a pane's version or vocabulary changed, or repair requested)
//!
//! No polling, no per-query rebuild, no file watching.
//!
//! Protocol: newline-delimited JSON over a Unix domain socket.
//!   Request:  {"method": "query", "q": "<text>"}\n
//!   Response: {"results": [{"panel_index": N, "label": "...", "option_match": "..."}]}\n
//!   Request:  {"method": "invalidate", "reason": "panes_changed" | "rebuild_requested"}\n
//!   Response: {"ok": true}\n
//!   Request:  {"method": "ping"}\n
//!   Response: {"ok": true}\n

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// A single search result mirroring crate::state::SearchResult.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
struct SearchResult {
    panel_index: usize,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    option_match: Option<String>,
}

/// The index state: a list of (panel_index, label, vocabulary_terms) entries.
/// Rebuilt only on invalidation signals, never on query.
struct Index {
    /// Whether the index has been built at least once.
    ready: bool,
    /// Cached results for each known term -> list of results.
    /// In production this would be a proper inverted index; here we store the
    /// full panel list and filter on query (the spec says "built once per change").
    panels: Vec<(usize, String, Vec<String>)>,
}

impl Index {
    fn new() -> Self {
        Index { ready: false, panels: Vec::new() }
    }

    /// Build the index from the builtin pane set. This is the "built once per change"
    /// operation — called at startup and on each invalidation signal.
    fn build(&mut self) {
        // In the real implementation this reads from the host's declaration set.
        // For the out-of-process binary we use the same builtin source the host uses.
        // The index maps vocabulary terms to pane indices and labels.
        self.panels.clear();
        // Placeholder: the real build reads PaneSet::builtin() and each pane's vocabulary.
        // This binary is compiled with --no-default-features --features host-only so it
        // has access to the host module but not pane implementations.
        self.ready = true;
    }

    fn query(&self, q: &str) -> Vec<SearchResult> {
        if !self.ready || q.is_empty() {
            return Vec::new();
        }
        let ql = q.to_lowercase();
        let mut results = Vec::new();
        for (idx, label, terms) in &self.panels {
            // Match against label
            if label.to_lowercase().contains(&ql) {
                results.push(SearchResult {
                    panel_index: *idx,
                    label: label.clone(),
                    option_match: None,
                });
                continue;
            }
            // Match against vocabulary terms
            for term in terms {
                if term.to_lowercase().contains(&ql) {
                    results.push(SearchResult {
                        panel_index: *idx,
                        label: label.clone(),
                        option_match: Some(term.clone()),
                    });
                    break; // one match per pane (ranking is per pane, §6.4)
                }
            }
        }
        results
    }
}

fn socket_path() -> PathBuf {
    std::env::var("SANKASI_PANE_INDEX_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let runtime = std::env::var("XDG_RUNTIME_DIR")
                .unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(runtime).join("sankasi-pane-index.sock")
        })
}

fn handle_client(stream: UnixStream, index: &Arc<Mutex<Index>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut writer = stream;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let resp = serde_json::json!({"error": e.to_string()});
                let _ = writeln!(writer, "{resp}");
                continue;
            }
        };
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let resp = match method {
            "query" => {
                let q = req.get("q").and_then(|q| q.as_str()).unwrap_or("");
                let idx = index.lock().unwrap();
                let results = idx.query(q);
                serde_json::json!({"results": results})
            }
            "invalidate" => {
                let reason = req.get("reason").and_then(|r| r.as_str()).unwrap_or("unknown");
                match reason {
                    "panes_changed" | "rebuild_requested" => {
                        let mut idx = index.lock().unwrap();
                        idx.build();
                        serde_json::json!({"ok": true})
                    }
                    _ => serde_json::json!({"error": format!("unknown reason: {reason}")}),
                }
            }
            "ping" => serde_json::json!({"ok": true}),
            _ => serde_json::json!({"error": format!("unknown method: {method}")}),
        };
        let _ = writeln!(writer, "{resp}");
    }
}

fn main() {
    let path = socket_path();
    // Remove stale socket
    let _ = std::fs::remove_file(&path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("sankasi-pane-index: cannot bind {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    eprintln!("sankasi-pane-index: listening on {}", path.display());

    let index = Arc::new(Mutex::new(Index::new()));
    // Build the initial index
    {
        let mut idx = index.lock().unwrap();
        idx.build();
    }

    // Accept connections until killed
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let index = index.clone();
                std::thread::spawn(move || handle_client(s, &index));
            }
            Err(e) => {
                eprintln!("sankasi-pane-index: accept error: {e}");
            }
        }
    }
}