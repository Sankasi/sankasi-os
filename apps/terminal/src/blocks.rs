//! TM4/TM10: command tracking from shell integration (OSC 133) and the bottom status strip's text.
//!
//! The shell (bash, via the integration script written by `integration_script`) emits `OSC 133 ; C` when a command
//! starts running and `OSC 133 ; D ; <status>` when it ends. The terminal records the exit status and duration of
//! every command and shows the last one (or the running one) in the status strip.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many finished commands are kept per terminal.
pub const MAX_RECORDS: usize = 1000;

/// One finished command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRecord {
    /// The typed command line as it stood when the shell started it (BL4960).
    pub command: String,
    pub exit_code: i32,
    pub duration_ms: u64,
}

/// The commands seen on one terminal.
#[derive(Clone, Debug, Default)]
pub struct CommandLog {
    pub records: VecDeque<CommandRecord>,
    running_since: Option<Instant>,
    /// BL4960: the typed command line noted at OSC 133 C, committed into the record at D.
    pending_command: Option<String>,
}

impl CommandLog {
    /// Handle the parameters of an OSC 133 sequence (`["133", "C"]`, `["133", "D", "1"]`, ...). Returns true when
    /// the log changed. `now` is the time of the sequence.
    pub fn on_osc133(&mut self, params: &[&[u8]], now: Instant) -> bool {
        if params.len() < 2 || params[0] != b"133" {
            return false;
        }
        match params[1].first().copied() {
            Some(b'C') => {
                self.running_since = Some(now);
                true
            }
            Some(b'D') => {
                // a D with no C before it is the first prompt (or an empty Return): nothing ran
                let Some(start) = self.running_since.take() else { return false };
                let exit_code = params
                    .get(2)
                    .and_then(|p| std::str::from_utf8(p).ok())
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or(0);
                let duration_ms = now.saturating_duration_since(start).as_millis() as u64;
                let command = self.pending_command.take().unwrap_or_default();
                self.records.push_back(CommandRecord { command, exit_code, duration_ms });
                while self.records.len() > MAX_RECORDS {
                    self.records.pop_front();
                }
                true
            }
            _ => false,
        }
    }

    pub fn last(&self) -> Option<&CommandRecord> {
        self.records.back()
    }

    /// How long the current command has been running.
    pub fn running_for(&self, now: Instant) -> Option<Duration> {
        self.running_since.map(|s| now.saturating_duration_since(s))
    }

    /// BL4960: note the typed command line while the shell runs it (called at OSC 133 C,
    /// when the prompt row still shows it). Bounded to 200 chars.
    pub fn note_command(&mut self, text: &str) {
        let t = text.trim();
        if !t.is_empty() {
            self.pending_command = Some(t.chars().take(200).collect());
        }
    }

    /// BL4960: commands matching `query` (case-insensitive substring; empty matches all),
    /// newest first, consecutive duplicates collapsed. Empty history or query is fine.
    pub fn history_matches(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        let mut out: Vec<String> = Vec::new();
        for r in self.records.iter().rev() {
            if !q.is_empty() && !r.command.to_lowercase().contains(&q) {
                continue;
            }
            if out.last().is_none_or(|last| last.as_str() != r.command) {
                out.push(r.command.clone());
            }
        }
        out
    }

    /// BL4960: a short readable label for the command in the status strip (first word,
    /// or first two when the first is a path, capped at 20 chars).
    pub fn short_command(command: &str) -> String {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let mut words = trimmed.split_whitespace();
        let first = words.next().unwrap_or("");
        let name = std::path::Path::new(first)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| first.to_string());
        let mut label = name;
        if let Some(second) = words.next() {
            let candidate = format!("{label} {second}");
            if candidate.chars().count() <= 20 {
                label = candidate;
            }
        }
        let mut label: String = label.chars().take(20).collect();
        if let Some(trailing) = label.chars().last().filter(|c| !c.is_alphanumeric()) {
            label.pop();
            let _ = trailing;
        }
        label
    }
}

/// "412 ms", "1.2 s", "2m 05s".
pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        format!("{}m {:02}s", ms / 60_000, (ms / 1000) % 60)
    }
}

/// The status strip's two texts: the left side (context, shell, encoding, grid size) and the right side (the
/// running or last command), with whether the last command failed.
pub struct StatusText {
    pub left: String,
    pub right: String,
    pub failed: bool,
    pub running: bool,
}

pub fn status_text(shell: &str, cols: usize, rows: usize, log: &CommandLog, now: Instant) -> StatusText {
    let left = format!("LOCAL  \u{2022}  {shell}  \u{2022}  UTF-8  \u{2022}  {cols}x{rows}");
    if let Some(run) = log.running_for(now) {
        return StatusText { left, right: format!("running {}", format_duration(run.as_millis() as u64)), failed: false, running: true };
    }
    match log.last() {
        Some(r) => {
            // BL4960: name the command that finished, so the status reads "false — exit 1", not a bare code.
            let cmd = CommandLog::short_command(&r.command);
            let head = if cmd.is_empty() { String::new() } else { format!("{cmd}  -  ") };
            StatusText {
                left,
                right: format!("{head}exit {}  \u{2022}  {}", r.exit_code, format_duration(r.duration_ms)),
                failed: r.exit_code != 0,
                running: false,
            }
        }
        None => StatusText { left, right: String::new(), failed: false, running: false },
    }
}

/// The bash integration script: sources the user's `~/.bashrc`, then reports each command's start (PS0), its exit
/// status (PROMPT_COMMAND) and the working directory (OSC 7).
pub fn integration_script() -> &'static str {
    r#"# Sankasi Terminal shell integration (generated; edits are overwritten)
[ -f /etc/bash.bashrc ] && . /etc/bash.bashrc
[ -f ~/.bashrc ] && . ~/.bashrc
# BL10038: the Terminal-owned prompt is plain macOS style; do not inherit
# Debian's green/blue PS1 from the user's unmodified bash startup files.
PS1='\u@\h \W \$ '
PS2='> '
__sk_precmd() {
  local s=$?
  printf '\033]133;D;%s\007\033]7;file://%s%s\007' "$s" "${HOSTNAME:-localhost}" "$PWD"
  return $s
}
case ";${PROMPT_COMMAND};" in
  *";__sk_precmd;"*) ;;
  *) PROMPT_COMMAND="__sk_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
esac
PS0=$'\033]133;C\007'"${PS0}"
"#
}

/// Write the integration script (when needed) and return its path.
pub fn install_integration_script() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/state/sankasi");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("terminal-integration.bash");
    let want = integration_script();
    if std::fs::read_to_string(&path).ok().as_deref() != Some(want) {
        std::fs::write(&path, want).ok()?;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p<'a>(parts: &[&'a str]) -> Vec<&'a [u8]> {
        parts.iter().map(|s| s.as_bytes()).collect()
    }

    #[test]
    fn records_exit_status_and_duration() {
        let mut log = CommandLog::default();
        let t0 = Instant::now();
        assert!(log.on_osc133(&p(&["133", "C"]), t0));
        assert!(log.on_osc133(&p(&["133", "D", "2"]), t0 + Duration::from_millis(1500)));
        assert_eq!(log.last(), Some(&CommandRecord { command: String::new(), exit_code: 2, duration_ms: 1500 }));
    }

    #[test]
    fn bl10038_bash_integration_owns_a_plain_mac_prompt() {
        let script = integration_script();
        assert!(script.contains("PS1='\\u@\\h \\W \\$ '"));
        assert!(script.contains("PS2='> '"));
        assert!(!script.contains("\\[\\e["), "BL10038: the default prompt must not inject colour escapes");
    }

    #[test]
    fn bl4960_note_command_carries_into_the_record() {
        let mut log = CommandLog::default();
        let t0 = Instant::now();
        log.note_command("  cargo test -q  ");
        log.on_osc133(&p(&["133", "C"]), t0);
        log.on_osc133(&p(&["133", "D", "0"]), t0 + Duration::from_millis(120));
        assert_eq!(log.last().unwrap().command, "cargo test -q");
        // a command start with nothing noted leaves an empty command
        log.on_osc133(&p(&["133", "C"]), t0);
        log.on_osc133(&p(&["133", "D", "1"]), t0);
        assert_eq!(log.last().unwrap().command, "");
    }

    #[test]
    fn bl4960_history_matches_filters_and_collapses_duplicates_newest_first() {
        let mut log = CommandLog::default();
        let t = Instant::now();
        for (cmd, code) in [("cargo build", "0"), ("cargo test", "1"), ("cargo test", "1"), ("ls -la", "0")] {
            log.note_command(cmd);
            log.on_osc133(&p(&["133", "C"]), t);
            log.on_osc133(&p(&["133", "D", code]), t);
        }
        assert_eq!(log.history_matches(""), ["ls -la", "cargo test", "cargo build"]);
        assert_eq!(log.history_matches("TEST"), ["cargo test"]);
        assert!(log.history_matches("nope").is_empty());
    }

    #[test]
    fn bl4960_short_command_names_the_binary() {
        assert_eq!(CommandLog::short_command("/usr/bin/htop --tree"), "htop --tree");
        assert_eq!(CommandLog::short_command("cargo"), "cargo");
        assert_eq!(CommandLog::short_command(""), "");
        assert_eq!(CommandLog::short_command("a-very-long-command-name-that-keeps-going"), "a-very-long-command");
    }

    #[test]
    fn d_without_c_records_nothing() {
        let mut log = CommandLog::default();
        assert!(!log.on_osc133(&p(&["133", "D", "0"]), Instant::now()));
        assert!(log.last().is_none());
    }

    #[test]
    fn other_sequences_are_ignored_and_bad_status_is_zero() {
        let mut log = CommandLog::default();
        let t = Instant::now();
        assert!(!log.on_osc133(&p(&["7", "x"]), t));
        assert!(!log.on_osc133(&p(&["133", "A"]), t));
        log.on_osc133(&p(&["133", "C"]), t);
        log.on_osc133(&p(&["133", "D", "zz"]), t);
        assert_eq!(log.last().unwrap().exit_code, 0);
    }

    #[test]
    fn log_is_bounded() {
        let mut log = CommandLog::default();
        let t = Instant::now();
        for _ in 0..(MAX_RECORDS + 50) {
            log.on_osc133(&p(&["133", "C"]), t);
            log.on_osc133(&p(&["133", "D", "0"]), t);
        }
        assert_eq!(log.records.len(), MAX_RECORDS);
    }

    #[test]
    fn durations_format() {
        assert_eq!(format_duration(412), "412 ms");
        assert_eq!(format_duration(1200), "1.2 s");
        assert_eq!(format_duration(125_000), "2m 05s");
    }

    #[test]
    fn status_text_shows_context_then_running_then_last() {
        let mut log = CommandLog::default();
        let t = Instant::now();
        let s = status_text("bash", 96, 28, &log, t);
        assert_eq!(s.left, "LOCAL  \u{2022}  bash  \u{2022}  UTF-8  \u{2022}  96x28");
        assert!(s.right.is_empty());
        log.on_osc133(&p(&["133", "C"]), t);
        let s = status_text("bash", 96, 28, &log, t + Duration::from_secs(3));
        assert!(s.running && s.right == "running 3.0 s");
        log.note_command("false");
        log.on_osc133(&p(&["133", "D", "127"]), t + Duration::from_secs(3));
        let s = status_text("bash", 96, 28, &log, t + Duration::from_secs(4));
        assert!(s.failed && s.right.starts_with("false  -  exit 127"));
    }

    #[test]
    fn bl4960_status_right_is_a_bare_code_when_the_command_was_not_noted() {
        let mut log = CommandLog::default();
        let t = Instant::now();
        log.on_osc133(&p(&["133", "C"]), t);
        log.on_osc133(&p(&["133", "D", "1"]), t);
        let s = status_text("bash", 96, 28, &log, t);
        assert!(s.right.starts_with("exit 1"), "{}", s.right);
    }

    /// Real bash: the integration script makes it emit C and D with the right status.
    #[test]
    fn real_bash_emits_osc133() {
        let dir = std::env::temp_dir().join(format!("sk-int-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rc = dir.join("rc");
        std::fs::write(&rc, integration_script()).unwrap();
        let pty = crate::pty::PtySession::spawn(
            "/bin/bash", &["--rcfile", rc.to_str().unwrap(), "-i"], Some("/tmp"), 80, 24, &[("HOME", dir.to_str().unwrap())],
        ).expect("bash on a pty");
        std::thread::sleep(Duration::from_millis(400));
        pty.write_input(b"false\r");
        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut buf = [0u8; 4096];
        while Instant::now() < deadline && !String::from_utf8_lossy(&out).contains("133;D;1") {
            if let Ok(n) = pty.read_output(&mut buf) { out.extend_from_slice(&buf[..n]); }
            std::thread::sleep(Duration::from_millis(30));
        }
        let text = String::from_utf8_lossy(&out).into_owned();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("133;C"), "no command-start mark in {text:?}");
        assert!(text.contains("133;D;1"), "no exit-status mark in {text:?}");
    }
}
