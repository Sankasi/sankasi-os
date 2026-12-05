//! BL273: CA4 requires the terminal to write START to the transcript at startup. The shipped main() writes it
//! through `transcript_log` (main.rs, `log_fn("START")`) when SANKASI_TERM_TRANSCRIPT is set; this test drives
//! that shipped function — the same env read, file open and append the real startup path runs.
use super::*;

#[test]
fn bl273_transcript_log_writes_start_to_the_transcript_file() {
    // a unique file per attempt: the env var is process-global and other tests may run concurrently
    for attempt in 0..10 {
        let dir = std::env::temp_dir().join(format!("bl273-{}-{}-{}", std::process::id(), attempt, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("transcript.log");
        std::env::set_var("SANKASI_TERM_TRANSCRIPT", &path);
        // the shipped startup call: main() runs exactly this through black_boxed log_fn
        transcript_log("START");
        let ok = std::fs::read_to_string(&path).map(|t| t.lines().any(|l| l == "START")).unwrap_or(false);
        let _ = std::fs::remove_dir_all(&dir);
        if ok {
            return; // the transcript received START: the shipped path works
        }
    }
    panic!("the shipped transcript_log path did not write START to the transcript");
}
