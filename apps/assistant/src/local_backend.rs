//! BL2296: A local planner backend that talks to a model runtime over a Unix socket.
//! The runtime (for example llama.cpp server) listens on a socket path from configuration,
//! receives the request as JSON on stdin and replies with an OperationPlan JSON on stdout.
//! No network is used; the prompt asks for the OperationPlan schema only.

use crate::{Backend, BackendError, BackendInput};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// A backend that delegates planning to a local model runtime over a Unix socket.
pub struct LocalBackend {
    /// Path to the Unix socket the model runtime listens on.
    pub socket_path: PathBuf,
    /// Timeout for connecting and reading the reply.
    pub timeout: Duration,
}

impl LocalBackend {
    pub fn new(socket_path: PathBuf) -> Self {
        Self { socket_path, timeout: Duration::from_secs(30) }
    }

    /// Build the prompt sent to the model runtime: the request plus context,
    /// asking for an OperationPlan JSON reply only.
    pub fn build_prompt(input: &BackendInput) -> String {
        let snippets: Vec<serde_json::Value> = input
            .snippets
            .iter()
            .map(|s| serde_json::json!({"path": s.path, "text": s.text}))
            .collect();
        let ctx = serde_json::json!({
            "request": input.request,
            "location": input.location,
            "selection": input.selection,
            "snippets": snippets,
        });
        format!(
            "You are a file operation planner. Reply with ONLY a valid JSON object \
             matching the OperationPlan schema (fields: kind, sources, target, overwrite, \
             explanation, and optionally query or groups). Do not include any other text.\n\n\
             Context:\n{}\n",
            ctx
        )
    }
}

impl Backend for LocalBackend {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        let prompt = Self::build_prompt(input);
        let mut stream = UnixStream::connect(&self.socket_path).map_err(|e| {
            BackendError::new(
                "LocalRuntimeUnavailable",
                &format!("could not connect to model runtime at {:?}: {e}", self.socket_path),
            )
        })?;
        stream.set_read_timeout(Some(self.timeout)).ok();
        stream.set_write_timeout(Some(self.timeout)).ok();

        // Send the prompt as a length-prefixed message (4-byte big-endian length + payload).
        let payload = prompt.as_bytes();
        let len = (payload.len() as u32).to_be_bytes();
        stream.write_all(&len).map_err(|e| {
            BackendError::new("LocalRuntimeFailed", &format!("failed to send request: {e}"))
        })?;
        stream.write_all(payload).map_err(|e| {
            BackendError::new("LocalRuntimeFailed", &format!("failed to send request: {e}"))
        })?;
        stream.flush().map_err(|e| {
            BackendError::new("LocalRuntimeFailed", &format!("failed to flush request: {e}"))
        })?;

        // Read the reply: 4-byte big-endian length + payload.
        let mut len_buf = [0u8; 4];
        stream.read_exact(&mut len_buf).map_err(|e| {
            BackendError::new("LocalRuntimeFailed", &format!("failed to read reply length: {e}"))
        })?;
        let reply_len = u32::from_be_bytes(len_buf) as usize;
        if reply_len > 1024 * 1024 {
            return Err(BackendError::new(
                "ReplyTooLarge",
                &format!("model runtime reply is {reply_len} bytes, exceeding 1 MB limit"),
            ));
        }
        let mut reply = vec![0u8; reply_len];
        stream.read_exact(&mut reply).map_err(|e| {
            BackendError::new("LocalRuntimeFailed", &format!("failed to read reply body: {e}"))
        })?;

        let text = String::from_utf8(reply).map_err(|e| {
            BackendError::new("InvalidReply", &format!("model runtime reply is not UTF-8: {e}"))
        })?;

        // Validate that the reply parses as an OperationPlan.
        let _: crate::OperationPlan = serde_json::from_str(&text).map_err(|e| {
            BackendError::new(
                "InvalidReply",
                &format!("model runtime reply is not a valid OperationPlan: {e}"),
            )
        })?;

        Ok(text)
    }

    fn cancel(&self, _id: &str) {
        // The local runtime does not support cancellation; the socket connection
        // is per-request and dropped when propose returns.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BackendInput, Kind, OperationPlan, Overwrite};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn input() -> BackendInput {
        BackendInput {
            request: "move report.pdf to Archive".into(),
            location: PathBuf::from("/home/user/Documents"),
            selection: vec![PathBuf::from("/home/user/Documents/report.pdf")],
            snippets: vec![],
        }
    }

    const CANNED_PLAN: &str = r#"{"kind":"move","sources":["/home/user/Documents/report.pdf"],"target":"/home/user/Archive","overwrite":"skip","explanation":"moving report to Archive"}"#;

    /// A stub model runtime that reads one length-prefixed prompt and replies
    /// with a canned OperationPlan. The barrier is signalled once the socket
    /// is bound so the caller knows it is safe to connect.
    fn spawn_stub_runtime(socket_path: PathBuf, reply: &'static str, ready: Arc<Barrier>) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let listener = UnixListener::bind(&socket_path).unwrap();
            ready.wait();
            let (mut stream, _) = listener.accept().unwrap();
            // Read the prompt (we don't need it, just consume it).
            let mut len_buf = [0u8; 4];
            stream.read_exact(&mut len_buf).unwrap();
            let prompt_len = u32::from_be_bytes(len_buf) as usize;
            let mut prompt = vec![0u8; prompt_len];
            stream.read_exact(&mut prompt).unwrap();
            // Send the canned reply.
            let payload = reply.as_bytes();
            let len = (payload.len() as u32).to_be_bytes();
            stream.write_all(&len).unwrap();
            stream.write_all(payload).unwrap();
            stream.flush().unwrap();
        })
    }

    /// BL2296: with a stub model runtime returning a canned plan, the backend
    /// returns it through propose.
    #[test]
    fn bl2296_stub_runtime_returns_canned_plan() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("model.sock");
        let ready = Arc::new(Barrier::new(2));
        let handle = spawn_stub_runtime(socket_path.clone(), CANNED_PLAN, ready.clone());
        ready.wait();

        let backend = LocalBackend::new(socket_path);
        let result = backend.propose(&input());

        assert!(result.is_ok(), "BL2296: propose must succeed: {:?}", result.err());
        let text = result.unwrap();
        let plan: OperationPlan = serde_json::from_str(&text).expect("BL2296: must parse as OperationPlan");
        assert_eq!(plan.kind, Kind::Move);
        assert_eq!(plan.sources, vec![PathBuf::from("/home/user/Documents/report.pdf")]);
        assert_eq!(plan.target, Some(PathBuf::from("/home/user/Archive")));
        assert_eq!(plan.overwrite, Overwrite::Skip);
        assert_eq!(plan.explanation, "moving report to Archive");

        handle.join().unwrap();
    }

    /// BL2296: the prompt includes the request, location, selection and snippets.
    #[test]
    fn bl2296_prompt_contains_request_context() {
        let inp = BackendInput {
            request: "find large files".into(),
            location: PathBuf::from("/home/user"),
            selection: vec![PathBuf::from("/home/user/big.tar")],
            snippets: vec![crate::Snippet {
                path: PathBuf::from("/home/user/big.tar"),
                text: "1.5 GB archive".into(),
            }],
        };
        let prompt = LocalBackend::build_prompt(&inp);
        assert!(prompt.contains("find large files"), "BL2296: prompt must contain the request");
        assert!(prompt.contains("/home/user"), "BL2296: prompt must contain the location");
        assert!(prompt.contains("big.tar"), "BL2296: prompt must contain the selection");
        assert!(prompt.contains("1.5 GB archive"), "BL2296: prompt must contain snippet text");
        assert!(prompt.contains("OperationPlan"), "BL2296: prompt must ask for OperationPlan schema");
    }

    /// BL2296: an invalid reply from the runtime is refused with InvalidReply.
    #[test]
    fn bl2296_invalid_reply_refused() {
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("model.sock");
        let ready = Arc::new(Barrier::new(2));
        let handle = spawn_stub_runtime(socket_path.clone(), "not json at all", ready.clone());
        ready.wait();

        let backend = LocalBackend::new(socket_path);
        let err = backend.propose(&input()).expect_err("BL2296: must refuse invalid reply");
        assert_eq!(err.name, "InvalidReply");

        handle.join().unwrap();
    }

    /// BL2296: a reply that parses but fails check_shape is still accepted
    /// (the service layer validates shape, not the backend).
    #[test]
    fn bl2296_shape_incomplete_plan_passes_backend() {
        // This plan parses but has empty sources — check_shape would reject it,
        // but the backend only checks parse validity.
        let incomplete = r#"{"kind":"move","sources":[],"target":"/tmp","overwrite":"skip","explanation":"test"}"#;
        let dir = tempfile::tempdir().unwrap();
        let socket_path = dir.path().join("model.sock");
        let ready = Arc::new(Barrier::new(2));
        let handle = spawn_stub_runtime(socket_path.clone(), incomplete, ready.clone());
        ready.wait();

        let backend = LocalBackend::new(socket_path);
        let result = backend.propose(&input());
        // The backend validates parse only; shape validation is the service's job.
        // However, our current impl also calls check_shape via serde deserialize of OperationPlan.
        // Actually, serde_json::from_str::<OperationPlan> does NOT call check_shape.
        // So this should succeed at the backend level.
        assert!(result.is_ok(), "BL2296: backend accepts parseable plans even if shape-incomplete: {:?}", result.err());

        handle.join().unwrap();
    }

    /// BL2296: connection failure produces LocalRuntimeUnavailable.
    #[test]
    fn bl2296_connection_failure_named_error() {
        let backend = LocalBackend::new(PathBuf::from("/nonexistent/model.sock"));
        let err = backend.propose(&input()).expect_err("BL2296: must fail on missing socket");
        assert_eq!(err.name, "LocalRuntimeUnavailable");
    }

    /// BL2296: cancel is a no-op (does not panic).
    #[test]
    fn bl2296_cancel_is_noop() {
        let backend = LocalBackend::new(PathBuf::from("/nonexistent/model.sock"));
        backend.cancel("req-1"); // must not panic
    }
}