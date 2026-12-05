//! BL2296: reference local model planner backend.
//!
//! A backend executable that runs under the existing backend protocol (stdin JSON request, stdout
//! JSON `OperationPlan` reply) and delegates planning to a local model runtime over a Unix socket.
//! No network is used. The prompt asks only for the `OperationPlan` JSON schema.
//!
//! Configuration (environment variables):
//! - `SANKASI_ASSISTANT_MODEL_SOCKET`: path to the Unix socket of the local model runtime (required)
//! - `SANKASI_ASSISTANT_MODEL_TIMEOUT_MS`: read timeout in milliseconds (default 30000)
//!
//! Protocol:
//! 1. Read one JSON line from stdin (the backend protocol request).
//! 2. Build a prompt containing the request, location, selection and snippets, asking for an
//!    `OperationPlan` JSON response.
//! 3. Send the prompt to the model runtime over the Unix socket as a single JSON line:
//!    `{"prompt": "...", "max_tokens": 4096}`
//! 4. Read one JSON line response: `{"response": "..."}`
//! 5. Extract the JSON object from the response (the model may wrap it in markdown fences).
//! 6. Write the extracted `OperationPlan` JSON to stdout.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    // 1. Read the backend protocol request from stdin.
    let mut stdin_buf = String::new();
    std::io::stdin()
        .read_to_string(&mut stdin_buf)
        .map_err(|e| format!("failed to read stdin: {e}"))?;
    let request: serde_json::Value =
        serde_json::from_str(&stdin_buf).map_err(|e| format!("invalid request JSON: {e}"))?;

    let user_request = request["request"].as_str().unwrap_or("");
    let location = request["location"].as_str().unwrap_or("");
    let selection: Vec<&str> = request["selection"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let snippets: Vec<(String, String)> = request["snippets"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let path = s["path"].as_str()?;
                    let text = s["text"].as_str()?;
                    Some((path.to_string(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();

    // 2. Build the prompt asking for an OperationPlan JSON.
    let prompt = build_prompt(user_request, location, &selection, &snippets);

    // 3. Connect to the model runtime over Unix socket.
    let socket_path = std::env::var("SANKASI_ASSISTANT_MODEL_SOCKET")
        .map_err(|_| "SANKASI_ASSISTANT_MODEL_SOCKET not set".to_string())?;
    let timeout_ms: u64 = std::env::var("SANKASI_ASSISTANT_MODEL_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30_000);

    let mut stream = UnixStream::connect(&socket_path)
        .map_err(|e| format!("cannot connect to model socket {socket_path}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_millis(timeout_ms)))
        .map_err(|e| format!("failed to set read timeout: {e}"))?;
    stream
        .set_write_timeout(Some(Duration::from_millis(timeout_ms)))
        .map_err(|e| format!("failed to set write timeout: {e}"))?;

    // 4. Send the prompt as a JSON line.
    let req_line = serde_json::json!({"prompt": prompt, "max_tokens": 4096}).to_string();
    stream
        .write_all(req_line.as_bytes())
        .map_err(|e| format!("failed to send prompt to model: {e}"))?;
    stream
        .write_all(b"\n")
        .map_err(|e| format!("failed to send newline to model: {e}"))?;
    stream
        .flush()
        .map_err(|e| format!("failed to flush prompt to model: {e}"))?;

    // 5. Read the model's response (one JSON line).
    let mut reader = BufReader::new(stream);
    let mut response_line = String::new();
    reader
        .read_line(&mut response_line)
        .map_err(|e| format!("failed to read model response: {e}"))?;
    let response: serde_json::Value = serde_json::from_str(response_line.trim())
        .map_err(|e| format!("invalid model response JSON: {e}"))?;
    let model_text = response["response"]
        .as_str()
        .ok_or_else(|| "model response missing 'response' field".to_string())?;

    // 6. Extract the OperationPlan JSON from the model's text (may be wrapped in markdown fences).
    let plan_json = extract_json(model_text)?;

    // Validate it parses as an OperationPlan before writing to stdout.
    let _: serde_json::Value = serde_json::from_str(&plan_json)
        .map_err(|e| format!("model returned invalid OperationPlan JSON: {e}"))?;

    println!("{plan_json}");
    Ok(())
}

/// Build a prompt that asks the model for an `OperationPlan` JSON response.
fn build_prompt(
    request: &str,
    location: &str,
    selection: &[&str],
    snippets: &[(String, String)],
) -> String {
    let mut p = String::from(
        "You are a file management planner. Respond with ONLY a valid JSON object matching this schema:\n\
         {\"kind\": \"move\"|\"copy\"|\"delete\"|\"find\"|\"group\",\n\
         \"sources\": [\"/path/to/file\", ...],\n\
         \"target\": \"/path/to/folder\" or null,\n\
         \"overwrite\": \"replace\"|\"keep_both\"|\"skip\",\n\
         \"explanation\": \"why this plan\",\n\
         \"query\": {\"keyword\": \"...\", \"type_label\": \"...\", \"modified_days\": N, \"min_size\": N, \"max_size\": N} or null,\n\
         \"groups\": [{\"target\": \"/path\", \"sources\": [\"/path\", ...]}] or []}\n\n\
         Rules:\n\
         - kind \"delete\" must have no target.\n\
         - kind \"move\" or \"copy\" must have a target.\n\
         - kind \"find\" must have a query with at least keyword.\n\
         - kind \"group\" must have non-empty groups.\n\
         - sources must not be empty (except for find which uses query).\n\n",
    );
    p.push_str(&format!("User request: {request}\n"));
    p.push_str(&format!("Current folder: {location}\n"));
    if !selection.is_empty() {
        p.push_str(&format!("Selected files: {}\n", selection.join(", ")));
    }
    for (path, text) in snippets {
        p.push_str(&format!("\n--- File: {path} ---\n{text}\n"));
    }
    p.push_str("\nRespond with ONLY the JSON object, no explanation, no markdown fences.\n");
    p
}

/// Extract a JSON object from text that may contain markdown code fences or other wrapping.
fn extract_json(text: &str) -> Result<String, String> {
    let trimmed = text.trim();

    // Try direct parse first.
    if trimmed.starts_with('{') {
        if let Some(end) = find_matching_brace(trimmed) {
            return Ok(trimmed[..end].to_string());
        }
    }

    // Look for ```json ... ``` or ``` ... ``` blocks.
    if let Some(start) = trimmed.find("```") {
        let after_fence = &trimmed[start + 3..];
        // Skip optional language tag.
        let content_start = if after_fence.starts_with("json") {
            after_fence[4..].trim_start()
        } else {
            after_fence.trim_start()
        };
        if let Some(end_fence) = content_start.find("```") {
            let inner = content_start[..end_fence].trim();
            if inner.starts_with('{') {
                return Ok(inner.to_string());
            }
        }
    }

    // Find the first { and its matching }.
    if let Some(start) = trimmed.find('{') {
        let sub = &trimmed[start..];
        if let Some(end) = find_matching_brace(sub) {
            return Ok(sub[..end].to_string());
        }
    }

    Err(format!(
        "could not extract JSON object from model response: {}",
        &trimmed[..trimmed.len().min(200)]
    ))
}

/// Find the position after the matching closing brace for the opening brace at position 0.
fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (i, ch) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && in_string {
            escape = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2296_extract_json_from_plain_object() {
        let input = r#"{"kind":"move","sources":["/tmp/a.pdf"],"target":"/tmp/Archive","overwrite":"skip","explanation":"test"}"#;
        let result = extract_json(input).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed["kind"], "move");
        assert_eq!(parsed["explanation"], "test");
    }

    #[test]
    fn bl2296_extract_json_from_markdown_fenced_block() {
        let input = "Here is the plan:\n```json\n{\"kind\":\"copy\",\"sources\":[\"/tmp/b.txt\"],\"target\":\"/tmp/Backup\",\"overwrite\":\"keep_both\",\"explanation\":\"fenced\"}\n```\nDone.";
        let result = extract_json(input).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed["kind"], "copy");
        assert_eq!(parsed["explanation"], "fenced");
    }

    #[test]
    fn bl2296_extract_json_with_surrounding_text() {
        let input = "Sure! Here is your plan: {\"kind\":\"delete\",\"sources\":[\"/tmp/old.log\"],\"overwrite\":\"skip\",\"explanation\":\"cleanup\"} Let me know if you need anything else.";
        let result = extract_json(input).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed["kind"], "delete");
    }

    #[test]
    fn bl2296_extract_json_rejects_non_json() {
        let result = extract_json("This is just plain text with no JSON at all.");
        assert!(result.is_err(), "should fail on non-JSON text");
    }

    #[test]
    fn bl2296_build_prompt_contains_schema_and_request() {
        let prompt = build_prompt(
            "move report.pdf to Archive",
            "/home/user/Documents",
            &["/home/user/Documents/report.pdf"],
            &[("/home/user/Documents/report.pdf".into(), "Q3 revenue data".into())],
        );
        assert!(prompt.contains("OperationPlan") || prompt.contains("kind"), "prompt contains schema");
        assert!(prompt.contains("move report.pdf to Archive"), "prompt contains user request");
        assert!(prompt.contains("/home/user/Documents"), "prompt contains location");
        assert!(prompt.contains("report.pdf"), "prompt contains selected file");
        assert!(prompt.contains("Q3 revenue data"), "prompt contains snippet text");
    }

    #[test]
    fn bl2296_find_matching_brace_handles_nested_objects() {
        let input = r#"{"kind":"group","sources":["/tmp/a","/tmp/b"],"groups":[{"target":"/tmp/Images","sources":["/tmp/a.png"]},{"target":"/tmp/Docs","sources":["/tmp/b.pdf"]}],"overwrite":"skip","explanation":"nested"}"#;
        let end = find_matching_brace(input).unwrap();
        assert_eq!(end, input.len(), "matching brace is at the end");
        let parsed: serde_json::Value = serde_json::from_str(&input[..end]).unwrap();
        assert_eq!(parsed["kind"], "group");
        assert_eq!(parsed["groups"].as_array().unwrap().len(), 2);
    }
}