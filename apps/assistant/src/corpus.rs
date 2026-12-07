//! BL1991: the planner regression corpus. A golden file lists requests with the plan JSON each should produce (or the named
//! error it should fail with); [`run`] replays them against the rule planner and any registered fixture backend and fails with
//! the request text and a line diff of the plan JSON when something drifts.

use crate::{Backend, BackendInput};
use std::path::PathBuf;

#[derive(Debug)]
pub struct Drift {
    pub request: String,
    pub diff: String,
}

impl std::fmt::Display for Drift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "request: {}\n{}", self.request, self.diff)
    }
}

fn line_diff(expected: &str, actual: &str) -> String {
    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    let mut out = String::new();
    for i in 0..e.len().max(a.len()) {
        match (e.get(i), a.get(i)) {
            (Some(x), Some(y)) if x == y => {}
            (x, y) => {
                if let Some(x) = x { out.push_str(&format!("line {}: - {x}\n", i + 1)); }
                if let Some(y) = y { out.push_str(&format!("line {}: + {y}\n", i + 1)); }
            }
        }
    }
    out
}

/// Replay `corpus` (a JSON array). `backends` maps the names an entry's `backend` field may use to a backend; entries without
/// the field use "rule". Returns how many entries passed, or the first drift.
pub fn run(corpus: &str, backends: &[(&str, &dyn Backend)]) -> Result<usize, Drift> {
    let entries: Vec<serde_json::Value> = serde_json::from_str(corpus).map_err(|e| Drift { request: "(the corpus)".into(), diff: format!("not valid JSON: {e}") })?;
    for e in &entries {
        let request = e["request"].as_str().unwrap_or("").to_string();
        let name = e["backend"].as_str().unwrap_or("rule");
        let Some((_, backend)) = backends.iter().find(|(n, _)| *n == name) else {
            return Err(Drift { request, diff: format!("no backend registered as {name}") });
        };
        let paths = |k: &str| e[k].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect::<Vec<_>>()).unwrap_or_default();
        let input = BackendInput { request: request.clone(), location: PathBuf::from(e["location"].as_str().unwrap_or("/")), selection: paths("selection"), snippets: vec![] };
        let result = backend.propose(&input);
        match (&e["expect"], &e["expect_error"], result) {
            (plan, _, Ok(text)) if !plan.is_null() => {
                let actual: serde_json::Value = serde_json::from_str(&text).map_err(|x| Drift { request: request.clone(), diff: format!("the reply is not JSON: {x}") })?;
                // BL4658: compare parsed Values, not pretty-printed strings —
                // with serde_json's preserve_order feature (enabled by other
                // workspace crates) the corpus file's key order (alphabetical)
                // differs from the struct's field order even when the plans
                // are identical; Value equality is key-order-insensitive.
                if plan != &actual {
                    let (want, got) = (serde_json::to_string_pretty(plan).unwrap(), serde_json::to_string_pretty(&actual).unwrap());
                    return Err(Drift { request, diff: line_diff(&want, &got) });
                }
            }
            (_, err, Err(be)) if err.is_string() => {
                if err.as_str() != Some(be.name.as_str()) {
                    return Err(Drift { request, diff: format!("- error {}\n+ error {}", err.as_str().unwrap_or(""), be.name) });
                }
            }
            (plan, err, other) => {
                let want = if !plan.is_null() { "a plan".to_string() } else { format!("error {}", err.as_str().unwrap_or("?")) };
                let got = match other { Ok(t) => format!("a plan: {t}"), Err(be) => format!("error {}", be.name) };
                return Err(Drift { request, diff: format!("- {want}\n+ {got}") });
            }
        }
    }
    Ok(entries.len())
}
