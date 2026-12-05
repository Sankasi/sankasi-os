//! BL2297: Schema-constrained output for model backends. Wraps an inner [`Backend`],
//! validates every reply against the [`OperationPlan`] JSON schema, retries once
//! with the validation error appended to the request, and refuses a second invalid
//! reply with a named error.

use crate::{Backend, BackendError, BackendInput, OperationPlan};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A backend that validates replies against the OperationPlan schema.
/// On the first invalid reply it retries once, appending the validation error
/// to the request so the inner backend can correct itself. A second invalid
/// reply is refused with `SchemaViolation`.
pub struct SchemaConstrainedBackend {
    pub inner: Arc<dyn Backend>,
    /// How many times `propose` was called on the inner backend (for tests).
    pub call_count: AtomicUsize,
}

impl SchemaConstrainedBackend {
    pub fn new(inner: Arc<dyn Backend>) -> Self {
        Self { inner, call_count: AtomicUsize::new(0) }
    }

    /// Validate raw JSON text as an OperationPlan. Returns the parsed plan on
    /// success, or a human-readable error string describing what failed.
    pub fn validate(raw: &str) -> Result<OperationPlan, String> {
        let plan: OperationPlan = serde_json::from_str(raw)
            .map_err(|e| format!("JSON parse error: {e}"))?;
        plan.check_shape().map_err(|e| format!("shape error: {e}"))?;
        // Reject unknown fields: if the JSON contains keys not in OperationPlan,
        // serde ignores them by default. We re-serialize and compare field counts
        // to catch extra fields like "path" that are not part of the schema.
        let value: serde_json::Value = serde_json::from_str(raw)
            .map_err(|e| format!("JSON re-parse error: {e}"))?;
        if let serde_json::Value::Object(map) = &value {
            let known_keys = [
                "id", "kind", "sources", "target", "overwrite",
                "required_rights", "explanation", "query", "groups",
            ];
            for key in map.keys() {
                if !known_keys.contains(&key.as_str()) {
                    return Err(format!("unknown field '{key}' is not part of OperationPlan schema"));
                }
            }
        }
        Ok(plan)
    }
}

impl Backend for SchemaConstrainedBackend {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        // First attempt.
        self.call_count.fetch_add(1, Ordering::SeqCst);
        let raw = self.inner.propose(input)?;
        match Self::validate(&raw) {
            Ok(_) => return Ok(raw),
            Err(validation_error) => {
                // Retry once with the validation error appended to the request.
                let retry_input = BackendInput {
                    request: format!(
                        "{}\n\n[SCHEMA VALIDATION ERROR — please fix your reply: {}]",
                        input.request, validation_error
                    ),
                    location: input.location.clone(),
                    selection: input.selection.clone(),
                    snippets: input.snippets.clone(),
                };
                self.call_count.fetch_add(1, Ordering::SeqCst);
                let raw2 = self.inner.propose(&retry_input)?;
                match Self::validate(&raw2) {
                    Ok(_) => Ok(raw2),
                    Err(e2) => Err(BackendError::new(
                        "SchemaViolation",
                        &format!(
                            "the backend's reply does not conform to OperationPlan after one retry: {e2}"
                        ),
                    )),
                }
            }
        }
    }

    fn cancel(&self, id: &str) {
        self.inner.cancel(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BackendInput;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// A stub backend whose replies are scripted: each call to `propose` returns
    /// the next entry in `replies`.
    struct StubBackend {
        replies: Vec<Result<String, BackendError>>,
        call_index: AtomicUsize,
    }

    impl StubBackend {
        fn new(replies: Vec<Result<String, BackendError>>) -> Self {
            Self { replies, call_index: AtomicUsize::new(0) }
        }
    }

    impl Backend for StubBackend {
        fn propose(&self, _input: &BackendInput) -> Result<String, BackendError> {
            let i = self.call_index.fetch_add(1, Ordering::SeqCst);
            self.replies.get(i).cloned().unwrap_or_else(|| {
                Err(BackendError::new("StubExhausted", "no more scripted replies"))
            })
        }
        fn cancel(&self, _id: &str) {}
    }

    fn input() -> BackendInput {
        BackendInput {
            request: "move report.pdf to Archive".into(),
            location: PathBuf::from("/home/user/Documents"),
            selection: vec![PathBuf::from("/home/user/Documents/report.pdf")],
            snippets: vec![],
        }
    }

    const VALID_PLAN: &str = r#"{"kind":"move","sources":["/home/user/Documents/report.pdf"],"target":"/home/user/Archive","overwrite":"skip","explanation":"moving report"}"#;

    /// BL2297: invalid then valid JSON asserts exactly one retry and success.
    #[test]
    fn bl2297_invalid_then_valid_retries_once_and_succeeds() {
        let stub = Arc::new(StubBackend::new(vec![
            // First reply: invalid JSON (missing required field).
            Ok(r#"{"kind":"move","sources":[]}"#.into()),
            // Second reply (after retry): valid plan.
            Ok(VALID_PLAN.into()),
        ]));
        let backend = SchemaConstrainedBackend::new(stub);
        let result = backend.propose(&input());
        assert!(result.is_ok(), "BL2297: must succeed after one retry: {:?}", result.err());
        assert_eq!(
            backend.call_count.load(Ordering::SeqCst),
            2,
            "BL2297: must have called inner backend exactly twice (one retry)"
        );
    }

    /// BL2297: invalid twice asserts the named refusal `SchemaViolation`.
    #[test]
    fn bl2297_invalid_twice_refuses_with_schema_violation() {
        let stub = Arc::new(StubBackend::new(vec![
            Ok(r#"{"not":"a plan"}"#.into()),
            Ok(r#"{"also":"invalid"}"#.into()),
        ]));
        let backend = SchemaConstrainedBackend::new(stub);
        let err = backend.propose(&input()).expect_err("BL2297: must refuse after two invalid replies");
        assert_eq!(
            err.name, "SchemaViolation",
            "BL2297: error name must be SchemaViolation, got {}",
            err.name
        );
        assert_eq!(
            backend.call_count.load(Ordering::SeqCst),
            2,
            "BL2297: must have called inner backend exactly twice"
        );
    }

    /// BL2297: a plan with a path field outside the schema is rejected.
    #[test]
    fn bl2297_extra_path_field_outside_schema_is_rejected() {
        // This JSON has an extra "path" field not in OperationPlan.
        let bad_plan = r#"{"kind":"move","sources":["/home/user/a.txt"],"target":"/home/user/b","overwrite":"skip","explanation":"test","path":"/etc/shadow"}"#;
        let stub = Arc::new(StubBackend::new(vec![
            Ok(bad_plan.into()),
            // Retry also returns the same bad plan.
            Ok(bad_plan.into()),
        ]));
        let backend = SchemaConstrainedBackend::new(stub);
        let err = backend.propose(&input()).expect_err("BL2297: must reject plan with extra 'path' field");
        assert_eq!(err.name, "SchemaViolation");
        assert!(
            err.message.contains("path"),
            "BL2297: error must mention the offending field 'path': {}",
            err.message
        );
    }

    /// BL2297: a valid plan on the first try succeeds with no retry.
    #[test]
    fn bl2297_valid_first_try_no_retry() {
        let stub = Arc::new(StubBackend::new(vec![
            Ok(VALID_PLAN.into()),
        ]));
        let backend = SchemaConstrainedBackend::new(stub);
        let result = backend.propose(&input());
        assert!(result.is_ok(), "BL2297: valid plan must succeed: {:?}", result.err());
        assert_eq!(
            backend.call_count.load(Ordering::SeqCst),
            1,
            "BL2297: must have called inner backend exactly once (no retry needed)"
        );
    }

    /// BL2297: validate rejects malformed JSON.
    #[test]
    fn bl2297_validate_rejects_malformed_json() {
        let err = SchemaConstrainedBackend::validate("{not json").expect_err("must reject malformed JSON");
        assert!(err.contains("JSON parse error"), "BL2297: must report parse error: {err}");
    }

    /// BL2297: validate rejects a plan missing required shape (no sources).
    #[test]
    fn bl2297_validate_rejects_incomplete_shape() {
        let err = SchemaConstrainedBackend::validate(r#"{"kind":"move","sources":[],"target":"/tmp","overwrite":"skip","explanation":"x"}"#)
            .expect_err("must reject plan with empty sources");
        assert!(err.contains("shape error"), "BL2297: must report shape error: {err}");
    }

    /// BL2297: inner backend error propagates without retry.
    #[test]
    fn bl2297_inner_error_propagates_without_retry() {
        let stub = Arc::new(StubBackend::new(vec![
            Err(BackendError::new("Timeout", "backend timed out")),
        ]));
        let backend = SchemaConstrainedBackend::new(stub);
        let err = backend.propose(&input()).expect_err("BL2297: inner error must propagate");
        assert_eq!(err.name, "Timeout");
        assert_eq!(
            backend.call_count.load(Ordering::SeqCst),
            1,
            "BL2297: must not retry when inner backend errors"
        );
    }
}