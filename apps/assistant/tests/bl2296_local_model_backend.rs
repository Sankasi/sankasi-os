//! BL2296: local model planner backend — end-to-end test with a stub model runtime.
//!
//! Spins up a Unix-socket server that reads one prompt line and replies with a canned
//! `OperationPlan` JSON, then runs the `sankasi-assistant-model-backend` binary against it and
//! asserts the plan comes back through the existing backend protocol (Propose).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

const CANNED_PLAN: &str = r#"{"kind":"move","sources":["/tmp/test/report.pdf"],"target":"/tmp/test/Archive","overwrite":"skip","explanation":"BL2296 canned plan from stub model"}"#;

/// The `sankasi-assistant-model-backend` binary built for this test: cargo names it in `CARGO_BIN_EXE_<name>` whatever the target
/// directory's layout (a guess from the test executable's folder broke when cargo moved test executables into build/<crate>/<hash>/out).
fn backend_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sankasi-assistant-model-backend"))
}

/// Start a stub model runtime on a Unix socket that replies with `CANNED_PLAN` to every prompt.
fn start_stub_model(socket_path: &PathBuf) -> Arc<AtomicBool> {
    let listener = UnixListener::bind(socket_path).expect("bind stub model socket");
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    thread::spawn(move || {
        while !stop2.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() && !line.is_empty() {
                        // Verify the prompt is valid JSON with a "prompt" field.
                        if let Ok(req) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                            assert!(
                                req["prompt"].is_string(),
                                "stub model expects {{\"prompt\": \"...\"}}, got: {}",
                                line.trim()
                            );
                        }
                        let response = serde_json::json!({"response": CANNED_PLAN}).to_string();
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.write_all(b"\n");
                        let _ = stream.flush();
                    }
                }
                Err(_) => break,
            }
        }
    });
    stop
}

#[test]
fn bl2296_local_model_backend_returns_canned_plan_through_propose() {
    let tmp = tempfile::tempdir().unwrap();
    let socket_path = tmp.path().join("model.sock");
    let stop = start_stub_model(&socket_path);

    // Give the listener a moment to bind.
    std::thread::sleep(std::time::Duration::from_millis(50));

    let backend = backend_binary();
    let request_json = serde_json::json!({
        "protocol": 1,
        "request_id": "req-bl2296-test",
        "request": "move report.pdf to Archive",
        "location": "/tmp/test",
        "selection": ["/tmp/test/report.pdf"],
        "snippets": []
    });

    let mut child = Command::new(&backend)
        .env("SANKASI_ASSISTANT_MODEL_SOCKET", &socket_path)
        .env("SANKASI_ASSISTANT_MODEL_TIMEOUT_MS", "5000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sankasi-assistant-model-backend");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(request_json.to_string().as_bytes()).unwrap();
    }
    let output = child.wait_with_output().expect("wait for backend");

    stop.store(true, Ordering::SeqCst);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "backend exited with {:?}\nstdout: {}\nstderr: {}",
        output.status,
        stdout,
        stderr
    );

    // The stdout must be valid JSON that parses as an OperationPlan.
    let plan: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("backend stdout is not valid JSON: {e}\nstdout: {stdout}"));

    assert_eq!(plan["kind"], "move", "plan kind matches canned plan");
    assert_eq!(
        plan["explanation"], "BL2296 canned plan from stub model",
        "plan explanation matches canned plan"
    );
    assert_eq!(
        plan["sources"][0], "/tmp/test/report.pdf",
        "plan sources match canned plan"
    );
    assert_eq!(
        plan["target"], "/tmp/test/Archive",
        "plan target matches canned plan"
    );
    assert_eq!(plan["overwrite"], "skip", "plan overwrite matches canned plan");
}

#[test]
fn bl2296_backend_fails_gracefully_when_socket_is_missing() {
    let backend = backend_binary();
    let request_json = serde_json::json!({
        "protocol": 1,
        "request_id": "req-no-socket",
        "request": "test",
        "location": "/tmp",
        "selection": [],
        "snippets": []
    });

    let mut child = Command::new(&backend)
        .env("SANKASI_ASSISTANT_MODEL_SOCKET", "/nonexistent/path/model.sock")
        .env("SANKASI_ASSISTANT_MODEL_TIMEOUT_MS", "1000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn backend");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(request_json.to_string().as_bytes()).unwrap();
    }
    let output = child.wait_with_output().expect("wait");

    assert!(
        !output.status.success(),
        "backend should fail when socket is missing"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot connect") || stderr.contains("model socket"),
        "stderr should mention connection failure: {stderr}"
    );
}

#[test]
fn bl2296_backend_fails_when_env_var_is_unset() {
    let backend = backend_binary();
    let request_json = serde_json::json!({
        "protocol": 1,
        "request_id": "req-no-env",
        "request": "test",
        "location": "/tmp",
        "selection": [],
        "snippets": []
    });

    let mut child = Command::new(&backend)
        .env_remove("SANKASI_ASSISTANT_MODEL_SOCKET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn backend");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(request_json.to_string().as_bytes()).unwrap();
    }
    let output = child.wait_with_output().expect("wait");

    assert!(
        !output.status.success(),
        "backend should fail when SANKASI_ASSISTANT_MODEL_SOCKET is unset"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("SANKASI_ASSISTANT_MODEL_SOCKET"),
        "stderr should mention missing env var: {stderr}"
    );
}

#[test]
fn bl2296_stub_model_receives_valid_prompt_json() {
    let tmp = tempfile::tempdir().unwrap();
    let socket_path = tmp.path().join("verify.sock");
    let received_prompt = Arc::new(std::sync::Mutex::new(String::new()));
    let rp = received_prompt.clone();

    let listener = UnixListener::bind(&socket_path).unwrap();
    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                *rp.lock().unwrap() = line.clone();
            }
            let response = serde_json::json!({"response": CANNED_PLAN}).to_string();
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.write_all(b"\n");
            let _ = stream.flush();
        }
    });

    std::thread::sleep(std::time::Duration::from_millis(50));

    let backend = backend_binary();
    let request_json = serde_json::json!({
        "protocol": 1,
        "request_id": "req-verify-prompt",
        "request": "organise photos by date",
        "location": "/home/user/Pictures",
        "selection": ["/home/user/Pictures/vacation.jpg"],
        "snippets": [{"path": "/home/user/Pictures/vacation.jpg", "text": "EXIF: 2024-07-15"}]
    });

    let mut child = Command::new(&backend)
        .env("SANKASI_ASSISTANT_MODEL_SOCKET", &socket_path)
        .env("SANKASI_ASSISTANT_MODEL_TIMEOUT_MS", "5000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn backend");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(request_json.to_string().as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().expect("wait");
    handle.join().unwrap();

    assert!(output.status.success(), "backend should succeed");

    let prompt_text = received_prompt.lock().unwrap().clone();
    assert!(!prompt_text.is_empty(), "stub model should have received a prompt");

    // The prompt sent to the model must be valid JSON with a "prompt" field.
    let prompt_json: serde_json::Value = serde_json::from_str(prompt_text.trim())
        .unwrap_or_else(|e| panic!("prompt sent to model is not valid JSON: {e}\nprompt: {prompt_text}"));

    let prompt_content = prompt_json["prompt"]
        .as_str()
        .expect("prompt JSON must have a 'prompt' string field");

    assert!(
        prompt_content.contains("organise photos by date"),
        "prompt must contain the user request"
    );
    assert!(
        prompt_content.contains("/home/user/Pictures"),
        "prompt must contain the location"
    );
    assert!(
        prompt_content.contains("vacation.jpg"),
        "prompt must contain selected file"
    );
    assert!(
        prompt_content.contains("EXIF: 2024-07-15"),
        "prompt must contain snippet text"
    );
    assert!(
        prompt_content.contains("kind"),
        "prompt must reference the OperationPlan schema"
    );
}